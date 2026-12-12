// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
use crate::{Camera, RenderError};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use rolidium_kernel::Mesh;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use wgpu::util::DeviceExt;

const SAMPLES: u32 = 4;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;

pub const ID_FACE_BITS: u32 = 20;
pub const ID_NONE: u32 = 0;

/// Packs (body slot, face index) into a non-zero pick ID.
pub fn encode_pick(slot: u32, face: u32) -> u32 {
    ((slot + 1) << ID_FACE_BITS) | (face & ((1 << ID_FACE_BITS) - 1))
}

pub fn decode_pick(id: u32) -> Option<(u32, u32)> {
    if id == ID_NONE {
        None
    } else {
        Some(((id >> ID_FACE_BITS) - 1, id & ((1 << ID_FACE_BITS) - 1)))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    id: u32,
}

/// The surface of a result of a calculation (the strength analysis, D123): a vertex has the place it had, the movement that the calculation gave it (the surface is drawn at `place + movement * scale`, the scale
/// is set with `set_result_scale` so that a slider or a swing between the shapes costs no new buffers), the normal and the colour that the value has on the scale.
#[derive(Debug, Clone, Default)]
pub struct ResultDraw {
    pub positions: Vec<[f32; 3]>,
    pub movements: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ResultVertex {
    pos: [f32; 3],
    mov: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
}

struct GpuResult {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    count: u32,
}

/// How many selected faces are lit (D134: it was 8, so a skin of forty strips showed eight and the person could not see what was marked).
const SELECTED_MAX: usize = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    hover: u32,
    selected_count: u32,
    pad: [u32; 2],
    selected: [u32; SELECTED_MAX],
    body_marks: [u32; 16],
    grid_step: [f32; 4],
    grid_o: [f32; 4],
    grid_u: [f32; 4],
    grid_v: [f32; 4],
    viewport: [f32; 4],
    grid_col: [f32; 4],
    x_col: [f32; 4],
    y_col: [f32; 4],
    clip: [f32; 4],
    opts: [f32; 4],
}

pub struct BodyDraw<'a> {
    pub id: u64,
    /// Identifies the mesh (0: unknown). A body with the same stamp in the same slot as before keeps its buffers on the card.
    pub stamp: u64,
    pub mesh: &'a Mesh,
    pub color: [f32; 3],
    /// Faces (indices as in the mesh) that have a colour of their own.
    pub face_colors: &'a [(u32, [f32; 3])],
}

/// Translucent preview geometry (triangle list and line list).
#[derive(Debug, Clone, Default)]
pub struct PreviewDraw {
    pub triangles: Vec<Vec3>,
    pub lines: Vec<Vec3>,
    /// Colour (with alpha) of the triangles.
    pub color: [f32; 4],
    /// Colour of the lines.
    pub line_color: [f32; 4],
    /// Segment pairs drawn as thick lines (about 3 px) in `thick_color`.
    pub thick: Vec<Vec3>,
    pub thick_color: [f32; 4],
}

/// The plane the grid is drawn on (sketch plane); `None` in a frame means the world XY plane.
#[derive(Debug, Clone, Copy)]
pub struct GridPlane {
    pub origin: Vec3,
    pub u: Vec3,
    pub v: Vec3,
}

/// The lightness of the model area (the grey of its background), set by the window from its appearance and the slider; the dark default.
static BACKGROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3e2e147b); // 0.17

pub fn set_background(lightness: f32) {
    BACKGROUND.store(
        lightness.clamp(0.0, 1.0).to_bits(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub fn background_lightness() -> f32 {
    f32::from_bits(BACKGROUND.load(std::sync::atomic::Ordering::Relaxed))
}

/// The effects of the recording mode on the background of the model area: a gradient and a soft shadow under the model. Sent to the blit shader (which changes only the
/// pixels that have the colour of the background, so a body is never touched). 16 numbers: [on, bg r g b], [top colour r g b, shadow strength], [bottom colour r g b, 0],
/// [shadow centre x y (0..1 of the picture), shadow radius x y]. All zero: no effect.
static BLIT_PARAMS: std::sync::Mutex<[f32; 16]> = std::sync::Mutex::new([0.0; 16]);

pub fn set_blit_params(p: [f32; 16]) {
    *BLIT_PARAMS.lock().unwrap_or_else(|e| e.into_inner()) = p;
}

pub fn blit_params() -> [f32; 16] {
    *BLIT_PARAMS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The same effects on a picture that was drawn on the side (a snapshot, the sequence of pictures of the recording mode): `rgba` is `w * h * 4` bytes. The pixels that have the colour
/// of the background get the gradient and the shadow, as the blit shader does it for the window; nothing happens when the effects are off.
pub fn apply_background_effects(rgba: &mut [u8], w: u32, h: u32) {
    let p = blit_params();
    if p[0] <= 0.5 || w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let bg = [p[1], p[2], p[3]];
    let top = [p[4], p[5], p[6]];
    let bottom = [p[8], p[9], p[10]];
    let strength = p[7];
    let (cx, cy, rx, ry) = (p[12], p[13], p[14].max(0.001), p[15].max(0.001));
    for y in 0..h as usize {
        let v = (y as f32 + 0.5) / h as f32;
        let dy = (v - cy) / ry;
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            let c = [
                rgba[i] as f32 / 255.0,
                rgba[i + 1] as f32 / 255.0,
                rgba[i + 2] as f32 / 255.0,
            ];
            if (0..3).all(|k| (c[k] - bg[k]).abs() < 0.012) {
                let u = (x as f32 + 0.5) / w as f32;
                let dx = (u - cx) / rx;
                let k = (-(dx * dx + dy * dy) * 2.2).exp() * strength;
                for ch in 0..3 {
                    let g = top[ch] + (bottom[ch] - top[ch]) * v;
                    rgba[i + ch] = ((g * (1.0 - k)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }
}

/// The background colour for a lightness: a grey with a little blue, as the model area always had.
pub fn background_color() -> [f32; 3] {
    let l = background_lightness();
    [(l - 0.01).max(0.0), l, (l + 0.03).min(1.0)]
}

/// The colours of the grid lines, of the X axis and of the Y axis over a background of that lightness (dark lines on a light background).
pub fn grid_colors(lightness: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    if lightness > 0.5 {
        ([0.12, 0.14, 0.18], [0.72, 0.08, 0.08], [0.05, 0.45, 0.10])
    } else {
        ([0.62, 0.64, 0.68], [0.98, 0.35, 0.35], [0.30, 0.78, 0.30])
    }
}

/// A colour of a line over the model area: on a light background a bright colour is darkened (keeping its hue) so that it stays visible.
fn ink(c: [f32; 4]) -> [f32; 4] {
    if background_lightness() <= 0.5 {
        return c;
    }
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let y = 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    let max = 0.06;
    if y <= max {
        return c;
    }
    let k = (max / y).powf(1.0 / 2.4);
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

pub struct Frame {
    pub camera: Camera,
    /// Pick ID of the hovered face or `ID_NONE`.
    pub hover: u32,
    /// Pick IDs of selected faces (at most 512 are highlighted).
    pub selected: Vec<u32>,
    /// Whole bodies to tint: (body slot, kind) with kind 1 selected, 2 target, 3 tool, 4 hovered (at most 16).
    pub body_marks: Vec<(u32, u32)>,
    pub size: [u32; 2],
    pub grid: Option<GridPlane>,
    /// Redraw the face-ID buffer. The app sets it when the camera, scene or viewport changed.
    pub render_ids: bool,
    /// Minor and major grid spacing (mm); `None` picks them from the camera distance.
    pub grid_levels: Option<(f32, f32)>,
    /// Radius of the model (mm), 0 when unknown: the grid is drawn at least this far.
    pub scene_radius: f32,
    /// The X-ray view: every body is half transparent (the edges of all of them are seen), the selected ones less so.
    pub xray: bool,
    /// Bodies (ids) that are drawn half transparent, each one alone (the whole scene when `xray` is set).
    pub xray_bodies: Vec<u64>,
    /// How much of an X-rayed body shows (0 = take the default, 0.2; the tinted and selected faces show more).
    pub xray_alpha: f32,
    /// Bodies (ids) that are not drawn but can still be picked (what a tool shows in their place; the pick is the tool's own business).
    pub hidden_bodies: Vec<u64>,
    /// The section: a plane `[nx, ny, nz, d]`; what lies on the side where `n . p + d` is negative is not drawn (and cannot be picked). The inside of the cut bodies is coloured.
    pub clip: Option<[f32; 4]>,
}

/// The triangles of the faces that have one colour of their own.
struct ColorPart {
    ibuf: wgpu::Buffer,
    count: u32,
    bind: wgpu::BindGroup,
}

/// The triangles of a mesh split by the colours of the faces: the ones that keep the colour of the body, and a group for every other colour.
fn split_by_face_colors(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    mesh: &Mesh,
    colors: &[(u32, [f32; 3])],
) -> (Option<(wgpu::Buffer, u32)>, Vec<ColorPart>) {
    if colors.is_empty() {
        return (None, Vec::new());
    }
    let mut base: Vec<u32> = Vec::new();
    let mut groups: Vec<([f32; 3], Vec<u32>)> = Vec::new();
    for (t, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let face = mesh.tri_face.get(t).copied().unwrap_or(u32::MAX);
        match colors.iter().find(|(f, _)| *f == face) {
            None => base.extend_from_slice(tri),
            Some((_, c)) => match groups.iter_mut().find(|(g, _)| g == c) {
                Some((_, v)) => v.extend_from_slice(tri),
                None => groups.push((*c, tri.to_vec())),
            },
        }
    }
    let mk = |data: &[u32]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("body indices (a colour)"),
            contents: if data.is_empty() {
                &[0u8; 12]
            } else {
                bytemuck::cast_slice(data)
            },
            usage: wgpu::BufferUsages::INDEX,
        })
    };
    let base_count = base.len() as u32;
    let parts = groups
        .into_iter()
        .map(|(c, v)| ColorPart {
            ibuf: mk(&v),
            count: v.len() as u32,
            bind: uniform_bind(device, layout, [c[0], c[1], c[2], 1.0]),
        })
        .collect();
    (Some((mk(&base), base_count)), parts)
}

struct GpuBody {
    id: u64,
    stamp: u64,
    /// The pick slot the vertices were made for (it is part of their ids).
    slot: usize,
    color: [f32; 3],
    /// The faces with a colour of their own, as they were given.
    face_colors: Vec<(u32, [f32; 3])>,
    /// Without them: the triangles of the faces that have the colour of the body (all of them when no face has a colour of its own), and the groups of the others.
    base: Option<(wgpu::Buffer, u32)>,
    parts: Vec<ColorPart>,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    ebuf: wgpu::Buffer,
    edge_count: u32,
    /// Smooth edges (seams between faces that continue each other): drawn faintly.
    sbuf: wgpu::Buffer,
    soft_count: u32,
    bind: wgpu::BindGroup,
}

struct GpuPreview {
    tri_buf: wgpu::Buffer,
    tri_count: u32,
    line_buf: wgpu::Buffer,
    line_count: u32,
    tri_bind: wgpu::BindGroup,
    line_bind: wgpu::BindGroup,
    thick_buf: wgpu::Buffer,
    thick_count: u32,
    thick_bind: wgpu::BindGroup,
}

/// A step the renderer took because the graphics card had no memory for the targets of the view (D177).
#[derive(Debug, Clone, PartialEq)]
pub struct QualityNotice {
    /// The size of the view in pixels.
    pub size: [u32; 2],
    /// The smoothing (samples) and the resolution (part of the view) that did not fit, and what is used now (`None`: nothing fitted, the view stays empty).
    pub from: (u32, f32),
    pub to: Option<(u32, f32)>,
    /// The error of the graphics card (its first line).
    pub error: String,
}

/// Offscreen render target sized to the viewport (times the resolution of the drawing).
pub struct RenderTarget {
    size: [u32; 2],
    /// The size of the view it was made for, and the smoothing and resolution it was made with.
    full: [u32; 2],
    samples: u32,
    scale: f32,
    /// None without smoothing: the scene is drawn straight into `color`.
    msaa_color: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    pub color: wgpu::Texture,
    color_view: wgpu::TextureView,
    id_tex: wgpu::Texture,
    id_view: wgpu::TextureView,
    id_depth: wgpu::TextureView,
    blit_bind: wgpu::BindGroup,
}

enum PickState {
    Idle,
    /// Copy recorded into the encoder; mapping not yet requested.
    Copied,
    /// Mapping requested: the flag it sets, and for how many frames it has been waiting.
    Mapping(Arc<AtomicU32>, u32),
}

const MAP_PENDING: u32 = u32::MAX;
const MAP_FAILED: u32 = u32::MAX - 1;

pub struct Renderer {
    pipes: Pipes,
    shader: wgpu::ShaderModule,
    scene_layout: wgpu::PipelineLayout,
    /// The smoothing and the resolution in use now, and what was asked for (Settings); `fallback` says how far the program went down on its own (D177).
    samples: u32,
    scale: f32,
    want_samples: u32,
    want_scale: f32,
    fallback: u32,
    /// What the program did about the memory of the graphics card, for the status line and the log (taken by the caller).
    notices: Vec<QualityNotice>,
    /// Bytes of the render targets now (the diagnostics), and how many of the next creations of targets fail on purpose (the tests).
    target_bytes: u64,
    pub simulate_target_failures: u32,
    /// The number of samples the pipelines were made for.
    pipes_samples: u32,
    /// The size of the view at which no target fitted (it is not tried again until the size changes).
    failed_full: Option<[u32; 2]>,
    result: Option<GpuResult>,
    result_scale: f32,
    result_buf: wgpu::Buffer,
    result_bind: wgpu::BindGroup,
    ids_dirty: bool,
    blit_pipe: wgpu::RenderPipeline,
    body_layout: wgpu::BindGroupLayout,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    blit_params_buf: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    edge_bind: wgpu::BindGroup,
    soft_bind: wgpu::BindGroup,
    zaxis_bind: wgpu::BindGroup,
    zaxis_buf: wgpu::Buffer,
    bodies: Vec<GpuBody>,
    /// The buffers of bodies that were replaced a moment ago: an Undo that brings a body back finds them again, without making and sending them.
    spare: Vec<GpuBody>,
    preview: Option<GpuPreview>,
    layers: Vec<GpuPreview>,
    target: Option<RenderTarget>,
    pick_buf: wgpu::Buffer,
    pick_state: PickState,
    /// How many read-backs were started (the program asks for the next one only when the pointer or the picture changed since).
    pick_serial: u64,
    pick_result: u32,
}

fn uniform_bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, color: [f32; 4]) -> wgpu::BindGroup {
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("color uniform"),
        contents: bytemuck::cast_slice(&color),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("color bind"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buf.as_entire_binding(),
        }],
    })
}

/// The pipelines of the scene: they depend on the number of samples of the smoothing (D177: lowered when the graphics card has no memory for the targets).
struct Pipes {
    mesh: wgpu::RenderPipeline,
    mesh_xray: wgpu::RenderPipeline,
    result: wgpu::RenderPipeline,
    id: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    line_free: wgpu::RenderPipeline,
    prev_tri: wgpu::RenderPipeline,
    thick: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
}

impl Pipes {
    fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        scene_layout: &wgpu::PipelineLayout,
        samples: u32,
    ) -> Self {
        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32];
        let mesh_vb = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &mesh_attrs,
        };
        let line_attrs = wgpu::vertex_attr_array![0 => Float32x3];
        let line_vb = wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &line_attrs,
        };

        let depth = |write: bool, bias: i32| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: bias,
                slope_scale: if bias != 0 { 1.0 } else { 0.0 },
                clamp: 0.0,
            },
        };
        let ms = wgpu::MultisampleState {
            count: samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };
        let alpha = Some(wgpu::BlendState::ALPHA_BLENDING);
        let color_target = |blend| {
            Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let prim = |topology| wgpu::PrimitiveState {
            topology,
            cull_mode: None,
            ..Default::default()
        };

        let mesh_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[Some(mesh_vb.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_mesh"),
                compilation_options: Default::default(),
                targets: &[color_target(None)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(true, 2)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let mesh_xray_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh x-ray"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[Some(mesh_vb.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_mesh"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let result_attrs =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3];
        let result_vb = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ResultVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &result_attrs,
        };
        let result_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("result"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_result"),
                compilation_options: Default::default(),
                buffers: &[Some(result_vb)],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_result"),
                compilation_options: Default::default(),
                targets: &[color_target(None)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(true, 2)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let id_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ids"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[Some(mesh_vb)],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_id"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: ID_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(true, 0)),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let line_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lines"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_line"),
                compilation_options: Default::default(),
                buffers: &[Some(line_vb.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_line"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::LineList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let line_free_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lines (overlay)"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_line"),
                compilation_options: Default::default(),
                buffers: &[Some(line_vb.clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_free"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::LineList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let prev_tri_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("preview triangles"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_prev"),
                compilation_options: Default::default(),
                buffers: &[Some(line_vb)],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_free"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let thick_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let thick_vb = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &thick_attrs,
        };
        let thick_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thick lines"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_thick"),
                compilation_options: Default::default(),
                buffers: &[Some(thick_vb)],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_free"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        let grid_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grid"),
            layout: Some(scene_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_grid"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_grid"),
                compilation_options: Default::default(),
                targets: &[color_target(alpha)],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: Some(depth(false, 0)),
            multisample: ms,
            multiview_mask: None,
            cache: None,
        });
        Pipes {
            mesh: mesh_pipe,
            mesh_xray: mesh_xray_pipe,
            result: result_pipe,
            id: id_pipe,
            line: line_pipe,
            line_free: line_free_pipe,
            prev_tri: prev_tri_pipe,
            thick: thick_pipe,
            grid: grid_pipe,
        }
    }
}

impl Renderer {
    /// `blit_format` is the format of the pass that [`Renderer::blit`] will draw into.
    pub fn new(device: &wgpu::Device, blit_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rolidium scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rolidium blit"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });

        let uniform_entry = |vis| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let body_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("per-draw color"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    ..uniform_entry(wgpu::ShaderStages::FRAGMENT)
                },
            ],
        });

        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&body_layout)],
            immediate_size: 0,
        });
        let blit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit layout"),
            bind_group_layouts: &[Some(&blit_layout)],
            immediate_size: 0,
        });

        let pipes = Pipes::new(device, &shader, &scene_layout, SAMPLES);
        let prim = |topology| wgpu::PrimitiveState {
            topology,
            cull_mode: None,
            ..Default::default()
        };
        let blit_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit"),
            layout: Some(&blit_pl),
            vertex: wgpu::VertexState {
                module: &blit_shader,
                entry_point: Some("vs_blit"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &blit_shader,
                entry_point: Some("fs_blit"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: blit_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: prim(wgpu::PrimitiveTopology::TriangleList),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let blit_params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blit params"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });
        let edge_bind = uniform_bind(device, &body_layout, [0.08, 0.09, 0.11, 1.0]);
        let soft_bind = uniform_bind(device, &body_layout, [0.08, 0.09, 0.11, 0.22]);
        let zaxis_bind = uniform_bind(device, &body_layout, [0.30, 0.45, 0.95, 1.0]);
        let result_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("result scale"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let result_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("result bind"),
            layout: &body_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: result_buf.as_entire_binding(),
            }],
        });
        let zaxis_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("z axis"),
            size: 24,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            // a picture drawn at a lower resolution (D177) is stretched smoothly; at full resolution every pixel is read at its centre
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pick_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pick readback"),
            size: 256,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Renderer {
            pipes,
            shader,
            scene_layout,
            samples: SAMPLES,
            scale: 1.0,
            want_samples: SAMPLES,
            want_scale: 1.0,
            fallback: 0,
            notices: Vec::new(),
            target_bytes: 0,
            simulate_target_failures: 0,
            pipes_samples: SAMPLES,
            failed_full: None,
            result: None,
            result_scale: 1.0,
            result_buf,
            result_bind,
            ids_dirty: true,
            blit_pipe,
            body_layout,
            blit_layout,
            sampler,
            globals_buf,
            blit_params_buf,
            globals_bind,
            edge_bind,
            soft_bind,
            zaxis_bind,
            zaxis_buf,
            bodies: Vec::new(),
            spare: Vec::new(),
            preview: None,
            layers: Vec::new(),
            target: None,
            pick_buf,
            pick_state: PickState::Idle,
            pick_serial: 0,
            pick_result: ID_NONE,
        }
    }

    /// Replaces all bodies. The pick slot of a body is its index in `bodies`.
    /// Returns how many bodies had their buffers made (the others kept theirs).
    pub fn set_bodies(&mut self, device: &wgpu::Device, bodies: &[BodyDraw]) -> usize {
        let mut made = 0usize;
        let mut old: Vec<Option<GpuBody>> = std::mem::take(&mut self.bodies).into_iter().map(Some).collect();
        self.pick_result = ID_NONE;
        self.ids_dirty = true;
        for b in bodies {
            let m = b.mesh;
            if m.indices.is_empty() {
                continue;
            }
            let slot = self.bodies.len();
            // the same mesh in the same slot (the slot is part of the pick ids in the vertices): the buffers stay
            if b.stamp != 0 {
                let found = old
                    .get_mut(slot)
                    .and_then(|o| o.take_if(|o| o.stamp == b.stamp && o.id == b.id))
                    .or_else(|| {
                        self.spare
                            .iter()
                            .position(|o| o.stamp == b.stamp && o.id == b.id && o.slot == slot)
                            .map(|k| self.spare.remove(k))
                    });
                if let Some(o) = found {
                    let mut o = o;
                    if o.face_colors != b.face_colors {
                        let (base, parts) = split_by_face_colors(device, &self.body_layout, m, b.face_colors);
                        o.base = base;
                        o.parts = parts;
                        o.face_colors = b.face_colors.to_vec();
                    }
                    if o.color != b.color {
                        o.bind = uniform_bind(
                            device,
                            &self.body_layout,
                            [b.color[0], b.color[1], b.color[2], 1.0],
                        );
                        o.color = b.color;
                    }
                    self.bodies.push(o);
                    continue;
                }
            }
            let verts: Vec<Vertex> = (0..m.positions.len())
                .map(|i| Vertex {
                    pos: m.positions[i].to_array(),
                    normal: m.normals[i].to_array(),
                    id: 0,
                })
                .collect();
            // Face IDs are per triangle but vertices are not shared between faces, so the
            // ID can live on the vertex.
            let mut verts = verts;
            for (t, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
                let id = encode_pick(slot as u32, m.tri_face[t]);
                for &i in tri {
                    verts[i as usize].id = id;
                }
            }
            let mut lines: Vec<[f32; 3]> = Vec::new();
            let mut soft: Vec<[f32; 3]> = Vec::new();
            for e in &m.edges {
                let target = if e.smooth { &mut soft } else { &mut lines };
                for w in e.points.windows(2) {
                    target.push(w[0].to_array());
                    target.push(w[1].to_array());
                }
            }
            made += 1;
            let soft_empty = soft.is_empty();
            if soft_empty {
                soft.push([0.0; 3]);
            }
            let bind = uniform_bind(
                device,
                &self.body_layout,
                [b.color[0], b.color[1], b.color[2], 1.0],
            );
            let (base, parts) = split_by_face_colors(device, &self.body_layout, m, b.face_colors);
            self.bodies.push(GpuBody {
                id: b.id,
                stamp: b.stamp,
                slot,
                color: b.color,
                face_colors: b.face_colors.to_vec(),
                base,
                parts,
                vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("body vertices"),
                    contents: bytemuck::cast_slice(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("body indices"),
                    contents: bytemuck::cast_slice(&m.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count: m.indices.len() as u32,
                ebuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("body edges"),
                    contents: bytemuck::cast_slice(&lines),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                edge_count: lines.len() as u32,
                sbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("body smooth edges"),
                    contents: bytemuck::cast_slice(&soft),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                soft_count: if soft_empty { 0 } else { soft.len() as u32 },
                bind,
            });
        }
        // what was replaced is kept for a while (the last two), and what is not worth keeping is let go
        for o in old.into_iter().flatten() {
            if o.stamp != 0 && o.index_count > 3 * 100_000 {
                self.spare.push(o);
            }
        }
        while self.spare.len() > 2 {
            self.spare.remove(0);
        }
        // Slots refer to the position in `bodies`; keep a dense mapping.
        made
    }

    /// Body ID of a pick slot, in the order bodies were given to `set_bodies`
    /// (bodies with empty meshes are skipped, so slots are dense).
    pub fn slot_body(&self, slot: u32) -> Option<u64> {
        self.bodies.get(slot as usize).map(|b| b.id)
    }

    fn make_layer(&self, device: &wgpu::Device, p: &PreviewDraw) -> GpuPreview {
        let tri: Vec<[f32; 3]> = p.triangles.iter().map(|v| v.to_array()).collect();
        let lin: Vec<[f32; 3]> = p.lines.iter().map(|v| v.to_array()).collect();
        let mk = |data: &[[f32; 3]]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("overlay"),
                contents: if data.is_empty() {
                    &[0u8; 12]
                } else {
                    bytemuck::cast_slice(data)
                },
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        GpuPreview {
            tri_buf: mk(&tri),
            tri_count: tri.len() as u32,
            line_buf: mk(&lin),
            line_count: lin.len() as u32,
            tri_bind: uniform_bind(device, &self.body_layout, p.color),
            line_bind: uniform_bind(device, &self.body_layout, ink(p.line_color)),
            thick_buf: {
                let t: Vec<[f32; 3]> = p.thick.iter().map(|v| v.to_array()).collect();
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("thick lines"),
                    contents: if t.is_empty() {
                        &[0u8; 24]
                    } else {
                        bytemuck::cast_slice(&t)
                    },
                    usage: wgpu::BufferUsages::VERTEX,
                })
            },
            thick_count: (p.thick.len() / 2) as u32,
            thick_bind: uniform_bind(device, &self.body_layout, ink(p.thick_color)),
        }
    }

    /// Sets the surface of a result (None: nothing), drawn in place of the bodies that the frame hides. It is cut by the section like a body.
    pub fn set_result(&mut self, device: &wgpu::Device, result: Option<&ResultDraw>) {
        self.result = result.filter(|r| !r.indices.is_empty()).map(|r| {
            let verts: Vec<ResultVertex> = (0..r.positions.len())
                .map(|i| ResultVertex {
                    pos: r.positions[i],
                    mov: r.movements.get(i).copied().unwrap_or([0.0; 3]),
                    normal: r.normals.get(i).copied().unwrap_or([0.0; 3]),
                    color: r.colors.get(i).copied().unwrap_or([0.5; 3]),
                })
                .collect();
            GpuResult {
                vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("result vertices"),
                    contents: bytemuck::cast_slice(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("result indices"),
                    contents: bytemuck::cast_slice(&r.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                count: r.indices.len() as u32,
            }
        });
    }

    /// How many times the movement of the result is added to the places of its vertices (0: the part as it was; 1: as it is, a swing is a scale that goes between the two).
    pub fn set_result_scale(&mut self, scale: f32) {
        self.result_scale = scale;
    }

    /// Sets the Pull preview (drawn last).
    pub fn set_preview(&mut self, device: &wgpu::Device, preview: Option<&PreviewDraw>) {
        self.preview = preview.map(|p| self.make_layer(device, p));
    }

    /// Sets persistent overlay layers (sketch curves, region fills), drawn before the preview.
    pub fn set_layers(&mut self, device: &wgpu::Device, layers: &[PreviewDraw]) {
        self.layers = layers.iter().map(|p| self.make_layer(device, p)).collect();
    }

    /// The smoothing (samples per pixel: 4, 2 or 1) and the resolution of the drawing (1, 0.75 or 0.5 of the view) that the person chose (Settings). The program
    /// may go lower by itself when the graphics card has no memory (D177); a choice made here starts again from it.
    pub fn set_quality(&mut self, samples: u32, scale: f32) {
        let samples = if [1, 2, 4].contains(&samples) {
            samples
        } else {
            SAMPLES
        };
        let scale = scale.clamp(0.25, 1.0);
        self.want_samples = samples;
        self.want_scale = scale;
        self.fallback = 0;
        self.failed_full = None;
        self.samples = samples;
        self.scale = scale;
    }

    /// The smoothing and the resolution in use now, and whether the program lowered them by itself.
    pub fn quality(&self) -> (u32, f32, bool) {
        (self.samples, self.scale, self.fallback > 0)
    }

    /// What the program did about the memory of the graphics card since the last call (for the status line and the log).
    pub fn take_notices(&mut self) -> Vec<QualityNotice> {
        std::mem::take(&mut self.notices)
    }

    /// Bytes of the render targets of the view now.
    pub fn target_bytes(&self) -> u64 {
        self.target_bytes
    }

    /// Bytes of the memory of the graphics card that the program holds now (all its buffers and textures, as the graphics library counts them).
    pub fn gpu_bytes(device: &wgpu::Device) -> u64 {
        let c = device.get_internal_counters();
        (c.hal.buffer_memory.read().max(0) + c.hal.texture_memory.read().max(0)) as u64
    }

    /// One step lower (D177): fewer samples of the smoothing, then none, then a smaller resolution of the drawing. False: there is nothing lower.
    fn step_down(&mut self, device: &wgpu::Device) -> bool {
        let (samples, scale) = if self.samples > 1 {
            // 2 samples are not promised by every card (only 1 and 4 are): without the feature the step goes straight to none
            let two = self.samples == 4
                && device
                    .features()
                    .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
            (if two { 2 } else { 1 }, self.scale)
        } else if self.scale > 0.76 {
            (1, 0.75)
        } else if self.scale > 0.51 {
            (1, 0.5)
        } else {
            return false;
        };
        let mut samples = samples;
        if samples != self.pipes_samples {
            // a card that does not take this number of samples says so here: then none
            let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let pipes = Pipes::new(device, &self.shader, &self.scene_layout, samples);
            if pollster::block_on(invalid.pop()).is_some() && samples > 1 {
                samples = 1;
                self.pipes = Pipes::new(device, &self.shader, &self.scene_layout, 1);
            } else {
                self.pipes = pipes;
            }
            self.pipes_samples = samples;
        }
        self.samples = samples;
        self.scale = scale;
        self.fallback += 1;
        true
    }

    /// Makes the set of targets of `size` pixels with the smoothing in use. The errors of the graphics card (no memory, or a number of samples the card does not
    /// take) are caught here instead of making every later frame fail.
    fn make_target(
        &mut self,
        device: &wgpu::Device,
        size: [u32; 2],
        full: [u32; 2],
    ) -> Result<RenderTarget, String> {
        if self.simulate_target_failures > 0 {
            self.simulate_target_failures -= 1;
            return Err("Out of Memory (simulated)".into());
        }
        let samples = self.samples;
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let tex = |label, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let msaa = (samples > 1).then(|| {
            tex(
                "msaa color",
                COLOR_FORMAT,
                samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        let depth = tex(
            if samples > 1 { "msaa depth" } else { "depth" },
            DEPTH_FORMAT,
            samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let color = tex(
            "resolved color",
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let id_tex = tex(
            "ids",
            ID_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let id_depth = tex(
            "id depth",
            DEPTH_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let color_view = view(&color);
        let blit_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit bind"),
            layout: &self.blit_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.blit_params_buf.as_entire_binding(),
                },
            ],
        });
        let target = RenderTarget {
            size,
            full,
            samples,
            scale: self.scale,
            msaa_color: msaa.as_ref().map(view),
            depth: view(&depth),
            color,
            color_view,
            id_view: view(&id_tex),
            id_tex,
            id_depth: view(&id_depth),
            blit_bind,
        };
        let bad = pollster::block_on(invalid.pop());
        let short = pollster::block_on(oom.pop());
        match short.or(bad) {
            Some(e) => Err(e
                .to_string()
                .lines()
                .next()
                .unwrap_or("graphics error")
                .to_string()),
            None => Ok(target),
        }
    }

    /// Bytes of a set of targets: the smoothed colour and depth (4 bytes a sample), the resolved colour, the ids and their depth.
    fn bytes_of(size: [u32; 2], samples: u32) -> u64 {
        let px = u64::from(size[0]) * u64::from(size[1]);
        let smoothed = if samples > 1 { 2 * u64::from(samples) } else { 1 };
        px * 4 * (smoothed + 3)
    }

    /// Returns true if the target was (re)created. When the graphics card has no memory for it, the old set is let go first and the smoothing, then the
    /// resolution are lowered until it fits (D177: before, a maximised window got a target that was not there, and every frame failed until the size changed);
    /// what was done is told through [`Renderer::take_notices`].
    fn ensure_target(&mut self, device: &wgpu::Device, size: [u32; 2]) -> bool {
        let full = [size[0].max(1), size[1].max(1)];
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.full == full && t.samples == self.samples && t.scale == self.scale)
        {
            return false;
        }
        if self.target.is_none() && self.failed_full == Some(full) {
            // nothing fitted at this size: asked again when the size changes
            return false;
        }
        // the old set goes first, so that its memory is free for the new one
        self.target = None;
        self.target_bytes = 0;
        loop {
            let scaled = [
                ((full[0] as f32 * self.scale).round() as u32).max(1),
                ((full[1] as f32 * self.scale).round() as u32).max(1),
            ];
            match self.make_target(device, scaled, full) {
                Ok(t) => {
                    self.target_bytes = Self::bytes_of(scaled, self.samples);
                    self.target = Some(t);
                    self.failed_full = None;
                    return true;
                }
                Err(e) => {
                    let (was_samples, was_scale) = (self.samples, self.scale);
                    let stepped = self.step_down(device);
                    self.notices.push(QualityNotice {
                        size: full,
                        from: (was_samples, was_scale),
                        to: stepped.then_some((self.samples, self.scale)),
                        error: e,
                    });
                    if !stepped {
                        self.failed_full = Some(full);
                        return false;
                    }
                }
            }
        }
    }

    /// Draws the scene and the ID buffer into the offscreen target.
    /// `pick_at` is a pixel position (in target pixels) whose face ID should be read back.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame,
        pick_at: Option<[u32; 2]>,
    ) {
        self.advance_pick(device);
        // the quality chosen in Settings (set_quality) needs pipelines of its number of samples
        if self.pipes_samples != self.samples {
            let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let pipes = Pipes::new(device, &self.shader, &self.scene_layout, self.samples);
            if pollster::block_on(invalid.pop()).is_none() {
                self.pipes = pipes;
            } else {
                self.samples = 1;
                self.pipes = Pipes::new(device, &self.shader, &self.scene_layout, 1);
            }
            self.pipes_samples = self.samples;
        }
        let created = self.ensure_target(device, frame.size);
        let Some(tsize) = self.target.as_ref().map(|t| t.size) else {
            // no memory for any target: nothing is drawn (the view stays empty, without an error in every frame)
            return;
        };
        let pick_at = pick_at.map(|[x, y]| [(x as f32 * self.scale) as u32, (y as f32 * self.scale) as u32]);
        let ids_needed = frame.render_ids || created || std::mem::take(&mut self.ids_dirty);
        let aspect = frame.size[0].max(1) as f32 / frame.size[1].max(1) as f32;
        let vp = frame.camera.view_proj(aspect);
        let grid = frame.grid.unwrap_or(GridPlane {
            origin: Vec3::ZERO,
            u: Vec3::X,
            v: Vec3::Y,
        });
        // sorted, so that the shader finds an id by halving
        let mut sel = [0u32; SELECTED_MAX];
        let mut ids: Vec<u32> = frame.selected.clone();
        ids.sort_unstable();
        ids.dedup();
        let n = ids.len().min(SELECTED_MAX);
        sel[..n].copy_from_slice(&ids[..n]);
        let mut marks = [0u32; 16];
        for (m, (slot, kind)) in marks.iter_mut().zip(frame.body_marks.iter()) {
            *m = (slot + 1) | (kind << 24);
        }
        let g = Globals {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            eye: frame.camera.eye().extend(1.0).to_array(),
            hover: frame.hover,
            selected_count: n as u32,
            pad: [0; 2],
            selected: sel,
            body_marks: marks,
            grid_step: {
                let (minor, major) = frame.grid_levels.unwrap_or_else(|| {
                    let s = crate::camera::grid_step(frame.camera.distance);
                    (s, s * 10.0)
                });
                // The grid is visible far beyond the model: the reach follows the camera distance and the model size.
                let reach = (frame.camera.distance * 40.0).max(frame.scene_radius * 30.0);
                [minor, reach, major, 0.0]
            },
            grid_o: grid.origin.extend(0.0).to_array(),
            grid_u: grid.u.extend(0.0).to_array(),
            grid_v: grid.v.extend(0.0).to_array(),
            viewport: [tsize[0] as f32, tsize[1] as f32, 3.0, 0.0],
            grid_col: {
                let c = grid_colors(background_lightness());
                [c.0[0], c.0[1], c.0[2], 0.0]
            },
            x_col: {
                let c = grid_colors(background_lightness());
                [c.1[0], c.1[1], c.1[2], 0.0]
            },
            y_col: {
                let c = grid_colors(background_lightness());
                [c.2[0], c.2[1], c.2[2], 0.0]
            },
            clip: frame.clip.unwrap_or([0.0; 4]),
            opts: [
                if frame.clip.is_some() { 1.0 } else { 0.0 },
                if frame.xray || !frame.xray_bodies.is_empty() {
                    if frame.xray_alpha > 0.0 {
                        frame.xray_alpha.clamp(0.02, 1.0)
                    } else {
                        0.2
                    }
                } else {
                    1.0
                },
                if frame.xray || !frame.xray_bodies.is_empty() {
                    0.62f32.max(if frame.xray_alpha > 0.0 {
                        frame.xray_alpha.clamp(0.02, 1.0)
                    } else {
                        0.0
                    })
                } else {
                    1.0
                },
                if frame.clip.is_some() { 1.0 } else { 0.0 },
            ],
        };
        queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&g));
        queue.write_buffer(&self.blit_params_buf, 0, bytemuck::cast_slice(&blit_params()));
        queue.write_buffer(
            &self.result_buf,
            0,
            bytemuck::cast_slice(&[self.result_scale, 0.0, 0.0, 0.0]),
        );
        // the Z axis in both directions, as the X and Y axes of the grid (D178: it went up from the origin only)
        let zlen = frame.camera.distance * 0.35;
        queue.write_buffer(
            &self.zaxis_buf,
            0,
            bytemuck::cast_slice(&[[0.0f32, 0.0, -zlen], [0.0, 0.0, zlen]]),
        );

        let t = self.target.as_ref().expect("target");

        // Colour pass
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    // without smoothing the scene goes straight into the colour that is shown (D177)
                    view: t.msaa_color.as_ref().unwrap_or(&t.color_view),
                    depth_slice: None,
                    resolve_target: t.msaa_color.as_ref().map(|_| &t.color_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear({
                            let c = background_color();
                            wgpu::Color {
                                r: c[0] as f64,
                                g: c[1] as f64,
                                b: c[2] as f64,
                                a: 1.0,
                            }
                        }),
                        store: if t.msaa_color.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            for b in self
                .bodies
                .iter()
                .filter(|b| !frame.hidden_bodies.contains(&b.id))
            {
                pass.set_pipeline(if frame.xray || frame.xray_bodies.contains(&b.id) {
                    &self.pipes.mesh_xray
                } else {
                    &self.pipes.mesh
                });
                pass.set_bind_group(1, &b.bind, &[]);
                pass.set_vertex_buffer(0, b.vbuf.slice(..));
                match &b.base {
                    None => {
                        pass.set_index_buffer(b.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..b.index_count, 0, 0..1);
                    }
                    Some((ib, n)) => {
                        if *n > 0 {
                            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..*n, 0, 0..1);
                        }
                        // the faces that have a colour of their own
                        for part in &b.parts {
                            if part.count > 0 {
                                pass.set_bind_group(1, &part.bind, &[]);
                                pass.set_index_buffer(part.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                                pass.draw_indexed(0..part.count, 0, 0..1);
                            }
                        }
                    }
                }
            }
            if let Some(r) = &self.result {
                pass.set_pipeline(&self.pipes.result);
                pass.set_bind_group(1, &self.result_bind, &[]);
                pass.set_vertex_buffer(0, r.vbuf.slice(..));
                pass.set_index_buffer(r.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..r.count, 0, 0..1);
            }
            pass.set_pipeline(&self.pipes.line);
            pass.set_bind_group(1, &self.edge_bind, &[]);
            for b in self
                .bodies
                .iter()
                .filter(|b| !frame.hidden_bodies.contains(&b.id))
            {
                if b.edge_count > 0 {
                    pass.set_vertex_buffer(0, b.ebuf.slice(..));
                    pass.draw(0..b.edge_count, 0..1);
                }
            }
            pass.set_bind_group(1, &self.soft_bind, &[]);
            for b in self
                .bodies
                .iter()
                .filter(|b| !frame.hidden_bodies.contains(&b.id))
            {
                if b.soft_count > 0 {
                    pass.set_vertex_buffer(0, b.sbuf.slice(..));
                    pass.draw(0..b.soft_count, 0..1);
                }
            }
            pass.set_bind_group(1, &self.zaxis_bind, &[]);
            pass.set_vertex_buffer(0, self.zaxis_buf.slice(..));
            pass.draw(0..2, 0..1);
            // Grid last, depth-tested, so bodies hide it.
            pass.set_pipeline(&self.pipes.grid);
            pass.set_bind_group(1, &self.edge_bind, &[]);
            pass.draw(0..3, 0..1);
            for p in self.layers.iter().chain(self.preview.iter()) {
                if p.thick_count > 0 {
                    pass.set_pipeline(&self.pipes.thick);
                    pass.set_bind_group(1, &p.thick_bind, &[]);
                    pass.set_vertex_buffer(0, p.thick_buf.slice(..));
                    pass.draw(0..6, 0..p.thick_count);
                }
                if p.tri_count > 0 {
                    pass.set_pipeline(&self.pipes.prev_tri);
                    pass.set_bind_group(1, &p.tri_bind, &[]);
                    pass.set_vertex_buffer(0, p.tri_buf.slice(..));
                    pass.draw(0..p.tri_count, 0..1);
                }
                if p.line_count > 0 {
                    pass.set_pipeline(&self.pipes.line_free);
                    pass.set_bind_group(1, &p.line_bind, &[]);
                    pass.set_vertex_buffer(0, p.line_buf.slice(..));
                    pass.draw(0..p.line_count, 0..1);
                }
            }
        }

        // ID pass (only when the camera, scene or viewport changed)
        if ids_needed {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ids"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.id_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.id_depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipes.id);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            for b in &self.bodies {
                pass.set_bind_group(1, &b.bind, &[]);
                pass.set_vertex_buffer(0, b.vbuf.slice(..));
                pass.set_index_buffer(b.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..b.index_count, 0, 0..1);
            }
        }

        // Pick readback (one pixel). Only one read-back may be in flight.
        if let (Some([x, y]), PickState::Idle) = (pick_at, &self.pick_state) {
            if x < t.size[0] && y < t.size[1] {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: &t.id_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &self.pick_buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(256),
                            rows_per_image: Some(1),
                        },
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
                self.pick_state = PickState::Copied;
                self.pick_serial += 1;
            }
        }
    }

    /// Moves the pick read-back state machine forward. Call once per frame.
    fn advance_pick(&mut self, device: &wgpu::Device) {
        let mut waited_more: Option<(Arc<AtomicU32>, u32)> = None;
        match &self.pick_state {
            PickState::Copied => {
                // The copy was submitted with the previous frame; request the mapping now.
                let flag = Arc::new(AtomicU32::new(MAP_PENDING));
                let f2 = flag.clone();
                self.pick_buf.slice(..4).map_async(wgpu::MapMode::Read, move |r| {
                    f2.store(if r.is_ok() { 0 } else { MAP_FAILED }, Ordering::SeqCst);
                });
                self.pick_state = PickState::Mapping(flag, 0);
                let _ = device.poll(wgpu::PollType::Poll);
            }
            PickState::Mapping(flag, waited) => {
                let _ = device.poll(wgpu::PollType::Poll);
                let v = flag.load(Ordering::SeqCst);
                if v == 0 {
                    {
                        if let Ok(data) = self.pick_buf.slice(..4).get_mapped_range() {
                            self.pick_result = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                        }
                    }
                    self.pick_buf.unmap();
                    self.pick_state = PickState::Idle;
                } else if v == MAP_FAILED {
                    self.pick_state = PickState::Idle;
                } else {
                    waited_more = Some((flag.clone(), *waited));
                }
            }
            PickState::Idle => {}
        }
        // A read-back that does not finish (a graphics driver that is behind, a very slow frame) is given up after a few frames: the window keeps
        // drawing for as long as one is running, and the next pick starts again.
        if let Some((flag, waited)) = waited_more {
            if waited >= 8 {
                self.pick_buf.unmap();
                self.pick_state = PickState::Idle;
            } else {
                self.pick_state = PickState::Mapping(flag, waited + 1);
            }
        }
    }

    /// Latest completed pick (face ID under the requested pixel, or `ID_NONE`).
    pub fn pick_result(&self) -> u32 {
        self.pick_result
    }
    /// The number of read-backs started so far.
    pub fn pick_serial(&self) -> u64 {
        self.pick_serial
    }
    /// True while a read-back is in flight (the app should keep repainting).
    pub fn pick_busy(&self) -> bool {
        !matches!(self.pick_state, PickState::Idle)
    }

    /// Draws the offscreen colour into a host render pass (set its viewport first).
    pub fn blit(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(t) = &self.target {
            pass.set_pipeline(&self.blit_pipe);
            pass.set_bind_group(0, &t.blit_bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Renders one frame and waits until the GPU has finished it (for benchmarks; no read-back).
    pub fn render_and_wait(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
    ) -> Result<(), RenderError> {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("bench") });
        self.render(device, queue, &mut enc, frame, None);
        queue.submit([enc.finish()]);
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| RenderError::Device(format!("{e:?}")))
    }

    /// Renders one frame headlessly and returns RGBA8 pixels (`size.x * size.y * 4`).
    pub fn render_to_rgba(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
    ) -> Result<Vec<u8>, RenderError> {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen"),
        });
        self.render(device, queue, &mut enc, frame, None);
        let t = self
            .target
            .as_ref()
            .ok_or_else(|| RenderError::Device("the graphics card has no memory for the picture".into()))?;
        let [w, h] = t.size;
        let row = (w * 4).next_multiple_of(256);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &t.color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Device(format!("{e:?}")))?;
        rx.recv()
            .map_err(|e| RenderError::Device(e.to_string()))?
            .map_err(|e| RenderError::Device(e.to_string()))?;
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| RenderError::Device(e.to_string()))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            out.extend_from_slice(&data[(y * row) as usize..(y * row + w * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        Ok(out)
    }

    /// Reads back the whole ID buffer headlessly (for tests): one `u32` per pixel.
    pub fn read_ids(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
    ) -> Result<Vec<u32>, RenderError> {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ids") });
        self.render(device, queue, &mut enc, frame, None);
        let t = self
            .target
            .as_ref()
            .ok_or_else(|| RenderError::Device("the graphics card has no memory for the picture".into()))?;
        let [w, h] = t.size;
        let row = (w * 4).next_multiple_of(256);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("id readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &t.id_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Device(format!("{e:?}")))?;
        rx.recv()
            .map_err(|e| RenderError::Device(e.to_string()))?
            .map_err(|e| RenderError::Device(e.to_string()))?;
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| RenderError::Device(e.to_string()))?;
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let o = (y * row + x * 4) as usize;
                out.push(u32::from_le_bytes([
                    data[o],
                    data[o + 1],
                    data[o + 2],
                    data[o + 3],
                ]));
            }
        }
        drop(data);
        buf.unmap();
        Ok(out)
    }
}

/// Encodes RGBA8 pixels as PNG.
pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, RenderError> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc
            .write_header()
            .map_err(|e| RenderError::Image(e.to_string()))?;
        wr.write_image_data(rgba)
            .map_err(|e| RenderError::Image(e.to_string()))?;
    }
    Ok(out)
}

#[allow(dead_code)]
fn _unused(_: Mat4) {}

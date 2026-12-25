// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
use crate::exportdialog::{DialogAction, ExportDialog};
use crate::graphics;
use crate::i18n::{self, parse_num, tr, trf, trn};
use crate::icons::{self, Help};
use crate::logging::{self, log};
use crate::settings::Settings;
use crate::sketchmode::{SkTool, SketchMode, Snap, SnapLabel};
use crate::theme;
use crate::viewport::{Resources, ViewportCb};
use crate::worker::{Done, MeshEntry, StlParams, Work, Worker};
use eframe::egui::{self, Color32, Key, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use eframe::egui_wgpu;
use glam::Vec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, EntityId, PlaneDef, Region, SnapKind};
use rolidium_doc::{BodyId, Command, Document, ItemId, PullItem, PullMode, SketchId, SketchTarget};
use rolidium_kernel::{DVec3, FaceId, FaceKind};
use rolidium_render::{
    blocked_preview, decode_pick, encode_pick, face_boundary, fill_layer, grid_levels, pull_preview,
    region_geometry, region_pull_preview, sketch_lines, Camera, Frame, GridPlane, PreviewDraw, RegionGeom,
    StandardView, ID_NONE,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

mod analysis_ui;
mod analysis_view;
mod axislabels;
mod bench;
mod bgask;
mod bodydims;
mod boxselect;
mod busy;
mod checks;
mod clipboard;
mod combinetool;
mod computer_window;
mod curvetools;
mod dock;
mod edgeedit;
mod edgepull;
mod editbench;
mod feedback;
mod files;
mod filltool;
mod gfx;
mod gridlabels;
mod guide_ui;
mod history;
mod holetool;
mod jointool;
mod linktool;
mod live;
mod lofttool;
mod measuretool;
mod meshops;
mod meshtool;
mod movetool;
mod multicircle;
mod panel;
mod pick;
mod pickcache;
mod planeat;
mod planemove;
mod planepick;
mod planesection;
mod probe;
mod properties;
mod pullarrow;
mod quicksketch;
mod record;
mod remesh;
mod replay;
mod revolve;
mod roundpull;
mod samesketch;
mod selftest;
mod shapedrag;
mod shapemove;
mod shapetool;
mod shelltool;
mod sketchcopy;
mod snap;
mod sources;
mod splinetool;
mod texttool;
mod toolbar;
mod trimtool;
mod updates;
mod viewanim;
mod viewmodes;
pub use bench::Bench;
use edgepull::EdgePrev;
#[cfg(unix)]
pub use files::write_autosave;
use files::Pending;
use panel::DimPanel;
use pick::Obj;
use selftest::SelfTest;
use snap::{Candidate, SnapTarget, UpTo};

/// The keys held when the primary button was let go in this frame (a click), else the keys held now. In a long frame the release of the button and the release of Ctrl
/// come in one batch, and the state at the end of the frame already says that Ctrl is up: a Ctrl + click then counted as a plain click.
fn click_modifiers(ui: &egui::Ui) -> egui::Modifiers {
    ui.input(|i| {
        i.events
            .iter()
            .rev()
            .find_map(|e| match e {
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or(i.modifiers)
    })
}

/// A signed distance for display, e.g. `+5` or `-2.5`.
fn fmt_signed(v: f64) -> String {
    let v = if v.abs() < 5e-4 { 0.0 } else { v };
    let s = fmt_num(v);
    if v > 0.0 {
        format!("+{s}")
    } else {
        s
    }
}

/// Tangent-chain results per (revision, body, selected edges, chamfer).
type ChainCache = std::collections::HashMap<(u64, BodyId, Vec<u32>, bool), Vec<u32>>;

/// What the right-click menu in the viewport applies to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CtxTarget {
    Entity(SketchId, EntityId),
    Region(SketchId, usize),
    Body(BodyId),
    Edge(BodyId, u32),
}

/// Name of a base plane (XY, XZ, YZ) or a general one.
fn plane_name(p: &PlaneDef) -> &'static str {
    let n = p.normal;
    if n.z.abs() > 0.999 {
        "XY"
    } else if n.y.abs() > 0.999 {
        "XZ"
    } else if n.x.abs() > 0.999 {
        "YZ"
    } else {
        "?"
    }
}

/// Where a sketch lies, for the tree: a face of a body (with the name of the body), a base plane, a base plane moved along its normal, or a plane tilted from the nearest base plane.
fn plane_text(p: &PlaneDef, on_body: Option<&str>) -> String {
    if let Some(body) = on_body {
        return trf("on a face of {}", &[body.to_string()]);
    }
    let n = p.normal.normalize_or_zero();
    // the base plane that the plane is nearest to: the axis that its normal is closest to
    let (axis, name, along) = [
        (DVec3::Z, "XY", n.z),
        (DVec3::Y, "XZ", n.y),
        (DVec3::X, "YZ", n.x),
    ]
    .into_iter()
    .max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()))
    .unwrap_or((DVec3::Z, "XY", 1.0));
    if along.abs() > 0.999_999 {
        let offset = p.origin.dot(axis);
        return if offset.abs() < 1e-6 {
            trf("on {}", &[name.to_string()])
        } else {
            trf(
                "on {} moved by {} mm",
                &[
                    name.to_string(),
                    format!(
                        "{}{}",
                        if offset > 0.0 { "+" } else { "-" },
                        fmt_num(offset.abs())
                    ),
                ],
            )
        };
    }
    let tilt = along.abs().clamp(-1.0, 1.0).acos().to_degrees();
    trf(
        "on a plane tilted {}° from {}",
        &[fmt_num((tilt * 10.0).round() / 10.0), name.to_string()],
    )
}

/// A number for display: up to three decimals, no trailing zeros.
fn fmt_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Pull,
    Move,
    Combine,
    Loft,
    Sweep,
    Helix,
    Measure,
    Fill,
    Join,
    Pattern,
    Mirror,
    Shell,
    Text,
    Hole,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PullKind {
    Face { body: BodyId, face: u32 },
    Region { sketch: SketchId, idx: usize },
    Edges { body: BodyId },
}

struct PullState {
    kind: PullKind,
    normal: Vec3,
    origin: DVec3,
    geom: Option<RegionGeom>,
    start: Pos2,
    /// Screen direction (unit) of the normal and pixels per millimetre along it.
    axis_dir: Vec2,
    px_per_mm: f32,
    d_mouse: f32,
    typed: String,
    dragging: bool,
    /// Edge indices for `PullKind::Edges`.
    edges: Vec<u32>,
    /// Planes and vertices the distance can snap to, and the one it is attached to now.
    cands: Vec<Candidate>,
    snap: Option<SnapTarget>,
    /// The faces and regions that are pulled together (more than one, the first is `kind`); empty for a pull of one.
    group: Vec<PullItem>,
    /// A round face (a hole, a pin or a round) is pulled: what its radius is and how it changes.
    round: Option<roundpull::RoundPull>,
}

/// "Up to": waiting for a click on the target the face should be pulled to.
struct UpToState {
    kind: PullKind,
    origin: DVec3,
    normal: Vec3,
    /// The other faces and regions that are selected together with the first: each of them goes up to the target along its own normal.
    others: Vec<UpToItem>,
}

/// One of the faces or regions that "Up to" takes to the target.
#[derive(Clone, Copy)]
struct UpToItem {
    kind: PullKind,
    origin: DVec3,
    normal: Vec3,
}

impl PullState {
    fn distance(&self) -> f32 {
        parse_num(&self.typed)
            .map(|v| v as f32)
            .unwrap_or(if self.typed.is_empty() { self.d_mouse } else { 0.0 })
    }
}

/// A movement of less than this many physical pixels between the press and the release of the button is a click.
pub(crate) const SKETCH_CLICK_PX: f32 = 4.0;

struct Status {
    text: String,
    error: bool,
    /// A button after the message (D178): its label and the command it makes ("Align to the edge", "Delete also Body 3"). Any new message takes it away.
    action: Option<(String, rolidium_doc::Command)>,
}

struct PendingPull {
    body: BodyId,
    origin: DVec3,
    normal: Vec3,
    distance: f64,
}

#[derive(PartialEq)]
enum Busy {
    No,
    Command,
    Meshes,
    Export,
    /// Opening, saving or reading a file.
    File,
}

/// Cached regions of one sketch with their 3D geometry.
/// What the cache of `edges_at_body_joint` was made for: the revision, the body and its edges.
type JointKey = (u64, BodyId, Vec<u32>);

struct SketchRegions {
    id: SketchId,
    plane: PlaneDef,
    regions: Vec<Region>,
    geoms: Vec<RegionGeom>,
}

/// A diagnostics zip being written on another thread: the result appears in the slot when it is done.
/// What the status bar shows about the graphics: (the name of the card, the label "software drawing"). In the presentation mode
/// (`ROLIDIUM_PRESENTATION=1`, a help for pictures of the window) both are left out; nothing else changes.
pub(crate) fn status_labels(presentation: bool, software: bool) -> (bool, bool) {
    (!presentation, software && !presentation)
}

/// Whether the environment asks for the presentation mode.
pub(crate) fn presentation_env() -> bool {
    std::env::var("ROLIDIUM_PRESENTATION").is_ok_and(|v| v == "1")
}

type DiagnosticsJob = std::sync::Arc<std::sync::Mutex<Option<Result<std::path::PathBuf, String>>>>;

/// The view and the screen boxes of the edges of one mesh made for it.
type EdgeScreen = ((Camera, u32, u32), Arc<Vec<Option<[f32; 4]>>>);
/// What a thread that looks for the edges a round also treats was asked: (revision, body, edges, chamfer).
type ChainKey = (u64, BodyId, Vec<u32>, bool);
/// The question and the answer (the edges that are treated too).
type ChainAnswer = (ChainKey, Vec<u32>);

/// The way a region was last found to go when pulled in: sketch, region, revision of the document, mode, and -1 or 1 (see `effective_distance`).
type RegionWay = (SketchId, usize, u64, PullMode, f64);
/// The key of the cached colour of the preview of a region: the sketch, the region, the revision of the document, the mode and the distance (its bits).
/// The points of the bodies in the plane of a sketch: the stamp of the meshes, the plane (bits), the points.
type BodyPoints = (u64, [u64; 6], Vec<(DVec2, SnapKind)>);
type RegionAddsKey = (SketchId, usize, u64, PullMode, u32);

/// See [`App::tool_mark`].
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ToolMark {
    tool: Tool,
    sketch: bool,
    plane: bool,
    pulling: bool,
}

pub struct App {
    doc: Document,
    worker: Worker,
    busy: Busy,
    pending: Option<PendingPull>,
    /// A command that edits a body made by a link, waiting for the answer: (command, link, link name, body name).
    derived_ask: Option<(Command, rolidium_doc::LinkId, String, String)>,
    /// The merge that was refused because the bodies do not touch exactly: the command with the tolerance that would make it work, the gap (mm), the question that is asked.
    combine_ask: Option<(Command, f64, String)>,
    /// The last merge that was sent, for the question about the tolerance.
    combine_sent: Option<Command>,
    /// The command to run once the link is removed.
    after_unlink: Option<Command>,
    /// Why the path of a tangent join cannot be shown (the profiles are too close for their size): said in the panel of the Loft tool.
    loft_path_note: Option<String>,
    /// A snapshot for the agent is being taken with the section on: its camera looks at the whole cut.
    snapshot_section_view: bool,
    /// The clipboard of the program (Ctrl+C): bodies to paste, also into another document.
    clip: Option<clipboard::Clip>,
    /// The line for the clipboard of the system after Ctrl+C of bodies, put there at the start of the next frame.
    clip_text: Option<String>,
    /// A step of copies was sent: the bodies that were there before it (the new ones are marked when it is done).
    select_copies: Option<Vec<BodyId>>,
    meshes: Arc<Vec<MeshEntry>>,
    scene_radius_cache: (usize, f32),
    meshes_changed: bool,
    camera: Camera,
    tool: Tool,
    selection: Vec<(BodyId, u32)>,
    region_sel: Option<(SketchId, usize)>,
    hover_id: u32,
    hover_region: Option<(SketchId, usize)>,
    /// The face under the pointer in 3D mode (for the hint of the Pull: what a drag pulls, D178).
    pull_hover_face: Option<(BodyId, u32)>,
    pull: Option<PullState>,
    preview: Option<PreviewDraw>,
    preview_changed: bool,
    sk: Option<SketchMode>,
    regions: Vec<SketchRegions>,
    regions_rev: u64,
    layers_changed: bool,
    /// What the temporary drawings (previews, helper lines) depended on in the last frame: when it changes they are drawn again.
    layers_sig: u64,
    /// The Shell tool and the Text tool.
    shell: shelltool::ShellUi,
    /// The X-ray view and the section (only the picture changes).
    xray: bool,
    /// Bodies that are shown half transparent, each one alone (the right button menu of a body).
    xray_bodies: std::collections::BTreeSet<BodyId>,
    /// How many bodies the Measure tool shows a shadow for (the scripted tests read it).
    measure_shadows: usize,
    /// How clear the X-ray is: 0 solid, 1 invisible (0.8 by default; the right button menu and the tool `set_xray` change it).
    xray_transparency: f32,
    section: viewmodes::SectionUi,
    text: texttool::TextUi,
    hole: holetool::HoleUi,
    spline: splinetool::SplineUi,
    shapes: shapetool::ShapeUi,
    /// The section Shapes does not fit beside the buttons of the top bar: it has a row of its own (D170).
    shapes_row: bool,
    /// How many vertices of curves the last uploaded layers hold (for the self-test: what is drawn must match the document).
    drawn_curve_vertices: usize,
    /// The line vertices of the blue preview of a pattern of sketch shapes that were drawn last (the probe and the tests read it).
    drawn_sk_preview: usize,
    status: Status,
    adapter: String,
    adapter_software: bool,
    adapter_description: String,
    diagnostics_saved: Option<std::path::PathBuf>,
    /// What the status bar showed in the last frame: (the name of the graphics card, the label of software drawing). For the self test.
    status_shows: (bool, bool),
    /// The self test sets this instead of the environment variable.
    presentation_override: Option<bool>,
    diagnostics_job: Option<DiagnosticsJob>,
    diagnostics_error: Option<String>,
    started: Instant,
    first_frame_done: bool,
    exit_after_first_frame: bool,
    /// `--measure-start` with ROLIDIUM_MEASURE_VIEW set: frame times while the view turns (frames, durations, last frame).
    measure_view: Option<(usize, Vec<f64>, Instant)>,
    measure_started: Option<Instant>,
    first_frame_ms_value: f64,
    last_pointer: Option<Pos2>,
    render_state: egui_wgpu::RenderState,
    fitted: bool,
    selftest: Option<SelfTest>,
    /// A part of the test of the computer that this window makes (R4-2).
    computer: Option<Box<computer_window::ComputerPart>>,
    preview_ms: f32,
    show_debug: bool,
    last_op_ms: Option<f32>,
    frame_ms: f32,
    /// The longest work of one frame since the probe was read (the smoothed number hides a single slow frame).
    work_peak: std::cell::Cell<f32>,
    /// Smoothed work of the window per frame in ms: the whole `ui`, the viewport, and the part of it that finds what is under the pointer.
    work_ms: [f32; 3],
    last_ui_ms: std::rc::Rc<std::cell::Cell<f32>>,
    /// How long the frame waited for the ceiling of the frame rate (inside `ui`, so it is in `last_ui_ms`, but it is no work).
    last_pace_ms: f32,
    last_work_log: Instant,
    fps_smooth: f32,
    /// Why the view asked for the next frame: the pointer moved, a pick read-back is running (for the diagnostic panel).
    repaint_why: (bool, bool, bool, bool),
    /// When the next frame may start (the software ceiling of the frame rate).
    frame_deadline: Option<Instant>,
    /// A pick read-back is due (the pointer or the picture changed since the last one).
    pick_dirty: bool,
    /// The number of read-backs the renderer had started at the last frame.
    pick_serial: u64,
    /// The size of the diagnostic panel in the last frame (to put it into the corner).
    diag_size: Vec2,
    last_frame: Instant,
    backend: String,
    bench: Option<Bench>,
    edit_bench: Option<editbench::EditBench>,
    viewport_rect: Rect,
    hover_obj: Option<Obj>,
    /// `ROLIDIUM_HOVER_TRACE`: the file the window test of the highlight reads.
    hover_trace: Option<std::path::PathBuf>,
    /// A hole or a pin that is being dragged on its face (Select tool), with its live distances to the edges.
    hole_drag: Option<edgeedit::HoleDrag>,
    /// When D last left a sketch (a second D at once is the same tap twice and does not start the Hole tool).
    left_sketch_by_d: Option<std::time::Instant>,
    /// `ROLIDIUM_ASYNC_PICK=1`: what is under the pointer comes only from the read-back of the graphics card, as it did before 0.2.2 (a diagnostic switch for the tests).
    async_pick_only: bool,
    /// The presses and releases of the primary button with what was under the pointer (only with the probe).
    click_log: Vec<String>,
    click_total: u64,
    /// The pick ID found on the processor in this frame (see `cpu_pick_id`), if any.
    sync_pick: Option<u32>,
    /// A shape of a sketch that is being dragged.
    shape_drag: Option<shapedrag::ShapeDrag>,
    /// A drag of whole shapes (a shape of several pieces, several selected shapes: D168).
    shapes_move: Option<shapemove::ShapesMove>,
    /// The fields of the tool Move in a sketch (M).
    sk_move: shapemove::SketchMoveUi,
    /// What the menu of a sketch in the tree asked for (copy, duplicate, paste), done after the tree is drawn.
    sketch_clip_req: Option<(sketchcopy::SketchClipAct, SketchId)>,
    /// A hole that was moved and is to be selected again when the move is done.
    reselect: Option<edgeedit::HoleTarget>,
    /// Where the button went down in the sketch mode, and whether that placed the first point of a shape.
    sk_press: Option<(Pos2, bool)>,
    /// Where the right button went down in the sketch (a click is a release within 4 physical pixels).
    sk_press_right: Option<Pos2>,
    /// The right button was used while a shape was drawn (to multiply a circle or to stop): no context menu for it.
    no_ctx_menu: bool,
    /// The probe for the scripted window tests (`ROLIDIUM_PROBE`).
    probe: Option<probe::Probe>,
    /// The last pick under the pointer made on the processor: how long it took (ms), whether the hierarchy of boxes was used, and how many were made.
    pick_stats: std::cell::Cell<(f32, bool, u64)>,
    /// Triangle meshes (STL): the import dialog and the search for walls and holes.
    mesh_ui: meshtool::MeshUi,
    /// A mesh that is shown and is not a body (the result of a simplification, the stretched mesh).
    preview_mesh: Option<meshops::PreviewMesh>,
    simplify: meshops::SimplifyUi,
    stretch: meshops::StretchUi,
    /// The size of the selected body, typed in a click.
    body_dims: bodydims::BodyDimsUi,
    /// A drawing tool was chosen in the 3D view: the face to draw on is being chosen (the sketch starts at the click).
    quick_tool: Option<SkTool>,
    /// The place of the click in the model, for the first point of the shape: the point is put there as soon as the sketch has its snaps. (The place on the screen is no good for it:
    /// the view has begun to turn by then, by a lot when a frame is slow, R4-2.)
    quick_first: Option<DVec3>,
    /// When a command was last refused by `submit` (the reason is on the status line).
    refused_at: Option<Instant>,
    probe_widgets: std::cell::RefCell<Vec<(String, Rect)>>,
    entity_sel: Option<(SketchId, EntityId)>,
    edge_sel: Vec<(BodyId, u32)>,
    body_sel: Option<BodyId>,
    checks: checks::CheckUi,
    analysis: analysis_ui::AnalysisUi,
    /// The body whose row the list on the right was last scrolled to.
    tree_seen: Option<BodyId>,
    update: updates::UpdateState,
    feedback: feedback::Feedback,
    /// The graphics adapter of the window (for the summary of the diagnostics).
    gpu: crate::diagnose::GpuFacts,
    /// For the self test: the row of the body picked last: (body, marked in the list, drawn inside the visible part of the list) and how far the list is scrolled.
    tree_probe: (Option<BodyId>, bool, bool),
    tree_scroll_y: f32,
    settings: Settings,
    export: ExportDialog,
    help: Help,
    dim: DimPanel,
    edge_chamfer: bool,
    edge_size_text: String,
    edge_prev: EdgePrev,
    body_override: Option<Arc<Vec<MeshEntry>>>,
    stats_ticket: u64,
    last_cam: Camera,
    last_size: [u32; 2],
    pull_mode: PullMode,
    up_to: Option<UpToState>,
    settings_open: bool,
    grid_text: String,
    last_error_tone: Instant,
    /// After editing a round or chamfer its face is selected again, so it can be edited again.
    reselect_blend: Option<BodyId>,
    sketch_sel: Option<SketchId>,
    move_sel: Vec<BodyId>,
    region_multi: Vec<(SketchId, usize)>,
    /// The circles that were just drawn together (the copies of the right button): their regions are selected when the regions are made again, so that P pulls all of them.
    select_discs: Option<(PlaneDef, Vec<(DVec2, f64)>)>,
    /// The rectangle of the box selection that is being dragged.
    box_sel: Option<boxselect::BoxSel>,
    /// The shapes of a sketch that are selected together (the rectangle, Ctrl); `entity_sel` is the last of them.
    entity_multi: Vec<(SketchId, EntityId)>,
    /// The holes of a pattern of a hole (the body and the diameter): they are selected when the pattern is made.
    select_holes: Option<(BodyId, f64)>,
    sel_order: Vec<rolidium_doc::LoftRef>,
    plane_move: Option<planemove::PlaneMove>,
    /// The sketch plane in the view: its surface and its cut through the bodies (D169).
    plane_section: planesection::PlaneSection,
    /// The field Offset of the sketch plane has the keyboard (the arrow of the plane is shown).
    offset_focused: bool,
    /// The tool Sketch plane (key N).
    plane_at: Option<planeat::PlaneAt>,
    docks: dock::Docks,
    loft: lofttool::LoftUi,
    line3: curvetools::Line3,
    helix: curvetools::HelixUi,
    sweep: curvetools::SweepUi,
    curve_cache: curvetools::CurveCache,
    curve_sel: Option<rolidium_doc::CurveId>,
    /// The fields of the helix in the Selection panel: the curve, the texts, and the numbers they were made from.
    curve_edit: (Option<rolidium_doc::CurveId>, Vec<String>, [f64; 5]),
    /// Which of height, pitch and turns the Selection panel calculates for a helix of a face (0 height, 1 pitch, 2 turns)
    curve_solve: u8,
    measure: measuretool::MeasureUi,
    view_anim: Option<viewanim::ViewAnim>,
    view_before_sketch: Option<rolidium_render::Camera>,
    /// Text of the density field while it is being typed, per body.
    density_text: std::collections::HashMap<BodyId, String>,
    busy_since: Option<Instant>,
    /// Since when something has been working (for the tone of a long operation), and whether the person cancelled it.
    long_since: Option<Instant>,
    long_silent: bool,
    /// How many times the tone of a long operation was asked for (the scripted tests read it; the tone itself is off in them).
    long_beeps: u32,
    cancelling: bool,
    /// The memory of the graphics card and the quality of the drawing, as the renderer last said (F12, the probe; D177).
    gfx: gfx::GfxState,
    /// When the cancel was asked for (D177: a job that does not stop within a moment is given up) and whether the last cancel gave a job up.
    cancel_since: Option<Instant>,
    gave_up: bool,
    /// The offer to cancel an operation that runs longer than the limit of Settings was answered "wait" (for this operation).
    limit_waited: bool,
    move_curves: Vec<rolidium_doc::CurveId>,
    about_open: bool,
    donate_idx: usize,
    about_scroll: bool,
    /// Height of the left column above the File block, and the height available to the column (for the size of the File icons).
    left_rest_h: f32,
    /// Where the File block was drawn this frame.
    left_file_rect: Rect,
    left_avail_h: f32,
    /// For the layout test: the column needed its scroll bar, where the Settings/About row was drawn, where the status bar starts.
    left_scrolls: bool,
    left_bottom_rect: Rect,
    status_top: f32,
    chamfer_angle_text: String,
    chamfer_flip: bool,
    /// Change all rounds of the same size that touch the selected one.
    blend_chain: bool,
    /// A new diameter of an end of a cone keeps the angle of the cone (the other end follows) instead of the diameter of the other end.
    /// The self-test of the frame budget lets the display meshes for the zoom be made (they are off in the other steps)
    selftest_remesh: bool,
    cap_keep_angle: bool,
    /// For the self-test: the state of the document before a heavy calculation.
    state_before_heavy: Option<Arc<rolidium_doc::State>>,
    /// The Move tool moves the end face of a loft: the body and the sketch of its profile (the sketch moves).
    move_end: Option<(BodyId, SketchId)>,
    combine: combinetool::CombineUi,
    link_ui: linktool::LinkUi,
    link_sel: Option<rolidium_doc::LinkId>,
    hover_body: Option<BodyId>,
    /// Where the last cycling click was, and which candidate it took.
    pick_cycle: Option<(Pos2, usize)>,
    revolve: Option<revolve::RevolveState>,
    plane_pick: bool,
    prop_cache: Option<(String, Vec<properties::Prop>)>,
    plane_hover: Option<planepick::PlaneHover>,
    /// A tangent plane chosen on a curved face: body, point, normal (taken by `enter_sketch_on`).
    tangent_plane: Option<(BodyId, DVec3, DVec3)>,
    keep_move_sel: Vec<BodyId>,
    move_ui: movetool::MoveUi,
    ctx_target: Option<CtxTarget>,
    /// The face that was under the pointer when the menu was opened (for the colour of a face).
    ctx_face: Option<(BodyId, u32)>,
    rename: Option<(ItemId, String)>,
    chain_cache: std::cell::RefCell<ChainCache>,
    /// The edges that a round also treats, asked on threads for bodies of many faces: what is being asked, and the answers that came.
    /// The bodies of many faces whose slow answers were worked out in the background (by the identity of the shape).
    warmed: std::collections::HashSet<usize>,
    /// The X-ray and the section as they were before a tool turned them on (the tool gives them back when it ends).
    tool_view_saved: Option<(bool, viewmodes::SectionUi)>,
    /// The largest radius that works, told by the last refusal of a round (the panel offers it), and the mode that takes the largest where the asked one does not fit.
    blend_hint: Option<f64>,
    blend_fit: bool,
    /// The tolerance of "Repair faces" of the menu of a body (R3-2), mm.
    repair_tolerance: f64,
    /// The Trim tool of the sketch.
    trim: trimtool::TrimUi,
    /// How many faults of the kernel the person has been told about.
    crashes_seen: u32,
    /// The live MCP: an AI agent that builds in this window.
    live: live::LiveUi,
    record: record::RecordUi,
    replay: replay::ReplayUi,
    /// Everything that was tried in this session, in order (steps, failures, Undo and Redo).
    history: Vec<history::HistEvent>,
    history_start: Instant,
    /// After a fault inside the kernel was caught: the offer to save a copy of the document in a file of its own (the original is not touched).
    crash_offer: Option<PathBuf>,
    /// The file of the copy that is being written (the answer of the autosave thread is told from an autosave by it).
    recovery_save: Option<PathBuf>,
    /// The boxes of the edges of every mesh on the screen for the view they were made for.
    edge_screen: std::cell::RefCell<std::collections::HashMap<u64, EdgeScreen>>,
    probe_bodies: std::cell::RefCell<Option<(u64, Vec<serde_json::Value>)>>,
    /// The last region asked whether it runs beside its body when pulled in (sketch, region, revision of the document, mode, the distance it is pulled by for -1).
    region_way: std::cell::Cell<Option<RegionWay>>,
    /// The last answer of [`App::region_adds`]: the colour of the preview of a region.
    region_adds_cache: std::cell::Cell<Option<(RegionAddsKey, bool)>>,
    /// The points of the bodies in the plane of the open sketch (centres of round edges, vertices, middles of straight edges) for the stamps of the meshes and the plane
    /// they were found for (D175).
    body_points_cache: std::cell::RefCell<Option<BodyPoints>>,
    chain_pending: std::cell::RefCell<std::collections::HashSet<ChainKey>>,
    chain_inbox: Arc<std::sync::Mutex<Vec<ChainAnswer>>>,
    /// Whether the selected edges lie where another body touches (revision, body, edges) -> yes/no.
    /// Fill tool: sketch lines chosen so far, and whether a Fill command is running (its result starts the Pull tool).
    fill_entities: Vec<(SketchId, EntityId)>,
    fill_pending: bool,
    join: jointool::JoinUi,
    remesh: remesh::RemeshState,
    guide: crate::guide::Guide,
    /// Where the Pull button of the left column was drawn (the guide points at it).
    pull_btn_rect: Rect,
    joint_cache: std::cell::RefCell<Option<(JointKey, bool)>>,
    joint_pending: std::cell::RefCell<std::collections::HashSet<JointKey>>,
    joint_inbox: Arc<std::sync::Mutex<Vec<(JointKey, bool)>>>,
    pick_cache: std::cell::RefCell<pickcache::PickCache>,
    file_path: Option<PathBuf>,
    file_dialog: Option<crate::filedialog::FileDialog>,
    egui_ctx: egui::Context,
    /// The questions to the kernel that run on threads of their own while the window draws (see `bgask`).
    bg_asked: bgask::Asked,
    confirm: Option<Pending>,
    after_save: Option<Pending>,
    allow_close: bool,
    quit_now: bool,
    last_title: String,
    autosave_state: Option<Arc<rolidium_doc::State>>,
    autosave_inflight: bool,
    /// Where the number field of the menu of a body is (R3-7).
    ctx_field: Option<Rect>,
    /// The setup of the strength analysis in the autosave that was written last.
    autosave_setup: Option<serde_json::Value>,
    /// The state of the document that is kept for a signal that closes the program (`ending`), as an address.
    kept_unsaved: Option<usize>,
    /// The document is saved as soon as the cancelled operation ends (the window is being closed).
    save_when_idle: bool,
    /// The worker makes a preview of a round or a chamfer now (an operation that starts ends it).
    preview_running: bool,
    /// How many times the display meshes were put in place (for the probe of the window tests).
    meshes_set: u32,
    /// The epoch of the document at each request of display meshes that has not been answered (the worker answers in order): an answer made for another epoch is not shown (a
    /// command that finished, a step back or forward, a new or an opened document: the meshes of the present document came, or come, by themselves). Not the revision: that changes
    /// with the regions a mesh gets, and an answer would never be shown while they are found one after another.
    meshes_requests: std::collections::VecDeque<u64>,
    meshes_epoch: u64,
    /// The tool that made a command has closed, and its preview stays in the view (and the body it replaces stays hidden) until the result of the command is drawn.
    hold_preview: bool,
    last_autosave: Instant,
    recovery: Option<files::Recovery>,
    /// Set while an autosave is being opened: the path of the document it came from.
    recovering: Option<Option<PathBuf>>,
    /// When the last restore of an autosave began (until the program has run on for a while after it).
    restore_started: Option<Instant>,
    /// After a start with another graphics backend than usual: which backends failed and which one runs now (shown once).
    startup_notice: Option<(Vec<String>, String)>,
    /// The program did not end normally the last time: the path of the log, shown once in a small window.
    crash_notice: Option<std::path::PathBuf>,
}

/// A notice of a command that is information, not an error (no red, no tone): a join that needed a tolerance (D175).
fn notice_is_info(n: &str) -> bool {
    n.split("; ").all(|p| {
        p.starts_with("Joined with a tolerance of ")
            || p.starts_with("Shapes aligned to the edges")
            || p.starts_with("The plane of the sketch was moved onto the face")
            || p.starts_with("Deleted also ")
            || p.starts_with("Deleted ")
            || p.contains(" was aligned to the round faces of ")
            || p.starts_with("Nothing to align")
            // R3-2: a repair of faces that was made (a repair after which the operation still failed says so in a part of its own, an error)
            || (p.starts_with("The faces of '") && p.contains("' were repaired: "))
            // R3-3: a thin part a step left is said, the step was made
            || p.starts_with("The operation left a part ")
            // R3-4: a pull made with its tool moved off a face of a thread
            || p.starts_with("The tool lay on the radius of a crest or a root of the thread of ")
            // R3-6: a distance of the other sign in a mode chosen by hand, taken without its sign
            || (p.starts_with("In the mode ") && p.contains(" the sign is not used: "))
    })
}

/// The colour of the hints of snapping in a sketch (markers, guide lines, labels): purple, with a dark edge under it, readable on a light face and on the dark
/// background (D175).
const SNAP_PURPLE: Color32 = Color32::from_rgb(190, 110, 255);
const SNAP_HALO: Color32 = Color32::from_rgba_premultiplied(14, 8, 22, 170);
const SNAP_TEXT: Color32 = Color32::from_rgb(214, 170, 255);
impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        started: Instant,
        selftest_dir: Option<PathBuf>,
        exit_after_first_frame: bool,
        bench_viewport: bool,
        open_path: Option<PathBuf>,
        demo: bool,
    ) -> Self {
        // this thread draws the window: it never waits long for the lock of the kernel (R3-6b)
        rolidium_kernel::set_ui_thread();
        let rs = cc
            .wgpu_render_state
            .clone()
            .expect("the wgpu renderer is required");
        let renderer = rolidium_render::Renderer::new(&rs.device, rs.target_format);
        rs.renderer.write().callback_resources.insert(Resources {
            renderer,
            gpu_bytes: 0,
        });
        let info = rs.adapter.get_info();
        let adapter = format!("{} ({:?})", info.name, info.device_type);
        logging::log(&format!(
            "adapter: {adapter}, backend {:?}, driver {} {}",
            info.backend, info.driver, info.driver_info
        ));
        graphics::install_error_logging(&rs.device);
        let adapter_software = graphics::is_software_adapter(&info);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        cc.egui_ctx
            .all_styles_mut(|st| st.interaction.tooltip_delay = 0.5);
        let settings = Settings::load();
        if let Some(res) = rs.renderer.write().callback_resources.get_mut::<Resources>() {
            res.renderer
                .set_quality(settings.msaa, settings.render_scale_pct as f32 / 100.0);
            // for the tests: the first creations of the targets fail as when the graphics card has no memory (D177)
            if let Some(n) = std::env::var("ROLIDIUM_TEST_GPU_OOM")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                res.renderer.simulate_target_failures = n;
            }
        }
        rolidium_kernel::par::configure(settings.threads as usize);
        rolidium_fea::solve::set_thread_setting(settings.threads as usize);
        let guide = crate::guide::Guide::new(settings.guide_mask, settings.guide_enabled);
        i18n::set_language(&settings.language);
        theme::apply(&cc.egui_ctx, &settings.theme, settings.brightness);
        install_fallback_fonts(&cc.egui_ctx);
        let mut settings = settings;
        let (donate_idx, new_choice) = crate::support::chosen_index(&settings);
        if new_choice {
            settings.donate_index = Some(donate_idx);
            if selftest_dir.is_none() {
                settings.save();
            }
        }
        let mut app = App {
            doc: Document::new(),
            worker: Worker::spawn(cc.egui_ctx.clone()),
            busy: Busy::No,
            pending: None,
            meshes: Arc::new(Vec::new()),
            scene_radius_cache: (0, 0.0),
            meshes_changed: false,
            camera: Camera::default(),
            tool: Tool::Select,
            selection: Vec::new(),
            region_sel: None,
            hover_id: ID_NONE,
            hover_region: None,
            pull_hover_face: None,
            pull: None,
            preview: None,
            preview_changed: false,
            sk: None,
            regions: Vec::new(),
            regions_rev: u64::MAX,
            layers_changed: true,
            layers_sig: 0,
            shell: Default::default(),
            xray: false,
            xray_bodies: Default::default(),
            measure_shadows: 0,
            xray_transparency: DEFAULT_XRAY_TRANSPARENCY,
            section: Default::default(),
            text: Default::default(),
            hole: Default::default(),
            spline: Default::default(),
            shapes: Default::default(),
            shapes_row: false,
            drawn_curve_vertices: 0,
            drawn_sk_preview: 0,
            status: Status {
                text: tr("Ready"),
                error: false,
                action: None,
            },
            adapter,
            adapter_software,
            adapter_description: rolidium_render::describe_adapter(&rs.adapter),
            diagnostics_saved: None,
            status_shows: (true, false),
            presentation_override: None,
            diagnostics_job: None,
            diagnostics_error: None,
            started,
            first_frame_done: false,
            exit_after_first_frame,
            measure_view: None,
            measure_started: None,
            first_frame_ms_value: 0.0,
            last_pointer: None,
            render_state: rs,
            fitted: false,
            selftest: selftest_dir.map(SelfTest::new),
            computer: None,
            preview_ms: 0.0,
            show_debug: false,
            last_op_ms: None,
            frame_ms: 0.0,
            work_peak: std::cell::Cell::new(0.0),
            work_ms: [0.0; 3],
            last_ui_ms: Default::default(),
            last_pace_ms: 0.0,
            last_work_log: Instant::now(),
            fps_smooth: 0.0,
            repaint_why: (false, false, false, false),
            frame_deadline: None,
            pick_dirty: true,
            pick_serial: 0,
            diag_size: Vec2::new(300.0, 90.0),
            last_frame: Instant::now(),
            backend: format!("{:?}", info.backend),
            bench: None,
            edit_bench: None,
            viewport_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)),
            hover_obj: None,
            hover_trace: std::env::var_os("ROLIDIUM_HOVER_TRACE").map(Into::into),
            hole_drag: None,
            left_sketch_by_d: None,
            async_pick_only: std::env::var_os("ROLIDIUM_ASYNC_PICK").is_some(),
            click_log: Vec::new(),
            click_total: 0,
            sync_pick: None,
            shape_drag: None,
            shapes_move: None,
            sk_move: Default::default(),
            sketch_clip_req: None,
            reselect: None,
            sk_press: None,
            sk_press_right: None,
            no_ctx_menu: false,
            probe: probe::Probe::from_env(),
            pick_stats: std::cell::Cell::new((0.0, false, 0)),
            mesh_ui: meshtool::MeshUi::default(),
            preview_mesh: None,
            simplify: meshops::SimplifyUi::default(),
            stretch: meshops::StretchUi::default(),
            body_dims: Default::default(),
            quick_tool: None,
            quick_first: None,
            refused_at: None,
            probe_widgets: std::cell::RefCell::new(Vec::new()),
            entity_sel: None,
            edge_sel: Vec::new(),
            body_sel: None,
            checks: Default::default(),
            analysis: Default::default(),
            tree_seen: None,
            update: Default::default(),
            feedback: Default::default(),
            gpu: crate::diagnose::GpuFacts::from_info(&info),
            tree_probe: (None, false, false),
            tree_scroll_y: 0.0,
            export: ExportDialog::new(&settings),
            settings,
            help: Help::load(),
            dim: DimPanel::default(),
            edge_chamfer: false,
            edge_size_text: "2".into(),
            edge_prev: EdgePrev::default(),
            body_override: None,
            stats_ticket: 0,
            last_cam: Camera::default(),
            last_size: [0, 0],
            pull_mode: PullMode::Auto,
            up_to: None,
            settings_open: false,
            grid_text: String::new(),
            last_error_tone: Instant::now() - std::time::Duration::from_secs(10),
            reselect_blend: None,
            sketch_sel: None,
            move_sel: Vec::new(),
            region_multi: Vec::new(),
            select_discs: None,
            box_sel: None,
            entity_multi: Vec::new(),
            select_holes: None,
            sel_order: Vec::new(),
            plane_move: None,
            plane_section: Default::default(),
            offset_focused: false,
            plane_at: None,
            docks: Default::default(),
            loft: Default::default(),
            line3: Default::default(),
            helix: Default::default(),
            sweep: Default::default(),
            curve_cache: Default::default(),
            curve_sel: None,
            curve_edit: (None, Vec::new(), [0.0; 5]),
            curve_solve: 1,
            measure: Default::default(),
            view_anim: None,
            view_before_sketch: None,
            density_text: Default::default(),
            busy_since: None,
            long_since: None,
            long_silent: false,
            long_beeps: 0,
            cancelling: false,
            gfx: gfx::GfxState::default(),
            cancel_since: None,
            gave_up: false,
            limit_waited: false,
            move_curves: Vec::new(),
            about_open: false,
            donate_idx,
            about_scroll: false,
            left_rest_h: 560.0,
            left_file_rect: Rect::NOTHING,
            left_avail_h: 0.0,
            left_scrolls: false,
            left_bottom_rect: Rect::NOTHING,
            status_top: f32::MAX,
            chamfer_angle_text: "45".into(),
            chamfer_flip: false,
            blend_chain: false,
            selftest_remesh: false,
            cap_keep_angle: false,
            state_before_heavy: None,
            move_end: None,
            combine: Default::default(),
            link_ui: Default::default(),
            link_sel: None,
            derived_ask: None,
            combine_ask: None,
            combine_sent: None,
            after_unlink: None,
            loft_path_note: None,
            snapshot_section_view: false,
            clip: None,
            clip_text: None,
            select_copies: None,
            hover_body: None,
            pick_cycle: None,
            revolve: None,
            plane_pick: false,
            prop_cache: None,
            plane_hover: None,
            tangent_plane: None,
            keep_move_sel: Vec::new(),
            move_ui: Default::default(),
            ctx_target: None,
            ctx_face: None,
            rename: None,
            chain_cache: Default::default(),
            warmed: Default::default(),
            crashes_seen: 0,
            live: live::LiveUi::default(),
            record: record::RecordUi::default(),
            replay: replay::ReplayUi::default(),
            history: Vec::new(),
            history_start: Instant::now(),
            crash_offer: None,
            recovery_save: None,
            trim: Default::default(),
            blend_hint: None,
            repair_tolerance: rolidium_doc::REPAIR_TOLERANCE,
            blend_fit: false,
            tool_view_saved: None,
            edge_screen: Default::default(),
            probe_bodies: Default::default(),
            region_way: Default::default(),
            region_adds_cache: Default::default(),
            body_points_cache: Default::default(),
            chain_pending: Default::default(),
            chain_inbox: Default::default(),
            fill_entities: Vec::new(),
            fill_pending: false,
            join: Default::default(),
            remesh: Default::default(),
            guide,
            pull_btn_rect: Rect::NOTHING,
            joint_cache: Default::default(),
            joint_pending: Default::default(),
            joint_inbox: Default::default(),
            pick_cache: Default::default(),
            file_path: None,
            file_dialog: None,
            egui_ctx: cc.egui_ctx.clone(),
            bg_asked: Default::default(),
            confirm: None,
            after_save: None,
            allow_close: false,
            quit_now: false,
            last_title: String::new(),
            autosave_state: None,
            autosave_inflight: false,
            ctx_field: None,
            autosave_setup: None,
            kept_unsaved: None,
            save_when_idle: false,
            preview_running: false,
            meshes_set: 0,
            meshes_requests: Default::default(),
            meshes_epoch: 0,
            hold_preview: false,
            last_autosave: Instant::now(),
            recovery: None,
            recovering: None,
            restore_started: None,
            startup_notice: crate::startup::take_notice(),
            crash_notice: None,
        };
        app.grid_text = fmt_num(app.settings.grid_step);
        // a normal window (not a self test or a benchmark): the session marker tells whether the last run ended properly
        if app.selftest.is_none()
            && !BENCH_RUN.load(std::sync::atomic::Ordering::Relaxed)
            && !exit_after_first_frame
            && !bench_viewport
            && crate::session::begin()
        {
            crate::logging::log_sync("session: the run before this one did not end normally (see the lines above: a CRASH or a PANIC line, or the last step that was started)");
            app.feedback.open_after_crash();
            app.crash_notice = crate::logging::log_path();
        }
        if bench_viewport {
            app.bench = Some(Bench::default());
            app.set_meshes(vec![crate::bench::million_triangle_entry()]);
            return app;
        }
        if demo || app.selftest.is_some() {
            // The demo scene: a 40 x 30 x 20 mm box made by the kernel.
            app.submit(Command::AddBox {
                name: String::new(),
                min: DVec3::ZERO,
                max: DVec3::new(40.0, 30.0, 20.0),
            });
        }
        if app.selftest.is_none() && std::env::var_os("ROLIDIUM_NO_RECOVERY").is_none() {
            app.recovery = files::find_recovery();
        }
        if let Some(p) = open_path {
            app.perform(Pending::Open(p));
        } else if !demo && app.selftest.is_none() && app.recovery.is_none() {
            // a new empty document: straight into a sketch, the isometric view shown for a moment first
            app.start_first_steps(guide_ui::FIRST_PAUSE);
        }
        app
    }

    /// Shows a message in the status bar. An error message also plays the soft error tone (not more
    /// often than twice a second, and never during self-tests).
    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        let text: String = text.into();
        if error {
            // "... The largest radius that works is about 0.22 mm; ...": the number is kept for the button of the panel
            self.blend_hint = text
                .split("largest radius that works is about ")
                .nth(1)
                .and_then(|r| r.split(' ').next())
                .and_then(|n| n.parse::<f64>().ok());
        }
        // a command that was refused (a mesh cannot take part in it) has said why: the "Computing…" that the caller sets next must not hide that
        if matches!(text.as_str(), "Computing…" | "Rebuilding…")
            && self
                .refused_at
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(300))
        {
            return;
        }
        let text = crate::i18n::tr_joined(&text);
        if error {
            log(&format!("error shown to user: {text}"));
            if self.settings.sound
                && self.selftest.is_none()
                && self.last_error_tone.elapsed().as_millis() > 500
            {
                self.last_error_tone = Instant::now();
                crate::sound::play_error(self.settings.volume);
            }
        }
        self.status = Status {
            text,
            error,
            action: None,
        };
    }

    /// A message with a button that makes a command (D178): "Align to the edge" after a refusal of shapes that nearly lie on a round face, "Delete also …"
    /// after a cut that left bodies lying wholly inside it.
    fn set_status_offer(
        &mut self,
        text: impl Into<String>,
        error: bool,
        button: String,
        command: rolidium_doc::Command,
    ) {
        self.set_status(text, error);
        self.status.action = Some((button, command));
    }

    /// An error-coloured message without the tone (used for live previews that may fail often).
    fn set_status_quiet(&mut self, text: impl Into<String>) {
        self.status = Status {
            text: tr(&text.into()),
            error: true,
            action: None,
        };
    }

    fn idle(&self) -> bool {
        self.busy == Busy::No
    }

    fn submit(&mut self, command: Command) {
        if !self.idle() {
            self.set_status("Still working on the previous operation", true);
            return;
        }
        // the hole of a mesh whose diameter is changed stays selected afterwards (its number does not change: the walls and holes are carried over)
        self.mesh_ui.keep_face = match &command {
            Command::SetCylinderDiameter { body, face, .. } if self.doc.mesh(*body).is_some() => {
                Some((*body, face.0))
            }
            _ => None,
        };
        // a mesh that was repaired or scaled stays selected: its panel (the check, the scale) goes on working
        self.mesh_ui.keep_body = match &command {
            Command::MeshRepair { body, .. } | Command::MeshScale { body, .. } => Some(*body),
            _ => None,
        };
        // a wall of a mesh: every way to pull it (the mouse, a number, Up to, the distance to the opposite wall) goes through the same check, with the same reason
        if let Command::PullFace {
            body,
            face,
            distance,
            mode,
        } = &command
        {
            if self.doc.mesh(*body).is_some() {
                if let Some(text) = self.mesh_pull_refusal(*body, face.0, mode.apply(*distance)) {
                    self.mesh_ui.keep_face = None;
                    self.mesh_ui.keep_body = None;
                    self.set_status(text, true);
                    self.refused_at = Some(Instant::now());
                    return;
                }
            }
        }
        let command = match self.mesh_translate(command) {
            Ok(c) => c,
            Err(why) => {
                self.mesh_ui.keep_face = None;
                self.mesh_ui.keep_body = None;
                self.set_status(why, true);
                self.refused_at = Some(Instant::now());
                return;
            }
        };
        let job = self.doc.plan(command);
        self.cancel_remesh();
        self.new_job_begins();
        if self.worker.send(Work::Command(job)) {
            self.busy = Busy::Command;
        } else {
            self.set_status("The geometry worker has stopped; please restart Rolidium", true);
        }
    }

    fn request_meshes(&mut self) {
        // while a command runs its result brings the meshes itself; a request made now would show the bodies as they were before it
        if self.busy == Busy::Command {
            self.strip_preview_entry();
            return;
        }
        let bodies = self
            .doc
            .bodies()
            .iter()
            .filter(|b| b.visible)
            .map(|b| (b.id, b.name.clone(), b.solid.clone(), b.color))
            .collect();
        let meshes = self.display_meshes();
        self.new_job_begins();
        if self.worker.send(Work::Meshes { bodies, meshes }) {
            self.meshes_requests.push_back(self.meshes_epoch);
            if self.busy == Busy::No {
                self.busy = Busy::Meshes;
            }
        }
    }

    /// The mesh of the preview is taken out of the meshes that are shown (the request for the meshes without it has to wait for the end of a command).
    fn strip_preview_entry(&mut self) {
        if self.preview_mesh.is_none() && self.meshes.iter().any(|m| m.id == meshops::PREVIEW_ID) {
            let v: Vec<MeshEntry> = self
                .meshes
                .iter()
                .filter(|m| m.id != meshops::PREVIEW_ID)
                .cloned()
                .collect();
            self.meshes = Arc::new(v);
            self.meshes_changed = true;
            self.prune_pick_caches();
        }
    }

    /// The caches of the picking keep only what belongs to the meshes that are shown.
    fn prune_pick_caches(&self) {
        let live: std::collections::HashSet<u64> = self.meshes.iter().map(|m| m.stamp).collect();
        self.pick_cache.borrow_mut().retain(&live);
        self.edge_screen.borrow_mut().retain(|k, _| live.contains(k));
    }

    fn poll_worker(&mut self) {
        while let Some((done, ms)) = self.worker.poll() {
            if matches!(done, Done::Command(_)) {
                self.last_op_ms = Some(ms);
            }
            match done {
                Done::Saved(r) => match r {
                    Ok((path, state, auto)) => {
                        if !auto {
                            self.busy = Busy::No;
                        }
                        self.saved(path, state, auto);
                    }
                    // (an autosave runs beside an operation: its failure ends nothing else)
                    Err((msg, true)) => {
                        self.autosave_inflight = false;
                        self.recovery_save = None;
                        self.autosave_failed(msg);
                    }
                    Err((msg, false)) => {
                        self.busy = Busy::No;
                        self.after_save = None;
                        self.set_status(msg, true);
                    }
                },
                Done::Opened(r) => {
                    self.busy = Busy::No;
                    match r {
                        Ok((path, loaded)) => {
                            let recovered = self.recovering.take();
                            self.opened(path, *loaded, recovered);
                        }
                        Err(msg) => {
                            self.recovering = None;
                            self.set_status(msg, true);
                        }
                    }
                }
                Done::StlRead(r) => {
                    self.busy = Busy::No;
                    self.stl_read(r);
                }
                Done::StepRead(r) => {
                    self.busy = Busy::No;
                    match r {
                        Ok((solids, skipped)) => self.step_read(solids, skipped),
                        Err(msg) => self.set_status(msg, true),
                    }
                }
                Done::StepExported(r) => {
                    self.busy = Busy::No;
                    match r {
                        Ok(path) => self.set_status(trf("Exported {}", &[path.display().to_string()]), false),
                        Err(msg) => {
                            if !self.was_cancelled(&msg) {
                                self.set_status(msg, true);
                            }
                        }
                    }
                }
                Done::Failed(msg) => {
                    self.busy = Busy::No;
                    self.autosave_inflight = false;
                    self.set_status(msg, true);
                }
                Done::Command(Ok((computed, meshes))) => {
                    let touched = computed.touched_body;
                    let filled = if std::mem::take(&mut self.fill_pending) {
                        computed.created_sketch
                    } else {
                        None
                    };
                    let notice = computed.notice.clone();
                    let split = computed.split.clone();
                    let cut_from = computed.cut_from.clone();
                    let swallowed = computed.swallowed.clone();
                    let thin_fix = computed.thin_fix.clone();
                    // a pull that did not make a body of its own says what it did to the body it touched ("Added to Body 1": the person looks for a second body to combine)
                    let before = touched.and_then(|id| {
                        let b = self.doc.bodies().iter().find(|b| b.id == id)?;
                        Some((self.doc.bodies().len(), b.solid.props().ok()?.volume))
                    });
                    match self.doc.commit(computed) {
                        Ok(()) => {
                            self.meshes_epoch += 1;
                            self.set_meshes(meshes);
                            // the result is drawn: the preview that stood in its place goes (the meshes just set do not have it)
                            if std::mem::take(&mut self.hold_preview) {
                                self.preview_mesh = None;
                                self.layers_changed = true;
                            }
                            self.after_commit(touched);
                            let label = self.doc.undo_label().unwrap_or("").to_string();
                            self.history_push(history::HistKind::Step, &label, "");
                            if let (Some((count, volume)), true, true) = (
                                before,
                                notice.is_none(),
                                label.starts_with("Pull") || label.starts_with("Extrude"),
                            ) {
                                if let Some(b) =
                                    touched.and_then(|id| self.doc.bodies().iter().find(|b| b.id == id))
                                {
                                    if self.doc.bodies().len() == count {
                                        if let Ok(p) = b.solid.props() {
                                            let name = b.name.clone();
                                            if p.volume > volume * 1.0001 {
                                                self.set_status(trf("Added to {}", &[name]), false);
                                            } else if p.volume < volume * 0.9999 {
                                                self.set_status(trf("Cut from {}", &[name]), false);
                                            }
                                        }
                                    }
                                }
                            }
                            // a cut through several bodies names all of them (D177)
                            if cut_from.len() > 1 {
                                let names: Vec<String> = cut_from
                                    .iter()
                                    .filter_map(|id| self.doc.bodies().iter().find(|b| b.id == *id))
                                    .map(|b| b.name.clone())
                                    .collect();
                                self.set_status(trf("Cut from the bodies {}", &[names.join(", ")]), false);
                            }
                            // a cut that divided a body says into how many bodies (D174)
                            for (whole, made) in &split {
                                if let Some(b) = self.doc.bodies().iter().find(|b| b.id == *whole) {
                                    self.set_status(
                                        trf(
                                            "The cut divided {} into {} separate bodies",
                                            &[b.name.clone(), (made.len() + 1).to_string()],
                                        ),
                                        false,
                                    );
                                }
                            }
                            // a step that left a thin part along faces that nearly coincide, which a repair of the faces takes away: the button repairs them and makes
                            // the step again in its place (one step of Undo, R3-3)
                            let notice = match (notice, thin_fix) {
                                (Some(n), Some(fix)) => {
                                    self.set_status_offer(n, false, tr("Repair faces and repeat"), fix);
                                    None
                                }
                                (n, _) => n,
                            };
                            if let Some(n) = notice {
                                // the sentence of a repair says what was done: it is no error (not even when nothing needed doing)
                                match meshtool::parse_repair_notice(&n) {
                                    Some((merged, turned, split)) => self
                                        .set_status(meshtool::repair_sentence(merged, turned, split), false),
                                    None => match n
                                        .strip_prefix("Merged with a tolerance of ")
                                        .and_then(|r| r.split(' ').next())
                                    {
                                        // the tolerance that a merge used above 0.01 mm: said in the status line (no error)
                                        Some(t) => self.set_status(
                                            trf(
                                                "Merged with a tolerance of {} mm (the bodies did not touch exactly)",
                                                &[t.to_string()],
                                            ),
                                            false,
                                        ),
                                        // a join that needed a tolerance is information, not an error: no red, no sound (D175)
                                        None => {
                                            let info = notice_is_info(&n);
                                            self.set_status(n, !info)
                                        }
                                    },
                                }
                            }
                        }
                        Err(e) => self.set_status(e.to_string(), true),
                    }
                    // the bodies that lay wholly inside a cut were left as they are: named, with the offer to delete them in the same step of Undo (D178)
                    let names: Vec<String> = swallowed
                        .iter()
                        .filter_map(|id| self.doc.body(*id))
                        .map(|b| b.name.clone())
                        .collect();
                    if !names.is_empty() {
                        let text = rolidium_doc::swallowed_text(&names);
                        let button = trf("Delete also {}", &[names.join(", ")]);
                        self.set_status_offer(
                            text,
                            false,
                            button,
                            rolidium_doc::Command::DeleteSwallowed {
                                bodies: swallowed,
                                join_undo: true,
                            },
                        );
                    }
                    self.pending = None;
                    self.busy = Busy::No;
                    self.release_preview_hold();
                    if let Some(sk) = filled {
                        self.fill_after(sk);
                    }
                    if let Some(next) = self.after_unlink.take() {
                        self.submit(next);
                    }
                    if let Some(before) = self.select_copies.take() {
                        self.copies_made(before);
                    }
                }
                Done::Derived(b) => {
                    let (cmd, link, link_name, body_name) = *b;
                    self.fill_pending = false;
                    self.reselect_blend = None;
                    self.pending = None;
                    self.busy = Busy::No;
                    self.release_preview_hold();
                    self.derived_ask = Some((cmd, link, link_name, body_name));
                }
                Done::Offer(b) => {
                    let (text, button, command) = *b;
                    self.fill_pending = false;
                    self.reselect_blend = None;
                    self.pending = None;
                    self.busy = Busy::No;
                    self.release_preview_hold();
                    self.after_unlink = None;
                    self.select_copies = None;
                    self.history_push(history::HistKind::Error, "", &text);
                    self.set_status_offer(text, true, button, command);
                }
                Done::Command(Err(msg)) => {
                    self.busy = Busy::No;
                    self.release_preview_hold();
                    self.mesh_ui.select_new = false;
                    self.mesh_ui.keep_face = None;
                    self.mesh_ui.keep_body = None;
                    self.after_unlink = None;
                    self.select_copies = None;
                    self.fill_pending = false;
                    self.reselect_blend = None;
                    self.pending = None;
                    self.busy = Busy::No;
                    // a merge of bodies that do not touch exactly: the program asks whether to fill the gap
                    let combine = self.combine_sent.take();
                    if let (
                        Some(Command::Combine {
                            target,
                            tools,
                            op,
                            keep_tools,
                            source_colors,
                            ..
                        }),
                        Some(gap),
                    ) = (combine, combine_gap_in(&msg))
                    {
                        self.combine_ask = Some((
                            Command::Combine {
                                tolerance: gap,
                                target,
                                tools,
                                op,
                                keep_tools,
                                source_colors,
                            },
                            gap,
                            msg,
                        ));
                    } else if !self.was_cancelled(&msg) {
                        self.history_push(history::HistKind::Error, "", &msg);
                        self.set_status(msg, true);
                    }
                }
                Done::Meshes(Ok(meshes)) => {
                    let asked = self.meshes_requests.pop_front();
                    // an answer made for the document before a command (or a step back) is not shown: the meshes of the present document came, or come, by themselves
                    if asked.is_none_or(|e| e == self.meshes_epoch) {
                        self.set_meshes(meshes);
                    }
                    if self.busy == Busy::Meshes && self.meshes_requests.is_empty() {
                        self.busy = Busy::No;
                    }
                }
                Done::Meshes(Err(msg)) => {
                    self.meshes_requests.pop_front();
                    if self.busy == Busy::Meshes && self.meshes_requests.is_empty() {
                        self.busy = Busy::No;
                    }
                    if !self.was_cancelled(&msg) {
                        self.set_status(msg, true);
                    }
                }
                Done::Export(Ok((path, tris))) => {
                    self.busy = Busy::No;
                    self.export.refresh(&self.egui_ctx);
                    self.set_status(format!("Exported {} ({tris} triangles)", path.display()), false);
                }
                Done::Export(Err(msg)) => {
                    self.busy = Busy::No;
                    if !self.was_cancelled(&msg) {
                        self.set_status(msg, true);
                    }
                }
                Done::MeshStats(ticket, r) => {
                    if ticket == self.stats_ticket {
                        if let (Ok(n), Some(p)) = (r, self.export.stats_requested) {
                            self.export.stats = Some((p, n));
                        }
                    }
                }
                Done::EdgePreview(ticket, r) => self.edge_preview_done(ticket, r),
                Done::Remesh(ticket, r) => self.remesh_done(ticket, r),
            }
        }
    }

    fn set_meshes(&mut self, mut meshes: Vec<MeshEntry>) {
        // the faces that have a colour of their own come from the document
        // (in the replay of a build: from the state that is shown, not from the document)
        let shown = if self.replay.open {
            self.replay.shown_state()
        } else {
            None
        };
        for e in meshes.iter_mut() {
            e.face_colors = match &shown {
                Some(st) => rolidium_doc::face_colors_in(st, e.id),
                None => self.doc.face_colors_of(e.id),
            };
        }
        self.meshes = Arc::new(meshes);
        self.meshes_changed = true;
        self.meshes_set += 1;
        self.prune_pick_caches();
        self.hover_id = ID_NONE;
        if !self.fitted && !self.meshes.is_empty() {
            self.fit_all();
            self.fitted = true;
        }
    }

    /// Radius of the sphere around all bodies (cached while the meshes stay the same).
    fn scene_radius(&mut self) -> f32 {
        let key = Arc::as_ptr(&self.meshes) as usize;
        if self.scene_radius_cache.0 != key {
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            scene_bounds(&self.meshes, &mut lo, &mut hi);
            let r = if lo.x <= hi.x {
                (hi - lo).length() * 0.5
            } else {
                0.0
            };
            self.scene_radius_cache = (key, r);
        }
        self.scene_radius_cache.1
    }

    fn fit_all(&mut self) {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        scene_bounds(&self.meshes, &mut lo, &mut hi);
        if lo.x <= hi.x {
            let mut to = self.camera;
            to.fit(lo, hi);
            self.animate_to(to);
        }
    }

    /// Re-selects the pulled face after a successful face pull so the user can keep pulling it.
    /// A preview that was kept while a command ran is dropped (the command did not give a result to draw in its place).
    fn release_preview_hold(&mut self) {
        if std::mem::take(&mut self.hold_preview) {
            self.set_preview(None);
        }
    }

    fn after_commit(&mut self, touched: Option<BodyId>) {
        self.clear_selection();
        if std::mem::take(&mut self.mesh_ui.select_new) {
            if let Some(b) = touched.filter(|b| self.doc.body(*b).is_some()) {
                self.body_sel = Some(b);
            }
        }
        self.hover_region = None;
        if let Some(b) = self.mesh_ui.keep_body.take() {
            if self.doc.mesh(b).is_some() {
                self.body_sel = Some(b);
            }
        }
        if let Some((b, dia)) = self.select_holes.take() {
            if let Some(m) = self.entry(b) {
                let found: Vec<(BodyId, u32)> = m
                    .faces
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.cyl_diameter.is_some_and(|d| (d - dia).abs() < 1e-6))
                    .map(|(i, _)| (b, i as u32))
                    .collect();
                if !found.is_empty() {
                    self.selection = found;
                }
            }
        }
        if let Some((b, f)) = self.mesh_ui.keep_face.take() {
            if self.entry(b).is_some_and(|m| (f as usize) < m.faces.len()) {
                self.selection.push((b, f));
            }
        }
        if let Some(p) = self.pending.take() {
            let n = p.normal.as_dvec3();
            for m in self.meshes.iter().filter(|m| m.id == p.body) {
                let found = m.faces.iter().position(|f| {
                    f.kind == FaceKind::Plane
                        && f.normal.dot(n) > 0.999
                        && ((f.origin - p.origin).dot(n) - p.distance).abs() < 1e-3
                });
                if let Some(i) = found {
                    self.selection.push((p.body, i as u32));
                }
            }
            self.set_status(format!("Pull {:+.2} mm done", p.distance), false);
        } else {
            self.set_status("Done", false);
        }
        if self.tool == Tool::Move {
            let keep = std::mem::take(&mut self.keep_move_sel);
            self.move_sel = keep.into_iter().filter(|b| self.doc.body(*b).is_some()).collect();
        }
        if let Some(b) = self.reselect_blend.take() {
            let face = self
                .doc
                .body(b)
                .and_then(|bd| bd.features.last())
                .and_then(|f| f.faces.first().copied());
            if let Some(f) = face {
                self.selection = vec![(b, f.0)];
            }
        }
        // sketch mode: the active sketch may have been used up
        if let Some(sm) = &mut self.sk {
            if sm.sketch.is_some_and(|id| self.doc.sketch(id).is_none()) {
                sm.sketch = None;
            }
        }
    }

    fn undo(&mut self) {
        if !self.idle() {
            return;
        }
        if self.doc.undo() {
            self.after_history_jump("Undo");
        } else {
            self.set_status("Nothing to undo", false);
        }
    }

    fn redo(&mut self) {
        if !self.idle() {
            return;
        }
        if self.doc.redo() {
            self.after_history_jump("Redo");
        } else {
            self.set_status("Nothing to redo", false);
        }
    }

    fn after_history_jump(&mut self, what: &str) {
        match what {
            "Undo" => self.history_push(history::HistKind::Undo, "", ""),
            "Redo" => self.history_push(history::HistKind::Redo, "", ""),
            _ => {}
        }
        self.meshes_epoch += 1;
        self.end_tools();
        self.clear_selection();
        self.clear_edge_preview();
        self.hover_region = None;
        self.pull = None;
        self.clear_preview();
        if let Some(sm) = &mut self.sk {
            sm.drawing = None;
            if sm.sketch.is_some_and(|id| self.doc.sketch(id).is_none()) {
                sm.sketch = None;
            }
        }
        // curves, sketches and bodies are drawn from the document as it is now, not as it was a frame ago
        self.curve_cache.defs.clear();
        self.layers_changed = true;
        self.request_meshes();
        self.set_status(what, false);
    }

    /// The tool that is on ends and the temporary drawings of every tool go (previews, chosen profiles and paths, panels): a new or an opened document, an import, a step
    /// back or forward and Esc all come here, so that nothing that was made for another state of the document is drawn or asked about. The sketch mode is not left here
    /// (its own commands do that).
    /// What the person started last: the tool, an open sketch, the choice of the plane of a sketch, a move of that plane (D174, see [`App::after_tool_start`]).
    pub(super) fn tool_mark(&self) -> ToolMark {
        ToolMark {
            tool: self.tool,
            sketch: self.sk.is_some(),
            plane: self.plane_pick || self.plane_move.is_some() || self.plane_at.is_some(),
            pulling: self.pull.is_some(),
        }
    }

    /// After a click on a tool or a key of one (D174): when another tool, a sketch or the plane of a sketch was started, what belonged to the one before goes. "Up to"
    /// stops waiting for its target, a pull that was being dragged is dropped, and the faces and regions chosen for a pull or for their sizes are let go, so the arrow
    /// of the pull and the panel of the sizes (the pin, the region) do not stay over the model. A pull that the new tool began itself (Fill) stays, and so do the
    /// flat faces and the regions when the tool Pull is taken (they are pulled next) and the edges chosen for a round.
    pub(super) fn after_tool_start(&mut self, before: ToolMark) {
        let now = self.tool_mark();
        let started =
            now.tool != before.tool || (now.sketch && !before.sketch) || (now.plane && !before.plane);
        if !started {
            return;
        }
        let fresh_pull = now.pulling && !before.pulling;
        if self.up_to.take().is_some() {
            self.layers_changed = true;
        }
        if !fresh_pull && self.pull.take().is_some() {
            self.clear_preview();
            self.clear_edge_preview();
        }
        if !fresh_pull {
            // the tool Pull keeps what can be pulled (select, P, type the distance, Enter: D177 Select only selects, so P takes the selection over): the flat
            // faces and the round ones (a hole, a pin, a round)
            let keep_flat = now.tool == Tool::Pull && !now.sketch && !now.plane;
            let before_len = self.selection.len();
            if keep_flat {
                let flat: Vec<(BodyId, u32)> = self
                    .selection
                    .iter()
                    .copied()
                    .filter(|&(b, f)| {
                        self.entry(b)
                            .and_then(|m| m.faces.get(f as usize))
                            .is_some_and(|m| {
                                matches!(
                                    m.kind,
                                    FaceKind::Plane | FaceKind::Cylinder | FaceKind::Cone | FaceKind::Torus
                                )
                            })
                    })
                    .collect();
                self.selection = flat;
            } else {
                self.selection.clear();
            }
            if self.selection.len() != before_len {
                self.layers_changed = true;
            }
            if now.tool != Tool::Pull || now.sketch {
                if self.region_sel.take().is_some() | !self.region_multi.is_empty() {
                    self.layers_changed = true;
                }
                self.region_multi.clear();
            }
        }
    }

    pub(super) fn end_tools(&mut self) {
        self.revolve = None;
        self.move_ui.drag = None;
        self.pull = None;
        self.up_to = None;
        self.shape_drag = None;
        self.hole_drag = None;
        self.plane_move = None;
        self.plane_at = None;
        self.box_sel = None;
        self.measure = Default::default();
        self.join = Default::default();
        self.combine = Default::default();
        self.sweep = Default::default();
        self.loft = Default::default();
        self.loft_path_note = None;
        self.line3 = Default::default();
        self.close_link_tool();
        self.close_sketch_pattern();
        self.text = Default::default();
        self.stretch = Default::default();
        self.trim.preview = None;
        self.trim.down = false;
        // (the section or the X-ray that a tool turned on goes back to what it was)
        self.section_for_tool(false, None, None);
        self.shell = Default::default();
        self.drop_mesh_previews();
        self.clear_preview();
        self.clear_edge_preview();
        if self.tool != Tool::Select && self.sk.is_none() {
            self.tool = Tool::Select;
        }
        self.layers_changed = true;
    }

    fn clear_preview(&mut self) {
        if self.preview.is_some() {
            self.preview = None;
            self.preview_changed = true;
        }
    }

    fn entry(&self, body: BodyId) -> Option<&MeshEntry> {
        self.meshes.iter().find(|m| m.id == body)
    }

    fn slot_of(&self, body: BodyId) -> Option<u32> {
        self.meshes.iter().position(|m| m.id == body).map(|i| i as u32)
    }

    fn selected_ids(&self) -> Vec<u32> {
        self.selection
            .iter()
            .filter_map(|(b, f)| self.slot_of(*b).map(|s| encode_pick(s, *f)))
            .collect()
    }

    /// Whole bodies to tint in the 3D view. A tool that works on a whole body shows the whole body, never one face of it.
    fn body_marks(&self) -> Vec<(u32, u32)> {
        marks_for(
            self.tool,
            &self.move_sel,
            self.move_ui.drag.is_some(),
            self.hovered_face().map(|(b, _)| b),
            self.combine.target,
            &self.combine.tools,
            self.body_sel,
            |b| self.slot_of(b),
        )
    }

    fn is_blend_face(&self, body: BodyId, face: u32) -> bool {
        self.doc
            .body(body)
            .is_some_and(|b| b.features.iter().any(|f| f.faces.contains(&FaceId(face))))
    }

    /// The pick ID that the picture lights up (the face under the pointer), `ID_NONE` when nothing is lit: a tool, an edge or a region under the pointer
    /// takes the place of the face.
    fn hover_highlight(&self) -> u32 {
        if self.sk.is_some()
            || matches!(self.tool, Tool::Move | Tool::Combine)
            || self.hover_region.is_some()
            || self.hover_obj.is_some()
            || self.pull.is_some()
            || self.hovered_face().is_none()
        {
            ID_NONE
        } else if self.hovered_face().is_some_and(|(b, f)| self.is_mesh_rest(b, f)) {
            // what no wall or hole covers is not lit by itself (it would be the whole mesh)
            ID_NONE
        } else {
            self.hover_id
        }
    }

    /// For the window test of the highlight: with `ROLIDIUM_HOVER_TRACE=<file>` every frame appends a line (the pointer, what is lit, what the pointer is on).
    fn trace_hover(&self, pointer: Option<Pos2>, lit: u32) {
        let Some(path) = &self.hover_trace else { return };
        use std::io::Write;
        let lit_face =
            decode_pick(lit).and_then(|(slot, face)| self.meshes.get(slot as usize).map(|m| (m.id, face)));
        let line = serde_json::json!({
            "t": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64()),
            "pointer": pointer.map(|p| [p.x, p.y]),
            "lit": lit_face,
            "edge": self.hover_obj.map(|o| format!("{o:?}")),
            "region": self.hover_region.is_some(),
            "face": self.hovered_face(),
        });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    }

    fn hovered_face(&self) -> Option<(BodyId, u32)> {
        let (slot, face) = decode_pick(self.hover_id)?;
        // the preview of a tool has no faces of its own to point at
        self.meshes
            .get(slot as usize)
            .filter(|m| m.id != meshops::PREVIEW_ID)
            .map(|m| (m.id, face))
    }

    // ---- sketch regions cache and overlay layers ----

    fn refresh_regions(&mut self) {
        if self.regions_rev == self.doc.revision() {
            return;
        }
        self.regions_rev = self.doc.revision();
        self.regions = self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible)
            .map(|s| {
                let regions = s.sketch.regions();
                let geoms = regions.iter().map(|r| region_geometry(&s.plane, r)).collect();
                SketchRegions {
                    id: s.id,
                    plane: s.plane,
                    regions,
                    geoms,
                }
            })
            .collect();
        if self
            .region_sel
            .is_some_and(|(s, i)| !self.regions.iter().any(|r| r.id == s && i < r.regions.len()))
        {
            self.region_sel = None;
        }
        self.region_multi
            .retain(|(s, i)| self.regions.iter().any(|r| r.id == *s && *i < r.regions.len()));
        if let Some((plane, circles)) = self.select_discs.take() {
            // the discs of the circles that were drawn together are selected, all of them
            let mut found: Vec<(SketchId, usize)> = Vec::new();
            for sr in self.regions.iter().filter(|r| r.plane.same_plane(&plane)) {
                for (i, reg) in sr.regions.iter().enumerate() {
                    if !reg.holes.is_empty() {
                        continue;
                    }
                    let area = reg.outer.signed_area().abs();
                    if circles.iter().any(|(c, r)| {
                        (area - std::f64::consts::PI * r * r).abs() < 0.03 * std::f64::consts::PI * r * r
                            && reg.outer.contains(*c)
                    }) {
                        found.push((sr.id, i));
                    }
                }
            }
            if !found.is_empty() {
                self.selection.clear();
                self.edge_sel.clear();
                self.body_sel = None;
                self.region_sel = found.last().copied();
                self.region_multi = found;
            }
        }
        self.layers_changed = true;
    }

    fn geom_of(&self, sketch: SketchId, idx: usize) -> Option<&RegionGeom> {
        self.regions
            .iter()
            .find(|r| r.id == sketch)
            .and_then(|r| r.geoms.get(idx))
    }

    /// A fingerprint of everything that decides whether a temporary drawing exists.
    fn layers_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}", self.tool).hash(&mut h);
        self.sk
            .as_ref()
            .map(|s| (s.sketch, s.drawing.is_some()))
            .hash(&mut h);
        self.link_ui.sk_open.map(|m| m as u8).hash(&mut h);
        self.link_ui.sk_preview.len().hash(&mut h);
        self.preview.is_some().hash(&mut h);
        self.pull.is_some().hash(&mut h);
        self.link_ui.armed.hash(&mut h);
        self.link_ui.editing.hash(&mut h);
        self.doc.revision().hash(&mut h);
        self.doc.sketches().len().hash(&mut h);
        self.doc.bodies().len().hash(&mut h);
        self.analysis_signature().hash(&mut h);
        self.hole_signature().hash(&mut h);
        h.finish()
    }

    fn build_layers(&self) -> Vec<PreviewDraw> {
        let all: Vec<&RegionGeom> = self.regions.iter().flat_map(|r| r.geoms.iter()).collect();
        let mut layers = vec![fill_layer(&all, [0.35, 0.65, 1.0, 0.16])];
        if let Some((s, i)) = self.hover_region {
            if let Some(g) = self.geom_of(s, i) {
                layers.push(fill_layer(&[g], [1.0, 0.75, 0.30, 0.42]));
            }
        }
        let mut chosen: Vec<(SketchId, usize)> = self.region_multi.clone();
        if let Some(r) = self.region_sel {
            if !chosen.contains(&r) {
                chosen.push(r);
            }
        }
        let geoms: Vec<&RegionGeom> = chosen.iter().filter_map(|(s, i)| self.geom_of(*s, *i)).collect();
        if !geoms.is_empty() {
            layers.push(fill_layer(&geoms, [0.25, 0.55, 1.0, 0.50]));
        }
        let mut lines = Vec::new();
        for s in self.doc.sketches().iter().filter(|s| s.visible) {
            lines.extend(sketch_lines(&s.plane, &s.sketch));
        }
        layers.push(PreviewDraw {
            triangles: Vec::new(),
            lines,
            color: [0.0; 4],
            line_color: [1.0, 0.85, 0.35, 1.0],
            ..Default::default()
        });
        // thick highlights of hovered / selected edges and sketch shapes
        let pairs = |pts: &[Vec3]| -> Vec<Vec3> { pts.windows(2).flat_map(|w| [w[0], w[1]]).collect() };
        let obj_lines = |app: &App, o: Obj| -> Vec<Vec3> {
            match o {
                Obj::Edge(b, e) => app.edge_polyline(b, e).map(pairs).unwrap_or_default(),
                Obj::Curve(c) => pairs(app.curve_points(c)),
                Obj::Entity(s, id) => app
                    .doc
                    .sketch(s)
                    .and_then(|sk| sk.sketch.entity(id).map(|e| (sk.plane, *e)))
                    .map(|(pl, e)| {
                        e.polylines()
                            .iter()
                            .flat_map(|poly| {
                                let p3: Vec<Vec3> = poly.iter().map(|p| pl.to_3d(*p).as_vec3()).collect();
                                pairs(&p3)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        };
        let mut sel_lines: Vec<Vec3> = Vec::new();
        for (b, e) in &self.edge_sel {
            sel_lines.extend(obj_lines(self, Obj::Edge(*b, *e)));
        }
        // the selected shapes, each whole (all the pieces of an ellipse light up: D168)
        let mut lit: Vec<(SketchId, EntityId)> = Vec::new();
        for (s, e) in self.entity_sel.iter().chain(self.entity_multi.iter()) {
            for p in self.doc.sketch(*s).map_or(vec![*e], |k| k.sketch.shape_of(*e)) {
                if !lit.contains(&(*s, p)) {
                    lit.push((*s, p));
                }
            }
        }
        for (s, e) in lit {
            sel_lines.extend(obj_lines(self, Obj::Entity(s, e)));
        }
        // Edges that would be rounded or chamfered too because they continue a selected one tangentially.
        let mut extra: Vec<Vec3> = Vec::new();
        let mut bodies: Vec<BodyId> = self.edge_sel.iter().map(|(b, _)| *b).collect();
        bodies.dedup();
        for b in bodies {
            for e in self.chain_extra(
                b,
                &self
                    .edge_sel
                    .iter()
                    .filter(|(bb, _)| *bb == b)
                    .map(|(_, e)| *e)
                    .collect::<Vec<_>>(),
            ) {
                extra.extend(obj_lines(self, Obj::Edge(b, e)));
            }
        }
        if let Some(Obj::Edge(b, e)) = self.hover_obj {
            for x in self.chain_extra(b, &[e]) {
                extra.extend(obj_lines(self, Obj::Edge(b, x)));
            }
        }
        if !extra.is_empty() {
            layers.push(PreviewDraw {
                thick: extra,
                thick_color: [0.85, 0.5, 1.0, 1.0],
                ..Default::default()
            });
        }
        if !sel_lines.is_empty() {
            layers.push(PreviewDraw {
                thick: sel_lines,
                thick_color: [0.25, 0.55, 1.0, 1.0],
                ..Default::default()
            });
        }
        if let Some(SnapTarget::Face { body, face }) = self.pull.as_ref().and_then(|p| p.snap.clone()) {
            if let Some(m) = self.entry(body) {
                let (segs, _) = face_boundary(&m.mesh, face);
                let lines: Vec<Vec3> = segs.iter().flat_map(|(a, b)| [*a, *b]).collect();
                if !lines.is_empty() {
                    layers.push(PreviewDraw {
                        thick: lines,
                        thick_color: [0.47, 1.0, 0.63, 1.0],
                        ..Default::default()
                    });
                }
            }
        }
        layers.extend(self.combine_layers());
        layers.extend(self.stretch_layers());
        layers.extend(self.link_layers());
        layers.extend(self.shell_layers());
        layers.extend(self.text_layers());
        layers.extend(self.hole_drag_layers());
        layers.extend(self.shape_drag_layers());
        layers.extend(self.shapes_move_layers());
        layers.extend(self.plane_section_layers());
        layers.extend(self.loft_layers());
        layers.extend(self.curve_layers());
        layers.extend(self.analysis_layers());
        layers.extend(self.hole_layers());
        if let Some(l) = self.revolve_layer() {
            layers.push(l);
        }
        if self.tool == Tool::Move && (!self.move_sel.is_empty() || !self.move_curves.is_empty()) {
            let boxl = self.move_preview_lines();
            if self.move_ui.drag.is_some() {
                layers.push(PreviewDraw {
                    lines: boxl,
                    line_color: [1.0, 0.9, 0.4, 1.0],
                    ..Default::default()
                });
            } else {
                layers.push(PreviewDraw {
                    thick: boxl,
                    thick_color: [0.25, 0.55, 1.0, 1.0],
                    ..Default::default()
                });
            }
        }
        if let Some(o) = self.hover_obj {
            let l = obj_lines(self, o);
            if !l.is_empty() {
                layers.push(PreviewDraw {
                    thick: l,
                    thick_color: [1.0, 0.72, 0.25, 1.0],
                    ..Default::default()
                });
            }
        }
        layers
    }

    /// D178: a body edge is the object under the pointer: when a sketch region under the pointer, or a sketch shape near it, lies in a plane that is not behind the
    /// point of the edge (within 0.01 mm along the ray), the sketch wins: `Some(None)` gives the region under the pointer, `Some(Some(region))` the smallest region
    /// the shape near the pointer bounds; `None` keeps the edge.
    fn sketch_before_edge(
        &self,
        pointer: Pos2,
        rect: Rect,
        o: Vec3,
        d: Vec3,
        face: Option<(BodyId, u32)>,
    ) -> Option<Option<(SketchId, usize)>> {
        let cands = self.pick_candidates_at(pointer, rect, true, true);
        let (_, _, ept) = cands.iter().find(|(c, _, _)| matches!(c, Obj::Edge(..)))?;
        let (od, dd) = (o.as_dvec3(), d.as_dvec3().normalize_or_zero());
        let t_edge = (ept.as_dvec3() - od).dot(dd);
        let margin = 0.01_f64.max(t_edge.abs() * 1e-6);
        let in_front = |plane: &PlaneDef| plane.ray_hit(od, dd).is_some_and(|(_, t)| t <= t_edge + margin);
        if let Some((sid, _)) = self.pick_region(o, d, face) {
            if self
                .doc
                .sketches()
                .iter()
                .find(|s| s.id == sid)
                .is_some_and(|s| in_front(&s.plane))
            {
                return Some(None);
            }
        }
        for (c, _, _) in &cands {
            if let Obj::Entity(sid, eid) = c {
                if !self
                    .doc
                    .sketches()
                    .iter()
                    .find(|s| s.id == *sid)
                    .is_some_and(|s| in_front(&s.plane))
                {
                    continue;
                }
                let smallest = self.regions.iter().filter(|r| r.id == *sid).find_map(|sr| {
                    sr.regions
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.border_entities.contains(eid))
                        .min_by(|a, b| a.1.area().abs().total_cmp(&b.1.area().abs()))
                        .map(|(i, _)| (sr.id, i))
                });
                if smallest.is_some() {
                    return Some(smallest);
                }
            }
        }
        None
    }

    /// Nearest region under a ray; a body face that is clearly in front of it wins.
    fn pick_region(&self, o: Vec3, d: Vec3, face: Option<(BodyId, u32)>) -> Option<(SketchId, usize)> {
        let (o, d) = (o.as_dvec3(), d.as_dvec3());
        let mut best: Option<(f64, SketchId, usize)> = None;
        for sr in &self.regions {
            let Some((p, t)) = sr.plane.ray_hit(o, d) else {
                continue;
            };
            for (i, r) in sr.regions.iter().enumerate() {
                if r.contains(p) && best.is_none_or(|(bt, _, _)| t < bt) {
                    best = Some((t, sr.id, i));
                }
            }
        }
        let (t, s, i) = best?;
        if let Some((b, f)) = face {
            if let Some(meta) = self.entry(b).and_then(|m| m.faces.get(f as usize)) {
                if meta.kind == FaceKind::Plane {
                    let den = d.dot(meta.normal);
                    if den.abs() > 1e-9 {
                        let tf = (meta.origin - o).dot(meta.normal) / den;
                        if tf > 0.0 && tf < t - 1e-3 {
                            return None;
                        }
                    }
                }
            }
        }
        Some((s, i))
    }

    // ---- Pull tool ----

    /// Maps mouse movement to a distance along the normal at `centre`.
    fn axis_mapping(&self, centre: Vec3, normal: Vec3, rect: Rect) -> (Vec2, f32) {
        let aspect = rect.width() / rect.height().max(1.0);
        let vp = self.camera.view_proj(aspect);
        let to_px = |p: Vec3| -> Option<Vec2> {
            let c = vp * p.extend(1.0);
            if c.w <= 1e-6 {
                return None;
            }
            Some(Vec2::new(
                (c.x / c.w * 0.5 + 0.5) * rect.width(),
                (1.0 - (c.y / c.w * 0.5 + 0.5)) * rect.height(),
            ))
        };
        let fallback = rect.height() / (2.0 * self.camera.distance * (self.camera.fov_y * 0.5).tan());
        // the direction of the axis on the screen: from a short piece of it, and when that is a point (the axis points at the viewer) from a longer one, so
        // that the pointer never goes the other way than the arrow drawn on the screen
        for len in [10.0, self.camera.distance * 0.2, self.camera.distance * 0.6] {
            let axis = match (to_px(centre), to_px(centre + normal * len)) {
                (Some(a), Some(b)) => (b - a) / len,
                _ => Vec2::ZERO,
            };
            if axis.length() * len > 8.0 {
                return (axis.normalized(), axis.length());
            }
        }
        (Vec2::new(0.0, -1.0), fallback)
    }

    fn begin_pull(&mut self, kind: PullKind, pointer: Pos2, rect: Rect) -> bool {
        let mut round: Option<roundpull::RoundPull> = None;
        let (normal, centre, origin, geom) = match kind {
            PullKind::Face { body, face } => {
                let Some(m) = self.entry(body) else { return false };
                let Some(meta) = m.faces.get(face as usize) else {
                    return false;
                };
                if meta.kind != FaceKind::Plane {
                    // a round face: a hole or a pin changes its diameter, a round its size
                    let Some(r) = self.round_pull_info_now(body, face) else {
                        self.set_status(
                            "Pull works on flat faces, on whole holes and pins and on rounds",
                            true,
                        );
                        return false;
                    };
                    let Some((point, normal)) = self.round_pull_grab(body, face) else {
                        return false;
                    };
                    round = Some(r);
                    (normal, point, point.as_dvec3(), None)
                } else {
                    (
                        meta.normal.as_vec3().normalize(),
                        meta.centroid,
                        meta.origin,
                        None,
                    )
                }
            }
            PullKind::Edges { .. } => return false,
            PullKind::Region { sketch, idx } => {
                let Some(sr) = self.regions.iter().find(|r| r.id == sketch) else {
                    return false;
                };
                let Some(g) = sr.geoms.get(idx) else { return false };
                (
                    sr.plane.normal.as_vec3(),
                    g.centroid,
                    sr.plane.origin,
                    Some(g.clone()),
                )
            }
        };
        let (axis_dir, px_per_mm) = self.axis_mapping(centre, normal, rect);
        let cands = snap::candidates(&self.meshes, origin, normal.as_dvec3());
        let group = self.pull_group_of(kind);
        self.pull = Some(PullState {
            kind,
            normal,
            origin,
            geom,
            start: pointer,
            axis_dir,
            px_per_mm,
            d_mouse: 0.0,
            typed: String::new(),
            dragging: false,
            edges: Vec::new(),
            cands,
            snap: None,
            group: group.clone(),
            round,
        });
        if group.len() > 1 {
            // what is selected stays selected: all of it is pulled
            self.set_status(
                trf(
                    "Pulling {} things together by the same distance",
                    &[group.len().to_string()],
                ),
                false,
            );
        } else {
            match kind {
                PullKind::Face { body, face } => {
                    self.selection = vec![(body, face)];
                    self.region_sel = None;
                    self.region_multi.clear();
                }
                PullKind::Region { sketch, idx } => {
                    self.region_sel = Some((sketch, idx));
                    self.region_multi = vec![(sketch, idx)];
                    self.selection.clear();
                }
                PullKind::Edges { .. } => {}
            }
        }
        self.entity_sel = None;
        self.edge_sel.clear();
        self.layers_changed = true;
        // a wall of a mesh that cannot be pulled says so at once (red outline, the reason at the cursor)
        self.update_pull_preview();
        true
    }

    /// The faces (flat ones) and sketch regions that are selected together with `kind`, when `kind` is one of them and there are several: they are pulled all at once.
    fn pull_group_of(&self, kind: PullKind) -> Vec<PullItem> {
        let items = self.pull_selected_items_with(true);
        let me = match kind {
            PullKind::Face { body, face } => PullItem::Face {
                body,
                face: FaceId(face),
            },
            PullKind::Region { sketch, idx } => PullItem::Region { sketch, region: idx },
            PullKind::Edges { .. } => return Vec::new(),
        };
        if items.len() > 1 && items.contains(&me) {
            // the one the person grabbed first
            let mut items = items;
            items.retain(|i| *i != me);
            items.insert(0, me);
            items
        } else {
            Vec::new()
        }
    }

    /// The faces that can be pulled (flat ones and round ones) and the sketch regions that are selected now. For the drawing of a frame: whether a round face is a whole
    /// pin or hole is asked in the background, and the face is left out until the answer is known (no call of the kernel in a frame).
    pub(super) fn pull_selected_items(&self) -> Vec<PullItem> {
        self.pull_selected_items_with(false)
    }

    /// The same for an action (a pull starts): the answer is waited for.
    fn pull_selected_items_with(&self, wait: bool) -> Vec<PullItem> {
        let mut items: Vec<PullItem> = Vec::new();
        for &(b, f) in &self.selection {
            let planar = self
                .entry(b)
                .and_then(|m| m.faces.get(f as usize))
                .is_some_and(|m| m.kind == FaceKind::Plane);
            if planar
                || (if wait {
                    self.round_pull_info_now(b, f)
                } else {
                    self.round_pull_info(b, f)
                })
                .is_some()
            {
                items.push(PullItem::Face {
                    body: b,
                    face: FaceId(f),
                });
            }
        }
        let mut regions: Vec<(SketchId, usize)> = self.region_multi.clone();
        if let Some(r) = self.region_sel {
            if !regions.contains(&r) {
                regions.push(r);
            }
        }
        items.extend(
            regions
                .into_iter()
                .map(|(sketch, region)| PullItem::Region { sketch, region }),
        );
        items
    }

    /// The preview of a pull of several things: the previews of each, in one.
    fn group_preview(&self, group: &[PullItem], d: f32) -> Option<PreviewDraw> {
        let mut out: Option<PreviewDraw> = None;
        for it in group {
            let one = match it {
                PullItem::Face { body, face } => {
                    let m = self.entry(*body)?;
                    if m.faces.get(face.0 as usize)?.kind != FaceKind::Plane {
                        // a round face: the new cylinder (a round has no preview, only the text)
                        match self
                            .round_pull_info(*body, face.0)
                            .and_then(|r| self.round_pull_preview(&r, d))
                        {
                            Some(p) => p,
                            None => continue,
                        }
                    } else {
                        let n = m.faces.get(face.0 as usize)?.normal.as_vec3().normalize();
                        pull_preview(&m.mesh, face.0, n, d)
                    }
                }
                PullItem::Region { sketch, region } => {
                    let sr = self.regions.iter().find(|r| r.id == *sketch)?;
                    let adds = self.region_adds(*sketch, *region, d);
                    region_pull_preview(sr.geoms.get(*region)?, sr.plane.normal.as_vec3(), d, adds)
                }
            };
            match &mut out {
                None => out = Some(one),
                Some(acc) => {
                    acc.triangles.extend(one.triangles);
                    acc.lines.extend(one.lines);
                    acc.thick.extend(one.thick);
                }
            }
        }
        out
    }

    fn update_pull_preview(&mut self) {
        let Some(p) = &self.pull else { return };
        let t = Instant::now();
        let d = self.effective_distance(p.kind, p.distance());
        let (kind, normal) = (p.kind, p.normal);
        // a wall of a mesh: is the pull possible at all, and by this much? A preview must not promise what the pull will refuse
        self.mesh_ui.blocked = match kind {
            PullKind::Face { body, face } if self.doc.mesh(body).is_some() => {
                self.mesh_pull_check(body, face, d as f64)
            }
            _ => None,
        };
        let Some(p) = &self.pull else { return };
        if p.group.len() > 1 {
            let group = p.group.clone();
            self.preview = self.group_preview(&group, d);
            self.preview_changed = true;
            self.preview_ms = t.elapsed().as_secs_f32() * 1000.0;
            return;
        }
        if let Some(r) = p.round {
            let text = self.round_pull_text(&r, d);
            self.preview = self.round_pull_preview(&r, d);
            self.preview_changed = true;
            self.set_status(text, false);
            self.preview_ms = t.elapsed().as_secs_f32() * 1000.0;
            return;
        }
        match (&p.kind, &p.geom) {
            (PullKind::Face { body, face }, _) => {
                if let Some(m) = self.entry(*body) {
                    self.preview = Some(if self.mesh_ui.blocked.is_some() {
                        blocked_preview(&m.mesh, *face)
                    } else {
                        pull_preview(&m.mesh, *face, normal, d)
                    });
                    self.preview_changed = true;
                }
            }
            (PullKind::Region { sketch, idx }, Some(g)) => {
                let (g, normal) = (g.clone(), p.normal);
                let adds = self.region_adds(*sketch, *idx, d);
                self.preview = Some(region_pull_preview(&g, normal, d, adds));
                self.preview_changed = true;
            }
            (PullKind::Edges { .. }, _) => self.request_edge_preview(),
            _ => {}
        }
        self.preview_ms = t.elapsed().as_secs_f32() * 1000.0;
    }

    /// Whether the pull of a region by `d` (as dragged) adds material: the colour of its preview (D174). The answer is kept for the last distance.
    fn region_adds(&self, sketch: SketchId, idx: usize, d: f32) -> bool {
        let key = (sketch, idx, self.doc.revision(), self.pull_mode, d.to_bits());
        if let Some((k, v)) = self.region_adds_cache.get() {
            if k == key {
                return v;
            }
        }
        let v = self.doc.region_pull_adds(sketch, idx, d as f64, self.pull_mode);
        self.region_adds_cache.set(Some((key, v)));
        v
    }

    /// The distance a pull really moves by, after the Add / Cut mode forced a direction.
    fn effective_distance(&self, kind: PullKind, d: f32) -> f32 {
        match kind {
            PullKind::Face { body, face } => {
                // a round face follows the sign of the pull, the Add and Cut modes are for flat faces
                if self
                    .entry(body)
                    .and_then(|m| m.faces.get(face as usize))
                    .is_some_and(|f| f.kind != FaceKind::Plane)
                {
                    d
                } else {
                    self.pull_mode.apply(d as f64) as f32
                }
            }
            PullKind::Region { sketch, idx } => {
                // the way the pull goes is the way the document pulls (D172): a region beside the body goes along it in Add, the answer kept while the document stays
                let rev = self.doc.revision();
                let mode = self.pull_mode;
                let sign = match self.region_way.get() {
                    Some((s, i, r, m, v)) if s == sketch && i == idx && r == rev && m == mode => v,
                    _ => {
                        let v = self.doc.region_pull_distance(sketch, idx, -1.0, mode);
                        self.region_way.set(Some((sketch, idx, rev, mode, v)));
                        v
                    }
                };
                if d < 0.0 {
                    (-(sign as f32)) * d
                } else {
                    self.doc.region_pull_distance(sketch, idx, d as f64, mode) as f32
                }
            }
            PullKind::Edges { .. } => d,
        }
    }

    fn commit_pull(&mut self) {
        let Some(p) = self.pull.take() else { return };
        let d = p.distance() as f64;
        if let (Some(why), PullKind::Face { body, face }) = (self.mesh_ui.blocked.take(), p.kind) {
            self.clear_preview();
            let text = self
                .mesh_pull_refusal(body, face, self.effective_distance(p.kind, p.distance()) as f64)
                .unwrap_or_else(|| tr(&why.to_string()));
            self.set_status(text, true);
            return;
        }
        self.clear_preview();
        self.clear_edge_preview();
        if let PullKind::Edges { body } = p.kind {
            if d.abs() < 1e-3 {
                self.set_status("Pull cancelled (zero distance)", false);
                return;
            }
            if !self.idle() {
                self.set_status("Still working on the previous operation", true);
                return;
            }
            self.pending = None;
            let angle = parse_num(&self.chamfer_angle_text).unwrap_or(45.0);
            if self.edge_chamfer && ((angle - 45.0).abs() > 1e-9 || self.chamfer_flip) {
                self.submit(Command::ChamferAngled {
                    body,
                    edges: p.edges.clone(),
                    distance: d.abs(),
                    angle_deg: angle,
                    flip: self.chamfer_flip,
                });
            } else {
                self.submit(Command::FilletEdges {
                    body,
                    edges: p.edges.clone(),
                    size: d.abs(),
                    chamfer: self.edge_chamfer,
                });
            }
            self.set_status("Computing…", false);
            return;
        }
        if p.group.len() > 1 {
            if d.abs() < 1e-3 {
                self.set_status("Pull cancelled (zero distance)", false);
                return;
            }
            if !self.idle() {
                self.set_status("Still working on the previous operation", true);
                return;
            }
            self.pending = None;
            self.submit(Command::PullMany {
                items: p.group.clone(),
                distance: d,
                mode: self.pull_mode,
            });
            self.set_status("Computing…", false);
            return;
        }
        self.submit_pull(p.kind, p.origin, p.normal, d, self.pull_mode);
    }

    /// Starts a pull of a face or region by `distance` (signed; see [`PullMode`]).
    fn submit_pull(&mut self, kind: PullKind, origin: DVec3, normal: Vec3, distance: f64, mode: PullMode) {
        if distance.abs() < 1e-3 {
            self.set_status("Pull cancelled (zero distance)", false);
            return;
        }
        if !self.idle() {
            self.set_status("Still working on the previous operation", true);
            return;
        }
        match kind {
            PullKind::Face { body, face } => {
                self.pending = Some(PendingPull {
                    body,
                    origin,
                    normal,
                    distance: mode.apply(distance),
                });
                self.submit(Command::PullFace {
                    body,
                    face: FaceId(face),
                    distance,
                    mode,
                });
            }
            PullKind::Region { sketch, idx } => {
                self.pending = None;
                self.submit(Command::PullRegion {
                    sketch,
                    region: idx,
                    distance,
                    mode,
                });
            }
            PullKind::Edges { .. } => return,
        }
        self.set_status("Computing…", false);
    }

    // ---- "Up to" ----

    /// Asks for a target (face, edge, vertex or point); the selected face or region is pulled to it.
    fn begin_up_to(&mut self) {
        if !self.idle() {
            return;
        }
        let mut items: Vec<UpToItem> = Vec::new();
        // the faces that are selected (a flat one, or a round one: a hole, a pin, a round: up to the target along its normal, the diameter follows)
        for &(b, f) in &self.selection {
            let flat = self
                .entry(b)
                .and_then(|m| m.faces.get(f as usize))
                .filter(|m| m.kind == FaceKind::Plane)
                .map(|m| UpToItem {
                    kind: PullKind::Face { body: b, face: f },
                    origin: m.origin,
                    normal: m.normal.as_vec3().normalize(),
                });
            let item = flat.or_else(|| {
                self.round_pull_info_now(b, f)?;
                let (point, normal) = self.round_pull_grab(b, f)?;
                Some(UpToItem {
                    kind: PullKind::Face { body: b, face: f },
                    origin: point.as_dvec3(),
                    normal,
                })
            });
            if let Some(it) = item {
                items.push(it);
            }
        }
        // the regions of sketches that are selected
        let mut regions: Vec<(SketchId, usize)> = self.region_multi.clone();
        if let Some(r) = self.region_sel {
            if !regions.contains(&r) {
                regions.push(r);
            }
        }
        for (s, i) in regions {
            if let Some(sr) = self.regions.iter().find(|r| r.id == s) {
                if i < sr.regions.len() {
                    items.push(UpToItem {
                        kind: PullKind::Region { sketch: s, idx: i },
                        origin: sr.plane.origin,
                        normal: sr.plane.normal.as_vec3(),
                    });
                }
            }
        }
        if items.is_empty() {
            self.set_status("Select a flat face or a sketch region first", true);
            return;
        }
        let first = items.remove(0);
        let more = items.len();
        self.up_to = Some(UpToState {
            kind: first.kind,
            origin: first.origin,
            normal: first.normal,
            others: items,
        });
        self.set_status(
            if more == 0 {
                tr("Up to: click a face, an edge, a vertex or a point on a face (Esc cancels)")
            } else {
                trf(
                    "Up to: click a face, an edge, a vertex or a point on a face; all {} selected faces go there (Esc cancels)",
                    &[(more + 1).to_string()],
                )
            },
            false,
        );
    }

    /// What the cursor is over for "up to": a vertex, else an edge, else a face.
    pub(super) fn up_to_target(&self, pointer: Pos2, rect: Rect) -> Option<UpTo> {
        // vertices (ends of body edges) within a few pixels
        let mut best: Option<(f32, Vec3)> = None;
        for m in self.meshes.iter() {
            for e in &m.mesh.edges {
                for p in [e.points.first(), e.points.last()].into_iter().flatten() {
                    if let Some(sp) = self.project(*p, rect) {
                        let d = (sp - pointer).length();
                        if d <= 10.0 && best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, *p));
                        }
                    }
                }
            }
        }
        if let Some((_, p)) = best {
            if !self.point_hidden(p) {
                return Some(UpTo::Point(p.as_dvec3()));
            }
        }
        if let Some(Obj::Edge(b, e)) = self.pick_object(pointer, rect, true, false) {
            let pl = self.edge_polyline(b, e)?;
            return Some(UpTo::Edge(pl.first()?.as_dvec3(), pl.last()?.as_dvec3()));
        }
        let (b, f) = self.hovered_face()?;
        let meta = self.entry(b)?.faces.get(f as usize)?;
        let normal = self.up_to.as_ref().map(|u| u.normal).or_else(|| {
            self.plane_move
                .as_ref()
                .and_then(|_| self.sk.as_ref().map(|s| s.base_plane.normal.as_vec3()))
        })?;
        if meta.kind == FaceKind::Plane && meta.normal.dot(normal.as_dvec3()).abs() > 0.9999 {
            return Some(UpTo::Plane(meta.origin));
        }
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(pointer, rect), aspect);
        let hit = self
            .ray_face_point(b, f, o, d)
            .unwrap_or(meta.centroid.as_dvec3());
        Some(UpTo::Point(hit))
    }

    /// The pointer clicked while "up to" waits for its target.
    fn finish_up_to(&mut self, pointer: Pos2, rect: Rect) {
        let Some(target) = self.up_to_target(pointer, rect) else {
            self.set_status("Click on the model: a face, an edge or a vertex", false);
            return;
        };
        let Some(up) = self.up_to.take() else { return };
        let n = up.normal.as_dvec3();
        let raw = snap::up_to_distance(up.origin, n, target);
        // Edge and vertex points are single precision: use the exact plane of a face at that height.
        let planes: Vec<DVec3> = self
            .meshes
            .iter()
            .flat_map(|m| m.faces.iter())
            .filter(|f| f.kind == FaceKind::Plane && f.normal.dot(n).abs() > 0.9999)
            .map(|f| f.origin)
            .collect();
        let d = snap::align_to_planes(raw, up.origin, n, planes);
        if up.others.is_empty() {
            if d.abs() < 1e-3 {
                self.set_status("The face is already there", false);
                return;
            }
            let Some(mode) = self.up_to_mode(&[(up.kind, d)]) else {
                return;
            };
            self.submit_pull(up.kind, up.origin, up.normal, d, mode);
            return;
        }
        // several faces: each goes to the target along its own normal
        let mut each: Vec<(PullItem, f64)> = Vec::new();
        let all: Vec<UpToItem> = std::iter::once(UpToItem {
            kind: up.kind,
            origin: up.origin,
            normal: up.normal,
        })
        .chain(up.others.iter().copied())
        .collect();
        for it in all {
            let nn = it.normal.as_dvec3();
            let raw = snap::up_to_distance(it.origin, nn, target);
            // the exact planes of the faces that are parallel to this one (the target of an edge or a vertex is single precision)
            let pl: Vec<DVec3> = self
                .meshes
                .iter()
                .flat_map(|m| m.faces.iter())
                .filter(|f| f.kind == FaceKind::Plane && f.normal.dot(nn).abs() > 0.9999)
                .map(|f| f.origin)
                .collect();
            let dist = snap::align_to_planes(raw, it.origin, nn, pl);
            if dist.abs() < 1e-3 {
                continue;
            }
            let item = match it.kind {
                PullKind::Face { body, face } => PullItem::Face {
                    body,
                    face: FaceId(face),
                },
                PullKind::Region { sketch, idx } => PullItem::Region { sketch, region: idx },
                PullKind::Edges { .. } => continue,
            };
            each.push((item, dist));
        }
        if each.is_empty() {
            self.set_status("The faces are already there", false);
            return;
        }
        if !self.idle() {
            self.set_status("Still working on the previous operation", true);
            return;
        }
        let kinds: Vec<(PullKind, f64)> = each
            .iter()
            .map(|(it, d)| match *it {
                PullItem::Face { body, face } => (PullKind::Face { body, face: face.0 }, *d),
                PullItem::Region { sketch, region } => (PullKind::Region { sketch, idx: region }, *d),
            })
            .collect();
        let Some(mode) = self.up_to_mode(&kinds) else {
            return;
        };
        self.pending = None;
        self.submit(Command::PullEach { items: each, mode });
        self.set_status("Computing…", false);
    }

    /// The mode a pull "up to" a target is made in (D174): the target says how far and which way, the mode of the panel says whether the regions add or cut. Faces are
    /// moved to the target (Auto). A region that the mode would send away from the target is refused with the reason (`None`); the region stays.
    fn up_to_mode(&mut self, items: &[(PullKind, f64)]) -> Option<PullMode> {
        let mode = self.pull_mode;
        if mode == PullMode::Auto || items.iter().any(|(k, _)| !matches!(k, PullKind::Region { .. })) {
            return Some(PullMode::Auto);
        }
        for (k, d) in items {
            if let PullKind::Region { sketch, idx } = *k {
                let way = self.doc.region_pull_distance(sketch, idx, *d, mode);
                if way * d < 0.0 {
                    let name = match mode {
                        PullMode::Add => tr("Add"),
                        PullMode::Cut => tr("Cut"),
                        PullMode::New => tr("New body"),
                        PullMode::Auto => tr("Auto"),
                    };
                    self.set_status(
                        trf(
                            "Up to: in the mode {} the region would go away from the target, so nothing was done; choose Auto",
                            &[name],
                        ),
                        true,
                    );
                    return None;
                }
            }
        }
        Some(mode)
    }

    fn cancel_pull(&mut self) {
        if self.up_to.take().is_some() {
            self.set_status("Cancelled", false);
        }
        if self.pull.take().is_some() {
            self.clear_preview();
            self.clear_edge_preview();
            self.set_status("Pull cancelled", false);
        }
    }

    /// Opens the export dialog.
    fn export_stl(&mut self) {
        if self.doc.bodies().is_empty() && self.doc.meshes().is_empty() {
            self.set_status("Nothing to export", true);
            return;
        }
        self.export.stats = None;
        self.export.stats_requested = None;
        // the name of the document ("tube.rolidium" gives "tube.stl"), "model" for a document that was never saved
        let offer = self.export_name(if self.export.three_mf { "3mf" } else { "stl" });
        if self.export.name == self.export.offered || self.export.name.trim().is_empty() {
            self.export.name = offer.clone();
        }
        self.export.offered = offer;
        self.export.start_in(&self.settings.export_dir);
        self.export.open = true;
    }

    /// The name offered for an export: the name of the document with the extension `ext`, or "model" for a document that has no file yet.
    pub(super) fn export_name(&self, ext: &str) -> String {
        export_file_name(self.file_path.as_deref(), ext)
    }

    /// The meshes (STL) that are shown: they are exported as they are.
    fn visible_meshes(&self) -> Vec<Arc<rolidium_mesh::TriMesh>> {
        let only = self.export_only();
        self.doc
            .meshes()
            .iter()
            .filter(|m| m.visible && only.as_ref().is_none_or(|ids| ids.contains(&m.id)))
            .map(|m| m.mesh.clone())
            .collect()
    }

    /// The bodies and meshes the export is limited to (the selected ones, when the person chose that), else all that are shown.
    fn export_only(&self) -> Option<Vec<BodyId>> {
        (self.export.only_selected && self.export.open).then(|| self.marked_bodies())
    }

    fn visible_solids(&self) -> Vec<rolidium_kernel::Solid> {
        let only = self.export_only();
        self.doc
            .bodies()
            .iter()
            .filter(|b| b.visible && only.as_ref().is_none_or(|ids| ids.contains(&b.id)))
            .map(|b| b.solid.clone())
            .collect()
    }

    fn export_to(&mut self, path: PathBuf, params: StlParams) {
        if !self.idle() {
            return;
        }
        let solids = self.visible_solids();
        let meshes = self.visible_meshes();
        let three_mf = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
            .then(|| {
                let only = self.export_only();
                self.doc
                    .bodies()
                    .iter()
                    .filter(|b| b.visible && only.as_ref().is_none_or(|ids| ids.contains(&b.id)))
                    .map(|b| crate::worker::ThreeMfBody {
                        name: b.name.clone(),
                        color: b.color,
                        faces: self.doc.face_colors_of(b.id),
                    })
                    .collect::<Vec<_>>()
            });
        let is_3mf = three_mf.is_some();
        if self.worker.send(Work::ExportStl {
            three_mf,
            solids,
            meshes,
            path,
            params,
        }) {
            self.busy = Busy::Export;
            if is_3mf {
                self.set_status("Exporting 3MF…", false);
            } else {
                self.set_status("Exporting STL…", false);
            }
        }
    }

    fn handle_export_dialog(&mut self, ctx: &egui::Context) {
        let busy = !self.idle();
        let marked = self.marked_bodies().len();
        self.export.selected = marked;
        if marked == 0 {
            self.export.only_selected = false;
        }
        self.export.extra_triangles = self.visible_meshes().iter().map(|m| m.triangles.len()).sum();
        let recent = self.settings.recent_dirs.clone();
        let action = self.export.ui(ctx, busy, &recent);
        for (n, r) in std::mem::take(&mut self.export.rects) {
            self.probe_widget(n, r);
        }
        match action {
            DialogAction::None => {}
            DialogAction::NeedStats(p) => {
                self.stats_ticket += 1;
                let solids = self.visible_solids();
                let _ = self.worker.send(Work::MeshStats {
                    solids,
                    params: p,
                    ticket: self.stats_ticket,
                });
            }
            DialogAction::Export(path, params) => {
                self.settings = self.export.settings(&self.settings);
                let d = self.settings.export_dir.clone();
                self.settings.remember_dir(&d);
                self.settings.save();
                // the selection the person chose is still in force while the work is handed over
                self.export_to(path, params);
                self.export.open = false;
            }
        }
        if !self.export.open {
            let s = self.export.settings(&self.settings);
            if s != self.settings {
                self.settings = s;
                self.settings.save();
            }
        }
    }

    // ---- sketch mode ----

    /// K: a sketch on the selected flat face, else a choice of the base plane.
    fn enter_sketch(&mut self) {
        if !self.idle() {
            return;
        }
        let flat = if let [(b, f)] = self.selection[..] {
            self.entry(b)
                .and_then(|m| m.faces.get(f as usize))
                .is_some_and(|m| m.kind == FaceKind::Plane)
        } else {
            false
        };
        if flat {
            self.enter_sketch_on(PlaneDef::base());
        } else {
            self.plane_pick = true;
            self.set_status("Choose a plane or a face for the sketch", false);
        }
    }

    fn enter_sketch_on(&mut self, base: PlaneDef) {
        self.plane_pick = false;
        self.cancel_pull();
        let mut plane = base;
        let mut body = None;
        let mut outline = Vec::new();
        let mut corners = Vec::new();
        if let [(b, f)] = self.selection[..] {
            if let Some(m) = self.entry(b) {
                if let Some(meta) = m.faces.get(f as usize) {
                    if meta.kind == FaceKind::Plane {
                        plane = PlaneDef::from_face(meta.origin, meta.normal);
                        body = Some(b);
                        let (segs, cs) = face_boundary(&m.mesh, f);
                        let p2 = |v: Vec3| plane.to_2d(v.as_dvec3());
                        outline = segs.iter().map(|(a, b)| (p2(*a), p2(*b))).collect();
                        corners = cs.iter().map(|v| p2(*v)).collect();
                    }
                }
            }
        }
        // a wall of a mesh: the sketch lies in its plane (and snaps to its outline), but belongs to no body: what is pulled from it is a new solid
        let on_mesh = body.is_some_and(|b| self.doc.mesh(b).is_some());
        if on_mesh {
            body = None;
        }
        // a visible sketch already lies in the plane: the drawing continues in it, in its own frame (D171)
        let existing = self.sketch_to_continue(&plane, body).or_else(|| {
            self.doc
                .sketches()
                .iter()
                .find(|s| s.target == body && s.plane.same_plane(&plane))
                .map(|s| s.id)
        });
        let tangent = self.tangent_plane.take();
        if let Some((b, point, normal)) = tangent {
            // tangent to the curved face, through the clicked point, with the origin where the world origin falls on it (D175)
            plane = planepick::tangent_plane_def(point, normal);
            body = Some(b);
        }
        let existing = if tangent.is_some() { None } else { existing };
        // the outline and the snaps found in the frame of the face are carried to the frame of the sketch that is continued
        let face_plane = plane;
        if let Some(s) = existing.and_then(|id| self.doc.sketch(id)) {
            if !s.plane.same_plane(&plane)
                || s.plane.x_dir.distance(plane.x_dir) > 1e-9
                || s.plane.origin.distance(plane.origin) > 1e-9
            {
                let to = s.plane;
                let map = |p: DVec2| to.to_2d(face_plane.to_3d(p));
                outline = outline.iter().map(|(a, b)| (map(*a), map(*b))).collect();
                corners = corners.iter().map(|p| map(*p)).collect();
                plane = to;
            }
            if body.is_none() {
                body = s.target;
            }
        }
        let prev_sel = self.selection.clone();
        let mut sm = SketchMode::new(plane, body, existing);
        if let Some((_, point, _)) = tangent {
            sm.focus = point.as_vec3();
        }
        sm.outline = outline;
        if let [(b, f)] = prev_sel[..] {
            if let Some(solid) = self.doc.body(b).map(|x| &x.solid) {
                if let Ok(es) = solid.face_edges(FaceId(f)) {
                    sm.straight = es
                        .into_iter()
                        .filter_map(|e| solid.edge_info(e).ok())
                        .filter(|i| i.kind == rolidium_kernel::EdgeKind::Line)
                        .map(|i| (plane.to_2d(i.start), plane.to_2d(i.end)))
                        .collect();
                }
            }
        }
        if let [(b, f)] = prev_sel[..] {
            if let Some(meta) = self.entry(b).and_then(|m| m.faces.get(f as usize)) {
                if body.is_some() || on_mesh {
                    sm.focus = meta.centroid;
                }
            }
        }
        sm.corners = corners;
        let quick = self.quick_tool.take();
        if quick.is_none() {
            self.quick_first = None;
        }
        if let Some(t) = quick {
            sm.quick = true;
            sm.set_tool(t);
        }
        self.shapes_cancel();
        self.sk = Some(sm);
        // the view turns square to the plane of the sketch, also when the sketch was started from the 3D view by a click (the first point stays where it was clicked)
        self.turn_to_sketch();
        self.selection.clear();
        self.region_sel = None;
        self.hover_region = None;
        self.layers_changed = true;
        self.set_status(
            if on_mesh {
                tr("Sketch on the wall of the mesh: what you pull from it is joined to the mesh (Cut takes it out of the mesh)")
            } else if body.is_some() {
                tr("Sketch on the selected face")
            } else {
                trf("Sketch on the base plane ({})", &[plane_name(&plane).to_string()])
            },
            false,
        );
        if let Some(id) = existing {
            self.join_plane_sketches(id);
        }
    }

    /// The Select tool inside a sketch: no drawing tool, a click or a rectangle chooses shapes of the sketch.
    pub(super) fn sketch_select_tool(&mut self) {
        let Some(sm) = &mut self.sk else { return };
        sm.drawing = None;
        sm.place = None;
        sm.edge_edit.clear();
        sm.set_tool(SkTool::None);
        self.tool = Tool::Select;
        self.layers_changed = true;
        self.set_status(
            "Select: click a shape, or drag a rectangle (Ctrl or Shift adds)",
            false,
        );
    }

    /// Ctrl or Shift on a shape of a sketch: adds it to the chosen shapes, or takes it out.
    fn toggle_entity(&mut self, s: SketchId, e: EntityId) {
        let mut all = self.entity_multi.clone();
        if let Some(x) = self.entity_sel {
            if !all.contains(&x) {
                all.push(x);
            }
        }
        // the whole shape goes in or out (a piece of an ellipse is the ellipse: D168)
        let shape = self.doc.sketch(s).map_or(vec![e], |k| k.sketch.shape_of(e));
        if all.contains(&(s, e)) {
            all.retain(|(ks, ke)| !(*ks == s && shape.contains(ke)));
        } else {
            all.extend(shape.iter().map(|p| (s, *p)));
        }
        self.entity_sel = all.last().copied();
        self.entity_multi = all;
        self.whole_shapes_selected();
    }

    fn leave_sketch(&mut self) {
        self.quick_tool = None;
        self.spline_cancel();
        self.shapes_cancel();
        self.trim.on = false;
        self.trim.preview = None;
        if self.sk.take().is_some() {
            self.return_from_sketch();
            self.set_status("Left sketch mode", false);
        }
    }

    fn view_normal_to_sketch(&mut self) {
        let Some(sm) = &self.sk else { return };
        // a sketch started from the 3D view did not turn the view: V does, and leaving the sketch turns it back
        if sm.quick && self.view_before_sketch.is_none() {
            self.view_before_sketch = Some(self.camera);
        }
        let Some(sm) = &self.sk else { return };
        let mut to = viewanim::plane_view(&self.camera, sm.plane.normal.as_vec3());
        to.target = sm.focus;
        self.animate_to(to);
    }

    fn add_entity(&mut self, e: Entity) -> bool {
        self.add_entities(vec![e])
    }

    /// Draws one or several shapes as one step of Undo.
    fn add_entities(&mut self, es: Vec<Entity>) -> bool {
        self.add_entities_as(es, false)
    }

    /// Adds shapes to the sketch; `smooth`: they are the pieces of one smooth curve (a body takes them as one curve and gets one face from it).
    fn add_entities_as(&mut self, es: Vec<Entity>, smooth: bool) -> bool {
        let Some(sm) = &self.sk else { return false };
        let target = match sm.sketch {
            Some(id) if self.doc.sketch(id).is_some() => SketchTarget::Existing(id),
            _ => match &sm.anchor {
                Some(anchor) => SketchTarget::Anchored {
                    anchor: anchor.clone(),
                },
                None => SketchTarget::New {
                    plane: sm.plane,
                    body: sm.body,
                },
            },
        };
        let cmd = if smooth {
            Command::AddSmooth { target, entities: es }
        } else if let [entity] = es[..] {
            Command::AddEntity { target, entity }
        } else {
            Command::AddEntities { target, entities: es }
        };
        match self.doc.apply(cmd) {
            Ok(c) => {
                if let (Some(id), Some(sm)) = (c.created_sketch, self.sk.as_mut()) {
                    sm.sketch = Some(id);
                }
                self.layers_changed = true;
                true
            }
            Err(err) => {
                // a click without a drag makes a shape with no size: nothing is made and nothing is said about it
                if !matches!(
                    &err,
                    rolidium_doc::DocError::Sketch(rolidium_doc::rolidium_sketch::SketchError::Degenerate)
                ) {
                    self.set_status(err.to_string(), true);
                }
                false
            }
        }
    }

    /// Finishes the current drawing with the shape under the mouse and the typed values.
    /// D178: a circle whose radius was typed within 0.02 mm of the radius of a round edge whose axis passes through its centre gets the exact radius of the
    /// edge; an arc whose centre and radius come within 0.05 mm of a round edge (drawn through points on it) is put on it exactly. The text says what was taken.
    pub(super) fn exact_on_round_edges(
        &self,
        e: Entity,
        typed: bool,
        plane: &PlaneDef,
    ) -> (Entity, Option<String>) {
        use rolidium_doc::align;
        let centres = self.round_centres(plane);
        let mm = |v: f64| format!("{}", (v * 1e4).round() / 1e4);
        match e {
            Entity::Circle { center, radius } if typed => {
                match align::edge_radius_at(center, radius, &centres, align::TYPED) {
                    Some(re) if (re - radius).abs() > align::SAME => (
                        Entity::Circle { center, radius: re },
                        Some(trf(
                            "The radius of the edge was taken: {} mm (typed {} mm)",
                            &[mm(re), mm(radius)],
                        )),
                    ),
                    _ => (e, None),
                }
            }
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let tol = if typed { align::TYPED } else { align::NEAR };
                let Some((c, r)) = align::snap_circle(center, radius, &centres, tol) else {
                    return (e, None);
                };
                let on_face = centres.iter().any(|x| x.at == c && x.radii.contains(&r));
                if !on_face || (c.distance(center) <= align::SAME && (r - radius).abs() <= align::SAME) {
                    return (e, None);
                }
                // the ends stay where they were put (on the edge they are on its circle already), seen from the exact centre
                let at = |t: f64| center + DVec2::new(t.cos(), t.sin()) * radius;
                let ang = |p: DVec2| (p - c).y.atan2((p - c).x);
                let s0 = ang(at(start));
                let mut w = ang(at(start + sweep)) - s0;
                while w - sweep > std::f64::consts::PI {
                    w -= std::f64::consts::TAU;
                }
                while sweep - w > std::f64::consts::PI {
                    w += std::f64::consts::TAU;
                }
                (
                    Entity::Arc {
                        center: c,
                        radius: r,
                        start: s0,
                        sweep: w,
                    },
                    Some(trf("The arc was put on the round edge: radius {} mm", &[mm(r)])),
                )
            }
            _ => (e, None),
        }
    }

    fn finish_drawing(&mut self) {
        let Some(sm) = &self.sk else { return };
        let Some(mouse) = sm.snap.map(|s| s.pos) else {
            return;
        };
        let Some(e) = sm.effective(mouse) else {
            return;
        };
        let tool = sm.tool;
        if tool == SkTool::Arc && sm.arc_end.is_none() {
            // the end point of the arc is placed; the next click gives the point on the arc
            if let Some(sm) = &mut self.sk {
                if mouse.distance(sm.drawing.as_ref().map_or(mouse, |d| d.start)) > 1e-6 {
                    sm.arc_end = Some(mouse);
                    for f in sm.drawing.iter_mut().flat_map(|d| d.fields.iter_mut()) {
                        f.text.clear();
                    }
                }
            }
            return;
        }
        // D178: the exact sizes of a round edge (a typed radius within 0.02 mm of it, an arc drawn round it)
        let typed = sm
            .drawing
            .as_ref()
            .and_then(|d| d.fields.first())
            .is_some_and(|f| !f.text.trim().is_empty());
        let plane = sm.plane;
        let (e, said) = self.exact_on_round_edges(e, typed, &plane);
        // the copies that the right button made are drawn with the circle, as one step
        let mut all = vec![e];
        if tool == SkTool::Circle {
            all.extend(self.multi_copies(e));
        }
        let drawn_circles: Vec<(DVec2, f64)> = all
            .iter()
            .filter_map(|x| match x {
                Entity::Circle { center, radius } => Some((*center, *radius)),
                _ => None,
            })
            .collect();
        let plane = self.sk.as_ref().map(|m| m.plane);
        if self.add_entities(all) {
            if let (Some(plane), true) = (plane, drawn_circles.len() > 1) {
                self.select_discs = Some((plane, drawn_circles));
            }
            if let Some(sm) = &mut self.sk {
                sm.drawing = None;
                sm.multi = None;
                if let (SkTool::Line, Entity::Line { b, .. }) = (tool, e) {
                    sm.begin(b); // chain: the next line starts where this one ended
                }
                if let (
                    SkTool::Arc,
                    Entity::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    },
                ) = (tool, e)
                {
                    let end = rolidium_doc::rolidium_sketch::Segment::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    }
                    .end_point();
                    sm.begin(end); // chain: the next arc or line continues from here
                }
            }
            if let Some(t) = said {
                self.set_status(t, false);
            }
        }
    }

    /// The curves the sketch snaps to: the lines, arcs and circles of the sketches on this plane, and the edges of the face that is drawn on.
    fn snap_curves(&self) -> Vec<crate::snapcurves::Curve> {
        self.snap_curves_except(None)
    }

    fn snap_curves_except(&self, skip: Option<(SketchId, EntityId)>) -> Vec<crate::snapcurves::Curve> {
        let Some(sm) = &self.sk else { return Vec::new() };
        let mut v = Vec::new();
        let seg = |a: DVec2, b: DVec2, v: &mut Vec<crate::snapcurves::Curve>| {
            v.push(crate::snapcurves::Curve::Seg(a, b))
        };
        for s in self.doc.sketches() {
            if !(s.plane.same_plane(&sm.plane) && s.target == sm.body) {
                continue;
            }
            for (id, e) in s.sketch.entities() {
                if skip == Some((s.id, *id)) {
                    continue;
                }
                match *e {
                    Entity::Line { a, b } | Entity::Axis { a, b } => seg(a, b, &mut v),
                    Entity::Rect { a, b } => {
                        let (p, q) = (
                            DVec2::new(a.x.min(b.x), a.y.min(b.y)),
                            DVec2::new(a.x.max(b.x), a.y.max(b.y)),
                        );
                        seg(p, DVec2::new(q.x, p.y), &mut v);
                        seg(DVec2::new(q.x, p.y), q, &mut v);
                        seg(q, DVec2::new(p.x, q.y), &mut v);
                        seg(DVec2::new(p.x, q.y), p, &mut v);
                    }
                    Entity::Circle { center, radius } => v.push(crate::snapcurves::Curve::Arc {
                        c: center,
                        r: radius,
                        start: 0.0,
                        sweep: std::f64::consts::TAU,
                    }),
                    Entity::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    } => v.push(crate::snapcurves::Curve::Arc {
                        c: center,
                        r: radius,
                        start,
                        sweep,
                    }),
                }
            }
        }
        for (a, b) in &sm.outline {
            seg(*a, *b, &mut v);
        }
        // the cut of the plane through the bodies (D169)
        for e in &self.plane_section.exact {
            match *e {
                Entity::Line { a, b } => seg(a, b, &mut v),
                Entity::Circle { center, radius } => v.push(crate::snapcurves::Curve::Arc {
                    c: center,
                    r: radius,
                    start: 0.0,
                    sweep: std::f64::consts::TAU,
                }),
                Entity::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => v.push(crate::snapcurves::Curve::Arc {
                    c: center,
                    r: radius,
                    start,
                    sweep,
                }),
                _ => {}
            }
        }
        v
    }

    fn snap_points(&self) -> Vec<(DVec2, SnapKind)> {
        self.snap_points_except(None)
    }

    fn snap_points_except(&self, skip: Option<(SketchId, EntityId)>) -> Vec<(DVec2, SnapKind)> {
        let Some(sm) = &self.sk else { return Vec::new() };
        let mut v = Vec::new();
        for s in self.doc.sketches() {
            if s.plane.same_plane(&sm.plane) && s.target == sm.body {
                for (id, e) in s.sketch.entities() {
                    if skip != Some((s.id, *id)) {
                        v.extend(e.snap_points());
                    }
                }
            }
        }
        // the ends, middles and centres of the cut of the plane through the bodies (D169)
        for e in &self.plane_section.exact {
            v.extend(e.snap_points());
        }
        // the centres of the round edges of the bodies in the plane or square to it, the vertices and the middles of the straight edges in it (D175)
        v.extend(self.body_points_in_plane(&sm.plane));
        v
    }

    fn project(&self, p: Vec3, rect: Rect) -> Option<Pos2> {
        let aspect = rect.width() / rect.height().max(1.0);
        let c = self.camera.view_proj(aspect) * p.extend(1.0);
        if c.w <= 1e-6 {
            return None;
        }
        Some(Pos2::new(
            rect.min.x + (c.x / c.w * 0.5 + 0.5) * rect.width(),
            rect.min.y + (1.0 - (c.y / c.w * 0.5 + 0.5)) * rect.height(),
        ))
    }

    /// Minor and major grid spacing for the user's step at the current zoom.
    fn grid_levels(&self, rect: Rect) -> (f32, f32) {
        let px_per_mm = rect.height() / (2.0 * self.camera.distance * (self.camera.fov_y * 0.5).tan());
        grid_levels(self.settings.grid_step as f32, px_per_mm)
    }

    fn mm_per_px(&self, plane: &PlaneDef, p: DVec2, rect: Rect) -> f64 {
        let p3 = plane.to_3d(p).as_vec3();
        let q3 = plane.to_3d(p + DVec2::X).as_vec3();
        if let (Some(a), Some(b)) = (self.project(p3, rect), self.project(q3, rect)) {
            let px = (a - b).length() as f64;
            if px > 1e-3 {
                return 1.0 / px;
            }
        }
        (2.0 * self.camera.distance * (self.camera.fov_y * 0.5).tan() / rect.height().max(1.0)) as f64
    }

    // ---- input ----

    #[allow(deprecated)]
    fn handle_keys(&mut self, ctx: &egui::Context, rect: Rect) {
        if let Some(text) = self.clip_text.take() {
            ctx.copy_text(text);
        }
        // the file dialogs read the keyboard themselves
        if self.file_dialog.is_some() || self.export.open {
            return;
        }
        // While a text field has the keyboard, only the file shortcuts (Ctrl+N, O, S, Shift+S) still work: they do not
        // mean anything to a text field, and they must not depend on where the focus happens to be.
        if ctx.egui_wants_keyboard_input() {
            let events = ctx.input(|i| i.events.clone());
            // a field of the sizes of the selected shape has the keyboard after a click on the shape: T, B and S still choose the tool (the letter is
            // taken out of the field), so the tools of a sketch work right after a click
            let in_dim = ctx
                .memory(|m| m.focused())
                .is_some_and(|f| (0..6).any(|i| f == egui::Id::new(("dim_field", i))));
            if in_dim && self.sk.is_some() {
                for ev in &events {
                    if let egui::Event::Key {
                        key: key @ (Key::Z | Key::Y),
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if modifiers.command && self.dim_untouched() {
                            self.key_pressed(*key, *modifiers, rect);
                        }
                    }
                    if let egui::Event::Key {
                        key: key @ (Key::T | Key::B | Key::S),
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if !modifiers.command && !modifiers.shift && !modifiers.alt {
                            let letter = format!("{key:?}").to_lowercase();
                            self.dim_drop_letter(&letter);
                            ctx.memory_mut(|m| m.stop_text_input());
                            if let Some(id) = ctx.memory(|m| m.focused()) {
                                ctx.memory_mut(|m| m.surrender_focus(id));
                            }
                            self.key_pressed(*key, *modifiers, rect);
                        }
                    }
                }
            }
            // outside a sketch the letters of the tools that leave the panel (the sketch, its plane, Select, Pull, Move, Combine) start them while the field of the panel was
            // not typed in (a click on a pin puts the cursor into the field of its diameter, and K landed in the field: D174); a size is a number, the letter is taken out
            if in_dim && self.sk.is_none() && self.dim_untouched_but_letter() {
                for ev in &events {
                    if let egui::Event::Key {
                        key: key @ (Key::K | Key::N | Key::S | Key::P | Key::M | Key::I),
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if !modifiers.command && !modifiers.shift && !modifiers.alt {
                            self.dim_restore();
                            ctx.memory_mut(|m| m.stop_text_input());
                            if let Some(id) = ctx.memory(|m| m.focused()) {
                                ctx.memory_mut(|m| m.surrender_focus(id));
                            }
                            self.key_pressed(*key, *modifiers, rect);
                            return;
                        }
                    }
                }
            }
            // The copies of bodies work while a field of the sizes has the keyboard too (a click on a round face puts the cursor into the field of its diameter): Ctrl+D means nothing to a
            // field; Ctrl+C in a field that was not typed in copies the marked bodies; Ctrl+V of the line that Ctrl+C of the bodies put into the clipboard of the system pastes the bodies
            // (the field gets its number back)
            let (mut duplicate, mut copy, mut paste) = (false, false, false);
            for ev in &events {
                match ev {
                    egui::Event::Key {
                        key: Key::D,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command => duplicate = true,
                    egui::Event::Copy if in_dim && self.dim_untouched() => copy = true,
                    egui::Event::Paste(t)
                        if in_dim && t.starts_with(clipboard::CLIP_TEXT) && self.clip.is_some() =>
                    {
                        paste = true
                    }
                    _ => {}
                }
            }
            if duplicate || copy || paste {
                if paste {
                    self.dim_restore();
                }
                if duplicate || paste {
                    ctx.memory_mut(|m| m.stop_text_input());
                    if let Some(id) = ctx.memory(|m| m.focused()) {
                        ctx.memory_mut(|m| m.surrender_focus(id));
                    }
                }
                if copy {
                    self.copy_marked(ctx);
                } else if paste {
                    self.paste_clip();
                } else {
                    self.duplicate(None);
                }
                return;
            }
            for ev in events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if modifiers.command && matches!(key, Key::N | Key::O | Key::S) {
                        self.key_pressed(key, modifiers, rect);
                    }
                }
            }
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => self.key_pressed(key, modifiers, rect),
                // the copy and paste keys of the system (Ctrl+C, Ctrl+V) come as events of their own, not as keys
                egui::Event::Copy => self.copy_marked(ctx),
                // bodies are pasted when the clipboard of the system still holds the line of the last Ctrl+C of bodies (a text copied elsewhere since then is not bodies)
                egui::Event::Paste(t) if t.starts_with(clipboard::CLIP_TEXT) => self.paste_clip(),
                egui::Event::Text(t) => {
                    for ch in t.chars() {
                        self.typed_char(ch, rect);
                    }
                }
                _ => {}
            }
        }
    }

    fn key_pressed(&mut self, key: Key, modifiers: egui::Modifiers, rect: Rect) {
        // choosing a tool (a letter of the tools) shows the panel again that was closed with its cross
        if !modifiers.command
            && matches!(
                key,
                Key::S
                    | Key::P
                    | Key::M
                    | Key::I
                    | Key::T
                    | Key::B
                    | Key::L
                    | Key::W
                    | Key::H
                    | Key::O
                    | Key::G
                    | Key::K
                    | Key::R
                    | Key::C
                    | Key::A
                    | Key::X
                    | Key::N
                    | Key::U
                    | Key::E
                    | Key::F
                    | Key::J
            )
        {
            self.reopen_dim_panel();
        }
        if key == Key::Escape && self.can_cancel() && !self.idle() {
            return self.cancel_computation();
        }
        // History works everywhere.
        match key {
            Key::Z if modifiers.command && modifiers.shift => return self.redo(),
            Key::Z if modifiers.command => return self.undo(),
            Key::Y if modifiers.command => return self.redo(),
            Key::G if modifiers.command => return self.group_marked(),
            Key::D if modifiers.command => return self.duplicate(None),
            Key::N if modifiers.command => return self.request(Pending::New),
            Key::O if modifiers.command => return self.request(Pending::OpenDialog),
            Key::S if modifiers.command && modifiers.shift => return self.save_clicked(true),
            Key::S if modifiers.command => return self.save_clicked(false),
            _ => {}
        }
        if modifiers.command {
            return;
        }
        // the arrow keys move the selected shapes of a sketch by a step of the grid (also outside the sketch mode, D168)
        if self.sk.is_none()
            && matches!(
                key,
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
            )
            && self.shapes_arrow_key(key, rect)
        {
            return;
        }
        if self.tool == Tool::Pattern && self.link_ui.pick == Some(linktool::LinkPick::Point) {
            match key {
                Key::Enter if self.confirm_second_typed() => return,
                Key::Backspace if self.link_ui.second_edit.backspace() => {
                    self.layers_changed = true;
                    return;
                }
                Key::Escape if self.link_ui.second_edit.on => {
                    self.link_ui.second_edit.clear();
                    self.layers_changed = true;
                    return;
                }
                _ => {}
            }
        }
        if self.shapes_move.is_some() && key == Key::Escape {
            self.shapes_move_cancel();
            return;
        }
        if self.shape_drag.is_some() {
            match key {
                Key::Escape => self.cancel_shape_drag(),
                Key::Enter => self.commit_shape_drag(),
                Key::Backspace => {
                    if let Some(h) = &mut self.shape_drag {
                        h.edit.backspace();
                        h.update(h.raw, 0.0, true);
                    }
                    self.layers_changed = true;
                }
                _ => {}
            }
            return;
        }
        if self.hole_drag.is_some() {
            match key {
                Key::Escape => self.cancel_hole_drag(),
                Key::Enter => self.commit_hole_drag(),
                Key::Backspace => {
                    if let Some(h) = &mut self.hole_drag {
                        h.edit.backspace();
                        h.update(h.cur, 0.0);
                    }
                    self.layers_changed = true;
                }
                _ => {}
            }
            return;
        }
        if key == Key::Delete {
            return self.delete_selected();
        }
        if key == Key::F2 {
            // F2 renames the selected body
            if let Some(b) = self.body_sel.and_then(|b| self.doc.body(b)) {
                self.rename = Some((ItemId::Body(b.id), b.name.clone()));
            } else if let Some(m) = self.body_sel.and_then(|b| self.doc.mesh(b)) {
                self.rename = Some((ItemId::Body(m.id), m.name.clone()));
            } else if let Some(l) = self
                .link_sel
                .and_then(|id| self.doc.state().links.iter().find(|l| l.id == id))
            {
                self.rename = Some((ItemId::Link(l.id), l.name.clone()));
            } else if let Some(g) = self.doc.state().groups.iter().find(|g| {
                !g.bodies.is_empty()
                    && g.bodies.len() == self.move_sel.len()
                    && g.bodies.iter().all(|b| self.move_sel.contains(b))
            }) {
                self.rename = Some((ItemId::Group(g.id), g.name.clone()));
            }
            return;
        }
        // while the tool Sketch plane is active, Esc and Enter belong to it (see `planeat.rs`) and no other key works
        if self.plane_at.is_some() {
            return;
        }
        if self.sk.is_some() && self.line3_key(key) {
            return;
        }
        if self.sk.is_some() && self.plane_move.is_some() {
            match key {
                Key::Escape => self.cancel_plane_move(),
                Key::Enter => self.finish_plane_move(),
                Key::U => {
                    if let Some(pm) = &mut self.plane_move {
                        pm.waiting_target = true;
                    }
                    self.set_status("Up to: click a face, an edge or a vertex", false);
                }
                Key::Backspace => {
                    if let Some(pm) = &mut self.plane_move {
                        pm.typed.pop();
                    }
                }
                _ => {}
            }
            return;
        }
        if self.sk.is_some() && self.spline_key(key) {
            return;
        }
        if self.sk.is_some() && self.shapes_key(key) {
            return;
        }
        if self.sk.is_some() {
            match key {
                // W: the Spline tool (a smooth curve through points); W is the Sweep outside a sketch
                Key::W => self.toggle_spline(),
                // E: the shapes by a formula (ellipse, superellipse, wing profile, offset); E is Measure outside a sketch
                Key::E => self.toggle_shapes(),
                // M: the selected shapes moved and turned by numbers (D168)
                Key::M => self.toggle_sketch_move(),
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                    self.shapes_arrow_key(key, rect);
                }
                Key::L => self.choose_draw_tool(SkTool::Line),
                Key::R => self.choose_draw_tool(SkTool::Rect),
                Key::C => self.choose_draw_tool(SkTool::Circle),
                Key::A => self.choose_draw_tool(SkTool::Arc),
                Key::X => self.choose_draw_tool(SkTool::Axis),
                Key::Z if !modifiers.command => self.toggle_trim(),
                Key::V => self.view_normal_to_sketch(),
                Key::N => self.begin_plane_at(),
                // T and B work as in 3D: the same wizard, for the shapes of the sketch
                Key::T => self.activate_link_tool(linktool::LinkMode::Linear),
                Key::B => self.activate_link_tool(linktool::LinkMode::Mirror),
                Key::G => self.activate_text(),
                Key::Q => self.toggle_xray(),
                Key::Y => self.toggle_section(),
                // K finishes the sketch (as the main button does); D and P still work
                Key::K => self.leave_sketch(),
                // S selects the shapes of the sketch (rectangle, Ctrl, Shift) and stays in the sketch; D leaves it
                Key::S => self.sketch_select_tool(),
                Key::D => {
                    self.leave_sketch();
                    self.left_sketch_by_d = Some(std::time::Instant::now());
                }
                Key::P => {
                    self.tool = Tool::Pull;
                    self.leave_sketch();
                }
                Key::Escape if self.link_ui.sk_open.is_some() => self.close_sketch_pattern(),
                Key::Escape if self.trim.on => self.toggle_trim(),
                Key::Escape => {
                    // a sketch started from the 3D view: Esc stops the shape, and when none is being drawn it ends the sketch (an empty one leaves nothing behind)
                    if self
                        .sk
                        .as_ref()
                        .is_some_and(|sm| sm.quick && sm.drawing.is_none() && sm.place.is_none())
                    {
                        return self.leave_sketch();
                    }
                    if let Some(sm) = &mut self.sk {
                        sm.drawing = None;
                        sm.place = None;
                        sm.edge_edit.clear();
                    }
                    self.entity_sel = None;
                    self.layers_changed = true;
                }
                Key::Enter
                    if self
                        .sk
                        .as_ref()
                        .is_some_and(|sm| sm.edge_typing() && sm.edge_edit.any_typed()) =>
                {
                    // the circle is placed where the typed distances to the edges put its centre
                    if let Some(sm) = &mut self.sk {
                        if let Some(s) = sm.snap {
                            sm.begin(s.pos);
                        }
                    }
                }
                Key::Enter => {
                    let place = self.sk.as_ref().and_then(|sm| {
                        if sm.drawing.is_none() && sm.place.is_some() {
                            sm.snap.and_then(|s| sm.place_target(s.pos))
                        } else {
                            None
                        }
                    });
                    if let Some(t) = place {
                        if let Some(sm) = &mut self.sk {
                            sm.place = None;
                            sm.begin(t);
                        }
                    } else {
                        self.finish_drawing();
                    }
                }
                Key::Backspace => {
                    if let Some(sm) = &mut self.sk {
                        sm.backspace();
                    }
                }
                _ => {}
            }
            return;
        }
        match key {
            Key::Escape => {
                if self.revolve.is_some() {
                    self.cancel_revolve();
                } else if self.move_ui.drag.is_some() {
                    self.cancel_move();
                } else if self.pull.is_some() || self.up_to.is_some() {
                    self.cancel_pull();
                } else if self.measure_escape() || self.join_cancel() {
                } else if matches!(self.tool, Tool::Pattern | Tool::Mirror) {
                    self.close_link_tool();
                } else if self.tool == Tool::Shell {
                    self.shell_close();
                } else if self.tool == Tool::Text {
                    self.text_close();
                } else {
                    self.clear_selection();
                    self.end_tools();
                }
            }
            Key::Enter => {
                if self.revolve.as_ref().is_some_and(|r| r.axis.is_some()) {
                    self.commit_revolve();
                } else if self.tool == Tool::Loft && self.loft.profiles.len() >= 2 {
                    self.apply_loft();
                } else if self.tool == Tool::Combine && self.combine.target.is_some() {
                    self.apply_combine();
                } else if self.tool == Tool::Shell && self.shell.body.is_some() {
                    self.shell_apply();
                } else if matches!(self.tool, Tool::Pattern | Tool::Mirror)
                    && (self.link_ui.armed || self.link_ui.editing.is_some())
                    && self.link_ui.pick.is_none()
                {
                    self.apply_link();
                } else if self.move_ui.drag.is_some() {
                    self.commit_move();
                } else if self.pull.is_some() {
                    self.commit_pull();
                }
            }
            Key::Backspace => {
                if let Some(d) = self.move_ui.drag.as_mut() {
                    d.pop_typed();
                    self.layers_changed = true;
                } else if let Some(p) = &mut self.pull {
                    p.typed.pop();
                    self.update_pull_preview();
                }
            }
            Key::S => self.tool = Tool::Select,
            Key::P => self.tool = Tool::Pull,
            // M on selected shapes of a sketch (and no marked body): the fields of their move (D168); else the tool Move of bodies
            Key::M if self.selected_shapes().is_some() && self.marked_bodies().is_empty() => {
                self.toggle_sketch_move()
            }
            Key::M => self.tool = Tool::Move,
            Key::I => self.tool = Tool::Combine,
            Key::T => self.activate_link_tool(linktool::LinkMode::Linear),
            Key::B => self.activate_link_tool(linktool::LinkMode::Mirror),
            Key::L if modifiers.shift => self.begin_quick_sketch(SkTool::Line),
            Key::L => self.activate_loft(),
            Key::W => self.activate_sweep(),
            Key::H => self.activate_helix(),
            Key::O => self.activate_shell(),
            Key::Q => self.toggle_xray(),
            Key::Y => self.toggle_section(),
            Key::G => self.activate_text(),
            // D (Drill) is free in the 3D view (in a sketch it leaves the sketch)
            // a second D pressed at once after the D that left a sketch is the same tap twice: it does not start the Hole
            Key::D
                if self
                    .left_sketch_by_d
                    .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(700)) => {}
            Key::D => self.activate_hole(),
            Key::K => self.enter_sketch(),
            // the drawing tools from the 3D view (L stays the Loft here: the line is Shift+L or its button)
            Key::R => self.begin_quick_sketch(SkTool::Rect),
            Key::C => self.begin_quick_sketch(SkTool::Circle),
            Key::A => self.begin_quick_sketch(SkTool::Arc),
            Key::X => self.begin_quick_sketch(SkTool::Axis),
            Key::N => self.begin_plane_at(),
            // Select only selects (D177): "Up to" is a pull and belongs to the tool Pull
            Key::U if self.tool == Tool::Select => self.set_status(
                tr("Select only selects: P pulls what is selected (then U pulls it up to a target)"),
                false,
            ),
            Key::U => self.begin_up_to(),
            Key::E => self.activate_measure(),
            Key::F => self.activate_fill(),
            Key::J => self.activate_join(),
            _ => {}
        }
        let _ = rect;
    }

    fn delete_selected(&mut self) {
        if !self.idle() {
            return;
        }
        let cmd = if self.entity_multi.len() > 1
            && self
                .entity_multi
                .iter()
                .all(|(s, _)| *s == self.entity_multi[0].0)
        {
            Command::DeleteEntities {
                sketch: self.entity_multi[0].0,
                entities: self.entity_multi.iter().map(|(_, e)| *e).collect(),
            }
        } else if let Some((sketch, entity)) = self.entity_sel {
            Command::DeleteEntity { sketch, entity }
        } else if let Some((sketch, region)) = self.region_sel {
            Command::DeleteRegionShapes { sketch, region }
        } else if let Some(sketch) = self.sketch_sel {
            Command::DeleteSketch { sketch }
        } else if let Some(curve) = self.curve_sel {
            Command::DeleteCurve { curve }
        } else if let Some(body) = self.body_sel {
            Command::DeleteBody { body }
        } else {
            return;
        };
        self.run_doc_command(cmd, "Deleted (Ctrl+Z brings it back)");
    }

    /// Applies a command at once (the quick ones: delete, hide, rename) and refreshes what depends on it.
    fn run_doc_command(&mut self, cmd: Command, ok_text: &str) {
        if !self.idle() {
            return;
        }
        let bodies_change = matches!(
            cmd,
            Command::DeleteBody { .. }
                | Command::SetVisible {
                    target: ItemId::Body(_) | ItemId::Link(_) | ItemId::Group(_),
                    ..
                }
                | Command::DeleteLink { .. }
                | Command::SetBodyColor { .. }
                | Command::SetBodiesColor { .. }
                | Command::SetBodiesVisible { .. }
                | Command::SetFaceColor { .. }
        );
        // what only changes how bodies look or what they are made of: the marked bodies stay marked, so that the next action of the menu (hide, colour, material) is for all of them
        let keep_marks = matches!(
            cmd,
            Command::SetBodyColor { .. }
                | Command::SetBodiesColor { .. }
                | Command::SetFaceColor { .. }
                | Command::SetBodiesVisible { .. }
                | Command::SetVisible {
                    target: ItemId::Body(_),
                    ..
                }
                | Command::SetMaterial { .. }
                | Command::SetBodiesMaterial { .. }
                | Command::SetDocumentMaterial { .. }
        );
        let marks = keep_marks.then(|| (self.selection.clone(), self.body_sel, self.move_sel.clone()));
        // a command that is made here and not on the worker can still change bodies (a curve edited, the sweeps along it follow): their
        // meshes are made again whatever the command was
        let before: Vec<(BodyId, rolidium_kernel::Solid)> = self
            .doc
            .bodies()
            .iter()
            .map(|b| (b.id, b.solid.clone()))
            .collect();
        match self.doc.apply(cmd) {
            Ok(_) => {
                let after = self.doc.bodies();
                let bodies_change = bodies_change
                    || before.len() != after.len()
                    || before
                        .iter()
                        .zip(after)
                        .any(|((id, s), b)| *id != b.id || !s.is_same_solid(&b.solid));
                self.clear_selection();
                if let Some((faces, body, moved)) = marks {
                    let alive = |b: &BodyId| self.doc.body(*b).is_some();
                    self.selection = faces.into_iter().filter(|(b, _)| alive(b)).collect();
                    self.body_sel = body.filter(alive);
                    self.move_sel = moved.into_iter().filter(alive).collect();
                }
                if let Some(sm) = &mut self.sk {
                    sm.drawing = None;
                    if sm.sketch.is_some_and(|id| self.doc.sketch(id).is_none()) {
                        sm.sketch = None;
                    }
                }
                self.layers_changed = true;
                if bodies_change {
                    self.request_meshes();
                }
                self.set_status(ok_text, false);
            }
            Err(e) => self.set_status(e.to_string(), true),
        }
    }

    /// The item under the pointer, for the right-click menu.
    fn context_target(&self, hovered_face: Option<(BodyId, u32)>) -> Option<CtxTarget> {
        match (self.hover_obj, self.hover_region, hovered_face) {
            (Some(Obj::Entity(s, e)), _, _) => Some(CtxTarget::Entity(s, e)),
            (Some(Obj::Edge(b, e)), _, _) => Some(CtxTarget::Edge(b, e)),
            (None, Some((s, i)), _) => Some(CtxTarget::Region(s, i)),
            (None, None, Some((b, _))) => Some(CtxTarget::Body(b)),
            _ => None,
        }
    }

    fn context_menu_ui(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.ctx_target else {
            ui.close();
            return;
        };
        let mut chosen: Option<(Command, &str)> = None;
        match t {
            CtxTarget::Entity(sketch, entity) => {
                if ui.button(tr("Delete")).clicked() {
                    chosen = Some((
                        Command::DeleteEntity { sketch, entity },
                        "Deleted (Ctrl+Z brings it back)",
                    ));
                }
                let shape = self
                    .doc
                    .sketch(sketch)
                    .map_or(vec![entity], |k| k.sketch.shape_of(entity));
                self.shape_menu_items(ui, sketch, shape);
            }
            CtxTarget::Region(sketch, region) => {
                if ui.button(tr("Delete")).clicked() {
                    chosen = Some((
                        Command::DeleteRegionShapes { sketch, region },
                        "Deleted (Ctrl+Z brings it back)",
                    ));
                }
                if ui.button(tr("Delete sketch")).clicked() {
                    chosen = Some((
                        Command::DeleteSketch { sketch },
                        "Deleted (Ctrl+Z brings it back)",
                    ));
                }
                let shapes = self.region_shapes(sketch, region);
                self.shape_menu_items(ui, sketch, shapes);
            }
            CtxTarget::Body(body) => {
                if ui.button(tr("Delete body")).clicked() {
                    chosen = Some((Command::DeleteBody { body }, "Deleted (Ctrl+Z brings it back)"));
                }
                let dup = ui.button(tr("Duplicate")).on_hover_text(tr(
                    "A copy of the body (Ctrl+D); Ctrl+C and Ctrl+V carry a body to another document too",
                ));
                self.probe_widget("ctx_duplicate_body", dup.rect);
                if dup.clicked() {
                    self.duplicate(Some(body));
                    ui.close();
                }
                let hide = ui.button(tr("Hide"));
                self.probe_widget("ctx_hide_body", hide.rect);
                if hide.clicked() {
                    // a body of several that are marked: all of them are hidden in one step
                    let marked = self.marked_bodies();
                    chosen = Some(if marked.len() > 1 && marked.contains(&body) {
                        (
                            Command::SetBodiesVisible {
                                bodies: marked,
                                visible: false,
                            },
                            "Hidden",
                        )
                    } else {
                        (
                            Command::SetVisible {
                                target: ItemId::Body(body),
                                visible: false,
                            },
                            "Hidden",
                        )
                    });
                }
                // R3-2: the faces of the body (of all the marked bodies) that nearly coincide put on one surface each, within the tolerance beside
                ui.horizontal(|ui| {
                    let repair = ui.button(tr("Repair faces")).on_hover_text(tr(
                        "Faces of the same kind (planes, cylinders, cones, spheres) that are at most the tolerance apart are put on one surface: operations over them then work. The volume changes only by what the move takes",
                    ));
                    self.probe_widget("ctx_repair_faces", repair.rect);
                    let field = ui.add(
                        crate::numfield::drag(&mut self.repair_tolerance)
                            .range(0.0001..=1.0)
                            .speed(0.001)
                            .max_decimals(4)
                            .suffix(" mm"),
                    );
                    self.ctx_field = Some(field.rect);
                    field.on_hover_text(tr("The tolerance: how far apart faces may be to be put on one surface"));
                    if repair.clicked() {
                        let marked = self.marked_bodies();
                        let bodies = if marked.len() > 1 && marked.contains(&body) {
                            marked
                        } else {
                            vec![body]
                        };
                        ui.close();
                        self.submit(Command::RepairFaces {
                            bodies,
                            tolerance: self.repair_tolerance,
                            then: None,
                        });
                    }
                });
                let face = self.ctx_face.filter(|(b, _)| *b == body).map(|(_, f)| f);
                if let Some(c) = self.body_look_menu(ui, body, face) {
                    let text = if matches!(c, Command::SetBodiesMaterial { .. }) {
                        "Material changed"
                    } else {
                        "Colour"
                    };
                    chosen = Some((c, text));
                }
            }
            CtxTarget::Edge(body, edge) => {
                for (chamfer, name) in [(false, "Round"), (true, "Chamfer")] {
                    if ui.button(tr(name)).clicked() {
                        self.clear_selection();
                        self.edge_sel = vec![(body, edge)];
                        self.edge_chamfer = chamfer;
                        self.tool = Tool::Pull;
                        self.layers_changed = true;
                        self.set_status("Type the size and press Enter, or drag the edge", false);
                        ui.close();
                    }
                }
            }
        }
        if let Some((cmd, text)) = chosen {
            ui.close();
            self.run_doc_command(cmd, text);
        }
    }

    /// About, with the "Support development" section (also what the Donate button opens).
    #[allow(deprecated)]
    /// Starts writing the diagnostics zip to the Documents folder (in the background).
    fn start_save_diagnostics(&mut self, ctx: &egui::Context) {
        let job = std::sync::Arc::new(std::sync::Mutex::new(None));
        let slot = job.clone();
        let (desc, backend, stext, summary) = (
            self.adapter_description.clone(),
            self.settings.backend.clone(),
            self.settings.diagnostic_text(),
            self.summary_for(ctx),
        );
        let c = ctx.clone();
        std::thread::spawn(move || {
            let path = crate::diagnose::default_path();
            let r = crate::diagnose::write_zip(&path, Some(&desc), &backend, &stext, &summary).map(|()| path);
            if let Ok(mut s) = slot.lock() {
                *s = Some(r);
            }
            c.request_repaint();
        });
        self.diagnostics_job = Some(job);
        self.diagnostics_error = None;
    }

    /// The recording mode and the replay of a build draw no helper labels, fields or snap marks beside the cursor.
    pub(super) fn helpers_hidden(&self) -> bool {
        self.record.on || self.replay.open
    }

    fn presentation(&self) -> bool {
        self.presentation_override.unwrap_or_else(presentation_env)
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let mut open = true;
        let mut restart_guide = false;
        let addr = crate::support::ADDRESSES[self.donate_idx.min(2)];
        let scroll = std::mem::take(&mut self.about_scroll);
        egui::Window::new(tr("About"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.label(egui::RichText::new("Rolidium").strong().size(20.0));
                ui.label(tr("Direct modeling CAD (Alpha - developer version)"));
                ui.label(trf("Version {}", &[crate::version_string()]));
                ui.label(trf("Developed by {}", &["Martin Vorel".to_string()]));
                ui.label(trf("Published by {}", &["Rolid spol. s r.o. (connect@rolid.com)".to_string()]));
                ui.label(tr("Licence: AGPL-3.0-only. Files you create belong to you."));
                if ui.button(tr("Run the guide again")).clicked() {
                    restart_guide = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Web")).on_hover_text(rolidium_net::urls::WEB).clicked() {
                        crate::diagnose::open_path(std::path::Path::new(rolidium_net::urls::WEB));
                    }
                    if ui
                        .button(tr("Support forum"))
                        .on_hover_text(rolidium_net::urls::FORUM)
                        .clicked()
                    {
                        crate::diagnose::open_path(std::path::Path::new(rolidium_net::urls::FORUM));
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Feedback and bug reports")).clicked() {
                        crate::diagnose::open_path(std::path::Path::new(crate::ISSUES_URL));
                    }
                    if ui.button(tr("Third-party licences")).clicked() {
                        match crate::third_party_licenses_path() {
                            Some(p) => crate::diagnose::open_path(&p),
                            None => crate::diagnose::open_path(std::path::Path::new(crate::SOURCE_URL)),
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let busy = self.diagnostics_job.is_some();
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr("Save diagnostics")))
                        .on_hover_text(tr("Saves a zip with the graphics adapters, the log and test pictures, to send with a bug report. It contains no personal paths."))
                        .clicked()
                    {
                        self.start_save_diagnostics(ctx);
                    }
                    if busy {
                        ui.spinner();
                        if ui.button(tr("Cancel")).clicked() {
                            crate::diagnose::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
                if let Some(job) = &self.diagnostics_job {
                    let done = job.lock().ok().and_then(|mut s| s.take());
                    if let Some(r) = done {
                        match r {
                            Ok(p) => self.diagnostics_saved = Some(p),
                            Err(e) if e == "cancelled" => {}
                            Err(e) => self.diagnostics_error = Some(e),
                        }
                        self.diagnostics_job = None;
                    }
                }
                if let Some(p) = self.diagnostics_saved.clone() {
                    ui.label(trf("Saved to {}", &[p.display().to_string()]));
                    if ui.button(tr("Open the folder")).clicked() {
                        if let Some(d) = p.parent() {
                            crate::diagnose::open_folder(d);
                        }
                    }
                }
                if let Some(e) = &self.diagnostics_error {
                    ui.colored_label(crate::theme::rgb(255, 120, 110), trf("Cannot save the diagnostics: {}", std::slice::from_ref(e)));
                }
                ui.separator();
                let head = ui.label(egui::RichText::new(tr("Support development")).strong());
                if scroll {
                    head.scroll_to_me(Some(egui::Align::TOP));
                }
                ui.label(tr("Rolidium is developed in spare time. If it is useful to you, you can support it with Bitcoin."));
                ui.add(egui::Label::new(egui::RichText::new(addr).monospace()).selectable(true));
                if let Some((w, modules)) = crate::support::qr_modules(addr) {
                    let px = 6.0;
                    let size = (w as f32 + 8.0) * px;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, 0.0, Color32::WHITE);
                    for y in 0..w {
                        for x in 0..w {
                            if modules[y * w + x] {
                                let p = rect.min + Vec2::new((x as f32 + 4.0) * px, (y as f32 + 4.0) * px);
                                painter.rect_filled(Rect::from_min_size(p, Vec2::splat(px)), 0.0, Color32::BLACK);
                            }
                        }
                    }
                }
                if ui.button(tr("Copy")).clicked() {
                    ctx.copy_text(addr.to_string());
                }
                ui.weak(tr("Nothing is sent anywhere; this is just an address."));
            });
        if !open {
            self.about_open = false;
        }
        if restart_guide {
            self.about_open = false;
            self.restart_guide();
        }
    }

    /// K without a flat face selected: which base plane to sketch on.
    #[allow(deprecated)]
    fn plane_window(&mut self, ctx: &egui::Context) {
        if !self.plane_pick {
            return;
        }
        if self.quick_tool.is_some() {
            // the face is chosen in the view (a hint at the cursor); Esc stops
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_quick_sketch();
            }
            return;
        }
        let mut choice: Option<PlaneDef> = None;
        let mut cancel = false;
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            choice = Some(PlaneDef::base());
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel = true;
        }
        egui::Window::new(tr("Sketch plane"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tr("Choose the plane to sketch on (Enter = XY)"));
                ui.horizontal(|ui| {
                    if ui.button("XY").clicked() {
                        choice = Some(PlaneDef::base());
                    }
                    if ui.button("XZ").clicked() {
                        choice = Some(PlaneDef::xz());
                    }
                    if ui.button("YZ").clicked() {
                        choice = Some(PlaneDef::yz());
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        if let Some(p) = choice {
            self.enter_sketch_on(p);
        } else if cancel {
            self.plane_pick = false;
        }
    }

    #[allow(deprecated)]
    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((target, text)) = &mut self.rename else {
            return;
        };
        let target = *target;
        let mut done: Option<bool> = None;
        egui::Window::new(tr("Rename"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(220.0));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    done = Some(true);
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("OK")).clicked() {
                        done = Some(true);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) => {
                let name = text.clone();
                self.rename = None;
                self.run_doc_command(Command::Rename { target, name }, "Renamed");
            }
            Some(false) => self.rename = None,
            None => {}
        }
    }

    fn typed_char(&mut self, ch: char, rect: Rect) {
        if let Some(h) = &mut self.hole_drag {
            h.edit.type_char(ch);
            h.update(h.cur, 0.0);
            self.layers_changed = true;
            return;
        }
        if let Some(h) = &mut self.shape_drag {
            h.edit.type_char(ch);
            h.update(h.raw, 0.0, true);
            self.layers_changed = true;
            return;
        }
        if self.tool == Tool::Pattern
            && self.link_ui.pick == Some(linktool::LinkPick::Point)
            && self.link_ui.second.is_some()
        {
            self.link_ui.second_edit.type_char(ch);
            self.layers_changed = true;
            return;
        }
        if self.line3_typed(ch) {
            return;
        }
        if let Some(pm) = &mut self.plane_move {
            let ch = if ch == ',' { '.' } else { ch };
            if ch.is_ascii_digit() || ch == '.' || (ch == '-' && pm.typed.is_empty()) {
                pm.typed.push(ch);
                if let (Some(v), Some(sm)) = (parse_num(&pm.typed), self.sk.as_mut()) {
                    sm.set_offset(v);
                }
            }
            return;
        }
        if let Some(sm) = &mut self.sk {
            sm.type_char(ch);
            return;
        }
        if !(ch.is_ascii_digit() || ch == '.' || ch == ',' || ch == '-') {
            return;
        }
        let ch = if ch == ',' { '.' } else { ch };
        if let Some(rv) = self.revolve.as_mut() {
            if rv.axis.is_some() {
                rv.text.push(ch);
                self.update_revolve_preview();
            }
            return;
        }
        if self.tool == Tool::Move {
            if let Some(d) = self.move_ui.drag.as_mut() {
                d.push_typed(ch);
                self.layers_changed = true;
            }
            return;
        }
        if self.pull.is_none() && self.tool == Tool::Pull && self.idle() {
            // Typing a number with a face or region selected starts a numeric pull.
            if !self.edge_sel.is_empty() {
                let body = self.edge_sel[0].0;
                let edges: Vec<u32> = self
                    .edge_sel
                    .iter()
                    .filter(|(b, _)| *b == body)
                    .map(|(_, e)| *e)
                    .collect();
                self.begin_edge_pull(
                    body,
                    edges,
                    rect.center() - rect.min.to_vec2(),
                    Rect::from_min_size(Pos2::ZERO, rect.size()),
                );
            }
            let kind = if self.pull.is_some() {
                None
            } else if let Some((s, i)) = self.region_sel {
                Some(PullKind::Region { sketch: s, idx: i })
            } else {
                self.selection
                    .first()
                    .map(|&(body, face)| PullKind::Face { body, face })
            };
            if let Some(kind) = kind {
                self.begin_pull(
                    kind,
                    rect.center() - rect.min.to_vec2(),
                    Rect::from_min_size(Pos2::ZERO, rect.size()),
                );
            }
        }
        if let Some(p) = &mut self.pull {
            if ch == '-' && !p.typed.is_empty() {
                return;
            }
            p.typed.push(ch);
            self.update_pull_preview();
        }
    }

    fn ndc(p: Pos2, rect: Rect) -> glam::Vec2 {
        glam::Vec2::new(
            (p.x - rect.min.x) / rect.width() * 2.0 - 1.0,
            1.0 - (p.y - rect.min.y) / rect.height() * 2.0,
        )
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let t0 = Instant::now();
        self.viewport_inner(ui);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.work_ms[1] = self.work_ms[1] * 0.9 + ms * 0.1;
    }

    fn viewport_inner(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.viewport_rect = rect;
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let aspect = rect.width() / rect.height().max(1.0);
        self.refresh_regions();

        // Camera control
        let (shift, scroll) = ctx.input(|i| (i.modifiers.shift, i.smooth_scroll_delta.y));
        let pointer = resp.hover_pos().or_else(|| ctx.input(|i| i.pointer.latest_pos()));
        // the wheel goes through the planes proposed at a point while the tool Sketch plane points at one
        // (the point under the pointer now, too: the first turn of the wheel onto a face or an edge must not zoom, D175)
        let wheel_taken = self.plane_at.as_ref().is_some_and(|p| {
            p.free.is_none()
                && (p.hover.is_some()
                    || (scroll.abs() > 0.0
                        && pointer.is_some_and(|q| self.plane_hover_at(q, rect).is_some())))
        });
        if resp.hovered() && scroll.abs() > 0.0 && !wheel_taken {
            if let Some(p) = pointer {
                self.camera
                    .zoom_at(Self::ndc(p, rect), aspect, (scroll * 0.0025).exp());
            }
        }
        let delta = resp.drag_delta();
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            if shift {
                self.camera.pan(delta.x, delta.y, rect.height());
            } else {
                self.camera.orbit(delta.x, delta.y);
            }
        }

        let ray = pointer.map(|p| self.camera.ray(Self::ndc(p, rect), aspect));
        // What is under the pointer is found now on the processor whenever it matters: at a press, a release, a click, a double click and the start of a drag
        // (at the place where the button went down) always, and on every frame when the shown meshes are not huge. The read-back of the graphics card
        // answers for the place the pointer was a few frames ago, so it is only used for the highlight of a big scene, never for what a click takes.
        let (pressed, released, press_origin) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.press_origin(),
            )
        });
        let click_frame = pressed
            || released
            || resp.clicked()
            || resp.double_clicked()
            || resp.drag_started()
            || resp.secondary_clicked();
        let pick_pointer = if pressed || resp.drag_started() {
            press_origin.or(pointer)
        } else {
            pointer
        };
        let small_scene = self.meshes.iter().map(|m| m.mesh.triangle_count()).sum::<usize>() < 300_000;
        self.sync_pick = None;
        if resp.hovered() && (click_frame || small_scene) && !self.async_pick_only {
            if let Some(at) = pick_pointer {
                let id = self.cpu_pick_id(at, rect);
                self.hover_id = id;
                self.sync_pick = Some(id);
            }
        }
        let mut hovered_face = if resp.hovered() { self.hovered_face() } else { None };
        if self.probe.is_some() && (released || pressed) {
            let line = format!(
                "{} at {:?} face {:?} clicked {} hovered {}",
                if pressed { "press" } else { "release" },
                pick_pointer.map(|p| (p.x.round(), p.y.round())),
                hovered_face,
                resp.clicked(),
                resp.hovered()
            );
            self.click_total += u64::from(pressed);
            self.click_log.push(line);
            if self.click_log.len() > 400 {
                self.click_log.remove(0);
            }
        }
        let prev_hover_region = self.hover_region;
        let prev_obj = self.hover_obj;
        let t_pointer = Instant::now();
        // while the view is turned or moved (the middle or the right button is down) nothing is picked: the picture changes every frame
        let camera_drag = ctx.input(|i| i.pointer.middle_down() || i.pointer.secondary_down());
        self.hover_obj = match (resp.hovered() && !camera_drag, pick_pointer, self.pull.is_some()) {
            (true, Some(p), false) => {
                let entities = self.sk.as_ref().is_none_or(|s| s.tool == SkTool::None);
                let hit = self.pick_object_d(p, rect, self.sk.is_none(), entities);
                // A narrow round or chamfer face must stay clickable: unless the pointer is right on the
                // edge, the face under it wins.
                match (hit, hovered_face) {
                    (Some((Obj::Edge(..), d)), Some((b, f))) if d > 2.5 && self.is_blend_face(b, f) => None,
                    (h, _) => h.map(|(o, _)| o),
                }
            }
            (_, _, true) => self.hover_obj,
            _ => None,
        };
        // Tools that work with regions take the region under the pointer even right at its outline, where the outline
        // (a sketch shape) would otherwise win.
        let region_tool = match self.tool {
            Tool::Loft | Tool::Pull | Tool::Combine => true,
            Tool::Sweep => self.sweep.profile.is_none(),
            _ => false,
        };
        if region_tool
            && self.sk.is_none()
            && self.pull.is_none()
            && matches!(self.hover_obj, Some(Obj::Entity(..)))
        {
            if let Some((o, d)) = ray {
                if self.pick_region(o, d, hovered_face).is_some() {
                    self.hover_obj = None;
                }
            }
        }
        let mut shape_region: Option<(SketchId, usize)> = None;
        // D178: what is nearer the camera wins. A body edge near the pointer gives way to a sketch region or shape lying in a plane in front of it or through it
        // (a circle drawn over the edge of the face it lies on): a drag there pulls the region and starts no round.
        if region_tool
            && self.sk.is_none()
            && self.pull.is_none()
            && matches!(self.hover_obj, Some(Obj::Edge(..)))
        {
            if let (Some((o, d)), Some(p)) = (ray, pick_pointer) {
                if let Some(r) = self.sketch_before_edge(p, rect, o, d, hovered_face) {
                    self.hover_obj = None;
                    shape_region = r;
                }
            }
        }
        self.pull_hover_face = hovered_face;
        {
            let ms = t_pointer.elapsed().as_secs_f32() * 1000.0;
            self.work_ms[2] = self.work_ms[2] * 0.9 + ms * 0.1;
        }
        if prev_obj != self.hover_obj {
            self.layers_changed = true;
        }
        // choosing the sketch plane with the mouse also works before any sketch exists
        if self.plane_at.is_some() {
            self.hover_region = None;
            // the wheel as it was turned (not spread over frames): one notch is one proposal (D175)
            // (a frame that egui lays out again sees the same events: they count once)
            let first_pass = ctx.current_pass_index() == 0;
            let raw = ctx.input(|i| {
                i.raw
                    .events
                    .iter()
                    .map(|e| match e {
                        egui::Event::MouseWheel { unit, delta, .. } => match unit {
                            egui::MouseWheelUnit::Line => delta.y * 40.0,
                            egui::MouseWheelUnit::Page => delta.y * rect.height(),
                            _ => delta.y,
                        },
                        _ => 0.0,
                    })
                    .sum::<f32>()
            });
            let raw = if first_pass { raw } else { 0.0 };
            self.plane_at_input(&resp, pointer, rect, raw);
        } else if self.sk.is_some() || self.plane_pick {
            self.hover_region = None;
            self.sketch_input(&resp, pointer, ray, rect);
        } else {
            self.hover_region = match (resp.hovered(), ray) {
                (true, Some((o, d))) if self.pull.is_none() && self.tool != Tool::Measure => {
                    self.pick_region(o, d, hovered_face)
                }
                _ => self.hover_region.filter(|_| self.pull.is_some()),
            };
            if self.hover_obj.is_some() {
                self.hover_region = None;
            }
            // the pointer on a shape of a sketch in front of a body edge: the region the shape bounds (D178)
            if self.hover_region.is_none() && self.pull.is_none() {
                self.hover_region = shape_region;
            }
            if self.hover_region.is_some() || self.hover_obj.is_some() {
                hovered_face = None;
            }
            self.tool_input(&resp, pointer, rect, hovered_face);
        }
        if prev_hover_region != self.hover_region {
            self.layers_changed = true;
        }
        // A short right click (no drag) opens the context menu; dragging with it still orbits.
        let no_menu = std::mem::take(&mut self.no_ctx_menu);
        if resp.secondary_clicked() && !no_menu {
            let raw_face = if resp.hovered() { self.hovered_face() } else { None };
            self.ctx_target = self.context_target(raw_face);
            self.ctx_face = raw_face;
        }
        if !no_menu {
            // a menu closes at any click; a click into its number field (the tolerance of Repair faces) is for typing, so there only a click outside closes it (R3-7)
            let in_field = self
                .ctx_field
                .zip(ui.input(|i| i.pointer.interact_pos()))
                .is_some_and(|(r, p)| r.contains(p));
            egui::Popup::context_menu(&resp)
                .close_behavior(if in_field {
                    egui::PopupCloseBehavior::CloseOnClickOutside
                } else {
                    egui::PopupCloseBehavior::CloseOnClick
                })
                .show(|ui| {
                    self.ctx_field = None;
                    self.context_menu_ui(ui);
                });
        }

        let before = self.tool_mark();
        self.handle_keys(&ctx, rect);
        self.after_tool_start(before);
        // Whatever a click, a release or a key did shows in the next frame too (the status line and the panels are drawn before the model area): a
        // frame always follows an input, also when the pointer does not move afterwards.
        if ctx.input(|i| {
            i.pointer.any_pressed()
                || i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::WindowFocused(_)
                    )
                })
        }) {
            ctx.request_repaint();
        }

        // Hand the frame to the renderer
        let size_px = [
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        ];
        let pick_at = pointer.filter(|p| rect.contains(*p) && resp.hovered()).map(|p| {
            let l = (p - rect.min) * ppp;
            [l.x.max(0.0) as u32, l.y.max(0.0) as u32]
        });
        let (busy_pick, pick_serial) = {
            let r = self.render_state.renderer.read();
            match r.callback_resources.get::<Resources>() {
                Some(res) => {
                    self.hover_id = self.sync_pick.unwrap_or_else(|| res.renderer.pick_result());
                    (res.renderer.pick_busy(), res.renderer.pick_serial())
                }
                None => (false, 0),
            }
        };
        self.gfx_tick();
        // a read-back was started since the last frame: what was asked for is being done
        if pick_serial != self.pick_serial {
            self.pick_serial = pick_serial;
            self.pick_dirty = false;
        }
        // nothing moves and nothing is computed: no frame is drawn (a finished calculation and every input wake the window by themselves)
        let pointer_moved = self.last_pointer != pointer;
        self.repaint_why = (pointer_moved, busy_pick, false, false);
        if pointer_moved || busy_pick {
            ctx.request_repaint();
        }
        self.last_pointer = pointer;
        if pick_at.is_none() && !pointer.is_some_and(|p| rect.contains(p) && resp.hovered()) {
            self.hover_id = ID_NONE;
        }

        self.plane_section_update();
        let grid = self.sk.as_ref().map(|sm| GridPlane {
            origin: sm.plane.origin.as_vec3(),
            u: sm.plane.x_dir.as_vec3(),
            v: sm.plane.y_dir().as_vec3(),
        });
        let sig = self.layers_signature();
        if sig != self.layers_sig {
            // a tool, a panel or a document went away or came: its temporary drawings must go with it, not wait for the next zoom
            self.layers_sig = sig;
            self.layers_changed = true;
        }
        let layers = if std::mem::take(&mut self.layers_changed) {
            let t_layers = Instant::now();
            let l = self.build_layers();
            crate::prof::add("build_layers", t_layers.elapsed().as_secs_f32() * 1000.0);
            self.drawn_curve_vertices = l
                .iter()
                .filter(|d| d.thick_color == curvetools::CURVE_COLOR)
                .map(|d| d.thick.len())
                .sum();
            self.drawn_sk_preview = l
                .iter()
                .filter(|d| d.line_color == [0.35, 0.65, 1.0, 1.0])
                .map(|d| d.lines.len())
                .sum();
            Some(l)
        } else {
            None
        };
        self.pump_edge_preview();
        let scene_sent = self.meshes_changed;
        let render_ids = scene_sent || self.camera != self.last_cam || size_px != self.last_size;
        self.repaint_why.2 = scene_sent;
        self.repaint_why.3 = self.camera != self.last_cam || size_px != self.last_size;
        // the pick read-back (what is under the pointer) is asked for when the pointer or the picture changed, not every frame: a
        // pick in flight keeps the window repainting, so a pick on every frame would draw frames for ever
        if pointer_moved || render_ids {
            self.pick_dirty = true;
        }
        let pick_at = if self.pick_dirty { pick_at } else { None };
        self.last_cam = self.camera;
        self.last_size = size_px;
        let scene_radius = self.scene_radius();
        let (result, result_scale) = self.analysis_scene(&ctx);
        let hover_shown = self.hover_highlight();
        self.trace_hover(pointer, hover_shown);
        let cb = ViewportCb {
            frame: Frame {
                camera: self.camera,
                hover: hover_shown,
                selected: self.selected_ids(),
                body_marks: self.body_marks(),
                size: size_px,
                grid,
                render_ids,
                grid_levels: if self.record.on && !self.record.grid {
                    None
                } else {
                    Some(self.grid_levels(rect))
                },
                scene_radius,
                xray: self.xray,
                xray_bodies: self.xray_bodies.iter().copied().collect(),
                xray_alpha: 1.0 - self.xray_transparency,
                hidden_bodies: {
                    let mut h = self.hidden_bodies();
                    h.extend(self.analysis_hidden());
                    h
                },
                clip: self.view_clip(),
            },
            pick_at,
            new_bodies: if std::mem::take(&mut self.meshes_changed) {
                Some(self.body_override.clone().unwrap_or_else(|| self.meshes.clone()))
            } else {
                None
            },
            preview: if std::mem::take(&mut self.preview_changed) {
                Some(self.preview.clone())
            } else {
                None
            },
            layers,
            result,
            result_scale,
        };
        ui.painter()
            .add(egui_wgpu::Callback::new_paint_callback(rect, cb));
        self.analysis_overlay(&ctx, ui, rect, pointer);

        // Pull numeric label near the cursor
        if let (Some(p), Some(cur)) = (&self.pull, pointer) {
            let d = self.effective_distance(p.kind, p.distance());
            let mut text = if p.typed.is_empty() {
                format!("{} mm", fmt_signed(d as f64))
            } else {
                format!("{} mm", p.typed)
            };
            if self.pull_mode != PullMode::Auto && !matches!(p.kind, PullKind::Edges { .. }) {
                text.push_str(&format!(
                    " [{}]",
                    tr(match self.pull_mode {
                        PullMode::Add => "Add",
                        PullMode::New => "New body",
                        _ => "Cut",
                    })
                ));
            }
            let painter = ui.painter().with_clip_rect(rect);
            crate::viewlabel::text(
                &painter,
                cur + Vec2::new(16.0, -22.0),
                egui::Align2::LEFT_BOTTOM,
                text,
                egui::FontId::proportional(16.0),
                crate::theme::rgb(255, 230, 140),
            );
            if let Some(why) = &self.mesh_ui.blocked {
                crate::viewlabel::text(
                    &painter,
                    cur + Vec2::new(16.0, 22.0),
                    egui::Align2::LEFT_TOP,
                    meshtool::short_reason(why),
                    egui::FontId::proportional(15.0),
                    crate::theme::rgb(255, 110, 100),
                );
            }
            // What the distance is attached to: a marker at the cursor and, for a vertex, a ring on it.
            if let Some(t) = &p.snap {
                let green = crate::theme::rgb(120, 255, 160);
                let label = match t {
                    SnapTarget::Face { .. } => tr("snap: face"),
                    SnapTarget::Vertex(_) => tr("snap: vertex"),
                    SnapTarget::Grid => tr("snap: grid"),
                };
                let mark = cur + Vec2::new(10.0, 10.0);
                match t {
                    SnapTarget::Face { .. } => drop(painter.rect_stroke(
                        Rect::from_center_size(mark, Vec2::splat(9.0)),
                        0.0,
                        Stroke::new(2.0, green),
                        egui::StrokeKind::Middle,
                    )),
                    SnapTarget::Vertex(_) => drop(painter.circle_stroke(mark, 5.0, Stroke::new(2.0, green))),
                    SnapTarget::Grid => {
                        painter.line_segment(
                            [mark + Vec2::new(-5.0, 0.0), mark + Vec2::new(5.0, 0.0)],
                            Stroke::new(2.0, green),
                        );
                        painter.line_segment(
                            [mark + Vec2::new(0.0, -5.0), mark + Vec2::new(0.0, 5.0)],
                            Stroke::new(2.0, green),
                        );
                    }
                }
                crate::viewlabel::text(
                    &painter,
                    cur + Vec2::new(20.0, 16.0),
                    egui::Align2::LEFT_TOP,
                    label,
                    egui::FontId::proportional(12.0),
                    green,
                );
                if let SnapTarget::Vertex(v) = t {
                    if let Some(sp) = self.project(*v, rect) {
                        painter.circle_stroke(sp, 8.0, Stroke::new(2.5, green));
                    }
                }
            }
        }
        // a video shows the model, not the helper labels and fields at the cursor
        if self.helpers_hidden() {
            return;
        }
        self.paint_axis_labels(ui, rect);
        self.paint_grid_labels(ui, rect);
        self.paint_sketch_overlay(ui, rect);
        self.box_select_paint(ui);
        self.hole_drag_paint(ui, rect);
        self.shape_drag_paint(ui, rect);
        self.shapes_move_paint(ui, rect);
        self.second_paint(ui, rect);
        if matches!(self.tool, Tool::Pattern | Tool::Mirror) {
            self.link_cursor_paint(ui, rect);
        }
        self.empty_hint_paint(ui, rect);
        self.view_mode_chip_paint(ui, rect);
        self.trim_paint(ui, rect);
        self.spline_paint(ui, rect);
        self.shapes_paint(ui, rect);
        self.plane_move_paint(ui, rect);
        self.pull_arrow_paint(ui, rect);
        self.plane_at_paint(ui, rect);
        self.paint_curve_ends(ui, rect);
        self.move_paint(ui, rect);
        self.loft_paint(ui, rect);
        self.line3_paint(ui, rect);
        self.join_paint(ui, rect);
        self.measure_paint(ui, rect);
        self.paint_plane_labels(ui, rect);
    }

    fn tool_input(
        &mut self,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        rect: Rect,
        hovered_face: Option<(BodyId, u32)>,
    ) {
        let ctx = resp.ctx.clone();
        let local = pointer.map(|p| p - rect.min);
        let local_rect = Rect::from_min_size(Pos2::ZERO, rect.size());
        let hovered_region = self.hover_region;
        let hovered_obj = self.hover_obj;
        let mesh_rest = hovered_face.filter(|(b, f)| self.is_mesh_rest(*b, *f));
        let select = |app: &mut App, add: bool| {
            match (hovered_obj, hovered_region, hovered_face) {
                // whole bodies are chosen (a double click, the list, a rectangle): Ctrl or Shift on another body adds it, on a chosen one takes it out
                (None, None, Some((b, _)))
                    if add
                        && (app.body_sel.is_some() || !app.move_sel.is_empty())
                        && app.selection.is_empty() =>
                {
                    let mut set = app.move_sel.clone();
                    if let Some(x) = app.body_sel {
                        if !set.contains(&x) {
                            set.push(x);
                        }
                    }
                    app.clear_selection();
                    if let Some(i) = set.iter().position(|x| *x == b) {
                        set.remove(i);
                    } else {
                        set.push(b);
                    }
                    app.body_sel = set.last().copied();
                    app.move_sel = set;
                }
                // the part of a mesh that no wall or hole covers: the click takes the whole mesh
                (None, None, Some((b, _))) if mesh_rest.is_some() => {
                    app.clear_selection();
                    app.body_sel = Some(b);
                }
                // Ctrl or Shift adds a shape of a sketch to the selected ones, or takes it out (D168)
                (Some(Obj::Entity(s, e)), _, _) if add => app.toggle_entity(s, e),
                (Some(Obj::Entity(s, e)), _, _) => app.pick_entity(s, e),
                (Some(Obj::Curve(c)), _, _) => {
                    app.clear_selection();
                    app.curve_sel = Some(c);
                }
                (Some(Obj::Edge(b, e)), _, _) => {
                    app.selection.clear();
                    app.region_sel = None;
                    app.entity_sel = None;
                    app.body_sel = None;
                    if add {
                        if let Some(i) = app.edge_sel.iter().position(|x| *x == (b, e)) {
                            app.edge_sel.remove(i);
                        } else {
                            app.edge_sel.push((b, e));
                        }
                    } else {
                        app.edge_sel = vec![(b, e)];
                    }
                }
                (None, Some(r), _) => {
                    if add {
                        // Ctrl+click collects several regions (for Loft)
                        let keep_faces = app.selection.clone();
                        let keep_edges = app.edge_sel.clone();
                        let mut multi = std::mem::take(&mut app.region_multi);
                        if let Some(old) = app.region_sel {
                            if !multi.contains(&old) {
                                multi.push(old);
                            }
                        }
                        app.clear_selection();
                        if let Some(i) = multi.iter().position(|x| *x == r) {
                            multi.remove(i);
                        } else {
                            multi.push(r);
                        }
                        app.region_sel = multi.last().copied();
                        app.region_multi = multi;
                        app.selection = keep_faces;
                        app.edge_sel = keep_edges;
                    } else {
                        app.clear_selection();
                        app.region_sel = Some(r);
                        app.region_multi = vec![r];
                    }
                }
                (None, None, Some(h)) if add => {
                    app.region_sel = None;
                    app.entity_sel = None;
                    app.edge_sel.clear();
                    app.body_sel = None;
                    if let Some(i) = app.selection.iter().position(|s| *s == h) {
                        app.selection.remove(i);
                    } else {
                        app.selection.push(h);
                    }
                }
                (None, None, Some(h)) => {
                    app.clear_selection();
                    app.selection = vec![h];
                }
                (None, None, None) if !add => app.clear_selection(),
                _ => {}
            }
            app.sync_sel_order();
            app.layers_changed = true;
        };
        if self.revolve.is_some() {
            self.revolve_input(resp, pointer, rect);
            return;
        }
        if self.section_pick_click(resp, hovered_face) {
            return;
        }
        if self.stretch_pick_click(resp) {
            return;
        }
        if self.up_to.is_some() {
            if resp.clicked_by(PointerButton::Primary) {
                if let Some(p) = pointer {
                    self.finish_up_to(p, rect);
                }
            }
            return;
        }
        if !matches!(
            self.tool,
            Tool::Move | Tool::Combine | Tool::Pattern | Tool::Mirror
        ) && self.hover_body.take().is_some()
        {
            self.layers_changed = true;
        }
        // the arrow of a selected flat face or region: a drag on it pulls (D169)
        if self.pull_arrow_begin(resp, rect) {
            return;
        }
        match self.tool {
            Tool::Combine => self.combine_input(resp),
            Tool::Pattern | Tool::Mirror => self.link_input(resp),
            Tool::Loft => {
                let raw_face = self.hovered_face();
                self.loft_input(resp, raw_face, pointer, rect);
            }
            Tool::Sweep => {
                let raw_face = self.hovered_face();
                self.sweep_input(resp, pointer, rect, raw_face);
            }
            Tool::Helix => self.helix_input(resp, pointer, rect),
            Tool::Fill => self.fill_input(resp, pointer, rect),
            Tool::Shell => self.shell_input(resp, hovered_face),
            Tool::Text => self.text_input(resp, pointer, rect, hovered_face),
            Tool::Hole => self.hole_input(resp, pointer, rect, hovered_face),
            Tool::Join => self.join_input(resp, pointer, rect),
            Tool::Measure => {
                let raw_face = self.hovered_face();
                self.measure_input(resp, pointer, rect, raw_face);
            }
            Tool::Move => {
                let raw_face = self.hovered_face();
                self.move_input(resp, pointer, rect, raw_face);
            }
            Tool::Select => {
                self.shape_drag_input(resp, pointer, rect);
                self.hole_drag_input(resp, pointer, rect, hovered_face);
                // a drag from an empty place is a rectangle: what it holds entirely (left to right) or touches (right to left) is selected
                let empty = hovered_obj.is_none() && hovered_region.is_none() && hovered_face.is_none();
                self.box_select_input(resp, rect, empty);
                if self.analysis.pick_gauge {
                    self.analysis_pick_gauge(resp, pointer, rect);
                } else if self.analysis.pick_point {
                    self.analysis_pick_point(resp, pointer, rect);
                } else if resp.clicked_by(PointerButton::Primary) {
                    let add = ctx.input(|i| i.modifiers.command || i.modifiers.shift);
                    select(self, add);
                }
                // a double click takes the whole body: the Selection panel then shows the body
                if resp.double_clicked_by(PointerButton::Primary)
                    && hovered_obj.is_none()
                    && hovered_region.is_none()
                {
                    if let Some((b, _)) = hovered_face {
                        self.clear_selection();
                        self.body_sel = Some(b);
                        self.move_sel = vec![b];
                        self.layers_changed = true;
                    }
                }
            }
            Tool::Pull => {
                if resp.drag_started_by(PointerButton::Primary) && self.pull.is_none() && self.idle() {
                    // Measure from where the button went down: the drag only starts after a few pixels of
                    // movement, and those must not be lost.
                    let start_local = ctx
                        .input(|i| i.pointer.press_origin())
                        .map(|p| p - rect.min)
                        .or(local);
                    if let (Some(Obj::Edge(b, e)), Some(l)) = (hovered_obj, start_local) {
                        let edges: Vec<u32> = if self.edge_sel.contains(&(b, e)) {
                            self.edge_sel
                                .iter()
                                .filter(|(bb, _)| *bb == b)
                                .map(|(_, x)| *x)
                                .collect()
                        } else {
                            vec![e]
                        };
                        if self.begin_edge_pull(b, edges, Pos2::new(l.x, l.y), local_rect) {
                            if let Some(s) = &mut self.pull {
                                s.dragging = true;
                            }
                        }
                        return;
                    }
                    let kind = match (hovered_region, hovered_face) {
                        (Some((s, i)), _) => Some(PullKind::Region { sketch: s, idx: i }),
                        (None, Some((b, f))) => Some(PullKind::Face { body: b, face: f }),
                        (None, None) => match (self.region_sel, self.selection.first()) {
                            (Some((s, i)), _) => Some(PullKind::Region { sketch: s, idx: i }),
                            (None, Some(&(b, f))) => Some(PullKind::Face { body: b, face: f }),
                            _ => None,
                        },
                    };
                    if let (Some(kind), Some(l)) = (kind, start_local) {
                        if self.begin_pull(kind, Pos2::new(l.x, l.y), local_rect) {
                            if let Some(s) = &mut self.pull {
                                s.dragging = true;
                            }
                        }
                    }
                }
                if resp.dragged_by(PointerButton::Primary) {
                    let alt = ctx.input(|i| i.modifiers.shift);
                    let (step, grid_on) = (self.settings.grid_step, self.settings.snap);
                    let mut snap_changed = false;
                    if let (Some(p), Some(l)) = (&mut self.pull, local) {
                        if p.dragging && p.typed.is_empty() {
                            let moved = Vec2::new(l.x, l.y) - Vec2::new(p.start.x, p.start.y);
                            if matches!(p.kind, PullKind::Edges { .. }) {
                                let mm = (moved.length() / p.px_per_mm.max(1e-3)) as f64;
                                let v = if grid_on && !alt && step > 0.0 {
                                    (mm / step).round() * step
                                } else {
                                    (mm * 100.0).round() / 100.0
                                };
                                p.d_mouse = v as f32;
                            } else {
                                let mm = (moved.dot(p.axis_dir) / p.px_per_mm.max(1e-3)) as f64;
                                let (d, t) =
                                    snap::snap_distance(mm, &p.cands, p.px_per_mm as f64, step, grid_on, alt);
                                p.d_mouse = d as f32;
                                snap_changed = p.snap != t;
                                p.snap = t;
                            }
                        }
                    }
                    if snap_changed {
                        self.layers_changed = true;
                    }
                    self.update_pull_preview();
                }
                if resp.drag_stopped_by(PointerButton::Primary) {
                    if let Some(p) = &mut self.pull {
                        p.dragging = false;
                        if p.typed.is_empty() {
                            self.commit_pull();
                        } else {
                            self.set_status("Press Enter to apply the typed distance, Esc to cancel", false);
                        }
                    }
                }
                if resp.clicked_by(PointerButton::Primary) && self.pull.is_none() {
                    let add = ctx.input(|i| i.modifiers.command || i.modifiers.shift);
                    select(self, add);
                }
            }
        }
    }

    fn sketch_input(
        &mut self,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        ray: Option<(Vec3, Vec3)>,
        rect: Rect,
    ) {
        if self.plane_pick && self.sk.is_none() {
            self.plane_pick_input(resp, pointer, rect);
            return;
        }
        if self.plane_move.is_some() {
            self.plane_move_input(resp, pointer, rect);
            return;
        }
        // the arrow of the plane that a sketch always shows (D169)
        if self.plane_arrow_begin(resp, pointer, rect) {
            return;
        }
        if self.line3_active() {
            self.line3_input(resp, pointer, ray, rect);
            return;
        }
        let Some(sm) = &self.sk else { return };
        let plane = sm.plane;
        let hit = match (resp.hovered(), ray) {
            (true, Some((o, d))) => plane.ray_hit(o.as_dvec3(), d.as_dvec3()),
            _ => None,
        };
        // the Spline tool: choosing a drawing tool ends it; while it is on, the pointer is for it alone
        let tool_now = sm.tool;
        if self.spline.on && tool_now != SkTool::None {
            self.spline_cancel();
        }
        if self.spline.on {
            let raw = hit.map(|(r, _)| r);
            let mpp = raw.map_or(1.0, |r| self.mm_per_px(&plane, r, rect));
            if self.spline_input(resp, raw, mpp, rect, pointer) {
                return;
            }
        }
        // the Shapes tool, the same way (the section stays closed until it is opened again)
        if (self.shapes.on || self.shapes.offset_on) && tool_now != SkTool::None {
            self.shapes_cancel();
        }
        if self.shapes_placing() {
            let raw = hit.map(|(r, _)| r);
            if self.shapes_input(resp, raw) {
                return;
            }
        }
        // the Trim tool: choosing a drawing tool ends it; while it is on, the pointer is for it alone
        if self.trim.on && tool_now != SkTool::None {
            self.trim.on = false;
            self.trim.preview = None;
        }
        if self.trim.on {
            let raw = hit.map(|(r, _)| r);
            let mpp = raw.map_or(1.0, |r| self.mm_per_px(&plane, r, rect));
            if self.trim_input(resp, raw, mpp) {
                return;
            }
        }
        // the first point of a sketch started by a click in the 3D view: from the place of that click in the model, and the pointer where that place is seen now
        let quick_first = self.quick_first.take();
        let (hit, pointer) = match quick_first {
            Some(p) => {
                let far = p.as_vec3().distance(self.camera.eye()) as f64;
                (
                    Some((plane.to_2d(p), far)),
                    self.project(p.as_vec3(), rect).or(pointer),
                )
            }
            None => (hit, pointer),
        };
        let snap: Option<Snap> = hit.map(|(raw, _)| {
            let mpp = self.mm_per_px(&plane, raw, rect);
            // the Ctrl key held turns the grid off for the moment; the points, centres and guides still snap (D175)
            let no_grid = resp.ctx.input(|i| i.modifiers.ctrl);
            let g = if self.settings.snap && !no_grid {
                // The user's step as long as it is at least 4 px on the screen, else the grid shown.
                let step = self.settings.grid_step;
                if step / mpp >= 4.0 {
                    step
                } else {
                    self.grid_levels(rect).0 as f64
                }
            } else {
                0.0
            };
            let points = self.snap_points();
            let curves = self.snap_curves();
            // the Shift key turns the snapping off for the moment
            let off = resp.ctx.input(|i| i.modifiers.shift);
            let base = self
                .sk
                .as_ref()
                .unwrap()
                .compute_snap_ex(raw, mpp, g, &points, &curves, off);
            if off {
                base
            } else {
                self.apply_aids(base, raw, mpp, pointer, rect, &points)
            }
        });
        // (the Shift key turns every snap off, the distances to the edges included)
        let snap = if resp.ctx.input(|i| i.modifiers.shift) {
            snap
        } else {
            self.edge_dims_snap(snap, hit.map(|h| h.0), rect)
        };
        if let Some(sm) = &mut self.sk {
            sm.snap = snap;
            if snap.is_none() {
                sm.guides.clear();
                sm.real3d = None;
            }
        }
        let _ = pointer;
        // a sketch started from the 3D view by a click: the first point of the shape is where the click was
        if quick_first.is_some() {
            if let (Some(s), Some(sm)) = (snap, self.sk.as_mut()) {
                if sm.tool != SkTool::None && sm.drawing.is_none() {
                    sm.place = None;
                    sm.begin(s.pos);
                    self.layers_changed = true;
                }
            }
        }
        if self.sk.as_ref().is_some_and(|m| m.tool == SkTool::None) {
            self.shape_drag_input(resp, pointer, rect);
            let empty = !matches!(self.hover_obj, Some(Obj::Entity(..)));
            self.box_select_input(resp, rect, empty);
        }
        if resp.clicked_by(PointerButton::Primary) && self.sk.as_ref().is_some_and(|m| m.tool == SkTool::None)
        {
            let hover = self.hover_obj;
            let add = resp.ctx.input(|i| i.modifiers.command || i.modifiers.shift);
            if self.text.wait_sketch && self.sketch_text_click() {
                // the Text tool asked for the place: the click is the place
            } else if self.link_ui.sk_open.is_some() && self.sketch_guide_click(hover) {
                // the pattern wizard asked for the guide: the click is the guide, the chosen shapes stay chosen
            } else {
                match hover {
                    Some(Obj::Entity(s, e)) if add => self.toggle_entity(s, e),
                    Some(Obj::Entity(s, e)) => self.pick_entity(s, e),
                    _ if add => {}
                    _ => self.clear_selection(),
                }
            }
            self.layers_changed = true;
        }
        // The Select tool of the sketch mode (no drawing tool): a click on empty space says to choose a tool.
        if resp.clicked_by(PointerButton::Primary) && snap.is_some() {
            if let Some(sm) = &self.sk {
                if sm.tool == SkTool::None {
                    self.status = Status {
                        text: tr("Choose a tool first: L line, R rectangle, C circle"),
                        error: false,
                        action: None,
                    };
                }
            }
        }
        self.sketch_press_release(resp, snap);
        // the right button: from the raw presses (a click of the window library is lost when two come quickly one after the other)
        let (rp, rr, latest, shift) = resp.ctx.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Secondary),
                i.pointer.button_released(PointerButton::Secondary),
                i.pointer.latest_pos(),
                i.modifiers.shift,
            )
        });
        if rp && resp.hovered() {
            self.sk_press_right = latest;
        }
        if rr {
            if let Some(pos) = self.sk_press_right.take() {
                let ppp = resp.ctx.pixels_per_point();
                if latest.is_some_and(|l| (l - pos).length() * ppp < SKETCH_CLICK_PX) {
                    // a right click while a shape is drawn is for the drawing: no menu of the body under the pointer
                    self.no_ctx_menu = self.sk.as_ref().is_some_and(|m| m.drawing.is_some());
                    // inside a closed shape the right button multiplies the circle; elsewhere it stops the drawing
                    if !self.multi_right_click(shift) {
                        if let Some(sm) = &mut self.sk {
                            sm.drawing = None;
                        }
                    }
                }
            }
        }
    }

    /// Drawing with the mouse in two ways: a click (the button goes down and up within 4 physical pixels, however long it takes) places a point
    /// and the next click ends the shape, or the button goes down at the first point, the pointer is dragged and the button goes up at the last.
    /// Egui's own click is not used: it is lost when the pointer moves a little or the button is held longer than 0.8 s.
    fn sketch_press_release(&mut self, resp: &egui::Response, snap: Option<Snap>) {
        let ctx = resp.ctx.clone();
        let (pressed, released, latest) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.latest_pos(),
            )
        });
        let ppp = ctx.pixels_per_point();
        let tool_on = self.sk.as_ref().is_some_and(|m| m.tool != SkTool::None);
        if pressed && tool_on && resp.hovered() {
            if let (Some(s), Some(pos)) = (snap, latest) {
                let drawing = self.sk.as_ref().is_some_and(|m| m.drawing.is_some());
                self.sk_press = Some((pos, !drawing));
                if !drawing {
                    if let Some(sm) = &mut self.sk {
                        sm.place = None;
                        sm.begin(s.pos);
                    }
                    self.layers_changed = true;
                }
            }
        }
        if released {
            if let Some((pos, started)) = self.sk_press.take() {
                let moved = latest.map_or(0.0, |l| (l - pos).length() * ppp);
                let drawing = self.sk.as_ref().is_some_and(|m| m.drawing.is_some());
                // the first point was placed by the press: a click leaves it so (the next click ends the shape), a drag ends the shape here
                if drawing && (!started || moved >= SKETCH_CLICK_PX) {
                    self.finish_drawing();
                }
                self.layers_changed = true;
            }
        }
    }

    /// The straight shapes of the sketches in a plane (lines, axes, the sides of rectangles): what the live distances are measured to, besides the edges of the face.
    fn sketch_segments(&self, plane: &PlaneDef, body: Option<BodyId>) -> Vec<(DVec2, DVec2)> {
        let mut v = Vec::new();
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible && s.plane.same_plane(plane) && s.target == body)
        {
            for (_, e) in s.sketch.entities() {
                match *e {
                    Entity::Line { a, b } | Entity::Axis { a, b } => v.push((a, b)),
                    Entity::Rect { a, b } => {
                        let c = Entity::rect_corners(a, b);
                        v.extend((0..4).map(|i| (c[i], c[(i + 1) % 4])));
                    }
                    _ => {}
                }
            }
        }
        v
    }

    /// While a circle is placed: the live distances to the two nearest straight edges at the snapped point, the snaps to equal distance and to the middle
    /// of an edge, and the typed distances (which put the point where they say). Returns the snap that is used.
    fn edge_dims_snap(&mut self, snap: Option<Snap>, raw: Option<DVec2>, rect: Rect) -> Option<Snap> {
        let Some(sm) = &self.sk else { return snap };
        if sm.tool != SkTool::Circle {
            return snap;
        }
        let plane = sm.plane;
        // the circle is drawn: the centre is fixed, its distances are shown
        let centre = sm.drawing.as_ref().map(|d| d.start);
        let Some(at) = centre.or(snap.map(|s| s.pos)) else {
            if let Some(sm) = &mut self.sk {
                sm.edge_dims = None;
                sm.edge_snap = None;
            }
            return snap;
        };
        let mut segs = sm.straight.clone();
        segs.extend(self.sketch_segments(&plane, sm.body));
        self.update_container();
        let dims = rolidium_doc::rolidium_sketch::edgedims::nearest_edges(at, &segs);
        let mut out = snap;
        let mut edge_snap = None;
        let mut final_at = at;
        if centre.is_none() {
            if let (Some(d), Some(s), Some(raw)) = (&dims, snap, raw) {
                let mpp = self.mm_per_px(&plane, raw, rect);
                // (a guide from the middle of a straight edge of the body lines up with that middle too, D175)
                let free = matches!(s.label, SnapLabel::Free | SnapLabel::Grid | SnapLabel::Alignment);
                let sm = self.sk.as_ref().unwrap();
                let (ta, tb) = sm.edge_edit.values();
                let mut pos = s.pos;
                let mut label = s.label;
                if free {
                    let (p2, k) = d.snap(pos, 8.0 * mpp);
                    // a point on a guide keeps its place: the distance snap only names it when it lies there too
                    let k = k.filter(|_| s.label != SnapLabel::Alignment || p2.distance(pos) < 1e-9);
                    if let Some(k) = k {
                        pos = p2;
                        edge_snap = Some(k);
                        label = match k {
                            rolidium_doc::rolidium_sketch::edgedims::EdgeSnap::Equal => {
                                SnapLabel::EqualDistance
                            }
                            rolidium_doc::rolidium_sketch::edgedims::EdgeSnap::Middle(_) => {
                                SnapLabel::EdgeMiddle
                            }
                        };
                    }
                }
                if ta.is_some() || tb.is_some() {
                    pos = d.place(ta, tb);
                    edge_snap = None;
                }
                final_at = pos;
                out = Some(Snap {
                    pos,
                    label,
                    horizontal: false,
                    vertical: false,
                });
            }
        }
        let dims = if final_at != at {
            rolidium_doc::rolidium_sketch::edgedims::nearest_edges(final_at, &segs)
        } else {
            dims
        };
        if let Some(sm) = &mut self.sk {
            sm.edge_dims = dims;
            sm.edge_snap = edge_snap;
        }
        out
    }

    fn paint_sketch_overlay(&self, ui: &egui::Ui, rect: Rect) {
        let Some(sm) = &self.sk else { return };
        let painter = ui.painter().with_clip_rect(rect);
        let Some(snap) = sm.snap else { return };
        let plane = sm.plane;
        // the rows of the fields beside the cursor are drawn further down; the labels that are drawn before them keep out of their way
        if let Some(c) = self.project(plane.to_3d(snap.pos).as_vec3(), rect) {
            let ref_rows = if sm.drawing.is_none()
                && sm.tool != SkTool::None
                && !sm.edge_typing()
                && sm.ref_point.is_some()
            {
                2
            } else {
                0
            };
            let rows = ref_rows.max(sm.field_texts(snap.pos).len() + usize::from(sm.pieces_available()));
            if rows > 0 {
                crate::viewlabel::reserve(Rect::from_min_size(
                    c + Vec2::new(14.0, -58.0),
                    Vec2::new(150.0, 21.0 * rows as f32 - 2.0),
                ));
            }
        }
        // the live distances of a circle to the two nearest edges
        if sm.tool == SkTool::Circle {
            if let Some(d) = &sm.edge_dims {
                let at = sm.drawing.as_ref().map_or(snap.pos, |d| d.start);
                self.paint_edge_dims(ui, rect, &plane, at, d, &sm.edge_edit, sm.edge_snap);
            }
        }
        // rubber band
        if let Some(e) = sm.effective(snap.pos) {
            // the copies that the right button made: the same circle in the other places
            for copy in self.multi_copies(e) {
                for pl in copy.polylines() {
                    let pts: Vec<Pos2> = pl
                        .iter()
                        .filter_map(|p| self.project(plane.to_3d(*p).as_vec3(), rect))
                        .collect();
                    if pts.len() > 1 {
                        painter.add(egui::Shape::line(
                            pts,
                            Stroke::new(2.0, crate::theme::rgb(120, 200, 255)),
                        ));
                    }
                }
            }
            for pl in e.polylines() {
                let pts: Vec<Pos2> = pl
                    .iter()
                    .filter_map(|p| self.project(plane.to_3d(*p).as_vec3(), rect))
                    .collect();
                if pts.len() > 1 {
                    painter.add(egui::Shape::line(
                        pts,
                        Stroke::new(2.0, crate::theme::rgb(255, 235, 120)),
                    ));
                }
            }
        }
        // an offset plane is drawn as a translucent sheet
        if sm.offset.abs() > 1e-9 {
            let half = (self.camera.distance * 0.45) as f64;
            let c = sm.focus.as_dvec3();
            let (u, v) = (sm.plane.x_dir, sm.plane.y_dir());
            let corner = |a: f64, b: f64| self.project((c + u * a * half + v * b * half).as_vec3(), rect);
            if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ) {
                painter.add(egui::Shape::convex_polygon(
                    vec![p0, p1, p2, p3],
                    Color32::from_rgba_unmultiplied(110, 170, 255, 28),
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(110, 170, 255, 140)),
                ));
            }
        }
        // helper points (mirrored copies), weakly
        for h in &sm.helpers {
            if let Some(hp) = self.project(plane.to_3d(*h).as_vec3(), rect) {
                painter.circle_stroke(
                    hp,
                    5.0,
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(200, 140, 255, 140)),
                );
            }
        }
        // reference point of the distance fields
        if sm.drawing.is_none() && sm.tool != SkTool::None && !sm.edge_typing() {
            if let Some(rp) = sm
                .ref_point
                .and_then(|r| self.project(plane.to_3d(r).as_vec3(), rect))
            {
                // in the colours and the font of the other hints of snapping, translated (D178: it was orange and English)
                painter.circle_stroke(rp, 8.0, Stroke::new(4.5, SNAP_HALO));
                painter.circle_stroke(rp, 8.0, Stroke::new(2.0, SNAP_PURPLE));
                crate::viewlabel::text(
                    &painter,
                    rp + Vec2::new(10.0, -16.0),
                    egui::Align2::LEFT_BOTTOM,
                    tr("reference point"),
                    egui::FontId::proportional(13.0),
                    SNAP_TEXT,
                );
            }
        }
        // dotted guide lines
        for (a, b) in &sm.guides {
            if let (Some(pa), Some(pb)) = (
                self.project(plane.to_3d(*a).as_vec3(), rect),
                self.project(plane.to_3d(*b).as_vec3(), rect),
            ) {
                // purple on a dark edge: seen on a light face and on the dark background (D175)
                painter.line_segment([pa, pb], Stroke::new(3.5, SNAP_HALO));
                painter.extend(egui::Shape::dashed_line(
                    &[pa, pb],
                    Stroke::new(1.6, SNAP_PURPLE),
                    5.0,
                    3.0,
                ));
            }
        }
        // a 3D feature: thin line from the real point to its projection
        if let Some(real) = sm.real3d {
            if let (Some(pr), Some(pp)) = (
                self.project(real, rect),
                self.project(plane.to_3d(snap.pos).as_vec3(), rect),
            ) {
                painter.line_segment([pr, pp], Stroke::new(3.0, SNAP_HALO));
                painter.line_segment([pr, pp], Stroke::new(1.2, SNAP_PURPLE));
                painter.circle_filled(pr, 4.5, SNAP_HALO);
                painter.circle_filled(pr, 3.5, SNAP_PURPLE);
            }
        }
        // snap marker
        let Some(c) = self.project(plane.to_3d(snap.pos).as_vec3(), rect) else {
            return;
        };
        // the marker twice: a dark edge under the purple one (D175)
        let draw_marker = |col: Color32, width: f32| {
            let stroke = Stroke::new(width, col);
            match snap.label {
                SnapLabel::Endpoint | SnapLabel::FaceVertex => drop(painter.rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(11.0)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Middle,
                )),
                SnapLabel::Midpoint => drop(painter.add(egui::Shape::closed_line(
                    vec![
                        c + Vec2::new(0.0, -7.0),
                        c + Vec2::new(7.0, 6.0),
                        c + Vec2::new(-7.0, 6.0),
                    ],
                    stroke,
                ))),
                SnapLabel::Center => drop(painter.circle_stroke(c, 6.0, stroke)),
                SnapLabel::FaceEdge => drop(painter.add(egui::Shape::closed_line(
                    vec![
                        c + Vec2::new(0.0, -7.0),
                        c + Vec2::new(7.0, 0.0),
                        c + Vec2::new(0.0, 7.0),
                        c + Vec2::new(-7.0, 0.0),
                    ],
                    stroke,
                ))),
                SnapLabel::Grid => {
                    painter.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], stroke);
                    painter.line_segment([c + Vec2::new(0.0, -5.0), c + Vec2::new(0.0, 5.0)], stroke);
                }
                SnapLabel::Free => drop(painter.circle_filled(c, 2.5, col)),
                SnapLabel::Intersection => {
                    painter.line_segment([c + Vec2::new(-6.0, -6.0), c + Vec2::new(6.0, 6.0)], stroke);
                    painter.line_segment([c + Vec2::new(-6.0, 6.0), c + Vec2::new(6.0, -6.0)], stroke);
                }
                SnapLabel::Vertex3D => drop(painter.rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(11.0)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Middle,
                )),
                SnapLabel::Mid3D => drop(painter.add(egui::Shape::closed_line(
                    vec![
                        c + Vec2::new(0.0, -7.0),
                        c + Vec2::new(7.0, 6.0),
                        c + Vec2::new(-7.0, 6.0),
                    ],
                    stroke,
                ))),
                SnapLabel::Center3D | SnapLabel::Symmetric => drop(painter.circle_stroke(c, 6.0, stroke)),
                // the crossing of two curves: a cross
                // (Intersection above shares the square of the 3D vertex; the cross is drawn on top of it)
                SnapLabel::Quadrant => {
                    painter.add(egui::Shape::closed_line(
                        vec![
                            c + Vec2::new(0.0, -7.0),
                            c + Vec2::new(7.0, 0.0),
                            c + Vec2::new(0.0, 7.0),
                            c + Vec2::new(-7.0, 0.0),
                        ],
                        stroke,
                    ));
                    painter.circle_filled(c, 2.0, col);
                }
                SnapLabel::OnCurve => {
                    painter.circle_stroke(c, 4.5, stroke);
                    painter.line_segment(
                        [c + Vec2::new(-7.0, 0.0), c + Vec2::new(7.0, 0.0)],
                        Stroke::new(1.0, col),
                    );
                }
                SnapLabel::Perpendicular => {
                    painter.line_segment([c + Vec2::new(-7.0, 6.0), c + Vec2::new(7.0, 6.0)], stroke);
                    painter.line_segment([c + Vec2::new(0.0, 6.0), c + Vec2::new(0.0, -6.0)], stroke);
                    painter.line_segment(
                        [c + Vec2::new(0.0, -1.0), c + Vec2::new(5.0, -1.0)],
                        Stroke::new(1.5, col),
                    );
                    painter.line_segment(
                        [c + Vec2::new(5.0, -1.0), c + Vec2::new(5.0, 6.0)],
                        Stroke::new(1.5, col),
                    );
                }
                SnapLabel::Tangent => {
                    painter.circle_stroke(c + Vec2::new(0.0, -3.0), 5.0, stroke);
                    painter.line_segment([c + Vec2::new(-8.0, 2.0), c + Vec2::new(8.0, 2.0)], stroke);
                }
                _ => drop(painter.add(egui::Shape::closed_line(
                    vec![
                        c + Vec2::new(0.0, -7.0),
                        c + Vec2::new(7.0, 0.0),
                        c + Vec2::new(0.0, 7.0),
                        c + Vec2::new(-7.0, 0.0),
                    ],
                    stroke,
                ))),
            };
        };
        draw_marker(SNAP_HALO, 4.5);
        draw_marker(SNAP_PURPLE, 2.0);
        let col = SNAP_TEXT;
        let mut tag = tr(snap.label.text());
        if snap.horizontal {
            tag = if tag.is_empty() {
                tr("horizontal")
            } else {
                format!("{tag}, {}", tr("horizontal"))
            };
        }
        if snap.vertical {
            tag = if tag.is_empty() {
                tr("vertical")
            } else {
                format!("{tag}, {}", tr("vertical"))
            };
        }
        let font = egui::FontId::proportional(13.0);
        if !tag.is_empty() {
            crate::viewlabel::text(
                &painter,
                c + Vec2::new(14.0, 10.0),
                egui::Align2::LEFT_TOP,
                tag,
                font.clone(),
                col,
            );
        }
        // distances from the reference while placing a point
        if sm.drawing.is_none() && sm.tool != SkTool::None && !sm.edge_typing() {
            if let Some(rp) = sm.ref_point {
                let target = sm.place_target(snap.pos).unwrap_or(snap.pos);
                let d = target - rp;
                let typed = sm.place.as_ref();
                for (i, (label, v)) in [("dx", d.x), ("dy", d.y)].iter().enumerate() {
                    let pos = c + Vec2::new(14.0, -58.0 + 21.0 * i as f32);
                    let r = Rect::from_min_size(pos, Vec2::new(150.0, 19.0));
                    painter.rect_filled(r, 3.0, Color32::from_black_alpha(205));
                    let active = typed.is_some_and(|p| p.active == i);
                    painter.rect_stroke(
                        r,
                        3.0,
                        Stroke::new(
                            1.5,
                            if active {
                                crate::theme::rgb(255, 215, 90)
                            } else {
                                Color32::from_gray(90)
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        r.left_center() + Vec2::new(6.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        tr(label),
                        font.clone(),
                        SNAP_TEXT,
                    );
                    let txt = match typed.map(|p| p.fields[i].as_str()) {
                        Some(t) if !t.is_empty() => t.to_string(),
                        _ => crate::i18n::num(*v, 2),
                    };
                    painter.text(
                        r.right_center() - Vec2::new(6.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        txt,
                        font.clone(),
                        Color32::from_gray(225),
                    );
                }
            }
        }
        // the right button multiplies a circle inside a closed shape: said under the diameter box
        if let Some(h) = self.multi_hint() {
            let n = (sm.field_texts(snap.pos).len() + usize::from(sm.pieces_available())) as f32;
            crate::viewlabel::text(
                &painter,
                c + Vec2::new(14.0, -58.0 + 21.0 * n + 2.0),
                egui::Align2::LEFT_TOP,
                h,
                font.clone(),
                crate::theme::rgb(120, 200, 255),
            );
        }
        // dimension fields
        let fields = sm.field_texts(snap.pos);
        let active = sm.drawing.as_ref().map(|d| d.active);
        for (i, (label, text, typed)) in fields.iter().enumerate() {
            let pos = c + Vec2::new(14.0, -58.0 + 21.0 * i as f32);
            let r = Rect::from_min_size(pos, Vec2::new(150.0, 19.0));
            painter.rect_filled(r, 3.0, Color32::from_black_alpha(205));
            let border = if Some(i) == active {
                crate::theme::rgb(255, 215, 90)
            } else {
                Color32::from_gray(90)
            };
            painter.rect_stroke(r, 3.0, Stroke::new(1.5, border), egui::StrokeKind::Inside);
            painter.text(
                r.left_center() + Vec2::new(6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                tr(label),
                font.clone(),
                Color32::from_gray(170),
            );
            let vc = if *typed {
                crate::theme::rgb(255, 235, 120)
            } else {
                Color32::from_gray(225)
            };
            painter.text(
                r.right_center() - Vec2::new(6.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                text,
                font.clone(),
                vc,
            );
        }
        // inside a circle: the number of pieces is a field of its own (Tab goes to it)
        if sm.pieces_available() {
            let i = fields.len();
            let pos = c + Vec2::new(14.0, -58.0 + 21.0 * i as f32);
            let r = Rect::from_min_size(pos, Vec2::new(150.0, 19.0));
            painter.rect_filled(r, 3.0, Color32::from_black_alpha(205));
            let border = if sm.pieces_edit {
                crate::theme::rgb(255, 215, 90)
            } else {
                Color32::from_gray(90)
            };
            painter.rect_stroke(r, 3.0, Stroke::new(1.5, border), egui::StrokeKind::Inside);
            painter.text(
                r.left_center() + Vec2::new(6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                tr("Pieces"),
                font.clone(),
                Color32::from_gray(170),
            );
            let text = if sm.pieces_edit && !sm.pieces_text.is_empty() {
                sm.pieces_text.clone()
            } else {
                sm.pieces().to_string()
            };
            painter.text(
                r.right_center() - Vec2::new(6.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                text,
                font.clone(),
                if sm.pieces_edit {
                    crate::theme::rgb(255, 235, 120)
                } else {
                    Color32::from_gray(225)
                },
            );
        }
    }

    /// Grid step, its presets and the snapping switch (right side of the status bar).
    fn grid_controls(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        if ui
            .checkbox(&mut self.settings.snap, tr("Snap"))
            .on_hover_text(tr("Snap sketching and drag distances to the grid step"))
            .changed()
        {
            changed = true;
        }
        egui::ComboBox::from_id_salt("grid_presets")
            .width(0.0)
            .selected_text("")
            .show_ui(ui, |ui| {
                for s in [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0] {
                    if ui
                        .selectable_label(
                            (self.settings.grid_step - s).abs() < 1e-9,
                            format!("{} mm", fmt_num(s)),
                        )
                        .clicked()
                    {
                        self.settings.grid_step = s;
                        self.grid_text = fmt_num(s);
                        changed = true;
                    }
                }
            });
        let r = ui.add(egui::TextEdit::singleline(&mut self.grid_text).desired_width(42.0));
        if r.lost_focus() {
            match parse_num(&self.grid_text).filter(|v| *v > 0.0) {
                Some(v) if (v - self.settings.grid_step).abs() > 1e-12 => {
                    self.settings.grid_step = v;
                    changed = true;
                }
                _ => {}
            }
            self.grid_text = fmt_num(self.settings.grid_step);
        } else if !r.has_focus() {
            self.grid_text = fmt_num(self.settings.grid_step);
        }
        ui.label(format!("{}:", tr("Grid (mm)")));
        if changed {
            self.settings.save();
            self.layers_changed = true;
        }
    }

    /// The one-time message after a run that did not end normally: where the log is.
    fn crash_notice_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.crash_notice.clone() else {
            return;
        };
        let mut close = false;
        egui::Window::new(tr("The program did not end normally the last time"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(tr("The log says what the program was doing when it ended. You can send it with a report of the problem (the panel Report a bug or an idea)."));
                ui.add(egui::Label::new(path.display().to_string()).selectable(true).wrap());
                ui.horizontal(|ui| {
                    if ui.button(tr("Open the folder of the log")).clicked() {
                        if let Some(dir) = path.parent() {
                            crate::diagnose::open_path(dir);
                        }
                    }
                    let r = ui.button(tr("OK"));
                    self.probe_widget("crash_notice_ok", r.rect);
                    if r.clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.crash_notice = None;
        }
    }

    /// The one-time message after a start with a different graphics backend than the usual one.
    fn startup_notice_window(&mut self, ctx: &egui::Context) {
        let Some((failed, running)) = &self.startup_notice else {
            return;
        };
        let text = trf(
            "The graphics backend {} did not start last time, so Rolidium is using {} now. You can change this in Settings (Graphics backend). Choosing auto there makes Rolidium try all backends again, for example after a graphics driver update.",
            &[failed.join(", "), running.clone()],
        );
        let mut close = false;
        egui::Window::new(tr("Graphics"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(text);
                if ui.button(tr("OK")).clicked() {
                    close = true;
                }
            });
        if close {
            self.startup_notice = None;
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new(tr("Settings"))
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Language"));
                    let langs = i18n::available();
                    let shown = if self.settings.language.is_empty() {
                        tr("System default")
                    } else {
                        langs
                            .iter()
                            .find(|(c, _)| *c == self.settings.language)
                            .map_or(self.settings.language.clone(), |(_, n)| n.clone())
                    };
                    egui::ComboBox::from_id_salt("language")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.settings.language.is_empty(), tr("System default"))
                                .clicked()
                            {
                                self.settings.language.clear();
                                changed = true;
                            }
                            for (code, name) in &langs {
                                if ui
                                    .selectable_label(self.settings.language == *code, name)
                                    .clicked()
                                {
                                    self.settings.language = code.clone();
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Appearance"));
                    let before = self.settings.theme.clone();
                    egui::ComboBox::from_id_salt("theme")
                        .selected_text(tr(match self.settings.theme.as_str() {
                            "light" => "Light",
                            "system" => "Follow the system",
                            _ => "Dark",
                        }))
                        .show_ui(ui, |ui| {
                            for (code, name) in [
                                ("dark", "Dark"),
                                ("light", "Light"),
                                ("system", "Follow the system"),
                            ] {
                                ui.selectable_value(&mut self.settings.theme, code.to_string(), tr(name));
                            }
                        });
                    if self.settings.theme != before {
                        theme::apply(ctx, &self.settings.theme, self.settings.brightness);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Brightness"));
                    let r = ui
                        .add(crate::numfield::slider(&mut self.settings.brightness, theme::MIN..=theme::MAX).show_value(false))
                        .on_hover_text(tr("Moves the grey of the panels and of the model area; the text and the icons keep their contrast"));
                    if r.changed() {
                        theme::apply(ctx, &self.settings.theme, self.settings.brightness);
                        changed = true;
                    }
                    if ui
                        .add_enabled(self.settings.brightness != 0, egui::Button::new(tr("Default")))
                        .clicked()
                    {
                        self.settings.brightness = 0;
                        theme::apply(ctx, &self.settings.theme, 0);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Frame rate ceiling"));
                    let label = |c: &str| match c {
                        "monitor" => tr("By the monitor"),
                        "none" => tr("Unlimited"),
                        n => n.to_string(),
                    };
                    let before = self.settings.fps_cap.clone();
                    egui::ComboBox::from_id_salt("fps_cap")
                        .selected_text(label(&self.settings.fps_cap))
                        .show_ui(ui, |ui| {
                            for c in crate::settings::FPS_CAPS {
                                ui.selectable_value(&mut self.settings.fps_cap, c.to_string(), label(c));
                            }
                        });
                    if self.settings.fps_cap != before {
                        changed = true;
                    }
                });
                if crate::settings::synchronised(&self.settings.fps_cap)
                    != crate::settings::PRESENT.get().is_none_or(|p| p.starts_with("AutoVsync"))
                {
                    ui.label(tr("The change between synchronised and unsynchronised frames takes effect after a restart."));
                }
                if ui
                    .checkbox(
                        &mut self.settings.auto_turn_view,
                        tr("Turn the view square to the sketch automatically"),
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.new_doc_sketch,
                        tr("A new document starts with a sketch on the XY plane"),
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.guide_enabled,
                        tr("Show the guide to the first steps"),
                    )
                    .changed()
                {
                    self.guide.enabled = self.settings.guide_enabled;
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Graphics backend"));
                    let before = self.settings.backend.clone();
                    egui::ComboBox::from_id_salt("backend")
                        .selected_text(self.settings.backend.clone())
                        .show_ui(ui, |ui| {
                            for code in ["auto", "dx12", "vulkan", "gl"] {
                                ui.selectable_value(&mut self.settings.backend, code.to_string(), code);
                            }
                        });
                    if self.settings.backend != before {
                        if self.settings.backend == "auto" {
                            // back to auto: the skipped backends are tried again (for example after a driver update)
                            self.settings.backend_blocked.clear();
                        }
                        changed = true;
                    }
                });
                if !self.settings.backend_blocked.is_empty() {
                    ui.label(
                        egui::RichText::new(trf(
                            "Skipped because they failed to start earlier: {}.",
                            &[crate::startup::blocked_names(&self.settings.backend_blocked)],
                        ))
                        .small(),
                    );
                    if ui.button(tr("Try all backends again")).clicked() {
                        self.settings.backend_blocked.clear();
                        changed = true;
                    }
                }
                ui.label(
                    egui::RichText::new(tr("The backend changes after the program is started again."))
                        .weak()
                        .small(),
                );
                if self.gfx_settings_ui(ui) {
                    changed = true;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Autosave every (minutes, 0 = off)"));
                    let mut m = self.settings.autosave_minutes;
                    if ui.add(crate::numfield::drag(&mut m).range(0..=240)).changed() {
                        self.settings.autosave_minutes = m;
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    // D177: also the time limit of a call of an agent connected to the window
                    ui.label(tr("Offer to cancel an operation after (seconds, 0 = never)"));
                    let mut s = self.settings.op_limit_secs;
                    if ui.add(crate::numfield::drag(&mut s).range(0..=3600)).changed() {
                        self.settings.op_limit_secs = s;
                        changed = true;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Calculation threads (Auto = one per core less one)"));
                    let label = if self.settings.threads == 0 {
                        tr("Auto")
                    } else {
                        self.settings.threads.to_string()
                    };
                    egui::ComboBox::from_id_salt("threads")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for n in [0u32, 1, 2, 4, 8] {
                                let t = if n == 0 { tr("Auto") } else { n.to_string() };
                                if ui.selectable_value(&mut self.settings.threads, n, t).changed() {
                                    changed = true;
                                    rolidium_fea::solve::set_thread_setting(self.settings.threads as usize);
                                }
                            }
                        });
                });
                ui.label(
                    egui::RichText::new(trf(
                        "Threads in use: {}",
                        &[rolidium_kernel::par::threads().to_string()],
                    ))
                    .weak()
                    .small(),
                );
                if crate::settings::threads_pending(
                    self.settings.threads,
                    rolidium_kernel::par::threads(),
                    rolidium_kernel::par::env_choice().is_some(),
                ) {
                    ui.label(
                        egui::RichText::new(tr(
                            "The new number takes effect the next time Rolidium is started.",
                        ))
                        .color(ui.visuals().warn_fg_color)
                        .small(),
                    );
                }
                ui.label(
                    egui::RichText::new(tr(
                        "The environment variable ROLIDIUM_THREADS overrides this choice.",
                    ))
                    .weak()
                    .small(),
                );
                ui.separator();
                {
                    let mut yes = self.settings.check_updates == Some(true);
                    let offline = rolidium_net::offline();
                    if ui
                        .add_enabled(
                            !offline,
                            egui::Checkbox::new(&mut yes, tr("Check for a new version once a day")),
                        )
                        .changed()
                    {
                        self.settings.check_updates = Some(yes);
                        changed = true;
                    }
                    if offline {
                        ui.label(
                            egui::RichText::new(tr("The network is switched off (ROLIDIUM_OFFLINE)."))
                                .color(ui.visuals().warn_fg_color)
                                .small(),
                        );
                    }
                    ui.label(
                        egui::RichText::new(tr("The question that is sent (nothing else):"))
                            .weak()
                            .small(),
                    );
                    ui.label(
                        egui::RichText::new(rolidium_net::describe_version_request(
                            env!("ROLIDIUM_VERSION_LABEL"),
                            &rolidium_net::system_info(),
                        ))
                        .monospace()
                        .small(),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.diagnostics_job.is_none(),
                                egui::Button::new(tr("Save diagnostics")),
                            )
                            .clicked()
                        {
                            self.start_save_diagnostics(ctx);
                        }
                    });
                    if ui
                        .link(tr("Report a bug or an idea…"))
                        .on_hover_text(tr(
                            "Opens the panel at the bottom of the right column. You see what is sent first, and nothing is sent without your confirmation.",
                        ))
                        .clicked()
                    {
                        self.feedback.expanded = true;
                    }
                    if ui.link(tr("Privacy notice")).clicked() {
                        crate::diagnose::open_path(std::path::Path::new(rolidium_net::urls::PRIVACY));
                    }
                }
                ui.separator();
                if ui
                    .checkbox(
                        &mut self.settings.body_dims,
                        tr("Show the size of a selected body (click a size to change it)"),
                    )
                    .changed()
                {
                    changed = true;
                }
                let gl = ui.checkbox(
                    &mut self.settings.grid_labels,
                    tr("Show the distances on the main lines of the grid"),
                );
                self.probe_widget("grid_labels_checkbox", gl.rect);
                if gl.changed() {
                    changed = true;
                }
                if ui
                    .checkbox(&mut self.settings.sound, tr("Sound on error"))
                    .changed()
                {
                    changed = true;
                }
                // a tone when a long operation is done: the time it must have taken is chosen here, the volume is the one below
                ui.horizontal(|ui| {
                    let beep = ui.checkbox(&mut self.settings.long_beep, tr("Tone when a long operation is done"));
                    self.probe_widget("long_beep_checkbox", beep.rect);
                    if beep.changed() {
                        changed = true;
                    }
                    ui.add_enabled_ui(self.settings.long_beep, |ui| {
                        let mut secs = self.settings.long_beep_secs;
                        if ui
                            .add(crate::numfield::drag(&mut secs).range(1..=3600).suffix(" s"))
                            .on_hover_text(tr("An operation that takes longer than this ends with a tone"))
                            .changed()
                        {
                            self.settings.long_beep_secs = secs;
                            changed = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(self.settings.sound || self.settings.long_beep, |ui| {
                        ui.label(tr("Sound volume"));
                        let mut pct = (self.settings.volume * 100.0).round();
                        if ui
                            .add(crate::numfield::slider(&mut pct, 0.0..=100.0).suffix(" %"))
                            .changed()
                        {
                            self.settings.volume = pct / 100.0;
                            changed = true;
                        }
                        if ui.button(tr("Test")).clicked() {
                            crate::sound::play_error(self.settings.volume);
                        }
                        if ui.button(tr("Test the tone of a long operation")).clicked() {
                            crate::sound::play_done(self.settings.volume);
                        }
                    });
                });
            });
        if changed {
            i18n::set_language(&self.settings.language);
            self.settings.save();
            self.layers_changed = true;
        }
        if !open {
            self.settings_open = false;
        }
    }

    fn hint(&self) -> String {
        if self.plane_pick {
            return tr("Choose a plane or a face for the sketch");
        }
        if let Some(sm) = &self.sk {
            // while drawing: the keys that change the snapping (D175)
            let keys = tr("Ctrl: no grid, Shift: no snapping.");
            return match (&sm.drawing, sm.tool) {
                (Some(_), _) => format!(
                    "{keys} {}",
                    tr("Click to finish (or release the button after a drag), or type a size (Tab: next field, Enter: confirm, Esc: cancel shape).")
                ),
                (None, SkTool::None) => {
                    tr("Sketch: L line, R rectangle, C circle. V faces the sketch, D or P leaves.")
                }
                (None, _) => format!(
                    "{keys} {}",
                    tr("Click, or press and drag, to place the first point. Esc/right click cancels, D or P leaves the sketch.")
                ),
            };
        }
        if self.up_to.is_some() {
            return tr("Up to: click a face, an edge, a vertex or a point on a face. Esc cancels.");
        }
        match (&self.pull, self.tool) {
            (Some(p), _) if !p.typed.is_empty() => {
                tr("Pull: type the distance (negative removes material). Enter applies, Esc cancels.")
            }
            (Some(_), _) => tr("Pull: drag along the normal (snaps to faces, vertices and the grid; hold Shift for free movement), or type a number."),
            (None, Tool::Select) => {
                tr("Select: click a face or a sketch region. P pulls what is selected, K sketches on the selected flat face (or the base plane).")
            }
            (None, Tool::Loft) => tr("Loft: click the profiles (sketch regions or flat faces) in the order they should be joined, then Apply or Enter."),
            (None, Tool::Combine) => tr("Combine: click the target body, then the bodies to combine with it; choose Merge, Cut or Intersect and press Apply or Enter."),
            (None, Tool::Pattern | Tool::Mirror) => self.link_hint(),
            (None, Tool::Join) => tr("Join ends: select the lines (Shift adds more; nothing selected means the whole sketch), choose the largest gap, Enter confirms"),
            (None, Tool::Fill) => tr("Fill: click an edge of a hole or opening, or the lines of a shape that is not filled yet. Shift adds more."),
            (None, Tool::Shell) => tr("Shell: click the body, then the faces that should disappear (Ctrl or Shift adds more), set the wall thickness, Enter confirms"),
            (None, Tool::Hole) => tr("Hole: click a flat face where the holes go (many clicks, many holes), or the circle of an edge for its centre; set the size in the panel and press Apply"),
            (None, Tool::Text) => tr("Text: click a flat face of a body or a mesh to put the text there, type the words in the panel, Apply confirms"),
            (None, Tool::Measure) => tr("Measure: click two elements (vertex, edge, face, point of a sketch or curve). Esc clears."),
            (None, Tool::Sweep) => tr("Sweep: click the profile, then the path; choose the mode and press Apply or Enter."),
            (None, Tool::Helix) => tr("Helix: click the axis (a cylindrical face, a straight edge or line, or a point), then set the values and press Create."),
            (None, Tool::Move) => tr("Move: click a body (Ctrl+click adds more), then drag an arrow to move or a ring to rotate; type a number and Enter for an exact value."),
            (None, Tool::Pull) => {
                // what a drag here pulls (D178)
                let what = if self.hover_region.is_some() {
                    Some("Drag pulls the sketch region")
                } else if matches!(self.hover_obj, Some(Obj::Edge(..))) {
                    Some("Drag rounds the edge")
                } else if matches!(self.hover_obj, Some(Obj::Entity(..))) {
                    Some("Drag pulls the sketch shape")
                } else if let Some((b, f)) = self.pull_hover_face {
                    Some(if self.is_blend_face(b, f) {
                        "Drag changes the round"
                    } else {
                        "Drag pulls the face"
                    })
                } else {
                    None
                };
                match what {
                    Some(w) => format!("{}. {}", tr(w), tr("Or select one and type a distance. U pulls up to a target.")),
                    None => tr("Pull: drag a flat face or a sketch region (out adds, in removes). Or select one and type a distance. U pulls up to a target."),
                }
            }
        }
    }
}

impl eframe::App for App {
    /// Tab belongs to the dimension fields in sketch mode, not to keyboard navigation of the buttons, so it is
    /// taken out of the input before egui sees it.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        clipboard::insert_keys(raw);
        let second = self.tool == Tool::Pattern && self.link_ui.pick == Some(linktool::LinkPick::Point);
        if (self.sk.is_none() && self.hole_drag.is_none() && self.shape_drag.is_none() && !second)
            || ctx.memory(|m| m.focused()).is_some()
        {
            return;
        }
        let mut pressed = false;
        raw.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed: p,
                modifiers,
                ..
            } if !modifiers.any() => {
                pressed |= *p;
                false
            }
            _ => true,
        });
        if pressed {
            if let Some(h) = &mut self.hole_drag {
                h.edit.tab();
                self.layers_changed = true;
            } else if let Some(h) = &mut self.shape_drag {
                h.edit.tab();
                self.layers_changed = true;
            } else if second && self.sk.is_none() {
                self.link_ui.second_edit.tab();
                self.layers_changed = true;
            } else if let Some(sm) = &mut self.sk {
                sm.tab();
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // the time of the whole frame function is noted when it ends (also on an early return) and taken into account by the next frame
        struct Timer(Instant, std::rc::Rc<std::cell::Cell<f32>>, f64);
        impl Drop for Timer {
            fn drop(&mut self) {
                self.1.set(self.0.elapsed().as_secs_f32() * 1000.0);
                crate::prof::set_frame_cpu(crate::prof::thread_cpu_ms() - self.2);
            }
        }
        let _timer = Timer(
            Instant::now(),
            self.last_ui_ms.clone(),
            crate::prof::thread_cpu_ms(),
        );
        crate::prof::next_frame();
        crate::viewlabel::begin_frame();
        crate::prof::take_kernel();
        // the work of the frame before, without the time it waited for the ceiling of the frame rate (that is not work: the program sleeps then)
        let work = (self.last_ui_ms.get() - self.last_pace_ms).max(0.0);
        self.work_ms[0] = self.work_ms[0] * 0.9 + work * 0.1;
        self.work_peak.set(self.work_peak.get().max(work));
        crate::prof::add("waiting for the frame rate ceiling (not work)", self.last_pace_ms);
        if self.last_work_log.elapsed().as_secs() >= 2 && std::env::var_os("ROLIDIUM_FRAME_LOG").is_some() {
            self.last_work_log = Instant::now();
            log(&format!(
                "frame work: window {:.1} ms (viewport {:.1}, pointer {:.1}); frame {:.1} ms; parts: {}; dearest native call: {:?}",
                self.work_ms[0],
                self.work_ms[1],
                self.work_ms[2],
                self.frame_ms,
                crate::prof::all_text(),
                crate::prof::worst_kernel_call()
            ));
        }
        let ctx = ui.ctx().clone();
        crate::startup::frame_drawn();
        self.startup_notice_window(&ctx);
        self.crash_notice_window(&ctx);
        self.live_start(&ctx);
        // the ceiling of the frame rate: the next frame waits for its time (kept as a deadline, not as a pause after each frame, so that the
        // rate does not drift; the last millisecond is waited for in a loop, where the sleep of the system is not exact)
        if self.selftest.is_none() && self.bench.is_none() {
            if let Some(iv) = crate::settings::fps_interval(&self.settings.fps_cap) {
                let iv = if crate::settings::synchronised(&self.settings.fps_cap) {
                    iv.mul_f64(crate::settings::SYNC_MARGIN)
                } else {
                    iv
                };
                let t = Instant::now();
                crate::settings::pace(&mut self.frame_deadline, iv);
                self.last_pace_ms = t.elapsed().as_secs_f32() * 1000.0;
            } else {
                self.frame_deadline = None;
                self.last_pace_ms = 0.0;
            }
        }
        let now = Instant::now();
        self.frame_ms = (now - self.last_frame).as_secs_f32() * 1000.0;
        self.last_frame = now;
        // the rate is measured over frames that follow each other (a pause of the window is not a slow frame)
        if self.frame_ms > 0.0 && self.frame_ms < 250.0 {
            let fps = 1000.0 / self.frame_ms;
            self.fps_smooth = if self.fps_smooth == 0.0 {
                fps
            } else {
                self.fps_smooth * 0.95 + fps * 0.05
            };
        }
        if ctx.input(|i| i.key_pressed(Key::F12)) {
            self.show_debug = !self.show_debug;
        }
        if ctx.input(|i| i.key_pressed(Key::F10)) {
            self.record_toggle(&ctx);
        }
        // icons follow the theme, also when "follow the system" changes it while the program runs
        theme::set(!ctx.global_style().visuals.dark_mode, self.settings.brightness);
        icons::set_light(!ctx.global_style().visuals.dark_mode);
        prof!("refresh_curve_cache", self.refresh_curve_cache(&ctx));
        prof!("busy_tick", self.busy_tick());
        self.handle_drops(&ctx);
        self.mesh_tick(&ctx);
        prof!("view_tick", self.view_tick(&ctx));
        prof!("bench_tick", self.bench_tick(&ctx));
        prof!("edit_bench_tick", self.edit_bench_tick(&ctx));
        prof!("poll_worker", self.poll_worker());
        self.live_tick(&ctx);
        self.checks_tick();
        self.analysis_tick();
        self.hole_tick();
        self.replay_tick(&ctx);
        // a result of the worker or an Undo of this frame changed the document: the curves are drawn from it, not from the frame before
        prof!("refresh_curve_cache", self.refresh_curve_cache(&ctx));
        prof!("selftest_tick", self.selftest_tick(&ctx));
        self.computer_tick(&ctx);
        prof!("guide_tick", self.guide_tick());
        prof!("remesh_tick", self.remesh_tick(&ctx));

        // the recording mode shows nothing but the view
        if !self.record.on {
            egui::Panel::top("toolbar")
                .resizable(false)
                .exact_size(46.0)
                .show(ui, |ui| {
                    let before = self.tool_mark();
                    prof!("toolbar", self.top_toolbar(ui));
                    self.after_tool_start(before);
                });
            if self.shapes_row {
                egui::Panel::top("shapes_row")
                    .resizable(false)
                    .show(ui, |ui| self.shapes_row_ui(ui));
            }

            // declared before the side panels, so that they end above it and nothing of them is hidden under it
            let status = egui::Panel::bottom("status").resizable(false).show(ui, |ui| {
            // R3-5: the right part (the version, the drawing, the grid, the distance) is laid out first and the message and the hint get the width that is left,
            // where they are cut short; with a fixed width of the right part a long hint ran under "Grid (mm)" in Czech
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(crate::version_string()).color(crate::theme::rgb(150, 200, 255)),
                );
                ui.separator();
                let labels = status_labels(self.presentation(), self.adapter_software);
                self.status_shows = labels;
                if labels.0 {
                    ui.scope(|ui| {
                        ui.set_max_width(120.0);
                        ui.add(egui::Label::new(egui::RichText::new(&self.adapter).weak()).truncate());
                    });
                }
                if labels.1 {
                    ui.label(egui::RichText::new(tr("software drawing")).small().color(crate::theme::rgb(220, 160, 80)))
                        .on_hover_text(tr("The picture is drawn by the processor, not by a graphics card, so it can be slow and may look different. Try another graphics backend in Settings, or update the graphics driver."));
                }
                ui.separator();
                self.grid_controls(ui);
                ui.separator();
                if icons::icon_button(ui, &self.help, "donate", true).clicked() {
                    self.about_open = true;
                    self.about_scroll = true;
                }
                if let Some(p) = &self.pull {
                    ui.separator();
                    ui.strong(trf(
                        "Distance: {} mm",
                        &[if p.typed.is_empty() {
                            fmt_signed(p.d_mouse as f64)
                        } else {
                            p.typed.clone()
                        }],
                    ));
                }
                let right_start = ui.min_rect().left();
                self.probe_widget("status_right_start", egui::Rect::from_center_size(egui::pos2(right_start, ui.min_rect().center().y), Vec2::ZERO));
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let c = if self.status.error {
                        crate::theme::rgb(255, 120, 110)
                    } else {
                        Color32::from_gray(200)
                    };
                    // the button of the message comes first: a long message is cut at the end and must not hide it (D178)
                    if let Some((label, cmd)) = self.status.action.clone() {
                        let b = ui.add_enabled(self.idle(), egui::Button::new(egui::RichText::new(&label).strong()));
                        self.probe_widget("status_action", b.rect);
                        if b.clicked() {
                            self.status.action = None;
                            self.submit(cmd);
                        }
                    }
                    ui.add(egui::Label::new(egui::RichText::new(&self.status.text).color(c)).truncate());
                    if !self.idle() {
                        ui.spinner();
                    }
                    ui.separator();
                    let h = ui.add(egui::Label::new(egui::RichText::new(self.hint()).weak()).truncate());
                    self.probe_widget("status_hint_end", egui::Rect::from_center_size(egui::pos2(h.rect.right(), h.rect.center().y), Vec2::ZERO));
                });
            });
        });
            self.status_top = status.response.rect.min.y;

            egui::Panel::left("tools")
                .resizable(false)
                .exact_size(196.0)
                .show(ui, |ui| {
                    // the middle part (tools, edges, views) scrolls when the window is low; the File block and the Settings / About
                    // buttons below it are always visible
                    let column_h = ui.available_height();
                    self.left_avail_h = column_h;
                    let (size, per_row) = toolbar::file_block_layout(column_h, self.left_rest_h);
                    let bottom_h = toolbar::file_block_height(size, per_row) + toolbar::LEFT_BOTTOM_H;
                    let top = ui.cursor().min.y;
                    let out = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height((column_h - bottom_h).max(60.0))
                        .show(ui, |ui| {
                            let before = self.tool_mark();
                            prof!("left column", self.left_column(ui));
                            self.after_tool_start(before);
                        });
                    self.left_rest_h = out.content_size.y;
                    self.left_scrolls = out.content_size.y > out.inner_rect.height() + 0.5;
                    self.left_file_rect = Rect::NOTHING;
                    ui.add_space(4.0);
                    let fb = ui.scope(|ui| self.left_file_block(ui, size, per_row));
                    self.left_file_rect = fb.response.rect;
                    let _ = top;
                    self.left_bottom(ui);
                });

            egui::Panel::right("tree")
            .resizable(true)
            .default_size(240.0)
            .show(ui, |ui| {
                // the report panel sits at the bottom (40 % of the column is its area, it uses what it needs), the rest of the column above it
                let full = ui.available_rect_before_wrap();
                // the folded row at the top of the panel is drawn above what is reserved (about 24 points), so the open panel is 40 % of the column
                // (at least 226 points, so that the kind and the text always fit above the buttons even in a low window)
                let area_h = (full.height() * 0.4 - 24.0).max(226.0).min(full.height() * 0.7);
                let used_h = self.feedback.rect.height().clamp(20.0, area_h);
                let fb_rect = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - area_h), full.max);
                let split = full.max.y - used_h - 6.0;
                let top_rect = Rect::from_min_max(full.min, Pos2::new(full.max.x, split));
                ui.painter().hline(
                    full.x_range(),
                    split + 2.0,
                    ui.visuals().widgets.noninteractive.bg_stroke,
                );
                let before = self.feedback.rect.height();
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(fb_rect)
                        .layout(egui::Layout::bottom_up(egui::Align::Min)),
                    |ui| prof!("report panel", self.feedback_panel(ui, full.height())),
                );
                if (self.feedback.rect.height() - before).abs() > 0.5 {
                    ui.ctx().request_repaint();
                }
                ui.scope_builder(egui::UiBuilder::new().max_rect(top_rect), |ui| {
                    {
                        egui::ScrollArea::vertical()
                            .id_salt("right-column")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new(tr("Document")).strong());
                                let mut tree_cmd: Option<(Command, &str)> = None;
                                let mut tree_dup: Option<BodyId> = None;
                                egui::CollapsingHeader::new(tr("Bodies"))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        let mut clicked = None;
                                        let bodies: Vec<rolidium_doc::Body> = self.doc.bodies().to_vec();
                                        // the bodies picked in the model are marked in the list, and the list scrolls to the last one picked
                                        let marked: std::collections::HashSet<BodyId> = self
                                            .selection
                                            .iter()
                                            .map(|s| s.0)
                                            .chain(self.body_sel)
                                            .chain(self.move_sel.iter().copied())
                                            .collect();
                                        let last_picked = self
                                            .body_sel
                                            .or_else(|| self.selection.last().map(|s| s.0))
                                            .or_else(|| self.move_sel.last().copied());
                                        let scroll_to = if last_picked != self.tree_seen {
                                            last_picked
                                        } else {
                                            None
                                        };
                                        self.tree_seen = last_picked;
                                        // the list scrolls by itself (hundreds of bodies), and follows the selection
                                        let list_h = (ui.ctx().content_rect().height() * 0.45).max(160.0);
                                        let scroll_out = egui::ScrollArea::vertical()
                                            .id_salt("body-list")
                                            .max_height(list_h)
                                            .auto_shrink([true, true])
                                            .show(ui, |ui| {
                                                for b in &bodies {
                                                    ui.horizontal(|ui| {
                                                        if icons::eye_button(ui, b.visible).clicked() {
                                                            tree_cmd = Some((
                                                                Command::SetVisible {
                                                                    target: ItemId::Body(b.id),
                                                                    visible: !b.visible,
                                                                },
                                                                if b.visible { "Hidden" } else { "Shown" },
                                                            ));
                                                        }
                                                        let faces =
                                                            self.entry(b.id).map_or(0, |m| m.faces.len());
                                                        let derived = rolidium_doc::link_of_result(self.doc.state(), b.id).is_some();
                                                        let mut t = if b.visible {
                                                            format!(
                                                                "{}  ({})",
                                                                b.name,
                                                                trn("{} faces", "{} face", faces)
                                                            )
                                                        } else {
                                                            format!("{}  ({})", b.name, tr("hidden"))
                                                        };
                                                        if derived {
                                                            t = format!("{LINKED_MARK} {t}");
                                                        }
                                                        let r =
                                                            ui.selectable_label(marked.contains(&b.id), t);
                                                        // a body can be dragged onto a group
                                                        let r = r.interact(egui::Sense::click_and_drag());
                                                        self.probe_widget(&format!("body_row_{}", b.id), r.rect);
                                                        if r.drag_started() {
                                                            r.dnd_set_drag_payload(linktool::Dnd::Body(b.id));
                                                        }
                                                        let r = match rolidium_doc::link_of_result(self.doc.state(), b.id) {
                                                            Some(l) => r.on_hover_text(trf(
                                                                "Made by the link '{}'. Click the link in the list of links to change it.",
                                                                std::slice::from_ref(&l.name),
                                                            )),
                                                            None => r,
                                                        };
                                                        if scroll_to == Some(b.id) {
                                                            r.scroll_to_me(Some(egui::Align::Center));
                                                        }
                                                        if Some(b.id) == last_picked {
                                                            self.tree_probe = (
                                                                Some(b.id),
                                                                marked.contains(&b.id),
                                                                ui.is_rect_visible(r.rect),
                                                            );
                                                        }
                                                        if r.clicked() {
                                                            clicked = Some(b.id);
                                                        }
                                                        if r.double_clicked() {
                                                            // a double click renames (Enter confirms, Esc cancels)
                                                            self.rename =
                                                                Some((ItemId::Body(b.id), b.name.clone()));
                                                        }
                                                        r.context_menu(|ui| {
                                                            if ui.button(tr("Delete")).clicked() {
                                                                tree_cmd = Some((
                                                                    Command::DeleteBody { body: b.id },
                                                                    "Deleted (Ctrl+Z brings it back)",
                                                                ));
                                                                ui.close();
                                                            }
                                                            let dup = ui.button(tr("Duplicate")).on_hover_text(tr("A copy of the body (Ctrl+D); Ctrl+C and Ctrl+V carry a body to another document too"));
                                                            self.probe_widget("tree_duplicate_body", dup.rect);
                                                            if dup.clicked() {
                                                                tree_dup = Some(b.id);
                                                                ui.close();
                                                            }
                                                            let hide_btn = ui.button(tr(if b.visible {
                                                                "Hide"
                                                            } else {
                                                                "Show"
                                                            }));
                                                            self.probe_widget("tree_hide_body", hide_btn.rect);
                                                            if hide_btn.clicked() {
                                                                // one of several marked bodies: all of them are hidden or shown in one step
                                                                let many: Vec<BodyId> = if marked.len() > 1 && marked.contains(&b.id) {
                                                                    bodies.iter().map(|x| x.id).filter(|id| marked.contains(id)).collect()
                                                                } else {
                                                                    Vec::new()
                                                                };
                                                                tree_cmd = Some(if many.len() > 1 {
                                                                    (
                                                                        Command::SetBodiesVisible {
                                                                            bodies: many,
                                                                            visible: !b.visible,
                                                                        },
                                                                        if b.visible { "Hidden" } else { "Shown" },
                                                                    )
                                                                } else {
                                                                    (
                                                                        Command::SetVisible {
                                                                            target: ItemId::Body(b.id),
                                                                            visible: !b.visible,
                                                                        },
                                                                        if b.visible {
                                                                            "Hidden"
                                                                        } else {
                                                                            "Shown"
                                                                        },
                                                                    )
                                                                });
                                                                ui.close();
                                                            }
                                                            if ui.button(tr("Rename")).clicked() {
                                                                self.rename = Some((
                                                                    ItemId::Body(b.id),
                                                                    b.name.clone(),
                                                                ));
                                                                ui.close();
                                                            }
                                                            if let Some(c) = self.body_look_menu(ui, b.id, None) {
                                                                // the body is one of several marked bodies: the colour goes to all of them in one step
                                                                let many: Vec<BodyId> = if marked.len() > 1 && marked.contains(&b.id) {
                                                                    bodies.iter().map(|x| x.id).filter(|id| marked.contains(id)).collect()
                                                                } else {
                                                                    Vec::new()
                                                                };
                                                                tree_cmd = Some(match (c, many.len() > 1) {
                                                                    (Command::SetBodyColor { color, .. }, true) => {
                                                                        (Command::SetBodiesColor { bodies: many, color }, "Colour")
                                                                    }
                                                                    (c, _) => (c, "Colour"),
                                                                });
                                                            }
                                                        });
                                                    });
                                                }
                                                self.mesh_tree_rows(ui, &marked, scroll_to, &mut tree_cmd, &mut clicked);
                                            });
                                        self.tree_scroll_y = scroll_out.state.clamped_offset().y;
                                        if let Some(id) = clicked {
                                            let m = click_modifiers(ui);
                                            let add = m.command || m.shift;
                                            if self.tool == Tool::Move && add {
                                                self.move_toggle(id);
                                            } else if add {
                                                // Ctrl or Shift + a click on a row marks one more body (or takes the mark away): the right button menu then works on all of them
                                                let mut v = self.marked_bodies();
                                                if let Some(i) = v.iter().position(|b| *b == id) {
                                                    v.remove(i);
                                                } else {
                                                    v.push(id);
                                                }
                                                self.clear_selection();
                                                self.move_sel = v;
                                            } else {
                                                self.clear_selection();
                                                self.body_sel = Some(id);
                                                if self.tool == Tool::Move {
                                                    self.move_sel = vec![id];
                                                }
                                            }
                                            self.layers_changed = true;
                                        }
                                        if self.doc.bodies().is_empty() && self.doc.meshes().is_empty() {
                                            ui.weak(tr("(none)"));
                                        }
                                    });
                                prof!("tree: links", self.links_and_groups_tree(ui, &mut tree_cmd));
                                egui::CollapsingHeader::new(tr("Sketches"))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        let mut clicked = None;
                                        let sketches: Vec<rolidium_doc::SketchDoc> =
                                            self.doc.sketches().to_vec();
                                        for s in &sketches {
                                            ui.horizontal(|ui| {
                                                if icons::eye_button(ui, s.visible).clicked() {
                                                    tree_cmd = Some((
                                                        Command::SetVisible {
                                                            target: ItemId::Sketch(s.id),
                                                            visible: !s.visible,
                                                        },
                                                        if s.visible { "Hidden" } else { "Shown" },
                                                    ));
                                                }
                                                let n = self
                                                    .regions
                                                    .iter()
                                                    .find(|r| r.id == s.id)
                                                    .map_or(0, |r| r.regions.len());
                                                let body_name = s
                                                    .target
                                                    .and_then(|b| self.doc.body(b))
                                                    .map(|b| b.name.clone());
                                                let on = match (s.target, &body_name) {
                                                    // the body of the face is gone: the sketch is still where the face was
                                                    (Some(_), None) => tr("on a face"),
                                                    _ => plane_text(&s.plane, body_name.as_deref()),
                                                };
                                                let t = trf(
                                                    "{}  ({} shapes, {} regions, {})",
                                                    &[
                                                        s.name.clone(),
                                                        s.sketch.shape_count().to_string(),
                                                        n.to_string(),
                                                        on,
                                                    ],
                                                );
                                                let active =
                                                    self.sk.as_ref().is_some_and(|m| m.sketch == Some(s.id));
                                                let text = if active {
                                                    egui::RichText::new(t).strong()
                                                } else {
                                                    egui::RichText::new(t)
                                                };
                                                let r =
                                                    ui.selectable_label(self.sketch_sel == Some(s.id), text);
                                                self.probe_widget(&format!("tree_sketch_{}", s.id), r.rect);
                                                if r.clicked() {
                                                    clicked = Some(s.id);
                                                }
                                                r.context_menu(|ui| {
                                                    if ui.button(tr("Delete")).clicked() {
                                                        tree_cmd = Some((
                                                            Command::DeleteSketch { sketch: s.id },
                                                            "Deleted (Ctrl+Z brings it back)",
                                                        ));
                                                        ui.close();
                                                    }
                                                    // copies of the whole sketch (D168): on its plane, or pasted onto another one
                                                    for (label, act, probe) in [
                                                        ("Copy", sketchcopy::SketchClipAct::Copy, "tree_sketch_copy"),
                                                        ("Duplicate", sketchcopy::SketchClipAct::Duplicate, "tree_sketch_duplicate"),
                                                        ("Paste", sketchcopy::SketchClipAct::Paste, "tree_sketch_paste"),
                                                    ] {
                                                        let enabled = act != sketchcopy::SketchClipAct::Paste || self.clip.is_some();
                                                        let r = ui.add_enabled(enabled, egui::Button::new(tr(label)));
                                                        self.probe_widget(probe, r.rect);
                                                        if r.clicked() {
                                                            self.sketch_clip_req = Some((act, s.id));
                                                            ui.close();
                                                        }
                                                    }
                                                    if ui
                                                        .button(tr(if s.visible { "Hide" } else { "Show" }))
                                                        .clicked()
                                                    {
                                                        tree_cmd = Some((
                                                            Command::SetVisible {
                                                                target: ItemId::Sketch(s.id),
                                                                visible: !s.visible,
                                                            },
                                                            if s.visible { "Hidden" } else { "Shown" },
                                                        ));
                                                        ui.close();
                                                    }
                                                    if ui.button(tr("Rename")).clicked() {
                                                        self.rename =
                                                            Some((ItemId::Sketch(s.id), s.name.clone()));
                                                        ui.close();
                                                    }
                                                });
                                            });
                                        }
                                        if let Some(id) = clicked {
                                            self.clear_selection();
                                            self.sketch_sel = Some(id);
                                        }
                                        if self.doc.sketches().is_empty() {
                                            ui.weak(tr("(none)"));
                                        }
                                    });
                                egui::CollapsingHeader::new(tr("Curves"))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        let mut clicked = None;
                                        let curves: Vec<rolidium_doc::CurveDoc> = self.doc.curves().to_vec();
                                        for c in &curves {
                                            ui.horizontal(|ui| {
                                                if icons::eye_button(ui, c.visible).clicked() {
                                                    tree_cmd = Some((
                                                        Command::SetVisible {
                                                            target: ItemId::Curve(c.id),
                                                            visible: !c.visible,
                                                        },
                                                        if c.visible { "Hidden" } else { "Shown" },
                                                    ));
                                                }
                                                let kind = match c.def {
                                                    rolidium_doc::CurveDef::Polyline { .. } => tr("3D line"),
                                                    rolidium_doc::CurveDef::Helix(_) => tr("Helix"),
                                                };
                                                let t = if c.visible {
                                                    format!("{}  ({})", c.name, kind)
                                                } else {
                                                    format!("{}  ({})", c.name, tr("hidden"))
                                                };
                                                let r = ui.selectable_label(self.curve_sel == Some(c.id), t);
                                                if r.clicked() {
                                                    clicked = Some(c.id);
                                                }
                                                r.context_menu(|ui| {
                                                    if ui.button(tr("Delete")).clicked() {
                                                        tree_cmd = Some((
                                                            Command::DeleteCurve { curve: c.id },
                                                            "Deleted (Ctrl+Z brings it back)",
                                                        ));
                                                        ui.close();
                                                    }
                                                    if ui
                                                        .button(tr(if c.visible { "Hide" } else { "Show" }))
                                                        .clicked()
                                                    {
                                                        tree_cmd = Some((
                                                            Command::SetVisible {
                                                                target: ItemId::Curve(c.id),
                                                                visible: !c.visible,
                                                            },
                                                            if c.visible { "Hidden" } else { "Shown" },
                                                        ));
                                                        ui.close();
                                                    }
                                                    if ui.button(tr("Rename")).clicked() {
                                                        self.rename =
                                                            Some((ItemId::Curve(c.id), c.name.clone()));
                                                        ui.close();
                                                    }
                                                });
                                            });
                                        }
                                        if let Some(id) = clicked {
                                            self.clear_selection();
                                            self.curve_sel = Some(id);
                                            if self.tool == Tool::Move {
                                                self.move_curves = vec![id];
                                            }
                                            self.layers_changed = true;
                                        }
                                        if self.doc.curves().is_empty() {
                                            ui.weak(tr("(none)"));
                                        }
                                    });
                                self.checks_ui(ui);
                                if let Some(b) = tree_dup {
                                    self.duplicate(Some(b));
                                }
                                if let Some((cmd, text)) = tree_cmd {
                                    self.run_doc_command(cmd, text);
                                }
                                if let Some((act, s)) = self.sketch_clip_req.take() {
                                    let ctx = ui.ctx().clone();
                                    self.sketch_clip_act(&ctx, act, s);
                                }
                                ui.separator();
                                ui.label(egui::RichText::new(tr("Selection")).strong());
                                if self.selection.is_empty()
                                    && self.region_sel.is_none()
                                    && self.entity_sel.is_none()
                                    && self.edge_sel.is_empty()
                                    && self.body_sel.is_none()
                                    && self.curve_sel.is_none()
                                {
                                    ui.weak(tr("nothing selected"));
                                }
                                if let Some(b) = self.body_sel.and_then(|b| self.doc.body(b)) {
                                    ui.label(trf(
                                        "Body: {} (Delete removes it)",
                                        std::slice::from_ref(&b.name),
                                    ));
                                    ui.weak(tr("F2 or a double click on the name renames it"));
                                    let bid = b.id;
                                    self.conversion_report_ui(ui, bid);
                                }
                                if let Some(b) = self.body_sel.filter(|b| self.doc.mesh(*b).is_some()) {
                                    self.mesh_selection_ui(ui, b);
                                }
                                if let Some(b) = self.body_sel.filter(|b| self.doc.body(*b).is_some()) {
                                    self.mesh_ops_ui(ui, b);
                                }
                                if let Some(b) = self.body_sel {
                                    self.link_sources_ui(ui, b, None);
                                }
                                if self.entity_sel.is_some() {
                                    ui.label(tr("Sketch shape (Delete removes it)"));
                                    self.selection_dims_ui(ui);
                                }
                                if let Some(c) = self.curve_sel.and_then(|c| self.doc.curve(c)) {
                                    ui.label(trf(
                                        "Curve: {} (Delete removes it)",
                                        std::slice::from_ref(&c.name),
                                    ));
                                    if let Some(l) = self.curve_length(c.id) {
                                        ui.label(trf("Length: {} mm", &[format!("{l:.2}")]));
                                    }
                                    let cid = c.id;
                                    self.curve_edit_ui(ui, cid);
                                }
                                if !self.edge_sel.is_empty() {
                                    ui.label(trn("{} edges", "{} edge", self.edge_sel.len()));
                                    let b = self.edge_sel[0].0;
                                    let sel: Vec<u32> = self
                                        .edge_sel
                                        .iter()
                                        .filter(|(bb, _)| *bb == b)
                                        .map(|(_, e)| *e)
                                        .collect();
                                    let n = self.chain_extra(b, &sel).len();
                                    if n > 0 {
                                        ui.colored_label(
                                    crate::theme::rgb(217, 128, 255),
                                    trn(
                                        "{} more edges continue them tangentially and are treated too",
                                        "{} more edge continues them tangentially and is treated too",
                                        n,
                                    ),
                                );
                                    }
                                }
                                for (b, f) in &self.selection.clone() {
                                    if let Some(meta) = self.entry(*b).and_then(|m| m.faces.get(*f as usize)).cloned()
                                    {
                                        if self.doc.mesh(*b).is_some() {
                                            // a wall or a hole of a mesh
                                            ui.label(match meta.kind {
                                                FaceKind::Plane => trf("Wall of the mesh (flat) #{}", &[f.to_string()]),
                                                FaceKind::Cylinder => trf("{} of the mesh #{}", &[
                                                    tr(self.mesh_round_kind(*b, *f)),
                                                    f.to_string(),
                                                ]),
                                                _ => tr("A part of the mesh"),
                                            });
                                            if meta.kind == FaceKind::Cylinder {
                                                let a = meta.normal;
                                                ui.label(trf(
                                                    "Axis: {}, {}, {}",
                                                    &[format!("{:.3}", a.x), format!("{:.3}", a.y), format!("{:.3}", a.z)],
                                                ));
                                            }
                                            if meta.kind == FaceKind::Plane {
                                                let r = ui.checkbox(
                                                    &mut self.mesh_ui.tilt,
                                                    tr("Move anyway, the neighbouring walls slant"),
                                                );
                                                self.probe_widget("mesh_tilt", r.rect);
                                                r.on_hover_text(tr(
                                                    "For a wall whose neighbours are not square to it (a slope, a bevel): the triangles next to it are stretched. It is refused if the mesh would cut through itself",
                                                ));
                                            }
                                        } else {
                                            ui.label(trf(
                                                "Face #{}: {}",
                                                &[f.to_string(), tr(&format!("{:?}", meta.kind))],
                                            ));
                                        }
                                        // a hole, a pin or a round face of a body: the diameter for information (a hole or pin is changed in the panel next to it)
                                        // (the diameter of a round face itself is among the properties below)
                                        if let (None, Some((_, d))) = (meta.cyl_diameter, meta.disc) {
                                            ui.label(trf("Diameter: {} mm", &[fmt_num(d)]));
                                        }
                                        if meta.kind == FaceKind::Plane {
                                            ui.label(trf(
                                                "Normal: {}, {}, {}",
                                                &[
                                                    format!("{:.2}", meta.normal.x),
                                                    format!("{:.2}", meta.normal.y),
                                                    format!("{:.2}", meta.normal.z),
                                                ],
                                            ));
                                        }
                                        if let Some(ft) = self.doc.body(*b).and_then(|bd| {
                                            bd.features.iter().find(|ft| ft.faces.contains(&FaceId(*f)))
                                        }) {
                                            let name = tr(if ft.kind == rolidium_doc::BlendKind::Round {
                                                "Round"
                                            } else {
                                                "Chamfer"
                                            });
                                            ui.label(trf("{}: {} mm", &[name, fmt_num(ft.size)]));
                                        }
                                    }
                                }
                                let face_body = self.selection.first().map(|s| s.0);
                                if let Some(b) = face_body.filter(|b| self.made_by_profiles(*b)) {
                                    let kind = self.selection.first().and_then(|(sb, f)| self.entry(*sb).and_then(|m| m.faces.get(*f as usize)).map(|m| m.kind));
                                    self.link_sources_ui(ui, b, Some(kind.unwrap_or(FaceKind::Other)));
                                }
                                self.properties_ui(ui);
                                self.edge_distance_ui(ui);
                                if let Some((s, i)) = self.region_sel {
                                    if let Some(r) = self
                                        .regions
                                        .iter()
                                        .find(|r| r.id == s)
                                        .and_then(|r| r.regions.get(i))
                                    {
                                        ui.label(trf("Sketch region #{}", &[(i + 1).to_string()]));
                                        ui.label(trf("Area: {} mm²", &[format!("{:.2}", r.area())]));
                                        ui.label(trf("Holes: {}", &[r.holes.len().to_string()]));
                                    }
                                }
                                // under the selection: the faces that are marked there are the ones that the analysis holds and loads
                                self.analysis_ui(ui);
                            });
                    }
                });
            });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                if self.record.on {
                    // a picture of a fixed shape in the middle, black round it
                    let full = ui.max_rect();
                    ui.painter().rect_filled(full, 0.0, Color32::BLACK);
                    let r = self.record_rect(full);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                        prof!("viewport total", self.viewport(ui));
                    });
                } else {
                    prof!("viewport total", self.viewport(ui));
                }
            });

        let vr = self.viewport_rect;
        self.record_tick(&ctx, vr);
        self.docks.area = Some(vr);
        prof!("show_dim_panel", self.show_dim_panel(&ctx, vr));
        prof!("move_panel", self.move_panel(&ctx, vr));
        prof!("combine_panel", self.combine_panel(&ctx, vr));
        prof!("link_panel", self.link_panel(&ctx, vr));
        prof!("sketch_pattern_panel", self.sketch_pattern_panel(&ctx, vr));
        prof!("shell_panel", self.shell_panel(&ctx, vr));
        prof!("section_panel", self.section_panel(&ctx, vr));
        prof!("text_panel", self.text_panel(&ctx, vr));
        self.hole_panel(&ctx, vr);
        self.spline_panel(&ctx, vr);
        self.shapes_panel(&ctx, vr);
        self.sketch_move_panel(&ctx, vr);
        prof!("busy_overlay", self.busy_overlay(&ctx, vr));
        self.crash_offer_window(&ctx);
        self.live_overlay(&ctx, vr);
        self.replay_panel(&ctx);
        self.live_indicator(&ctx, vr);
        self.mesh_overlay(&ctx, vr);
        prof!("measure_panel", self.measure_panel(&ctx, vr));
        self.body_dims_ui(&ctx, vr);
        prof!("loft_panel", self.loft_panel(&ctx, vr));
        prof!("helix_panel", self.helix_panel(&ctx, vr));
        prof!("sweep_panel", self.sweep_panel(&ctx, vr));
        prof!("plane_at_panel", self.plane_at_panel(&ctx, vr));
        prof!("plane_free_panel", self.plane_free_panel(&ctx, vr));
        prof!("line3_panel", self.line3_panel(&ctx, vr));
        prof!("join_panel", self.join_panel(&ctx, vr));
        prof!("revolve_panel", self.revolve_panel(&ctx, vr));
        prof!("plane_window", self.plane_window(&ctx));
        prof!("handle_export_dialog", self.handle_export_dialog(&ctx));
        prof!("settings_window", self.settings_window(&ctx));
        prof!("about_window", self.about_window(&ctx));
        prof!("updates_tick", self.updates_tick(&ctx));
        prof!("updates_ui", self.updates_ui(&ctx));
        prof!("feedback_preview", self.feedback_preview(&ctx));
        prof!("feedback_big", self.feedback_big(&ctx));
        prof!("guide_window", self.guide_window(&ctx));
        prof!("rename_window", self.rename_window(&ctx));
        prof!("derived_window", self.derived_window(&ctx));
        prof!("combine_window", self.combine_window(&ctx));
        prof!("dialogs", self.dialogs(&ctx));
        self.import_dialog_ui(&ctx);
        self.reselect_moved_hole();
        self.autosave_tick();
        self.probe_tick(&ctx);

        if self.show_debug || self.bench.is_some() {
            let tris: usize = self.meshes.iter().map(|m| m.mesh.triangle_count()).sum();
            let text = format!(
                "{}\nbackend: {}\n{:.0} fps   frame {:.1} ms\ntriangles: {}\nlast kernel op: {}\n{}",
                self.adapter,
                self.backend,
                self.fps_smooth,
                self.frame_ms,
                tris,
                self.last_op_ms
                    .map_or("-".to_string(), |v| format!("{v:.1} ms (incl. meshing)")),
                self.gfx_debug_text()
            );
            let text = format!(
                "{text}\nwork of the window per frame: {:.1} ms (viewport {:.1}, pointer {:.1}; the wait for the frame rate ceiling, {:.1} ms, is not counted)\nthe three dearest parts (ms): {}\nceiling: {}\nhand-over (as requested): {}\nframes drawn: {}",
                self.work_ms[0],
                self.work_ms[1],
                self.work_ms[2],
                self.last_pace_ms,
                crate::prof::top3_text(),
                match self.settings.fps_cap.as_str() {
                    "monitor" => "by the monitor".to_string(),
                    "none" => "none".to_string(),
                    n => format!("{n} fps"),
                },
                crate::settings::PRESENT.get().map_or("-", |s| s.as_str()),
                crate::startup::frame_count()
            );
            // who asked for the last frame (a frame without a reason is a bug: nothing should draw at rest)
            let causes: Vec<String> = ctx
                .repaint_causes()
                .iter()
                .take(3)
                .map(|c| {
                    format!(
                        "{}:{}",
                        c.file.rsplit(['/', '\\']).next().unwrap_or(c.file),
                        c.line
                    )
                })
                .collect();
            let text = format!(
                "{text}\nlast frame asked for by: {}\nview: pointer moved {}, pick running {}, scene sent {}, camera or size changed {}",
                if causes.is_empty() {
                    "-".into()
                } else {
                    causes.join(", ")
                },
                self.repaint_why.0,
                self.repaint_why.1,
                self.repaint_why.2,
                self.repaint_why.3
            );
            // inside the model area (never over the bars or the columns): default in the lower left corner, dragged by the mouse
            let vr = self.viewport_rect;
            let [ox, oy] = self.settings.diag_pos.unwrap_or([8.0, 8.0]);
            let size = self.diag_size;
            let max_x = (vr.width() - size.x).max(0.0);
            let max_y = (vr.height() - size.y).max(0.0);
            let pos = Pos2::new(
                vr.left() + ox.clamp(0.0, max_x),
                vr.bottom() - size.y - oy.clamp(0.0, max_y),
            );
            const W: f32 = 520.0;
            let mut close = false;
            let mut drag = Vec2::ZERO;
            let mut released = false;
            #[allow(deprecated)]
            let area = egui::Area::new(egui::Id::new("debug_overlay"))
                .fixed_pos(pos)
                .constrain_to(vr)
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_black_alpha(200))
                        .show(ui, |ui| {
                            ui.set_width(W);
                            // the bar: the move icon (drag here), the title and the cross that closes the panel (as F12 does)
                            let (bar, bar_resp) =
                                ui.allocate_exact_size(Vec2::new(W, 22.0), egui::Sense::click_and_drag());
                            let ink = crate::theme::rgb(140, 255, 140);
                            ui.painter().rect_filled(bar, 0.0, Color32::from_white_alpha(28));
                            let c = Pos2::new(bar.left() + 14.0, bar.center().y);
                            let st = Stroke::new(1.5, ink);
                            for d in [Vec2::X, Vec2::Y] {
                                ui.painter().line_segment([c - d * 7.0, c + d * 7.0], st);
                                for sgn in [-1.0_f32, 1.0] {
                                    let tip = c + d * 7.0 * sgn;
                                    let perp = Vec2::new(d.y, d.x);
                                    ui.painter()
                                        .line_segment([tip, tip - d * 3.0 * sgn + perp * 2.5], st);
                                    ui.painter()
                                        .line_segment([tip, tip - d * 3.0 * sgn - perp * 2.5], st);
                                }
                            }
                            ui.painter().text(
                                Pos2::new(bar.left() + 30.0, bar.center().y),
                                egui::Align2::LEFT_CENTER,
                                "Diagnostics (F12)",
                                egui::FontId::monospace(12.0),
                                ink,
                            );
                            let x_rect = Rect::from_center_size(
                                Pos2::new(bar.right() - 14.0, bar.center().y),
                                Vec2::splat(18.0),
                            );
                            let x_resp = ui.interact(
                                x_rect,
                                egui::Id::new("debug_overlay_close"),
                                egui::Sense::click(),
                            );
                            if x_resp.hovered() {
                                ui.painter()
                                    .rect_filled(x_rect, 3.0, Color32::from_white_alpha(40));
                            }
                            for (a, b) in [((-1.0, -1.0), (1.0, 1.0)), ((-1.0, 1.0), (1.0, -1.0))] {
                                ui.painter().line_segment(
                                    [
                                        x_rect.center() + Vec2::new(a.0, a.1) * 4.5,
                                        x_rect.center() + Vec2::new(b.0, b.1) * 4.5,
                                    ],
                                    st,
                                );
                            }
                            if x_resp.clicked() {
                                close = true;
                            }
                            if bar_resp.dragged() && !x_resp.hovered() {
                                drag = bar_resp.drag_delta();
                            }
                            released = bar_resp.drag_stopped();
                            if bar_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            // the lines: a fixed width (a long line is cut, the panel does not change its width with the text)
                            ui.add_space(3.0);
                            for line in text.lines() {
                                ui.horizontal(|ui| {
                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(line).monospace().color(ink))
                                            .truncate(),
                                    );
                                });
                            }
                            ui.add_space(4.0);
                        });
                });
            self.diag_size = area.response.rect.size();
            if close {
                self.show_debug = false;
            }
            if drag != Vec2::ZERO {
                let [x, y] = self.settings.diag_pos.unwrap_or([8.0, 8.0]);
                self.settings.diag_pos =
                    Some([(x + drag.x).clamp(0.0, max_x), (y - drag.y).clamp(0.0, max_y)]);
            }
            if released {
                self.settings.save();
            }
        }

        if !self.first_frame_done && !self.meshes.is_empty() {
            self.first_frame_done = true;
            let ms = self.started.elapsed().as_secs_f64() * 1000.0;
            log(&format!("first frame with content after {ms:.0} ms"));
            self.first_frame_ms_value = ms;
            if let Some(b) = &mut self.bench {
                b.first_frame_ms = ms;
            }
            if self.exit_after_first_frame {
                println!("time to first frame: {ms:.0} ms");
                if std::env::var_os("ROLIDIUM_MEASURE_VIEW").is_some()
                    || BENCH_RUN.load(std::sync::atomic::Ordering::Relaxed)
                {
                    // the frames while the view turns, then the small operations (see docs/DECISIONS.md D38, D39)
                    self.measure_view = Some((0, Vec::new(), Instant::now()));
                    self.exit_after_first_frame = false;
                } else {
                    crate::startup::finish();
                    std::process::exit(0);
                }
            }
        }
        if let Some((n, times, last)) = &mut self.measure_view {
            times.push(last.elapsed().as_secs_f64() * 1e3);
            *last = Instant::now();
            *n += 1;
            let bench = BENCH_RUN.load(std::sync::atomic::Ordering::Relaxed);
            let started = self.measure_started.get_or_insert_with(Instant::now);
            // `--bench` turns the view for 5 seconds; the old measuring (ROLIDIUM_MEASURE_VIEW) for 60 frames
            let done = if bench {
                started.elapsed().as_secs_f64() >= 5.0
            } else {
                *n >= 60
            };
            if done {
                let seconds = started.elapsed().as_secs_f64();
                let mut t = times.split_off(2.min(times.len().saturating_sub(1)));
                t.sort_by(|a, b| a.total_cmp(b));
                let text = format!(
                    "frame while turning: median {:.1} ms, worst {:.1} ms ({} frames in {:.1} s)",
                    t[t.len() / 2],
                    t[t.len() - 1],
                    t.len(),
                    seconds
                );
                println!("{text}");
                let adapter = self
                    .adapter_description
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim_start_matches("name: ")
                    .to_string();
                println!("graphics adapter: {adapter}");
                println!("graphics interface (backend): {}", self.backend);
                log(&format!(
                    "bench: first frame with content after {:.0} ms; {text}; adapter {}; backend {}; {} bodies",
                    self.first_frame_ms_value,
                    adapter,
                    self.backend,
                    self.doc.bodies().len()
                ));
                if BENCH_RUN.load(std::sync::atomic::Ordering::Relaxed) && self.start_edit_bench() {
                    self.measure_view = None;
                    return;
                }
                crate::startup::finish();
                std::process::exit(0);
            }
            self.camera.orbit(6.0, 0.0);
            ctx.request_repaint();
        }
    }
}

/// The mark before the name of a body that a link made (a pattern, a mirror, a shell). It has to be a character that the fonts of the program have
/// (a test checks it; the chain character U+26D3 is in none of them and was drawn as an empty box).
/// How clear the X-ray is at the start (0 solid, 1 invisible).
pub const DEFAULT_XRAY_TRANSPARENCY: f32 = 0.8;

pub const LINKED_MARK: &str = "\u{2194}";

#[cfg(test)]
mod marks {
    use super::*;

    #[test]
    fn the_marks_in_the_lists_exist_in_the_fonts() {
        let ctx = egui::Context::default();
        install_fallback_fonts(&ctx);
        let mut out = ctx.run_ui(Default::default(), |_| {});
        let all = ctx.fonts_mut(|f| {
            LINKED_MARK
                .chars()
                .chain("\u{25A6}".chars())
                .all(|c| f.has_glyph(&egui::FontId::proportional(14.0), c))
        });
        assert!(all, "a mark of a list is not in the fonts");
        // and the one that was drawn as an empty box is not, so the test would notice it
        assert!(!ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(14.0), '\u{26D3}')));
        out.textures_delta.clear();
    }
}

#[cfg(test)]
mod glyphs {
    use super::*;

    /// Every character that the program writes in its windows is in the fonts that are shipped with it (a character that is not drawn as an empty box: the arrow in the panel of the
    /// Mirror tool was). The characters are those of the string literals of the sources of the window and of the five language files.
    #[test]
    fn every_character_of_the_texts_is_in_the_fonts() {
        let ctx = egui::Context::default();
        install_fallback_fonts(&ctx);
        let mut out = ctx.run_ui(Default::default(), |_| {});
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut texts: Vec<(String, String)> = Vec::new();
        let mut files = Vec::new();
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        walk(&root.join("crates/rolidium-app/src"), &mut files);
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if [
                "selftest.rs",
                "computer.rs",
                "computer_window.rs",
                "bench.rs",
                "i18n.rs",
                "probe.rs",
                "logging.rs",
            ]
            .contains(&name.as_str())
            {
                continue;
            }
            for lit in crate::i18n::coverage::literals(&std::fs::read_to_string(&f).unwrap()) {
                texts.push((name.clone(), lit));
            }
        }
        for l in ["cs", "de", "es", "fr", "ja"] {
            let text = std::fs::read_to_string(root.join(format!("assets/lang/{l}.txt"))).unwrap();
            for line in text
                .lines()
                .filter(|x| !x.starts_with('#') && !x.starts_with('@'))
            {
                texts.push((format!("{l}.txt"), line.to_string()));
            }
        }
        let mut missing: std::collections::BTreeSet<(char, String)> = Default::default();
        ctx.fonts_mut(|f| {
            for (file, t) in &texts {
                for c in t.chars() {
                    if c.is_ascii() || c.is_whitespace() || c.is_control() {
                        continue;
                    }
                    if !f.has_glyph(&egui::FontId::proportional(14.0), c)
                        || !f.has_glyph(&egui::FontId::monospace(14.0), c)
                    {
                        missing.insert((c, format!("{file}: {}", t.chars().take(60).collect::<String>())));
                    }
                }
            }
        });
        for (c, at) in &missing {
            eprintln!("U+{:04X} {c} is not in the fonts ({at})", *c as u32);
        }
        assert!(
            missing.is_empty(),
            "{} characters are not in the fonts",
            missing.len()
        );
        out.textures_delta.clear();
    }
}

/// Set by `rolidium --bench file`: after the first frame the view turns for 5 seconds and the frame times are reported.
pub static BENCH_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Japanese (and other CJK) characters come from Noto Sans JP (SIL Open Font License 1.1), used only for the characters
/// the built-in fonts do not have, so that file names in the file dialog are shown correctly in every language.
fn install_fallback_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto-sans-jp".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/NotoSansJP-Regular.otf"
        ))),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("noto-sans-jp".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Which bodies are tinted as a whole, as `(slot, kind)`: kind 1 selected, 2 target of Combine, 3 tool of Combine, 4 under the pointer.
/// Move and Combine always take the whole body, never a single face.
#[allow(clippy::too_many_arguments)]
fn marks_for(
    tool: Tool,
    move_sel: &[BodyId],
    dragging: bool,
    hovered: Option<BodyId>,
    target: Option<BodyId>,
    tools: &[BodyId],
    body_sel: Option<BodyId>,
    slot_of: impl Fn(BodyId) -> Option<u32>,
) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    let mut add = |b: BodyId, kind: u32| {
        if let Some(s) = slot_of(b) {
            out.push((s, kind));
        }
    };
    match tool {
        Tool::Move => {
            for b in move_sel {
                add(*b, 1);
            }
            if !dragging {
                if let Some(b) = hovered {
                    add(b, 4);
                }
            }
        }
        Tool::Combine => {
            if let Some(t) = target {
                add(t, 2);
            }
            for t in tools {
                add(*t, 3);
            }
            if let Some(b) = hovered {
                add(b, 4);
            }
        }
        _ => {
            if let Some(b) = body_sel {
                add(b, 1);
            }
        }
    }
    out.truncate(16);
    out
}

/// The box around all meshes, from the boxes of their faces (no walk over all vertices after every change).
fn scene_bounds(meshes: &[MeshEntry], lo: &mut Vec3, hi: &mut Vec3) {
    for m in meshes {
        for f in m.faces.iter() {
            if f.bounds.0.x <= f.bounds.1.x {
                *lo = lo.min(f.bounds.0);
                *hi = hi.max(f.bounds.1);
            }
        }
    }
}

#[cfg(test)]
mod marks_tests {
    #[test]
    fn a_join_with_a_tolerance_is_information_and_other_notices_stay_errors() {
        assert!(notice_is_info(&rolidium_doc::join::tolerance_text(0.0004)));
        assert!(!notice_is_info(
            "The new volume touches the body only along an edge"
        ));
        assert!(!notice_is_info(&format!(
            "{}; something else",
            rolidium_doc::join::tolerance_text(0.0004)
        )));
        // R3-6: the sign of a distance not used in a mode chosen by hand is information
        for t in [
            "In the mode Add the sign is not used: added 15 mm",
            "In the mode Remove the sign is not used: removed 2.5 mm",
            "In the mode New body the sign is not used: pulled out by 3 mm",
        ] {
            assert!(notice_is_info(t), "{t}");
        }
    }

    #[test]
    fn the_plane_of_a_sketch_is_described_for_the_tree() {
        crate::i18n::set_language("en");
        let plane = |origin: DVec3, normal: DVec3| PlaneDef {
            origin,
            normal,
            x_dir: if normal.cross(DVec3::X).length() > 0.1 {
                DVec3::X
            } else {
                DVec3::Y
            },
        };
        assert_eq!(plane_text(&plane(DVec3::ZERO, DVec3::Z), None), "on XY");
        assert_eq!(
            plane_text(&plane(DVec3::new(3.0, 4.0, 12.5), DVec3::Z), None),
            "on XY moved by +12.5 mm"
        );
        assert_eq!(
            plane_text(&plane(DVec3::new(0.0, -7.0, 0.0), DVec3::Y), None),
            "on XZ moved by -7 mm"
        );
        assert_eq!(plane_text(&plane(DVec3::ZERO, -DVec3::X), None), "on YZ");
        let tilted = DVec3::new(0.0, (30f64).to_radians().sin(), (30f64).to_radians().cos());
        assert_eq!(
            plane_text(&plane(DVec3::ZERO, tilted), None),
            "on a plane tilted 30° from XY"
        );
        assert_eq!(
            plane_text(&plane(DVec3::ZERO, DVec3::Z), Some("Tube")),
            "on a face of Tube"
        );
    }

    use super::*;

    #[test]
    fn the_presentation_mode_leaves_out_the_card_and_the_software_label_only() {
        assert_eq!(status_labels(false, true), (true, true));
        assert_eq!(status_labels(false, false), (true, false));
        assert_eq!(status_labels(true, true), (false, false));
        assert_eq!(status_labels(true, false), (false, false));
    }

    fn slot(b: BodyId) -> Option<u32> {
        // body ids 10, 20, 30 live in slots 0, 1, 2; body 99 has no mesh
        [10, 20, 30].iter().position(|x| *x == b).map(|i| i as u32)
    }

    #[test]
    fn move_tints_the_selected_bodies_and_the_hovered_one_as_a_whole() {
        let m = marks_for(Tool::Move, &[10, 20], false, Some(30), None, &[], None, slot);
        assert_eq!(m, vec![(0, 1), (1, 1), (2, 4)]);
        // while dragging the hover tint is off
        let m = marks_for(Tool::Move, &[10], true, Some(30), None, &[], None, slot);
        assert_eq!(m, vec![(0, 1)]);
    }

    #[test]
    fn combine_tints_target_tools_and_hover() {
        let m = marks_for(Tool::Combine, &[], false, Some(30), Some(10), &[20], None, slot);
        assert_eq!(m, vec![(0, 2), (1, 3), (2, 4)]);
        // a body without a mesh is skipped
        let m = marks_for(Tool::Combine, &[], false, None, Some(99), &[20], None, slot);
        assert_eq!(m, vec![(1, 3)]);
    }

    #[test]
    fn other_tools_tint_only_the_selected_body() {
        let m = marks_for(
            Tool::Select,
            &[10],
            false,
            Some(30),
            Some(10),
            &[20],
            Some(20),
            slot,
        );
        assert_eq!(m, vec![(1, 1)]);
        let m = marks_for(Tool::Pull, &[], false, None, None, &[], None, slot);
        assert!(m.is_empty());
    }
}

/// The tolerance that a refused merge asks for ("... Merge with a tolerance of 0.11 mm? ..."): None when the message is another one.
fn combine_gap_in(msg: &str) -> Option<f64> {
    if !msg.contains("do not touch exactly") {
        return None;
    }
    msg.split("Merge with a tolerance of ")
        .nth(1)?
        .split(' ')
        .next()?
        .parse()
        .ok()
}

/// The name offered for an export: the name of the document with the extension of the format ("tube.rolidium" gives "tube.stl"), "model" for a document never saved.
fn export_file_name(doc: Option<&std::path::Path>, ext: &str) -> String {
    let stem = doc
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "model".into());
    format!("{stem}.{ext}")
}

#[cfg(test)]
mod export_name_tests {
    use super::export_file_name;
    use std::path::Path;

    #[test]
    fn the_export_takes_the_name_of_the_document() {
        assert_eq!(
            export_file_name(Some(Path::new("/d/trubka.rolidium")), "stl"),
            "trubka.stl"
        );
        assert_eq!(
            export_file_name(Some(Path::new("dir/a b.v2.rolidium")), "step"),
            "a b.v2.step"
        );
        assert_eq!(
            export_file_name(Some(Path::new("trubka.rolidium")), "3mf"),
            "trubka.3mf"
        );
        assert_eq!(export_file_name(None, "stl"), "model.stl");
    }
}

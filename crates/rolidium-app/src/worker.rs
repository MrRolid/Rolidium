// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Background thread for all geometry work. The UI thread never waits for the kernel: it sends
//! a [`Work`] item and polls for the [`Done`] answer. Panics inside the kernel are caught here
//! and reported as errors, so the UI always survives and the document is never half-changed.

use crate::logging::log;
use rolidium_doc::file::Loaded;
use rolidium_doc::{Computed, DocError, Document, Job, State};
use rolidium_kernel::{Mesh, Solid};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// What the UI needs to know about a face without asking the kernel.
/// A body to be meshed again for the zoom: the body, its present mesh, and the faces that are in view (the others stay as they are).
pub struct RemeshBody {
    pub body: BodyInput,
    /// The present mesh of the body: the faces out of view are taken from it.
    pub base: Arc<Mesh>,
    pub fine: Vec<bool>,
    /// The size of a pixel (mm) at this body, and the most triangles it may get.
    pub pixel_mm: f64,
    pub max_triangles: usize,
}

use rolidium_doc::display::{entry_of, mesh_entry, MeshCache};
pub use rolidium_doc::display::{BodyInput, FaceMeta, MeshEntry, MeshInput};

/// A GPU the worker may use to render the preview picture stored in a file.
pub struct GpuHandle {
    pub device: rolidium_render::wgpu::Device,
    pub queue: rolidium_render::wgpu::Queue,
}

pub enum Work {
    Command(Job),
    /// Write the document to a file (also used by autosave). The preview needs `gpu` and `meshes`.
    SaveFile {
        doc: Box<Document>,
        path: PathBuf,
        gpu: Option<GpuHandle>,
        meshes: Arc<Vec<MeshEntry>>,
        autosave: bool,
    },
    OpenFile {
        path: PathBuf,
    },
    ReadStep {
        path: PathBuf,
    },
    ExportStep {
        solids: Vec<(Solid, String)>,
        path: PathBuf,
    },
    Meshes {
        bodies: Vec<BodyInput>,
        /// The meshes (STL) of the document with their regions.
        meshes: Vec<MeshInput>,
    },
    /// New display meshes for the current zoom (in the background, while the person looks at the model).
    Remesh {
        ticket: u64,
        /// The bodies with the deflection and triangle count of their present meshes.
        bodies: Vec<RemeshBody>,
    },
    ExportStl {
        /// For a 3MF file: the name, the colour and the colours of the faces of each solid (as long as `solids`); `None` for an STL file.
        three_mf: Option<Vec<ThreeMfBody>>,
        solids: Vec<Solid>,
        /// The meshes (STL) of the document that are exported with the solids as they are.
        meshes: Vec<Arc<rolidium_mesh::TriMesh>>,
        path: PathBuf,
        params: StlParams,
    },
    /// Reads STL files (binary or ASCII) and checks the meshes.
    ReadStl {
        paths: Vec<PathBuf>,
    },
    /// Triangle count for the export dialog.
    MeshStats {
        solids: Vec<Solid>,
        params: StlParams,
        ticket: u64,
    },
    /// Real result of a fillet/chamfer for the live preview while dragging.
    EdgePreview {
        ticket: u64,
        body: BodyInput,
        edges: Vec<u32>,
        size: f64,
        chamfer: bool,
        angle_deg: f64,
        flip: bool,
    },
}

/// What a 3MF file keeps of a body besides its shape.
#[derive(Clone, Debug)]
pub struct ThreeMfBody {
    pub name: String,
    pub color: [f32; 3],
    /// The faces that have a colour of their own (face number, colour).
    pub faces: Vec<(u32, [f32; 3])>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StlParams {
    /// Largest deviation from the exact shape (mm).
    pub deviation: f64,
    /// Largest angle between neighbouring facets (degrees).
    pub angle_deg: f64,
    pub ascii: bool,
}

/// A mesh read from an STL file, as it is in the file (the unit is chosen afterwards), with the result of the check.
pub struct StlLoaded {
    pub name: String,
    pub mesh: rolidium_mesh::TriMesh,
    pub analysis: rolidium_mesh::check::Analysis,
    /// The unit is the one of the file (3MF): the choice of the unit in the dialog does not apply.
    pub fixed_unit: bool,
    /// The share (0 to 1) of the surface that is in flat pieces of four triangles or more; `None` for a big mesh (not looked at).
    pub flat_share: Option<f64>,
}

/// The solids of a STEP file with their names, and the reasons why some were skipped.
pub type StepSolids = (Vec<(Solid, String)>, Vec<String>);

#[allow(clippy::large_enum_variant)]
pub enum Done {
    /// Saved: the path, the state that was written and whether it was an autosave.
    /// Not saved: why, and whether it was an autosave.
    Saved(Result<(PathBuf, Arc<State>, bool), (String, bool)>),
    Opened(Result<(PathBuf, Box<Loaded>), String>),
    StepRead(Result<StepSolids, String>),
    StlRead(Vec<Result<StlLoaded, String>>),
    StepExported(Result<PathBuf, String>),
    /// A background job died with an internal error.
    Failed(String),
    Command(Result<(Computed, Vec<MeshEntry>), String>),
    /// The command edits a body that a link made: the command, the link, its name and the name of the body (the person decides).
    Derived(Box<(rolidium_doc::Command, rolidium_doc::LinkId, String, String)>),
    /// The command was refused with a fix to offer (D178): the message, the label of the button and the command it makes.
    Offer(Box<(String, String, rolidium_doc::Command)>),
    Meshes(Result<Vec<MeshEntry>, String>),
    Export(Result<(PathBuf, usize), String>),
    MeshStats(u64, Result<usize, String>),
    EdgePreview(u64, Result<MeshEntry, String>),
    Remesh(u64, Result<Vec<MeshEntry>, String>),
}

pub struct Worker {
    tx: Sender<Work>,
    atx: Sender<Work>,
    rx: Receiver<(Done, f32, u64)>,
    /// The generation of the worker thread (D177): a thread that was given up after a cancel keeps running, its late answer (of an older generation) is thrown away.
    /// 0: the autosave thread, whose answers always count.
    gen: u64,
    /// For a new worker thread: the queue of the jobs (the new thread takes over what waits in it) and the generation that is current.
    wtx: Sender<(Done, f32, u64)>,
    queue: Arc<std::sync::Mutex<Receiver<Work>>>,
    current: Arc<std::sync::atomic::AtomicU64>,
    ctx: eframe::egui::Context,
    /// Answers given without the thread (the cancel of a job that was given up).
    injected: std::collections::VecDeque<(Done, f32)>,
    /// How many late answers of jobs that were given up came and were thrown away (for the probe of the window tests, D178).
    pub late_answers: u32,
}

/// The entry of a body for a mesh made for the current zoom (`pixel_mm` per pixel), with at most `max_triangles` triangles.
fn mesh_entry_view(r: &RemeshBody) -> Result<MeshEntry, String> {
    let b = &r.body;
    let mesh =
        b.2.view_mesh_faces(r.pixel_mm, &r.fine, r.max_triangles, Some(&*r.base))
            .map_err(|e| e.to_string())?;
    entry_of(b, mesh)
}

/// The finer meshes for these bodies (independent bodies on several threads).
pub fn remesh_entries(bodies: &[RemeshBody]) -> Vec<Result<MeshEntry, String>> {
    rolidium_kernel::par::map_groups(bodies, |r| &r.body.2, mesh_entry_view)
}

fn meshes_of(bodies: &[BodyInput], cache: &mut MeshCache) -> Result<Vec<MeshEntry>, String> {
    cache.entries(bodies)
}

/// A small isometric picture of the model for the file (None if the GPU cannot be used).
fn preview_png(gpu: &GpuHandle, meshes: &[MeshEntry]) -> Option<Vec<u8>> {
    render_png(gpu, meshes, None, [320, 240], &PictureView::default())
}

/// What a picture shows besides the shapes, as the window shows it: the X-ray of the whole view or of single bodies, and the section plane.
#[derive(Clone, Default)]
pub struct PictureView {
    pub xray: bool,
    pub xray_bodies: Vec<rolidium_doc::BodyId>,
    /// The section plane (normal and offset, as the window gives it to the renderer).
    pub clip: Option<[f32; 4]>,
    /// How much of an X-rayed body shows (0: the default).
    pub xray_alpha: f32,
    /// The surface of the result of the strength analysis, drawn in place of the bodies in `hidden`, and the scale of its movement.
    pub result: Option<(std::sync::Arc<rolidium_cli::analyze::ResultSurface>, f32)>,
    pub hidden: Vec<rolidium_doc::BodyId>,
    /// The overlay layers (arrows of the loads, outlines of the holds).
    pub layers: Vec<rolidium_render::PreviewDraw>,
    /// The scale of the colours, its numbers and the marks of a result, written into the picture: the top of the scale (MPa), whether the peak goes above it, and the marks (the place in the world as it is drawn, whether it is the
    /// smallest safety, the text, and whether the text is written).
    pub notes: Option<ResultNotes>,
}

#[derive(Clone, Default)]
pub struct ResultNotes {
    pub top: f64,
    pub plus: bool,
    pub marks: Vec<(glam::Vec3, bool, String, bool)>,
}

/// A picture of the meshes as the window draws them: from `camera` (None: the isometric view of the whole model), `size` pixels, with the X-ray view when asked.
/// Used for the picture in a file, for the snapshots that the live MCP gives to the agent, and for the sequence of pictures of the recording mode.
pub fn render_png(
    gpu: &GpuHandle,
    meshes: &[MeshEntry],
    camera: Option<rolidium_render::Camera>,
    size: [u32; 2],
    view: &PictureView,
) -> Option<Vec<u8>> {
    use rolidium_render::{BodyDraw, Camera, Frame, Renderer, StandardView};
    if meshes.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
    for m in meshes {
        for p in &m.mesh.positions {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    let camera = camera.unwrap_or_else(|| {
        let mut camera = Camera::default();
        camera.set_view(StandardView::Isometric);
        camera.fit(lo, hi);
        camera
    });
    let mut r = Renderer::new(&gpu.device, rolidium_render::wgpu::TextureFormat::Rgba8Unorm);
    let draws: Vec<BodyDraw> = meshes
        .iter()
        .map(|m| BodyDraw {
            id: m.id,
            mesh: &m.mesh,
            color: m.color,
            face_colors: &m.face_colors,
            stamp: m.stamp,
        })
        .collect();
    r.set_bodies(&gpu.device, &draws);
    if let Some((surface, scale)) = &view.result {
        r.set_result(&gpu.device, Some(&surface.draw));
        r.set_result_scale(*scale);
    }
    if !view.layers.is_empty() {
        r.set_layers(&gpu.device, &view.layers);
    }
    let frame = Frame {
        camera,
        hover: rolidium_render::ID_NONE,
        selected: Vec::new(),
        body_marks: Vec::new(),
        size,
        grid: None,
        render_ids: false,
        grid_levels: None,
        scene_radius: 0.0,
        xray: view.xray,
        xray_bodies: view.xray_bodies.clone(),
        xray_alpha: view.xray_alpha,
        hidden_bodies: view.hidden.clone(),
        clip: view.clip,
    };
    let mut rgba = r.render_to_rgba(&gpu.device, &gpu.queue, &frame).ok()?;
    // a picture is opaque: the alpha that the X-ray writes into the target (for the blending) must not make the solid bodies see-through in the file
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    // the gradient and the shadow of the recording mode are in the picture too
    rolidium_render::apply_background_effects(&mut rgba, size[0], size[1]);
    if let Some(n) = &view.notes {
        use rolidium_cli::picture_text::Note;
        let notes: Vec<Note> = n
            .marks
            .iter()
            .filter_map(|(p, min, text, write)| {
                let (x, y) = rolidium_cli::analyze::project_pixel(
                    &camera,
                    p.to_array(),
                    size[0] as i32,
                    size[1] as i32,
                )?;
                Some(if *min {
                    Note::MinSafety {
                        x,
                        y,
                        text: text.clone(),
                    }
                } else {
                    Note::Singular {
                        x,
                        y,
                        text: write.then(|| text.clone()),
                    }
                })
            })
            .collect();
        rolidium_cli::picture_text::draw_result_notes(
            &mut rgba,
            size[0] as i32,
            size[1] as i32,
            &rolidium_cli::analyze::scale_colors(),
            n.top,
            n.plus,
            &notes,
        );
        rolidium_cli::picture_text::draw_disclaimer(
            &mut rgba,
            size[0] as i32,
            size[1] as i32,
            rolidium_cli::verdict::DISCLAIMER,
        );
    }
    rolidium_render::encode_png(&rgba, size[0], size[1]).ok()
}

fn describe_panic(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

/// Never called: a provoked fault always ends with an error.
fn unreachable_fault() -> (Computed, Vec<MeshEntry>) {
    panic!("the provoked fault did not fail")
}

fn handle(work: Work, cache: &mut MeshCache) -> Done {
    // a cancel request belongs to the job that was running; every new job starts clean
    // (the autosave runs beside the operations and must not clear their cancel request)
    if !matches!(work, Work::SaveFile { autosave: true, .. }) {
        rolidium_kernel::reset_cancel();
    }
    match work {
        Work::Command(job) => {
            // for the GUI tests: the kernel faults once inside this command (the fault is caught and the command ends with an error)
            if let Some(kind) = std::env::var("ROLIDIUM_TEST_FAULT_ON_COMMAND")
                .ok()
                .and_then(|v| v.parse::<i32>().ok())
            {
                std::env::remove_var("ROLIDIUM_TEST_FAULT_ON_COMMAND");
                return Done::Command(
                    rolidium_kernel::journal::provoke_fault(kind)
                        .map(|_| unreachable_fault())
                        .map_err(|e| e.to_string()),
                );
            }
            // for the GUI tests: pretend the operation takes this long (it still reacts to Cancel)
            if let Some(ms) = std::env::var("ROLIDIUM_TEST_DELAY_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
            {
                let t = std::time::Instant::now();
                while t.elapsed() < std::time::Duration::from_millis(ms) {
                    if rolidium_kernel::cancel_requested() {
                        return Done::Command(Err("Cancelled".into()));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            // for the GUI tests: the first command is a calculation that does not look at the cancel flag (as some of Open CASCADE do), so the window has to
            // give it up (D177); the commands after it run normally
            static STUCK_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if let Some(ms) = std::env::var("ROLIDIUM_TEST_STUCK_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|_| !STUCK_DONE.swap(true, std::sync::atomic::Ordering::SeqCst))
            {
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
            // for the GUI tests (R3-6b): the first operation of the kernel in the first command never returns; it runs at full load and looks at nothing
            // (`helper`: in the helper process, `each`: there, once for every kind of command, `here`: in this process with the lock of the kernel held)
            static HUNG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
            // ROLIDIUM_TEST_HANG_AFTER: so many commands run normally first
            static RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let first = std::env::var("ROLIDIUM_TEST_HANG_AFTER")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let due = RUN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= first;
            if let Some(v) = std::env::var("ROLIDIUM_TEST_HANG").ok().filter(|_| due) {
                let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
                let text = format!("{:?}", job.command);
                // (a round and a chamfer are one command)
                let mut kind: String = text.chars().take_while(|c| c.is_alphanumeric()).collect();
                if text.contains("chamfer: true") {
                    kind.push_str(" chamfer");
                }
                if hung.is_empty() || (v == "each" && !hung.contains(&kind)) {
                    hung.push(kind);
                    rolidium_kernel::remote::hang_next(v == "here");
                }
            }
            let started = std::time::Instant::now();
            let _ = rolidium_kernel::timing::take();
            let mut run_ms = 0.0;
            let command = job.command.clone();
            let (ran, lost) = rolidium_kernel::remote::watched(|| job.run());
            // the helper process of the kernel ended in the middle of the operation (R3-7): whatever the operation made of that, the document stays as it was
            if lost && !rolidium_kernel::cancel_requested() {
                return Done::Command(Err(rolidium_kernel::remote::HELPER_LOST.into()));
            }
            // a cancel that came during the operation is a cancel, whatever the operation made of it (a search that was cut short, a step that went another way)
            if rolidium_kernel::cancel_requested() {
                return Done::Command(Err("Cancelled".into()));
            }
            // for the GUI tests (D178): the first round is calculated and then holds its thread before the meshes of the result are made, as a round of the kernel
            // that did not stop at a cancel; the window gives it up, and when it wakes it asks the kernel about the new body on a thread that was given up
            static STUCK_AFTER_DONE: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if let Some(ms) = std::env::var("ROLIDIUM_TEST_STUCK_AFTER_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|_| {
                    matches!(
                        command,
                        rolidium_doc::Command::FilletEdges { .. }
                            | rolidium_doc::Command::FilletEdgesFit { .. }
                    )
                })
                .filter(|_| !STUCK_AFTER_DONE.swap(true, std::sync::atomic::Ordering::SeqCst))
            {
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
            if let Err(DocError::Derived {
                link,
                link_name,
                body_name,
                ..
            }) = &ran
            {
                return Done::Derived(Box::new((command, *link, link_name.clone(), body_name.clone())));
            }
            // shapes that nearly lie on a round face: the refusal offers to align them and make the command (D178)
            if let Err(DocError::NearMiss { text, fix }) = &ran {
                return Done::Offer(Box::new((
                    text.clone(),
                    crate::i18n::tr("Align to the edge"),
                    (**fix).clone(),
                )));
            }
            // an operation that failed on faces of a body that nearly coincide: the error offers to repair them and make the operation again (R3-2)
            if let Err(DocError::NearFaces { text, fix }) = &ran {
                return Done::Offer(Box::new((
                    text.clone(),
                    crate::i18n::tr("Repair faces"),
                    (**fix).clone(),
                )));
            }
            // a cut that would take only whole bodies: the refusal offers to delete them (D178)
            if let Err(DocError::Swallowed { text, bodies, names }) = &ran {
                return Done::Offer(Box::new((
                    text.clone(),
                    crate::i18n::trf("Delete {}", &[names.join(", ")]),
                    rolidium_doc::Command::DeleteSwallowed {
                        bodies: bodies.clone(),
                        join_undo: false,
                    },
                )));
            }
            let r = ran.map_err(|e: DocError| e.to_string()).and_then(|c| {
                run_ms = started.elapsed().as_secs_f64() * 1e3;
                let inputs: Vec<BodyInput> = c
                    .state
                    .bodies
                    .iter()
                    .filter(|b| b.visible)
                    .map(|b| (b.id, b.name.clone(), b.solid.clone(), b.color))
                    .collect();
                let mut meshes = meshes_of(&inputs, cache)?;
                meshes.extend(cache.mesh_entries(&rolidium_doc::display::mesh_inputs(&c.state)));
                Ok((c, meshes))
            });
            // where the time went (the same stages as `rolidium-cli times`), for the log
            crate::logging::log(&format!(
                "operation: job {run_ms:.0} ms, with display mesh {:.0} ms; {}",
                started.elapsed().as_secs_f64() * 1e3,
                rolidium_kernel::timing::describe(&rolidium_kernel::timing::take())
            ));
            Done::Command(r)
        }
        Work::SaveFile {
            doc,
            path,
            gpu,
            meshes,
            autosave,
        } => Done::Saved(
            (|| -> Result<_, String> {
                let preview = gpu.and_then(|g| preview_png(&g, &meshes));
                let bytes =
                    rolidium_doc::file::save_to_bytes(&doc, preview.as_deref(), env!("CARGO_PKG_VERSION"))
                        .map_err(|e| e.to_string())?;
                if autosave {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                }
                rolidium_doc::file::save_atomic(&path, &bytes).map_err(|e| e.to_string())?;
                Ok((path, doc.state().clone(), autosave))
            })()
            .map_err(|e| (e, autosave)),
        ),
        Work::OpenFile { path } => Done::Opened(
            rolidium_doc::file::load_file(&path)
                .map(|l| (path, Box::new(l)))
                .map_err(|e| e.to_string()),
        ),
        Work::ReadStep { path } => Done::StepRead(
            std::fs::read(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
                .and_then(|d| Solid::read_step_all_named(&d).map_err(|e| e.to_string())),
        ),
        Work::ExportStep { solids, path } => Done::StepExported(
            Solid::write_step_named(&solids)
                .map_err(|e| e.to_string())
                .and_then(|d| {
                    std::fs::write(&path, d).map_err(|e| format!("cannot write {}: {e}", path.display()))
                })
                .map(|_| path),
        ),
        Work::Meshes { bodies, meshes } => Done::Meshes(meshes_of(&bodies, cache).map(|mut v| {
            v.extend(cache.mesh_entries(&meshes));
            v
        })),
        Work::MeshStats {
            solids,
            params,
            ticket,
        } => Done::MeshStats(
            ticket,
            (|| {
                let mut n = 0;
                for s in &solids {
                    n += s
                        .mesh(params.deviation, params.angle_deg.to_radians())
                        .map_err(|e| e.to_string())?
                        .triangle_count();
                }
                Ok(n)
            })(),
        ),
        Work::Remesh { ticket, bodies } => Done::Remesh(ticket, {
            // independent bodies on several cores; the refined meshes stay in the cache for the next operation
            let made = remesh_entries(&bodies);
            for (r, e) in bodies.iter().zip(&made) {
                if let Ok(e) = e {
                    cache.replace(e, &r.body.2);
                }
            }
            made.into_iter()
                .filter(|r| r.as_ref().map_or(true, |m| !m.mesh.indices.is_empty()))
                .collect()
        }),
        Work::EdgePreview {
            ticket,
            body,
            edges,
            size,
            chamfer,
            angle_deg,
            flip,
        } => Done::EdgePreview(
            ticket,
            (|| {
                let ids: Vec<rolidium_kernel::EdgeId> =
                    edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
                // (a preview that does not end is stopped: the operations wait behind it)
                let limit = std::time::Duration::from_secs(10);
                let r = rolidium_kernel::remote::with_limit(limit, || if chamfer && ((angle_deg - 45.0).abs() > 1e-9 || flip) {
                    body.2.chamfer_angled(&ids, size, angle_deg, flip)
                } else if chamfer {
                    body.2.chamfer(&ids, size)
                } else {
                    body.2.fillet(&ids, size)
                })
                .map_err(|e| match e {
                    // the preview must stay quick: no search for the largest size here (the real operation does that); and the
                    // technical text of the kernel is not for the user
                    rolidium_kernel::KernelError::Native(_) => {
                        "too large for the neighbouring faces, or the edges meet in a way that cannot be rounded or chamfered".to_string()
                    }
                    e => e.to_string(),
                })?;
                mesh_entry(&(body.0, body.1.clone(), r.solid, body.3))
            })(),
        ),
        Work::ReadStl { paths } => Done::StlRead(std::thread::scope(|sc| {
            let hs: Vec<_> = paths
                .iter()
                .map(|path| {
                    sc.spawn(move || -> Vec<Result<StlLoaded, String>> {
                        let shown = path
                            .file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().to_string());
                        let bytes = match std::fs::read(path) {
                            Ok(b) => b,
                            Err(e) => return vec![Err(format!("{shown}: cannot read the file ({e})"))],
                        };
                        let stem = path
                            .file_stem()
                            .map_or_else(|| "Mesh".to_string(), |n| n.to_string_lossy().to_string());
                        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("3mf")) {
                            // every object of a 3MF file is a mesh of its own; the unit is the one of the file
                            return match rolidium_mesh::threemf::parse(&bytes) {
                                Ok(parts) => {
                                    let many = parts.len() > 1;
                                    parts
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, p)| {
                                            let analysis = rolidium_mesh::check::analyse(&p.mesh);
                                            let name = if many && p.name.starts_with("Part ") {
                                                format!("{stem} {}", i + 1)
                                            } else if p.name.is_empty() || p.name.starts_with("Part ") {
                                                stem.clone()
                                            } else {
                                                p.name
                                            };
                                            let flat_share = (p.mesh.triangles.len() <= 300_000)
                                                .then(|| rolidium_mesh::convert::flat_share(&p.mesh, 0.02));
                                            Ok(StlLoaded {
                                                name,
                                                mesh: p.mesh,
                                                analysis,
                                                fixed_unit: true,
                                                flat_share,
                                            })
                                        })
                                        .collect()
                                }
                                Err(e) => vec![Err(format!("{shown}: {e}"))],
                            };
                        }
                        let mesh = match rolidium_mesh::stl::parse(&bytes) {
                            Ok(m) => m,
                            Err(e) => return vec![Err(format!("{shown}: {e}"))],
                        };
                        let analysis = rolidium_mesh::check::analyse(&mesh);
                        let flat_share = (mesh.triangles.len() <= 300_000)
                            .then(|| rolidium_mesh::convert::flat_share(&mesh, 0.02));
                        vec![Ok(StlLoaded {
                            name: stem,
                            mesh,
                            analysis,
                            fixed_unit: false,
                            flat_share,
                        })]
                    })
                })
                .collect();
            hs.into_iter()
                .flat_map(|h| {
                    h.join()
                        .unwrap_or_else(|_| vec![Err("the file could not be read".to_string())])
                })
                .collect()
        })),
        Work::ExportStl {
            three_mf,
            solids,
            meshes,
            path,
            params,
        } => Done::Export((|| {
            if let Some(infos) = &three_mf {
                return write_3mf(&solids, infos, &path, params);
            }
            let mut tris = 0;
            let mut all = Mesh::default();
            for (k, s) in solids.iter().enumerate() {
                // a file with holes is never written: a mesh with open edges is made again coarser, and when that does not help the export fails
                let (m, used, open) = s
                    .mesh_closed(params.deviation, params.angle_deg.to_radians())
                    .map_err(|e| e.to_string())?;
                if open > 0 {
                    return Err(crate::i18n::trf(
                        "The mesh of body {} has {} open edges even at the deviation {} mm, so no file was written (a file with holes would not print). Try a deviation of 0.02 to 0.1 mm.",
                        &[(k + 1).to_string(), open.to_string(), used.to_string()],
                    ));
                }
                let base = all.positions.len() as u32;
                all.positions.extend(&m.positions);
                all.normals.extend(&m.normals);
                all.indices.extend(m.indices.iter().map(|i| i + base));
                all.tri_face.extend(&m.tri_face);
                tris += m.triangle_count();
            }
            // the meshes of the document: their triangles as they are
            for m in &meshes {
                let base = all.positions.len() as u32;
                all.positions
                    .extend(m.positions.iter().map(|p| glam::Vec3::new(p[0], p[1], p[2])));
                all.normals
                    .extend(std::iter::repeat_n(glam::Vec3::ZERO, m.positions.len()));
                for t in &m.triangles {
                    all.indices.extend([t[0] + base, t[1] + base, t[2] + base]);
                    all.tri_face.push(0);
                }
                tris += m.triangles.len();
            }
            let mut buf = Vec::new();
            if params.ascii {
                all.write_stl_ascii(&mut buf).map_err(|e| e.to_string())?;
            } else {
                all.write_stl_binary(&mut buf).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, buf).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            Ok((path, tris))
        })()),
    }
}

/// A 3MF file: every solid is an object with its name, its colour and the colours of its faces (a mesh with holes is refused, as for an STL file).
fn write_3mf(
    solids: &[Solid],
    infos: &[ThreeMfBody],
    path: &std::path::Path,
    params: StlParams,
) -> Result<(PathBuf, usize), String> {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rgb = |c: [f32; 3]| [byte(c[0]), byte(c[1]), byte(c[2])];
    struct Made {
        name: String,
        positions: Vec<[f32; 3]>,
        triangles: Vec<[u32; 3]>,
        color: [u8; 3],
        tri_colors: Vec<Option<[u8; 3]>>,
    }
    let mut made = Vec::new();
    for (k, (s, info)) in solids.iter().zip(infos).enumerate() {
        let (m, used, open) = s
            .mesh_closed(params.deviation, params.angle_deg.to_radians())
            .map_err(|e| e.to_string())?;
        if open > 0 {
            return Err(crate::i18n::trf(
                "The mesh of body {} has {} open edges even at the deviation {} mm, so no file was written (a file with holes would not print). Try a deviation of 0.02 to 0.1 mm.",
                &[(k + 1).to_string(), open.to_string(), used.to_string()],
            ));
        }
        made.push(Made {
            name: info.name.clone(),
            positions: m.positions.iter().map(|p| [p.x, p.y, p.z]).collect(),
            triangles: m.indices.as_chunks::<3>().0.to_vec(),
            color: rgb(info.color),
            tri_colors: m
                .tri_face
                .iter()
                .map(|f| info.faces.iter().find(|(x, _)| x == f).map(|(_, c)| rgb(*c)))
                .collect(),
        });
    }
    let parts: Vec<rolidium_mesh::threemf::OutPart> = made
        .iter()
        .map(|m| rolidium_mesh::threemf::OutPart {
            name: &m.name,
            positions: &m.positions,
            triangles: &m.triangles,
            color: m.color,
            triangle_colors: if m.tri_colors.iter().any(|c| c.is_some()) {
                &m.tri_colors
            } else {
                &[]
            },
        })
        .collect();
    let bytes = rolidium_mesh::threemf::write(&parts)?;
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok((path.to_path_buf(), made.iter().map(|m| m.triangles.len()).sum()))
}

fn worker_loop(
    wrx: Arc<std::sync::Mutex<Receiver<Work>>>,
    wtx: Sender<(Done, f32, u64)>,
    ctx: eframe::egui::Context,
    gen: u64,
    current: Arc<std::sync::atomic::AtomicU64>,
) {
    let mut cache = MeshCache::default();
    loop {
        // a thread that was given up takes no more jobs: the thread after it serves the queue
        if gen != 0 && current.load(std::sync::atomic::Ordering::SeqCst) != gen {
            break;
        }
        let Ok(work) = wrx.lock().unwrap_or_else(|e| e.into_inner()).recv() else {
            break;
        };
        // a job of this thread may be given up (D177): the kernel knows the thread by the generation of the job it began
        if gen != 0 {
            rolidium_kernel::job_begin();
        }
        // the answer counts for the generation that was current when the job was taken: a thread that was waiting for a job while it was given up may still
        // take one, and that job was not given up
        let tag = if gen == 0 {
            0
        } else {
            current.load(std::sync::atomic::Ordering::SeqCst)
        };
        let t0 = std::time::Instant::now();
        let (kind, ticket) = match &work {
            Work::MeshStats { ticket, .. } => (3, *ticket),
            Work::EdgePreview { ticket, .. } => (4, *ticket),
            Work::Remesh { ticket, .. } => (6, *ticket),
            Work::SaveFile { .. }
            | Work::OpenFile { .. }
            | Work::ReadStl { .. }
            | Work::ReadStep { .. }
            | Work::ExportStep { .. } => (5, 0),
            _ => (0, 0),
        };
        let is_cmd = matches!(work, Work::Command(_));
        let is_mesh = matches!(work, Work::Meshes { .. });
        let done = match catch_unwind(AssertUnwindSafe(|| handle(work, &mut cache))) {
            Ok(d) => d,
            Err(p) => {
                let msg = format!(
                    "Internal error while computing the operation; the model was not changed ({})",
                    describe_panic(p)
                );
                log(&format!("worker panic: {msg}"));
                if matches!(kind, 5) {
                    Done::Failed(msg)
                } else if matches!(kind, 3) {
                    Done::MeshStats(ticket, Err(msg))
                } else if matches!(kind, 4) {
                    Done::EdgePreview(ticket, Err(msg))
                } else if matches!(kind, 6) {
                    Done::Remesh(ticket, Err(msg))
                } else if is_cmd {
                    Done::Command(Err(msg))
                } else if is_mesh {
                    Done::Meshes(Err(msg))
                } else {
                    Done::Export(Err(msg))
                }
            }
        };
        if wtx
            .send((done, t0.elapsed().as_secs_f32() * 1000.0, tag))
            .is_err()
        {
            break;
        }
        ctx.request_repaint();
    }
}

impl Worker {
    pub fn spawn(ctx: eframe::egui::Context) -> Self {
        let (tx, wrx) = channel::<Work>();
        let wrx = Arc::new(std::sync::Mutex::new(wrx));
        let current = Arc::new(std::sync::atomic::AtomicU64::new(1));
        let (wtx, rx) = channel::<(Done, f32, u64)>();
        // The autosave has a thread of its own: writing the file image of a big document takes a while and must never keep
        // an operation waiting.
        let (atx, arx) = channel::<Work>();
        {
            let (wtx, ctx) = (wtx.clone(), ctx.clone());
            let arx = Arc::new(std::sync::Mutex::new(arx));
            let none = Arc::new(std::sync::atomic::AtomicU64::new(0));
            std::thread::Builder::new()
                .name("rolidium-autosave".into())
                .spawn(move || worker_loop(arx, wtx, ctx, 0, none))
                .expect("cannot start autosave thread");
        }
        let (wtx2, ctx2, q2, c2) = (wtx.clone(), ctx.clone(), wrx.clone(), current.clone());
        std::thread::Builder::new()
            .name("rolidium-worker".into())
            .spawn(move || worker_loop(q2, wtx2, ctx2, 1, c2))
            .expect("cannot start worker thread");
        Worker {
            tx,
            atx,
            rx,
            gen: 1,
            wtx,
            queue: wrx,
            current,
            ctx,
            injected: Default::default(),
            late_answers: 0,
        }
    }

    /// Gives up the job that runs (D177: a cancel that the kernel did not obey within a moment): a new worker thread takes the next jobs, the old one finishes by
    /// itself and its answer is thrown away; `answer` stands for it now (a cancel). The kernel is told first (see [`rolidium_kernel::abandon_running`]).
    pub fn abandon(&mut self, answer: Done) {
        rolidium_kernel::abandon_running();
        self.gen += 1;
        let gen = self.gen;
        self.current.store(gen, std::sync::atomic::Ordering::SeqCst);
        let (wtx, ctx, q, c) = (
            self.wtx.clone(),
            self.ctx.clone(),
            self.queue.clone(),
            self.current.clone(),
        );
        std::thread::Builder::new()
            .name("rolidium-worker".into())
            .spawn(move || worker_loop(q, wtx, ctx, gen, c))
            .expect("cannot start worker thread");
        // the old thread ends after its job (it sees that it is no longer current); the new one serves the queue
        self.injected.push_back((answer, 0.0));
        log(&format!(
            "cancel: the kernel did not stop in time; the job is given up (worker generation {gen}), its result will be thrown away"
        ));
    }

    pub fn send(&self, w: Work) -> bool {
        match w {
            Work::SaveFile { autosave: true, .. } => self.atx.send(w).is_ok(),
            w => self.tx.send(w).is_ok(),
        }
    }

    pub fn poll(&mut self) -> Option<(Done, f32)> {
        if let Some(a) = self.injected.pop_front() {
            return Some(a);
        }
        loop {
            let (done, ms, gen) = self.rx.try_recv().ok()?;
            if gen == 0 || gen == self.gen {
                return Some((done, ms));
            }
            self.late_answers += 1;
            log(&format!(
                "a job that was given up after a cancel ended after {:.1} s; its result is thrown away",
                ms / 1000.0
            ));
        }
    }
}

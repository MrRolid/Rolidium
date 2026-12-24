// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Geometry kernel interface for Rolidium.
//!
//! This crate is the only place that touches Open CASCADE. Everything above it works with
//! the types defined here. Units are millimetres, `f64`.
//!
//! Reliability rules enforced here:
//! * no C++ exception crosses the FFI boundary (the bridge converts them to [`KernelError`]);
//! * every modelling operation validates its result and refuses to return an invalid body;
//! * shapes are immutable, so a failed operation can never damage its inputs.

mod blend;
mod blend_tool;
mod diameter;
mod elbow;
mod feature;
mod frustum;
pub mod journal;
mod looptool;
mod measure;
mod mesh;
pub mod meshdist;
mod occt;
mod ops;
mod rounds;
mod share;
mod sweep;
pub mod timing;

pub use blend::{largest_working_size, CHAIN_ANGLE_DEG};
pub use feature::{FeatureRim, FeatureTool};
pub use frustum::FrustumInfo;
pub use glam::{DVec3, Vec3};
pub use rounds::{BlendMap, RoundComponent, Rounding};
/// Angular deflection (rad) of the display meshes. It is only a safety limit: the density is set by the linear deflection (a fraction
/// of a pixel), so a shape that is small on the screen is not made denser than its size in pixels asks for.
pub const VIEW_ANGLE: f64 = 0.5;
/// The angle of the faces that are meshed finer than the rest because of their smallest feature (a thin wire): with 0.5 a circle of the profile
/// has 13 segments and the mesh covers 96 % of it, with this 31 and 99.3 %.
pub const THIN_ANGLE: f64 = 0.2;
/// The display mesh deviates from the exact shape by at most this fraction of a pixel.
pub const VIEW_PIXEL_FRACTION: f64 = 0.4;
/// The first display mesh after an operation is rough: its deflection is this fraction of the size of the part (about two pixels of a
/// window of 900 px); the finer mesh for the zoom is made afterwards in the background.
pub const FIRST_DISPLAY_FRACTION: f64 = 0.002;
/// At most this many triangles are made for the faces in view in one go: meshing them costs about 15 microseconds a triangle when few
/// faces are meshed at once (no parallelism), and the background work must be done in about a second and a half.
pub const FINE_TRIANGLE_BUDGET: usize = 60_000;
/// The most a pass of `view_mesh_faces` makes the mesh of a face finer (see there).
const MAX_STEP: f64 = 4.0;
/// A face is meshed so that the mesh is at most this fraction of its smallest radius of curvature from it (but not finer than `MIN_FACE_DEFLECTION`):
/// the thin wire of a thread on a big cone keeps its shape although the body is big. The deviation is then at most about 10 % of the radius.
const CAP_FRACTION: f64 = 0.1;
const MIN_FACE_DEFLECTION: f64 = 0.002;
/// The angle between neighbouring normals in the base mesh of a thin face: a wire of a few pixels has ten segments round it.
const BASE_THIN_ANGLE: f64 = 1.0;
/// A face is thin for the base mesh when its cap (a tenth of its smallest radius) is under this fraction of the base deflection: its radius is
/// then about five pixels at most. Wider wires keep the mesh made for their own radius (their shape is seen).
const BASE_THIN_RATIO: f64 = 0.3;

pub use looptool::{LoopEdge, LoopError, PlanarLoop};
pub use measure::{measure, Angle, Elem, Measurement};
pub use mesh::{EdgePolyline, Mesh, Topology};
/// A pattern with `{}` for its values, filled in (the messages that the program translates by their pattern).
pub fn fill_pattern(pattern: &str, values: &[String]) -> String {
    let mut out = String::new();
    let mut parts = pattern.split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, part) in parts.enumerate() {
        out.push_str(values.get(i).map_or("", |v| v.as_str()));
        out.push_str(part);
    }
    out
}

/// A length in millimetres with at most two decimals and no zeros at the end.
pub fn short_mm(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub use elbow::{
    ElbowGeometry, JoinAdvice, JoinKind, Meeting, ARC_DOES_NOT_FIT, AXES_DO_NOT_MEET, MITRE_DOES_NOT_FIT,
};
pub use ops::{
    BlendCombo, BlendGroup, BlendInput, ConeInfo, Contact, CylinderInfo, EdgeSpec, FaceSpec, JoinMade,
    Joined, LoftInput, LoftJoin, Profile, ProfileSegment, SectionCurve, SurfaceSpec, TangentPreview,
    HOLES_DIFFER, JOIN_GAP, LOFT_TOO_SHARP, ROUND_NEVER_ENDS, SHELL_NEVER_ENDS,
};
pub use sweep::{
    estimated_sweep_seconds, polyline_segments, HelixDef, Path, PathSeg, PathSource, SweepOptions,
    SweepResult, SweepWarning, HELIX_MAX_TURNS, SWEEP_WARN_SECONDS,
};

use cxx::SharedPtr;
use occt::ffi as native;

/// Errors from kernel operations. The `Display` text is meant to be shown to users.
/// The messages of an invalid result whose fault is known.
pub const NOTHING_LEFT: &str = "The operation would leave nothing of the body, so it was not applied";
/// A merge or a cut whose calculation gave no body at all although the body is not covered whole by the other one: a failure of the kernel, not an empty result.
pub const KERNEL_GAVE_NOTHING: &str =
    "The calculation in the kernel failed: it gave no body although the bodies do not cover each other whole, so the operation was not applied";
/// The advice put after the reason when a calculation failed on a body with faces made along a helix (`take_helix_failure`); `{}` is the reason.
pub const HELIX_ADVICE: &str = "{} A body here has faces made along a helix (a thread or a spring), where the calculation in the kernel fails easily: make the thread as the last operation, or change a size a little so that faces do not lie on each other.";

thread_local! {
    static HELIX_FAILURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a boolean of this thread failed since the last call with a body that has faces made along a helix (`Solid::has_helix_faces`); the flag is cleared.
pub fn take_helix_failure() -> bool {
    HELIX_FAILURE.with(|f| f.replace(false))
}

pub(crate) fn note_helix_failure() {
    HELIX_FAILURE.with(|f| f.set(true));
}

thread_local! {
    static SEAM_TURN: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Runs `f` with the start (the seam) of every circle of the prisms of profiles made on this thread turned by `angle` (radians) about its centre (R3-6). The
/// shape is the same. A merge or a cut of a tool lying on the round wall of a body failed for some places of its seam against the seam of the wall, and a cut of
/// a circle off the axis of a threaded tube came back as the tube whole: a pull that failed is made again so.
pub fn with_seam_turn<T>(angle: f64, f: impl FnOnce() -> T) -> T {
    struct Reset(f64);
    impl Drop for Reset {
        fn drop(&mut self) {
            SEAM_TURN.with(|s| s.set(self.0));
        }
    }
    let _reset = Reset(SEAM_TURN.with(|s| s.replace(angle)));
    f()
}

/// The turn of the seams of circles now (0: where the plane puts them; [`with_seam_turn`]).
pub fn seam_turn() -> f64 {
    SEAM_TURN.with(|s| s.get())
}
pub const NOT_CLOSED: &str = "The operation produced a body whose surface is not closed (a face is missing or does not meet its neighbour), so it was not applied";
pub const CUTS_ITSELF: &str = "The operation produced a body with a face that cuts through itself (the shape folds over itself here: a smaller distance or radius may work), so it was not applied";
pub const TURNED: &str = "The operation produced a body that is turned inside out at a face (the shape passes through itself here: a smaller distance may work), so it was not applied";

/// The first calculation gave a result that the check does not confirm, and the time for the other ways was up before they could (R4-1). Not the same as a wrong result.
pub const NOT_CHECKED_IN_TIME: &str = "The result could not be checked in time (another way of calculating it did not finish within the time limit), so it was not applied; the model is unchanged. Try again when the computer is less busy";

#[derive(Debug, thiserror::Error)]
pub enum KernelError {
    #[error("{0}")]
    Native(String),
    #[error("The face is not planar, so it cannot be pulled this way")]
    NotPlanar,
    #[error("The distance is too small to change anything")]
    ZeroDistance,
    #[error("The operation produced an invalid solid, so it was not applied")]
    InvalidResult,
    /// An invalid result whose fault is known (`Solid::validated`): nothing is left, the surface is open, a face cuts through itself, a face is turned the wrong way.
    #[error("{0}")]
    InvalidBecause(&'static str),
    #[error("The operation would split the body into several pieces, so it was not applied")]
    SplitResult,
    #[error("{0}")]
    Invalid(String),
    /// The user cancelled the operation; the model is unchanged.
    #[error("Cancelled")]
    Cancelled,
}

impl From<cxx::Exception> for KernelError {
    fn from(e: cxx::Exception) -> Self {
        let m = e.what().to_owned();
        if m.contains("cancelled") {
            KernelError::Cancelled
        } else {
            KernelError::Native(m)
        }
    }
}

pub mod par;
pub mod remote;

/// The answer kept in `slot`, worked out with `make` when it is not there yet. An answer that was worked out while the kernel refused questions (the window did not wait for a
/// long calculation, or the job was given up, R3-6b) may be wrong: it is given to the caller and not kept (rare and small, so it is left in the memory).
pub(crate) fn kept<T>(slot: &std::sync::OnceLock<T>, make: impl FnOnce() -> T) -> &T {
    if let Some(v) = slot.get() {
        return v;
    }
    let before = native::refused_calls();
    let v = make();
    if native::refused_calls() != before {
        return Box::leak(Box::new(v));
    }
    slot.get_or_init(|| v)
}

/// Only for the tests (R3-6b): the finer mesh of the face of this number is never complete, as on a sliver of a freeform face that the mesher cannot do (-1: no face).
pub static REFUSED_FACE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

/// Time (nanoseconds, summed over the threads) spent reading BREP data (native, no lock) and checking the shapes read (behind the lock of the
/// kernel): for `rolidium-cli times open`, which tells what part of opening runs one thread at a time.
pub static READ_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static CHECK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many threads Open CASCADE may use inside one operation (0: its default, one per core; 1: no parallel mode).
pub(crate) fn set_native_threads(n: usize) {
    // an error of the pool of the kernel leaves the number as it was
    let _ = native::set_threads(n.min(256) as i32);
}

/// The largest tolerance (mm) that a boolean operation may use without being asked (D134): faces that are 0.05 mm apart are taken as one, more than that is a gap that the person has to agree to fill.
pub const DEFAULT_MAX_FUZZY: f64 = 0.05;

thread_local! {
    static MAX_FUZZY: std::cell::Cell<f64> = const { std::cell::Cell::new(DEFAULT_MAX_FUZZY) };
    static USED_FUZZY: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Sets the largest tolerance that the boolean operations of this thread may use until it is dropped (0: the default of 0.05 mm).
pub struct MaxFuzzy(f64);

impl MaxFuzzy {
    pub fn set(v: f64) -> MaxFuzzy {
        let old = MAX_FUZZY.with(|c| c.get());
        MAX_FUZZY.with(|c| c.set(if v > 0.0 { v } else { DEFAULT_MAX_FUZZY }));
        MaxFuzzy(old)
    }
}

impl Drop for MaxFuzzy {
    fn drop(&mut self) {
        MAX_FUZZY.with(|c| c.set(self.0));
    }
}

pub(crate) fn max_fuzzy() -> f64 {
    MAX_FUZZY.with(|c| c.get())
}

pub(crate) fn note_fuzzy_used(v: f64) {
    USED_FUZZY.with(|c| c.set(v));
}

/// The tolerance (mm) that the last checked boolean operation of this thread used for its result: 0 when the exact operation was right, else the fuzzy value that was needed.
pub fn last_fuzzy_used() -> f64 {
    USED_FUZZY.with(|c| c.get())
}

/// A fuzzy value (mm) for the boolean operations that the calling thread makes (0 takes it away again).
pub(crate) fn set_fuzzy_value(v: f64) {
    native::set_fuzzy(v);
}

/// How the boolean operations of the calling thread glue faces that lie on each other: 0 not, 1 shift (bodies that touch), 2 full.
pub(crate) fn set_glue_mode(v: i32) {
    native::set_glue(v);
}

/// Asks the running operation (on any thread) to stop as soon as it can. The flag stays set until [`reset_cancel`].
pub fn request_cancel() {
    CANCELS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    native::set_cancel(true);
}

/// How many times a cancel was asked for: tells a cancel of the person from the time limit of the other ways of a boolean (R4-1).
static CANCELS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn cancels() -> u64 {
    CANCELS.load(std::sync::atomic::Ordering::SeqCst)
}

static PROGRESS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A long operation made of steps (a merge of many bodies) calls this after every step: the time limit of a call counts from the last step, not from the start of the call, so a call
/// that goes on step by step is not cancelled while it makes progress.
pub fn report_progress() {
    PROGRESS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// How many steps have been reported so far (the watchdog of a call compares it between two looks).
pub fn progress_count() -> u64 {
    PROGRESS.load(std::sync::atomic::Ordering::SeqCst)
}

/// How far the long operation of the kernel that runs now says it is, 0 to 1 (0 when it does not say): for the progress of a job and the estimate of the time it still needs.
pub fn progress_fraction() -> f64 {
    native::progress_fraction().max(remote::fraction())
}

/// The calling thread is the one that draws the window (R3-6b): it never waits more than a moment for a calculation that holds the lock of the kernel.
pub fn set_ui_thread() {
    native::set_ui_thread();
}

/// Clears the flag; every job calls this before it starts.
pub fn reset_cancel() {
    native::set_cancel(false);
}

/// The calling thread starts a job that may be given up (the worker of the window, the thread of a call of the MCP): see [`abandon_running`].
pub fn job_begin() {
    native::job_begin();
}

/// Gives up the job that runs now (D177): a cancel that the kernel did not obey within a moment (a calculation of Open CASCADE that does not look at the cancel flag).
/// The thread of that job finishes the native call it is in and every native call after it fails as cancelled, so its result never comes; the algorithm it runs is told to
/// stop at its next check. The jobs after it do not wait for it: they take a new lock of the native calls. The caller throws its result away.
pub fn abandon_running() {
    if let Err(e) = native::abandon_running() {
        eprintln!("abandon_running: {e}");
    }
}

/// What the calling thread spent in native calls since the last ask: (calls, ms waiting for the lock, ms running, the dearest call in ms and its name).
pub fn take_thread_stats() -> (u32, f64, f64, f64, String) {
    let worst = native::take_thread_worst().unwrap_or_default();
    let v = native::take_thread_stats().unwrap_or_default();
    let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
    (at(0) as u32, at(1), at(2), at(3), worst)
}

pub fn cancel_requested() -> bool {
    native::cancel_requested()
}

pub type Result<T> = std::result::Result<T, KernelError>;

/// Index of a face inside one [`Solid`] version. Identity across operations is carried by [`History`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceId(pub u32);

/// Index of an edge inside one [`Solid`] version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Other,
}

/// The radii of the thread of a solid round its axis (R3-4, [`Solid::thread_radii`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadRadii {
    /// A point on the axis and its direction.
    pub origin: DVec3,
    pub axis: DVec3,
    /// The radii of the crests and the roots, from the smallest (within 1e-5 mm of each other they count as one).
    pub radii: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceInfo {
    pub kind: FaceKind,
    /// Plane: outward unit normal. Cylinder/cone/torus: axis. Otherwise zero.
    pub normal: DVec3,
    /// Plane origin, or a point on the axis / the centre.
    pub origin: DVec3,
    /// Cylinder/cone reference radius, sphere radius, torus major radius.
    pub radius: f64,
    pub area: f64,
    /// Number of holes (inner wires).
    pub inner_wires: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Line,
    /// Full circle or arc.
    Circle,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeInfo {
    pub kind: EdgeKind,
    pub start: DVec3,
    pub end: DVec3,
    pub radius: f64,
    pub length: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Props {
    pub volume: f64,
    pub area: f64,
    pub min: DVec3,
    pub max: DVec3,
    pub centroid: DVec3,
}

/// The cross section of a body: see `Solid::section_inertia`.
#[derive(Debug, Clone, Copy)]
pub struct SectionInertia {
    pub area: f64,
    pub centroid: DVec3,
    pub m: [[f64; 3]; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    Fuse,
    Cut,
    Common,
}

/// Which faces of a result descend from which faces of the operands.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// `(operand, source face, result face)`; operand 0 is the first argument.
    pub links: Vec<(u8, FaceId, FaceId)>,
}

impl History {
    /// Result faces that descend from `source` of `operand`.
    pub fn successors(&self, operand: u8, source: FaceId) -> Vec<FaceId> {
        self.links
            .iter()
            .filter(|l| l.0 == operand && l.1 == source)
            .map(|l| l.2)
            .collect()
    }

    /// Joins two histories of operand 0: faces of the original that became faces of the middle
    /// solid, and those that became faces of the final solid.
    pub fn compose(&self, next: &History) -> History {
        let mut links = Vec::new();
        for l in self.links.iter().filter(|l| l.0 == 0) {
            for r in next.successors(0, l.2) {
                links.push((0, l.1, r));
            }
        }
        History { links }
    }

    /// The history of the same operation with its two operands the other way round (R3-6: a merge made again with the operands swapped).
    pub fn swapped_operands(&self) -> History {
        History {
            links: self
                .links
                .iter()
                .map(|l| (if l.0 < 2 { 1 - l.0 } else { l.0 }, l.1, l.2))
                .collect(),
        }
    }

    /// Faces of a result with `face_count` faces that descend from no face of operand 0, such
    /// as the faces a fillet creates.
    pub fn new_faces(&self, face_count: usize) -> Vec<FaceId> {
        let mut seen = vec![false; face_count];
        for l in self.links.iter().filter(|l| l.0 == 0) {
            if let Some(x) = seen.get_mut(l.2 .0 as usize) {
                *x = true;
            }
        }
        (0..face_count as u32)
            .filter(|i| !seen[*i as usize])
            .map(FaceId)
            .collect()
    }
}

/// A result of a modelling operation: the new solid and where its faces came from.
#[derive(Debug, Clone)]
pub struct OpResult {
    pub solid: Solid,
    pub history: History,
}

/// A face that nearly coincides with other faces of its solid (R3-2, [`Solid::near_faces`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearFace {
    pub face: FaceId,
    /// The faces of one group nearly coincide with each other.
    pub group: u32,
    /// How far the repair moves the face (mm): the largest distance any of its points moves.
    pub moved: f64,
}

/// A thin part of a solid between two faces that nearly coincide (R3-3, [`Solid::thin_parts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThinPart {
    pub faces: (FaceId, FaceId),
    /// The largest distance of the surfaces of the two faces over them (mm): how thick the part is at most.
    pub thickness: f64,
}

/// What [`Solid::repair_near_faces`] did.
#[derive(Debug, Clone)]
pub struct Repaired {
    /// The faces that were put on the surface of their group.
    pub faces: usize,
    /// The largest distance a face moved (mm).
    pub moved: f64,
    /// The volume of the result less the volume before (mm³).
    pub volume_change: f64,
    pub result: OpResult,
}

/// An immutable B-rep body. Cloning is cheap (shared native handle).
#[derive(Clone)]
pub struct Solid {
    shape: SharedPtr<native::Shape>,
    /// Volume is expensive on large parts and the shape is immutable, so cache it.
    volume: std::sync::Arc<std::sync::OnceLock<f64>>,
    /// The box around the shape (cached for the same reason).
    bbox: std::sync::Arc<std::sync::OnceLock<[f64; 6]>>,
    /// Edge ends and adjacency for smooth chains (built when first needed).
    chain_index: std::sync::Arc<std::sync::OnceLock<blend::ChainIndex>>,
    /// The BRep bytes of the shape for the file (an unchanged body is not written again at every autosave).
    brep: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<Vec<u8>>>>,
    /// Rounds and chamfers recognised from the geometry (built when first needed).
    blend_map: std::sync::Arc<std::sync::OnceLock<rounds::BlendMap>>,
    /// What every face is (asked for again and again by the lists, the checks, the links and the file: the area of a freeform face takes milliseconds to work out, and a body of a thousand faces was
    /// asked ten thousand times per step). One slot per face, filled when the face is first asked for.
    face_infos: std::sync::Arc<std::sync::OnceLock<Vec<std::sync::OnceLock<FaceInfo>>>>,
    /// The volume, the area, the box and the centre of mass (one integral over the whole shape).
    props: std::sync::Arc<std::sync::OnceLock<Props>>,
    /// The number of faces and of edges.
    counts: std::sync::Arc<std::sync::OnceLock<(usize, usize)>>,
    /// The solid is another one moved as a whole (`Solid::moved`): which one and how. The display of the moved solid is the display of the other one, moved (nothing is meshed again).
    moved_from: Option<std::sync::Arc<MovedFrom>>,
    /// The answers to the questions that the window asks in every frame (is a face a whole hole or pin, is a point inside, the outline of a face): asked once, then only read. On a
    /// body of many freeform faces (a thread along a helix) one answer takes a tenth of a second, and the window asked it in every frame.
    answers: std::sync::Arc<Answers>,
}

/// See `Solid::answers`.
#[derive(Default)]
struct Answers {
    cylinders: std::sync::Mutex<std::collections::HashMap<u32, Option<CylinderInfo>>>,
    inside: std::sync::Mutex<std::collections::HashMap<[u64; 3], bool>>,
    outside: std::sync::Mutex<std::collections::HashMap<[u64; 3], bool>>,
    outlines: std::sync::Mutex<std::collections::HashMap<(u32, u64), Outline>>,
    helix: std::sync::OnceLock<bool>,
}

/// The most points kept by `Answers::inside` (a point asked by the window is asked again in the next frame; the points of a calculation are not).
/// The outline of a face: its loops of points.
type Outline = Vec<Vec<Vec3>>;

const INSIDE_KEPT: usize = 4096;

/// The solid that a moved solid was made of (its identity, see `Solid::shape_id`), and the movement: a turn by `angle` about `axis` through `pivot`, then the shift `translation`.
#[derive(Debug, Clone, Copy)]
pub struct MovedFrom {
    pub source: usize,
    pub translation: DVec3,
    pub pivot: DVec3,
    pub axis: DVec3,
    pub angle: f64,
}

impl MovedFrom {
    pub fn turn(&self) -> glam::DQuat {
        if self.axis.length() > 1e-9 && self.angle.abs() > 1e-12 {
            glam::DQuat::from_axis_angle(self.axis.normalize(), self.angle)
        } else {
            glam::DQuat::IDENTITY
        }
    }
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.pivot + self.turn() * (p - self.pivot) + self.translation
    }
    pub fn vector(&self, v: DVec3) -> DVec3 {
        self.turn() * v
    }
}

impl std::fmt::Debug for Solid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Solid({} faces, {} edges)",
            self.face_count(),
            self.edge_count()
        )
    }
}

/// Whether a part of the polyline is a piece of a helix round one of the main axes through `centre` (see `Solid::has_helix_faces`): it turns at least 0.8 of half a turn
/// (a thread made in the program is cut into faces of half a turn) one way round the axis, at nearly the same distance from it (5 %), while it moves one way along the
/// axis by more than a hundredth of that distance and evenly with the turn (a tenth), in steps of at most an eighth of a turn and at least six points. A circle turns without
/// moving along, a straight sweep moves without turning, a straight edge that passes near the axis jumps.
fn winds_along_an_axis(pts: &[Vec3], centre: DVec3) -> bool {
    winding_axis(pts, centre).is_some()
}

/// The main axis (X, Y or Z through `centre`) round which a piece of the outline winds while it moves along it, as in [`winds_along_an_axis`].
fn winding_axis(pts: &[Vec3], centre: DVec3) -> Option<DVec3> {
    if pts.len() < 4 {
        return None;
    }
    let need = 0.8 * std::f64::consts::PI;
    for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
        let (u, v) = axis.any_orthonormal_pair();
        // the run that goes on: its turn, its sign, where it started along the axis, the way it moves along, the nearest and the farthest distance from the axis
        struct Run {
            turn: f64,
            sign: f64,
            h0: f64,
            way: f64,
            rmin: f64,
            rmax: f64,
            /// the turn so far and the place along the axis at every point (a helix rises evenly with the turn)
            path: Vec<(f64, f64)>,
        }
        let mut run: Option<Run> = None;
        let mut prev: Option<(f64, f64, f64)> = None; // angle, along, distance
        for p in pts {
            let d = p.as_dvec3() - centre;
            let (x, y) = (d.dot(u), d.dot(v));
            let rho = (x * x + y * y).sqrt();
            if rho < 1e-6 {
                prev = None;
                run = None;
                continue;
            }
            let (a, h) = (y.atan2(x), d.dot(axis));
            if let Some((pa, ph, pr)) = prev {
                let mut da = a - pa;
                while da > std::f64::consts::PI {
                    da -= std::f64::consts::TAU;
                }
                while da < -std::f64::consts::PI {
                    da += std::f64::consts::TAU;
                }
                let dh = h - ph;
                // a step of more than an eighth of a turn is no piece of a curve that winds (a straight edge that passes near the axis jumps by half a turn)
                if da.abs() > std::f64::consts::FRAC_PI_4 {
                    run = None;
                    prev = Some((a, h, rho));
                    continue;
                }
                let same = run.as_ref().is_some_and(|r| {
                    da.abs() > 1e-9
                        && da.signum() == r.sign
                        && (dh.abs() < 1e-9 || r.way == 0.0 || dh.signum() == r.way)
                });
                if same {
                    if let Some(r) = run.as_mut() {
                        r.turn += da.abs();
                        if r.way == 0.0 && dh.abs() >= 1e-9 {
                            r.way = dh.signum();
                        }
                        r.rmin = r.rmin.min(rho);
                        r.rmax = r.rmax.max(rho);
                        r.path.push((r.turn, h));
                    }
                } else if da.abs() > 1e-9 {
                    run = Some(Run {
                        turn: da.abs(),
                        sign: da.signum(),
                        h0: ph,
                        way: if dh.abs() < 1e-9 { 0.0 } else { dh.signum() },
                        rmin: pr.min(rho),
                        rmax: pr.max(rho),
                        path: vec![(0.0, ph), (da.abs(), h)],
                    });
                } else {
                    run = None;
                }
                if let Some(r) = &run {
                    let rise = h - r.h0;
                    if r.turn >= need
                        && r.path.len() >= 6
                        && r.rmax - r.rmin <= 0.05 * r.rmax
                        && rise.abs() > 0.01 * r.rmax
                    {
                        // evenly: no point lies off the straight line from the start to here (in the turn and the rise) by more than a tenth of the rise
                        let even = r
                            .path
                            .iter()
                            .all(|(t, hh)| (hh - (r.h0 + rise * t / r.turn)).abs() <= 0.1 * rise.abs());
                        if even {
                            return Some(axis);
                        }
                    }
                }
            }
            prev = Some((a, h, rho));
        }
    }
    None
}

fn v3(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

impl Solid {
    pub(crate) fn from_shape(shape: SharedPtr<native::Shape>) -> Self {
        Solid {
            shape,
            volume: Default::default(),
            bbox: Default::default(),
            chain_index: Default::default(),
            brep: Default::default(),
            blend_map: Default::default(),
            face_infos: Default::default(),
            props: Default::default(),
            counts: Default::default(),
            moved_from: None,
            answers: Default::default(),
        }
    }
    pub(crate) fn raw(&self) -> &native::Shape {
        &self.shape
    }

    /// Axis-aligned box between two corners.
    pub fn cuboid(min: DVec3, max: DVec3) -> Result<Solid> {
        let s = native::make_box(min.x, min.y, min.z, max.x, max.y, max.z)?;
        Solid::from_shape(s).validated()
    }

    /// Cylinder with its base circle centred at `origin`, extending `height` along `axis`.
    pub fn cylinder(radius: f64, height: f64, origin: DVec3, axis: DVec3) -> Result<Solid> {
        if axis.length() < 1e-9 {
            return Err(KernelError::Invalid("cylinder axis must not be zero".into()));
        }
        let s = native::make_cylinder(radius, height, origin.to_array(), axis.normalize().to_array())?;
        Solid::from_shape(s).validated()
    }

    pub fn face_count(&self) -> usize {
        self.counts().0
    }
    pub fn edge_count(&self) -> usize {
        self.counts().1
    }
    fn counts(&self) -> (usize, usize) {
        *self.counts.get_or_init(|| {
            (
                native::face_count(&self.shape) as usize,
                native::edge_count(&self.shape) as usize,
            )
        })
    }
    pub fn faces(&self) -> impl Iterator<Item = FaceId> {
        (0..self.face_count() as u32).map(FaceId)
    }
    pub fn edges(&self) -> impl Iterator<Item = EdgeId> {
        (0..self.edge_count() as u32).map(EdgeId)
    }

    pub fn face_info(&self, face: FaceId) -> Result<FaceInfo> {
        let slots = self.face_infos.get_or_init(|| {
            (0..self.face_count())
                .map(|_| std::sync::OnceLock::new())
                .collect()
        });
        if let Some(i) = slots.get(face.0 as usize).and_then(|s| s.get()) {
            return Ok(*i);
        }
        let i = self.face_info_now(face)?;
        if let Some(s) = slots.get(face.0 as usize) {
            let _ = s.set(i);
        }
        Ok(i)
    }

    /// What `cylinder_info` says of the face, if that is known already (no call of the kernel): a face known not to be a cylinder is no hole or pin.
    pub fn cylinder_info_known(&self, face: FaceId) -> Option<Option<CylinderInfo>> {
        let kind = self
            .face_infos
            .get()
            .and_then(|s| s.get(face.0 as usize))
            .and_then(|s| s.get())
            .map(|i| i.kind);
        if kind.is_some_and(|k| k != FaceKind::Cylinder) {
            return Some(None);
        }
        self.answers
            .cylinders
            .lock()
            .ok()
            .and_then(|m| m.get(&face.0).copied())
    }

    pub(crate) fn keep_cylinder_info(&self, face: FaceId, c: Option<CylinderInfo>) {
        if let Ok(mut m) = self.answers.cylinders.lock() {
            m.insert(face.0, c);
        }
    }

    fn face_info_now(&self, face: FaceId) -> Result<FaceInfo> {
        let i = native::face_info(&self.shape, face.0)?;
        Ok(FaceInfo {
            kind: match i.kind {
                0 => FaceKind::Plane,
                1 => FaceKind::Cylinder,
                2 => FaceKind::Cone,
                3 => FaceKind::Sphere,
                4 => FaceKind::Torus,
                _ => FaceKind::Other,
            },
            normal: DVec3::new(i.nx, i.ny, i.nz),
            origin: DVec3::new(i.ox, i.oy, i.oz),
            radius: i.radius,
            area: i.area,
            inner_wires: i.inner_wires,
        })
    }

    /// The edge that passes closest to the point (R4-2). Among edges that pass as close (they meet at the point) the one whose ends lie closer to it on average.
    pub fn nearest_edge(&self, point: DVec3) -> Result<Option<EdgeId>> {
        let d = native::edge_distances(&self.shape, point.to_array())?;
        let least = d.iter().copied().filter(|d| *d >= 0.0).fold(f64::MAX, f64::min);
        let mut best: Option<(f64, EdgeId)> = None;
        for (i, _) in d
            .iter()
            .enumerate()
            .filter(|(_, d)| **d >= 0.0 && **d <= least + 1e-3)
        {
            let e = EdgeId(i as u32);
            let at = self.edge_info(e)?;
            let mid = ((at.start + at.end) * 0.5).distance(point);
            if best.is_none_or(|b| mid < b.0) {
                best = Some((mid, e));
            }
        }
        Ok(best.map(|b| b.1))
    }

    pub fn edge_info(&self, edge: EdgeId) -> Result<EdgeInfo> {
        let i = native::edge_info(&self.shape, edge.0)?;
        Ok(EdgeInfo {
            kind: match i.kind {
                0 => EdgeKind::Line,
                1 => EdgeKind::Circle,
                _ => EdgeKind::Other,
            },
            start: DVec3::new(i.sx, i.sy, i.sz),
            end: DVec3::new(i.ex, i.ey, i.ez),
            radius: i.radius,
            length: i.length,
        })
    }

    /// Edges bounding a face.
    pub fn face_edges(&self, face: FaceId) -> Result<Vec<EdgeId>> {
        Ok(native::face_edges(&self.shape, face.0)?
            .into_iter()
            .map(EdgeId)
            .collect())
    }

    /// Boundary polylines of a face (for preview drawing), as lists of points. Worked out once for a face and a deflection (`Solid::answers`).
    pub fn face_outline(&self, face: FaceId, deflection: f64) -> Result<Vec<Vec<Vec3>>> {
        let key = (face.0, deflection.to_bits());
        if let Some(o) = self
            .answers
            .outlines
            .lock()
            .ok()
            .and_then(|m| m.get(&key).cloned())
        {
            return Ok(o);
        }
        let out = self.face_outline_now(face, deflection)?;
        if let Ok(mut m) = self.answers.outlines.lock() {
            m.insert(key, out.clone());
        }
        Ok(out)
    }

    /// Whether the solid has faces made along a helix (a thread or a spring), found from its shape (a file keeps no record of it): a piece of the outline of a freeform face
    /// that winds round an axis while it moves along it (`winds_along_an_axis`). The axes are the main axes through the middle of the box of the solid, where a thread made in
    /// the program lies, and through the axes of its round faces along a main axis (a threaded hole off the middle of a plate, R3-4). Worked out once (only when a
    /// calculation failed: it reads the outline of every freeform face).
    pub fn has_helix_faces(&self) -> bool {
        *kept(&self.answers.helix, || {
            let Some(centres) = self.axis_centres() else {
                return false;
            };
            self.faces().any(|f| {
                self.face_info(f).is_ok_and(|i| i.kind == FaceKind::Other)
                    && self.face_outline(f, 0.05).is_ok_and(|loops| {
                        loops
                            .iter()
                            .any(|l| centres.iter().any(|(_, c)| winds_along_an_axis(l, *c)))
                    })
            })
        })
    }

    /// The places round which a thread of the solid may wind (see [`Solid::has_helix_faces`]): the middle of the box for every main axis, then a point of the axis of
    /// every cylinder and cone along a main axis, each line once. None without a box.
    fn axis_centres(&self) -> Option<Vec<(DVec3, DVec3)>> {
        let (lo, hi) = self.bounding_box().ok()?;
        let centre = (lo + hi) * 0.5;
        let mut out: Vec<(DVec3, DVec3)> = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| (a, centre)).to_vec();
        for f in self.faces() {
            let Ok(i) = self.face_info(f) else { continue };
            if !matches!(i.kind, FaceKind::Cylinder | FaceKind::Cone) {
                continue;
            }
            let n = i.normal.normalize_or_zero();
            let Some(axis) = [DVec3::X, DVec3::Y, DVec3::Z]
                .into_iter()
                .find(|a| n.cross(*a).length() < 1e-9)
            else {
                continue;
            };
            let across = |p: DVec3| p - axis * p.dot(axis);
            if !out
                .iter()
                .any(|(a, c)| *a == axis && (across(*c) - across(i.origin)).length() < 1e-6)
            {
                out.push((axis, i.origin));
            }
        }
        Some(out)
    }

    /// The threads of the solid (R3-4): for every axis round which faces made along a helix wind (see [`Solid::has_helix_faces`]), the axis and the radii of the
    /// crests and the roots, that is the nearest and the farthest distance of each such face from the axis (a flat crest or root is a face of one radius, a flank
    /// reaches from the root to the crest). A face belongs to the axis (of those of [`Solid::axis_centres`] round which it winds) from which its distance varies
    /// least, so a thread whose box is not round about it (a threaded hole in a plate) gets the axis of its bore. Empty for a body without such faces. Reads the
    /// outline of every freeform face.
    pub fn thread_radii(&self) -> Vec<ThreadRadii> {
        let Some(centres) = self.axis_centres() else {
            return Vec::new();
        };
        let across = |axis: DVec3, p: DVec3| p - axis * p.dot(axis);
        let range = |axis: DVec3, c: DVec3, pts: &[DVec3]| {
            pts.iter()
                .map(|p| (across(axis, *p) - across(axis, c)).length())
                .fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(r), b.max(r)))
        };
        // the threads found: the axis, a point of it, the radii of their faces
        let mut out: Vec<ThreadRadii> = Vec::new();
        for f in self.faces() {
            if !self.face_info(f).is_ok_and(|i| i.kind == FaceKind::Other) {
                continue;
            }
            let Ok(loops) = self.face_outline(f, 0.05) else {
                continue;
            };
            let pts: Vec<DVec3> = loops.iter().flatten().map(|p| p.as_dvec3()).collect();
            let best = centres
                .iter()
                .filter(|(a, c)| loops.iter().any(|l| winding_axis(l, *c) == Some(*a)))
                .map(|(a, c)| {
                    let (lo, hi) = range(*a, *c, &pts);
                    (*a, *c, hi - lo, lo, hi)
                })
                .min_by(|x, y| x.2.total_cmp(&y.2));
            let Some((axis, c, _, lo, hi)) = best else {
                continue;
            };
            match out
                .iter_mut()
                .find(|t| t.axis == axis && (across(axis, t.origin) - across(axis, c)).length() < 1e-6)
            {
                Some(t) => t.radii.extend([lo, hi]),
                None => out.push(ThreadRadii {
                    origin: c,
                    axis,
                    radii: vec![lo, hi],
                }),
            }
        }
        for t in &mut out {
            t.radii.sort_by(f64::total_cmp);
            t.radii.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
        }
        out
    }

    /// The outline of a face if it was worked out already (no call of the kernel).
    pub fn face_outline_known(&self, face: FaceId, deflection: f64) -> Option<Vec<Vec<Vec3>>> {
        self.answers
            .outlines
            .lock()
            .ok()
            .and_then(|m| m.get(&(face.0, deflection.to_bits())).cloned())
    }

    fn face_outline_now(&self, face: FaceId, deflection: f64) -> Result<Vec<Vec<Vec3>>> {
        let mut pts = Vec::new();
        let mut offs = Vec::new();
        native::face_outline(&self.shape, face.0, deflection, &mut pts, &mut offs)?;
        let mut out = Vec::new();
        for w in offs.windows(2) {
            let (a, b) = (w[0] as usize, w[1] as usize);
            out.push(
                (a..b)
                    .map(|i| Vec3::new(pts[3 * i], pts[3 * i + 1], pts[3 * i + 2]))
                    .collect(),
            );
        }
        Ok(out)
    }

    /// The cross section of the body at `origin`, square to `normal` (a bar along the axis): the area, the centre of mass and the matrix of the second moments about the centre of mass, `m[i][j]` = the
    /// integral of `x_i x_j` over the section (so `m[2][2]` is the second moment about the y axis of a bar along x, `m[1][1]` the one about z). It is worked out from a slab of the body `thickness` thick round
    /// the plane (default 1 mm) by the exact integrals of the kernel over its faces: the cut of a cylinder stays a circle, it is not faceted. Meant for a prismatic body (the section does not change over the slab).
    pub fn section_inertia(&self, origin: DVec3, normal: DVec3, thickness: f64) -> Result<SectionInertia> {
        let v = native::section_inertia(
            &self.shape,
            [origin.x, origin.y, origin.z],
            [normal.x, normal.y, normal.z],
            thickness,
        )?;
        if v.len() != 10 || v[0] <= 0.0 {
            return Err(KernelError::Invalid("the plane does not cut the body".into()));
        }
        let (ixx, iyy, izz) = (v[4], v[5], v[6]);
        let (sxx, syy, szz) = (
            (iyy + izz - ixx) / 2.0,
            (ixx + izz - iyy) / 2.0,
            (ixx + iyy - izz) / 2.0,
        );
        let syz = sxx + (syy + szz) / 2.0 - v[7];
        let szx = syy + (sxx + szz) / 2.0 - v[8];
        let sxy = szz + (sxx + syy) / 2.0 - v[9];
        let t = thickness;
        Ok(SectionInertia {
            area: v[0] / t,
            centroid: DVec3::new(v[1], v[2], v[3]),
            m: [
                [sxx / t, sxy / t, szx / t],
                [sxy / t, syy / t, syz / t],
                [szx / t, syz / t, szz / t],
            ],
        })
    }

    pub fn props(&self) -> Result<Props> {
        if let Some(p) = self.props.get() {
            return Ok(*p);
        }
        let p = crate::remote::props(&self.shape)?;
        let p = Props {
            volume: p.volume,
            area: p.area,
            min: v3(p.min),
            max: v3(p.max),
            centroid: v3(p.centroid),
        };
        let _ = self.props.set(p);
        Ok(p)
    }
    /// Short technical summary (solids, shells, orientation, largest tolerances) for diagnostics.
    pub fn diagnostics(&self) -> Result<String> {
        Ok(native::shape_diag(&self.shape)?)
    }

    /// The identities of the faces, edges and vertices of the solid: solids that have one in common share data in the kernel
    /// and must not be worked on at the same moment.
    pub fn shared_keys(&self) -> Result<Vec<u64>> {
        Ok(native::shared_keys(&self.shape)?)
    }

    /// An identifier of the native shape: equal for clones of one solid, different for solids made by an operation.
    /// (Valid while a clone of the solid is alive, which is how the display caches use it.)
    pub fn shape_id(&self) -> usize {
        &*self.shape as *const native::Shape as usize
    }

    /// After a movement as a whole: what was known about `before` (the volume, the area, the centre, what every face is) is known about this solid too, moved.
    pub(crate) fn carry_from(&mut self, before: &Solid, from: &MovedFrom, history: &History) {
        self.moved_from = Some(std::sync::Arc::new(*from));
        if let Some(v) = before.volume.get() {
            let _ = self.volume.set(*v);
        }
        let turned = from.axis.length() > 1e-9 && from.angle.abs() > 1e-12;
        if let Some(p) = before.props.get() {
            if !turned {
                let _ = self.props.set(Props {
                    min: p.min + from.translation,
                    max: p.max + from.translation,
                    centroid: p.centroid + from.translation,
                    ..*p
                });
            }
        }
        if let (false, Some(b)) = (turned, before.bbox.get()) {
            let t = from.translation;
            let _ = self.bbox.set([
                b[0] + t.x,
                b[1] + t.y,
                b[2] + t.z,
                b[3] + t.x,
                b[4] + t.y,
                b[5] + t.z,
            ]);
        }
        // the faces keep their numbers through a movement (the history says so for every face): what each one is, moved
        let (Some(slots), n) = (before.face_infos.get(), self.face_count()) else {
            return;
        };
        if slots.len() != n || before.face_count() != n {
            return;
        }
        let mut same = vec![false; n];
        for (operand, a, b) in &history.links {
            if *operand == 0 && a.0 == b.0 && (a.0 as usize) < n {
                same[a.0 as usize] = true;
            }
        }
        if !same.iter().all(|x| *x) {
            return;
        }
        let moved: Vec<std::sync::OnceLock<FaceInfo>> = slots
            .iter()
            .map(|slot| {
                let out = std::sync::OnceLock::new();
                if let Some(i) = slot.get() {
                    let _ = out.set(FaceInfo {
                        normal: from.vector(i.normal),
                        origin: from.point(i.origin),
                        ..*i
                    });
                }
                out
            })
            .collect();
        let _ = self.face_infos.set(moved);
    }

    /// What this solid is a moved copy of, when it was made by `moved` (and the solid it was made of is the one a cache still holds).
    pub fn moved_from(&self) -> Option<&MovedFrom> {
        self.moved_from.as_deref()
    }

    /// Whether `other` is this very solid (a clone of it), not only one of the same shape: the same one is not made again.
    pub fn is_same_solid(&self, other: &Solid) -> bool {
        std::sync::Arc::ptr_eq(&self.volume, &other.volume)
    }

    /// The box around the solid (cached): the smallest and the largest corner.
    pub fn bounding_box(&self) -> Result<(DVec3, DVec3)> {
        if let Some(b) = self.bbox.get() {
            return Ok((DVec3::new(b[0], b[1], b[2]), DVec3::new(b[3], b[4], b[5])));
        }
        let v = native::bounds_of(&self.shape)?;
        let b = [v[0], v[1], v[2], v[3], v[4], v[5]];
        let _ = self.bbox.set(b);
        Ok((DVec3::new(b[0], b[1], b[2]), DVec3::new(b[3], b[4], b[5])))
    }

    /// Whether the two solids may be closer than `gap` mm: false when their boxes are further apart (a cheap test that saves the exact
    /// distance, which costs much more on parts with many faces).
    pub fn may_be_within(&self, other: &Solid, gap: f64) -> bool {
        match (self.bounding_box(), other.bounding_box()) {
            (Ok((a0, a1)), Ok((b0, b1))) => (0..3).all(|k| a0[k] <= b1[k] + gap && b0[k] <= a1[k] + gap),
            _ => true,
        }
    }

    /// The distance of two solids from their meshes (a tree of boxes, deviation 0.01 to 0.1 mm), when they are clearly apart: `Some(distance)` when it is more than the two deviations, `None`
    /// when they touch, cut each other or the meshes cannot be made (then the exact distance is the way). It takes milliseconds where the exact distance of two lofted bodies takes
    /// tens of seconds.
    pub fn quick_distance(&self, other: &Solid) -> Option<f64> {
        let mesh_of = |s: &Solid| -> Option<(meshdist::MeshTree, f64)> {
            let (lo, hi) = s.bounding_box().ok()?;
            let dev = ((hi - lo).length() * 0.001).clamp(0.01, 0.1);
            let m = s.mesh_private(dev, 0.5).ok()?;
            (!m.indices.is_empty()).then(|| (meshdist::MeshTree::new(&m), dev))
        };
        let (a, da) = mesh_of(self)?;
        let (b, db) = mesh_of(other)?;
        let tol = da + db;
        let r = a.pair(&b, f64::MAX / 4.0, tol);
        (!r.crossing && r.distance > tol).then_some(r.distance)
    }

    /// The solids are apart by more than 1e-6 mm: by the meshes when they say so clearly; a touch or a cut that the meshes see is not measured exactly (the exact distance of two touching
    /// lofted bodies takes tens of seconds); the exact distance only when the meshes cannot be made.
    pub fn is_apart(&self, other: &Solid) -> bool {
        if self.quick_distance(other).is_some() {
            return true;
        }
        if self.bounding_box().is_err() || other.bounding_box().is_err() {
            return self.distance_to(other).map(|d| d > 1e-6).unwrap_or(false);
        }
        false
    }

    /// Smallest distance to another solid in mm; 0 when they touch, overlap or one lies inside the other.
    pub fn distance_to(&self, other: &Solid) -> Result<f64> {
        crate::remote::solid_distance(&self.shape, &other.shape)
    }

    /// How two solids lie to each other, for the check of collisions: the smallest distance (0 when they touch, overlap or one lies in the other) and, when the distance is 0 and
    /// `want_shared` is set, the volume they share (0 when they only touch; `None` when the kernel could not work out the common part, which is not "they share nothing"). It works
    /// on private copies and takes no lock, so it can run for many pairs at once on many threads.
    pub fn relation(&self, other: &Solid, want_shared: bool) -> Result<(f64, Option<f64>)> {
        let v = native::pair_relation(&self.shape, &other.shape, want_shared)?;
        Ok((v[0], (v[1] >= 0.0).then_some(v[1])))
    }

    /// The volume that two solids share (0 when they only touch), without measuring the distance first; `None` when the kernel could not work out the common part. Private copies,
    /// no lock (many pairs at once on many threads).
    pub fn shared_volume(&self, other: &Solid) -> Result<Option<f64>> {
        let v = crate::remote::pair_shared(&self.shape, &other.shape)?;
        Ok((v >= 0.0).then_some(v))
    }

    /// The volume when it was worked out before (no kernel call), else `None`.
    pub fn cached_volume(&self) -> Option<f64> {
        self.volume.get().copied()
    }

    pub fn volume(&self) -> Result<f64> {
        if let Some(v) = self.volume.get() {
            return Ok(*v);
        }
        // only the volume: the full properties (area, bounding box) cost about as much again
        let v = crate::remote::volume_of(&self.shape)?;
        let _ = self.volume.set(v);
        Ok(v)
    }

    /// True if the point lies inside the solid. The answer for the same point is kept (`Solid::answers`).
    pub fn contains_point(&self, p: DVec3) -> Result<bool> {
        let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        if let Some(v) = self.answers.inside.lock().ok().and_then(|m| m.get(&key).copied()) {
            return Ok(v);
        }
        let v = native::point_in_solid(&self.shape, p.to_array())?;
        if let Ok(mut m) = self.answers.inside.lock() {
            if m.len() >= INSIDE_KEPT {
                m.clear();
            }
            m.insert(key, v);
        }
        Ok(v)
    }

    /// Whether the point lies inside, if that was asked already (no call of the kernel).
    pub fn contains_point_known(&self, p: DVec3) -> Option<bool> {
        let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        self.answers.inside.lock().ok().and_then(|m| m.get(&key).copied())
    }

    /// True if the point lies outside the solid (a point on its surface is neither inside nor outside). The answer for the same point is kept (`Solid::answers`).
    pub fn point_is_outside(&self, p: DVec3) -> bool {
        let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        if let Some(v) = self
            .answers
            .outside
            .lock()
            .ok()
            .and_then(|m| m.get(&key).copied())
        {
            return v;
        }
        // an error (a job that was given up, D178) is no answer: not outside, and not kept
        let Ok(v) = native::point_outside(&self.shape, p.to_array()) else {
            return false;
        };
        if let Ok(mut m) = self.answers.outside.lock() {
            if m.len() >= INSIDE_KEPT {
                m.clear();
            }
            m.insert(key, v);
        }
        v
    }

    /// Up to `most` corners of the solid, spread over it (the ends of its edges, as the kernel has them).
    pub fn corner_sample(&self, most: usize) -> Vec<DVec3> {
        let n = self.edge_count();
        let step = (n / most.max(1)).max(1);
        (0..n as u32)
            .step_by(step)
            .filter_map(|e| self.edge_info(EdgeId(e)).ok())
            .map(|i| i.start)
            .collect()
    }

    /// Native validity check plus "exactly one solid" check.
    /// The largest tolerance of an edge or a vertex of the solid (mm). A normal solid has 1e-7; a merge with a fuzzy value can leave larger ones, which the tests of the merges look at.
    pub fn max_tolerance(&self) -> f64 {
        native::max_tolerance(&self.shape).unwrap_or(f64::INFINITY)
    }

    /// The tolerance of every edge of the solid (mm), by the number of the edge (R3-3: where a body carries large tolerances).
    pub fn edge_tolerances(&self) -> Result<Vec<f64>> {
        Ok(native::edge_tolerances(&self.shape)?)
    }

    /// The same solid with the tolerances of its edges and vertices limited to `limit` mm, when it is still valid so (a merge with a tolerance leaves them as large as the gap it closed); None when it is not.
    pub fn with_limited_tolerance(&self, limit: f64) -> Option<Solid> {
        let shape = native::limit_tolerance(&self.shape, limit).ok()?;
        let s = Solid::from_shape(shape);
        s.is_valid().then_some(s)
    }

    pub fn is_valid(&self) -> bool {
        crate::remote::check_shape(&self.shape).unwrap_or(false)
            && native::solid_count(&self.shape).ok() == Some(1)
    }

    /// [`Self::validated`] plus: the body must enclose a positive volume (a solid that came out inside out, or empty, is
    /// refused). Used for bodies made by sweeping, lofting and revolving.
    pub(crate) fn validated_body(self) -> Result<Solid> {
        let s = self.validated()?;
        let v = s.volume()?;
        if !(v.is_finite() && v > 1e-9) {
            return Err(KernelError::Invalid(
                "The operation did not produce a closed body with a positive volume, so the model was not changed".into(),
            ));
        }
        Ok(s)
    }

    pub(crate) fn validated(self) -> Result<Solid> {
        // the checks below cannot be interrupted, so look at the cancel flag first
        if native::cancel_requested() {
            return Err(KernelError::Cancelled);
        }
        if native::solid_count(&self.shape)? > 1 {
            return Err(KernelError::SplitResult);
        }
        if !crate::remote::check_shape(&self.shape)? || native::solid_count(&self.shape)? != 1 {
            // what is wrong with it, where the check of the kernel says it
            return Err(match crate::remote::check_reason(&self.shape)? {
                1 => KernelError::InvalidBecause(NOTHING_LEFT),
                2 => KernelError::InvalidBecause(NOT_CLOSED),
                3 => KernelError::InvalidBecause(CUTS_ITSELF),
                4 => KernelError::InvalidBecause(TURNED),
                _ => KernelError::InvalidResult,
            });
        }
        Ok(self)
    }

    /// The number of edges of the mesh of this solid that only one triangle has, at the best of a few deviations (0: the surface can be meshed without gaps, which is what a file for
    /// printing and the check of the shape need). A solid can be valid for the kernel and still have a face that cannot be meshed (a wall that is almost as thick as the largest one that
    /// fits leaves a sliver of a face): that is no closed solid for anything that comes after.
    pub fn mesh_gaps(&self) -> Result<usize> {
        let (lo, hi) = self.bounding_box()?;
        let dev = ((hi - lo).length() * 0.004).max(0.01);
        let mut best = usize::MAX;
        for k in [1.0, 0.25, 2.0] {
            if native::cancel_requested() {
                return Err(KernelError::Cancelled);
            }
            let open = self.mesh(dev * k, 0.5)?.open_edges();
            best = best.min(open);
            if open == 0 {
                break;
            }
        }
        Ok(best)
    }

    /// Triangulate with the given linear (mm) and angular (rad) deflection.
    pub fn mesh(&self, linear: f64, angular: f64) -> Result<Mesh> {
        let mut m = Mesh::from_native(native::mesh_shape(&self.shape, linear, angular)?);
        m.deflection = linear;
        m.face_deflection = vec![linear; self.face_count()];
        Ok(m)
    }

    /// The same on a private copy of the shape: nothing that other threads read or mesh is touched (the check of collisions and the tests whether bodies are apart use it).
    pub fn mesh_private(&self, linear: f64, angular: f64) -> Result<Mesh> {
        let mut m = Mesh::from_native(native::mesh_shape_private(&self.shape, linear, angular)?);
        m.deflection = linear;
        m.face_deflection = vec![linear; self.face_count()];
        Ok(m)
    }

    /// The same on one thread (for the thread that calls): a mesh that has holes between faces is made again so before a coarser deviation is tried.
    pub fn mesh_serial(&self, linear: f64, angular: f64) -> Result<Mesh> {
        native::set_mesh_serial(true);
        let m = self.mesh(linear, angular);
        native::set_mesh_serial(false);
        m
    }

    /// A triangulation for a file: the mesh must be closed (no edge that only one triangle has), because a hole in an STL file is not seen until the file is printed or opened again.
    /// When the mesh at `linear` has holes it is made again with a coarser deviation (twice, four times, eight times, at most 0.5 mm), which is told with the third value.
    /// Returns the mesh, the deviation it was made with, and the number of open edges left (0 when it is closed; when no deviation gave a closed mesh the one with the fewest is returned).
    pub fn mesh_closed(&self, linear: f64, angular: f64) -> Result<(Mesh, f64, usize)> {
        let first = self.mesh(linear, angular)?;
        let open = first.open_edges();
        if open == 0 {
            return Ok((first, linear, 0));
        }
        let mut best = (first, linear, open);
        // the same deviation again with the mesher on one thread: the parallel mesher can leave a hole between two faces (it did so on some machines, at 0.01 mm), and the one that is
        // not parallel does not; only when that has holes too is the deviation made coarser
        if let Ok(m) = self.mesh_serial(linear, angular) {
            let o = m.open_edges();
            if o < best.2 {
                best = (m, linear, o);
            }
            if o == 0 {
                return Ok(best);
            }
        }
        for k in [2.0, 4.0, 8.0] {
            let dev = (linear * k).min(0.5);
            if dev <= best.1 {
                continue;
            }
            if cancel_requested() {
                return Err(KernelError::Cancelled);
            }
            let m = self.mesh(dev, angular)?;
            let o = m.open_edges();
            if o < best.2 {
                best = (m, dev, o);
            }
            if o == 0 {
                break;
            }
        }
        Ok(best)
    }

    /// Triangulation tuned for display: the chord error scales with the size of the part, and with the size of the smallest features of a face
    /// (a thread of a thin wire on a big cone is meshed for the wire, not for the cone).
    pub fn display_mesh(&self) -> Result<Mesh> {
        // only the box is needed here; the full properties (volume, area) cost much more
        let (lo, hi) = self.bounding_box()?;
        let diag = (hi - lo).length();
        let linear = (diag * FIRST_DISPLAY_FRACTION).clamp(0.005, 0.5);
        let caps = self.face_caps()?;
        if caps.iter().all(|c| *c >= linear) {
            let m = self.mesh(linear, VIEW_ANGLE)?;
            share::note_display(self, linear, VIEW_ANGLE, &m);
            return Ok(m);
        }
        // The first mesh is for the whole part in the window: a thin feature (the wire of a thread) is a few pixels wide there, so
        // it is meshed with the deflection of the part and a wide angle, not to a fraction of its own radius (that would be hundreds of thousands of
        // triangles for 40 turns); the finer mesh for what the camera comes close to is made afterwards (`view_mesh_faces`).
        let very_thin = |c: f64| c < linear * BASE_THIN_RATIO;
        let target: Vec<f64> = caps
            .iter()
            .map(|c| if very_thin(*c) { linear } else { c.min(linear) })
            .collect();
        let angles: Vec<f64> = caps
            .iter()
            .map(|c| {
                if very_thin(*c) {
                    BASE_THIN_ANGLE
                } else if *c < linear {
                    THIN_ANGLE
                } else {
                    VIEW_ANGLE
                }
            })
            .collect();
        // the shortest element of the base mesh of a thin face: at least five along its smallest circle, and not shorter than two pixels
        let thin_cap = caps
            .iter()
            .filter(|c| very_thin(**c))
            .fold(f64::MAX, |a, c| a.min(*c));
        let min_size = (2.0 * linear).min(12.5 * thin_cap);
        let (part, used) = self.mesh_in_groups(&target, &angles, min_size)?;
        let mut m = part;
        m.deflection = linear;
        m.face_asked = used.clone();
        m.face_deflection = used;
        Ok(m)
    }

    /// The deflection each face needs to stay close to its smallest feature (see `CAP_FRACTION`); large for a plane.
    fn face_caps(&self) -> Result<Vec<f64>> {
        Ok(native::face_scales(&self.shape)?
            .into_iter()
            .map(|r| (r * CAP_FRACTION).max(MIN_FACE_DEFLECTION))
            .collect())
    }

    /// Meshes the faces with their own deflections (`target`, 0 = not meshed): the faces whose deflections are within a factor of two of
    /// each other go into one call of the mesher, with the finest of them. Returns the mesh of those faces and the deflection each got.
    fn mesh_in_groups(&self, target: &[f64], angles: &[f64], thin_min_size: f64) -> Result<(Mesh, Vec<f64>)> {
        let n = target.len();
        // the key: the power of two the deflection lies under, and the angle (in thousandths)
        let key_of = |i: usize| (target[i].log2().floor() as i32, (angles[i] * 1000.0) as i32);
        let mut groups: std::collections::BTreeMap<(i32, i32), f64> = std::collections::BTreeMap::new();
        for i in (0..n).filter(|i| target[*i] > 0.0) {
            let e = groups.entry(key_of(i)).or_insert(f64::MAX);
            *e = e.min(target[i]);
        }
        let mut used = vec![0.0; n];
        let mut acc = Mesh::default();
        let whole = groups.len() == 1 && target.iter().all(|t| *t > 0.0);
        for (key, linear) in &groups {
            let mask: Vec<u8> = (0..n)
                .map(|i| (target[i] > 0.0 && key_of(i) == *key) as u8)
                .collect();
            let part = Mesh::from_native(native::mesh_shape_regions(
                &self.shape,
                *linear,
                key.1 as f64 / 1000.0,
                // the groups of the wide base angle (thin faces in the base mesh) have a shortest element
                if key.1 == (BASE_THIN_ANGLE * 1000.0) as i32 {
                    thin_min_size
                } else {
                    0.0
                },
                if whole { &[] } else { &mask },
            )?);
            for i in 0..n {
                if mask[i] == 1 {
                    used[i] = *linear;
                }
            }
            acc = if acc.positions.is_empty() {
                part
            } else {
                acc.merged_with(&part, &mask)
            };
        }
        Ok((acc, used))
    }

    /// Triangulation for a view in which one pixel is `pixel_mm` millimetres wide: the triangles and the edge polylines
    /// deviate from the exact curves by at most half a pixel, so that a circle across the whole window looks round. `previous`
    /// is a mesh of this solid made earlier (its deflection and triangle count): the number of triangles is kept under
    /// `max_triangles` by raising the deflection when the estimate from it says the cap would be passed (the number grows about
    /// with one over the deflection on curved faces).
    pub fn view_mesh(
        &self,
        pixel_mm: f64,
        max_triangles: usize,
        previous: Option<(f64, usize)>,
    ) -> Result<Mesh> {
        let (diag, mut linear) = self.view_linear(pixel_mm)?;
        let _ = diag;
        if let Some((d0, n0)) = previous {
            if d0 > 0.0 && n0 > 0 {
                let estimate = n0 as f64 * (d0 / linear).max(1.0);
                if estimate > max_triangles as f64 {
                    linear = (d0 * n0 as f64 / max_triangles as f64).max(linear);
                }
            }
        }
        let mut angle = VIEW_ANGLE;
        let mut m = self.mesh(linear, angle)?;
        // the estimate can be off: coarser again (also in the angle) while the cap is passed
        for _ in 0..3 {
            if m.triangle_count() <= max_triangles {
                break;
            }
            let ratio = (m.triangle_count() as f64 / max_triangles as f64).max(1.5);
            linear *= ratio;
            angle = (angle * ratio.sqrt()).min(0.8);
            m = self.mesh(linear, angle)?;
        }
        Ok(m)
    }

    /// The size of the part and the linear deflection for a pixel of `pixel_mm`.
    /// The deflection a mesh for a pixel of `pixel_mm` is asked for (limited at both ends); what the program compares the meshes with.
    pub fn view_deflection(&self, pixel_mm: f64) -> f64 {
        self.view_linear(pixel_mm)
            .map_or(pixel_mm * VIEW_PIXEL_FRACTION, |v| v.1)
    }

    fn view_linear(&self, pixel_mm: f64) -> Result<(f64, f64)> {
        // the cached box: this is asked for at every frame of the window (is a finer mesh due?), the exact box of a body with
        // hundreds of swept faces takes about a second
        let (lo, hi) = self.bounding_box()?;
        let diag = (hi - lo).length().max(1e-6);
        let linear =
            (pixel_mm * VIEW_PIXEL_FRACTION).clamp(1e-4_f64.max(diag * 1e-7), (diag * 0.01).max(0.005));
        Ok((diag, linear))
    }

    /// The faces marked in `fine` (one flag per face; the faces in view) are triangulated again for the pixel of `pixel_mm`
    /// millimetres; the triangles and edges of the other faces are taken from `base`, a mesh of this solid made earlier (it is made
    /// here when not given). Only the faces in view are meshed, so the time follows what is on the screen. The whole mesh stays under
    /// `max_triangles`: the deflection of the faces in view is raised when the estimate (the triangles of a face grow with one over the
    /// deflection) says that the cap would be passed.
    pub fn view_mesh_faces(
        &self,
        pixel_mm: f64,
        fine: &[bool],
        max_triangles: usize,
        base: Option<&Mesh>,
    ) -> Result<Mesh> {
        let n = self.face_count();
        let (_, mut linear) = self.view_linear(pixel_mm)?;
        let requested = linear;
        let owned;
        let base = match base {
            Some(b) => b,
            None => {
                owned = self.display_mesh()?;
                &owned
            }
        };
        let per_face = base.triangles_per_face(n);
        let defl = |i: usize| {
            base.face_deflection
                .get(i)
                .copied()
                .filter(|d| *d > 0.0)
                .unwrap_or(base.deflection)
        };
        let asked_before = |i: usize| {
            base.face_asked
                .get(i)
                .copied()
                .filter(|d| *d > 0.0)
                .unwrap_or_else(|| defl(i))
        };
        let is_fine = |i: usize| fine.get(i).copied().unwrap_or(false);
        let caps = self.face_caps()?;
        // The deflection a face is meshed with when the display asks for `linear`: not coarser than its cap (the smallest feature of the face),
        // and a pass makes a face at most `MAX_STEP` times finer than its present mesh. The number of triangles of a face grows faster than the
        // estimate below says for long curved faces (a spring), and one mesher call that is far too fine takes minutes and tens of gigabytes. The
        // caller asks again (the deflection asked for is only met when it is reached) until the zoom is met, so a deep zoom is a few quick passes.
        let target = |i: usize, linear: f64| linear.min(caps[i]).max(defl(i) / MAX_STEP);
        let want = |i: usize| requested.min(caps[i]);
        let fixed: f64 = (0..n).filter(|i| !is_fine(*i)).map(|i| per_face[i] as f64).sum();
        // How the triangles of a face in view grow when the deflection gets smaller. The edges of a face are cut into segments, which grow
        // with the square root of 1 / deflection; a plane (with the circles of its holes) and a cylinder (a strip of triangles along the
        // circle) have only that. A sphere, a torus or a free surface also need more rows: they grow with 1 / deflection.
        let faces: Vec<FaceId> = self.faces().collect();
        let exponent: Vec<f64> = (0..n)
            .map(
                |i| match faces.get(i).and_then(|f| self.face_info(*f).ok()).map(|f| f.kind) {
                    Some(FaceKind::Plane) | Some(FaceKind::Cylinder) | Some(FaceKind::Cone) => 0.5,
                    _ => 1.0,
                },
            )
            .collect();
        let estimate = |linear: f64| -> f64 {
            (0..n)
                .filter(|i| is_fine(*i))
                .map(|i| per_face[i] as f64 * (defl(i) / target(i, linear)).max(1.0).powf(exponent[i]))
                .sum()
        };
        // the faces in view get at most the budget, and the whole mesh stays under the cap (aim a little lower: the estimate is rough)
        let room = ((max_triangles as f64 - fixed).max(max_triangles as f64 * 0.2))
            .min(FINE_TRIANGLE_BUDGET as f64)
            * 0.9;
        let first_linear = linear;
        if estimate(linear) > room {
            // the smallest deflection (not finer than asked) for which the estimate fits: the estimate falls as the deflection grows
            let (mut lo, mut hi) = (linear, linear);
            while estimate(hi) > room && hi < 1.0e6 {
                hi *= 2.0;
            }
            for _ in 0..40 {
                let mid = (lo * hi).sqrt();
                if estimate(mid) > room {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            linear = hi;
        }
        let budget_hit = linear > first_linear;
        // the faces that get a finer mesh in this pass (the others are as fine as asked, or finer)
        let mut goal: Vec<f64> = (0..n)
            .map(|i| {
                if is_fine(i) && target(i, linear) < defl(i) * 0.999 {
                    target(i, linear)
                } else {
                    0.0
                }
            })
            .collect();
        if goal.iter().all(|g| *g == 0.0) {
            // nothing to do: the display is told that these faces are as fine as they can be made for this zoom
            let mut kept = base.clone();
            kept.face_asked = (0..n)
                .map(|i| {
                    if is_fine(i) {
                        want(i).max(requested.min(asked_before(i)))
                    } else {
                        asked_before(i)
                    }
                })
                .collect();
            return Ok(kept);
        }
        // the faces this pass tries to make finer. One that is not replaced in the end (the mesher failed on it or covered it in part) is as fine as it can be made for this zoom,
        // and the display is told so: it was told nothing, asked again in every frame and got the same mesh, sixty times a second without an end (R3-6b)
        let tried: Vec<bool> = goal.iter().map(|g| *g > 0.0).collect();
        let mut angle = VIEW_ANGLE;
        let base_area = base.area_per_face(n);
        let mut out = base.clone();
        for attempt in 0..4 {
            let angles: Vec<f64> = (0..n)
                .map(|i| {
                    if caps[i] < requested {
                        angle.min(THIN_ANGLE)
                    } else {
                        angle
                    }
                })
                .collect();
            let (part, used) = self.mesh_in_groups(&goal, &angles, 0.0)?;
            // A finer mesh replaces the coarse one of a face only when it is complete: the face has triangles and covers
            // (nearly) the area the coarse mesh covers. A face the mesher failed on, or only did in part, stays as it was.
            let got = part.triangles_per_face(n);
            let area = part.area_per_face(n);
            let refused = REFUSED_FACE.load(std::sync::atomic::Ordering::Relaxed);
            let accepted: Vec<u8> = (0..n)
                .map(|i| {
                    (goal[i] > 0.0 && i as i64 != refused && got[i] > 0 && area[i] >= base_area[i] * 0.97)
                        as u8
                })
                .collect();
            out = if accepted.contains(&1) {
                base.merged_with(&part, &accepted)
            } else {
                base.clone()
            };
            out.deflection = used
                .iter()
                .copied()
                .fold(0.0_f64, f64::max)
                .max(out.deflection.min(linear));
            // the deflection the faces really got (the estimate of the next pass starts from it), and the one that was asked for
            out.face_deflection = (0..n)
                .map(|i| if accepted[i] == 1 { used[i] } else { defl(i) })
                .collect();
            out.face_asked = (0..n)
                .map(|i| match accepted[i] {
                    // met the zoom, or the budget does not allow more (do not ask again); else the program asks for the next pass
                    1 if budget_hit || attempt > 0 || goal[i] <= want(i) * 1.001 => requested,
                    1 => goal[i],
                    _ if tried[i] => requested.min(asked_before(i)),
                    _ => asked_before(i),
                })
                .collect();
            if out.triangle_count() as f64 <= max_triangles as f64 * 1.25 || attempt == 3 {
                break;
            }
            // the estimate can be off: coarser again (also in the angle) while the cap is passed
            let ratio = (out.triangle_count() as f64 / max_triangles as f64).max(1.5);
            for (i, g) in goal.iter_mut().enumerate().filter(|(_, g)| **g > 0.0) {
                *g *= ratio;
                if *g >= defl(i) * 0.999 {
                    *g = 0.0; // not coarser than the mesh the face has
                }
            }
            if goal.iter().all(|g| *g == 0.0) {
                break;
            }
            angle = (angle * ratio.sqrt()).min(0.8);
        }
        // over the budget in the end: the coarse mesh stays (the faces are never dropped to fit)
        if out.triangle_count() as f64 > max_triangles as f64 * 1.25
            && base.triangle_count() <= out.triangle_count()
        {
            // the faces stay as they are, and the display is told that more is not possible (it does not ask again)
            let mut kept = base.clone();
            kept.face_asked = (0..n)
                .map(|i| if is_fine(i) { requested } else { asked_before(i) })
                .collect();
            return Ok(kept);
        }
        Ok(out)
    }

    pub fn write_step(&self) -> Result<Vec<u8>> {
        Ok(native::write_step(&self.shape)?)
    }
    /// One STEP file holding all the given solids.
    pub fn write_step_many(solids: &[Solid]) -> Result<Vec<u8>> {
        let mut w = native::new_step_writer()?;
        for s in solids {
            native::step_writer_add(w.pin_mut(), &s.shape)?;
        }
        Ok(native::step_writer_finish(w.pin_mut())?)
    }
    /// Like [`Self::write_step_many`], with the name of every solid written into the file.
    pub fn write_step_named(solids: &[(Solid, String)]) -> Result<Vec<u8>> {
        let mut w = native::new_step_writer()?;
        for (s, name) in solids {
            native::step_writer_add_named(w.pin_mut(), &s.shape, name)?;
        }
        Ok(native::step_writer_finish(w.pin_mut())?)
    }
    /// The names of the solids of a STEP file in the order of [`Self::read_step_all`] (empty text where there is none).
    pub fn read_step_names(data: &[u8]) -> Result<Vec<String>> {
        Ok(native::read_step_names(data)?)
    }
    pub fn read_step(data: &[u8]) -> Result<Solid> {
        Solid::from_shape(native::read_step(data)?).validated()
    }
    /// Reads every solid of a STEP file. Solids that are not valid are skipped and reported in the
    /// second part of the result; a file without any solid is an error.
    pub fn read_step_all(data: &[u8]) -> Result<(Vec<Solid>, Vec<String>)> {
        let shape = native::read_step(data)?;
        let n = native::solid_count(&shape)?;
        if n == 0 {
            return Err(KernelError::Invalid(
                "The STEP file contains no solid bodies (only surfaces or curves)".into(),
            ));
        }
        let (mut ok, mut skipped) = (Vec::new(), Vec::new());
        for i in 0..n {
            let one = Solid::from_shape(native::solid_at(&shape, i)?);
            if crate::remote::check_shape(&one.shape).unwrap_or(false) {
                ok.push(one);
            } else {
                skipped.push(format!("solid {} of the file is not valid", i + 1));
            }
        }
        Ok((ok, skipped))
    }

    /// Like [`Self::read_step_all`], with the name of each solid (empty where the file has none).
    #[allow(clippy::type_complexity)]
    pub fn read_step_all_named(data: &[u8]) -> Result<(Vec<(Solid, String)>, Vec<String>)> {
        let names = native::read_step_names(data).unwrap_or_default();
        let shape = native::read_step(data)?;
        let n = native::solid_count(&shape)?;
        if n == 0 {
            return Err(KernelError::Invalid(
                "The STEP file contains no solid bodies (only surfaces or curves)".into(),
            ));
        }
        let (mut ok, mut skipped) = (Vec::new(), Vec::new());
        for i in 0..n {
            let one = Solid::from_shape(native::solid_at(&shape, i)?);
            if crate::remote::check_shape(&one.shape).unwrap_or(false) {
                ok.push((one, names.get(i as usize).cloned().unwrap_or_default()));
            } else {
                skipped.push(format!("solid {} of the file is not valid", i + 1));
            }
        }
        Ok((ok, skipped))
    }

    /// Native BREP serialisation (document storage).
    pub fn write_brep(&self) -> Result<std::sync::Arc<Vec<u8>>> {
        if let Some(b) = self.brep.get() {
            return Ok(b.clone());
        }
        let b = std::sync::Arc::new(native::write_brep(&self.shape)?);
        let _ = self.brep.set(b.clone());
        Ok(b)
    }
    pub fn read_brep(data: &[u8]) -> Result<Solid> {
        use std::sync::atomic::Ordering::Relaxed;
        let t = std::time::Instant::now();
        let shape = native::read_brep(data)?;
        READ_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        let t = std::time::Instant::now();
        let r = Solid::from_shape(shape).validated();
        CHECK_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        r
    }
}

pub(crate) fn history_from(h: &[u32]) -> History {
    History {
        links: h
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| (c[0] as u8, FaceId(c[1]), FaceId(c[2])))
            .collect(),
    }
}

pub(crate) fn finish(r: native::OpResult) -> Result<OpResult> {
    let solid = Solid::from_shape(r.shape).validated()?;
    Ok(OpResult {
        solid,
        history: history_from(&r.history),
    })
}

/// Like [`finish`] without the check of the shape: for a step in the middle of an operation whose result is checked (the sharp solid after
/// the rounds were taken out; the solid that is made from it is checked). The cancel flag and the number of solids are still looked at.
pub(crate) fn finish_loose(r: native::OpResult) -> Result<OpResult> {
    if native::cancel_requested() {
        return Err(KernelError::Cancelled);
    }
    let solid = Solid::from_shape(r.shape);
    if native::solid_count(&solid.shape)? != 1 {
        return Err(KernelError::SplitResult);
    }
    Ok(OpResult {
        solid,
        history: history_from(&r.history),
    })
}

pub(crate) use native as nat;

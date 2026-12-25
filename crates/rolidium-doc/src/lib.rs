// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#![forbid(unsafe_code)]
//! Document model. The document changes only through [`Command`]s; every command is computed
//! from an immutable snapshot (so it can run on a worker thread) and committed as a whole, so a
//! failed or panicking operation leaves the document exactly as it was.

use rolidium_kernel::{BooleanOp, DVec3, FaceId, History, KernelError, Profile, ProfileSegment, Solid};

pub mod align;
mod anchor;
mod bodyfeat;
mod curves;
mod endface;
pub use anchor::{
    angles_to_base, in_steps, turned, with_angle_to_base, CurveEnd, EndFrame, PlaneKind, SketchAnchor,
};
pub use bodyfeat::{
    apply_text, shell, shell_with_details, text_tool, FaceAnchor, ShellParams, ShellSide, TextAlign,
    TextParams,
};
pub use curves::{sketch_chain, sketch_path_segments, CurveDef, CurveDoc, CurveId};
pub use endface::{end_circle, end_face_of, EndFace, EndKind};
use rolidium_sketch::{Contour, Entity, PlaneDef, Region, Segment, Sketch, SketchError};
use std::sync::Arc;

pub use rolidium_kernel::LoftJoin;
pub use rolidium_sketch;

pub mod display;
pub mod file;
mod generate;
pub mod join;
mod links;
pub mod meshbool;
pub mod meshes;
pub mod meshsolid;
pub mod progress;
mod sketchops;
pub mod threadcut;
pub use links::{
    linear_through, link_of_result, path_places, placements_of, rect_fill, sketch_line_in_space,
    sketch_mirror_plane, trial as trial_link, Axis, CircularParams, Direction2, EdgeSides, FillRule, Group,
    GroupId, LinearParams, Link, LinkId, LinkKind, MirrorParams, PathParams, PatternMode, RectFill, RectRef,
    RectTarget, MAX_PIECES,
};
pub use meshes::{MeshBody, NewMesh, RepairKind, MESH_COLOR};
pub use sketchops::{entity_dims, entity_with_dims, preview_mirror, preview_pattern, SketchPattern};

#[derive(Debug, thiserror::Error)]
pub enum DocError {
    #[error(transparent)]
    Kernel(#[from] KernelError),
    #[error(transparent)]
    Sketch(#[from] SketchError),
    #[error("The body no longer exists")]
    NoSuchBody,
    #[error("The sketch no longer exists")]
    NoSuchSketch,
    #[error("The curve no longer exists")]
    NoSuchCurve,
    #[error("That region no longer exists")]
    NoSuchRegion,
    #[error("The body this sketch was drawn on no longer exists")]
    TargetGone,
    #[error("The link no longer exists")]
    NoSuchLink,
    #[error("The group no longer exists")]
    NoSuchGroup,
    #[error("The body '{body_name}' is made by the link '{link_name}', so this edit would break the link. Adding or removing material and moving or turning the body are allowed; for any other edit remove the link first (the command 'unlink' keeps the bodies as they are), or leave the body alone")]
    Derived {
        link: LinkId,
        link_name: String,
        body: BodyId,
        body_name: String,
    },
    #[error("The path lies in the plane of the profile (or is a part of its outline). Choose a path that leaves that plane")]
    PathInProfilePlane,
    #[error("The model was changed while the operation was running, so the result was discarded")]
    Stale,
    /// D178: a shape of a sketch or a face of a body nearly lies on a face of another body (more than 0.000001 and less than 0.05 mm off); `fix` aligns it and
    /// makes the operation (one step of Undo).
    #[error("{text}")]
    NearMiss { text: String, fix: Box<Command> },
    /// D178: a cut that would take whole bodies and nothing else: refused; the window offers to delete them.
    #[error("{text}")]
    Swallowed {
        text: String,
        bodies: Vec<BodyId>,
        names: Vec<String>,
    },
    /// R3-2: an operation failed and a body it works on has faces that nearly coincide; `fix` repairs them and makes the operation again.
    #[error("{text}")]
    NearFaces { text: String, fix: Box<Command> },
    #[error("Internal error while computing the operation; the model was not changed ({0})")]
    Panic(String),
}

/// The tolerance (mm) of the repair of faces that nearly coincide when none is given (R3-2): the faces a circle drawn a hundredth of a millimetre off leaves.
pub const REPAIR_TOLERANCE: f64 = 0.02;

pub type BodyId = u64;
pub type SketchId = u64;

/// How a pull treats its direction. `Auto` adds material outwards and removes it inwards; `Add`
/// and `Cut` force one or the other whatever the sign of the distance.
/// One thing of a pull of several: a face of a body or a region of a sketch (its index in `Sketch::regions()` when the command is made).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PullItem {
    Face { body: BodyId, face: FaceId },
    Region { sketch: SketchId, region: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PullMode {
    #[default]
    Auto,
    Add,
    Cut,
    /// Always a body of its own, even where it touches another body.
    New,
}

impl PullMode {
    /// The signed distance actually used (positive: outwards / adding, negative: inwards / cutting).
    pub fn apply(self, distance: f64) -> f64 {
        match self {
            PullMode::Auto => distance,
            PullMode::Add | PullMode::New => distance.abs(),
            PullMode::Cut => -distance.abs(),
        }
    }

    /// The signed distance a region of a sketch drawn on a body is pulled by (D172). Auto keeps the sign and Cut goes into the body, as [`PullMode::apply`]; Add and New go out
    /// of the body, except when the region pulled the way it was asked runs beside the body (`beside`: its inside, a little way in from the plane, is not in the body): a tip
    /// outside the end of a tube pulled down along the tube is a rib beside it, not a boss on the end.
    pub fn apply_region(self, distance: f64, beside: impl FnOnce() -> bool) -> f64 {
        if matches!(self, PullMode::Add | PullMode::New) && distance < 0.0 && beside() {
            distance
        } else {
            self.apply(distance)
        }
    }
}

/// The smallest change of volume that counts as material that a tool of volume `tool` took from or gave to a body of volume `body` (D174). The volume of a large body is
/// measured to about 1e-14 of it: with a fixed 1e-9 mm3 the noise of a cut that only touched the body counted as a cut, and the region of the sketch was used up for nothing.
pub fn volume_noise(body: f64, tool: f64) -> f64 {
    1e-9f64.max(1e-10 * body.abs()).max(1e-7 * tool.abs())
}

/// The parts of a body that a cut divided (D174): the largest keeps the body (its id, name, colour, material, and so the links and the loads that point at it), the others are
/// new bodies of the same colour and material named after it. Returns the ids of the new bodies.
pub(crate) fn split_body(st: &mut State, pos: usize, mut parts: Vec<Solid>, next_id: u64) -> Vec<BodyId> {
    let mut sized: Vec<(f64, Solid)> = parts.drain(..).map(|p| (p.volume().unwrap_or(0.0), p)).collect();
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut it = sized.into_iter().map(|(_, p)| p);
    let Some(largest) = it.next() else {
        return Vec::new();
    };
    let (name, color, material) = {
        let b = &mut st.bodies[pos];
        b.solid = largest;
        // the rounds and chamfers cannot be followed through a body that fell apart
        b.features.clear();
        (b.name.clone(), b.color, b.material.clone())
    };
    let mut made = Vec::new();
    for (k, p) in it.enumerate() {
        let id = next_id + k as u64;
        st.body_counter += 1;
        let base = format!("{name} {}", k + 2);
        let taken = |n: &str| st.bodies.iter().any(|b| b.name == n);
        let mut nm = base.clone();
        let mut extra = 2;
        while taken(&nm) {
            nm = format!("{base}.{extra}");
            extra += 1;
        }
        st.bodies.push(Body {
            id,
            name: nm,
            solid: p,
            color,
            visible: true,
            features: Vec::new(),
            material: material.clone(),
        });
        made.push(id);
    }
    made
}

/// What [`cut_body`] did.
pub(crate) enum CutOutcome {
    /// The tool removed nothing (it only touches the body or lies apart): the body is as it was.
    Nothing,
    Cut,
    /// The body fell into parts: the new bodies of the smaller parts.
    Split(Vec<BodyId>),
    /// The body lies wholly inside the tool (D178): nothing would be left of it, so it is left as it is (the window offers to delete it).
    Swallowed,
}

thread_local! {
    /// The bodies that a cut of the command running on this thread left whole because they lay wholly inside its tool (D178, see [`CutOutcome::Swallowed`]).
    static SWALLOWED: std::cell::RefCell<Vec<BodyId>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn note_swallowed(id: BodyId) {
    SWALLOWED.with(|s| {
        let mut s = s.borrow_mut();
        if !s.contains(&id) {
            s.push(id);
        }
    });
}

/// A cut that removed nothing because every body it met lay wholly inside it (D178): refused, naming them, with the offer to delete them.
fn swallowed_refusal(st: &State) -> Result<(), DocError> {
    let ids: Vec<BodyId> = SWALLOWED.with(|s| s.borrow().clone());
    if ids.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = st
        .bodies
        .iter()
        .filter(|b| ids.contains(&b.id))
        .map(|b| b.name.clone())
        .collect();
    let quoted: Vec<String> = names.iter().map(|n| format!("'{n}'")).collect();
    Err(DocError::Swallowed {
        text: format!(
            "Nothing would be left of {}: the cut takes all of it, so the operation was not applied",
            if names.len() == 1 {
                format!("the body {}", quoted[0])
            } else {
                format!("the bodies {}", quoted.join(", "))
            }
        ),
        bodies: ids,
        names,
    })
}

/// The text of the status line for the bodies a cut left whole because they lay inside it (D178).
pub fn swallowed_text(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("'{n}'")).collect();
    if names.len() == 1 {
        format!(
            "The body {} lies wholly inside the cut and was left as it is",
            quoted[0]
        )
    } else {
        format!(
            "The bodies {} lie wholly inside the cut and were left as they are",
            quoted.join(", ")
        )
    }
}

/// How much more than its tool a cut may seem to remove before its result is taken for a failure (R3-2): the volumes of curved bodies are integrated, so a tool
/// lying wholly inside the body may seem to take a little more than it holds.
fn over_tool(body: f64, tool: f64) -> f64 {
    volume_noise(body, tool)
        .max(0.01 * tool.abs())
        .max(1e-6 * body.abs())
}

/// Whether a failed cut is worth the other ways of [`Solid::boolean_checked`]: a result the kernel made but found invalid, or no result at all although
/// the tool does not cover the body (not a cut that leaves nothing, divides the body or was cancelled).
fn cut_may_be_retried(e: &KernelError) -> bool {
    match e {
        KernelError::InvalidResult | KernelError::Native(_) => true,
        KernelError::InvalidBecause(m) => *m != rolidium_kernel::NOTHING_LEFT,
        _ => false,
    }
}

/// Cuts `tool` (of volume `tool_volume`) out of the body at `pos`. A cut that divides the body leaves its parts as separate bodies (D174); `next` is the id of the next new body.
pub(crate) fn cut_body(
    st: &mut State,
    pos: usize,
    tool: &Solid,
    tool_volume: f64,
    next: &mut u64,
) -> Result<CutOutcome, DocError> {
    let before = st.bodies[pos].solid.volume()?;
    // only for the tests: a cut of a body that has faces that nearly coincide fails as such cuts of a model of the author did (a generic body small enough for a
    // test makes the kernel leave a sliver instead of failing), "always" fails every cut (the repair does not help); the offer to repair the faces is tested with it
    let test_fail = std::env::var("ROLIDIUM_TEST_NEAR_FACES_FAIL").ok();
    if test_fail.as_deref() == Some("always")
        || (test_fail.is_some()
            && st.bodies[pos]
                .solid
                .near_faces(REPAIR_TOLERANCE)
                .is_ok_and(|n| !n.is_empty()))
    {
        return Err(KernelError::InvalidBecause(rolidium_kernel::TURNED).into());
    }
    let first = st.bodies[pos].solid.boolean(tool, BooleanOp::Cut);
    // R3-2: a cut cannot remove more than its tool holds; the kernel gave a valid body that had lost far more (a body with a thread cut by a ring lost nine tenths of
    // its volume to a tool that held half of it): such a result is a failure of the calculation, not a result
    let first = match first {
        Ok(r) if before - r.solid.volume()? > tool_volume + over_tool(before, tool_volume) => {
            Err(KernelError::InvalidResult)
        }
        r => r,
    };
    // R3-2: a tool whose wall lies on a round face of the body (a circle of the radius of a step of a bore, on its axis) can make the exact cut fail
    // ("turned inside out", "an invalid solid") although the cut is well defined: the other ways of the same cut are tried, and one is taken only when
    // two independent calculations of what it removes agree (as a merge does); else the first error stays
    let first = match first {
        Err(e) if cut_may_be_retried(&e) => {
            match st.bodies[pos].solid.boolean_checked(tool, BooleanOp::Cut) {
                Ok(r) => Ok(r),
                Err(KernelError::Cancelled) => Err(KernelError::Cancelled),
                Err(KernelError::SplitResult) => Err(KernelError::SplitResult),
                // the other ways did not end in time: that is what is said, not that the result is wrong (R4-1)
                Err(e @ KernelError::InvalidBecause(rolidium_kernel::NOT_CHECKED_IN_TIME)) => Err(e),
                Err(_) => Err(e),
            }
        }
        r => r,
    };
    match first {
        Ok(r) => {
            let after = r.solid.volume()?;
            if before - after <= volume_noise(before, tool_volume) {
                return Ok(CutOutcome::Nothing);
            }
            // R3-6: a tool that only touches the body can leave it in one piece with its faces split and the volume changed by the noise of the integral over
            // freeform faces (a ring from the flat crests of a thread outwards, now that the side of its prism is of the hand of the crests): the kernel is asked
            // whether the tool shares any volume with the body
            if threadcut::only_touches(&st.bodies[pos].solid, tool, before, after)? {
                return Ok(CutOutcome::Nothing);
            }
            if after > before + volume_noise(before, tool_volume) {
                return Err(
                    KernelError::Invalid("the pull did not change the solid as expected".into()).into(),
                );
            }
            let b = &mut st.bodies[pos];
            remap_features(&mut b.features, &r.history);
            b.solid = r.solid;
            Ok(CutOutcome::Cut)
        }
        Err(KernelError::SplitResult) => {
            let all = st.bodies[pos].solid.boolean_pieces(tool, BooleanOp::Cut)?;
            let had = all.len();
            // R3-4: the pieces of no volume (a ring on the flat crests of a thread left the tube with up to 15 of them) are dropped
            let parts = threadcut::drop_negligible(all, before);
            let left: f64 = parts.iter().filter_map(|p| p.volume().ok()).sum();
            if had > 0 && parts.is_empty() {
                // nothing but pieces of no volume: the cut takes the whole body, or the calculation lost it
                return if before > tool_volume + over_tool(before, tool_volume) {
                    Err(KernelError::InvalidResult.into())
                } else {
                    Ok(CutOutcome::Swallowed)
                };
            }
            if parts.is_empty() || before - left <= volume_noise(before, tool_volume) {
                return Ok(CutOutcome::Nothing);
            }
            // only one piece is left: whether the cut removed anything is asked of the kernel on its own (the piece differs from the body by the integral over
            // the faces of a thread, a few thousandths of a cubic millimetre)
            if parts.len() < had
                && parts.len() == 1
                && threadcut::nothing_removed(&st.bodies[pos].solid, tool, before, left)?
            {
                return Ok(CutOutcome::Nothing);
            }
            // the parts cannot have lost more than the tool holds (see above)
            if before - left > tool_volume + over_tool(before, tool_volume) {
                return Err(KernelError::InvalidResult.into());
            }
            if parts.len() == 1 {
                st.bodies[pos].solid = parts.into_iter().next().unwrap_or_else(|| unreachable!());
                st.bodies[pos].features.clear();
                return Ok(CutOutcome::Cut);
            }
            let made = split_body(st, pos, parts, *next);
            *next += made.len() as u64;
            Ok(CutOutcome::Split(made))
        }
        // the cut covers the whole body (`Solid::boolean` says so only then): the body stays as it is and the caller names it (D176, D178: a cut through several
        // bodies is made on the others)
        Err(KernelError::InvalidBecause(m)) if m == rolidium_kernel::NOTHING_LEFT => {
            Ok(CutOutcome::Swallowed)
        }
        Err(e) => Err(e.into()),
    }
}

/// Cuts `tool` out of every visible body it goes through, except `skip` (D177: a cut from a sketch is no longer limited to the body the sketch was drawn on, so a region
/// cut through two bodies one above the other takes from both). Only the bodies that were there are cut (the parts of a split are put at the end). `cut` gets every body
/// that lost material; the first of them is returned.
pub(crate) fn cut_visible_bodies(
    st: &mut State,
    tool: &Solid,
    skip: Option<BodyId>,
    next: &mut u64,
    split: &mut Vec<(BodyId, Vec<BodyId>)>,
    cut: &mut Vec<BodyId>,
) -> Result<Option<BodyId>, DocError> {
    let mut first_id = None;
    let tool_volume = tool.volume()?;
    let count = st.bodies.len();
    for i in 0..count {
        let b = &st.bodies[i];
        if !b.visible
            || Some(b.id) == skip
            || !b.solid.may_be_within(tool, 1e-6)
            || !b.solid.distance_to(tool).is_ok_and(|d| d < 1e-6)
        {
            continue;
        }
        let id = b.id;
        match cut_body(st, i, tool, tool_volume, next)? {
            CutOutcome::Nothing => continue, // only touches: nothing removed
            CutOutcome::Swallowed => {
                note_swallowed(id);
                continue;
            }
            CutOutcome::Cut => {}
            CutOutcome::Split(made) => split.push((id, made)),
        }
        log_tool(id, tool, BooleanOp::Cut);
        cut.push(id);
        first_id.get_or_insert(id);
    }
    Ok(first_id)
}

/// A tolerance in millimetres for a message: as short as it is ("0.02", "0.005").
pub fn fmt_tolerance(t: f64) -> String {
    let s = format!("{t:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The sentence of the offer to repair faces that nearly coincide after an operation failed (R3-2); `names` are the quoted names of the bodies.
pub fn near_faces_text(names: &str, apart: f64) -> String {
    format!(
        "Faces of {names} nearly coincide (up to {apart:.4} mm off each other), which made the operation fail: 'Repair faces' puts them on one surface and makes the operation again"
    )
}

/// The sentence of a thin part a step left along faces that nearly coincide (R3-3); `names` are the quoted names of the bodies, `repair` says that the step made
/// after a repair of the faces leaves none (the window offers it).
pub fn thin_text(names: &str, thickness: f64, repair: bool) -> String {
    if repair {
        format!(
            "The operation left a part {thickness:.4} mm thin in {names}, between faces that nearly coincide; with the faces repaired first it leaves none"
        )
    } else {
        format!(
            "The operation left a part {thickness:.4} mm thin in {names}, between faces that nearly coincide"
        )
    }
}

/// The bodies of `state` that a step changed or made (from `base`) and that have a thin part along faces that nearly coincide which they did not have before
/// (R3-3): their names and how thick the thinnest such part is at most.
fn new_thin_parts(base: &State, state: &State) -> Vec<(String, f64)> {
    let mut found = Vec::new();
    for b in &state.bodies {
        let old = base.bodies.iter().find(|o| o.id == b.id);
        if old.is_some_and(|o| o.solid.is_same_solid(&b.solid)) || b.solid.face_count() > 3000 {
            continue;
        }
        let Ok(thin) = b.solid.thin_parts(REPAIR_TOLERANCE) else {
            continue;
        };
        if thin.is_empty() {
            continue;
        }
        // a thin part the body had before the step is not the step's
        if old.is_some_and(|o| {
            o.solid
                .thin_parts(REPAIR_TOLERANCE)
                .is_ok_and(|t| t.len() >= thin.len())
        }) {
            continue;
        }
        found.push((
            b.name.clone(),
            thin.iter().map(|t| t.thickness).fold(0.0, f64::max),
        ));
    }
    found
}

/// The sentence of a repair of the faces of a body (R3-2).
pub fn repair_text(name: &str, faces: usize, moved: f64, volume_change: f64) -> String {
    format!(
        "The faces of '{name}' were repaired: {faces} put on the surface they nearly lay on (moved by at most {moved:.4} mm), the volume changed by {volume_change:.3} mm3"
    )
}

/// The text of the status line for a cut that divided a body into `parts` parts.
pub fn split_text(name: &str, parts: usize) -> String {
    format!("The cut divided {name} into {parts} separate bodies")
}

/// Whether a region of a sketch drawn on a body, pulled into the body (against the normal of the sketch), runs beside it (D172): more than 1 % of its area lies, a little way in
/// from the plane, outside the body. The middles of its largest triangles are tried.
pub fn region_runs_beside(st: &State, sd: &SketchDoc, reg: &Region) -> bool {
    let Some(body) = sd.target.and_then(|t| st.bodies.iter().find(|b| b.id == t)) else {
        return false;
    };
    let mut tris: Vec<(f64, rolidium_sketch::DVec2)> = reg
        .triangulate(0.5)
        .into_iter()
        .map(|t| {
            (
                ((t[1] - t[0]).perp_dot(t[2] - t[0])).abs() / 2.0,
                (t[0] + t[1] + t[2]) / 3.0,
            )
        })
        .collect();
    let total: f64 = tris.iter().map(|t| t.0).sum();
    if total <= 0.0 {
        return false;
    }
    tris.sort_by(|a, b| b.0.total_cmp(&a.0));
    tris.truncate(64);
    let depth = 0.01;
    let outside: f64 = tris
        .iter()
        .filter(|(_, c)| {
            body.solid
                .point_is_outside(sd.plane.to_3d(*c) - sd.plane.normal * depth)
        })
        .map(|t| t.0)
        .sum();
    outside > 0.01 * total
}

/// Whether the volume of a region pulled by `distance` reaches into a body (D174): the middles of its largest triangles are tried a little way from the plane, halfway
/// and near the end. Into the body the sketch is drawn on, or, for a sketch on a plane, into any body. For the colour of the preview; the pull itself measures the volume.
pub fn region_pull_enters(st: &State, sd: &SketchDoc, reg: &Region, distance: f64) -> bool {
    let mut tris: Vec<(f64, rolidium_sketch::DVec2)> = reg
        .triangulate(0.5)
        .into_iter()
        .map(|t| {
            (
                ((t[1] - t[0]).perp_dot(t[2] - t[0])).abs() / 2.0,
                (t[0] + t[1] + t[2]) / 3.0,
            )
        })
        .collect();
    tris.sort_by(|a, b| b.0.total_cmp(&a.0));
    tris.truncate(24);
    let len = distance.abs();
    let mut depths = vec![len.min(0.01)];
    if len > 0.05 {
        depths.extend([len / 2.0, len - 0.01]);
    }
    let dir = sd.plane.normal * distance.signum();
    let bodies: Vec<&Body> = match sd.target {
        Some(t) => st.bodies.iter().filter(|b| b.id == t).collect(),
        None => st.bodies.iter().filter(|b| b.visible).collect(),
    };
    bodies.iter().any(|b| {
        tris.iter().any(|(_, c)| {
            depths
                .iter()
                .any(|dp| !b.solid.point_is_outside(sd.plane.to_3d(*c) + dir * *dp))
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendKind {
    Round,
    Chamfer,
}

/// A round or chamfer made by one command. Its faces are followed through the kernel history of
/// every later operation, so the feature can be recognised and edited again.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub kind: BlendKind,
    pub size: f64,
    pub faces: Vec<FaceId>,
    /// Chamfer angle in degrees (45: symmetric) and which face the distance is measured on.
    pub angle: f64,
    pub flip: bool,
}

#[derive(Debug, Clone)]
pub struct Body {
    pub id: BodyId,
    pub name: String,
    pub solid: Solid,
    pub color: [f32; 3],
    pub visible: bool,
    pub features: Vec<Feature>,
    /// `None`: the default material (steel) was never changed; such a body is saved exactly as before.
    pub material: Option<Material>,
}

/// A copy for [`Command::AddCopies`]: what is copied (taken from a document, possibly another one), the colours of its single faces, and where the copy goes (the same movement as [`Command::Move`];
/// nothing moves with a zero `translation` and a zero `angle`).
#[derive(Debug, Clone)]
pub struct BodyCopy {
    pub what: Copied,
    pub face_colors: Vec<(FaceAnchor, [f32; 3])>,
    pub translation: DVec3,
    pub pivot: DVec3,
    pub axis: DVec3,
    pub angle: f64,
}

#[derive(Debug, Clone)]
pub enum Copied {
    Body(Box<Body>),
    Mesh(MeshBody),
}

impl BodyCopy {
    /// A copy that stays where the original is.
    pub fn in_place(what: Copied, face_colors: Vec<(FaceAnchor, [f32; 3])>) -> Self {
        BodyCopy {
            what,
            face_colors,
            translation: DVec3::ZERO,
            pivot: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
        }
    }
}

/// The name of a copy of `name`: the name with the first free number in brackets, "Tube (2)", "Tube (3)" (a name that already ends with a number in brackets counts on from its base).
pub fn copy_name(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let base = match name.rfind(" (") {
        Some(i) if name.ends_with(')') && name[i + 2..name.len() - 1].parse::<u32>().is_ok() => &name[..i],
        _ => name,
    };
    let mut n = 2;
    loop {
        let candidate = format!("{base} ({n})");
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// What a body is made of (for its mass).
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Name of a preset ("steel", "PLA", …) or "custom".
    pub name: String,
    /// g/cm³.
    pub density: f64,
}

/// The presets of the Mass row (g/cm³); the first is the default.
pub const MATERIALS: [(&str, f64); 7] = [
    ("steel", 7.85),
    ("aluminium", 2.70),
    ("brass", 8.5),
    ("copper", 8.96),
    ("PLA", 1.24),
    ("PETG", 1.27),
    ("ABS", 1.04),
];

impl Material {
    /// A material of the common list (the one of the strength analysis, with the names of the old presets as well), its density in g/cm³.
    pub fn named(name: &str) -> Option<Material> {
        rolidium_materials::by_any_name(name).map(|m| Material {
            density: (m.density_g_cm3() * 1000.0).round() / 1000.0,
            name: m.name,
        })
    }

    pub fn preset(i: usize) -> Material {
        Material {
            name: MATERIALS[i].0.into(),
            density: MATERIALS[i].1,
        }
    }
}

impl Body {
    /// The material, the default one when none was chosen.
    pub fn material_or_default(&self) -> Material {
        self.material.clone().unwrap_or_else(|| Material::preset(0))
    }

    /// Mass in grams (volume in mm³, density in g/cm³).
    pub fn mass_g(&self) -> Option<f64> {
        Some(self.solid.volume().ok()? / 1000.0 * self.material_or_default().density)
    }
}

#[derive(Debug, Clone)]
pub struct SketchDoc {
    pub id: SketchId,
    pub name: String,
    pub plane: PlaneDef,
    /// Body whose face the sketch was drawn on (`None`: base plane, pulling creates a new body).
    pub target: Option<BodyId>,
    pub sketch: Sketch,
    pub visible: bool,
    /// Made by Fill: the region fills a hole or opening, so pulling it adds material in either direction.
    pub fill: bool,
    /// The end of a curve the sketch is laid on: the sketch moves with it when the curve changes.
    pub anchor: Option<SketchAnchor>,
}

/// Everything the document contains at one moment. Snapshots are cheap (`Arc`).
#[derive(Debug, Clone, Default)]
pub struct State {
    pub bodies: Vec<Body>,
    /// Faces that have a colour of their own (the colour of the body is kept for the others): the face is found again by its anchor after the body was edited, and a face that
    /// is not found takes the colour of the body.
    pub face_colors: Vec<(BodyId, FaceAnchor, [f32; 3])>,
    /// Triangle meshes (STL), numbered like the bodies; a group may hold them.
    pub meshes: Vec<MeshBody>,
    pub sketches: Vec<SketchDoc>,
    pub curves: Vec<CurveDoc>,
    /// Links (patterns, mirrors) and groups of bodies.
    pub links: Vec<Link>,
    pub groups: Vec<Group>,
    /// Numbering of new bodies, sketches and curves, each with its own series.
    pub body_counter: u32,
    pub sketch_counter: u32,
    pub curve_counter: u32,
    pub link_counter: u32,
    pub group_counter: u32,
    /// The material of the whole document (the bodies that are made get it; `None`: steel).
    pub material: Option<Material>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombineOp {
    Merge,
    Cut,
    Intersect,
}

/// A profile of a loft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoftRef {
    Region {
        sketch: SketchId,
        region: usize,
    },
    Face {
        body: BodyId,
        face: FaceId,
    },
    /// A closed flat loop of one edge of a body.
    EdgeLoop {
        body: BodyId,
        edge: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoftMode {
    NewBody,
    Add,
    Cut,
}

/// A body or a sketch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemId {
    Body(BodyId),
    Sketch(SketchId),
    Curve(CurveId),
    Link(LinkId),
    Group(GroupId),
}

/// The path of a sweep.
#[derive(Debug, Clone, PartialEq)]
pub enum SweepPath {
    Curve(CurveId),
    /// Shapes of a sketch (lines and arcs that continue each other).
    Sketch {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
    },
    /// Edges of a body that form one chain.
    Edges {
        body: BodyId,
        edges: Vec<u32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepMode {
    /// Adds to the body the profile lies on, else makes a new body.
    Auto,
    NewBody,
    Add,
    Cut,
}

#[derive(Debug, Clone)]
pub enum SketchTarget {
    Existing(SketchId),
    New {
        plane: PlaneDef,
        body: Option<BodyId>,
    },
    /// A new sketch laid on the end of a curve (its plane is the one `anchor` gives there).
    Anchored {
        anchor: SketchAnchor,
    },
}

#[derive(Debug, Clone)]
pub enum Command {
    /// D178: the circles and arcs of a sketch (all, or the given shapes) moved onto the round faces of the visible bodies they nearly lie on (less than 0.05 mm off: the
    /// centre onto the axis, the radius to the radius of a face of that axis) and its plane onto a flat face less than 0.05 mm off; then, when given, a command made
    /// with the sketch. One step of Undo.
    AlignSketch {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
        /// The bodies to align to (empty: every visible body). The fix of a refused operation aligns to the bodies it found nearly touched (a body made from
        /// a shape drawn off the axis has its own axis there, which is not the one meant).
        bodies: Vec<BodyId>,
        then: Option<Box<Command>>,
    },
    /// D178: a body moved and its round faces resized onto the round faces of `target` that they nearly lie on; then, when given, a command. One step of Undo.
    AlignBody {
        body: BodyId,
        target: BodyId,
        then: Option<Box<Command>>,
    },
    /// D178: the bodies that a cut took whole (they lay inside its tool and were left as they were), deleted after it: Undo takes back the cut and the delete together.
    DeleteSwallowed {
        bodies: Vec<BodyId>,
        /// One step of Undo with the cut before it (false: the cut was refused, the delete is a step of its own).
        join_undo: bool,
    },
    /// R3-2: the faces of the bodies that nearly coincide (faces of the same kind, plane, cylinder, cone or sphere, whose surfaces are at most `tolerance` mm apart:
    /// a wall made of pieces of two cylinders whose axes are 0.01 mm apart) put on one surface each; then, when given, a command made with the repaired bodies (the
    /// offer after an operation that failed on such faces). One step of Undo. A body with nothing to repair is left as it is.
    RepairFaces {
        bodies: Vec<BodyId>,
        tolerance: f64,
        then: Option<Box<Command>>,
    },
    /// R3-3: `command` made on the state before the last step of Undo, instead of that step (the offer after a cut that left a thin part: the faces repaired
    /// and the cut made again). `revision` is that of the document right after the step it replaces; anything done since then refuses it.
    ReplaceLast {
        revision: u64,
        command: Box<Command>,
    },
    AddBox {
        name: String,
        min: DVec3,
        max: DVec3,
    },
    /// Repeats a hole or a pin of a body: the round faces (a counterbore, a countersink belong to the hole) are read into a hidden tool body, and a pattern
    /// or a mirror cuts the tool out of the body at every place (a hole) or fuses it into the body (a pin). One step of Undo; it stays a link.
    AddFeatureLink {
        body: BodyId,
        face: FaceId,
        kind: LinkKind,
        name: String,
        /// Into the corners (or a grid) of this flat rectangular face of the same body: the `kind` is then not used, the pattern is made from the
        /// place of the feature and the face (`rect_fill`).
        rect: Option<(RectTarget, RectFill)>,
    },
    /// Moves a hole or a pin of a body by `delta` (the round face names it): the hole is filled and cut out again at the new place.
    MoveFeature {
        body: BodyId,
        face: FaceId,
        delta: DVec3,
    },
    /// Changes what a pattern into the corners (or a grid) of a rectangle keeps: corners or a grid, the distances of the pieces to the nearest edges.
    EditLinkFill {
        link: LinkId,
        fill: RectFill,
        /// The distances to the nearest edges (along the two sides of the rectangle), `None`: as they were.
        near: Option<(f64, f64)>,
    },
    PullFace {
        body: BodyId,
        face: FaceId,
        distance: f64,
        mode: PullMode,
    },
    /// Pulls several faces and sketch regions at once, each by its own distance (the way "Up to" goes): one command, one step of Undo; when one cannot be pulled the
    /// refusal says which and why, and nothing changes.
    PullEach {
        items: Vec<(PullItem, f64)>,
        mode: PullMode,
    },
    /// Pulls several faces and sketch regions at once by the same distance: one command, one step of Undo, and nothing changes when one of them cannot be pulled.
    PullMany {
        items: Vec<PullItem>,
        distance: f64,
        mode: PullMode,
    },
    /// Fill: the closed planar loop of edges of a body (a hole, the inner circle of a pipe) becomes a sketch with a region on the
    /// loop's plane, from the exact geometry of the edges. Pull the region to close the hole or to make a plug.
    FillLoop {
        body: BodyId,
        edges: Vec<u32>,
    },
    /// Fill for a 3D line (a closed flat polyline): a sketch with a region on its plane.
    FillCurve {
        curve: CurveId,
    },
    /// Join ends: connects the free ends of the lines and arcs of a sketch (`entities`, empty: all of them) that are closer than
    /// `max_gap` mm, from the closest pairs; gaps below 0.01 mm are welded, larger ones get a line.
    JoinEnds {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
        max_gap: f64,
    },
    /// The same for 3D lines (`curves`, empty: all made of straight pieces): two lines whose ends meet become one line.
    JoinCurves {
        curves: Vec<CurveId>,
        max_gap: f64,
    },
    AddEntity {
        target: SketchTarget,
        entity: Entity,
    },
    /// Several shapes drawn at once (the copies of a circle made by the right button): one step of Undo.
    AddEntities {
        target: SketchTarget,
        entities: Vec<Entity>,
    },
    /// The pieces (arcs) of one smooth curve drawn at once: a body made from its region takes them as one curve, so its wall is one face (D160). They are ONE
    /// shape of the sketch (D168).
    AddSmooth {
        target: SketchTarget,
        entities: Vec<Entity>,
    },
    /// Shapes put into a sketch at once (a paste, a duplicate, a copy of a whole sketch, an offset outline): each keeps its smooth pieces and is one shape
    /// (D168). One step of Undo; the new pieces are in `Computed::created_entities`.
    AddShapes {
        target: SketchTarget,
        shapes: Vec<rolidium_sketch::ShapeCopy>,
    },
    /// Moves and turns shapes of a sketch (whole shapes: a piece takes its shape along): every point `p` goes to `pivot + R(angle) (p - pivot) + delta`
    /// (sketch coordinates, radians). The regions of the sketch are found again; bodies already made from the sketch stay as they are. One step of Undo.
    TransformEntities {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
        delta: rolidium_sketch::DVec2,
        angle: f64,
        pivot: rolidium_sketch::DVec2,
    },
    /// Pull a closed region of a sketch. `region` is the index in `Sketch::regions()`.
    PullRegion {
        sketch: SketchId,
        region: usize,
        distance: f64,
        mode: PullMode,
    },
    /// Round (`chamfer == false`) or chamfer edges of a body; `edges` are indices in the current solid.
    FilletEdges {
        body: BodyId,
        edges: Vec<u32>,
        size: f64,
        chamfer: bool,
    },
    /// Rounds the edges with `size`, or, where that does not fit (the edges are close, a neighbouring face is in the way), with the largest radius that does: every edge
    /// gets `size` or the most that goes through without running into the rounds of its neighbours. The notice says how many got less.
    FilletEdgesFit {
        body: BodyId,
        edges: Vec<u32>,
        size: f64,
    },
    /// The colour of a body.
    SetBodyColor {
        body: BodyId,
        color: [f32; 3],
    },
    /// The colour of one face of a body (`None`: it has the colour of the body again).
    SetFaceColor {
        body: BodyId,
        face: FaceId,
        color: Option<[f32; 3]>,
    },
    /// Change the size of an existing round or chamfer; `face` is any face of it. Size 0 removes it.
    EditBlend {
        body: BodyId,
        face: FaceId,
        size: f64,
        /// All rounds of the same size that touch it follow (otherwise only the one the face belongs to).
        chain: bool,
    },
    /// Chamfer with a distance and an angle (the second distance is distance * tan(angle)).
    ChamferAngled {
        body: BodyId,
        edges: Vec<u32>,
        distance: f64,
        angle_deg: f64,
        flip: bool,
    },
    /// Change the distance, angle and side of an existing chamfer (any face of it); distance 0 removes it.
    EditChamfer {
        body: BodyId,
        face: FaceId,
        distance: f64,
        angle_deg: f64,
        flip: bool,
        chain: bool,
    },
    /// Combine bodies: the target with the others (merge, cut, intersect).
    Combine {
        target: BodyId,
        tools: Vec<BodyId>,
        op: CombineOp,
        keep_tools: bool,
        /// A merge keeps the colour of each source body as the colour of the faces that come from it (when it differs from the colour of the target).
        source_colors: bool,
        /// The largest gap or overlap (mm) that a merge may fill by a tolerance; 0: the tolerance that is used without asking, 0.05 mm. A merge that would need more is refused with the size of the gap (D134).
        tolerance: f64,
    },
    /// Rebuild a complete hole or pin with a new diameter.
    SetCylinderDiameter {
        body: BodyId,
        face: FaceId,
        diameter: f64,
    },
    /// Change the diameter of an end of a cone, frustum or cylinder (the solid is made again; the other end keeps its diameter, or with
    /// `keep_angle` the angle of the cone stays).
    SetCapDiameter {
        body: BodyId,
        face: FaceId,
        diameter: f64,
        keep_angle: bool,
    },
    /// Replace the geometry of a sketch shape (dimension edit).
    ReplaceEntity {
        sketch: SketchId,
        entity: rolidium_sketch::EntityId,
        new: Entity,
    },
    DeleteEntity {
        sketch: SketchId,
        entity: rolidium_sketch::EntityId,
    },
    /// Trim: the piece of the shape under `at` between the nearest crossings (see `rolidium_sketch::trim`) is removed; a rectangle becomes its sides.
    TrimEntity {
        sketch: SketchId,
        entity: rolidium_sketch::EntityId,
        at: rolidium_sketch::DVec2,
        /// More curves in the plane of the sketch that cut (the outline of the bodies, shapes of other sketches of the plane: D171); the ones that cut at the ends
        /// of the removed piece stay in the sketch as pieces of the outline, so what is left closes regions with them.
        cutters: Vec<Entity>,
    },
    /// Deletes several shapes of one sketch at once (one step of Undo).
    DeleteEntities {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
    },
    /// The colour of several bodies in one step (the right button on one of the marked bodies, a list in a tool of the MCP).
    SetBodiesColor {
        bodies: Vec<BodyId>,
        color: [f32; 3],
    },
    /// Shows or hides several bodies in one step.
    SetBodiesVisible {
        bodies: Vec<BodyId>,
        visible: bool,
    },
    /// Sets the material of a body (`None`: back to the default of the document).
    SetMaterial {
        body: BodyId,
        material: Option<Material>,
    },
    /// Sets the material of several bodies in one step (one step of Undo).
    SetBodiesMaterial {
        bodies: Vec<BodyId>,
        material: Option<Material>,
    },
    /// Sets the material of the whole document, in one step: every body gets it, and so does every body that is made later (`None`: back to steel, and the bodies
    /// are as they were made: the ones with no material of their own of the document become steel again).
    SetDocumentMaterial {
        material: Option<Material>,
    },
    DeleteBody {
        body: BodyId,
    },
    /// Adds triangle meshes (an import of STL files) as bodies of their own kind.
    AddMeshes {
        meshes: Vec<NewMesh>,
    },
    /// Moves a planar wall of a mesh along its normal (the walls next to it stretch). `wall` is a region of the mesh as it is now.
    MeshPull {
        body: BodyId,
        wall: Arc<rolidium_mesh::regions::Plane>,
        distance: f64,
        /// The walls next to it need not be square to it: they slant (the mesh must not cut through itself).
        tilt: bool,
    },
    /// Sets the diameter of a round hole or pin of a mesh.
    MeshHole {
        body: BodyId,
        hole: Arc<rolidium_mesh::regions::Cylinder>,
        diameter: f64,
    },
    /// Makes a solid (a B-rep body) of a mesh: flat faces within `tolerance`; with `round` the values near a multiple of 0.01 mm are rounded; with `keep` the mesh stays,
    /// hidden, else it is replaced by the solid.
    ConvertMesh {
        body: BodyId,
        tolerance: f64,
        round: bool,
        keep: bool,
    },
    /// Scales a mesh about `centre` by different factors in x, y and z.
    /// Fewer triangles for a mesh (one step of Undo): the target is a share of the triangles or their number; with `keep_features` the sharp edges and the rims of
    /// holes stay where they are.
    MeshSimplify {
        body: BodyId,
        target: meshes::SimplifyTarget,
        keep_features: bool,
    },
    /// Stretch a mesh or a solid across a plane: the part on the side of the normal moves by `distance` along it and the gap is filled with the cross-section.
    StretchInPlane {
        body: BodyId,
        point: DVec3,
        normal: DVec3,
        distance: f64,
    },
    MeshScale {
        body: BodyId,
        centre: DVec3,
        factors: DVec3,
    },
    /// Repairs a mesh: merges the vertices that lie on each other and/or turns the triangles to agree on the outside.
    MeshRepair {
        body: BodyId,
        kind: RepairKind,
    },
    /// `count` pieces of a mesh in a row (the mesh and `count - 1` copies, each `step` further), copies as new meshes.
    /// Text raised from a flat wall of a mesh or engraved into it (Manifold); the plane and the letters are in `params`, whose `target` is the mesh.
    MeshText {
        body: BodyId,
        params: TextParams,
    },
    MeshPattern {
        body: BodyId,
        count: u32,
        step: DVec3,
    },
    /// Delete the shapes that border only this region (shapes shared with another region stay).
    DeleteRegionShapes {
        sketch: SketchId,
        region: usize,
    },
    DeleteSketch {
        sketch: SketchId,
    },
    /// The sketches `from` that lie in the plane of the sketch `into` (with either normal) become part of it, each shape as it was (its groups and smooth pieces),
    /// at the same place in space; they are deleted (D171). `into` takes the body of the first of them that has one when it has none. One step of Undo.
    JoinSketches {
        into: SketchId,
        from: Vec<SketchId>,
    },
    /// A curve (3D line or helix) as an object of the document.
    AddCurve {
        def: CurveDef,
    },
    /// A helix made on a cylindrical or conical face: `limit_height` is the height of the face; the curve keeps it as its limit.
    AddCurveOnFace {
        def: CurveDef,
        limit_height: f64,
    },
    /// A new definition of a curve (the helix of a spring with another pitch, a polyline with other points); what was made along it follows.
    EditCurve {
        curve: CurveId,
        def: CurveDef,
    },
    /// Move a sketch in space (its plane and with it all its shapes) by `translation`; what was made from it follows.
    MoveSketch {
        sketch: SketchId,
        translation: DVec3,
    },
    DeleteCurve {
        curve: CurveId,
    },
    /// Rotate about the axis through `pivot` by `angle` (radians), then translate.
    MoveCurves {
        curves: Vec<CurveId>,
        translation: DVec3,
        pivot: DVec3,
        axis: DVec3,
        angle: f64,
    },
    /// Sweep a flat profile along a path.
    Sweep {
        profile: LoftRef,
        path: SweepPath,
        mode: SweepMode,
        rounded: bool,
    },
    SetVisible {
        target: ItemId,
        visible: bool,
    },
    Rename {
        target: ItemId,
        name: String,
    },
    /// Rotate about the axis through `pivot` by `angle` (radians), then translate. With `copy`, new
    /// bodies are made and the originals stay.
    Move {
        bodies: Vec<BodyId>,
        translation: DVec3,
        pivot: DVec3,
        axis: DVec3,
        angle: f64,
        copy: bool,
    },
    /// Revolve a closed sketch region about an axis (in the plane of the sketch).
    Revolve {
        sketch: SketchId,
        region: usize,
        axis_point: DVec3,
        axis_dir: DVec3,
        angle: f64,
        mode: PullMode,
    },
    /// Revolve a planar face of a body about an axis lying in its plane.
    RevolveFace {
        body: BodyId,
        face: FaceId,
        axis_point: DVec3,
        axis_dir: DVec3,
        angle: f64,
        mode: PullMode,
    },
    /// Join profiles (regions or flat faces) in the given order into a solid.
    Loft {
        profiles: Vec<LoftRef>,
        ruled: bool,
        mode: LoftMode,
        /// How the two ends are joined: straight (the lofts made before the choice was there), or leaving each profile square to its plane (two profiles only).
        join: LoftJoin,
    },
    /// Add solids (STEP import) as new bodies.
    AddSolids {
        solids: Vec<Solid>,
    },
    /// Like `AddSolids`, with names (an empty name gets the usual "Body N").
    AddNamedSolids {
        solids: Vec<(Solid, String)>,
    },
    /// A link: a pattern along a line or around a circle, or a mirror, of `sources` (an empty name gets "Linear pattern 1" and so on).
    AddLink {
        kind: LinkKind,
        sources: Vec<BodyId>,
        name: String,
    },
    /// New parameters (the kind of link and the body it works on stay) and/or a new name of a link; the result is calculated again.
    EditLink {
        link: LinkId,
        kind: Option<LinkKind>,
        name: Option<String>,
    },
    /// Remove the link; the bodies it made stay as ordinary bodies.
    Unlink {
        link: LinkId,
    },
    /// Remove the link and what it made (the copies, or the cuts and additions in the body).
    DeleteLink {
        link: LinkId,
    },
    /// A group of the bodies (taken out of their other groups), inside `parent` or at the top.
    CreateGroup {
        bodies: Vec<BodyId>,
        name: String,
        parent: Option<GroupId>,
    },
    /// Move bodies into a group (`None`: out of every group).
    MoveToGroup {
        bodies: Vec<BodyId>,
        group: Option<GroupId>,
    },
    /// Move a group into another group (`None`: to the top).
    MoveGroup {
        group: GroupId,
        parent: Option<GroupId>,
    },
    /// Dissolve a group: its bodies and groups go one level up.
    Ungroup {
        group: GroupId,
    },
    /// Copies of bodies and meshes put into the document (the clipboard of the program, Duplicate, the tool of the agent). A copy is a body of its own with the shape, the material, the colours and the
    /// visibility of what it was copied from and a numbered name ("Tube (2)"); it shares the geometry until one of the two is changed. With `group` the copies are put into a new group of that
    /// name. One step of Undo.
    AddCopies {
        copies: Vec<BodyCopy>,
        group: Option<String>,
    },
    /// Tidies a body for the tools that need a clean closed solid (the strength analysis): the neighbouring faces that lie on one surface are merged and the tolerances of the edges and the vertices
    /// are limited. Refused when the result is not a valid closed solid of the same volume.
    RepairBody {
        body: BodyId,
    },
    /// Scales bodies and meshes about `centre` by factors in x, y and z (positive numbers). A solid keeps its exact round surfaces only for equal
    /// factors; with different ones a circle becomes an ellipse.
    ScaleBodies {
        bodies: Vec<BodyId>,
        centre: DVec3,
        factors: DVec3,
    },
    /// Mirror bodies in a plane, once (a link that follows the original is `AddLink` with a mirror): with `keep` the originals stay and the images
    /// are new bodies, else the bodies themselves are mirrored; with `merge` every image is fused with its original into one symmetric body.
    Mirror {
        bodies: Vec<BodyId>,
        origin: DVec3,
        normal: DVec3,
        keep: bool,
        merge: bool,
    },
    /// Copies of sketch shapes along a line or round a point (`entities` empty: all the shapes of the sketch).
    SketchPattern {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
        pattern: SketchPattern,
    },
    /// Mirror sketch shapes in the line through `a` and `b` (`entities` empty: all the shapes); with `keep` the originals stay.
    SketchMirror {
        sketch: SketchId,
        entities: Vec<rolidium_sketch::EntityId>,
        a: rolidium_sketch::DVec2,
        b: rolidium_sketch::DVec2,
        keep: bool,
    },
}

/// Result of computing a command against a snapshot.
#[derive(Debug, Clone)]
pub struct Computed {
    pub state: State,
    /// For commands that modify one body: face history, so selection can be remapped.
    pub history: Option<(BodyId, History)>,
    pub label: String,
    pub created_sketch: Option<SketchId>,
    pub created_curve: Option<CurveId>,
    /// The pieces of sketch shapes that the command put in or moved (a paste, a move of shapes: they are selected after it).
    pub created_entities: Vec<rolidium_sketch::EntityId>,
    /// Body that was created or changed by the command, if any.
    pub touched_body: Option<BodyId>,
    /// A remark for the user about how the command was carried out (shown in the status bar).
    pub notice: Option<String>,
    /// A cut that divided a body (D174): the body that kept the largest part (its id, name, links and loads) and the new bodies of the other parts.
    pub split: Vec<(BodyId, Vec<BodyId>)>,
    /// The bodies a cut took material from, in the order they were cut (D177: a cut from a sketch goes through every visible body in its way; the status line names them).
    pub cut_from: Vec<BodyId>,
    /// The bodies that lay wholly inside a cut (D178): they were left as they are (the cut went through the others); the window offers to delete them.
    pub swallowed: Vec<BodyId>,
    /// One step of Undo with the step before it (D178: the bodies a cut took whole, deleted after the cut).
    pub join_undo: bool,
    /// R3-3: the step left a thin part along faces that nearly coincide, and repairing them first takes it away: the command that does so in place of
    /// the step ([`Command::ReplaceLast`]); the notice says it.
    pub thin_fix: Option<Command>,
    /// This result takes the place of the last step of Undo ([`Command::ReplaceLast`]).
    pub replace_last: bool,
    base_revision: u64,
}

/// Everything a worker needs to compute a command; independent of the live document.
#[derive(Debug, Clone)]
pub struct Job {
    pub command: Command,
    base: Arc<State>,
    base_revision: u64,
    next_id: u64,
}

/// The first body a link made.
fn st_first_result(st: &State, link: LinkId) -> Option<BodyId> {
    st.links
        .iter()
        .find(|l| l.id == link)
        .and_then(|l| l.results.first().copied())
}

/// The bodies of a group and of the groups inside it.
fn group_bodies(st: &State, group: GroupId) -> Result<Vec<BodyId>, DocError> {
    if !st.groups.iter().any(|g| g.id == group) {
        return Err(DocError::NoSuchGroup);
    }
    let mut out = Vec::new();
    let mut todo = vec![group];
    while let Some(g) = todo.pop() {
        if let Some(gr) = st.groups.iter().find(|x| x.id == g) {
            out.extend(gr.bodies.iter().copied());
            todo.extend(st.groups.iter().filter(|x| x.parent == Some(g)).map(|x| x.id));
        }
    }
    Ok(out)
}

/// Converts a closed sketch contour into a kernel profile loop. The arcs listed in `smooth` (centre, radius) are pieces of smooth curves: a run of them that continue each other with
/// the same direction becomes ONE curve through their ends and middles, so the wall that a body gets from it is one face (D160).
fn contour_loop_smooth(c: &Contour, smooth: &[(rolidium_sketch::DVec2, f64)]) -> Vec<ProfileSegment> {
    let p = |v: rolidium_sketch::DVec2| [v.x, v.y];
    let one = |s: &Segment| match *s {
        Segment::Line { a, b } => ProfileSegment::Line { a: p(a), b: p(b) },
        Segment::Arc {
            center,
            radius,
            sweep,
            ..
        } if sweep.abs() >= std::f64::consts::TAU - 1e-9 => ProfileSegment::Circle {
            center: p(center),
            radius,
        },
        seg => ProfileSegment::Arc {
            a: p(seg.start_point()),
            mid: p(seg.mid_point()),
            b: p(seg.end_point()),
        },
    };
    let n = c.segments.len();
    let is_smooth = |s: &Segment| match *s {
        Segment::Arc {
            center,
            radius,
            sweep,
            ..
        } => {
            sweep.abs() < std::f64::consts::TAU - 1e-9
                && smooth
                    .iter()
                    .any(|(c0, r0)| c0.distance(center) < 1e-7 && (r0 - radius).abs() < 1e-7)
        }
        _ => false,
    };
    if smooth.is_empty() || n == 0 || !c.segments.iter().any(is_smooth) {
        return c.segments.iter().map(one).collect();
    }
    // the direction of an arc at its start and at its end
    let dirs = |s: &Segment| -> (rolidium_sketch::DVec2, rolidium_sketch::DVec2) {
        match *s {
            Segment::Arc { start, sweep, .. } => {
                let t = |ang: f64| {
                    let r = rolidium_sketch::DVec2::from_angle(ang);
                    let l = rolidium_sketch::DVec2::new(-r.y, r.x);
                    if sweep >= 0.0 {
                        l
                    } else {
                        -l
                    }
                };
                (t(start), t(start + sweep))
            }
            Segment::Line { a, b } => {
                let d = (b - a).normalize_or_zero();
                (d, d)
            }
        }
    };
    // the points of an arc after its start, to its end: a step of at most 7.5 degrees (the curve through them is then the arc within a few millionths of its radius)
    let along = |s: &Segment| -> Vec<[f64; 2]> {
        match *s {
            Segment::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let steps = ((sweep.abs() / 7.5f64.to_radians()).ceil() as usize).clamp(1, 48);
                (1..=steps)
                    .map(|k| {
                        if k == steps {
                            p(s.end_point())
                        } else {
                            p(center
                                + rolidium_sketch::DVec2::from_angle(start + sweep * k as f64 / steps as f64)
                                    * radius)
                        }
                    })
                    .collect()
            }
            Segment::Line { b, .. } => vec![p(b)],
        }
    };
    // segment k continues segment k-1 as one smooth curve
    let continues = |k: usize| -> bool {
        let (a, b) = (&c.segments[(k + n - 1) % n], &c.segments[k]);
        is_smooth(a)
            && is_smooth(b)
            && a.end_point().distance(b.start_point()) < 2e-5
            && dirs(a).1.dot(dirs(b).0) > 1.0 - 1e-6
    };
    // where a run starts: a place where the segment does not continue the one before
    let start = (0..n).find(|k| !continues(*k));
    let mut out = Vec::new();
    let Some(start) = start else {
        // the whole outline is one smooth closed curve
        let mut points = Vec::new();
        points.push(p(c.segments[0].start_point()));
        for s in &c.segments {
            points.extend(along(s));
        }
        // the curve comes back to its first point by itself
        points.pop();
        return vec![ProfileSegment::Through {
            points,
            closed: true,
            start: [0.0, 0.0],
            end: [0.0, 0.0],
        }];
    };
    let mut k = 0;
    while k < n {
        let i = (start + k) % n;
        let s = &c.segments[i];
        if !is_smooth(s) {
            out.push(one(s));
            k += 1;
            continue;
        }
        // the run of smooth arcs from here
        let mut len = 1;
        while k + len < n && continues((start + k + len) % n) {
            len += 1;
        }
        if len == 1 {
            // one arc alone stays the arc that it is (a circle is a circle)
            out.push(one(s));
        } else {
            // A curve that comes back towards its own start (a wing profile, from the trailing edge round the nose to the trailing edge) is two curves, parted where it has
            // made half of its turn (the nose): as one face its two sides would lie a wall apart from each other at the trailing edge, and a shell or an offset of the body
            // cannot part a face from itself. A curve that turns less (a spline, an arch) is one.
            let sweep_of = |seg: &Segment| match *seg {
                Segment::Arc { sweep, .. } => sweep.abs(),
                _ => 0.0,
            };
            let turn: f64 = (0..len).map(|j| sweep_of(&c.segments[(i + j) % n])).sum();
            let mut parts: Vec<(usize, usize)> = vec![(0, len)];
            // (it has turned round, and its end is near its start compared with its size)
            let first_point = c.segments[i].start_point();
            let gap = c.segments[(i + len - 1) % n].end_point().distance(first_point);
            let reach = (0..len)
                .map(|j| c.segments[(i + j) % n].end_point().distance(first_point))
                .fold(0.0, f64::max);
            if turn > 0.8 * std::f64::consts::PI && gap < 0.25 * reach {
                let mut run = 0.0;
                let mut cut = len / 2;
                for j in 0..len {
                    run += sweep_of(&c.segments[(i + j) % n]);
                    if run >= turn / 2.0 {
                        cut = (j + 1).clamp(1, len - 1);
                        break;
                    }
                }
                parts = vec![(0, cut), (cut, len)];
            }
            for (from, to) in parts {
                let first = &c.segments[(i + from) % n];
                let last = &c.segments[(i + to - 1) % n];
                if to - from == 1 {
                    out.push(one(first));
                    continue;
                }
                let mut points = vec![p(first.start_point())];
                for j in from..to {
                    points.extend(along(&c.segments[(i + j) % n]));
                }
                out.push(ProfileSegment::Through {
                    points,
                    closed: false,
                    start: p(dirs(first).0),
                    end: p(dirs(last).1),
                });
            }
        }
        k += len;
    }
    out
}

/// The rounds and chamfers of every body, recognised from its geometry (so also for a body read from a STEP file or a file
/// of another version, and after any operation).
pub(crate) fn refresh_features(state: &mut State) {
    for b in state.bodies.iter_mut() {
        b.features = features_of(&b.solid);
    }
}

fn features_of(solid: &Solid) -> Vec<Feature> {
    let mut out = Vec::new();
    for c in &solid.blend_map().components {
        for r in &c.roundings {
            let mut faces = r.faces.clone();
            faces.extend(r.corners.iter().copied());
            out.push(Feature {
                kind: if r.chamfer {
                    BlendKind::Chamfer
                } else {
                    BlendKind::Round
                },
                size: r.size,
                faces,
                angle: r.angle_deg,
                flip: false,
            });
        }
    }
    out
}

/// Moves the faces of every feature to the faces that descend from them.
fn remap_features(features: &mut Vec<Feature>, history: &History) {
    for f in features.iter_mut() {
        let mut faces: Vec<FaceId> = f.faces.iter().flat_map(|x| history.successors(0, *x)).collect();
        faces.sort();
        faces.dedup();
        f.faces = faces;
    }
    features.retain(|f| !f.faces.is_empty());
}

static NAME_WORD: std::sync::OnceLock<fn(&str) -> String> = std::sync::OnceLock::new();

/// The words of the names of new bodies in the language of the program (R3-1): the window gives its translation ("Cylinder" is "Zylinder" in German); without one (the command line,
/// the server) they stay English. A name once given is the name of the body: a document opened in another language keeps it.
pub fn set_name_words(f: fn(&str) -> String) {
    let _ = NAME_WORD.set(f);
}

/// The word `english` of a name of a new body ("Box", "Extrusion", "Body", "mirror") or of a new sketch ("Sketch", "Fill") in the language of the program.
pub(crate) fn name_word(english: &str) -> String {
    NAME_WORD
        .get()
        .map_or_else(|| english.to_string(), |f| f(english))
}

/// The English words of the names of new bodies (`name_word`): the window translates each of them. "Sketch" and "Fill" name new sketches (R3-5: they stayed
/// English in a window in another language).
pub const NAME_WORDS: &[&str] = &[
    "Sketch",
    "Fill",
    "Box",
    "Plate",
    "Disc",
    "Cylinder",
    "Ring",
    "Tube",
    "Cone",
    "Sphere",
    "Torus",
    "Extrusion",
    "Body",
    "mirror",
];

/// The name of a body that has none given: what the shape is (a box, a plate, a cylinder, a tube, a cone, a sphere, a torus) or else what made it (`tool`), and a number
/// only where the name is already taken ("Cylinder", "Cylinder 2"), in the language of the program (`name_word`).
pub(crate) fn auto_name(st: &State, solid: &Solid, tool: &str) -> String {
    // a shape that is none of the known ones and has no better word than "Body" is numbered as before (Body 1, Body 2)
    if tool == "Body" && shape_name(solid).is_none() {
        return format!("{} {}", name_word("Body"), st.body_counter);
    }
    let base = name_word(shape_name(solid).unwrap_or(tool));
    let base = base.as_str();
    let taken = |n: &str| st.bodies.iter().any(|b| b.name == n);
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|k| format!("{base} {k}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| base.to_string())
}

fn shape_name(solid: &Solid) -> Option<&'static str> {
    use rolidium_kernel::FaceKind;
    if solid.face_count() > 8 {
        return None;
    }
    let (mut plane, mut cyl, mut cone, mut sphere, mut torus, mut other) = (0, 0, 0, 0, 0, 0);
    for f in solid.faces() {
        match solid.face_info(f).ok()?.kind {
            FaceKind::Plane => plane += 1,
            FaceKind::Cylinder => cyl += 1,
            FaceKind::Cone => cone += 1,
            FaceKind::Sphere => sphere += 1,
            FaceKind::Torus => torus += 1,
            FaceKind::Other => other += 1,
        }
    }
    if other > 0 {
        return None;
    }
    let (lo, hi) = solid.bounding_box().ok()?;
    let mut d = [(hi.x - lo.x).abs(), (hi.y - lo.y).abs(), (hi.z - lo.z).abs()];
    d.sort_by(|a, b| a.total_cmp(b));
    match (plane, cyl, cone, sphere, torus) {
        (6, 0, 0, 0, 0) => Some(if d[0] <= 0.2 * d[2] { "Plate" } else { "Box" }),
        (2, 1, 0, 0, 0) => Some(if d[0] <= 0.2 * d[2] { "Disc" } else { "Cylinder" }),
        (2, 2, 0, 0, 0) => Some(if d[0] <= 0.2 * d[2] { "Ring" } else { "Tube" }),
        (1..=2, 0, 1, 0, 0) => Some("Cone"),
        (0, 0, 0, 1, 0) => Some("Sphere"),
        (0, 0, 0, 0, 1) => Some("Torus"),
        _ => None,
    }
}

/// The faces with a colour of their own of the body `from` (found on `from_solid`), as the colours of the faces of `to_solid` that descend from them by `history` (operand `operand`),
/// for the body `to`. The caller adds them (and takes away the old colours of `to` when `to_solid` replaces a solid whose colours are stale).
pub(crate) fn carried_face_colors(
    st: &State,
    from: BodyId,
    from_solid: &Solid,
    operand: u8,
    to: BodyId,
    to_solid: &Solid,
    history: &History,
) -> Vec<(BodyId, FaceAnchor, [f32; 3])> {
    let mut carried: Vec<(BodyId, FaceAnchor, [f32; 3])> = Vec::new();
    for (_, a, c) in st.face_colors.iter().filter(|(b, _, _)| *b == from) {
        let Some(f) = a.find(from_solid) else { continue };
        for nf in history.successors(operand, f) {
            if let Ok(anchor) = FaceAnchor::of(to_solid, nf) {
                if !carried.iter().any(|(_, x, _)| *x == anchor) {
                    carried.push((to, anchor, *c));
                }
            }
        }
    }
    carried
}

/// The axis of a revolve must lie in the plane of the profile and must not cut through it
/// (touching its boundary is fine).
fn check_axis(plane: &PlaneDef, reg: &Region, p: DVec3, d: DVec3) -> Result<(), DocError> {
    let err = |m: &str| DocError::Kernel(KernelError::Invalid(m.into()));
    if d.length() < 1e-9 {
        return Err(err("The axis has no direction"));
    }
    let n = plane.normal.normalize();
    if d.normalize().dot(n).abs() > 1e-6 || (p - plane.origin).dot(n).abs() > 1e-6 {
        return Err(err("The axis must lie in the plane of the profile"));
    }
    let a = plane.to_2d(p);
    let dir = plane.to_2d(p + d) - a;
    let len = dir.length();
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for q in reg.outer.polyline(0.05) {
        let side = dir.perp_dot(q - a) / len;
        lo = lo.min(side);
        hi = hi.max(side);
    }
    if lo < -1e-6 && hi > 1e-6 {
        return Err(err(
            "The axis passes through the profile; it must be beside it or along its edge",
        ));
    }
    Ok(())
}

thread_local! {
    /// The tools (and how they were used) that the command being computed fused into or cut out of existing bodies. A body that a link works on keeps such a
    /// hand edit as part of the link (see `links::keep_material_edits`), so the log is read after the command was computed.
    pub(crate) static TOOL_LOG: std::cell::RefCell<Vec<(BodyId, Solid, BooleanOp)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A tool of a merge that needed a tolerance: the names of the tool and of what it was joined to, the tolerance, and the two solids (for the exact gap).
type MergeGap = (String, String, f64, Solid, Solid);

thread_local! {
    /// The tools of the merge being computed that needed a tolerance to join the others (the body, the tolerance that was used): a gap between them and what they touch. Read when the result is refused for open edges, to say which
    /// pairs have a gap and how big.
    pub(crate) static MERGE_GAPS: std::cell::RefCell<Vec<MergeGap>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A merge of many bodies is several commands (a tree of the groups, then the rest): while this is set the list above is not cleared at the start of each of them.
    static KEEP_GAPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Starts the list of the pairs that needed a tolerance for a merge that is made of several commands (`end_merge_gaps` ends it).
pub fn begin_merge_gaps() {
    KEEP_GAPS.with(|k| k.set(true));
    MERGE_GAPS.with(|g| g.borrow_mut().clear());
}

pub fn end_merge_gaps() {
    KEEP_GAPS.with(|k| k.set(false));
}

fn log_tool(body: BodyId, tool: &Solid, op: BooleanOp) {
    if op != BooleanOp::Common {
        TOOL_LOG.with(|l| l.borrow_mut().push((body, tool.clone(), op)));
    }
}

/// Fuses or cuts `tool` with body `bid`; a fuse goes through [`join::add_to_bodies`] (with `also`: further bodies the volume joins into one, the bodies of the other
/// profiles of a loft), and one that shares no face with the body makes a new body with a notice that says what they share. Without a target body the tool becomes a new body.
/// Returns the body that changed or appeared, its history and the notice.
fn apply_tool(
    st: &mut State,
    bid: Option<BodyId>,
    tool: Solid,
    op: BooleanOp,
    next_id: u64,
) -> Result<(BodyId, Option<History>, Option<String>), DocError> {
    apply_tool_with(st, bid, &[], tool, op, next_id)
}

fn apply_tool_with(
    st: &mut State,
    bid: Option<BodyId>,
    also: &[BodyId],
    tool: Solid,
    op: BooleanOp,
    next_id: u64,
) -> Result<(BodyId, Option<History>, Option<String>), DocError> {
    let Some(bid) = bid else {
        st.body_counter += 1;
        let name = auto_name(st, &tool, "Body");
        st.bodies.push(Body {
            id: next_id,
            name,
            solid: tool,
            color: [0.72, 0.76, 0.82],
            visible: true,
            features: Vec::new(),
            material: None,
        });
        return Ok((next_id, None, None));
    };
    if op == BooleanOp::Fuse {
        let mut targets = vec![bid];
        targets.extend(also.iter().copied().filter(|b| *b != bid));
        let a = join::add_to_bodies(st, &targets, tool, "Body", next_id)?;
        return Ok((a.body, a.history, a.notice));
    }
    let bpos = st
        .bodies
        .iter()
        .position(|b| b.id == bid)
        .ok_or(DocError::TargetGone)?;
    let before = st.bodies[bpos].solid.volume()?;
    let r = st.bodies[bpos].solid.boolean(&tool, op)?;
    let after = r.solid.volume()?;
    if (after - before).abs() < 1e-9 {
        return Err(KernelError::Invalid(if op == BooleanOp::Cut {
            "There is nothing to remove here: the shape does not overlap the body".into()
        } else {
            "the operation did not change the solid as expected".into()
        })
        .into());
    }
    let b = &mut st.bodies[bpos];
    remap_features(&mut b.features, &r.history);
    b.solid = r.solid;
    log_tool(bid, &tool, op);
    Ok((bid, Some(r.history), None))
}

/// D178: the shapes of the border of a region and the plane of its sketch that nearly lie on the faces of the visible bodies its volume (pulled by `distance`)
/// comes near: more than 0.000001 and less than 0.05 mm off. A flat face counts where a point of the border of the region, moved onto it, lies on it.
fn region_near_misses(st: &State, idx: usize, reg: &Region, distance: f64) -> Vec<align::NearMiss> {
    let plane = st.sketches[idx].plane;
    let d = if distance.abs() > 1e-6 { distance } else { 1.0 };
    let Ok(tool) = Solid::extrude_profile(&region_profile(reg), plane.origin, plane.normal, plane.x_dir, d)
    else {
        return Vec::new();
    };
    let bodies: Vec<BodyId> = st
        .bodies
        .iter()
        .filter(|b| b.visible && tool.may_be_within(&b.solid, align::NEAR))
        .map(|b| b.id)
        .collect();
    let mut out: Vec<align::NearMiss> = align::sketch_near_misses(st, idx, &reg.border_entities, &bodies)
        .into_iter()
        .filter(|m| m.shifted <= align::SAME)
        .collect();
    // the plane: only where the region lies over the face that is a little off
    let n = plane.normal.normalize();
    let pts: Vec<rolidium_sketch::DVec2> = reg
        .outer
        .polyline(5.0)
        .into_iter()
        .step_by(1usize.max(reg.outer.polyline(5.0).len() / 8))
        .collect();
    for b in st.bodies.iter().filter(|b| bodies.contains(&b.id)) {
        for f in b.solid.faces() {
            let Ok(i) = b.solid.face_info(f) else { continue };
            if i.kind != rolidium_kernel::FaceKind::Plane || i.normal.normalize().dot(n).abs() < 1.0 - 1e-9 {
                continue;
            }
            let off = (i.origin - plane.origin).dot(n);
            if off.abs() <= align::SAME || off.abs() >= align::NEAR {
                continue;
            }
            let on_face = pts.iter().any(|p| {
                let q = plane.to_3d(*p) + n * off;
                !b.solid.point_is_outside(q) && b.solid.contains_point(q).is_ok_and(|inside| !inside)
            });
            if on_face {
                out.push(align::NearMiss {
                    what: format!("The plane of the sketch nearly lies on a face of '{}'", b.name),
                    shape: "plane".into(),
                    body: b.name.clone(),
                    body_id: b.id,
                    moved: 0.0,
                    resized: 0.0,
                    shifted: off.abs(),
                });
                break;
            }
        }
    }
    out
}

/// What an alignment of a sketch did (D178).
pub fn align_text(shapes: usize, plane: bool) -> String {
    match (shapes, plane) {
        (0, false) => {
            "Nothing to align: no circle or arc lies less than 0.05 mm off a round face".to_string()
        }
        (n, false) => format!("Shapes aligned to the edges: {n}"),
        (0, true) => "The plane of the sketch was moved onto the face".to_string(),
        (n, true) => {
            format!("Shapes aligned to the edges: {n}; the plane of the sketch was moved onto the face")
        }
    }
}

pub fn region_profile(r: &Region) -> Profile {
    let mut loops = vec![contour_loop_smooth(&r.outer, &r.smooth)];
    loops.extend(r.holes.iter().map(|h| contour_loop_smooth(h, &r.smooth)));
    Profile { loops }
}

impl Job {
    /// A pull of a round face: the face moves along its outward normal by `distance`, so a hole (the normal points to its axis) gets smaller, a pin (the normal points
    /// away from it) bigger, and the size of a round gets smaller by the distance. A diameter or a size that reaches zero removes the hole, the pin or the round.
    fn pull_round(
        &self,
        mut st: State,
        body: BodyId,
        face: FaceId,
        distance: f64,
    ) -> Result<Computed, DocError> {
        if !distance.is_finite() || distance.abs() < 1e-6 {
            return Err(KernelError::ZeroDistance.into());
        }
        let b = st
            .bodies
            .iter_mut()
            .find(|b| b.id == body)
            .ok_or(DocError::NoSuchBody)?;
        let label;
        let history;
        if let Some(c) = b.solid.cylinder_info(face)? {
            let new_r = if c.is_hole {
                c.radius - distance
            } else {
                c.radius + distance
            };
            let r = if new_r <= 1e-6 {
                label = if c.is_hole { "Close hole" } else { "Remove pin" };
                b.solid.remove_feature(face)?
            } else {
                label = "Change diameter";
                b.solid.set_cylinder_diameter(face, 2.0 * new_r)?
            };
            remap_features(&mut b.features, &r.history);
            b.solid = r.solid;
            history = r.history;
        } else if let Some((ci, ri)) = b.solid.blend_map().rounding_of(face) {
            let (size, chamfer, angle) = {
                let map = b.solid.blend_map();
                let r = &map.components[ci].roundings[ri];
                (r.size, r.chamfer, r.angle_deg)
            };
            let new = if size - distance <= 1e-6 {
                0.0
            } else {
                size - distance
            };
            let r = b
                .solid
                .resize_blend(face, new, false, chamfer.then_some((angle, false)))?;
            b.solid = r.solid;
            label = match (chamfer, new > 1e-9) {
                (false, true) => "Change round",
                (true, true) => "Change chamfer",
                (false, false) => "Remove round",
                (true, false) => "Remove chamfer",
            };
            history = r.history;
        } else {
            return Err(KernelError::Invalid(
                "Pull works on flat faces, on whole holes and pins and on rounds; this face is none of them"
                    .into(),
            )
            .into());
        }
        let mut c = self.done(st, label);
        c.history = Some((body, history));
        c.touched_body = Some(body);
        Ok(c)
    }

    /// Cuts `tool` out of every body and mesh it overlaps. Returns the first body that was changed and how many holes of meshes were patched; `None`
    /// when nothing was removed (the volume only touches or lies apart).
    ///
    /// A body that the cut divides falls into separate bodies (D174, see [`split_body`]); `split` gets each of them. Hidden bodies are not cut (D177);
    /// `cut` gets every body that lost material.
    fn cut_from_all(
        &self,
        st: &mut State,
        tool: &Solid,
        split: &mut Vec<(BodyId, Vec<BodyId>)>,
        cut: &mut Vec<BodyId>,
    ) -> Result<Option<(BodyId, usize)>, DocError> {
        let mut next = self.next_id;
        let mut first_id = cut_visible_bodies(st, tool, None, &mut next, split, cut)?;
        let mut filled = 0;
        if let Some((mid, n)) = self.pull_on_meshes(st, tool, true, None)? {
            first_id.get_or_insert(mid);
            filled = n;
        }
        Ok(first_id.map(|f| (f, filled)))
    }
}

impl Job {
    /// Pulls several faces and sketch regions one after another, each by its own distance (`distances[i]` for `items[i]`), all or nothing. With `name_failures` a refusal
    /// says which of the items it was and why.
    /// D178: the first sketch region of `items` whose shapes nearly lie on round faces of the bodies it reaches, as the refusal that offers to align it (one
    /// sketch at a time: the fix aligns it and makes the command again, where the next one is looked at).
    fn regions_near_miss(&self, st: &State, items: &[(PullItem, f64)]) -> Option<DocError> {
        for (it, distance) in items {
            let PullItem::Region { sketch, region } = it else {
                continue;
            };
            let Some(idx) = st.sketches.iter().position(|s| s.id == *sketch) else {
                continue;
            };
            let regions = st.sketches[idx].sketch.regions();
            let Some(reg) = regions.get(*region) else { continue };
            let near = region_near_misses(st, idx, reg, *distance);
            if !near.is_empty() {
                return Some(DocError::NearMiss {
                    text: align::near_miss_text(&near),
                    fix: Box::new(Command::AlignSketch {
                        sketch: *sketch,
                        entities: reg.border_entities.clone(),
                        bodies: align::NearMiss::bodies(&near),
                        then: Some(Box::new(self.command.clone())),
                    }),
                });
            }
        }
        None
    }

    fn pull_many(
        &self,
        st: State,
        items: &[PullItem],
        distances: &[f64],
        mode: PullMode,
        name_failures: bool,
    ) -> Result<Computed, DocError> {
        let mode = &mode;

        if items.is_empty() {
            return Err(KernelError::Invalid("there is nothing to pull".into()).into());
        }
        // a region is known by the curves that belong to it alone (its index changes when another region of the sketch is used up), a face by its id,
        // which the history of the pull of a face of the same body carries on
        enum Key {
            Face(BodyId, FaceId),
            Region(SketchId, Vec<rolidium_sketch::EntityId>, usize),
        }
        let mut keys: Vec<Key> = Vec::new();
        for it in items.iter() {
            match it {
                PullItem::Face { body, face } => keys.push(Key::Face(*body, *face)),
                PullItem::Region { sketch, region } => {
                    let sd = st
                        .sketches
                        .iter()
                        .find(|s| s.id == *sketch)
                        .ok_or(DocError::NoSuchSketch)?;
                    let regs = sd.sketch.regions();
                    let r = regs.get(*region).ok_or(DocError::NoSuchRegion)?;
                    let mut ex = r.exclusive_entities.clone();
                    ex.sort();
                    keys.push(Key::Region(*sketch, ex, *region));
                }
            }
        }
        let cur_name: std::collections::HashMap<BodyId, String> =
            st.bodies.iter().map(|b| (b.id, b.name.clone())).collect();
        let mut cur: State = st;
        let mut first: Option<BodyId> = None;
        let mut notices: Vec<String> = Vec::new();
        let mut splits: Vec<(BodyId, Vec<BodyId>)> = Vec::new();
        let mut cut_from: Vec<BodyId> = Vec::new();
        for k in 0..keys.len() {
            let command = match &keys[k] {
                Key::Face(b, f) => Command::PullFace {
                    body: *b,
                    face: *f,
                    distance: distances[k],
                    mode: *mode,
                },
                Key::Region(sk, ex, idx) => {
                    let sd = cur
                        .sketches
                        .iter()
                        .find(|s| s.id == *sk)
                        .ok_or(DocError::NoSuchSketch)?;
                    let regs = sd.sketch.regions();
                    let at = if ex.is_empty() {
                        *idx
                    } else {
                        regs.iter()
                            .position(|r| {
                                let mut e = r.exclusive_entities.clone();
                                e.sort();
                                e == *ex
                            })
                            .ok_or(DocError::NoSuchRegion)?
                    };
                    Command::PullRegion {
                        sketch: *sk,
                        region: at,
                        distance: distances[k],
                        mode: *mode,
                    }
                }
            };
            // a cut that divided a body made several new bodies: the next one gets an id after them
            let next_id = cur
                .bodies
                .iter()
                .map(|b| b.id + 1)
                .max()
                .unwrap_or(0)
                .max(self.next_id + k as u64);
            let job = Job {
                command,
                base: Arc::new(cur),
                base_revision: self.base_revision,
                next_id,
            };
            // R3-5: when the pull is made again with the tools moved off a thread (`retry_off_thread`), only the items whose tool lies on a face of a
            // thread are moved, the others are made as drawn
            let c = if threadcut::tool_grow() != 0.0 && job.on_thread().is_none() {
                threadcut::with_tool_grow(0.0, || job.compute_command())
            } else {
                job.compute_command()
            };
            let c = match c {
                Ok(c) => c,
                Err(e) if name_failures => {
                    let what = match &items[k] {
                        PullItem::Face { body, .. } => {
                            let name = cur_name.get(body).cloned().unwrap_or_default();
                            format!("selected face number {} (of {})", k + 1, name)
                        }
                        PullItem::Region { .. } => format!("selected region number {}", k + 1),
                    };
                    return Err(KernelError::Invalid(format!(
                        "Up to: {what} cannot be moved to the target: {e}"
                    ))
                    .into());
                }
                Err(e) => return Err(e),
            };
            first = first.or(c.touched_body);
            if let Some(n) = c.notice.clone() {
                if !notices.contains(&n) {
                    notices.push(n);
                }
            }
            splits.extend(c.split.iter().cloned());
            for b in &c.cut_from {
                if !cut_from.contains(b) {
                    cut_from.push(*b);
                }
            }
            // the faces that are still to be pulled keep their place in the body that was changed
            if let Some((b, h)) = &c.history {
                for later in keys.iter_mut().skip(k + 1) {
                    if let Key::Face(lb, lf) = later {
                        if lb == b {
                            let s = h.successors(0, *lf);
                            if let [one] = s[..] {
                                *lf = one;
                            }
                        }
                    }
                }
            }
            cur = c.state;
        }
        let mut c = self.done(cur, "Pull");
        c.touched_body = first;
        c.split = splits;
        c.cut_from = cut_from;
        c.notice = if notices.is_empty() {
            None
        } else {
            Some(notices.join("; "))
        };
        Ok(c)
    }
}

/// A distance for a message: up to three decimals, no trailing zeros (15, 2.5, 0.125).
fn sign_free_number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// R3-5: a region pulled outwards whose merge with the body fails in the calculation while the region covers a flat face of the body exactly is made as the
/// pull of that face, which is the same volume: a ring drawn on the end of a tube that was turned and moved, its circles on the edges of the end, was refused
/// as a body turned inside out (the kernel merges the faces that lie on each other wrongly when the body is turned; the same ring on a tube that is not turned
/// merges, and so does the pull of the end face of the turned tube). `None`: another error, or the region is not a face.
fn region_face_pull(
    st: &mut State,
    bid: BodyId,
    plane: &PlaneDef,
    reg: &Region,
    distance: f64,
    e: &DocError,
) -> Option<Result<join::Added, DocError>> {
    if !operation_failed(e) {
        return None;
    }
    let b = st.bodies.iter_mut().find(|b| b.id == bid)?;
    let (face, sign) = region_face(&b.solid, plane, reg)?;
    // only outwards (a merge), and the prism of the face alone, as the prism of the region is (the rounds next to the face are not followed)
    if distance * sign <= 0.0 {
        return None;
    }
    Some(
        b.solid
            .pull_face_plain(face, distance * sign)
            .map_err(DocError::from)
            .map(|r| {
                remap_features(&mut b.features, &r.history);
                b.solid = r.solid;
                join::Added {
                    body: bid,
                    history: Some(r.history),
                    notice: None,
                }
            }),
    )
}

/// The flat face of `solid` that the sketch region `reg` on `plane` covers exactly (R3-5): in the plane, of the same area (to 0.01 %), every point of the
/// outline of the face within 0.002 mm of the border of the region (its lines and arcs) and every point of the border (every 0.01 radian of an arc) within
/// 0.002 mm of the outline of the face; with the sign of the normal of the plane against the outward normal of the face.
fn region_face(solid: &Solid, plane: &PlaneDef, reg: &Region) -> Option<(FaceId, f64)> {
    use rolidium_sketch::DVec2;
    const NEAR: f64 = 0.002;
    let n = plane.normal.normalize();
    let area = reg.area();
    let contours: Vec<&Contour> = std::iter::once(&reg.outer).chain(reg.holes.iter()).collect();
    let to_segment = |s: &Segment, p: DVec2| match *s {
        Segment::Line { a, b } => {
            let d = b - a;
            let u = if d.length_squared() > 0.0 {
                ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a + d * u - p).length()
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let v = p - center;
            let ang = v.y.atan2(v.x);
            let (lo, hi) = if sweep >= 0.0 {
                (start, start + sweep)
            } else {
                (start + sweep, start)
            };
            let mut a = ang;
            while a < lo {
                a += std::f64::consts::TAU;
            }
            while a > lo + std::f64::consts::TAU {
                a -= std::f64::consts::TAU;
            }
            if a <= hi {
                (v.length() - radius).abs()
            } else {
                s.polyline(sweep.abs())
                    .iter()
                    .map(|e| (*e - p).length())
                    .fold(f64::MAX, f64::min)
            }
        }
    };
    let near_border = |p: DVec2| {
        contours
            .iter()
            .any(|c| c.segments.iter().any(|s| to_segment(s, p) <= NEAR))
    };
    let border: Vec<DVec2> = contours.iter().flat_map(|c| c.polyline(0.01)).collect();
    // every point lies within NEAR of a segment of the closed polylines `b`
    let near_outline = |p: DVec2, b: &[Vec<DVec2>]| {
        b.iter().any(|l| {
            (0..l.len()).any(|i| {
                let (s, t) = (l[i], l[(i + 1) % l.len()]);
                let d = t - s;
                let u = if d.length_squared() > 0.0 {
                    ((p - s).dot(d) / d.length_squared()).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (s + d * u - p).length() <= NEAR
            })
        })
    };
    for f in solid.faces() {
        let Ok(i) = solid.face_info(f) else { continue };
        let dot = i.normal.normalize().dot(n);
        if i.kind != rolidium_kernel::FaceKind::Plane
            || dot.abs() < 1.0 - 1e-9
            || (i.origin - plane.origin).dot(n).abs() > 1e-6
            || (i.area - area).abs() > 1e-4 * area
        {
            continue;
        }
        let Ok(loops) = solid.face_outline(f, 0.001) else {
            continue;
        };
        let face: Vec<Vec<DVec2>> = loops
            .iter()
            .map(|l| l.iter().map(|p| plane.to_2d(p.as_dvec3())).collect())
            .collect();
        if face.iter().flatten().all(|p| near_border(*p)) && border.iter().all(|p| near_outline(*p, &face)) {
            return Some((f, dot.signum()));
        }
    }
    None
}

/// Whether an error says that a calculation in the kernel failed (not a refusal of what was asked: nothing to remove, the body would vanish, a cancel): the errors that get
/// the advice for bodies with faces made along a helix (D176). The texts are those of `explain_combine` and `Solid::join` for a result that cannot be trusted.
fn calculation_failed(e: &KernelError) -> bool {
    match e {
        KernelError::Native(_) | KernelError::InvalidResult => true,
        // an empty result or an open surface; a face that cuts through itself or a body turned inside out come from the size asked and have their own advice
        KernelError::InvalidBecause(m) => [
            rolidium_kernel::KERNEL_GAVE_NOTHING,
            rolidium_kernel::NOT_CLOSED,
            rolidium_kernel::NOT_CHECKED_IN_TIME,
        ]
        .contains(m),
        KernelError::Invalid(m) => [
            "failed in the kernel",
            "the result of the operation is not reliable",
            "did not give a closed solid",
            "which is not the two bodies together",
            "did not change the solid as expected",
        ]
        .iter()
        .any(|t| m.contains(t)),
        _ => false,
    }
}

/// Whether an operation failed in the calculation (R3-2): a result the kernel made but found invalid, no result, an open surface, an unreliable merge; not a
/// refusal of what was asked (nothing to remove, nothing left, a cancel).
fn operation_failed(e: &DocError) -> bool {
    match e {
        DocError::Kernel(k) => match k {
            KernelError::InvalidResult | KernelError::Native(_) => true,
            KernelError::InvalidBecause(m) => *m != rolidium_kernel::NOTHING_LEFT,
            KernelError::Invalid(m) => {
                m.contains("not a closed solid")
                    || m.contains("not reliable")
                    || m.contains("failed in the kernel")
                    || m.contains("did not change the solid as expected")
                    || m.contains("cannot be moved to the target")
            }
            _ => false,
        },
        _ => false,
    }
}

impl Job {
    /// Runs the command. Native panics are converted into an error.
    pub fn run(self) -> Result<Computed, DocError> {
        // the command is written to the journal (the log of the program) before it is run, so that after a crash the last command is known
        rolidium_kernel::journal::note("command", || {
            let t = format!("{:?}", self.command);
            let end = t.char_indices().nth(400).map(|(i, _)| i).unwrap_or(t.len());
            t[..end].to_string()
        });
        let _ = rolidium_kernel::take_helix_failure();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.compute()));
        let flagged = rolidium_kernel::take_helix_failure();
        // whether a body of the calculation has faces made along a helix: a boolean that failed with one says so; for Combine, whose result may only be found
        // untrustworthy (no error of the kernel), the bodies it names are asked, only now that a calculation failed (the answer is kept with the body). Other
        // bodies of the document do not count: the advice would be wrong for a failure between two plain bodies beside a thread.
        let helix = || {
            flagged
                || match &self.command {
                    Command::Combine { target, tools, .. } => std::iter::once(target)
                        .chain(tools.iter())
                        .filter_map(|id| self.base.bodies.iter().find(|b| b.id == *id))
                        .any(|b| b.solid.has_helix_faces()),
                    _ => false,
                }
        };
        match r {
            // a calculation failed on a body with faces made along a helix (a thread, a spring: D176): the reason is said with the advice
            Ok(Err(DocError::Kernel(e))) if calculation_failed(&e) && helix() => Err(DocError::Kernel(
                KernelError::Invalid(rolidium_kernel::HELIX_ADVICE.replacen("{}", &e.to_string(), 1)),
            )),
            Ok(r) => r,
            Err(p) => {
                let msg = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "panic".into());
                Err(DocError::Panic(msg))
            }
        }
    }

    /// A command computed on a state that an earlier part of the same step made (an alignment before it, D178): one step of Undo.
    fn then_on(&self, st: State, command: Command) -> Result<Computed, DocError> {
        let sub = Job {
            command,
            base: Arc::new(st),
            base_revision: self.base_revision,
            next_id: self.next_id,
        };
        sub.compute_command()
    }

    fn done(&self, state: State, label: &str) -> Computed {
        Computed {
            state,
            history: None,
            label: label.into(),
            created_sketch: None,
            created_curve: None,
            created_entities: Vec::new(),
            touched_body: None,
            notice: None,
            split: Vec::new(),
            cut_from: Vec::new(),
            swallowed: Vec::new(),
            join_undo: false,
            thin_fix: None,
            replace_last: false,
            base_revision: self.base_revision,
        }
    }

    /// Computes the command; then the links whose sources changed are calculated again. A command that changes a body made by a link
    /// (a hand edit) is refused (see [`DocError::Derived`]) unless it is a command of the links themselves.
    fn compute(&self) -> Result<Computed, DocError> {
        // R3-3: a command made instead of the last step, on the state before it (`Document::plan` gave that state); a step done since refuses it
        if let Command::ReplaceLast { revision, command } = &self.command {
            if *revision != self.base_revision {
                return Err(KernelError::Invalid(
                    "The step this would make again is no longer the last one (the model was changed after it), so nothing was done".into(),
                )
                .into());
            }
            let mut c = self.then_job((**command).clone()).compute()?;
            c.replace_last = true;
            c.thin_fix = None;
            return Ok(c);
        }
        let c = match self.compute_checked() {
            Ok(c) => c,
            Err(e) => match self.retry_off_thread(&e).or_else(|| self.retry_seam_turned(&e)) {
                Some(r) => r?,
                None => return Err(self.offer_repair(self.flush_advice(e))),
            },
        };
        Ok(self.check_thin(c))
    }

    /// Whether points of the tool of a pull of sketch regions (one, several, each by its own distance) lie in a visible body (as [`region_pull_enters`], with
    /// fewer points): a refusal "nothing to remove" of such a pull is suspect.
    fn region_tool_enters(&self) -> bool {
        let regions: Vec<(SketchId, usize, f64)> = match &self.command {
            Command::PullRegion {
                sketch,
                region,
                distance,
                ..
            } => vec![(*sketch, *region, *distance)],
            Command::PullMany { items, distance, .. } => items
                .iter()
                .filter_map(|i| match i {
                    PullItem::Region { sketch, region } => Some((*sketch, *region, *distance)),
                    PullItem::Face { .. } => None,
                })
                .collect(),
            Command::PullEach { items, .. } => items
                .iter()
                .filter_map(|(i, d)| match i {
                    PullItem::Region { sketch, region } => Some((*sketch, *region, *d)),
                    PullItem::Face { .. } => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        regions
            .iter()
            .any(|(sketch, region, distance)| self.region_enters(*sketch, *region, *distance))
    }

    fn region_enters(&self, sketch: SketchId, region: usize, distance: f64) -> bool {
        let Some(sd) = self.base.sketches.iter().find(|s| s.id == sketch) else {
            return false;
        };
        let regs = sd.sketch.regions();
        let Some(reg) = regs.get(region) else {
            return false;
        };
        // the middles of the six largest triangles halfway along the pull: a point in a body of a thread costs about a tenth of a second
        let mut tris: Vec<(f64, rolidium_sketch::DVec2)> = reg
            .triangulate(0.5)
            .into_iter()
            .map(|t| {
                (
                    ((t[1] - t[0]).perp_dot(t[2] - t[0])).abs(),
                    (t[0] + t[1] + t[2]) / 3.0,
                )
            })
            .collect();
        tris.sort_by(|a, b| b.0.total_cmp(&a.0));
        tris.truncate(6);
        let half = sd.plane.normal * (distance / 2.0);
        self.base.bodies.iter().filter(|b| b.visible).any(|b| {
            tris.iter()
                .any(|(_, c)| !b.solid.point_is_outside(sd.plane.to_3d(*c) + half))
        })
    }

    /// R3-6: a pull of sketch regions that failed in the calculation, or a pull of one region refused as "nothing to remove" while points of its tool lie in a
    /// body, is made again with the start (the seam) of every circle of its tool on the other side. The merge of a tool lying on the round wall of a body failed
    /// for a window of under 90 degrees of the place of the seam of the tool against the seam of the wall (a disc with a hole off its centre on the end of a turned
    /// tube); the shape is the same, so the result is checked as every pull and needs no notice. `None`: not such a pull, or it failed again (the first error
    /// stays).
    fn retry_seam_turned(&self, e: &DocError) -> Option<Result<Computed, DocError>> {
        let regions = match &self.command {
            Command::PullRegion { .. } => true,
            Command::PullMany { items, .. } => items.iter().any(|i| matches!(i, PullItem::Region { .. })),
            Command::PullEach { items, .. } => items.iter().any(|i| matches!(i.0, PullItem::Region { .. })),
            _ => false,
        };
        // a cut that removed nothing may be a result of the calculation with nothing cut (a circle off the axis of a threaded tube, a third of its length deep,
        // came back as the tube whole): when points of the tool lie in a body it is made again; it passes every check of a cut, and when the region really lies
        // apart it is refused again
        let nothing = matches!(e, DocError::Kernel(KernelError::Invalid(m))
            if m.starts_with("There is nothing to remove here: the shape does not overlap")
                || m.starts_with("There is nothing to remove here: the region does not overlap"))
            && self.region_tool_enters();
        if !regions || rolidium_kernel::seam_turn() != 0.0 || !(operation_failed(e) || nothing) {
            return None;
        }
        match rolidium_kernel::with_seam_turn(std::f64::consts::PI, || self.compute_checked()) {
            Ok(c) => {
                rolidium_kernel::journal::note("pull-seam-turned", || {
                    format!("seams turned by {:?}", std::f64::consts::PI)
                });
                Some(Ok(c))
            }
            Err(DocError::Kernel(KernelError::Cancelled)) => Some(Err(KernelError::Cancelled.into())),
            Err(_) => None,
        }
    }

    /// R3-4: a pull of a sketch region that failed in the calculation while the border of its tool lies on (or touches) the radius of a crest or a root of a
    /// thread is made again with the tool 0.001 mm larger, then 0.001 mm smaller (`threadcut`); the first that passes every check of a cut is taken, and its
    /// notice says by how much and why. `None`: not such a case, or neither passed (the first error stays). R3-5: also the pull of a flat face whose border lies
    /// so (the prism of the face grown), a cut by Combine whose tool does (the tool grown all round), and a pull of several regions and faces (only the items
    /// on a thread are moved), see [`Self::on_thread`].
    fn retry_off_thread(&self, e: &DocError) -> Option<Result<Computed, DocError>> {
        if threadcut::tool_grow() != 0.0 || !operation_failed(e) {
            return None;
        }
        let on = self.on_thread()?;
        for step in [threadcut::THREAD_STEP, -threadcut::THREAD_STEP] {
            match threadcut::with_tool_grow(step, || self.compute_checked()) {
                Ok(mut c) => {
                    let text = threadcut::moved_off_thread_text(&on.name, on.radius, step);
                    c.notice = Some(match c.notice.take() {
                        Some(n) => format!("{text}; {n}"),
                        None => text,
                    });
                    return Some(Ok(c));
                }
                Err(DocError::Kernel(KernelError::Cancelled)) => {
                    return Some(Err(KernelError::Cancelled.into()))
                }
                Err(_) => {}
            }
        }
        None
    }

    /// The face of a thread the tool of this command lies on (R3-4): the border of a sketch region pulled; R3-5: the border of a flat face pulled (its prism),
    /// the tool of a cut by Combine, an item of a pull of several regions and faces. Only bodies with faces made along a helix are looked at.
    fn on_thread(&self) -> Option<threadcut::OnThread> {
        let st = &self.base;
        let threaded = |ids: Vec<BodyId>| -> Vec<BodyId> {
            ids.into_iter()
                .filter(|id| st.bodies.iter().any(|b| b.id == *id && b.solid.has_helix_faces()))
                .collect()
        };
        let item = |it: &PullItem, distance: f64, mode: PullMode| {
            Job {
                command: match it {
                    PullItem::Face { body, face } => Command::PullFace {
                        body: *body,
                        face: *face,
                        distance,
                        mode,
                    },
                    PullItem::Region { sketch, region } => Command::PullRegion {
                        sketch: *sketch,
                        region: *region,
                        distance,
                        mode,
                    },
                },
                base: self.base.clone(),
                base_revision: self.base_revision,
                next_id: self.next_id,
            }
            .on_thread()
        };
        match &self.command {
            Command::PullRegion { sketch, region, .. } => {
                let sd = st.sketches.iter().find(|s| s.id == *sketch)?;
                let reg = sd.sketch.regions().get(*region)?.clone();
                threadcut::region_on_thread(st, &sd.plane, &reg, &threaded(self.worked_on()?))
            }
            Command::PullFace { body, face, mode, .. } if *mode != PullMode::New => {
                threaded(vec![*body]).first()?;
                threadcut::face_on_thread(st, *body, *face)
            }
            Command::Combine {
                target,
                tools,
                op: CombineOp::Cut,
                ..
            } => {
                let cut = threaded(vec![*target]);
                cut.first()?;
                tools.iter().find_map(|t| {
                    let tb = st.bodies.iter().find(|b| b.id == *t && b.id != *target)?;
                    threadcut::solid_on_thread(st, &tb.solid, &cut)
                })
            }
            Command::PullMany {
                items,
                distance,
                mode,
            } => items.iter().find_map(|it| item(it, *distance, *mode)),
            Command::PullEach { items, mode } => items.iter().find_map(|(it, d)| item(it, *d, *mode)),
            _ => None,
        }
    }

    /// R3-4: a sweep along a helix whose profile lies exactly on a round face of a body round the axis (the flush profile of a thread) fails in one of several
    /// ways (no closed solid, inside out, nothing removed): the error is replaced by the advice that says what to change.
    fn flush_advice(&self, e: DocError) -> DocError {
        let (profile, path) = match &self.command {
            Command::Sweep { profile, path, .. } => (profile, path),
            Command::AddLink {
                kind: LinkKind::Sweep { profile, path, .. },
                ..
            } => (profile, path),
            _ => return e,
        };
        match &e {
            DocError::Kernel(KernelError::Cancelled) => e,
            DocError::Kernel(_) => match threadcut::flush_profile_advice(&self.base, profile, path) {
                Some(t) => KernelError::Invalid(t).into(),
                None => e,
            },
            _ => e,
        }
    }

    /// The same base for another command.
    fn then_job(&self, command: Command) -> Job {
        Job {
            command,
            base: self.base.clone(),
            base_revision: self.base_revision,
            next_id: self.next_id,
        }
    }

    /// The bodies a pull, a cut or a merge works on (R3-2): the bodies of its faces, the tools and the target of a merge, and every visible body for a region of a
    /// sketch (it goes through every visible body, D177). `None` for other commands.
    fn worked_on(&self) -> Option<Vec<BodyId>> {
        let st = &self.base;
        let visible = || {
            st.bodies
                .iter()
                .filter(|b| b.visible)
                .map(|b| b.id)
                .collect::<Vec<_>>()
        };
        let mut ids: Vec<BodyId> = match &self.command {
            Command::PullFace { body, .. } => vec![*body],
            Command::PullRegion { .. } => visible(),
            Command::PullEach { items, .. } => items
                .iter()
                .flat_map(|(it, _)| match it {
                    PullItem::Face { body, .. } => vec![*body],
                    PullItem::Region { .. } => visible(),
                })
                .collect(),
            Command::PullMany { items, .. } => items
                .iter()
                .flat_map(|it| match it {
                    PullItem::Face { body, .. } => vec![*body],
                    PullItem::Region { .. } => visible(),
                })
                .collect(),
            Command::Combine { target, tools, .. } => {
                std::iter::once(*target).chain(tools.iter().copied()).collect()
            }
            _ => return None,
        };
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    }

    /// R3-3: after a pull, a cut, a merge, a sweep, a revolve or a loft, the bodies it changed or made are looked at for a thin part along faces that nearly coincide (a cut by a circle on
    /// the axis of a wall whose pieces lie 0.01 mm off it leaves a sliver 0.01 mm thick, and nothing failed). The notice says so; when the bodies the step works
    /// on have faces that nearly coincide and the step made after their repair leaves no thin part (tried here, only when a thin part was found), the result
    /// carries the command that repairs them and makes the step again in its place.
    fn check_thin(&self, mut c: Computed) -> Computed {
        if !matches!(
            self.command,
            Command::PullFace { .. }
                | Command::PullRegion { .. }
                | Command::PullEach { .. }
                | Command::PullMany { .. }
                | Command::Combine { .. }
                | Command::Sweep { .. }
                | Command::Revolve { .. }
                | Command::RevolveFace { .. }
                | Command::Loft { .. }
        ) {
            return c;
        }
        let found = new_thin_parts(&self.base, &c.state);
        if found.is_empty() {
            return c;
        }
        // the offer is made for the steps whose bodies are known (a pull, a cut, a merge)
        let ids = self.worked_on().unwrap_or_default();
        let with: Vec<BodyId> = ids
            .iter()
            .take(64)
            .filter_map(|id| self.base.bodies.iter().find(|b| b.id == *id))
            .filter(|b| {
                b.solid.face_count() <= 3000
                    && b.solid.near_faces(REPAIR_TOLERANCE).is_ok_and(|n| !n.is_empty())
            })
            .map(|b| b.id)
            .collect();
        // the repair, and the step on the repaired bodies, as the button would make them
        let helps = !with.is_empty()
            && self
                .then_job(Command::RepairFaces {
                    bodies: with.clone(),
                    tolerance: REPAIR_TOLERANCE,
                    then: None,
                })
                .compute_checked()
                .is_ok_and(|r| {
                    let repaired = Arc::new(r.state);
                    Job {
                        command: self.command.clone(),
                        base: repaired.clone(),
                        base_revision: self.base_revision,
                        next_id: self.next_id,
                    }
                    .compute_checked()
                    .is_ok_and(|again| new_thin_parts(&repaired, &again.state).is_empty())
                });
        let names: Vec<String> = found.iter().map(|f| format!("'{}'", f.0)).collect();
        let thick = found.iter().map(|f| f.1).fold(0.0, f64::max);
        let text = thin_text(&names.join(", "), thick, helps);
        c.notice = Some(match c.notice.take() {
            Some(n) => format!("{n}; {text}"),
            None => text,
        });
        if helps {
            c.thin_fix = Some(Command::ReplaceLast {
                // the revision of the document once this step is committed
                revision: self.base_revision + 1,
                command: Box::new(Command::RepairFaces {
                    bodies: with,
                    tolerance: REPAIR_TOLERANCE,
                    then: Some(Box::new(self.command.clone())),
                }),
            });
        }
        c
    }

    /// R3-2: an operation that failed in the calculation on a body with faces that nearly coincide (a wall made of pieces of two cylinders whose axes are 0.01 mm
    /// apart) offers to repair them and to make the operation again; any other error stays as it is.
    fn offer_repair(&self, e: DocError) -> DocError {
        if !operation_failed(&e) {
            return e;
        }
        let st = &self.base;
        let Some(ids) = self.worked_on() else {
            return e;
        };
        let mut found: Vec<(String, f64)> = Vec::new();
        let mut with: Vec<BodyId> = Vec::new();
        for id in ids.iter().take(64) {
            let Some(b) = st.bodies.iter().find(|b| b.id == *id) else {
                continue;
            };
            if b.solid.face_count() > 3000 {
                continue;
            }
            if let Ok(near) = b.solid.near_faces(REPAIR_TOLERANCE) {
                if !near.is_empty() {
                    found.push((b.name.clone(), near.iter().map(|n| n.moved).fold(0.0, f64::max)));
                    with.push(*id);
                }
            }
        }
        if found.is_empty() {
            return e;
        }
        // the repair is offered only when it helps: the faces are repaired and the operation is made again here; when it still fails (the cause is
        // elsewhere, a thread say), the error stays as it was
        let repair = Job {
            command: Command::RepairFaces {
                bodies: with.clone(),
                tolerance: REPAIR_TOLERANCE,
                then: None,
            },
            base: self.base.clone(),
            base_revision: self.base_revision,
            next_id: self.next_id,
        };
        let helps = repair.compute_checked().is_ok_and(|c| {
            Job {
                command: self.command.clone(),
                base: Arc::new(c.state),
                base_revision: self.base_revision,
                next_id: self.next_id,
            }
            .compute_checked()
            .is_ok()
        });
        if !helps {
            return e;
        }
        let names: Vec<String> = found.iter().map(|f| format!("'{}'", f.0)).collect();
        let apart = found.iter().map(|f| f.1).fold(0.0, f64::max);
        DocError::NearFaces {
            text: format!("{e}; {}", near_faces_text(&names.join(", "), apart)),
            fix: Box::new(Command::RepairFaces {
                bodies: with,
                tolerance: REPAIR_TOLERANCE,
                then: Some(Box::new(self.command.clone())),
            }),
        }
    }

    fn compute_checked(&self) -> Result<Computed, DocError> {
        TOOL_LOG.with(|l| l.borrow_mut().clear());
        SWALLOWED.with(|s| s.borrow_mut().clear());
        threadcut::clear_dropped();
        let mut c = self.compute_command()?;
        // the bodies a cut left whole because they lay inside it (D178), only those that are still there
        c.swallowed = SWALLOWED
            .with(|s| std::mem::take(&mut *s.borrow_mut()))
            .into_iter()
            .filter(|id| c.state.bodies.iter().any(|b| b.id == *id))
            .collect();
        let log: Vec<(BodyId, Solid, BooleanOp)> = TOOL_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        // a pull of a face of a body that patterns cut from or add to: the pull is made on the body as it was before the pattern, and the pattern is made
        // again (the holes keep their distances to the edges)
        let link_command = matches!(
            self.command,
            Command::AddLink { .. }
                | Command::AddFeatureLink { .. }
                | Command::EditLink { .. }
                | Command::EditLinkFill { .. }
                | Command::Unlink { .. }
                | Command::DeleteLink { .. }
                // deleting a body that a link made (a shelled body, a copy of a pattern) takes the link away and needs no unlink first
                | Command::DeleteBody { .. }
        );
        if !link_command {
            // a body that links work on may be moved or turned (the links go with it) and may get material added or removed (the links keep it); every other
            // edit of such a body is refused below
            let mut allowed: std::collections::HashSet<BodyId> = std::collections::HashSet::new();
            if let Command::Move {
                bodies,
                translation,
                pivot,
                axis,
                angle,
                copy: false,
            } = &self.command
            {
                let mv = links::Rigid {
                    translation: *translation,
                    pivot: *pivot,
                    axis: *axis,
                    angle: *angle,
                };
                allowed.extend(links::follow_move(&self.base, &mut c.state, bodies, &mv));
            }
            if matches!(
                self.command,
                Command::PullRegion { .. }
                    | Command::Combine { .. }
                    | Command::Revolve { .. }
                    | Command::RevolveFace { .. }
                    | Command::Sweep { .. }
                    | Command::Loft { .. }
            ) {
                allowed.extend(links::keep_material_edits(&self.base, &mut c.state, &log));
            }
            // a round or a chamfer: the link keeps the material it took off (and added)
            match &self.command {
                Command::FilletEdges { body, .. } | Command::FilletEdgesFit { body, .. } => {
                    allowed.extend(links::keep_shape_edit(&self.base, &mut c.state, *body));
                }
                _ => {}
            }
            if let Some((link, link_name, body, body_name)) =
                links::derived_edit(&self.base, &c.state, &allowed)
            {
                if let Some(c2) = self.pull_through_link()? {
                    c = c2;
                } else {
                    return Err(DocError::Derived {
                        link,
                        link_name,
                        body,
                        body_name,
                    });
                }
            }
        }
        let mut next = self.next_id.max(
            c.state
                .bodies
                .iter()
                .map(|b| b.id)
                .chain(c.state.sketches.iter().map(|s| s.id))
                .chain(c.state.curves.iter().map(|s| s.id))
                .chain(c.state.links.iter().map(|l| l.id))
                .chain(c.state.groups.iter().map(|g| g.id))
                .max()
                .unwrap_or(0)
                + 1,
        );
        anchor::refresh(&mut c.state);
        let notes = links::refresh(&mut c.state, &mut next);
        refresh_features(&mut c.state);
        // the bodies that were made by this step have the material of the document
        if let Some(m) = c.state.material.clone() {
            for b in c.state.bodies.iter_mut().filter(|b| b.material.is_none()) {
                b.material = Some(m.clone());
            }
        }
        self.refuse_open_results(&c.state)?;
        if !notes.is_empty() {
            let text = notes.join("; ");
            c.notice = Some(match c.notice.take() {
                Some(n) => format!("{n}; {text}"),
                None => text,
            });
        }
        Ok(c)
    }

    /// The pairs of bodies of a merge that have a gap (a distance above a micron and up to a millimetre), with the gap, for the message of a merge that was refused: 'A' and 'B' 0.10 mm, ... (at most eight, the time is limited).
    fn gap_pairs(&self) -> String {
        let Command::Combine { .. } = &self.command else {
            return String::new();
        };
        // the tools that needed a tolerance to join what they touch: the pair and the tolerance (the gap is at most that, and the tolerance of the edges of the result about the gap)
        let mut records: Vec<MergeGap> = MERGE_GAPS.with(|g| g.borrow().clone());
        records.sort_by(|a, b| b.2.total_cmp(&a.2));
        let count = records.len();
        let started = std::time::Instant::now();
        let mut text: Vec<String> = Vec::new();
        for (tool, target, tolerance, tool_solid, target_solid) in records.iter().take(8) {
            // the gap itself (the exact distance of the tool from what it was joined to), when there is time for it; else the tolerance that the merge needed
            let gap = if started.elapsed().as_secs_f64() < 20.0 {
                tool_solid.distance_to(target_solid).ok().filter(|d| *d > 1e-6)
            } else {
                None
            };
            text.push(match gap {
                Some(d) => format!("'{tool}' and '{target}' {} mm", fmt_gap(d)),
                None => format!(
                    "'{tool}' and '{target}' (a tolerance of {} mm was needed)",
                    fmt_gap(*tolerance)
                ),
            });
        }
        if count > text.len() {
            text.push(format!("and {} more", count - text.len()));
        }
        text.join(", ")
    }

    /// The result of an operation must be a closed solid: every body that the command made new is meshed, and a surface that cannot be meshed without gaps is refused (0.4.2, D).
    /// The kernel finds such a body valid (a shell with a wall almost as thick as the largest one that fits is one), but it cannot be exported or measured, and its volume and
    /// mass cannot be trusted. Bodies of very many faces are not meshed here (the window makes their meshes anyway), nor are the commands that only move, name or colour.
    fn refuse_open_results(&self, state: &State) -> Result<(), DocError> {
        const MAX_FACES: usize = 1500;
        if !matches!(
            self.command,
            Command::PullFace { .. }
                | Command::PullEach { .. }
                | Command::PullMany { .. }
                | Command::PullRegion { .. }
                | Command::FilletEdges { .. }
                | Command::FilletEdgesFit { .. }
                | Command::EditBlend { .. }
                | Command::ChamferAngled { .. }
                | Command::EditChamfer { .. }
                | Command::Combine { .. }
                | Command::Sweep { .. }
                | Command::Revolve { .. }
                | Command::RevolveFace { .. }
                | Command::Loft { .. }
                | Command::AddLink { .. }
                | Command::AddFeatureLink { .. }
                | Command::EditLink { .. }
                | Command::EditLinkFill { .. }
                | Command::RepairFaces { .. }
        ) {
            return Ok(());
        }
        for b in &state.bodies {
            let is_new = !self
                .base
                .bodies
                .iter()
                .any(|o| o.id == b.id && o.solid.is_same_solid(&b.solid));
            if !is_new || b.solid.face_count() > MAX_FACES {
                continue;
            }
            match b.solid.mesh_gaps() {
                Ok(0) | Err(KernelError::Cancelled) => {}
                Ok(open) => {
                    // a merge of several bodies: which pairs have a gap and how big (the likely cause of the open edges)
                    let gaps = self.gap_pairs();
                    let message = if gaps.is_empty() {
                        format!(
                            "The result is not a closed solid: the surface of the body '{}' has gaps when it is meshed ({open} open edges), so nothing was changed. A wall that is almost as thick as the largest one that fits, or a detail smaller than the wall, often causes this: try a smaller value",
                            b.name
                        )
                    } else {
                        format!(
                            "The result is not a closed solid: the surface of the body '{}' has gaps when it is meshed ({open} open edges), so nothing was changed. The pairs that do not touch exactly (a clearance, or a modelling inaccuracy): {gaps}. Close the gaps (move one body by the gap), or merge those bodies with a `tolerance` at least as large as the gap",
                            b.name
                        )
                    };
                    return Err(KernelError::Invalid(message).into());
                }
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// A pull of a flat face of the body that a pattern cuts from or adds to (a plate with holes): the same pull is made on the body as it was before the
    /// pattern (the face is found by its plane), and the link calculates its pieces again. `None` for anything else (the edit is refused as a hand edit
    /// of a derived body).
    fn pull_through_link(&self) -> Result<Option<Computed>, DocError> {
        let Command::PullFace {
            body,
            face,
            distance,
            mode,
        } = &self.command
        else {
            return Ok(None);
        };
        let st = &*self.base;
        let Some(link) = st.links.iter().find(|l| {
            !l.kind.generates()
                && l.base.is_some()
                && l.results == [*body]
                && l.kind.mode().target() == Some(*body)
        }) else {
            return Ok(None);
        };
        let (Some(base), Some(b)) = (&link.base, st.bodies.iter().find(|b| b.id == *body)) else {
            return Ok(None);
        };
        let Ok(fi) = b.solid.face_info(*face) else {
            return Ok(None);
        };
        if fi.kind != rolidium_kernel::FaceKind::Plane {
            return Ok(None);
        }
        let n = fi.normal.normalize();
        // a pattern that follows a rectangle cannot follow a change of the thickness at the rectangle (the tools would no longer reach through)
        if let Some(rule) = &link.fill {
            if let Ok(g) = links::rect_of_rule(st, link.base.as_ref(), &rule.rect) {
                if g.n.cross(n).length() < 1e-6 {
                    return Ok(None);
                }
            }
        }
        let mut best: Option<(f64, FaceId)> = None;
        for f in base.faces() {
            let Ok(i) = base.face_info(f) else { continue };
            if i.kind != rolidium_kernel::FaceKind::Plane
                || i.normal.normalize().dot(n) < 1.0 - 1e-6
                || (i.origin - fi.origin).dot(n).abs() > 1e-5
            {
                continue;
            }
            let d = (i.area - fi.area).abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, f));
            }
        }
        let Some((_, face_b)) = best else {
            return Ok(None);
        };
        let mut st2 = st.clone();
        if let Some(bb) = st2.bodies.iter_mut().find(|x| x.id == *body) {
            bb.solid = base.clone();
        }
        let job = Job {
            command: Command::PullFace {
                body: *body,
                face: face_b,
                distance: *distance,
                mode: *mode,
            },
            base: Arc::new(st2),
            base_revision: self.base_revision,
            next_id: self.next_id,
        };
        let mut c = job.compute_command()?;
        let new_base = c
            .state
            .bodies
            .iter()
            .find(|x| x.id == *body)
            .map(|x| x.solid.clone())
            .ok_or(DocError::NoSuchBody)?;
        let lid = link.id;
        for l in c.state.links.iter_mut().filter(|l| l.id == lid) {
            l.base = Some(new_base.clone());
            // the pieces are made again from the new body
            l.seen = Vec::new();
        }
        Ok(Some(c))
    }

    fn compute_command(&self) -> Result<Computed, DocError> {
        let mut c = self.compute_command_bare()?;
        // R3-6: a number of the other sign in a mode chosen by hand is taken without its sign; the status line says so
        if let Some(t) = self.sign_ignored() {
            c.notice = Some(match c.notice.take() {
                Some(n) => format!("{t}; {n}"),
                None => t,
            });
        }
        Ok(c)
    }

    /// The notice of a pull in Add, New or Remove chosen by hand whose distance was given with the other sign (R3-6): the mode decides the direction and the
    /// sign is not used (-15 in Add adds 15). `None` when the sign was used: in Auto, for a round face (its diameter changes by the signed distance), for a
    /// region on a free plane or filled, and for a region in Add pulled along the body (a rib beside it, D172).
    fn sign_ignored(&self) -> Option<String> {
        let (asked, mode, applied) = match &self.command {
            Command::PullFace {
                body,
                face,
                distance,
                mode,
            } => {
                let b = self.base.bodies.iter().find(|b| b.id == *body)?;
                let flat = b
                    .solid
                    .face_info(*face)
                    .is_ok_and(|i| i.kind == rolidium_kernel::FaceKind::Plane);
                let loft_end =
                    endface::end_face_of(&self.base, *body, *face).is_some_and(|e| e.kind == EndKind::Loft);
                if !flat && !loft_end {
                    return None;
                }
                (*distance, *mode, mode.apply(*distance))
            }
            Command::PullRegion {
                sketch,
                region,
                distance,
                mode,
            } => {
                let sd = self.base.sketches.iter().find(|s| s.id == *sketch)?;
                if sd.target.is_none() || sd.fill {
                    return None;
                }
                let regs = sd.sketch.regions();
                let reg = regs.get(*region)?;
                (
                    *distance,
                    *mode,
                    mode.apply_region(*distance, || region_runs_beside(&self.base, sd, reg)),
                )
            }
            _ => return None,
        };
        // the sign was dropped only where the distance applied runs against the one asked for
        let dropped = asked * applied < 0.0;
        if mode == PullMode::Auto || !dropped {
            return None;
        }
        let by = sign_free_number(applied.abs());
        Some(match mode {
            PullMode::Cut => format!("In the mode Remove the sign is not used: removed {by} mm"),
            PullMode::New => format!("In the mode New body the sign is not used: pulled out by {by} mm"),
            _ => format!("In the mode Add the sign is not used: added {by} mm"),
        })
    }

    fn compute_command_bare(&self) -> Result<Computed, DocError> {
        let mut st: State = (*self.base).clone();
        match &self.command {
            Command::AlignSketch {
                sketch,
                entities,
                bodies,
                then,
            } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let (n, plane) = align::align_sketch_in(&mut st, idx, entities, bodies);
                let text = align_text(n, plane);
                match then {
                    None => {
                        let mut c = self.done(st, "Align to the edges");
                        c.notice = Some(text);
                        Ok(c)
                    }
                    Some(cmd) => {
                        let mut c = self.then_on(st, (**cmd).clone())?;
                        c.notice = Some(match c.notice.take() {
                            Some(t) => format!("{text}. {t}"),
                            None => text,
                        });
                        Ok(c)
                    }
                }
            }
            Command::AlignBody { body, target, then } => {
                let tool = st
                    .bodies
                    .iter()
                    .position(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let tgt = st
                    .bodies
                    .iter()
                    .find(|b| b.id == *target)
                    .ok_or(DocError::NoSuchBody)?;
                let (tgt_solid, tgt_name) = (tgt.solid.clone(), tgt.name.clone());
                let text = match align::align_body(&st.bodies[tool].solid, &tgt_solid)? {
                    Some(s) => {
                        st.bodies[tool].solid = s;
                        format!(
                            "'{}' was aligned to the round faces of '{}'",
                            st.bodies[tool].name, tgt_name
                        )
                    }
                    None => "Nothing to align: no round face lies less than 0.05 mm off".to_string(),
                };
                match then {
                    None => {
                        let mut c = self.done(st, "Align to the faces");
                        c.notice = Some(text);
                        Ok(c)
                    }
                    Some(cmd) => {
                        let mut c = self.then_on(st, (**cmd).clone())?;
                        c.notice = Some(match c.notice.take() {
                            Some(t) => format!("{text}. {t}"),
                            None => text,
                        });
                        Ok(c)
                    }
                }
            }
            Command::RepairFaces {
                bodies,
                tolerance,
                then,
            } => {
                let mut done: Vec<String> = Vec::new();
                for id in bodies {
                    let pos = st
                        .bodies
                        .iter()
                        .position(|b| b.id == *id)
                        .ok_or(DocError::NoSuchBody)?;
                    let Some(r) = st.bodies[pos].solid.repair_near_faces(*tolerance)? else {
                        continue;
                    };
                    let b = &mut st.bodies[pos];
                    remap_features(&mut b.features, &r.result.history);
                    b.solid = r.result.solid;
                    done.push(repair_text(&b.name, r.faces, r.moved, r.volume_change));
                }
                if done.is_empty() {
                    let names: Vec<String> = st
                        .bodies
                        .iter()
                        .filter(|b| bodies.contains(&b.id))
                        .map(|b| format!("'{}'", b.name))
                        .collect();
                    return Err(KernelError::Invalid(format!(
                        "Nothing to repair: no faces of {} nearly coincide (within {} mm)",
                        names.join(", "),
                        fmt_tolerance(*tolerance)
                    ))
                    .into());
                }
                let text = done.join("; ");
                match then {
                    None => {
                        let mut c = self.done(st, "Repair faces");
                        c.touched_body = bodies.first().copied();
                        c.notice = Some(text);
                        Ok(c)
                    }
                    Some(cmd) => match self.then_on(st.clone(), (**cmd).clone()) {
                        Ok(mut c) => {
                            c.notice = Some(match c.notice.take() {
                                Some(t) => format!("{text}; {t}"),
                                None => text,
                            });
                            Ok(c)
                        }
                        // the repair stays when the operation still fails: it says why
                        Err(DocError::Kernel(KernelError::Cancelled)) => Err(KernelError::Cancelled.into()),
                        Err(e) => {
                            let mut c = self.done(st, "Repair faces");
                            c.touched_body = bodies.first().copied();
                            c.notice = Some(format!("{text}; the operation still failed: {e}"));
                            Ok(c)
                        }
                    },
                }
            }
            // made by `compute` on the state before the last step; reached only by a nested command
            Command::ReplaceLast { command, .. } => self.then_on(st, (**command).clone()),
            Command::DeleteSwallowed { bodies, join_undo } => {
                let names: Vec<String> = st
                    .bodies
                    .iter()
                    .filter(|b| bodies.contains(&b.id))
                    .map(|b| format!("'{}'", b.name))
                    .collect();
                if names.is_empty() {
                    return Err(DocError::NoSuchBody);
                }
                st.bodies.retain(|b| !bodies.contains(&b.id));
                for s in st
                    .sketches
                    .iter_mut()
                    .filter(|s| s.target.is_some_and(|t| bodies.contains(&t)))
                {
                    s.target = None;
                }
                let mut c = self.done(st, "Delete body");
                c.notice = Some(if *join_undo {
                    format!(
                        "Deleted also {} (Ctrl+Z brings back the cut and the body)",
                        names.join(", ")
                    )
                } else {
                    format!("Deleted {} (Ctrl+Z brings it back)", names.join(", "))
                });
                c.join_undo = *join_undo;
                Ok(c)
            }
            Command::AddBox { name, min, max } => {
                let solid = Solid::cuboid(*min, *max)?;
                st.body_counter += 1;
                let name = if name.is_empty() {
                    auto_name(&st, &solid, "Box")
                } else {
                    name.clone()
                };
                st.bodies.push(Body {
                    id: self.next_id,
                    name,
                    solid,
                    color: [0.72, 0.76, 0.82],
                    visible: true,
                    features: Vec::new(),
                    material: None,
                });
                let mut c = self.done(st, "Add box");
                c.touched_body = Some(self.next_id);
                Ok(c)
            }
            Command::PullFace {
                body,
                face,
                distance,
                mode,
            } => {
                // an end of a loft is the sketch of its profile: pulling it moves the sketch along the normal, and the loft follows
                if let Some(ef) = endface::end_face_of(&st, *body, *face) {
                    if ef.kind == EndKind::Loft {
                        let n = endface::outward_normal(&st, *body, *face).ok_or(DocError::NoSuchBody)?;
                        let d = mode.apply(*distance);
                        if !d.is_finite() || d.abs() < 1e-6 {
                            return Err(KernelError::ZeroDistance.into());
                        }
                        let sd = st
                            .sketches
                            .iter_mut()
                            .find(|s| s.id == ef.sketch)
                            .ok_or(DocError::NoSuchSketch)?;
                        sd.plane.origin += n * d;
                        let mut c = self.done(st, "Pull end face");
                        c.touched_body = Some(*body);
                        return Ok(c);
                    }
                }
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                // a round face is not pulled flat: the diameter of a hole or a pin, or the size of a round changes
                if b.solid
                    .face_info(*face)
                    .is_ok_and(|i| i.kind != rolidium_kernel::FaceKind::Plane)
                {
                    return self.pull_round(st, *body, *face, *distance);
                }
                let dist = mode.apply(*distance);
                // R3-5: the pull made again with its tool 0.001 mm larger or smaller (the border of the face lies on a face of a thread, see `retry_off_thread`);
                // what it removed or added is checked against the tool as a cut is (R3-2)
                let grow = threadcut::tool_grow();
                if grow != 0.0 && *mode != PullMode::New {
                    let before = b.solid.volume()?;
                    let (r, tool_volume) = b.solid.pull_face_grown(*face, dist, grow)?;
                    let changed = (r.solid.volume()? - before).abs();
                    if changed > tool_volume + over_tool(before, tool_volume) {
                        return Err(KernelError::Invalid(
                            "the pull did not change the solid as expected".into(),
                        )
                        .into());
                    }
                    remap_features(&mut b.features, &r.history);
                    b.solid = r.solid;
                    let mut c = self.done(st, "Pull");
                    c.history = Some((*body, r.history));
                    c.touched_body = Some(*body);
                    return Ok(c);
                }
                // a face pulled as a body of its own: what the pull adds is cut out of the pulled body and becomes a new body, the body stays as it was
                if *mode == PullMode::New {
                    let pulled = b.solid.pull_face(*face, dist)?;
                    let added = pulled.solid.boolean(&b.solid, BooleanOp::Cut)?.solid;
                    let id = self.next_id;
                    st.body_counter += 1;
                    let auto = auto_name(&st, &added, "Extrusion");
                    st.bodies.push(Body {
                        id,
                        name: auto,
                        solid: added,
                        color: [0.72, 0.76, 0.82],
                        visible: true,
                        features: Vec::new(),
                        material: None,
                    });
                    let mut c = self.done(st, "Pull");
                    c.touched_body = Some(id);
                    return Ok(c);
                }
                let mut notice = None;
                let asked = b.solid.face_info(*face)?.area * dist;
                let changed = |r: rolidium_kernel::Result<rolidium_kernel::OpResult>| {
                    b.solid.pull_that_changed(asked, r?)
                };
                let r = match b.solid.pull_face(*face, dist) {
                    Ok(r) => r,
                    // the rounds next to the wall cannot be made again after the pull: the wall is moved without them, and that is said
                    Err(e) => match changed(b.solid.pull_face_dropping_blends(*face, dist)) {
                        Ok(r) => {
                            notice = Some(
                                "The round next to the wall could not be kept at the new place, so the wall was moved without it".to_string(),
                            );
                            r
                        }
                        // the rounds cannot even be taken out cleanly: the wall is pulled as it is, the rounds next to it are not followed
                        Err(_) => match changed(b.solid.pull_face_plain(*face, dist)) {
                            Ok(r) => {
                                notice = Some(
                                    "The rounds next to the wall could not be kept, so the wall was pulled without following them".to_string(),
                                );
                                r
                            }
                            Err(_) => return Err(e.into()),
                        },
                    },
                };
                remap_features(&mut b.features, &r.history);
                b.solid = r.solid;
                let mut c = self.done(st, "Pull");
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                c.notice = notice;
                Ok(c)
            }
            Command::PullMany {
                items,
                distance,
                mode,
            } => {
                let each: Vec<(PullItem, f64)> = items.iter().map(|it| (*it, *distance)).collect();
                if let Some(e) = self.regions_near_miss(&st, &each) {
                    return Err(e);
                }
                self.pull_many(st, items, &vec![*distance; items.len()], *mode, false)
            }
            Command::PullEach { items, mode } => {
                // the regions pulled "up to" a target too (D178: the pull up to a tube of a circle off its axis lost volume)
                if let Some(e) = self.regions_near_miss(&st, items) {
                    return Err(e);
                }
                let (its, ds): (Vec<PullItem>, Vec<f64>) = items.iter().cloned().unzip();
                self.pull_many(st, &its, &ds, *mode, true)
            }
            Command::FillLoop { body, edges } => {
                let b = st
                    .bodies
                    .iter()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let ids: Vec<rolidium_kernel::EdgeId> =
                    edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
                let lp = b
                    .solid
                    .planar_loop(&ids)
                    .map_err(|e| KernelError::Invalid(e.message().into()))?;
                let plane = PlaneDef::from_face(lp.origin, lp.normal);
                let mut sketch = Sketch::new();
                for e in &lp.edges {
                    sketch.add(loop_edge_entity(&plane, e)?)?;
                }
                if sketch.regions().is_empty() {
                    return Err(
                        KernelError::Invalid(rolidium_kernel::LoopError::NotClosed.message().into()).into(),
                    );
                }
                st.sketch_counter += 1;
                st.sketches.push(SketchDoc {
                    id: self.next_id,
                    name: format!("{} {}", name_word("Fill"), st.sketch_counter),
                    plane,
                    target: Some(*body),
                    sketch,
                    visible: true,
                    fill: true,
                    anchor: None,
                });
                let mut c = self.done(st, "Fill");
                c.created_sketch = Some(self.next_id);
                Ok(c)
            }
            Command::FillCurve { curve } => {
                let cd = st
                    .curves
                    .iter()
                    .find(|c| c.id == *curve)
                    .ok_or(DocError::NoSuchCurve)?;
                let curves::CurveDef::Polyline { points, .. } = &cd.def else {
                    return Err(KernelError::Invalid(
                        "Only a line made of straight pieces can be filled".into(),
                    )
                    .into());
                };
                let closed = points.len() >= 4 && points[0].distance(points[points.len() - 1]) < 1e-6;
                if !closed {
                    return Err(
                        KernelError::Invalid(rolidium_kernel::LoopError::NotClosed.message().into()).into(),
                    );
                }
                let pts = &points[..points.len() - 1];
                // the plane: the Newell normal of the polygon
                let mut n = DVec3::ZERO;
                for (i, a) in pts.iter().enumerate() {
                    let b = pts[(i + 1) % pts.len()];
                    n += DVec3::new(
                        (a.y - b.y) * (a.z + b.z),
                        (a.z - b.z) * (a.x + b.x),
                        (a.x - b.x) * (a.y + b.y),
                    );
                }
                if n.length() < 1e-9 {
                    return Err(
                        KernelError::Invalid(rolidium_kernel::LoopError::NotClosed.message().into()).into(),
                    );
                }
                let n = n.normalize();
                let n = if n.z < -1e-9
                    || (n.z.abs() <= 1e-9 && (n.y < -1e-9 || (n.y.abs() <= 1e-9 && n.x < 0.0)))
                {
                    -n
                } else {
                    n
                };
                let scale = pts.iter().map(|p| p.length()).fold(1.0, f64::max);
                if pts.iter().any(|p| (*p - pts[0]).dot(n).abs() > 1e-6 * scale) {
                    return Err(
                        KernelError::Invalid(rolidium_kernel::LoopError::NotPlanar.message().into()).into(),
                    );
                }
                let plane = PlaneDef::from_face(pts[0], n);
                let mut sketch = Sketch::new();
                for (i, a) in pts.iter().enumerate() {
                    let b = pts[(i + 1) % pts.len()];
                    sketch.add(Entity::Line {
                        a: plane.to_2d(*a),
                        b: plane.to_2d(b),
                    })?;
                }
                if sketch.regions().is_empty() {
                    return Err(
                        KernelError::Invalid(rolidium_kernel::LoopError::NotClosed.message().into()).into(),
                    );
                }
                st.sketch_counter += 1;
                st.sketches.push(SketchDoc {
                    id: self.next_id,
                    name: format!("{} {}", name_word("Fill"), st.sketch_counter),
                    plane,
                    target: None,
                    sketch,
                    visible: true,
                    fill: false,
                    anchor: None,
                });
                let mut c = self.done(st, "Fill");
                c.created_sketch = Some(self.next_id);
                Ok(c)
            }
            Command::JoinEnds {
                sketch,
                entities,
                max_gap,
            } => {
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                if !(max_gap.is_finite() && *max_gap > 0.0) {
                    return Err(
                        KernelError::Invalid("The largest gap must be a positive number".into()).into(),
                    );
                }
                let chosen: Vec<_> = sk
                    .sketch
                    .entities()
                    .iter()
                    .filter(|(id, _)| entities.is_empty() || entities.contains(id))
                    .copied()
                    .collect();
                let plan = rolidium_sketch::join::plan_join(&chosen, *max_gap);
                if plan.joined() == 0 {
                    return Err(KernelError::Invalid(
                        "There is nothing to join: no two free ends are within the largest gap".into(),
                    )
                    .into());
                }
                for (id, e) in &plan.replaced {
                    sk.sketch.replace(*id, *e)?;
                }
                for (a, b) in &plan.bridges {
                    sk.sketch.add(Entity::Line { a: *a, b: *b })?;
                }
                Ok(self.done(st, "Join ends"))
            }
            Command::JoinCurves { curves, max_gap } => {
                use rolidium_sketch::join::{pair_ends, WELD_BELOW};
                if !(max_gap.is_finite() && *max_gap > 0.0) {
                    return Err(
                        KernelError::Invalid("The largest gap must be a positive number".into()).into(),
                    );
                }
                // the working lines: (curve id, points, radius); only open polylines that were asked for
                let mut work: Vec<Option<(CurveId, Vec<DVec3>, f64)>> = Vec::new();
                for c in &st.curves {
                    if !(curves.is_empty() || curves.contains(&c.id)) {
                        continue;
                    }
                    if let curves::CurveDef::Polyline { points, radius } = &c.def {
                        if points.len() >= 2
                            && points[0].distance(points[points.len() - 1]) > rolidium_sketch::join::TOUCH
                        {
                            work.push(Some((c.id, points.clone(), *radius)));
                        }
                    }
                }
                let mut ends: Vec<(usize, DVec3)> = Vec::new();
                for (i, w) in work.iter().enumerate() {
                    if let Some((_, pts, _)) = w {
                        ends.push((i, pts[0]));
                        ends.push((i, pts[pts.len() - 1]));
                    }
                }
                let (pairs, _) = pair_ends(&ends, *max_gap);
                if pairs.is_empty() {
                    return Err(KernelError::Invalid(
                        "There is nothing to join: no two free ends are within the largest gap".into(),
                    )
                    .into());
                }
                let mut changed: std::collections::HashSet<CurveId> = Default::default();
                let mut removed: Vec<CurveId> = Vec::new();
                for p in &pairs {
                    let (pa, pb) = (ends[p.a].1, ends[p.b].1);
                    let find =
                        |work: &Vec<Option<(CurveId, Vec<DVec3>, f64)>>, q: DVec3| -> Option<(usize, bool)> {
                            work.iter().enumerate().find_map(|(i, w)| {
                                let (_, pts, _) = w.as_ref()?;
                                if pts[0].distance(q) < 1e-9 {
                                    Some((i, true))
                                } else if pts[pts.len() - 1].distance(q) < 1e-9 {
                                    Some((i, false))
                                } else {
                                    None
                                }
                            })
                        };
                    let (Some((i, a_first)), Some((j, b_first))) = (find(&work, pa), find(&work, pb)) else {
                        continue;
                    };
                    let weld = p.gap < WELD_BELOW;
                    let mid = (pa + pb) * 0.5;
                    if i == j {
                        // the two ends of one line: it closes
                        if let Some((id, pts, _)) = work[i].as_mut() {
                            if weld {
                                let n = pts.len();
                                pts[0] = mid;
                                pts[n - 1] = mid;
                            } else {
                                let first = pts[0];
                                pts.push(first);
                            }
                            changed.insert(*id);
                        }
                        continue;
                    }
                    let (Some((ida, mut pa_pts, ra)), Some((idb, mut pb_pts, _))) =
                        (work[i].take(), work[j].take())
                    else {
                        continue;
                    };
                    // the line i ends at pa, the line j starts at pb
                    if a_first {
                        pa_pts.reverse();
                    }
                    if !b_first {
                        pb_pts.reverse();
                    }
                    if weld {
                        let n = pa_pts.len();
                        pa_pts[n - 1] = mid;
                        pb_pts[0] = mid;
                        pa_pts.pop();
                    }
                    pa_pts.extend(pb_pts);
                    work[i] = Some((ida, pa_pts, ra));
                    changed.insert(ida);
                    removed.push(idb);
                    changed.remove(&idb);
                }
                for w in work.into_iter().flatten() {
                    if changed.contains(&w.0) {
                        if let Some(c) = st.curves.iter_mut().find(|c| c.id == w.0) {
                            c.def = curves::CurveDef::Polyline {
                                points: w.1,
                                radius: w.2,
                            };
                        }
                    }
                }
                st.curves.retain(|c| !removed.contains(&c.id));
                Ok(self.done(st, "Join ends"))
            }
            Command::AddEntity { .. }
            | Command::AddEntities { .. }
            | Command::AddSmooth { .. }
            | Command::AddShapes { .. } => {
                use rolidium_sketch::ShapeCopy;
                let single = |e: &Entity| ShapeCopy {
                    pieces: vec![*e],
                    smooth: vec![false],
                };
                // every shape with its pieces: a smooth curve is one shape (D168)
                let (target, shapes): (&SketchTarget, Vec<ShapeCopy>) = match &self.command {
                    Command::AddEntity { target, entity } => (target, vec![single(entity)]),
                    Command::AddEntities { target, entities } => {
                        (target, entities.iter().map(single).collect())
                    }
                    Command::AddSmooth { target, entities } => (
                        target,
                        vec![ShapeCopy {
                            pieces: entities.clone(),
                            smooth: vec![true; entities.len()],
                        }],
                    ),
                    Command::AddShapes { target, shapes } => (target, shapes.clone()),
                    _ => unreachable!(),
                };
                let paste = matches!(self.command, Command::AddShapes { .. });
                if shapes.iter().all(|s| s.pieces.is_empty()) {
                    return Err(KernelError::Invalid("Nothing to draw".into()).into());
                }
                for e in shapes.iter().flat_map(|s| s.pieces.iter()) {
                    e.validate()?;
                }
                let mut created = None;
                let id = match target {
                    SketchTarget::Existing(id) => *id,
                    SketchTarget::New { plane, body } => {
                        st.sketch_counter += 1;
                        st.sketches.push(SketchDoc {
                            id: self.next_id,
                            name: format!("{} {}", name_word("Sketch"), st.sketch_counter),
                            plane: *plane,
                            target: *body,
                            sketch: Sketch::new(),
                            visible: true,
                            fill: false,
                            anchor: None,
                        });
                        created = Some(self.next_id);
                        self.next_id
                    }
                    SketchTarget::Anchored { anchor } => {
                        let def = st
                            .curves
                            .iter()
                            .find(|c| c.id == anchor.curve)
                            .ok_or(DocError::NoSuchCurve)?
                            .def
                            .clone();
                        let plane =
                            EndFrame::of(&def, anchor.end)?
                                .plane(&anchor.plane)
                                .ok_or_else(|| {
                                    KernelError::Invalid(
                                        "That plane does not exist at this end of the curve".into(),
                                    )
                                })?;
                        st.sketch_counter += 1;
                        st.sketches.push(SketchDoc {
                            id: self.next_id,
                            name: format!("{} {}", name_word("Sketch"), st.sketch_counter),
                            plane,
                            target: None,
                            sketch: Sketch::new(),
                            visible: true,
                            fill: false,
                            anchor: Some(anchor.clone()),
                        });
                        created = Some(self.next_id);
                        self.next_id
                    }
                };
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or(DocError::NoSuchSketch)?;
                let made = sk.sketch.paste_shapes(&shapes)?;
                let mut c = self.done(st, if paste { "Add shapes" } else { "Draw" });
                c.created_sketch = created;
                c.created_entities = made;
                Ok(c)
            }
            Command::TransformEntities {
                sketch,
                entities,
                delta,
                angle,
                pivot,
            } => {
                if !(delta.is_finite() && angle.is_finite() && pivot.is_finite()) {
                    return Err(SketchError::NotFinite.into());
                }
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                if entities.is_empty() || entities.iter().any(|e| sk.sketch.entity(*e).is_none()) {
                    return Err(SketchError::NoSuchEntity.into());
                }
                let moved = sk.sketch.transform(entities, *delta, *angle, *pivot)?;
                let label = if *angle != 0.0 {
                    "Turn shapes"
                } else {
                    "Move shapes"
                };
                let mut c = self.done(st, label);
                c.created_entities = moved;
                Ok(c)
            }
            Command::PullRegion {
                sketch,
                region,
                distance,
                mode,
            } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let regions = st.sketches[idx].sketch.regions();
                let reg = regions.get(*region).ok_or(DocError::NoSuchRegion)?;
                let plane = st.sketches[idx].plane;
                let target = st.sketches[idx].target;
                // R3-4: made again with the tool moved off a face of a thread (see `Job::retry_off_thread`)
                let grow = threadcut::tool_grow();
                let profile = if grow != 0.0 {
                    region_profile(&threadcut::grown_region(reg, grow)?)
                } else {
                    region_profile(reg)
                };
                let fill = st.sketches[idx].fill;
                // a filled region keeps the sign of the distance (outwards adds a plug, inwards fills the hole); no cutting
                let distance = &(if target.is_some() && !fill {
                    mode.apply_region(*distance, || region_runs_beside(&st, &st.sketches[idx], reg))
                } else {
                    *distance
                });
                if !distance.is_finite() || distance.abs() < 1e-6 {
                    return Err(KernelError::ZeroDistance.into());
                }
                // D178: a circle drawn a hundredth of a millimetre off a round face makes faces that nearly touch: not made blindly, the fix is offered (not for
                // the tool moved off a thread on purpose)
                let near = if grow != 0.0 {
                    Vec::new()
                } else {
                    region_near_misses(&st, idx, reg, *distance)
                };
                if !near.is_empty() {
                    return Err(DocError::NearMiss {
                        text: align::near_miss_text(&near),
                        fix: Box::new(Command::AlignSketch {
                            sketch: *sketch,
                            entities: reg.border_entities.clone(),
                            bodies: align::NearMiss::bodies(&near),
                            then: Some(Box::new(self.command.clone())),
                        }),
                    });
                }
                let tool =
                    Solid::extrude_profile(&profile, plane.origin, plane.normal, plane.x_dir, *distance)?;
                let mut c;
                let mut notice = None;
                let mut split: Vec<(BodyId, Vec<BodyId>)> = Vec::new();
                let mut cut_from: Vec<BodyId> = Vec::new();
                // a sketch on a plane (not on a body) pulled inwards in Auto cuts a pocket where it overlaps a body or a mesh; where it overlaps
                // nothing it is a body of its own as before
                let mut pre_cut = if target.is_none() && *mode == PullMode::Auto && *distance < 0.0 && !fill {
                    self.cut_from_all(&mut st, &tool, &mut split, &mut cut_from)?
                } else {
                    None
                };
                if pre_cut.is_none() {
                    // D178: the pocket met only bodies lying wholly inside it
                    swallowed_refusal(&st)?;
                }
                match target {
                    _ if *mode == PullMode::New => {
                        // a body of its own, whatever it touches
                        let id = self.next_id;
                        st.body_counter += 1;
                        let auto = auto_name(&st, &tool, "Extrusion");
                        st.bodies.push(Body {
                            id,
                            name: auto,
                            solid: tool,
                            color: [0.72, 0.76, 0.82],
                            visible: true,
                            features: Vec::new(),
                            material: None,
                        });
                        c = (id, None);
                    }
                    _ if pre_cut.is_some() => {
                        // pulled inwards in Auto from a plane: a pocket of the pulled depth in what the volume overlaps
                        let (first, n) = pre_cut.take().unwrap_or((BodyId::default(), 0));
                        notice = meshbool::filled_text(n);
                        c = (first, None);
                    }
                    None if *mode == PullMode::Cut => {
                        // cutting: the volume is taken out of every body it overlaps (holes and pockets from a sketch on a plane)
                        let mut found = self.cut_from_all(&mut st, &tool, &mut split, &mut cut_from)?;
                        let mut turned = false;
                        if found.is_none() {
                            // a sketch on a plane of no body: the pull went away from what it should cut, so the other way is tried (the depth is the same)
                            let back = Solid::extrude_profile(
                                &profile,
                                plane.origin,
                                plane.normal,
                                plane.x_dir,
                                -*distance,
                            )?;
                            found = self.cut_from_all(&mut st, &back, &mut split, &mut cut_from)?;
                            turned = found.is_some();
                        }
                        let Some((first, n)) = found else {
                            swallowed_refusal(&st)?;
                            return Err(KernelError::Invalid(threadcut::nothing_text(
                                "There is nothing to remove here: the shape does not overlap any body",
                            ))
                            .into());
                        };
                        notice = meshbool::filled_text(n);
                        if turned {
                            notice = Some(match notice {
                                Some(t) => format!(
                                    "{t}; the pull went away from the body, so it was cut the other way"
                                ),
                                None => "The pull went away from the body, so it was cut the other way"
                                    .to_string(),
                            });
                        }
                        c = (first, None);
                    }
                    None => {
                        // A new volume that touches or overlaps a body belongs to it; it is a body of its own only when it
                        // touches nothing.
                        let touching: Vec<usize> = if *mode == PullMode::Cut {
                            Vec::new()
                        } else {
                            (0..st.bodies.len())
                                .filter(|i| {
                                    st.bodies[*i].solid.may_be_within(&tool, 1e-6)
                                        && st.bodies[*i].solid.distance_to(&tool).is_ok_and(|d| d < 1e-6)
                                })
                                .collect()
                        };
                        if !touching.is_empty() {
                            // the one place where Add joins (D172): every body the volume shares a face with or overlaps becomes one with it
                            let ids: Vec<BodyId> = touching.iter().map(|i| st.bodies[*i].id).collect();
                            let a = join::add_to_bodies(&mut st, &ids, tool, "Extrusion", self.next_id)?;
                            notice = a.notice;
                            c = (a.body, a.history);
                        } else if let Some((mid, n)) = self.pull_on_meshes(&mut st, &tool, false, None)? {
                            notice = meshbool::filled_text(n);
                            c = (mid, None);
                        } else {
                            let id = self.next_id;
                            st.body_counter += 1;
                            let auto = auto_name(&st, &tool, "Extrusion");
                            st.bodies.push(Body {
                                id,
                                name: auto,
                                solid: tool,
                                color: [0.72, 0.76, 0.82],
                                visible: true,
                                features: Vec::new(),
                                material: None,
                            });
                            c = (id, None);
                        }
                    }
                    Some(bid) if st.meshes.iter().any(|m| m.id == bid) => {
                        // a sketch drawn on a wall of a mesh: cut out of the mesh or join to it
                        let cut = !(*distance > 0.0 || fill);
                        match self.pull_on_meshes(&mut st, &tool, cut, Some(bid))? {
                            Some((mid, n)) => {
                                notice = meshbool::filled_text(n);
                                c = (mid, None);
                            }
                            None if cut => {
                                return Err(KernelError::Invalid(
                                    "There is nothing to remove here: the region does not overlap the mesh"
                                        .into(),
                                )
                                .into())
                            }
                            None => {
                                // a volume that only touches the mesh is a body of its own
                                let id = self.next_id;
                                st.body_counter += 1;
                                let auto = auto_name(&st, &tool, "Extrusion");
                                st.bodies.push(Body {
                                    id,
                                    name: auto,
                                    solid: tool,
                                    color: [0.72, 0.76, 0.82],
                                    visible: true,
                                    features: Vec::new(),
                                    material: None,
                                });
                                c = (id, None);
                            }
                        }
                    }
                    Some(bid) => {
                        let bpos = st
                            .bodies
                            .iter()
                            .position(|b| b.id == bid)
                            .ok_or(DocError::TargetGone)?;
                        // Add adds also where it goes in along the body (a rib beside a tube, D172)
                        let op = if *distance > 0.0 || fill || *mode == PullMode::Add {
                            BooleanOp::Fuse
                        } else {
                            BooleanOp::Cut
                        };
                        // Cut removes; Auto removes only what the volume really takes out of the body, and where it takes nothing (a tip beside the body pulled
                        // down along it) it adds, as a pull the other way does (D174)
                        let mut cut_done = false;
                        let mut first_cut = None;
                        if op == BooleanOp::Cut {
                            let tool_volume = tool.volume()?;
                            let mut next = self.next_id;
                            match cut_body(&mut st, bpos, &tool, tool_volume, &mut next)? {
                                CutOutcome::Nothing => {}
                                CutOutcome::Swallowed => note_swallowed(bid),
                                CutOutcome::Cut => {
                                    log_tool(bid, &tool, BooleanOp::Cut);
                                    cut_done = true;
                                }
                                CutOutcome::Split(made) => {
                                    log_tool(bid, &tool, BooleanOp::Cut);
                                    split.push((bid, made));
                                    cut_done = true;
                                }
                            }
                            if cut_done {
                                cut_from.push(bid);
                                first_cut = Some(bid);
                            }
                            // Remove takes from every visible body the volume goes through, not only from the body the sketch was drawn on (D177: a circle on
                            // the top of one tube cut through a second tube below it left the second whole). Auto removes from the others only when it removes
                            // at all (where it takes nothing it adds, D174).
                            if *mode == PullMode::Cut || cut_done {
                                let others = cut_visible_bodies(
                                    &mut st,
                                    &tool,
                                    Some(bid),
                                    &mut next,
                                    &mut split,
                                    &mut cut_from,
                                )?;
                                first_cut = first_cut.or(others);
                                cut_done |= others.is_some();
                            }
                            // a cut that met only bodies lying wholly inside it (also in Auto: it must not turn into adding to them)
                            if !cut_done {
                                swallowed_refusal(&st)?;
                            }
                            if !cut_done && *mode != PullMode::Auto {
                                return Err(KernelError::Invalid(threadcut::nothing_text(
                                    "There is nothing to remove here: the region does not overlap the body",
                                ))
                                .into());
                            }
                        }
                        if cut_done {
                            c = (first_cut.unwrap_or(bid), None);
                        } else {
                            // the one place where Add joins (D172)
                            let a =
                                match join::add_to_bodies(&mut st, &[bid], tool, "Extrusion", self.next_id) {
                                    Ok(a) => a,
                                    Err(e) => {
                                        match region_face_pull(&mut st, bid, &plane, reg, *distance, &e) {
                                            Some(r) => r?,
                                            None => return Err(e),
                                        }
                                    }
                                };
                            notice = a.notice;
                            if a.body != bid {
                                // a body of its own that touches only along an edge or at a point: pulled the other way it may share a face, then say so (D174)
                                notice = notice.map(|n| {
                                    let other = Solid::extrude_profile(&profile, plane.origin, plane.normal, plane.x_dir, -*distance);
                                    let shares = other.ok().is_some_and(|o| {
                                        st.bodies.iter().find(|b| b.id == bid).is_some_and(|b| {
                                            matches!(b.solid.contact_with(&o), Ok(rolidium_kernel::Contact::Face { .. }))
                                        })
                                    });
                                    if shares {
                                        format!("{n}; Pulled the other way it shares a face with the body and joins it")
                                    } else {
                                        n
                                    }
                                });
                            }
                            c = (a.body, a.history);
                        }
                    }
                }
                // The curves that only belonged to this region are used up.
                st.sketches[idx].sketch.remove(&reg.exclusive_entities);
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                let mut out = self.done(st, "Pull from sketch");
                out.notice = notice;
                out.touched_body = Some(c.0);
                // a body that fell apart has no face history to follow
                out.history = if split.is_empty() {
                    c.1.take().map(|h| (c.0, h))
                } else {
                    None
                };
                out.split = split;
                out.cut_from = cut_from;
                Ok(out)
            }
            Command::FilletEdges {
                body,
                edges,
                size,
                chamfer,
            } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                if edges.is_empty() {
                    return Err(KernelError::Invalid("no edge is selected".into()).into());
                }
                let ids: Vec<rolidium_kernel::EdgeId> =
                    edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
                let kind = if *chamfer {
                    BlendKind::Chamfer
                } else {
                    BlendKind::Round
                };
                // Rounds that touch the new edges are taken out with their whole group and made again together with the new ones, each with its
                // own size (recognised from the geometry), so only the edges the user chose are rounded and the corners come out right.
                let mut notice = None;
                match b.solid.blend_edges_keeping(&ids, *size, *chamfer) {
                    Ok(Some(r)) => {
                        remap_features(&mut b.features, &r.history);
                        b.solid = r.solid;
                        let mut c = self.done(st, if *chamfer { "Chamfer" } else { "Round" });
                        c.history = Some((*body, r.history));
                        c.touched_body = Some(*body);
                        return Ok(c);
                    }
                    Ok(None) => {}
                    Err(KernelError::Cancelled) => return Err(KernelError::Cancelled.into()),
                    Err(e) => {
                        notice = Some(format!(
                            "The rounds next to the new one could not be made together with it ({e}); the new one was made alone"
                        ));
                    }
                }
                let r = if *chamfer {
                    b.solid.chamfer(&ids, *size)
                } else {
                    b.solid.fillet(&ids, *size)
                }
                .map_err(|e| match e {
                    KernelError::Native(_) => {
                        let solid = &b.solid;
                        let largest = largest_blend(*size, *chamfer, |v| {
                            if *chamfer {
                                solid.chamfer(&ids, v)
                            } else {
                                solid.fillet(&ids, v)
                            }
                        });
                        match largest {
                            Ok(largest) => blend_too_large(*size, largest, *chamfer),
                            Err(e) => e,
                        }
                    }
                    e => e,
                })?;
                remap_features(&mut b.features, &r.history);
                let new_faces = r.history.new_faces(r.solid.face_count());
                if !new_faces.is_empty() {
                    b.features.push(Feature {
                        kind,
                        size: *size,
                        faces: new_faces,
                        angle: 45.0,
                        flip: false,
                    });
                }
                b.solid = r.solid;
                let mut c = self.done(st, if *chamfer { "Chamfer" } else { "Round" });
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                c.notice = notice;
                Ok(c)
            }
            Command::FilletEdgesFit { body, edges, size } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                if edges.is_empty() {
                    return Err(KernelError::Invalid("no edge is selected".into()).into());
                }
                let ids: Vec<rolidium_kernel::EdgeId> =
                    edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
                let (solid, history, smaller) = round_edges_fit(&b.solid, &ids, *size)?;
                remap_features(&mut b.features, &history);
                b.solid = solid;
                let mut c = self.done(st, "Round");
                c.history = Some((*body, history));
                c.touched_body = Some(*body);
                c.notice = (smaller > 0).then(|| {
                    format!(
                        "{smaller} of {} edges got a smaller radius than {} mm (the most that fits)",
                        ids.len(),
                        mm(*size)
                    )
                });
                Ok(c)
            }
            Command::ChamferAngled {
                body,
                edges,
                distance,
                angle_deg,
                flip,
            } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                if edges.is_empty() {
                    return Err(KernelError::Invalid("no edge is selected".into()).into());
                }
                let ids: Vec<rolidium_kernel::EdgeId> =
                    edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
                let chain = b.solid.blend_chain(&ids, true)?;
                if chain.len() > ids.len() {
                    return Err(KernelError::Invalid(
                        "An angled chamfer cannot be made on edges that continue other edges tangentially; use the plain chamfer there".into(),
                    )
                    .into());
                }
                let r = b
                    .solid
                    .chamfer_angled(&ids, *distance, *angle_deg, *flip)
                    .map_err(|e| match e {
                        KernelError::Native(_) => {
                            let solid = &b.solid;
                            let largest = |flip: bool| {
                                largest_blend(*distance, true, |v| {
                                    solid.chamfer_angled(&ids, v, *angle_deg, flip)
                                })
                            };
                            match (largest(*flip), largest(!*flip)) {
                                (Ok(l1), Ok(l2)) => angled_too_large(*distance, *angle_deg, l1, l2),
                                (Err(e), _) | (_, Err(e)) => e,
                            }
                        }
                        e => e,
                    })?;
                remap_features(&mut b.features, &r.history);
                let faces = r.history.new_faces(r.solid.face_count());
                if !faces.is_empty() {
                    b.features.push(Feature {
                        kind: BlendKind::Chamfer,
                        size: *distance,
                        faces,
                        angle: *angle_deg,
                        flip: *flip,
                    });
                }
                b.solid = r.solid;
                let mut c = self.done(st, "Chamfer");
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::EditChamfer {
                body,
                face,
                distance,
                angle_deg,
                flip,
                chain,
            } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let (ci, ri) = b
                    .solid
                    .blend_map()
                    .rounding_of(*face)
                    .ok_or_else(|| KernelError::Invalid("this face is not a chamfer".into()))?;
                if !b.solid.blend_map().components[ci].roundings[ri].chamfer {
                    return Err(KernelError::Invalid("this face is not a chamfer".into()).into());
                }
                if !angle_deg.is_finite() || *angle_deg <= 0.5 || *angle_deg >= 89.5 {
                    return Err(KernelError::Invalid(
                        "the chamfer angle must be between 1 and 89 degrees".into(),
                    )
                    .into());
                }
                let r = b
                    .solid
                    .resize_blend(*face, *distance, *chain, Some((*angle_deg, *flip)))?;
                b.solid = r.solid;
                let mut c = self.done(
                    st,
                    if *distance > 1e-9 {
                        "Change chamfer"
                    } else {
                        "Remove chamfer"
                    },
                );
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::Combine {
                target,
                tools,
                op,
                keep_tools,
                source_colors,
                tolerance,
            } => {
                let _tolerance_guard = rolidium_kernel::MaxFuzzy::set(*tolerance);
                if st.meshes.iter().any(|m| m.id == *target || tools.contains(&m.id)) {
                    return self.combine_with_meshes(st, *target, tools, *op, *keep_tools);
                }
                let tpos = st
                    .bodies
                    .iter()
                    .position(|b| b.id == *target)
                    .ok_or(DocError::NoSuchBody)?;
                if tools.is_empty() {
                    return Err(KernelError::Invalid("select at least one more body".into()).into());
                }
                let mut tool_solids: Vec<(BodyId, Solid)> = Vec::new();
                for t in tools {
                    if t == target {
                        continue;
                    }
                    let tb = st
                        .bodies
                        .iter()
                        .find(|b| b.id == *t)
                        .ok_or(DocError::NoSuchBody)?;
                    tool_solids.push((*t, tb.solid.clone()));
                }
                // R3-5: a cut made again with the tools that lie on a face of a thread 0.001 mm larger or smaller all round (see `retry_off_thread`; their
                // ends move too, so a blind tool reaches 0.001 mm deeper or shallower); the bodies of the tools in the document stay as they are
                let grow = threadcut::tool_grow();
                if grow != 0.0 && *op == CombineOp::Cut {
                    // only the tools that lie on the thread (the others are cut as drawn)
                    for (_, t) in tool_solids.iter_mut() {
                        if threadcut::solid_on_thread(&st, t, &[*target]).is_some() {
                            *t = t.offset(grow, false)?;
                        }
                    }
                }
                // D178: round faces of a tool that nearly lie on round faces of the target (a hundredth of a millimetre off) make the result unreliable: not made
                // blindly; the fix moves the simpler body of the two (fewer faces: the one drawn by hand) onto the other one. A merge with a tolerance asked for is
                // made as asked.
                if *tolerance <= 0.0 {
                    let tb = &st.bodies[tpos];
                    for (tid, ts) in &tool_solids {
                        let name = st
                            .bodies
                            .iter()
                            .find(|b| b.id == *tid)
                            .map(|b| b.name.clone())
                            .unwrap_or_default();
                        let near = align::body_near_misses(ts, &name, &tb.solid, &tb.name);
                        if !near.is_empty() {
                            let (moved, onto) = if ts.face_count() <= tb.solid.face_count() {
                                (*tid, *target)
                            } else {
                                (*target, *tid)
                            };
                            return Err(DocError::NearMiss {
                                text: align::near_miss_text(&near),
                                fix: Box::new(Command::AlignBody {
                                    body: moved,
                                    target: onto,
                                    then: Some(Box::new(self.command.clone())),
                                }),
                            });
                        }
                    }
                }
                let bop = match op {
                    CombineOp::Merge => BooleanOp::Fuse,
                    CombineOp::Cut => BooleanOp::Cut,
                    CombineOp::Intersect => BooleanOp::Common,
                };
                // a merge of several tools: the tools go in the order in which their boxes meet the target or a tool that is already in (the exact distance of two lofted bodies takes seconds, the
                // boxes take nothing); a tool that turns out not to touch yet is put off until the ones it may touch are in (a chain of bodies is merged whatever the order of the list)
                if bop == BooleanOp::Fuse && tool_solids.len() > 1 {
                    let mut joined: Vec<Solid> = vec![st.bodies[tpos].solid.clone()];
                    let mut rest = std::mem::take(&mut tool_solids);
                    let mut ordered = Vec::new();
                    while !rest.is_empty() {
                        let k = rest
                            .iter()
                            .position(|(_, t)| joined.iter().any(|j| j.may_be_within(t, 1e-6)))
                            .unwrap_or(0);
                        let item = rest.remove(k);
                        joined.push(item.1.clone());
                        ordered.push(item);
                    }
                    tool_solids = ordered;
                }
                let mut features = st.bodies[tpos].features.clone();
                let mut cur = st.bodies[tpos].solid.clone();
                let mut pieces: Vec<Solid> = Vec::new();
                // the colours of the faces of the tools that stay on the result (a merge, an intersection) go with them
                let mut tool_colors: Vec<(BodyId, FaceAnchor, [f32; 3])> = Vec::new();
                let mut queue: std::collections::VecDeque<(BodyId, Solid)> =
                    tool_solids.iter().cloned().collect();
                let mut put_off = 0usize;
                let mut used_tolerance = 0.0f64;
                if !KEEP_GAPS.with(|k| k.get()) {
                    MERGE_GAPS.with(|g| g.borrow_mut().clear());
                }
                let mut i = usize::MAX;
                while let Some((tool_id_v, tool_v)) = queue.pop_front() {
                    i = i.wrapping_add(1);
                    let (tool_id, tool) = (&tool_id_v, &tool_v);
                    let step_t0 = std::time::Instant::now();
                    let before = cur.volume()?;
                    let mut tool_volume = tool.volume()?;
                    // "do not touch" is said only when the bodies really are apart
                    let apart = || cur.is_apart(tool);
                    let name_of = |id: BodyId| {
                        st.bodies
                            .iter()
                            .find(|b| b.id == id)
                            .map(|b| b.name.clone())
                            .unwrap_or_default()
                    };
                    let explain = || {
                        let t = std::time::Instant::now();
                        let text = explain_combine(
                            &cur,
                            tool,
                            &name_of(*target),
                            &name_of(*tool_id),
                            *op,
                            *tolerance,
                        );
                        if std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some() {
                            eprintln!("explain_combine took {:.1} s", t.elapsed().as_secs_f64());
                        }
                        text
                    };
                    // A merge with a tolerance of bodies that only touch along freeform faces (a rib in a skin: the side of the rib lies on the inside of the skin, tangent to
                    // it, with a gap here and an overlap there of some hundredths) has no clean line where the faces cross, and the calculation of the merge may give no
                    // closed solid whatever its own tolerance. Then the tool is made larger all round by the tolerance (its offset), so that it reaches INTO the target, and
                    // the two are merged as bodies that overlap. The joined body is right within the tolerance that was asked for (D162).
                    let mut grown = false;
                    let first = cur.boolean_checked(tool, bop);
                    let first = match first {
                        Err(
                            KernelError::SplitResult
                            | KernelError::InvalidResult
                            | KernelError::InvalidBecause(_)
                            | KernelError::Native(_),
                        ) if bop == BooleanOp::Fuse && *tolerance > 0.0 => {
                            let made = tool.offset(*tolerance, false).ok().and_then(|g| {
                                let vg = g.volume().ok()?;
                                // what the two share, worked out on its own: the merged body has the two volumes less that
                                let shared: f64 = cur
                                    .boolean_pieces(&g, BooleanOp::Common)
                                    .ok()?
                                    .iter()
                                    .filter_map(|p| p.volume().ok())
                                    .sum();
                                if shared <= 1e-9 {
                                    // the grown tool still does not reach the target: the bodies are further apart than the tolerance
                                    return None;
                                }
                                let want = before + vg - shared;
                                let log = std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some();
                                // the target with the tool, then the tool with the target (the calculation is not the same both ways on freeform faces)
                                for swap in [false, true] {
                                    let r = if swap { g.boolean(&cur, BooleanOp::Fuse) } else { cur.boolean(&g, BooleanOp::Fuse) };
                                    let got = r.as_ref().ok().and_then(|r| r.solid.volume().ok());
                                    if log {
                                        eprintln!("merge with the tool grown by {tolerance} mm (swap {swap}): want {want:.3}, got {got:?}");
                                    }
                                    if let (Ok(r), Some(after)) = (r, got) {
                                        // the merged body has gained what the tool adds, within a tenth of it (a body that lost the tool has gained nothing; the
                                        // volumes of freeform bodies are measured to about a thousandth)
                                        let gain = vg - shared;
                                        if (after - want).abs() <= 0.1 * gain && after > before + 0.5 * gain {
                                            return Some((r, vg));
                                        }
                                    }
                                }
                                None
                            });
                            match made {
                                Some((r, vg)) => {
                                    grown = true;
                                    tool_volume = vg;
                                    Ok(r)
                                }
                                None => first,
                            }
                        }
                        other => other,
                    };
                    let r = match first {
                        Ok(r) => r,
                        // the check of the result did not end in time: that is what is said, not that the result is wrong (R4-1)
                        Err(e @ KernelError::InvalidBecause(rolidium_kernel::NOT_CHECKED_IN_TIME)) if !apart() => {
                            return Err(e.into());
                        }
                        Err(KernelError::SplitResult | KernelError::InvalidResult | KernelError::InvalidBecause(_) | KernelError::Native(_))
                            if bop != BooleanOp::Cut && apart() && !queue.is_empty() && put_off < tool_solids.len() =>
                        {
                            // it does not touch what is in yet: it may touch a body that comes later
                            put_off += 1;
                            queue.push_back((tool_id_v, tool_v.clone()));
                            continue;
                        }
                        Err(KernelError::SplitResult | KernelError::InvalidResult | KernelError::InvalidBecause(_) | KernelError::Native(_))
                            if bop != BooleanOp::Cut && apart() =>
                        {
                            return Err(KernelError::Invalid(explain()).into());
                        }
                        Err(KernelError::SplitResult | KernelError::InvalidResult | KernelError::InvalidBecause(_) | KernelError::Native(_))
                            if bop != BooleanOp::Cut =>
                        {
                            return Err(KernelError::Invalid(explain()).into())
                        }
                        Err(KernelError::SplitResult) if bop == BooleanOp::Cut && queue.is_empty() => {
                            let all = cur.boolean_pieces(tool, bop)?;
                            let had = all.len();
                            // R3-4: the pieces of no volume are dropped; when one piece is left, it is the result of the cut
                            let mut kept = threadcut::drop_negligible(all, before);
                            if kept.len() > 1 || kept.len() == had {
                                pieces = kept;
                                break;
                            }
                            let Some(one) = kept.pop() else {
                                return Err(KernelError::Invalid(explain()).into());
                            };
                            let after = one.volume()?;
                            if threadcut::nothing_removed(&cur, tool, before, after)? {
                                return Err(KernelError::Invalid(threadcut::NOTHING_TO_REMOVE_DROPPED.into()).into());
                            }
                            if !combine_volume_ok(bop, before, tool_volume, after) {
                                return Err(KernelError::Invalid(explain()).into());
                            }
                            features.clear();
                            cur = one;
                            log_tool(*target, tool, bop);
                            break;
                        }
                        Err(KernelError::SplitResult) => {
                            return Err(KernelError::Invalid("The body would fall into pieces before the last tool; cut with the tools one after another".into()).into())
                        }
                        Err(KernelError::InvalidResult | KernelError::InvalidBecause(_)) => {
                            return Err(KernelError::Invalid(explain()).into())
                        }
                        Err(e) => return Err(e.into()),
                    };
                    let step_fuzzy = if grown {
                        *tolerance
                    } else {
                        rolidium_kernel::last_fuzzy_used()
                    };
                    if step_fuzzy > 1e-4 {
                        MERGE_GAPS.with(|g| {
                            g.borrow_mut().push((
                                name_of(*tool_id),
                                name_of(*target),
                                step_fuzzy,
                                tool.clone(),
                                cur.clone(),
                            ))
                        });
                    }
                    used_tolerance = used_tolerance.max(step_fuzzy);
                    let mut r = r;
                    let mut after = r.solid.volume()?;
                    if !combine_volume_ok(bop, before, tool_volume, after) {
                        return Err(KernelError::Invalid(explain()).into());
                    }
                    // R3-6: a cut that removed nothing (within the noise of the volume, as a cut of a pull) may be a cut the calculation lost (a cylinder off the
                    // axis of a threaded tube gave the tube back whole; the volume the two share came out as none too): when the tool is a body of revolution it
                    // is made again turned by half a turn about its own axis, the same body with its seams on the other side (the numbers of its faces stay);
                    // when that removes nothing either, the cut is refused as before
                    if bop == BooleanOp::Cut && before - after <= volume_noise(before, tool_volume) {
                        let again = tool.axis_of_revolution().and_then(|(pivot, axis)| {
                            let turned = tool.moved(DVec3::ZERO, pivot, axis, std::f64::consts::PI).ok()?;
                            let r2 = cur.boolean_checked(&turned.solid, bop).ok()?;
                            let a2 = r2.solid.volume().ok()?;
                            (before - a2 > volume_noise(before, tool_volume)
                                && combine_volume_ok(bop, before, tool_volume, a2))
                            .then_some((r2, a2))
                        });
                        if let Some((r2, a2)) = again {
                            rolidium_kernel::journal::note("combine-cut-turned-tool", || {
                                "the tool turned by half a turn about its axis".to_string()
                            });
                            r = r2;
                            after = a2;
                        }
                    }
                    match bop {
                        BooleanOp::Cut if before - after <= volume_noise(before, tool_volume) => {
                            // nothing was cut: the bodies are apart or only touch, or the kernel lost the cut (the text says which)
                            return Err(KernelError::Invalid(explain()).into());
                        }
                        BooleanOp::Common if after < 1e-9 => {
                            return Err(KernelError::Invalid(explain()).into())
                        }
                        _ => {}
                    }
                    remap_features(&mut features, &r.history);
                    if bop != BooleanOp::Cut {
                        tool_colors.extend(carried_face_colors(
                            &st, *tool_id, tool, 1, *target, &r.solid, &r.history,
                        ));
                    }
                    // a merge keeps the colour of the body that a face comes from: the faces of the tool get its colour, unless it is the colour of the target (a face of the tool that grew
                    // into a face of the target, as a coplanar top does, is the target's)
                    if bop == BooleanOp::Fuse && *source_colors {
                        let tool_color = st.bodies.iter().find(|b| b.id == *tool_id).map(|b| b.color);
                        if let Some(tc) = tool_color.filter(|c| *c != st.bodies[tpos].color) {
                            for f in tool.faces() {
                                let Ok(src) = tool.face_info(f) else { continue };
                                for nf in r.history.successors(1, f) {
                                    let Ok(now) = r.solid.face_info(nf) else { continue };
                                    if now.area > src.area * 1.001 + 1e-6 {
                                        continue;
                                    }
                                    if let Ok(anchor) = FaceAnchor::of(&r.solid, nf) {
                                        if !tool_colors.iter().any(|(_, x, _)| *x == anchor) {
                                            tool_colors.push((*target, anchor, tc));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    cur = r.solid;
                    if std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some() {
                        eprintln!(
                            "combine step {}: tool {} took {:.1} s",
                            i + 1,
                            tool_id,
                            step_t0.elapsed().as_secs_f64()
                        );
                    }
                    rolidium_kernel::report_progress();
                    log_tool(*target, tool, bop);
                }
                let consumed = |id: &BodyId| {
                    !(*keep_tools && *op != CombineOp::Merge) && tool_solids.iter().any(|(t, _)| t == id)
                };
                let first = *target;
                for tc in tool_colors {
                    if !st.face_colors.iter().any(|(b, a, _)| *b == tc.0 && *a == tc.1) {
                        st.face_colors.push(tc);
                    }
                }
                let mut parts = Vec::new();
                if pieces.is_empty() {
                    st.bodies[tpos].solid = cur;
                    st.bodies[tpos].features = features;
                } else {
                    // the target fell into several bodies: the largest keeps the name, as with every other cut (R4-2: it was the first one the kernel named, which could be a chip)
                    parts = split_body(&mut st, tpos, pieces, self.next_id);
                }
                st.bodies.retain(|b| !consumed(&b.id) || b.id == *target);
                for s in st.sketches.iter_mut() {
                    if s.target.is_some_and(|t| !st.bodies.iter().any(|b| b.id == t)) {
                        s.target = None;
                    }
                }
                let mut c = self.done(st, "Combine");
                c.touched_body = Some(first);
                if !parts.is_empty() {
                    c.split.push((first, parts));
                }
                if used_tolerance > 0.01 {
                    c.notice = Some(format!("Merged with a tolerance of {used_tolerance:.2} mm (the bodies did not touch exactly)"));
                }
                Ok(c)
            }
            Command::EditBlend {
                body,
                face,
                size,
                chain,
            } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let (ci, ri) =
                    b.solid.blend_map().rounding_of(*face).ok_or_else(|| {
                        KernelError::Invalid("this face is not a round or a chamfer".into())
                    })?;
                let chamfer = b.solid.blend_map().components[ci].roundings[ri].chamfer;
                let angle = b.solid.blend_map().components[ci].roundings[ri].angle_deg;
                let r = b
                    .solid
                    .resize_blend(*face, *size, *chain, chamfer.then_some((angle, false)))?;
                b.solid = r.solid;
                let label = match (chamfer, *size > 1e-9) {
                    (false, true) => "Change round",
                    (true, true) => "Change chamfer",
                    (false, false) => "Remove round",
                    (true, false) => "Remove chamfer",
                };
                let mut c = self.done(st, label);
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::SetCapDiameter {
                body,
                face,
                diameter,
                keep_angle,
            } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let r = b.solid.set_cap_diameter(*face, *diameter, *keep_angle)?;
                remap_features(&mut b.features, &r.history);
                b.solid = r.solid;
                let mut c = self.done(st, "Change diameter");
                c.history = Some((*body, r.history));
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::SetCylinderDiameter { body, face, diameter } => {
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let r = b.solid.set_cylinder_diameter(*face, *diameter)?;
                remap_features(&mut b.features, &r.history);
                b.solid = r.solid;
                let mut c = self.done(st, "Change diameter");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::ReplaceEntity { sketch, entity, new } => {
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                sk.sketch.replace(*entity, *new)?;
                Ok(self.done(st, "Change size"))
            }
            Command::DeleteEntities { sketch, entities } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                if entities.is_empty()
                    || entities
                        .iter()
                        .any(|e| st.sketches[idx].sketch.entity(*e).is_none())
                {
                    return Err(SketchError::NoSuchEntity.into());
                }
                let whole = st.sketches[idx].sketch.whole_shapes(entities);
                st.sketches[idx].sketch.remove(&whole);
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                Ok(self.done(st, "Delete shapes"))
            }
            Command::TrimEntity {
                sketch,
                entity,
                at,
                cutters,
            } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let (t, used) =
                    rolidium_sketch::trim::trim_at_with(&st.sketches[idx].sketch, *entity, *at, cutters)
                        .ok_or_else(|| KernelError::Invalid("There is nothing to trim here".into()))?;
                // what is left of the shape falls apart into the runs that still hold together, each one shape (D168, D171)
                st.sketches[idx].sketch.replace_trimmed(t.remove, t.add)?;
                for k in used {
                    if let Some(e) = cutters.get(k) {
                        st.sketches[idx].sketch.add_boundary(*e)?;
                    }
                }
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                Ok(self.done(st, "Trim"))
            }
            Command::DeleteEntity { sketch, entity } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                if st.sketches[idx].sketch.entity(*entity).is_none() {
                    return Err(SketchError::NoSuchEntity.into());
                }
                // a piece of a shape takes the whole shape along (D168)
                let whole = st.sketches[idx].sketch.whole_shapes(&[*entity]);
                st.sketches[idx].sketch.remove(&whole);
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                Ok(self.done(st, "Delete shape"))
            }
            Command::DeleteRegionShapes { sketch, region } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let regions = st.sketches[idx].sketch.regions();
                let reg = regions.get(*region).ok_or(DocError::NoSuchRegion)?;
                if reg.exclusive_entities.is_empty() {
                    return Err(KernelError::Invalid(
                        "This region has no shape of its own (all its lines are shared with neighbouring regions); select the line itself to delete it".into(),
                    )
                    .into());
                }
                st.sketches[idx].sketch.remove(&reg.exclusive_entities.clone());
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                Ok(self.done(st, "Delete shapes"))
            }
            Command::JoinSketches { into, from } => {
                if from.is_empty() || from.contains(into) {
                    return Err(KernelError::Invalid("Nothing to join".into()).into());
                }
                let keep = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *into)
                    .ok_or(DocError::NoSuchSketch)?;
                let plane = st.sketches[keep].plane;
                for id in from {
                    let s = st
                        .sketches
                        .iter()
                        .find(|s| s.id == *id)
                        .ok_or(DocError::NoSuchSketch)?;
                    let coplanar = s.plane.normal.dot(plane.normal).abs() > 1.0 - 1e-9
                        && (s.plane.origin - plane.origin).dot(plane.normal).abs() < 1e-6;
                    if !coplanar {
                        return Err(
                            KernelError::Invalid("The sketches do not lie in one plane".into()).into(),
                        );
                    }
                    if s.anchor.is_some() || sketch_used(&st, *id) {
                        return Err(KernelError::Invalid(format!(
                            "The sketch '{}' is a source of a body or follows a curve: it is not joined",
                            s.name
                        ))
                        .into());
                    }
                }
                for id in from {
                    let pos = st
                        .sketches
                        .iter()
                        .position(|s| s.id == *id)
                        .ok_or(DocError::NoSuchSketch)?;
                    let s = st.sketches.remove(pos);
                    let keep = st
                        .sketches
                        .iter()
                        .position(|k| k.id == *into)
                        .ok_or(DocError::NoSuchSketch)?;
                    let all: Vec<rolidium_sketch::EntityId> = s
                        .sketch
                        .entities()
                        .iter()
                        .map(|(i, _)| *i)
                        .filter(|i| !s.sketch.is_boundary(*i))
                        .collect();
                    let shapes: Vec<rolidium_sketch::ShapeCopy> = s
                        .sketch
                        .copy_shapes(&all)
                        .iter()
                        .map(|c| c.between_planes(&s.plane, &plane))
                        .collect();
                    let k = &mut st.sketches[keep];
                    k.sketch.paste_shapes(&shapes)?;
                    // the pieces of the outline of a body stay pieces of the outline
                    for (i, e) in s.sketch.entities() {
                        if s.sketch.is_boundary(*i) {
                            for m in e.between_planes(&s.plane, &plane) {
                                k.sketch.add_boundary(m)?;
                            }
                        }
                    }
                    if k.target.is_none() {
                        k.target = s.target;
                    }
                }
                Ok(self.done(st, "Join sketches"))
            }
            Command::DeleteSketch { sketch } => {
                let n = st.sketches.len();
                st.sketches.retain(|s| s.id != *sketch);
                if st.sketches.len() == n {
                    return Err(DocError::NoSuchSketch);
                }
                Ok(self.done(st, "Delete sketch"))
            }
            Command::SetVisible { target, visible } => {
                match target {
                    ItemId::Body(id) => {
                        if let Some(m) = st.meshes.iter_mut().find(|m| m.id == *id) {
                            m.visible = *visible;
                        } else {
                            st.bodies
                                .iter_mut()
                                .find(|b| b.id == *id)
                                .ok_or(DocError::NoSuchBody)?
                                .visible = *visible
                        }
                    }
                    ItemId::Sketch(id) => {
                        st.sketches
                            .iter_mut()
                            .find(|s| s.id == *id)
                            .ok_or(DocError::NoSuchSketch)?
                            .visible = *visible
                    }
                    ItemId::Curve(id) => {
                        st.curves
                            .iter_mut()
                            .find(|c| c.id == *id)
                            .ok_or(DocError::NoSuchCurve)?
                            .visible = *visible
                    }
                    ItemId::Link(id) => {
                        // the bodies of a link are shown or hidden together
                        let results = st
                            .links
                            .iter()
                            .find(|l| l.id == *id)
                            .ok_or(DocError::NoSuchLink)?
                            .results
                            .clone();
                        for b in st.bodies.iter_mut().filter(|b| results.contains(&b.id)) {
                            b.visible = *visible;
                        }
                    }
                    ItemId::Group(id) => {
                        let ids = group_bodies(&st, *id)?;
                        for g in st.groups.iter_mut().filter(|g| g.id == *id) {
                            g.visible = *visible;
                        }
                        for b in st.bodies.iter_mut().filter(|b| ids.contains(&b.id)) {
                            b.visible = *visible;
                        }
                        for m in st.meshes.iter_mut().filter(|m| ids.contains(&m.id)) {
                            m.visible = *visible;
                        }
                    }
                }
                Ok(self.done(st, if *visible { "Show" } else { "Hide" }))
            }
            Command::Rename { target, name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(KernelError::Invalid("the name must not be empty".into()).into());
                }
                match target {
                    ItemId::Body(id) => {
                        if let Some(m) = st.meshes.iter_mut().find(|m| m.id == *id) {
                            m.name = name.to_string();
                        } else {
                            st.bodies
                                .iter_mut()
                                .find(|b| b.id == *id)
                                .ok_or(DocError::NoSuchBody)?
                                .name = name.to_string()
                        }
                    }
                    ItemId::Sketch(id) => {
                        st.sketches
                            .iter_mut()
                            .find(|s| s.id == *id)
                            .ok_or(DocError::NoSuchSketch)?
                            .name = name.to_string()
                    }
                    ItemId::Curve(id) => {
                        st.curves
                            .iter_mut()
                            .find(|c| c.id == *id)
                            .ok_or(DocError::NoSuchCurve)?
                            .name = name.to_string()
                    }
                    ItemId::Link(id) => {
                        st.links
                            .iter_mut()
                            .find(|l| l.id == *id)
                            .ok_or(DocError::NoSuchLink)?
                            .name = name.to_string()
                    }
                    ItemId::Group(id) => {
                        st.groups
                            .iter_mut()
                            .find(|g| g.id == *id)
                            .ok_or(DocError::NoSuchGroup)?
                            .name = name.to_string()
                    }
                }
                Ok(self.done(st, "Rename"))
            }
            Command::Move {
                bodies,
                translation,
                pivot,
                axis,
                angle,
                copy,
            } => {
                if bodies.is_empty() {
                    return Err(KernelError::Invalid("no body is selected".into()).into());
                }
                let q = if axis.length() > 1e-9 && angle.abs() > 1e-12 {
                    glam::DQuat::from_axis_angle(axis.normalize(), *angle)
                } else {
                    glam::DQuat::IDENTITY
                };
                let point = |p: DVec3| *pivot + q * (p - *pivot) + *translation;
                let vector = |v: DVec3| q * v;
                let mut first = None;
                let mut next = self.next_id;
                for bid in bodies {
                    if let Some(mp) = st.meshes.iter().position(|m| m.id == *bid) {
                        let mut m = (*st.meshes[mp].mesh).clone();
                        if axis.length() > 1e-9 && angle.abs() > 1e-12 {
                            rolidium_mesh::transform::rotate(
                                &mut m,
                                pivot.to_array(),
                                axis.to_array(),
                                *angle,
                            );
                        }
                        rolidium_mesh::transform::translate(&mut m, translation.to_array());
                        if *copy {
                            let id = next;
                            next += 1;
                            first.get_or_insert(id);
                            let mut b = st.meshes[mp].clone();
                            b.id = id;
                            b.mesh = Arc::new(m);
                            st.meshes.push(b);
                        } else {
                            first.get_or_insert(*bid);
                            st.meshes[mp].mesh = Arc::new(m);
                        }
                        continue;
                    }
                    let pos = st
                        .bodies
                        .iter()
                        .position(|b| b.id == *bid)
                        .ok_or(DocError::NoSuchBody)?;
                    let r = st.bodies[pos].solid.moved(*translation, *pivot, *axis, *angle)?;
                    if *copy {
                        st.body_counter += 1;
                        let mut features = st.bodies[pos].features.clone();
                        remap_features(&mut features, &r.history);
                        let id = next;
                        next += 1;
                        first.get_or_insert(id);
                        st.bodies.push(Body {
                            id,
                            name: st.bodies[pos].name.clone(),
                            solid: r.solid,
                            color: st.bodies[pos].color,
                            visible: true,
                            features,
                            material: st.bodies[pos].material.clone(),
                        });
                        // the faces that have a colour of their own keep it on the copy
                        let carried: Vec<_> = st
                            .face_colors
                            .iter()
                            .filter(|(b, _, _)| b == bid)
                            .map(|(_, a, c)| {
                                let mut a = a.clone();
                                a.origin = point(a.origin);
                                a.normal = vector(a.normal);
                                (id, a, *c)
                            })
                            .collect();
                        st.face_colors.extend(carried);
                    } else {
                        first.get_or_insert(*bid);
                        let b = &mut st.bodies[pos];
                        remap_features(&mut b.features, &r.history);
                        b.solid = r.solid;
                        // the colours of single faces are found again by where the face is: they move with it
                        for (fb, a, _) in st.face_colors.iter_mut() {
                            if fb == bid {
                                a.origin = point(a.origin);
                                a.normal = vector(a.normal);
                            }
                        }
                        // sketches drawn on this body travel with it
                        for sk in st.sketches.iter_mut().filter(|s| s.target == Some(*bid)) {
                            sk.plane = PlaneDef {
                                origin: point(sk.plane.origin),
                                normal: vector(sk.plane.normal),
                                x_dir: vector(sk.plane.x_dir),
                            };
                        }
                    }
                }
                let label = if *copy {
                    "Copy"
                } else if angle.abs() > 1e-12 && translation.length() < 1e-12 {
                    "Rotate"
                } else {
                    "Move"
                };
                let mut c = self.done(st, label);
                c.touched_body = first;
                Ok(c)
            }
            Command::Revolve {
                sketch,
                region,
                axis_point,
                axis_dir,
                angle,
                mode,
            } => {
                let idx = st
                    .sketches
                    .iter()
                    .position(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let regions = st.sketches[idx].sketch.regions();
                let reg = regions.get(*region).ok_or(DocError::NoSuchRegion)?;
                let plane = st.sketches[idx].plane;
                let target = st.sketches[idx].target;
                check_axis(&plane, reg, *axis_point, *axis_dir)?;
                let tool = Solid::revolve_profile(
                    &region_profile(reg),
                    plane.origin,
                    plane.normal,
                    plane.x_dir,
                    *axis_point,
                    *axis_dir,
                    *angle,
                )?;
                let op = if *mode == PullMode::Cut {
                    BooleanOp::Cut
                } else {
                    BooleanOp::Fuse
                };
                let touched = match (target, op) {
                    // a sketch on a base plane that cuts: the first body the shape overlaps
                    (None, BooleanOp::Cut) => {
                        let ids: Vec<BodyId> = st.bodies.iter().map(|b| b.id).collect();
                        let mut done = None;
                        let mut last =
                            DocError::Kernel(KernelError::Invalid("There is no body to cut from".into()));
                        for b in ids {
                            match apply_tool(&mut st, Some(b), tool.clone(), op, self.next_id) {
                                Ok(t) => {
                                    done = Some(t);
                                    break;
                                }
                                Err(e) => last = e,
                            }
                        }
                        done.ok_or(last)?
                    }
                    (t, _) => apply_tool(
                        &mut st,
                        if *mode == PullMode::New { None } else { t },
                        tool,
                        op,
                        self.next_id,
                    )?,
                };
                st.sketches[idx].sketch.remove(&reg.exclusive_entities);
                if st.sketches[idx].sketch.is_empty() {
                    st.sketches.remove(idx);
                }
                let mut out = self.done(st, "Revolve");
                out.touched_body = Some(touched.0);
                out.history = touched.1.map(|h| (touched.0, h));
                out.notice = touched.2;
                Ok(out)
            }
            Command::RevolveFace {
                body,
                face,
                axis_point,
                axis_dir,
                angle,
                mode,
            } => {
                let bpos = st
                    .bodies
                    .iter()
                    .position(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let solid = st.bodies[bpos].solid.clone();
                let info = solid.face_info(*face)?;
                if info.kind != rolidium_kernel::FaceKind::Plane {
                    return Err(KernelError::NotPlanar.into());
                }
                let err = |m: &str| DocError::Kernel(KernelError::Invalid(m.into()));
                let n = info.normal.normalize();
                if axis_dir.length() < 1e-9 {
                    return Err(err("The axis has no direction"));
                }
                if axis_dir.normalize().dot(n).abs() > 1e-6 || (*axis_point - info.origin).dot(n).abs() > 1e-6
                {
                    return Err(err("The axis must lie in the plane of the profile"));
                }
                let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                let u = axis_dir.normalize();
                if let Some(outer) = solid.face_outline(*face, 0.05)?.first() {
                    for p in outer {
                        let side = u.cross(p.as_dvec3() - *axis_point).dot(n);
                        lo = lo.min(side);
                        hi = hi.max(side);
                    }
                }
                if lo < -1e-6 && hi > 1e-6 {
                    return Err(err(
                        "The axis passes through the profile; it must be beside it or along its edge",
                    ));
                }
                let tool = solid.revolve_face(*face, *axis_point, *axis_dir, *angle)?;
                let op = if *mode == PullMode::Cut {
                    BooleanOp::Cut
                } else {
                    BooleanOp::Fuse
                };
                let touched = apply_tool(&mut st, Some(*body), tool, op, self.next_id)?;
                let mut out = self.done(st, "Revolve");
                out.touched_body = Some(touched.0);
                out.history = touched.1.map(|h| (touched.0, h));
                out.notice = touched.2;
                Ok(out)
            }
            Command::Loft {
                profiles,
                ruled,
                mode,
                join,
            } => {
                let generate::Made {
                    tool, target, used, ..
                } = generate::loft(&st, profiles, *ruled, *join)?;
                let touched = match mode {
                    LoftMode::NewBody => apply_tool(&mut st, None, tool, BooleanOp::Fuse, self.next_id)?,
                    LoftMode::Add => {
                        let t = target.ok_or_else(|| {
                            KernelError::Invalid(
                                "There is no body to add to: the profiles are not on a body".into(),
                            )
                        })?;
                        // the bodies of the other profiles join too (the loft between the ends of two tubes makes one tube of them, D172)
                        let also = generate::profile_bodies(&st, profiles);
                        apply_tool_with(&mut st, Some(t), &also, tool, BooleanOp::Fuse, self.next_id)?
                    }
                    LoftMode::Cut => {
                        let ids: Vec<BodyId> =
                            target.into_iter().chain(st.bodies.iter().map(|b| b.id)).collect();
                        let mut done = None;
                        let mut last =
                            DocError::Kernel(KernelError::Invalid("There is no body to cut from".into()));
                        for b in ids {
                            match apply_tool(&mut st, Some(b), tool.clone(), BooleanOp::Cut, self.next_id) {
                                Ok(t) => {
                                    done = Some(t);
                                    break;
                                }
                                Err(e) => last = e,
                            }
                        }
                        done.ok_or(last)?
                    }
                };
                // the curves of the used regions are consumed
                for (sk, ents) in used {
                    if let Some(i) = st.sketches.iter().position(|s| s.id == sk) {
                        st.sketches[i].sketch.remove(&ents);
                        if st.sketches[i].sketch.is_empty() {
                            st.sketches.remove(i);
                        }
                    }
                }
                let mut out = self.done(st, "Loft");
                out.touched_body = Some(touched.0);
                out.history = touched.1.map(|h| (touched.0, h));
                out.notice = touched.2;
                Ok(out)
            }
            Command::AddCurve { .. } | Command::AddCurveOnFace { .. } => {
                let (def, limit_height) = match &self.command {
                    Command::AddCurve { def } => (def, None),
                    Command::AddCurveOnFace { def, limit_height } => (def, Some(*limit_height)),
                    _ => unreachable!(),
                };
                if let (CurveDef::Helix(h), Some(l)) = (def, limit_height) {
                    check_face_limit(h.height(), l)?;
                }
                def.path()?; // the curve must be buildable
                st.curve_counter += 1;
                let id = self.next_id;
                st.curves.push(CurveDoc {
                    id,
                    name: format!("Curve {}", st.curve_counter),
                    def: def.clone(),
                    visible: true,
                    limit_height,
                });
                let mut c = self.done(st, "Add curve");
                c.created_curve = Some(id);
                Ok(c)
            }
            Command::EditCurve { curve, def } => {
                let c = st
                    .curves
                    .iter_mut()
                    .find(|c| c.id == *curve)
                    .ok_or(DocError::NoSuchCurve)?;
                // a helix made on a face stays on it
                if let (CurveDef::Helix(h), Some(l)) = (def, c.limit_height) {
                    check_face_limit(h.height(), l)?;
                }
                def.path()?; // the curve must be buildable
                c.def = def.clone();
                Ok(self.done(st, "Edit curve"))
            }
            Command::MoveSketch { sketch, translation } => {
                if !translation.is_finite() {
                    return Err(KernelError::Invalid("the shift must be a number".into()).into());
                }
                let sd = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                sd.plane.origin += *translation;
                Ok(self.done(st, "Move sketch"))
            }
            Command::DeleteCurve { curve } => {
                let n = st.curves.len();
                st.curves.retain(|c| c.id != *curve);
                if st.curves.len() == n {
                    return Err(DocError::NoSuchCurve);
                }
                Ok(self.done(st, "Delete curve"))
            }
            Command::MoveCurves {
                curves,
                translation,
                pivot,
                axis,
                angle,
            } => {
                if curves.is_empty() {
                    return Err(KernelError::Invalid("no curve is selected".into()).into());
                }
                for id in curves {
                    let c = st
                        .curves
                        .iter_mut()
                        .find(|c| c.id == *id)
                        .ok_or(DocError::NoSuchCurve)?;
                    c.def = c.def.moved(*translation, *pivot, *axis, *angle);
                }
                Ok(self.done(st, "Move"))
            }
            Command::Sweep {
                profile,
                path,
                mode,
                rounded,
            } => {
                let generate::Made {
                    tool,
                    target,
                    used,
                    notice,
                } = generate::sweep(&st, profile, path, *rounded)?;
                let used = used.into_iter().next();
                let effective = match mode {
                    SweepMode::Auto if target.is_some() => SweepMode::Add,
                    SweepMode::Auto => SweepMode::NewBody,
                    m => *m,
                };
                let touched = match effective {
                    SweepMode::Add => {
                        let t = target.ok_or_else(|| {
                            KernelError::Invalid(
                                "There is no body to add to: the profile is not on a body".into(),
                            )
                        })?;
                        apply_tool(&mut st, Some(t), tool, BooleanOp::Fuse, self.next_id)?
                    }
                    SweepMode::Cut => {
                        let ids: Vec<BodyId> =
                            target.into_iter().chain(st.bodies.iter().map(|b| b.id)).collect();
                        let mut done = None;
                        let mut last =
                            DocError::Kernel(KernelError::Invalid("There is no body to cut from".into()));
                        for b in ids {
                            match apply_tool(&mut st, Some(b), tool.clone(), BooleanOp::Cut, self.next_id) {
                                Ok(t) => {
                                    done = Some(t);
                                    break;
                                }
                                Err(e) => last = e,
                            }
                        }
                        done.ok_or(last)?
                    }
                    _ => apply_tool(&mut st, None, tool, BooleanOp::Fuse, self.next_id)?,
                };
                if let Some((sk, ents)) = used {
                    if let Some(i) = st.sketches.iter().position(|s| s.id == sk) {
                        st.sketches[i].sketch.remove(&ents);
                        if st.sketches[i].sketch.is_empty() {
                            st.sketches.remove(i);
                        }
                    }
                }
                let mut out = self.done(st, "Sweep");
                out.touched_body = Some(touched.0);
                out.history = touched.1.map(|h| (touched.0, h));
                out.notice = match (notice, touched.2) {
                    (Some(a), Some(b)) => Some(format!("{a}; {b}")),
                    (a, b) => a.or(b),
                };
                Ok(out)
            }
            Command::AddSolids { .. } | Command::AddNamedSolids { .. } => {
                let named: Vec<(Solid, String)> = match &self.command {
                    Command::AddSolids { solids } => {
                        solids.iter().map(|s| (s.clone(), String::new())).collect()
                    }
                    Command::AddNamedSolids { solids } => solids.clone(),
                    _ => Vec::new(),
                };
                if named.is_empty() {
                    return Err(KernelError::Invalid("there is nothing to add".into()).into());
                }
                let mut first = None;
                for (i, (solid, name)) in named.iter().enumerate() {
                    st.body_counter += 1;
                    let id = self.next_id + i as u64;
                    first.get_or_insert(id);
                    let name = name.trim();
                    st.bodies.push(Body {
                        id,
                        name: if name.is_empty() {
                            auto_name(&st, solid, "Body")
                        } else {
                            name.to_string()
                        },
                        solid: solid.clone(),
                        color: [0.72, 0.76, 0.82],
                        visible: true,
                        features: Vec::new(),
                        material: None,
                    });
                }
                let mut c = self.done(st, "Import STEP");
                c.touched_body = first;
                Ok(c)
            }
            Command::SetBodyColor { body, color } => {
                if !color.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)) {
                    return Err(
                        KernelError::Invalid("a colour is three numbers between 0 and 1".into()).into(),
                    );
                }
                st.bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?
                    .color = *color;
                Ok(self.done(st, "Colour"))
            }
            Command::SetBodiesColor { bodies, color } => {
                if !color.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)) {
                    return Err(
                        KernelError::Invalid("a colour is three numbers between 0 and 1".into()).into(),
                    );
                }
                for id in bodies {
                    st.bodies
                        .iter_mut()
                        .find(|b| b.id == *id)
                        .ok_or(DocError::NoSuchBody)?
                        .color = *color;
                }
                Ok(self.done(st, "Colour"))
            }
            Command::SetBodiesVisible { bodies, visible } => {
                for id in bodies {
                    if let Some(m) = st.meshes.iter_mut().find(|m| m.id == *id) {
                        m.visible = *visible;
                    } else {
                        st.bodies
                            .iter_mut()
                            .find(|b| b.id == *id)
                            .ok_or(DocError::NoSuchBody)?
                            .visible = *visible;
                    }
                }
                Ok(self.done(st, if *visible { "Shown" } else { "Hidden" }))
            }
            Command::SetFaceColor { body, face, color } => {
                let solid = st
                    .bodies
                    .iter()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?
                    .solid
                    .clone();
                let anchor = FaceAnchor::of(&solid, *face)?;
                // the entry of this face (found again by its anchor) is replaced, or taken away
                st.face_colors
                    .retain(|(b, a, _)| !(*b == *body && a.find(&solid).is_some_and(|f| f == *face)));
                if let Some(c) = color {
                    if !c.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)) {
                        return Err(
                            KernelError::Invalid("a colour is three numbers between 0 and 1".into()).into(),
                        );
                    }
                    st.face_colors.push((*body, anchor, *c));
                }
                Ok(self.done(st, "Face colour"))
            }
            Command::SetMaterial { body, material } => {
                if let Some(m) = material {
                    if !(m.density.is_finite() && m.density > 0.0 && m.density < 100.0) {
                        return Err(KernelError::Invalid(
                            "the density must be a positive number (g/cm³)".into(),
                        )
                        .into());
                    }
                }
                st.bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?
                    .material = material.clone();
                Ok(self.done(st, "Material"))
            }
            Command::SetBodiesMaterial { bodies, material } => {
                if let Some(m) = material {
                    if !(m.density.is_finite() && m.density > 0.0 && m.density < 100.0) {
                        return Err(KernelError::Invalid(
                            "the density must be a positive number (g/cm³)".into(),
                        )
                        .into());
                    }
                }
                for id in bodies {
                    st.bodies
                        .iter_mut()
                        .find(|b| b.id == *id)
                        .ok_or(DocError::NoSuchBody)?
                        .material = material.clone();
                }
                Ok(self.done(st, "Material"))
            }
            Command::SetDocumentMaterial { material } => {
                if let Some(m) = material {
                    if !(m.density.is_finite() && m.density > 0.0 && m.density < 100.0) {
                        return Err(KernelError::Invalid(
                            "the density must be a positive number (g/cm³)".into(),
                        )
                        .into());
                    }
                }
                for b in st.bodies.iter_mut() {
                    b.material = material.clone();
                }
                st.material = material.clone();
                Ok(self.done(st, "Material of the document"))
            }
            Command::AddFeatureLink {
                body,
                face,
                kind,
                name,
                rect,
            } => {
                let solid = st
                    .bodies
                    .iter()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?
                    .solid
                    .clone();
                let ft = solid.feature_tool(*face)?;
                let mut rule = None;
                let kind = match rect {
                    Some((target, fill)) => {
                        let at = solid
                            .cylinder_info(*face)?
                            .map(|c| c.base)
                            .ok_or(KernelError::NotPlanar)?;
                        let (g, rref) = match target {
                            RectTarget::Face(plate) => {
                                let g = links::rect_of_face(&solid, *plate)?;
                                let r = RectRef::Face {
                                    origin: g.o,
                                    normal: g.n,
                                    near: at,
                                };
                                (g, r)
                            }
                            RectTarget::Sketch(s, e) => (
                                links::rect_of_sketch(&st, *s, *e)?,
                                RectRef::Sketch {
                                    sketch: *s,
                                    entity: *e,
                                },
                            ),
                        };
                        let sides = g.sides_of(at)?;
                        let kind = g.fill_kind(at, sides, *fill)?;
                        rule = Some(FillRule {
                            rect: rref,
                            fill: *fill,
                            sides,
                            at,
                        });
                        // the pattern starts from the body without the original (it moves with the rectangle): the hole is filled, the pin taken off
                        let plug = solid.feature_tool_with(*face, 0.0)?.solid;
                        let restored = solid.boolean_checked(
                            &plug,
                            if ft.is_hole {
                                BooleanOp::Fuse
                            } else {
                                BooleanOp::Cut
                            },
                        )?;
                        if let Some(b) = st.bodies.iter_mut().find(|b| b.id == *body) {
                            b.solid = restored.solid;
                        }
                        kind
                    }
                    None => kind.clone(),
                };
                let tool_id = self.next_id;
                st.body_counter += 1;
                st.bodies.push(Body {
                    id: tool_id,
                    name: format!(
                        "{} tool {}",
                        if ft.is_hole { "Hole" } else { "Pin" },
                        st.body_counter
                    ),
                    solid: ft.solid,
                    color: [0.9, 0.5, 0.2],
                    visible: false,
                    features: Vec::new(),
                    material: None,
                });
                let mode = if ft.is_hole {
                    PatternMode::Cut(*body)
                } else {
                    PatternMode::Add(*body)
                };
                let mut next = self.next_id + 1;
                let id = links::create_with(
                    &mut st,
                    kind.with_mode(mode),
                    vec![tool_id],
                    name,
                    &mut next,
                    rule,
                )?;
                let warnings = st
                    .links
                    .iter()
                    .find(|l| l.id == id)
                    .map(|l| l.warnings.join("; "))
                    .unwrap_or_default();
                let mut c = self.done(st, "Repeat a hole or a pin");
                c.touched_body = Some(*body);
                if !warnings.is_empty() {
                    c.notice = Some(warnings);
                }
                Ok(c)
            }
            Command::AddLink { kind, sources, name }
                if !sources.is_empty()
                    && sources.iter().all(|s| st.meshes.iter().any(|m| m.id == *s))
                    && matches!(
                        kind,
                        LinkKind::Linear(..)
                            | LinkKind::Circular(..)
                            | LinkKind::Path(..)
                            | LinkKind::Mirror(_)
                    ) =>
            {
                // a mesh is not a solid: a pattern or a mirror of it makes plain copies (no link that follows the original)
                let mut next = self.next_id;
                let mut first = None;
                let pieces: Vec<(DVec3, DVec3, DVec3, f64)> = match kind {
                    LinkKind::Mirror(_) => vec![(DVec3::ZERO, DVec3::ZERO, DVec3::Z, 0.0)],
                    k => placements_of(k).map_err(KernelError::Invalid)?,
                };
                for src in sources {
                    let mp = st
                        .meshes
                        .iter()
                        .position(|m| m.id == *src)
                        .ok_or(DocError::NoSuchBody)?;
                    for (translation, pivot, axis, angle) in &pieces {
                        let mut m = (*st.meshes[mp].mesh).clone();
                        let mut name = st.meshes[mp].name.clone();
                        if let LinkKind::Mirror(p) = kind {
                            rolidium_mesh::transform::mirror(
                                &mut m,
                                p.origin.to_array(),
                                p.normal.to_array(),
                            );
                            name = format!("{name} {}", name_word("mirror"));
                        } else {
                            if axis.length() > 1e-9 && angle.abs() > 1e-12 {
                                rolidium_mesh::transform::rotate(
                                    &mut m,
                                    pivot.to_array(),
                                    axis.to_array(),
                                    *angle,
                                );
                            }
                            rolidium_mesh::transform::translate(&mut m, translation.to_array());
                        }
                        let id = next;
                        next += 1;
                        first.get_or_insert(id);
                        let mut b = st.meshes[mp].clone();
                        b.id = id;
                        b.name = name;
                        b.mesh = Arc::new(m);
                        st.meshes.push(b);
                    }
                }
                let mut c = self.done(st, "Pattern");
                c.touched_body = first;
                Ok(c)
            }
            Command::AddLink { kind, sources, name } => {
                let mut next = self.next_id;
                let id = links::create(&mut st, kind.clone(), sources.clone(), name, &mut next)?;
                let results = st
                    .links
                    .iter()
                    .find(|l| l.id == id)
                    .map(|l| l.results.clone())
                    .unwrap_or_default();
                let warnings = st
                    .links
                    .iter()
                    .find(|l| l.id == id)
                    .map(|l| l.warnings.join("; "))
                    .unwrap_or_default();
                let mut c = self.done(st, "Add link");
                c.touched_body = results.first().copied();
                if !warnings.is_empty() {
                    c.notice = Some(warnings);
                }
                Ok(c)
            }
            Command::MoveFeature { body, face, delta } => {
                if !delta.is_finite() {
                    return Err(KernelError::Invalid("The shift must be numbers".into()).into());
                }
                let b = st
                    .bodies
                    .iter_mut()
                    .find(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                b.solid = b.solid.move_feature(*face, *delta)?;
                let mut c = self.done(st, "Move a hole or a pin");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::EditLinkFill { link, fill, near } => {
                let mut next = self.next_id;
                links::edit_fill(&mut st, *link, *fill, *near, &mut next)?;
                let mut c = self.done(st, "Edit link");
                c.touched_body = st_first_result(&c.state, *link);
                Ok(c)
            }
            Command::EditLink { link, kind, name } => {
                let mut next = self.next_id;
                links::edit(&mut st, *link, kind.clone(), name.as_deref(), &mut next)?;
                let results = st
                    .links
                    .iter()
                    .find(|l| l.id == *link)
                    .map(|l| l.results.clone())
                    .unwrap_or_default();
                let warnings = st
                    .links
                    .iter()
                    .find(|l| l.id == *link)
                    .map(|l| l.warnings.join("; "))
                    .unwrap_or_default();
                let mut c = self.done(st, "Edit link");
                c.touched_body = results.first().copied();
                if !warnings.is_empty() {
                    c.notice = Some(warnings);
                }
                Ok(c)
            }
            Command::Unlink { link } => {
                links::unlink(&mut st, *link)?;
                Ok(self.done(st, "Remove link"))
            }
            Command::DeleteLink { link } => {
                links::delete(&mut st, *link)?;
                Ok(self.done(st, "Delete link"))
            }
            Command::CreateGroup { bodies, name, parent } => {
                if bodies.is_empty() {
                    return Err(KernelError::Invalid("select at least one body".into()).into());
                }
                for b in bodies {
                    if !st.bodies.iter().any(|x| x.id == *b) && !st.meshes.iter().any(|x| x.id == *b) {
                        return Err(DocError::NoSuchBody);
                    }
                }
                if let Some(p) = parent {
                    if !st.groups.iter().any(|g| g.id == *p) {
                        return Err(DocError::NoSuchGroup);
                    }
                }
                st.group_counter += 1;
                let name = if name.trim().is_empty() {
                    format!("Group {}", st.group_counter)
                } else {
                    name.trim().to_string()
                };
                for b in bodies {
                    links::remove_from_groups(&mut st, *b);
                }
                st.groups.push(Group {
                    id: self.next_id,
                    name,
                    parent: *parent,
                    visible: true,
                    bodies: bodies.clone(),
                });
                Ok(self.done(st, "Group"))
            }
            Command::MoveToGroup { bodies, group } => {
                if let Some(g) = group {
                    if !st.groups.iter().any(|x| x.id == *g) {
                        return Err(DocError::NoSuchGroup);
                    }
                }
                for b in bodies {
                    if !st.bodies.iter().any(|x| x.id == *b) && !st.meshes.iter().any(|x| x.id == *b) {
                        return Err(DocError::NoSuchBody);
                    }
                    links::remove_from_groups(&mut st, *b);
                    if let Some(g) = group {
                        st.groups.iter_mut().find(|x| x.id == *g).unwrap().bodies.push(*b);
                    }
                }
                Ok(self.done(st, "Move to group"))
            }
            Command::MoveGroup { group, parent } => {
                if !st.groups.iter().any(|g| g.id == *group) {
                    return Err(DocError::NoSuchGroup);
                }
                // not into itself or into one of its own groups
                let mut up = *parent;
                while let Some(p) = up {
                    if p == *group {
                        return Err(KernelError::Invalid("a group cannot be moved into itself".into()).into());
                    }
                    up = st
                        .groups
                        .iter()
                        .find(|g| g.id == p)
                        .ok_or(DocError::NoSuchGroup)?
                        .parent;
                }
                st.groups.iter_mut().find(|g| g.id == *group).unwrap().parent = *parent;
                Ok(self.done(st, "Move group"))
            }
            Command::Ungroup { group } => {
                let g = st
                    .groups
                    .iter()
                    .find(|g| g.id == *group)
                    .cloned()
                    .ok_or(DocError::NoSuchGroup)?;
                for x in st.groups.iter_mut().filter(|x| x.parent == Some(g.id)) {
                    x.parent = g.parent;
                }
                if let Some(pg) = g.parent {
                    if let Some(p) = st.groups.iter_mut().find(|x| x.id == pg) {
                        p.bodies.extend(g.bodies.iter().copied());
                    }
                }
                st.groups.retain(|x| x.id != g.id);
                Ok(self.done(st, "Ungroup"))
            }
            Command::SketchPattern {
                sketch,
                entities,
                pattern,
            } => {
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                let n = sketchops::pattern(sk, entities, pattern)?;
                let mut c = self.done(st, "Sketch pattern");
                c.notice = Some(format!("{n} shape(s) added"));
                Ok(c)
            }
            Command::SketchMirror {
                sketch,
                entities,
                a,
                b,
                keep,
            } => {
                let sk = st
                    .sketches
                    .iter_mut()
                    .find(|s| s.id == *sketch)
                    .ok_or(DocError::NoSuchSketch)?;
                sketchops::mirror(sk, entities, *a, *b, *keep)?;
                Ok(self.done(st, "Sketch mirror"))
            }
            Command::Mirror {
                bodies,
                origin,
                normal,
                keep,
                merge,
            } => {
                if bodies.is_empty() {
                    return Err(KernelError::Invalid("no body is selected".into()).into());
                }
                let mut next = self.next_id;
                let mut first = None;
                for bid in bodies {
                    if let Some(mp) = st.meshes.iter().position(|m| m.id == *bid) {
                        if *merge {
                            return Err(KernelError::Invalid(
                                "A mesh cannot be merged with its mirror image (a mesh is not a solid); mirror it without merging".into(),
                            )
                            .into());
                        }
                        let mut m = (*st.meshes[mp].mesh).clone();
                        rolidium_mesh::transform::mirror(&mut m, origin.to_array(), normal.to_array());
                        if *keep {
                            let id = next;
                            next += 1;
                            first.get_or_insert(id);
                            let mut b = st.meshes[mp].clone();
                            b.id = id;
                            b.name = format!("{} {}", b.name, name_word("mirror"));
                            b.mesh = Arc::new(m);
                            st.meshes.push(b);
                        } else {
                            first.get_or_insert(*bid);
                            st.meshes[mp].mesh = Arc::new(m);
                        }
                        continue;
                    }
                    let pos = st
                        .bodies
                        .iter()
                        .position(|b| b.id == *bid)
                        .ok_or(DocError::NoSuchBody)?;
                    let r = st.bodies[pos].solid.mirrored(*origin, *normal)?;
                    if *merge {
                        let fused = st.bodies[pos].solid.boolean_checked(&r.solid, BooleanOp::Fuse).map_err(|e| {
                            if matches!(
                                e,
                                KernelError::Cancelled
                                    | KernelError::InvalidBecause(rolidium_kernel::NOT_CHECKED_IN_TIME)
                            ) {
                                return DocError::from(e);
                            }
                            DocError::from(KernelError::Invalid("The body does not touch its mirror image, so they cannot be merged into one body. Move it to the plane or use a mirror without merging".into()))
                        })?;
                        let b = &mut st.bodies[pos];
                        b.solid = fused.solid;
                        b.features.clear();
                        first.get_or_insert(*bid);
                    } else if *keep {
                        st.body_counter += 1;
                        let mut features = st.bodies[pos].features.clone();
                        remap_features(&mut features, &r.history);
                        let id = next;
                        next += 1;
                        first.get_or_insert(id);
                        let src = st.bodies[pos].clone();
                        let carried = carried_face_colors(&st, *bid, &src.solid, 0, id, &r.solid, &r.history);
                        st.face_colors.extend(carried);
                        st.bodies.push(Body {
                            id,
                            name: format!("{} {}", src.name, name_word("mirror")),
                            solid: r.solid,
                            color: src.color,
                            visible: true,
                            features,
                            material: src.material,
                        });
                    } else {
                        // the colours of single faces go with their faces to the mirror image
                        let old = st.bodies[pos].solid.clone();
                        let carried = carried_face_colors(&st, *bid, &old, 0, *bid, &r.solid, &r.history);
                        st.face_colors.retain(|(b, _, _)| b != bid);
                        st.face_colors.extend(carried);
                        let b = &mut st.bodies[pos];
                        remap_features(&mut b.features, &r.history);
                        b.solid = r.solid;
                        first.get_or_insert(*bid);
                    }
                }
                let mut c = self.done(st, if *merge { "Mirror and merge" } else { "Mirror" });
                c.touched_body = first;
                Ok(c)
            }
            Command::AddCopies { copies, group } => {
                if copies.is_empty() {
                    return Err(KernelError::Invalid("there is nothing to copy".into()).into());
                }
                let mut next = self.next_id;
                let mut made: Vec<BodyId> = Vec::new();
                let mut names: Vec<String> = st
                    .bodies
                    .iter()
                    .map(|b| b.name.clone())
                    .chain(st.meshes.iter().map(|m| m.name.clone()))
                    .collect();
                for c in copies {
                    let moves =
                        c.translation.length() > 1e-12 || (c.axis.length() > 1e-9 && c.angle.abs() > 1e-12);
                    let q = if c.axis.length() > 1e-9 && c.angle.abs() > 1e-12 {
                        glam::DQuat::from_axis_angle(c.axis.normalize(), c.angle)
                    } else {
                        glam::DQuat::IDENTITY
                    };
                    let id = next;
                    next += 1;
                    made.push(id);
                    match &c.what {
                        Copied::Body(b) => {
                            let name = copy_name(&b.name, &|n| names.iter().any(|x| x == n));
                            names.push(name.clone());
                            let mut features = b.features.clone();
                            // a copy that stays in place is the same solid: the geometry (and its display) is shared, nothing is calculated
                            let solid = if moves {
                                let r = b.solid.moved(c.translation, c.pivot, c.axis, c.angle)?;
                                remap_features(&mut features, &r.history);
                                r.solid
                            } else {
                                b.solid.clone()
                            };
                            st.body_counter += 1;
                            st.bodies.push(Body {
                                id,
                                name,
                                solid,
                                color: b.color,
                                visible: b.visible,
                                features,
                                material: b.material.clone(),
                            });
                            for (a, colour) in &c.face_colors {
                                let mut a = a.clone();
                                if moves {
                                    a.origin = c.pivot + q * (a.origin - c.pivot) + c.translation;
                                    a.normal = q * a.normal;
                                }
                                st.face_colors.push((id, a, *colour));
                            }
                        }
                        Copied::Mesh(m) => {
                            let name = copy_name(&m.name, &|n| names.iter().any(|x| x == n));
                            names.push(name.clone());
                            let mesh = if moves {
                                let mut t = (*m.mesh).clone();
                                if c.axis.length() > 1e-9 && c.angle.abs() > 1e-12 {
                                    rolidium_mesh::transform::rotate(
                                        &mut t,
                                        c.pivot.to_array(),
                                        c.axis.to_array(),
                                        c.angle,
                                    );
                                }
                                rolidium_mesh::transform::translate(&mut t, c.translation.to_array());
                                Arc::new(t)
                            } else {
                                m.mesh.clone()
                            };
                            st.meshes.push(MeshBody {
                                id,
                                name,
                                mesh,
                                ..m.clone()
                            });
                        }
                    }
                }
                if let Some(name) = group {
                    st.group_counter += 1;
                    let taken = |n: &str| st.groups.iter().any(|g| g.name == n);
                    let name = if taken(name) {
                        copy_name(name, &taken)
                    } else {
                        name.clone()
                    };
                    st.groups.push(Group {
                        id: next,
                        name,
                        parent: None,
                        visible: true,
                        bodies: made.clone(),
                    });
                }
                let n = made.len();
                let mut c = self.done(st, if n == 1 { "Copy body" } else { "Copy bodies" });
                c.touched_body = made.first().copied();
                Ok(c)
            }
            Command::RepairBody { body } => {
                let pos = st
                    .bodies
                    .iter()
                    .position(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let before = st.bodies[pos].solid.volume()?;
                let faces_before = st.bodies[pos].solid.face_count();
                let r = st.bodies[pos].solid.unify()?;
                let solid = r.solid.with_limited_tolerance(0.01).unwrap_or(r.solid);
                let after = solid.volume()?;
                // the faces of a body made from a mesh meet within its tolerance: merging them moves the volume by a few millionths
                if !solid.is_valid() || (after - before).abs() > 1e-4 * before.abs().max(1.0) {
                    return Err(KernelError::Invalid(
                        "The repair did not give a valid closed solid of the same volume, so the body was not changed".into(),
                    )
                    .into());
                }
                let faces_after = solid.face_count();
                let b = &mut st.bodies[pos];
                remap_features(&mut b.features, &r.history);
                b.solid = solid;
                let mut c = self.done(st, "Repair body");
                c.touched_body = Some(*body);
                c.notice = Some(format!(
                    "The body has {faces_after} faces now (it had {faces_before})"
                ));
                Ok(c)
            }
            Command::ScaleBodies {
                bodies,
                centre,
                factors,
            } => {
                if bodies.is_empty() {
                    return Err(KernelError::Invalid("no body is selected".into()).into());
                }
                if !(factors.is_finite() && factors.min_element() > 1e-6) {
                    return Err(
                        KernelError::Invalid("the scale factors must be positive numbers".into()).into(),
                    );
                }
                let mut first = None;
                for bid in bodies {
                    first.get_or_insert(*bid);
                    if let Some(mp) = st.meshes.iter().position(|m| m.id == *bid) {
                        let mut m = (*st.meshes[mp].mesh).clone();
                        rolidium_mesh::transform::scale(&mut m, centre.to_array(), factors.to_array());
                        st.meshes[mp].mesh = Arc::new(m);
                        continue;
                    }
                    let pos = st
                        .bodies
                        .iter()
                        .position(|b| b.id == *bid)
                        .ok_or(DocError::NoSuchBody)?;
                    let r = st.bodies[pos].solid.scaled(*centre, *factors)?;
                    let b = &mut st.bodies[pos];
                    remap_features(&mut b.features, &r.history);
                    b.solid = r.solid;
                }
                let mut c = self.done(st, "Scale");
                c.touched_body = first;
                Ok(c)
            }
            Command::DeleteBody { body } if st.meshes.iter().any(|m| m.id == *body) => {
                st.meshes.retain(|m| m.id != *body);
                links::remove_from_groups(&mut st, *body);
                Ok(self.done(st, "Delete mesh"))
            }
            Command::AddMeshes { meshes } => {
                if meshes.is_empty() {
                    return Err(KernelError::Invalid("there is nothing to add".into()).into());
                }
                let mut first = None;
                for (i, n) in meshes.iter().enumerate() {
                    if n.mesh.triangles.is_empty() {
                        return Err(
                            KernelError::Invalid(format!("the mesh '{}' has no triangles", n.name)).into(),
                        );
                    }
                    let id = self.next_id + i as u64;
                    first.get_or_insert(id);
                    st.meshes.push(MeshBody {
                        id,
                        name: if n.name.trim().is_empty() {
                            "Mesh".to_string()
                        } else {
                            n.name.trim().to_string()
                        },
                        mesh: n.mesh.clone(),
                        color: MESH_COLOR,
                        visible: true,
                        verified: n.verified,
                    });
                }
                let mut c = self.done(st, "Import STL");
                c.touched_body = first;
                Ok(c)
            }
            Command::MeshPull {
                body,
                wall,
                distance,
                tilt,
            } => {
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let (m, moved) = meshes::pull(&st.meshes[mp], wall, *distance, *tilt)?;
                let m = Arc::new(m);
                // slanting neighbours are no longer the planes they were: the walls are looked for again
                if let (Some(first), false) = (wall.triangles.first(), *tilt) {
                    meshes::carry_regions(
                        &st.meshes[mp].mesh,
                        &m,
                        meshes::Change::Wall {
                            first_triangle: *first,
                            normal: wall.normal,
                            distance: *distance,
                        },
                        moved,
                    );
                }
                st.meshes[mp].mesh = m;
                let mut c = self.done(st, "Pull wall");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::MeshHole { body, hole, diameter } => {
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                if *diameter <= 1e-6 {
                    // a diameter of nothing closes the hole (or takes the pin off), as for a solid: the cylinder is joined to the mesh or cut out of it
                    let m = meshbool::close_round(&st.meshes[mp].mesh, hole)?;
                    st.meshes[mp].mesh = Arc::new(m);
                    st.meshes[mp].verified = true;
                    let mut c = self.done(st, if hole.is_hole { "Close hole" } else { "Remove pin" });
                    c.touched_body = Some(*body);
                    return Ok(c);
                }
                let (m, moved) = meshes::hole(&st.meshes[mp], hole, *diameter)?;
                let m = Arc::new(m);
                if let Some(first) = hole.triangles.first() {
                    meshes::carry_regions(
                        &st.meshes[mp].mesh,
                        &m,
                        meshes::Change::Hole {
                            first_triangle: *first,
                            diameter: *diameter,
                        },
                        moved,
                    );
                }
                st.meshes[mp].mesh = m;
                let mut c = self.done(st, "Hole diameter");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::ConvertMesh {
                body,
                tolerance,
                round,
                keep,
            } => {
                let started = std::time::Instant::now();
                progress::set("Checking the mesh", 0.0);
                if !(tolerance.is_finite() && *tolerance >= 1e-4 && *tolerance <= 5.0) {
                    return Err(KernelError::Invalid(
                        "the accuracy of the conversion must be between 0.0001 and 5 mm".into(),
                    )
                    .into());
                }
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let mut mesh = st.meshes[mp].mesh.clone();
                let stop = || rolidium_kernel::cancel_requested();
                let mut report = rolidium_mesh::check::check(&mesh);
                let mut filled_holes = 0;
                if report.open_edges > 0 || report.inconsistent_edges > 0 {
                    // loose joints and turned triangles are mended on a copy (the mesh itself is not changed), small flat holes are patched; a hole that is big or
                    // curved stops the conversion with the reason
                    let name = st.meshes[mp].name.clone();
                    let (fixed, n) = meshbool::prepare(&mesh, &name)?;
                    filled_holes = n;
                    mesh = Arc::new(fixed);
                    report = rolidium_mesh::check::check(&mesh);
                }
                // places where two parts of the model touch along an edge: separated on the working copy (the mesh itself is not changed; the check offers the same as a repair)
                let mut pinches = 0;
                if report.non_manifold_edges > 0 {
                    let mut fixed = (*mesh).clone();
                    pinches = rolidium_mesh::check::separate_pinches(&mut fixed);
                    if pinches == 0 || rolidium_mesh::check::check(&fixed).non_manifold_edges > 0 {
                        return Err(KernelError::Invalid(format!(
                            "The mesh has {} edges that more than two faces share (two parts touch along an edge), so it cannot be made one solid. It stays a mesh",
                            report.non_manifold_edges
                        ))
                        .into());
                    }
                    mesh = Arc::new(fixed);
                }
                // a mesh of several pieces becomes a solid for every piece
                let parts = rolidium_mesh::check::split_components(&mesh);
                let mut made_all: Vec<(Solid, meshsolid::MadeSolid)> = Vec::new();
                for (k, part) in parts.iter().enumerate() {
                    progress::set(
                        if parts.len() > 1 {
                            "Converting a piece of the mesh"
                        } else {
                            "Checking the mesh"
                        },
                        k as f32 / parts.len() as f32,
                    );
                    made_all.push(meshsolid::solid_from_mesh(part, *tolerance, *round, &stop)?);
                }
                progress::clear();
                let mut kinds = [0usize; 6];
                for (solid, _) in &made_all {
                    for f in solid.faces() {
                        let k = solid
                            .face_info(f)
                            .map(|i| i.kind)
                            .unwrap_or(rolidium_kernel::FaceKind::Other);
                        kinds[match k {
                            rolidium_kernel::FaceKind::Plane => 0,
                            rolidium_kernel::FaceKind::Cylinder => 1,
                            rolidium_kernel::FaceKind::Cone => 2,
                            rolidium_kernel::FaceKind::Sphere => 3,
                            rolidium_kernel::FaceKind::Torus => 4,
                            rolidium_kernel::FaceKind::Other => 5,
                        }] += 1;
                    }
                }
                let single: usize = made_all.iter().map(|(_, m)| m.single).sum();
                let area_total: f64 = parts
                    .iter()
                    .map(|p| (0..p.triangles.len()).map(|t| p.normal_area(t).1).sum::<f64>())
                    .sum();
                let weigh = |f: &dyn Fn(&meshsolid::MadeSolid) -> f64| -> f64 {
                    if area_total <= 0.0 {
                        return 0.0;
                    }
                    made_all
                        .iter()
                        .zip(&parts)
                        .map(|((_, m), p)| {
                            f(m) * (0..p.triangles.len()).map(|t| p.normal_area(t).1).sum::<f64>()
                        })
                        .sum::<f64>()
                        / area_total
                };
                let report = meshes::ConvertReport {
                    kinds,
                    single,
                    single_share: weigh(&|m| m.single_area),
                    round_share: weigh(&|m| m.stats.round_area),
                    route: made_all.iter().map(|(_, m)| m.route).max().unwrap_or(0),
                    max_deviation: made_all.iter().map(|(_, m)| m.max_deviation).fold(0.0, f64::max),
                    tolerance: *tolerance,
                    volume_mesh: mesh.signed_volume(),
                    volume_solid: made_all.iter().map(|(s, _)| s.volume().unwrap_or(0.0)).sum(),
                    seconds: started.elapsed().as_secs_f64(),
                    triangles: mesh.triangles.len(),
                    kept: *keep,
                    rounded_values: made_all.iter().map(|(_, m)| m.rounded).sum(),
                };
                let name = st.meshes[mp].name.clone();
                let color = st.meshes[mp].color;
                let first_id = self.next_id;
                let count = made_all.len();
                for (k, (solid, _)) in made_all.into_iter().enumerate() {
                    st.body_counter += 1;
                    st.bodies.push(Body {
                        id: first_id + k as u64,
                        name: if k == 0 {
                            name.clone()
                        } else {
                            format!("{name} ({})", k + 1)
                        },
                        solid,
                        color,
                        visible: true,
                        features: Vec::new(),
                        material: None,
                    });
                }
                if *keep {
                    st.meshes[mp].visible = false;
                } else {
                    st.meshes.remove(mp);
                    links::remove_from_groups(&mut st, *body);
                }
                meshes::keep_report(first_id, report);
                let mut c = self.done(st, "Convert mesh to solid");
                c.touched_body = Some(first_id);
                let mut notes: Vec<String> = Vec::new();
                if let Some(t) = meshbool::filled_text(filled_holes) {
                    notes.push(t);
                }
                if pinches > 0 {
                    notes.push(format!(
                        "{pinches} edges where two parts of the mesh touched were separated"
                    ));
                }
                if count > 1 {
                    notes.push(format!(
                        "the mesh had {count} separate pieces: a solid was made of each"
                    ));
                }
                c.notice = if notes.is_empty() {
                    None
                } else {
                    Some(notes.join("; "))
                };
                Ok(c)
            }
            Command::MeshSimplify {
                body,
                target,
                keep_features,
            } => {
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let stop = || rolidium_kernel::cancel_requested();
                let o = rolidium_mesh::simplify::Options {
                    target: match target {
                        meshes::SimplifyTarget::Percent(p) => rolidium_mesh::simplify::Target::Percent(*p),
                        meshes::SimplifyTarget::Triangles(n) => {
                            rolidium_mesh::simplify::Target::Triangles(*n)
                        }
                    },
                    keep_features: *keep_features,
                    ..Default::default()
                };
                let r = rolidium_mesh::simplify::simplify(&st.meshes[mp].mesh, &o, &stop)
                    .ok_or(KernelError::Cancelled)?;
                if r.triangles_after >= r.triangles_before {
                    return Err(KernelError::Invalid(if r.reason.is_empty() {
                        "The mesh cannot be simplified any further".to_string()
                    } else {
                        r.reason.clone()
                    })
                    .into());
                }
                let text = meshes::simplify_text(&r);
                st.meshes[mp].mesh = Arc::new(r.mesh);
                let mut c = self.done(st, "Simplify mesh");
                c.touched_body = Some(*body);
                c.notice = Some(text);
                Ok(c)
            }
            Command::StretchInPlane {
                body,
                point,
                normal,
                distance,
            } => {
                if !(point.is_finite()
                    && normal.is_finite()
                    && normal.length() > 1e-9
                    && distance.is_finite())
                    || distance.abs() < 1e-6
                {
                    return Err(KernelError::Invalid(
                        "the plane and the distance must be numbers, the distance not zero".into(),
                    )
                    .into());
                }
                if let Some(mp) = st.meshes.iter().position(|m| m.id == *body) {
                    let r = rolidium_mesh::planesweep::sweep_in_plane(
                        &st.meshes[mp].mesh,
                        point.to_array(),
                        normal.to_array(),
                        *distance,
                    )
                    .map_err(KernelError::Invalid)?;
                    st.meshes[mp].mesh = Arc::new(r.mesh);
                    let mut c = self.done(st, "Stretch");
                    c.touched_body = Some(*body);
                    return Ok(c);
                }
                let bp = st
                    .bodies
                    .iter()
                    .position(|b| b.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let solid = st.bodies[bp].solid.stretched(*point, *normal, *distance)?;
                st.bodies[bp].solid = solid;
                st.bodies[bp].features.clear();
                let mut c = self.done(st, "Stretch");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::MeshScale {
                body,
                centre,
                factors,
            } => {
                if !(factors.is_finite() && factors.min_element().abs() > 1e-9) {
                    return Err(
                        KernelError::Invalid("the scale factors must be non-zero numbers".into()).into(),
                    );
                }
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let mut m = (*st.meshes[mp].mesh).clone();
                rolidium_mesh::transform::scale(&mut m, centre.to_array(), factors.to_array());
                st.meshes[mp].mesh = Arc::new(m);
                let mut c = self.done(st, "Scale");
                c.touched_body = Some(*body);
                Ok(c)
            }
            Command::MeshRepair { body, kind } => {
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let (m, what) = meshes::repair(&st.meshes[mp], *kind);
                let rep = rolidium_mesh::check::check(&m);
                st.meshes[mp].verified = rep.is_watertight();
                st.meshes[mp].mesh = Arc::new(m);
                let mut c = self.done(st, "Repair mesh");
                c.touched_body = Some(*body);
                c.notice = Some(what);
                Ok(c)
            }
            Command::MeshText { body, params } => self.mesh_text(st, *body, params),
            Command::MeshPattern { body, count, step } => {
                if *count < 2 || *count as usize > MAX_PIECES {
                    return Err(KernelError::Invalid(format!(
                        "the number of pieces must be between 2 and {MAX_PIECES}"
                    ))
                    .into());
                }
                let mp = st
                    .meshes
                    .iter()
                    .position(|m| m.id == *body)
                    .ok_or(DocError::NoSuchBody)?;
                let mut first = None;
                for i in 1..*count as u64 {
                    let mut m = (*st.meshes[mp].mesh).clone();
                    rolidium_mesh::transform::translate(&mut m, (*step * i as f64).to_array());
                    let id = self.next_id + i - 1;
                    first.get_or_insert(id);
                    let mut b = st.meshes[mp].clone();
                    b.id = id;
                    b.mesh = Arc::new(m);
                    st.meshes.push(b);
                }
                let mut c = self.done(st, "Pattern");
                c.touched_body = first;
                Ok(c)
            }
            Command::DeleteBody { body } => {
                let n = st.bodies.len();
                // a link that made the body, or works on it, goes with it (the other bodies it made stay as they are)
                let ends: Vec<LinkId> = st
                    .links
                    .iter()
                    .filter(|l| {
                        l.results.contains(body)
                            || l.kind.mode().target() == Some(*body)
                            || l.sources.contains(body)
                    })
                    .map(|l| l.id)
                    .collect();
                if st.bodies.iter().any(|b| b.id == *body) {
                    for id in ends {
                        links::unlink(&mut st, id)?;
                    }
                }
                st.bodies.retain(|b| b.id != *body);
                if st.bodies.len() == n {
                    return Err(DocError::NoSuchBody);
                }
                for s in st.sketches.iter_mut().filter(|s| s.target == Some(*body)) {
                    s.target = None; // the sketch stays, pulling it now makes a new body
                }
                Ok(self.done(st, "Delete body"))
            }
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Document {
    current: Arc<State>,
    undo: Vec<(Arc<State>, String)>,
    redo: Vec<(Arc<State>, String)>,
    next_id: u64,
    revision: u64,
    /// The state that is on disk (or the empty start state); `None` after loading a recovery file.
    saved: Option<Arc<State>>,
    /// File content this program does not know; written back unchanged on save.
    pub extras: file::Extras,
    /// The remarks of the commands since somebody took them (R4-2: the command line and the MCP server say every one, also those of commands that nothing else is told about).
    pub remarks: Vec<String>,
    /// Which document this is (a new one, an opened file): Undo and Redo keep it. The numbers of the bodies and links of the MCP are bound to it.
    lineage: u64,
}

/// A helix of a face may not be higher than the face.
fn check_face_limit(height: f64, limit: f64) -> Result<(), DocError> {
    if height > limit + 1e-6 {
        return Err(KernelError::Invalid(format!(
            "The helix would leave the face. The largest height is {} mm",
            (limit * 1e6).round() / 1e6
        ))
        .into());
    }
    Ok(())
}

impl Document {
    pub fn new() -> Self {
        static LINEAGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut d = Document {
            next_id: 1,
            lineage: LINEAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ..Default::default()
        };
        d.saved = Some(d.current.clone());
        d
    }

    /// Which document this is; it changes with `new` and with opening a file, not with Undo or Redo.
    pub fn lineage(&self) -> u64 {
        self.lineage
    }

    /// True if the model differs from what was last saved or opened.
    pub fn is_dirty(&self) -> bool {
        !self.saved.as_ref().is_some_and(|s| Arc::ptr_eq(s, &self.current))
    }

    /// Declares the current state as saved.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.current.clone());
    }

    /// Declares that `state` (a snapshot taken when saving started) is what is on disk; the document stays
    /// changed if it moved on meanwhile.
    pub fn mark_saved_state(&mut self, state: Arc<State>) {
        self.saved = Some(state);
    }

    /// Forgets that the current state is saved (a recovered document counts as changed).
    pub fn mark_dirty(&mut self) {
        self.saved = None;
    }

    /// The kind of link for a loft through `profiles` (what `Command::Loft` would make, but following its sources); the result is calculated
    /// once to find the body it works on. Use it with `Command::AddLink`.
    pub fn loft_link(&self, profiles: &[LoftRef], ruled: bool, mode: LoftMode) -> Result<LinkKind, DocError> {
        generate::loft_kind(self.state(), profiles, ruled, mode, LoftJoin::Direct)
    }

    /// The body that a loft through `profiles` makes (the join itself, before it is merged with anything): what the Loft tool shows before Apply.
    pub fn loft_solid(
        st: &State,
        profiles: &[LoftRef],
        ruled: bool,
        join: LoftJoin,
    ) -> Result<Solid, DocError> {
        generate::loft(st, profiles, ruled, join).map(|m| m.tool)
    }

    /// The preview of a tangent join of two profiles (see `rolidium_kernel::Solid::loft_tangent_preview`): the outline carried along the path and the natural lengths of the tangents.
    pub fn loft_preview(
        &self,
        profiles: &[LoftRef],
        start: f64,
        end: f64,
    ) -> Result<rolidium_kernel::TangentPreview, DocError> {
        generate::loft_preview(self.state(), profiles, start, end)
    }

    /// The signed distance a region of a sketch is pulled by in `mode` (see [`PullMode::apply_region`]): what the pull and its preview use.
    pub fn region_pull_distance(
        &self,
        sketch: SketchId,
        region: usize,
        distance: f64,
        mode: PullMode,
    ) -> f64 {
        let st = self.state();
        let Some(sd) = st.sketches.iter().find(|s| s.id == sketch) else {
            return distance;
        };
        if sd.target.is_none() || sd.fill {
            return distance;
        }
        mode.apply_region(distance, || {
            sd.sketch
                .regions()
                .get(region)
                .is_some_and(|r| region_runs_beside(st, sd, r))
        })
    }

    /// Whether a pull of a region by `distance` in `mode` adds material (the colour of its preview, D174): Add and New add, Cut cuts, Auto cuts only where the
    /// volume reaches into a body (see [`region_pull_enters`]).
    pub fn region_pull_adds(&self, sketch: SketchId, region: usize, distance: f64, mode: PullMode) -> bool {
        let st = self.state();
        let Some(sd) = st.sketches.iter().find(|s| s.id == sketch) else {
            return distance >= 0.0;
        };
        if sd.fill {
            return true;
        }
        let distance = self.region_pull_distance(sketch, region, distance, mode);
        match mode {
            PullMode::Add | PullMode::New => true,
            PullMode::Cut => false,
            PullMode::Auto => {
                // as the pull does: on a wall of a mesh only outwards adds; elsewhere outwards adds, and inwards it cuts only where it reaches into a body
                if sd.target.is_some_and(|t| st.meshes.iter().any(|m| m.id == t)) {
                    distance > 0.0
                } else {
                    distance >= 0.0
                        || !sd
                            .sketch
                            .regions()
                            .get(region)
                            .is_some_and(|r| region_pull_enters(st, sd, r, distance))
                }
            }
        }
    }

    /// `loft_link` with the way the two ends are joined.
    pub fn loft_link_joined(
        &self,
        profiles: &[LoftRef],
        ruled: bool,
        mode: LoftMode,
        join: LoftJoin,
    ) -> Result<LinkKind, DocError> {
        // the link keeps the radius of an arc elbow as a number: "the largest" is worked out now, so a move of a body does not change the bend (D173)
        let join = match join {
            LoftJoin::Arc { radius: None } => LoftJoin::Arc {
                radius: generate::loft_join_advice(self.state(), profiles)?
                    .meet
                    .map(|m| m.largest_radius()),
            },
            j => j,
        };
        generate::loft_kind(self.state(), profiles, ruled, mode, join)
    }

    /// The kind of join offered for two profiles (on one axis the direct join, the same profiles whose axes meet an elbow, anything else the smooth join) and what the
    /// elbows need: where the axes meet, the largest radius of an arc, how many mm are missing.
    pub fn loft_join_advice(&self, profiles: &[LoftRef]) -> Result<rolidium_kernel::JoinAdvice, DocError> {
        generate::loft_join_advice(self.state(), profiles)
    }

    /// The same for a sweep of `profile` along `path`.
    pub fn sweep_link(
        &self,
        profile: &LoftRef,
        path: &SweepPath,
        rounded: bool,
        mode: SweepMode,
    ) -> Result<LinkKind, DocError> {
        generate::sweep_kind(self.state(), profile, path, rounded, mode).map_err(|e| match e {
            // R3-4: a profile flush with the surface of a thread says what to change
            DocError::Kernel(KernelError::Cancelled) => e,
            DocError::Kernel(_) => threadcut::flush_profile_advice(self.state(), profile, path)
                .map(|t| KernelError::Invalid(t).into())
                .unwrap_or(e),
            _ => e,
        })
    }

    /// Why a path cannot carry a profile in a sweep, found before anything is calculated (the path lies in the plane of the profile); `None` when it can.
    pub fn sweep_path_problem(&self, profile: &LoftRef, path: &SweepPath) -> Option<DocError> {
        generate::sweep_path_problem(self.state(), profile, path).err()
    }

    /// A curve of a pattern or a sweep as a polyline (and whether it is closed): the shapes of a sketch that continue each other, a curve, edges of a body.
    pub fn path_polyline(&self, path: &SweepPath) -> Result<(Vec<DVec3>, bool), DocError> {
        generate::path_polyline(self.state(), path)
    }

    pub fn state(&self) -> &Arc<State> {
        &self.current
    }
    pub fn bodies(&self) -> &[Body] {
        &self.current.bodies
    }
    pub fn meshes(&self) -> &[MeshBody] {
        &self.current.meshes
    }
    pub fn mesh(&self, id: BodyId) -> Option<&MeshBody> {
        self.current.meshes.iter().find(|m| m.id == id)
    }
    pub fn curves(&self) -> &[CurveDoc] {
        &self.current.curves
    }

    pub fn curve(&self, id: CurveId) -> Option<&CurveDoc> {
        self.current.curves.iter().find(|c| c.id == id)
    }

    pub fn sketches(&self) -> &[SketchDoc] {
        &self.current.sketches
    }
    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.current.bodies.iter().find(|b| b.id == id)
    }
    pub fn sketch(&self, id: SketchId) -> Option<&SketchDoc> {
        self.current.sketches.iter().find(|s| s.id == id)
    }

    /// The sketch is a source of a link (a loft, a sweep, a path, the rectangle of a fill): it is not joined with others (D171).
    pub fn sketch_is_used(&self, id: SketchId) -> bool {
        sketch_used(&self.current, id)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// How many steps of Undo there are.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// The last `n` steps of Undo become one step (the state they started from is kept, the name is the one of the last): a call of a tool of the live MCP may be several
    /// commands (a body and its name), and Ctrl+Z should take back the whole call.
    pub fn merge_undo_steps(&mut self, n: usize) {
        if n >= 2 && self.undo.len() >= n {
            let start = self.undo.len() - n;
            let first = self.undo[start].0.clone();
            let label = self.undo.last().map(|u| u.1.clone()).unwrap_or_default();
            self.undo.truncate(start);
            self.undo.push((first, label));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|(_, l)| l.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|(_, l)| l.as_str())
    }

    /// Prepares a command for (possibly off-thread) execution.
    /// The sketch an end face of a loft (or the start face of a sweep) comes from.
    pub fn end_face(&self, body: BodyId, face: FaceId) -> Option<EndFace> {
        endface::end_face_of(&self.current, body, face)
    }

    /// The circle that is the whole profile of an end face: its entity, its centre and radius.
    pub fn end_circle(
        &self,
        ef: &EndFace,
    ) -> Option<(rolidium_sketch::EntityId, rolidium_sketch::DVec2, f64)> {
        endface::end_circle(&self.current, ef)
    }

    pub fn plan(&self, command: Command) -> Job {
        // R3-3: a command made in place of the last step is made on the state before it, and only while that step is the last one (else it is refused)
        if let Command::ReplaceLast {
            revision,
            command: inner,
        } = &command
        {
            let before = self.undo.last().map(|u| u.0.clone());
            return match before.filter(|_| *revision == self.revision) {
                Some(base) => Job {
                    command,
                    base,
                    base_revision: self.revision,
                    next_id: self.next_id,
                },
                None => Job {
                    command: Command::ReplaceLast {
                        revision: u64::MAX,
                        command: inner.clone(),
                    },
                    base: self.current.clone(),
                    base_revision: self.revision,
                    next_id: self.next_id,
                },
            };
        }
        Job {
            command,
            base: self.current.clone(),
            base_revision: self.revision,
            next_id: self.next_id,
        }
    }

    /// Applies a computed result. Fails with [`DocError::Stale`] if the document changed meanwhile.
    pub fn commit(&mut self, c: Computed) -> Result<(), DocError> {
        if c.base_revision != self.revision {
            return Err(DocError::Stale);
        }
        let max_id = c
            .state
            .bodies
            .iter()
            .map(|b| b.id)
            .chain(c.state.meshes.iter().map(|m| m.id))
            .chain(c.state.sketches.iter().map(|s| s.id))
            .chain(c.state.curves.iter().map(|s| s.id))
            .chain(c.state.links.iter().map(|l| l.id))
            .chain(c.state.groups.iter().map(|g| g.id))
            .max()
            .unwrap_or(0);
        if c.replace_last {
            // R3-3: the step is made again in place of the last one: Undo goes back to the state before both
            let Some(last) = self.undo.last_mut() else {
                return Err(DocError::Stale);
            };
            last.1 = c.label;
            self.current = Arc::new(c.state);
        } else {
            self.undo
                .push((std::mem::replace(&mut self.current, Arc::new(c.state)), c.label));
            if c.join_undo {
                self.merge_undo_steps(2);
            }
        }
        // (nobody takes them in the window, which shows them itself)
        self.remarks.truncate(20);
        self.remarks.extend(c.notice);
        self.redo.clear();
        self.next_id = self.next_id.max(max_id + 1);
        self.revision += 1;
        Ok(())
    }

    /// Synchronous convenience: plan, run and commit.
    pub fn apply(&mut self, command: Command) -> Result<Computed, DocError> {
        let c = self.plan(command).run()?;
        self.commit(c.clone())?;
        Ok(c)
    }

    /// The faces of a body that have a colour of their own, by the number of the face now.
    /// What [`Command::AddCopies`] needs to copy the bodies and meshes `ids` of this document (in the order of the document): the copies stay in place until the caller moves them.
    pub fn copies_of(&self, ids: &[BodyId]) -> Vec<BodyCopy> {
        let st = &self.current;
        let mut out = Vec::new();
        for b in st.bodies.iter().filter(|b| ids.contains(&b.id)) {
            let colours = st
                .face_colors
                .iter()
                .filter(|(id, _, _)| *id == b.id)
                .map(|(_, a, c)| (a.clone(), *c))
                .collect();
            out.push(BodyCopy::in_place(Copied::Body(Box::new(b.clone())), colours));
        }
        for m in st.meshes.iter().filter(|m| ids.contains(&m.id)) {
            out.push(BodyCopy::in_place(Copied::Mesh(m.clone()), Vec::new()));
        }
        out
    }

    pub fn face_colors_of(&self, body: BodyId) -> Vec<(u32, [f32; 3])> {
        face_colors_in(&self.current, body)
    }
}

/// The faces of a body of any state that have a colour of their own, by the number of the face in that state.
pub fn face_colors_in(st: &State, body: BodyId) -> Vec<(u32, [f32; 3])> {
    {
        let Some(b) = st.bodies.iter().find(|b| b.id == body) else {
            return Vec::new();
        };
        st.face_colors
            .iter()
            .filter(|(id, _, _)| *id == body)
            .filter_map(|(_, a, c)| a.find(&b.solid).map(|f| (f.0, *c)))
            .collect()
    }
}

impl Document {
    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some((prev, label)) => {
                self.redo
                    .push((std::mem::replace(&mut self.current, prev), label));
                self.revision += 1;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some((next, label)) => {
                self.undo
                    .push((std::mem::replace(&mut self.current, next), label));
                self.revision += 1;
                true
            }
            None => false,
        }
    }
}

/// Why a combine did not work, in words that say what to do (0.4.2): the input is not a valid solid, the bodies are apart (how far), they only touch (share no volume), they
/// overlap but the result is not reliable (numerical tolerance). `a` is the target as it is now, `b` the tool.
/// A gap in millimetres for a message: two decimals, three below a tenth.
fn fmt_gap(d: f64) -> String {
    if d < 0.1 {
        format!("{d:.3}")
    } else {
        format!("{d:.2}")
    }
}

pub fn explain_combine(
    a: &Solid,
    b: &Solid,
    name_a: &str,
    name_b: &str,
    op: CombineOp,
    tolerance: f64,
) -> String {
    for (s, n) in [(a, name_a), (b, name_b)] {
        if !s.is_valid() {
            return format!(
                "The body '{n}' is not a valid solid (describe_model shows valid=false for it), so the operation cannot be made. Rebuild that body (for example from its sketch), or remove the feature that broke it with undo."
            );
        }
    }
    // clearly apart by the meshes (an exact distance of two lofted bodies that touch takes tens of seconds): else they touch or overlap
    let mut d = a.quick_distance(b).unwrap_or(0.0);
    // the meshes may be too coarse to see a gap of a tenth of a millimetre: the exact distance (a merge that failed has time for it)
    if op == CombineOp::Merge && d <= 1e-6 {
        d = a.distance_to(b).unwrap_or(0.0);
    }
    // a gap that is small and meant to be closed: the program does not fill more than 0.05 mm without being asked
    let allowed = if tolerance > 0.0 {
        tolerance
    } else {
        rolidium_kernel::DEFAULT_MAX_FUZZY
    };
    if op == CombineOp::Merge && d > 1e-6 && d <= 0.4 && d > allowed {
        // the tolerances that the merge tries are 0.1, 0.25, 0.5 and 1 mm: the first that is well above the gap
        let t = [0.1, 0.25, 0.5, 1.0]
            .into_iter()
            .find(|v| *v > 1.5 * d)
            .unwrap_or(1.0);
        return format!(
            "The bodies '{name_a}' and '{name_b}' do not touch exactly: the gap is about {d:.2} mm (a clearance, or a modelling inaccuracy). Merge with a tolerance of {t:.2} mm? (the tool combine_bodies takes `tolerance: {t:.2}`, the window asks)",
            t = t
        );
    }
    if d > 1e-6 {
        return match op {
            CombineOp::Merge => format!(
                "The bodies '{name_a}' and '{name_b}' are apart: the nearest points are {d:.3} mm from each other, so they do not touch or overlap and cannot be merged into one solid. Move one of them with move_body so that they touch or overlap, or keep them as two bodies (group_bodies makes them move together)."
            ),
            CombineOp::Cut => format!(
                "There is nothing to cut: the bodies '{name_a}' and '{name_b}' are apart (the nearest points are {d:.3} mm from each other). Move the tool into the target first."
            ),
            CombineOp::Intersect => format!(
                "There is no common part: the bodies '{name_a}' and '{name_b}' are apart (the nearest points are {d:.3} mm from each other)."
            ),
        };
    }
    // they touch or overlap: how much do they share?
    // a common part with no body is no failure: they share nothing (D176: two cylinders end to end were said to fail in the kernel)
    let shared = match a.boolean_pieces(b, BooleanOp::Common) {
        Ok(v) => Some(v.iter().filter_map(|s| s.volume().ok()).sum::<f64>()),
        Err(KernelError::InvalidBecause(m)) if m == rolidium_kernel::NOTHING_LEFT => Some(0.0),
        Err(_) => None,
    };
    let scale = a.volume().unwrap_or(0.0).min(b.volume().unwrap_or(0.0)).max(1e-9);
    match shared {
        Some(v) if v <= 1e-7 * scale => match op {
            CombineOp::Merge => format!(
                "The bodies '{name_a}' and '{name_b}' touch with a face or an edge and share no volume, and the calculation of the merge did not give a closed solid. The program already tried a tolerance growing up to 0.25 mm and glued faces; the bodies probably meet only along an edge or at a point: let them overlap a little (move one of them by 0.01 mm into the other), then merge."
            ),
            CombineOp::Cut => format!(
                "There is nothing to cut: the bodies '{name_a}' and '{name_b}' only touch (a face on a face) and share no volume. Move the tool 0.01 mm into the target, or make it slightly larger."
            ),
            CombineOp::Intersect => format!(
                "There is no common part: the bodies '{name_a}' and '{name_b}' only touch and share no volume."
            ),
        },
        Some(v) => format!(
            "The bodies '{name_a}' and '{name_b}' really overlap (by about {v:.2} mm3), but the result of the operation is not reliable: faces of the two bodies lie almost on each other (numerical tolerance), so nothing was changed. The program already tried the operation with a tolerance growing up to 0.25 mm and with the faces glued; combine the bodies in another order, or make the tool 0.01 mm larger or smaller."
        ),
        None => format!(
            "The calculation with the bodies '{name_a}' and '{name_b}' failed in the kernel (their faces lie on each other or very near), so nothing was changed. The program already tried a tolerance growing up to 0.25 mm and glued faces; combine the bodies in another order."
        ),
    }
}

/// Safety net for Combine: the volume of the result must be possible for the volumes of the inputs.
/// A merge is at least the larger input and at most the sum; a cut is at most the target (and positive);
/// an intersection is at most the smaller input (and positive).
pub fn combine_volume_ok(op: BooleanOp, target: f64, tool: f64, result: f64) -> bool {
    let tol = 1e-4 * (target + tool).max(1e-3);
    if !result.is_finite() {
        return false;
    }
    match op {
        // a merge of bodies that nearly touch (a gap of a few hundredths of a millimetre) may fill the gap: up to two thousandths more than the sum (D125)
        BooleanOp::Fuse => result >= target.max(tool) - tol && result <= target + tool + 20.0 * tol,
        BooleanOp::Cut => result > 0.0 && result <= target + tol,
        BooleanOp::Common => result > 0.0 && result <= target.min(tool) + tol,
    }
}

/// How far a face reaches from an edge, across the edge, as a limit for a round on a right-angled edge: the tangent line of the round lies as far from the edge as the radius, so a
/// radius that is as large as the face is deep does not fit. Only what can be said safely is said (a limit that is too large does no harm, one that is too small would): a straight edge of a
/// plane face (how far the outline goes across the edge in the plane) and a circular edge of a cylinder (how far the outline goes along the axis), and only where the two faces of the
/// edge are square to each other; `None` for anything else.
fn round_depth_limit(
    solid: &Solid,
    edge: rolidium_kernel::EdgeId,
    faces: &[rolidium_kernel::FaceId],
) -> Option<f64> {
    use rolidium_kernel::{EdgeKind, FaceKind};
    let e = solid.edge_info(edge).ok()?;
    let mut infos = Vec::new();
    for f in faces {
        infos.push((*f, solid.face_info(*f).ok()?));
    }
    if infos.len() != 2 {
        return None;
    }
    // the faces are square to each other: two planes with normals at a right angle, or a plane and a cylinder whose axis is its normal (a circle edge)
    let square = match (infos[0].1.kind, infos[1].1.kind) {
        (FaceKind::Plane, FaceKind::Plane) => {
            infos[0]
                .1
                .normal
                .normalize_or_zero()
                .dot(infos[1].1.normal.normalize_or_zero())
                .abs()
                < 1e-6
        }
        (FaceKind::Plane, FaceKind::Cylinder) => {
            infos[0]
                .1
                .normal
                .normalize_or_zero()
                .dot(infos[1].1.normal.normalize_or_zero())
                .abs()
                > 1.0 - 1e-6
        }
        (FaceKind::Cylinder, FaceKind::Plane) => {
            infos[0]
                .1
                .normal
                .normalize_or_zero()
                .dot(infos[1].1.normal.normalize_or_zero())
                .abs()
                > 1.0 - 1e-6
        }
        _ => false,
    };
    if !square {
        return None;
    }
    let mut limit: Option<f64> = None;
    for (f, i) in &infos {
        let outline = solid.face_outline(*f, 0.2).ok()?;
        let pts = outline
            .iter()
            .flatten()
            .map(|q| DVec3::new(q.x as f64, q.y as f64, q.z as f64));
        let depth = match (i.kind, e.kind) {
            (FaceKind::Plane, EdgeKind::Line) => {
                let d = (e.end - e.start).normalize_or_zero();
                let u = i.normal.normalize_or_zero().cross(d).normalize_or_zero();
                if u == DVec3::ZERO {
                    return None;
                }
                pts.map(|q| ((q - e.start).dot(u)).abs()).fold(0.0, f64::max)
            }
            (FaceKind::Cylinder, EdgeKind::Circle) => {
                let a = i.normal.normalize_or_zero();
                pts.map(|q| ((q - e.start).dot(a)).abs()).fold(0.0, f64::max)
            }
            _ => continue,
        };
        limit = Some(limit.map_or(depth, |l: f64| l.min(depth)));
    }
    limit.filter(|l| *l > 1e-6)
}

/// Rounds the edges with `size`, or, where that does not go through, with the largest radius that does (the notice says how many edges got less). The search is short, because
/// every try is a whole round of the body in the kernel (a body of many faces took seconds for one, and the search by halving and narrowing took about fifty tries: three minutes):
/// the radius of an edge is limited beforehand by how deep its faces are (`round_depth_limit`; nine tenths of it, so that no sliver of a tenth of the face is left standing), and then all the edges are tried together with a step of a few per cent
/// down, once more between the last two. Every try asks if the user cancelled, tells how far it is and the result is written to the log with its time.
fn round_edges_fit(
    solid: &Solid,
    ids: &[rolidium_kernel::EdgeId],
    size: f64,
) -> Result<(Solid, rolidium_kernel::History, usize), DocError> {
    use rolidium_kernel::{EdgeId, FaceId};
    let t0 = std::time::Instant::now();
    let mut tries = 0usize;
    let stage = "Looking for the largest radius that fits";
    let finish = |tries: usize, how: &str| {
        rolidium_kernel::journal::note("round-fit-done", || {
            // (not a format! with holes: the test of the translations takes those for texts of the window)
            [
                ids.len().to_string(),
                "edges".into(),
                size.to_string(),
                "mm".into(),
                tries.to_string(),
                "tries".into(),
                how.to_string(),
                t0.elapsed().as_secs_f64().to_string(),
                "s".into(),
            ]
            .join(" ")
        });
        progress::clear();
    };
    progress::set(stage, 0.0);
    let first = solid.fillet(ids, size);
    tries += 1;
    if let Ok(r) = first {
        finish(tries, "the size fits");
        return Ok((r.solid, r.history, 0));
    }
    // the faces of every edge, then the limit of every edge
    let mut faces_of: std::collections::BTreeMap<u32, Vec<FaceId>> = std::collections::BTreeMap::new();
    for f in solid.faces() {
        if let Ok(es) = solid.face_edges(f) {
            for e in es {
                if ids.contains(&e) {
                    faces_of.entry(e.0).or_default().push(f);
                }
            }
        }
    }
    let base: Vec<(EdgeId, f64)> = ids
        .iter()
        .map(|e| {
            let limit = faces_of.get(&e.0).and_then(|fs| round_depth_limit(solid, *e, fs));
            (
                *e,
                limit.map_or(size, |l| if l * 0.9 < size { l * 0.9 } else { size }),
            )
        })
        .collect();
    let attempt =
        |list: &[(EdgeId, f64)], tries: &mut usize| -> Result<Option<rolidium_kernel::OpResult>, DocError> {
            if rolidium_kernel::cancel_requested() {
                return Err(KernelError::Cancelled.into());
            }
            *tries += 1;
            progress::set_try(stage, *tries, FIT_TRIES.max(*tries));
            match one_try(|| solid.fillet_radii(list)) {
                Some(Err(KernelError::Cancelled)) => Err(KernelError::Cancelled.into()),
                Some(r) => Ok(r.ok()),
                None => Err(KernelError::Invalid(SEARCH_STOPPED.into()).into()),
            }
        };
    let done = |r: rolidium_kernel::OpResult, list: &[(EdgeId, f64)], tries: usize, how: &str| {
        let smaller = ids.len() - list.iter().filter(|(_, v)| *v >= size - 1e-9).count();
        finish(tries, how);
        (r.solid, r.history, smaller)
    };
    // the limits first (one try), then the steps down
    let mut working: Vec<(EdgeId, f64)> = base.clone();
    if base.iter().any(|(_, r)| *r < size - 1e-9) {
        if let Some(r) = attempt(&base, &mut tries)? {
            return Ok(done(r, &base, tries, "the limits of the faces"));
        }
    }
    let mut previous = 1.0;
    for f in [0.85, 0.7, 0.55, 0.4, 0.3, 0.2, 0.1] {
        let list: Vec<(EdgeId, f64)> = base.iter().map(|(e, r)| (*e, r * f)).collect();
        if list.iter().all(|(_, r)| *r < 0.02) {
            break;
        }
        if let Some(r) = attempt(&list, &mut tries)? {
            // once more between this step and the one before it
            let mid = (f + previous) * 0.5;
            let list2: Vec<(EdgeId, f64)> = base.iter().map(|(e, r)| (*e, r * mid)).collect();
            if previous - f > 0.1 {
                if let Some(r2) = attempt(&list2, &mut tries)? {
                    return Ok(done(r2, &list2, tries, "steps down"));
                }
            }
            return Ok(done(r, &list, tries, "steps down"));
        }
        previous = f;
    }
    // no radius goes through on all the edges together: the edges that can be rounded alone with a small radius are taken, the others stay sharp
    let small = (size * 0.1).clamp(0.05, 0.5);
    working.clear();
    for (e, r) in &base {
        if rolidium_kernel::cancel_requested() {
            return Err(KernelError::Cancelled.into());
        }
        tries += 1;
        progress::set_try(stage, tries, tries.max(FIT_TRIES + base.len()));
        if solid.fillet_radii(&[(*e, small.min(*r))]).is_ok() {
            working.push((*e, small.min(*r)));
        }
    }
    if working.is_empty() {
        finish(tries, "nothing fits");
        return Err(blend_too_large(size, None, false).into());
    }
    // the small radii together; the largest that goes through for each edge alone was not looked for: the radius is told
    if let Some(r) = attempt(&working, &mut tries)? {
        return Ok(done(r, &working, tries, "the edges that fit alone"));
    }
    finish(tries, "failed");
    Err(blend_too_large(size, None, false).into())
}

/// A length for a message: at most two decimals, no trailing zeros ("2.5", "10").
fn mm(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The most one try of a search for the largest size may take (R3-6b). A try that does not end says nothing about its size: the search stops and says so ([`SEARCH_STOPPED`]).
const TRY_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
/// What is said when a try of the search did not end within [`TRY_LIMIT`].
pub const SEARCH_STOPPED: &str = "This size does not fit these edges. The search for the largest one was stopped, because one try did not end within 30 seconds; try a smaller size";

/// One try of a search: `None` when it did not end within [`TRY_LIMIT`].
fn one_try<T>(make: impl FnOnce() -> Result<T, KernelError>) -> Option<Result<T, KernelError>> {
    let start = std::time::Instant::now();
    let r = rolidium_kernel::remote::with_limit(TRY_LIMIT, make);
    (start.elapsed() < TRY_LIMIT || r.is_ok()).then_some(r)
}
/// The most tries of the search of [`round_edges_fit`] with all the edges together.
const FIT_TRIES: usize = 11;
/// The most tries of [`rolidium_kernel::largest_working_size`]: seven downwards and eight that narrow the gap.
const LARGEST_TRIES: usize = 15;

/// The largest size below `size` (which failed) that a round or a chamfer can have, by tries with `make`; it says which try runs (`progress`), and a cancel ends it as cancelled: a
/// try that was cancelled is not a size that does not fit (R3-6b).
fn largest_blend<T>(
    size: f64,
    chamfer: bool,
    mut make: impl FnMut(f64) -> Result<T, KernelError>,
) -> Result<Option<f64>, KernelError> {
    let stage = if chamfer {
        "Looking for the largest chamfer that fits"
    } else {
        "Looking for the largest radius that fits"
    };
    let mut n = 0;
    let (mut cancelled, mut stopped) = (false, false);
    let largest = rolidium_kernel::largest_working_size(size, |v| {
        if cancelled || stopped {
            return false;
        }
        n += 1;
        progress::set_try(stage, n, LARGEST_TRIES);
        match one_try(|| make(v)) {
            Some(Err(KernelError::Cancelled)) => {
                cancelled = true;
                false
            }
            Some(r) => r.is_ok(),
            None => {
                stopped = true;
                false
            }
        }
    });
    progress::clear();
    if cancelled || rolidium_kernel::cancel_requested() {
        return Err(KernelError::Cancelled);
    }
    if stopped {
        return Err(KernelError::Invalid(SEARCH_STOPPED.into()));
    }
    Ok(largest)
}

/// The message of a round or chamfer that does not fit: the size, the largest one that still works and why.
fn blend_too_large(size: f64, largest: Option<f64>, chamfer: bool) -> KernelError {
    let size = mm(size);
    KernelError::Invalid(match (largest, chamfer) {
        (Some(m), false) => format!(
            "The radius of {size} mm does not fit these edges. The largest radius that works is about {} mm; a neighbouring face limits it.",
            mm(m)
        ),
        (Some(m), true) => format!(
            "The chamfer of {size} mm does not fit these edges. The largest chamfer that works is about {} mm; a neighbouring face limits it.",
            mm(m)
        ),
        (None, false) => format!(
            "The radius of {size} mm does not fit these edges, and no radius works here: the edges meet in a way that cannot be rounded"
        ),
        (None, true) => format!(
            "The chamfer of {size} mm does not fit these edges, and no chamfer works here: the edges meet in a way that cannot be chamfered"
        ),
    })
}

/// The same for the chamfer with a distance and an angle; `swapped` is the largest distance with the two sides exchanged (Flip).
fn angled_too_large(
    distance: f64,
    angle_deg: f64,
    largest: Option<f64>,
    swapped: Option<f64>,
) -> KernelError {
    let (d, a) = (mm(distance), mm(angle_deg));
    let second = |m: f64| mm(m * angle_deg.to_radians().tan());
    KernelError::Invalid(match (largest, swapped) {
        (Some(m), Some(f)) if f > m * 1.05 => format!(
            "The chamfer of {d} mm at {a} degrees does not fit these edges. The largest distance that works is about {} mm (the second distance is then {} mm); a neighbouring face limits it. With the two sides swapped (Flip) up to about {} mm works.",
            mm(m), second(m), mm(f)
        ),
        (Some(m), _) => format!(
            "The chamfer of {d} mm at {a} degrees does not fit these edges. The largest distance that works is about {} mm (the second distance is then {} mm); a neighbouring face limits it.",
            mm(m), second(m)
        ),
        (None, Some(f)) => format!(
            "The chamfer of {d} mm at {a} degrees does not fit these edges. With the two sides swapped (Flip) up to about {} mm works.",
            mm(f)
        ),
        (None, None) => format!(
            "The chamfer of {d} mm at {a} degrees does not fit these edges, and no distance works here: the edges meet in a way that cannot be chamfered with two distances"
        ),
    })
}

/// A loop edge redrawn in the plane of the sketch: a line, a circle or an arc (the exact curve, not a polyline).
fn loop_edge_entity(plane: &PlaneDef, e: &rolidium_kernel::LoopEdge) -> Result<Entity, KernelError> {
    use rolidium_kernel::EdgeKind;
    match e.kind {
        EdgeKind::Line => Ok(Entity::Line {
            a: plane.to_2d(e.start),
            b: plane.to_2d(e.end),
        }),
        EdgeKind::Circle => {
            let c = plane.to_2d(e.center.unwrap_or(e.mid));
            let (a, m, z) = (plane.to_2d(e.start), plane.to_2d(e.mid), plane.to_2d(e.end));
            if (e.start - e.end).length() < 1e-7 {
                return Ok(Entity::Circle { center: c, radius: e.radius });
            }
            let ang = |p: rolidium_sketch::DVec2| (p.y - c.y).atan2(p.x - c.x);
            let tau = std::f64::consts::TAU;
            let ccw = |from: f64, to: f64| (to - from).rem_euclid(tau);
            // the arc runs counter-clockwise from the start to the end when the middle lies on that way, else the other way round
            let (s0, s1, sm) = (ang(a), ang(z), ang(m));
            let (start, sweep) = if ccw(s0, sm) <= ccw(s0, s1) {
                (s0, ccw(s0, s1))
            } else {
                (s1, ccw(s1, s0))
            };
            Ok(Entity::Arc { center: c, radius: e.radius, start, sweep })
        }
        EdgeKind::Other => Err(KernelError::Invalid(
            "The loop contains an edge that is neither a straight line nor a circular arc, which Fill cannot redraw yet".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    fn top(d: &Document, id: BodyId) -> FaceId {
        let s = &d.body(id).unwrap().solid;
        s.faces()
            .find(|f| s.face_info(*f).unwrap().normal.z > 0.99)
            .unwrap()
    }

    #[test]
    fn pull_undo_redo() {
        let (mut d, id) = doc_with_box();
        let f = top(&d, id);
        d.apply(Command::PullFace {
            body: id,
            face: f,
            distance: 10.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 36000.0).abs() < 1e-6);
        assert!(d.undo());
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 24000.0).abs() < 1e-6);
        assert!(d.redo());
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 36000.0).abs() < 1e-6);
        assert!(d.undo() && d.undo());
        assert!(!d.undo());
        assert!(d.bodies().is_empty());
    }

    #[test]
    fn many_undo_steps_unbounded() {
        let (mut d, id) = doc_with_box();
        for i in 0..30 {
            let f = top(&d, id);
            let dist = if i % 2 == 0 { 3.0 } else { -2.0 };
            d.apply(Command::PullFace {
                body: id,
                face: f,
                distance: dist,
                mode: PullMode::Auto,
            })
            .unwrap();
        }
        let mut n = 0;
        while d.undo() {
            n += 1;
        }
        assert_eq!(n, 31);
    }

    #[test]
    fn failed_command_leaves_document_unchanged() {
        let (mut d, id) = doc_with_box();
        let rev = d.revision();
        let f = top(&d, id);
        assert!(d
            .apply(Command::PullFace {
                body: id,
                face: f,
                distance: -50.0,
                mode: PullMode::Auto,
            })
            .is_err());
        assert!(d
            .apply(Command::PullFace {
                body: 999,
                face: f,
                distance: 1.0,
                mode: PullMode::Auto,
            })
            .is_err());
        assert_eq!(d.revision(), rev);
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 24000.0).abs() < 1e-6);
    }

    #[test]
    fn stale_result_is_rejected() {
        let (mut d, id) = doc_with_box();
        let f = top(&d, id);
        let job = d.plan(Command::PullFace {
            body: id,
            face: f,
            distance: 5.0,
            mode: PullMode::Auto,
        });
        d.apply(Command::AddBox {
            name: "B2".into(),
            min: DVec3::splat(100.0),
            max: DVec3::splat(110.0),
        })
        .unwrap();
        let c = job.run().unwrap();
        assert!(matches!(d.commit(c), Err(DocError::Stale)));
    }

    #[test]
    fn worker_thread_roundtrip() {
        let (mut d, id) = doc_with_box();
        let f = top(&d, id);
        let job = d.plan(Command::PullFace {
            body: id,
            face: f,
            distance: 5.0,
            mode: PullMode::Auto,
        });
        let c = std::thread::spawn(move || job.run()).join().unwrap().unwrap();
        d.commit(c).unwrap();
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 30000.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod sketch_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    fn doc_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    fn top_plane() -> PlaneDef {
        PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z)
    }

    fn circle_on_top(d: &mut Document, body: BodyId) -> SketchId {
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: top_plane(),
                    body: Some(body),
                },
                entity: Entity::Circle {
                    center: DVec2::new(20.0, 15.0),
                    radius: 5.0,
                },
            })
            .unwrap();
        c.created_sketch.unwrap()
    }

    #[test]
    fn several_shapes_are_one_step_of_undo() {
        let (mut d, id) = doc_box();
        let target = SketchTarget::New {
            plane: top_plane(),
            body: Some(id),
        };
        let circles: Vec<Entity> = [(10.0, 10.0), (30.0, 10.0), (10.0, 20.0), (30.0, 20.0)]
            .iter()
            .map(|(x, y)| Entity::Circle {
                center: DVec2::new(*x, *y),
                radius: 3.0,
            })
            .collect();
        let c = d
            .apply(Command::AddEntities {
                target,
                entities: circles.clone(),
            })
            .unwrap();
        let sk = c.created_sketch.unwrap();
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 4);
        // more into the sketch that exists
        d.apply(Command::AddEntities {
            target: SketchTarget::Existing(sk),
            entities: vec![Entity::Circle {
                center: DVec2::new(20.0, 5.0),
                radius: 2.0,
            }],
        })
        .unwrap();
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 5);
        assert!(d.undo());
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 4);
        assert!(d.undo());
        assert!(
            d.sketch(sk).is_none(),
            "one Undo takes all four shapes and the sketch back"
        );
        assert!(d
            .apply(Command::AddEntities {
                target: SketchTarget::Existing(sk),
                entities: vec![]
            })
            .is_err());
    }

    #[test]
    fn reference_part_through_hole() {
        let (mut d, id) = doc_box();
        let sk = circle_on_top(&mut d, id);
        let t = std::time::Instant::now();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -20.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        eprintln!("pull from region: {:?}", t.elapsed());
        let v = d.body(id).unwrap().solid.volume().unwrap();
        let expect = 24000.0 - std::f64::consts::PI * 25.0 * 20.0;
        assert!((v - expect).abs() < 1e-6, "{v} vs {expect}");
        assert!((v - 22429.2).abs() < 0.1);
        assert!(d.body(id).unwrap().solid.is_valid());
        assert!(
            d.sketches().is_empty(),
            "used-up curves and the empty sketch disappear"
        );
        // undo brings back the sketch and the solid box
        assert!(d.undo());
        assert_eq!(d.sketches().len(), 1);
        assert!((d.body(id).unwrap().solid.volume().unwrap() - 24000.0).abs() < 1e-6);
        // undo drawing, redo drawing
        assert!(d.undo() && d.sketches().is_empty());
        assert!(d.redo() && d.sketches().len() == 1);
    }

    #[test]
    fn blind_pocket_and_boss() {
        let (mut d, id) = doc_box();
        let sk = circle_on_top(&mut d, id);
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: 8.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let boss = std::f64::consts::PI * 25.0 * 8.0;
        assert!((d.body(id).unwrap().solid.volume().unwrap() - (24000.0 + boss)).abs() < 1e-6);
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 28.0), DVec3::Z),
                    body: Some(id),
                },
                entity: Entity::Circle {
                    center: DVec2::new(20.0, 15.0),
                    radius: 3.0,
                },
            })
            .unwrap();
        let sk = c.created_sketch.unwrap();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -3.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let v = d.body(id).unwrap().solid.volume().unwrap();
        assert!(
            (v - (24000.0 + boss - std::f64::consts::PI * 9.0 * 3.0)).abs() < 1e-6,
            "{v}"
        );
    }

    #[test]
    fn base_plane_region_makes_a_new_body() {
        let mut d = Document::new();
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::base(),
                    body: None,
                },
                entity: Entity::Rect {
                    a: DVec2::ZERO,
                    b: DVec2::new(40.0, 30.0),
                },
            })
            .unwrap();
        let sk = c.created_sketch.unwrap();
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: Entity::Circle {
                center: DVec2::new(20.0, 15.0),
                radius: 5.0,
            },
        })
        .unwrap();
        // regions: ring and disc; pull the ring (the one with a hole)
        let regs = d.sketch(sk).unwrap().sketch.regions();
        let ring = regs.iter().position(|r| !r.holes.is_empty()).unwrap();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: ring,
            distance: 10.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 1);
        let v = d.bodies()[0].solid.volume().unwrap();
        assert!((v - (1200.0 - std::f64::consts::PI * 25.0) * 10.0).abs() < 1e-6);
        // the rectangle is used up, the circle still borders the disc and stays
        let left = d.sketch(sk).unwrap();
        assert_eq!(left.sketch.entities().len(), 1);
        assert_eq!(left.sketch.regions().len(), 1);
    }

    #[test]
    fn region_failures_leave_document_unchanged() {
        let (mut d, id) = doc_box();
        let sk = circle_on_top(&mut d, id);
        let rev = d.revision();
        assert!(d
            .apply(Command::PullRegion {
                sketch: sk,
                region: 5,
                distance: 1.0,
                mode: PullMode::Auto,
            })
            .is_err());
        assert!(d
            .apply(Command::PullRegion {
                sketch: sk,
                region: 0,
                distance: 0.0,
                mode: PullMode::Auto,
            })
            .is_err());
        assert!(d
            .apply(Command::PullRegion {
                sketch: 999,
                region: 0,
                distance: 1.0,
                mode: PullMode::Auto,
            })
            .is_err());
        assert!(d
            .apply(Command::AddEntity {
                target: SketchTarget::Existing(sk),
                entity: Entity::Line {
                    a: DVec2::ZERO,
                    b: DVec2::ZERO
                }
            })
            .is_err());
        assert_eq!(d.revision(), rev);
        assert_eq!(d.sketches().len(), 1);
    }
}

#[cfg(test)]
mod phase1b_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    fn doc_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: String::new(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    #[test]
    fn numbering_series_and_empty_sketches_vanish() {
        let (mut d, id) = doc_box();
        assert_eq!(d.bodies()[0].name, "Box");
        let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z);
        let mut ids = vec![];
        for r in [3.0, 4.0] {
            let c = d
                .apply(Command::AddEntity {
                    target: SketchTarget::New {
                        plane,
                        body: Some(id),
                    },
                    entity: Entity::Circle {
                        center: DVec2::new(10.0, 10.0),
                        radius: r,
                    },
                })
                .unwrap();
            ids.push(c.created_sketch.unwrap());
        }
        assert_eq!(d.sketches()[0].name, "Sketch 1");
        assert_eq!(d.sketches()[1].name, "Sketch 2");
        let ent = d.sketches()[0].sketch.entities()[0].0;
        d.apply(Command::DeleteEntity {
            sketch: ids[0],
            entity: ent,
        })
        .unwrap();
        assert_eq!(d.sketches().len(), 1, "a sketch without shapes disappears");
        assert!(d.undo());
        assert_eq!(d.sketches().len(), 2);
        d.apply(Command::DeleteBody { body: id }).unwrap();
        assert!(d.bodies().is_empty());
        assert!(d.sketches().iter().all(|s| s.target.is_none()));
        assert!(d.undo());
        assert_eq!(d.bodies().len(), 1);
    }

    #[test]
    fn replace_entity_and_commands_on_solids() {
        let (mut d, id) = doc_box();
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z),
                    body: Some(id),
                },
                entity: Entity::Circle {
                    center: DVec2::new(20.0, 15.0),
                    radius: 5.0,
                },
            })
            .unwrap();
        let sk = c.created_sketch.unwrap();
        let ent = d.sketch(sk).unwrap().sketch.entities()[0].0;
        d.apply(Command::ReplaceEntity {
            sketch: sk,
            entity: ent,
            new: Entity::Circle {
                center: DVec2::new(20.0, 15.0),
                radius: 6.0,
            },
        })
        .unwrap();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -20.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let s = &d.body(id).unwrap().solid;
        assert!((s.volume().unwrap() - (24000.0 - std::f64::consts::PI * 36.0 * 20.0)).abs() < 1e-6);
        let cyl = s
            .faces()
            .find(|f| s.face_info(*f).unwrap().kind == rolidium_kernel::FaceKind::Cylinder)
            .unwrap();
        d.apply(
            Command::SetCylinderDiameter {
                body: id,
                face: cyl,
                diameter: 12.0,
            }
            .clone(),
        )
        .unwrap_err();
        d.apply(Command::SetCylinderDiameter {
            body: id,
            face: cyl,
            diameter: 10.0,
        })
        .unwrap();
        let v = d.body(id).unwrap().solid.volume().unwrap();
        assert!((v - (24000.0 - std::f64::consts::PI * 25.0 * 20.0)).abs() < 1e-6);
        // fillet/chamfer through the document; failures keep the document unchanged
        let s = d.body(id).unwrap().solid.clone();
        let e = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.length > 19.0
                    && i.start.x < 1.0
                    && i.start.y < 1.0
            })
            .unwrap();
        let rev = d.revision();
        assert!(d
            .apply(Command::FilletEdges {
                body: id,
                edges: vec![e.0],
                size: 500.0,
                chamfer: false
            })
            .is_err());
        assert_eq!(d.revision(), rev);
        d.apply(Command::FilletEdges {
            body: id,
            edges: vec![e.0],
            size: 5.0,
            chamfer: true,
        })
        .unwrap();
        let v2 = d.body(id).unwrap().solid.volume().unwrap();
        assert!((v - v2 - 250.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    fn doc_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    fn vol(d: &Document, id: BodyId) -> f64 {
        d.body(id).unwrap().solid.volume().unwrap()
    }

    fn corner_edge(d: &Document, id: BodyId) -> u32 {
        let s = &d.body(id).unwrap().solid;
        s.edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x > 39.0
                    && i.start.y > 29.0
            })
            .unwrap()
            .0
    }

    fn top(d: &Document, id: BodyId) -> FaceId {
        let s = &d.body(id).unwrap().solid;
        s.faces()
            .find(|f| {
                let i = s.face_info(*f).unwrap();
                i.kind == rolidium_kernel::FaceKind::Plane && i.normal.z > 0.99
            })
            .unwrap()
    }

    fn round(d: &mut Document, id: BodyId, size: f64, chamfer: bool) {
        let e = corner_edge(d, id);
        d.apply(Command::FilletEdges {
            body: id,
            edges: vec![e],
            size,
            chamfer,
        })
        .unwrap();
    }

    fn edit(d: &mut Document, id: BodyId, size: f64) -> Result<Computed, DocError> {
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditBlend {
            body: id,
            face,
            size,
            chain: true,
        })
    }

    #[test]
    fn edit_round_repeatedly_and_remove() {
        let (mut d, id) = doc_box();
        round(&mut d, id, 5.0, false);
        assert_eq!(d.body(id).unwrap().features.len(), 1);
        edit(&mut d, id, 8.0).unwrap();
        assert!((vol(&d, id) - 23725.31).abs() < 0.01);
        assert_eq!(d.body(id).unwrap().features[0].size, 8.0);
        edit(&mut d, id, 3.0).unwrap(); // again, smaller
        assert!((vol(&d, id) - (24000.0 - 20.0 * (1.0 - std::f64::consts::PI / 4.0) * 9.0)).abs() < 0.01);
        edit(&mut d, id, 0.0).unwrap();
        assert!((vol(&d, id) - 24000.0).abs() < 1e-6);
        assert!(d.body(id).unwrap().features.is_empty());
        // Undo goes back through every step.
        assert!(d.undo());
        assert_eq!(d.body(id).unwrap().features.len(), 1);
    }

    #[test]
    fn edit_chamfer_values() {
        let (mut d, id) = doc_box();
        round(&mut d, id, 5.0, true);
        edit(&mut d, id, 3.0).unwrap();
        assert!((vol(&d, id) - 23910.0).abs() < 1e-6);
        edit(&mut d, id, 0.0).unwrap();
        assert!((vol(&d, id) - 24000.0).abs() < 1e-6);
    }

    #[test]
    fn marking_survives_other_edits_and_failure_changes_nothing() {
        let (mut d, id) = doc_box();
        round(&mut d, id, 5.0, false);
        let f = top(&d, id);
        d.apply(Command::PullFace {
            body: id,
            face: f,
            distance: 10.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert_eq!(d.body(id).unwrap().features.len(), 1, "round is still recognised");
        let rev = d.revision();
        let v = vol(&d, id);
        let err = edit(&mut d, id, 500.0).unwrap_err();
        assert!(!err.to_string().is_empty());
        assert_eq!(d.revision(), rev);
        assert_eq!(vol(&d, id), v);
        edit(&mut d, id, 8.0).unwrap();
        assert!(vol(&d, id) < v);
        // A face that is no feature is refused.
        let f = top(&d, id);
        assert!(d
            .apply(Command::EditBlend {
                body: id,
                face: f,
                size: 2.0,
                chain: true
            })
            .is_err());
    }

    #[test]
    fn pull_modes_force_the_direction() {
        let (mut d, id) = doc_box();
        let f = top(&d, id);
        // Cut with a positive (outward) distance still removes material.
        d.apply(Command::PullFace {
            body: id,
            face: f,
            distance: 5.0,
            mode: PullMode::Cut,
        })
        .unwrap();
        assert!((vol(&d, id) - 40.0 * 30.0 * 15.0).abs() < 1e-6);
        // Add with a negative distance adds.
        let f = top(&d, id);
        d.apply(Command::PullFace {
            body: id,
            face: f,
            distance: -3.0,
            mode: PullMode::Add,
        })
        .unwrap();
        assert!((vol(&d, id) - 40.0 * 30.0 * 18.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod detached_region_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    fn setup() -> (Document, BodyId, SketchId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z),
                    body: Some(id),
                },
                entity: Entity::Circle {
                    center: DVec2::new(60.0, 15.0),
                    radius: 5.0,
                },
            })
            .unwrap();
        (d, id, c.created_sketch.unwrap())
    }

    #[test]
    fn region_beside_the_body_becomes_a_new_body() {
        for mode in [PullMode::Auto, PullMode::Add] {
            let (mut d, id, sk) = setup();
            d.apply(Command::PullRegion {
                sketch: sk,
                region: 0,
                distance: 10.0,
                mode,
            })
            .unwrap();
            assert_eq!(d.bodies().len(), 2);
            assert!((d.body(id).unwrap().solid.volume().unwrap() - 24000.0).abs() < 1e-6);
            let v = d.bodies()[1].solid.volume().unwrap();
            assert!((v - std::f64::consts::PI * 25.0 * 10.0).abs() < 1e-6);
            assert!(d.sketches().is_empty(), "the used-up sketch is gone");
        }
    }

    #[test]
    fn cut_without_overlap_says_there_is_nothing_to_remove() {
        let (mut d, _, sk) = setup();
        let rev = d.revision();
        let e = d
            .apply(Command::PullRegion {
                sketch: sk,
                region: 0,
                distance: -10.0,
                mode: PullMode::Cut,
            })
            .unwrap_err();
        assert!(e.to_string().contains("nothing to remove"), "{e}");
        assert_eq!(d.revision(), rev);
        assert_eq!(d.bodies().len(), 1);
    }
}

#[cfg(test)]
mod neighbour_blend_tests {
    use super::*;

    fn edge(s: &Solid, f: impl Fn(&rolidium_kernel::EdgeInfo) -> bool) -> u32 {
        s.edges().find(|e| f(&s.edge_info(*e).unwrap())).unwrap().0
    }

    #[test]
    fn round_next_to_rounds_leaves_other_edges_sharp_and_all_stay_editable() {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "C".into(),
            min: DVec3::ZERO,
            max: DVec3::splat(20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        let s0 = d.body(id).unwrap().solid.clone();
        let front = edge(&s0, |i| {
            (i.end - i.start).x.abs() > 1.0 && i.start.y < 1.0 && i.start.z > 19.9
        });
        let back = edge(&s0, |i| {
            (i.end - i.start).x.abs() > 1.0 && i.start.y > 19.0 && i.start.z > 19.9
        });
        let left = edge(&s0, |i| {
            (i.end - i.start).y.abs() > 1.0 && i.start.x < 1.0 && i.start.z > 19.9
        });
        // reference: the three edges at once
        let mut r = Document::new();
        r.apply(Command::AddBox {
            name: "C".into(),
            min: DVec3::ZERO,
            max: DVec3::splat(20.0),
        })
        .unwrap();
        r.apply(Command::FilletEdges {
            body: r.bodies()[0].id,
            edges: vec![front, back, left],
            size: 3.0,
            chamfer: false,
        })
        .unwrap();
        let want = r.bodies()[0].solid.volume().unwrap();
        // two rounds, then the edge between them
        d.apply(Command::FilletEdges {
            body: id,
            edges: vec![front, back],
            size: 3.0,
            chamfer: false,
        })
        .unwrap();
        let s1 = d.body(id).unwrap().solid.clone();
        let mid = edge(&s1, |i| {
            (i.end - i.start).y.abs() > 1.0 && i.start.x < 1.0 && i.start.z > 19.9
        });
        let c = d
            .apply(Command::FilletEdges {
                body: id,
                edges: vec![mid],
                size: 3.0,
                chamfer: false,
            })
            .unwrap();
        assert!(c.notice.is_none(), "{:?}", c.notice);
        let b = d.body(id).unwrap();
        assert!(
            (b.solid.volume().unwrap() - want).abs() < 1e-3,
            "{} vs {want}; faces {}",
            b.solid.volume().unwrap(),
            b.solid.face_count()
        );
        assert_eq!(
            b.features.len(),
            3,
            "the rounds of the three edges are recognised from the geometry, each one for itself"
        );
        // the new one (along Y, between the two old ones) can be changed and removed on its own
        let new_face = b
            .features
            .iter()
            .map(|f| f.faces[0])
            .find(|f| b.solid.face_info(*f).unwrap().normal.y.abs() > 0.99)
            .unwrap();
        let before = d.body(id).unwrap().solid.volume().unwrap();
        d.apply(Command::EditBlend {
            body: id,
            face: new_face,
            size: 0.0,
            chain: false,
        })
        .unwrap();
        assert!(d.body(id).unwrap().solid.volume().unwrap() > before);
        assert_eq!(d.body(id).unwrap().features.len(), 2);
        // one undo step for the whole combined operation
        d.undo();
        d.undo();
        assert_eq!(d.body(id).unwrap().features.len(), 2);
        assert!(
            (d.body(id).unwrap().solid.volume().unwrap()
                - (8000.0 - 2.0 * 9.0 * (1.0 - std::f64::consts::PI / 4.0) * 20.0))
                .abs()
                < 1e-3
        );
    }
}

#[cfg(test)]
mod phase1g_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    fn doc_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    fn vol(d: &Document, id: BodyId) -> f64 {
        d.body(id).unwrap().solid.volume().unwrap()
    }

    #[test]
    fn move_rotate_copy_and_sketches_travel() {
        let (mut d, id) = doc_box();
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z),
                    body: Some(id),
                },
                entity: Entity::Circle {
                    center: DVec2::new(20.0, 15.0),
                    radius: 5.0,
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        let t = DVec3::new(100.0, 0.0, 5.0);
        d.apply(Command::Move {
            bodies: vec![id],
            translation: t,
            pivot: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
            copy: false,
        })
        .unwrap();
        let p = d.body(id).unwrap().solid.props().unwrap();
        assert!((p.min - t).length() < 1e-9);
        assert!((vol(&d, id) - 24000.0).abs() < 1e-6);
        // the sketch moved with the body: its plane is now at z = 25 and the region still pulls
        let plane = d.sketch(sk).unwrap().plane;
        assert!((plane.origin.z - 25.0).abs() < 1e-9 && plane.normal.z > 0.999);
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -25.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert!((vol(&d, id) - (24000.0 - std::f64::consts::PI * 25.0 * 20.0)).abs() < 1e-6);
        // rotate 90 degrees about Z through the centre: X and Y sizes swap
        let c = d.body(id).unwrap().solid.props().unwrap().centroid;
        d.apply(Command::Move {
            bodies: vec![id],
            translation: DVec3::ZERO,
            pivot: c,
            axis: DVec3::Z,
            angle: std::f64::consts::FRAC_PI_2,
            copy: false,
        })
        .unwrap();
        let p = d.body(id).unwrap().solid.props().unwrap();
        assert!((p.max.x - p.min.x - 30.0).abs() < 1e-6 && (p.max.y - p.min.y - 40.0).abs() < 1e-6);
        // copy: two bodies with the same volume, original stays
        let v = vol(&d, id);
        d.apply(Command::Move {
            bodies: vec![id],
            translation: DVec3::new(0.0, 100.0, 0.0),
            pivot: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
            copy: true,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 2);
        assert!((vol(&d, d.bodies()[1].id) - v).abs() < 1e-6 && (vol(&d, id) - v).abs() < 1e-6);
        // one undo step each
        assert!(d.undo());
        assert_eq!(d.bodies().len(), 1);
    }

    #[test]
    fn rounds_stay_editable_after_a_move() {
        let (mut d, id) = doc_box();
        let s = d.body(id).unwrap().solid.clone();
        let e = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x > 39.0
                    && i.start.y > 29.0
            })
            .unwrap()
            .0;
        d.apply(Command::FilletEdges {
            body: id,
            edges: vec![e],
            size: 5.0,
            chamfer: false,
        })
        .unwrap();
        d.apply(Command::Move {
            bodies: vec![id],
            translation: DVec3::new(7.0, 8.0, 9.0),
            pivot: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
            copy: false,
        })
        .unwrap();
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditBlend {
            body: id,
            face,
            size: 8.0,
            chain: true,
        })
        .unwrap();
        assert!((vol(&d, id) - 23725.31).abs() < 0.01);
    }

    #[test]
    fn delete_region_shapes_sketch_and_visibility() {
        let (mut d, id) = doc_box();
        let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z);
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane,
                    body: Some(id),
                },
                entity: Entity::Rect {
                    a: DVec2::new(2.0, 2.0),
                    b: DVec2::new(12.0, 12.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        // a second shape overlapping the first shares no whole boundary
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: Entity::Circle {
                center: DVec2::new(30.0, 20.0),
                radius: 4.0,
            },
        })
        .unwrap();
        let regions = d.sketch(sk).unwrap().sketch.regions();
        assert_eq!(regions.len(), 2);
        d.apply(Command::DeleteRegionShapes {
            sketch: sk,
            region: 0,
        })
        .unwrap();
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 1);
        d.apply(Command::DeleteSketch { sketch: sk }).unwrap();
        assert!(d.sketches().is_empty());
        assert!(d.undo() && d.undo());
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 2);
        d.apply(Command::SetVisible {
            target: ItemId::Body(id),
            visible: false,
        })
        .unwrap();
        assert!(!d.body(id).unwrap().visible);
        d.apply(Command::SetVisible {
            target: ItemId::Sketch(sk),
            visible: false,
        })
        .unwrap();
        d.apply(Command::Rename {
            target: ItemId::Body(id),
            name: "Plate".into(),
        })
        .unwrap();
        assert_eq!(d.body(id).unwrap().name, "Plate");
        assert!(d
            .apply(Command::Rename {
                target: ItemId::Body(id),
                name: " ".into()
            })
            .is_err());
        // saved and reopened, visibility is kept
        let e = Document::from_loaded(
            file::load_from_bytes(&file::save_to_bytes(&d, None, "t").unwrap()).unwrap(),
        );
        assert!(!e.body(id).unwrap().visible && !e.sketch(sk).unwrap().visible);
    }

    #[test]
    fn region_with_only_shared_lines_cannot_be_deleted_by_region() {
        let (mut d, id) = doc_box();
        let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z);
        // a rectangle with a line across it: two regions that share the line, each with its own sides
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane,
                    body: Some(id),
                },
                entity: Entity::Rect {
                    a: DVec2::new(2.0, 2.0),
                    b: DVec2::new(12.0, 12.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: Entity::Line {
                a: DVec2::new(7.0, 0.0),
                b: DVec2::new(7.0, 14.0),
            },
        })
        .unwrap();
        // the rectangle is one shape shared by both regions; the line divides them
        let n = d.sketch(sk).unwrap().sketch.regions().len();
        assert_eq!(n, 2);
        let r = d.apply(Command::DeleteRegionShapes {
            sketch: sk,
            region: 0,
        });
        assert!(r.is_err(), "no shape of its own: the user must pick the curve");
        assert!(r.unwrap_err().to_string().contains("select the line"));
    }

    fn revolve_doc() -> (Document, SketchId) {
        let mut d = Document::new();
        // plane XZ (x_dir X, y_dir Z), axis = Z axis
        let plane = PlaneDef {
            origin: DVec3::ZERO,
            normal: -DVec3::Y,
            x_dir: DVec3::X,
        };
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Rect {
                    a: DVec2::new(5.0, 0.0),
                    b: DVec2::new(15.0, 20.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        (d, sk)
    }

    fn revolve(d: &mut Document, sk: SketchId, angle_deg: f64, mode: PullMode) -> Result<Computed, DocError> {
        d.apply(Command::Revolve {
            sketch: sk,
            region: 0,
            axis_point: DVec3::ZERO,
            axis_dir: DVec3::Z,
            angle: angle_deg.to_radians(),
            mode,
        })
    }

    #[test]
    fn revolve_reference_volumes_and_axis_checks() {
        let (mut d, sk) = revolve_doc();
        revolve(&mut d, sk, 360.0, PullMode::Auto).unwrap();
        assert!((vol(&d, d.bodies()[0].id) - 12566.37).abs() < 0.01);
        let (mut d, sk) = revolve_doc();
        revolve(&mut d, sk, 90.0, PullMode::Auto).unwrap();
        assert!((vol(&d, d.bodies()[0].id) - 3141.59).abs() < 0.01);
        // touching the axis
        let mut d = Document::new();
        let plane = PlaneDef {
            origin: DVec3::ZERO,
            normal: -DVec3::Y,
            x_dir: DVec3::X,
        };
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Rect {
                    a: DVec2::new(0.0, 0.0),
                    b: DVec2::new(10.0, 20.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        revolve(&mut d, sk, 360.0, PullMode::Auto).unwrap();
        assert!((vol(&d, d.bodies()[0].id) - 6283.19).abs() < 0.01);
        // an axis through the profile is refused and nothing changes
        let mut d = Document::new();
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Rect {
                    a: DVec2::new(-5.0, 0.0),
                    b: DVec2::new(5.0, 20.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        let rev = d.revision();
        let e = revolve(&mut d, sk, 360.0, PullMode::Auto).unwrap_err();
        assert!(e.to_string().contains("passes through"), "{e}");
        assert_eq!(d.revision(), rev);
        // an axis outside the plane is refused too
        assert!(d
            .apply(Command::Revolve {
                sketch: sk,
                region: 0,
                axis_point: DVec3::new(0.0, 5.0, 0.0),
                axis_dir: DVec3::Z,
                angle: 1.0,
                mode: PullMode::Auto
            })
            .is_err());
    }

    #[test]
    fn revolve_cut_makes_a_groove() {
        let mut d = Document::new();
        // cylinder d30 h20 from a base-plane circle
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::base(),
                    body: None,
                },
                entity: Entity::Circle {
                    center: DVec2::ZERO,
                    radius: 15.0,
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::PullRegion {
            sketch: c,
            region: 0,
            distance: 20.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let id = d.bodies()[0].id;
        // groove 2 x 4: radius 13 to 15, height 8 to 12
        let plane = PlaneDef {
            origin: DVec3::ZERO,
            normal: -DVec3::Y,
            x_dir: DVec3::X,
        };
        let g = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Rect {
                    a: DVec2::new(13.0, 8.0),
                    b: DVec2::new(15.0, 12.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        revolve(&mut d, g, 360.0, PullMode::Cut).unwrap();
        assert_eq!(d.bodies().len(), 1);
        assert!((vol(&d, id) - 13433.45).abs() < 0.01, "{}", vol(&d, id));
        // Cut with nothing to cut says so
        let mut e = Document::new();
        let g = e
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Rect {
                    a: DVec2::new(13.0, 8.0),
                    b: DVec2::new(15.0, 12.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        assert!(revolve(&mut e, g, 360.0, PullMode::Cut).is_err());
    }

    #[test]
    fn revolve_a_face_about_its_edge() {
        let (mut d, id) = doc_box();
        let solid = d.body(id).unwrap().solid.clone();
        let right = solid
            .faces()
            .find(|f| {
                let i = solid.face_info(*f).unwrap();
                i.normal.x > 0.99
            })
            .unwrap();
        // the bottom edge of that face: along Y at x = 40, z = 0; the face is above it
        d.apply(Command::RevolveFace {
            body: id,
            face: right,
            axis_point: DVec3::new(40.0, 0.0, 0.0),
            axis_dir: DVec3::Y,
            angle: 90f64.to_radians(),
            mode: PullMode::Auto,
        })
        .unwrap();
        assert!((vol(&d, id) - (24000.0 + std::f64::consts::PI * 400.0 / 4.0 * 30.0)).abs() < 0.01);
        // an axis through the middle of the face is refused
        let (mut d, id) = doc_box();
        let solid = d.body(id).unwrap().solid.clone();
        let right = solid
            .faces()
            .find(|f| solid.face_info(*f).unwrap().normal.x > 0.99)
            .unwrap();
        let e = d.apply(Command::RevolveFace {
            body: id,
            face: right,
            axis_point: DVec3::new(40.0, 0.0, 10.0),
            axis_dir: DVec3::Y,
            angle: 1.0,
            mode: PullMode::Auto,
        });
        assert!(e.unwrap_err().to_string().contains("passes through"));
    }
}

#[cfg(test)]
mod phase1h_tests {
    use super::*;

    fn two_cubes() -> (Document, BodyId, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "A".into(),
            min: DVec3::ZERO,
            max: DVec3::splat(20.0),
        })
        .unwrap();
        d.apply(Command::AddBox {
            name: "B".into(),
            min: DVec3::new(10.0, 0.0, 0.0),
            max: DVec3::new(30.0, 20.0, 20.0),
        })
        .unwrap();
        (d.clone(), d.bodies()[0].id, d.bodies()[1].id)
    }

    fn total(d: &Document) -> f64 {
        d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum()
    }

    #[test]
    fn combine_merge_cut_intersect_and_keep_tools() {
        for (op, keep, want, bodies) in [
            (CombineOp::Merge, false, 12000.0, 1),
            (CombineOp::Cut, false, 4000.0, 1),
            (CombineOp::Intersect, false, 4000.0, 1),
            (CombineOp::Cut, true, 4000.0 + 8000.0, 2),
        ] {
            let (mut d, a, b) = two_cubes();
            d.apply(Command::Combine {
                tolerance: 0.0,
                target: a,
                tools: vec![b],
                op,
                keep_tools: keep,
                source_colors: true,
            })
            .unwrap();
            assert_eq!(d.bodies().len(), bodies, "{op:?} keep {keep}");
            assert!((total(&d) - want).abs() < 1e-6, "{op:?}: {}", total(&d));
            assert!(d.undo());
            assert_eq!(d.bodies().len(), 2);
        }
    }

    #[test]
    fn combine_refuses_bodies_that_do_not_meet_and_splits_pieces() {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "A".into(),
            min: DVec3::ZERO,
            max: DVec3::splat(10.0),
        })
        .unwrap();
        d.apply(Command::AddBox {
            name: "B".into(),
            min: DVec3::splat(50.0),
            max: DVec3::splat(60.0),
        })
        .unwrap();
        let (a, b) = (d.bodies()[0].id, d.bodies()[1].id);
        for op in [CombineOp::Merge, CombineOp::Cut, CombineOp::Intersect] {
            let rev = d.revision();
            let e = d
                .apply(Command::Combine {
                    tolerance: 0.0,
                    target: a,
                    tools: vec![b],
                    op,
                    keep_tools: false,
                    source_colors: true,
                })
                .unwrap_err();
            assert!(
                e.to_string().contains("nothing to")
                    || e.to_string().contains("do not overlap")
                    || e.to_string().contains("are apart"),
                "{e}"
            );
            assert_eq!(d.revision(), rev);
        }
        // a slot through a plate: two bodies
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Plate".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 10.0, 5.0),
        })
        .unwrap();
        d.apply(Command::AddBox {
            name: "Slot".into(),
            min: DVec3::new(15.0, -1.0, -1.0),
            max: DVec3::new(25.0, 11.0, 6.0),
        })
        .unwrap();
        let (p, s) = (d.bodies()[0].id, d.bodies()[1].id);
        d.apply(Command::Combine {
            tolerance: 0.0,
            target: p,
            tools: vec![s],
            op: CombineOp::Cut,
            keep_tools: false,
            source_colors: true,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 2);
        assert!((total(&d) - 1500.0).abs() < 1e-6);
    }

    #[test]
    fn combine_keeps_rounds_that_survive() {
        let (mut d, a, b) = two_cubes();
        let s = d.body(a).unwrap().solid.clone();
        let e = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x < 1.0
                    && i.start.y < 1.0
            })
            .unwrap()
            .0;
        d.apply(Command::FilletEdges {
            body: a,
            edges: vec![e],
            size: 3.0,
            chamfer: false,
        })
        .unwrap();
        d.apply(Command::Combine {
            tolerance: 0.0,
            target: a,
            tools: vec![b],
            op: CombineOp::Merge,
            keep_tools: false,
            source_colors: true,
        })
        .unwrap();
        assert_eq!(d.body(a).unwrap().features.len(), 1);
        let face = d.body(a).unwrap().features[0].faces[0];
        d.apply(Command::EditBlend {
            body: a,
            face,
            size: 5.0,
            chain: true,
        })
        .unwrap();
    }

    #[test]
    fn angled_chamfer_is_remembered_edited_flipped_and_saved() {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        let s = d.body(id).unwrap().solid.clone();
        let e = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x > 39.0
                    && i.start.y > 29.0
            })
            .unwrap()
            .0;
        d.apply(Command::ChamferAngled {
            body: id,
            edges: vec![e],
            distance: 5.0,
            angle_deg: 30.0,
            flip: false,
        })
        .unwrap();
        let v = |d: &Document| d.body(id).unwrap().solid.volume().unwrap();
        assert!((v(&d) - 23855.66).abs() < 0.01);
        let f = &d.body(id).unwrap().features[0];
        assert_eq!((f.angle, f.flip, f.size), (30.0, false, 5.0));
        // reopen: angle and flip survive
        let e2 = Document::from_loaded(
            file::load_from_bytes(&file::save_to_bytes(&d, None, "t").unwrap()).unwrap(),
        );
        assert_eq!(e2.body(id).unwrap().features[0].angle, 30.0);
        // flip, then plain size change keeps the angle, then 60 degrees, then remove
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditChamfer {
            body: id,
            face,
            distance: 5.0,
            angle_deg: 30.0,
            flip: true,
            chain: true,
        })
        .unwrap();
        assert!((v(&d) - 23855.66).abs() < 0.01);
        // the chamfer is recognised from the geometry: the same chamfer is described from its other face (60 degrees)
        let f = &d.body(id).unwrap().features[0];
        assert_eq!(f.angle, 60.0);
        assert!((f.size - 5.0 * 30f64.to_radians().tan()).abs() < 1e-6);
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditBlend {
            body: id,
            face,
            size: 4.0,
            chain: true,
        })
        .unwrap();
        assert_eq!(
            d.body(id).unwrap().features[0].angle,
            60.0,
            "a size change keeps the shape of the chamfer"
        );
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditChamfer {
            body: id,
            face,
            distance: 5.0,
            angle_deg: 60.0,
            flip: false,
            chain: true,
        })
        .unwrap();
        assert!((v(&d) - 23566.99).abs() < 0.01);
        let face = d.body(id).unwrap().features[0].faces[0];
        d.apply(Command::EditChamfer {
            body: id,
            face,
            distance: 0.0,
            angle_deg: 60.0,
            flip: false,
            chain: true,
        })
        .unwrap();
        assert!((v(&d) - 24000.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod arc_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    #[test]
    fn oval_pull_revolve_edit_and_save() {
        let mut d = Document::new();
        let mut sk = None;
        for e in [
            Entity::Line {
                a: DVec2::new(0.0, 0.0),
                b: DVec2::new(20.0, 0.0),
            },
            Entity::Line {
                a: DVec2::new(0.0, 10.0),
                b: DVec2::new(20.0, 10.0),
            },
            Entity::arc_through(
                DVec2::new(20.0, 0.0),
                DVec2::new(25.0, 5.0),
                DVec2::new(20.0, 10.0),
            )
            .unwrap(),
            Entity::arc_through(DVec2::new(0.0, 10.0), DVec2::new(-5.0, 5.0), DVec2::new(0.0, 0.0)).unwrap(),
        ] {
            let target = match sk {
                None => SketchTarget::New {
                    plane: PlaneDef::base(),
                    body: None,
                },
                Some(id) => SketchTarget::Existing(id),
            };
            let c = d.apply(Command::AddEntity { target, entity: e }).unwrap();
            sk = sk.or(c.created_sketch);
        }
        let sk = sk.unwrap();
        // survives saving
        let e = Document::from_loaded(
            file::load_from_bytes(&file::save_to_bytes(&d, None, "t").unwrap()).unwrap(),
        );
        assert_eq!(e.sketch(sk).unwrap().sketch.regions().len(), 1);
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: 10.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let v = d.bodies()[0].solid.volume().unwrap();
        assert!((v - 2785.40).abs() < 0.01, "{v}");
        // a half disc revolved about its diameter is a ball
        let mut d = Document::new();
        let plane = PlaneDef::xz();
        let a = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Line {
                    a: DVec2::new(-5.0, 0.0),
                    b: DVec2::new(5.0, 0.0),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(a),
            entity: Entity::arc_through(DVec2::new(5.0, 0.0), DVec2::new(0.0, 5.0), DVec2::new(-5.0, 0.0))
                .unwrap(),
        })
        .unwrap();
        d.apply(Command::Revolve {
            sketch: a,
            region: 0,
            axis_point: DVec3::ZERO,
            axis_dir: DVec3::X,
            angle: std::f64::consts::TAU,
            mode: PullMode::Auto,
        })
        .unwrap();
        let v = d.bodies()[0].solid.volume().unwrap();
        assert!((v - 4.0 / 3.0 * std::f64::consts::PI * 125.0).abs() < 0.05, "{v}");
    }
}

#[cfg(test)]
mod loft_tests {
    use super::*;
    use rolidium_sketch::DVec2;

    fn circle_sketch(d: &mut Document, z: f64, r: f64, inner: Option<f64>) -> SketchId {
        let plane = PlaneDef {
            origin: DVec3::new(0.0, 0.0, z),
            normal: DVec3::Z,
            x_dir: DVec3::X,
        };
        let id = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Circle {
                    center: DVec2::ZERO,
                    radius: r,
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        if let Some(ri) = inner {
            d.apply(Command::AddEntity {
                target: SketchTarget::Existing(id),
                entity: Entity::Circle {
                    center: DVec2::ZERO,
                    radius: ri,
                },
            })
            .unwrap();
        }
        id
    }

    fn region_with_holes(d: &Document, s: SketchId, holes: usize) -> usize {
        d.sketch(s)
            .unwrap()
            .sketch
            .regions()
            .iter()
            .position(|r| r.holes.len() == holes)
            .unwrap()
    }

    #[test]
    fn loft_cone_funnel_modes_and_errors() {
        let mut d = Document::new();
        let a = circle_sketch(&mut d, 0.0, 20.0, None);
        let b = circle_sketch(&mut d, 30.0, 10.0, None);
        d.apply(Command::Loft {
            profiles: vec![
                LoftRef::Region { sketch: a, region: 0 },
                LoftRef::Region { sketch: b, region: 0 },
            ],
            ruled: true,
            mode: LoftMode::NewBody,
            join: Default::default(),
        })
        .unwrap();
        assert!((d.bodies()[0].solid.volume().unwrap() - 21991.15).abs() < 0.05);
        assert!(d.sketches().is_empty(), "used-up sketches are gone");
        assert!(d.undo());
        assert_eq!(d.sketches().len(), 2);
        // rings: the funnel
        let mut d = Document::new();
        let a = circle_sketch(&mut d, 0.0, 20.0, Some(18.0));
        let b = circle_sketch(&mut d, 30.0, 10.0, Some(8.0));
        let (ra, rb) = (region_with_holes(&d, a, 1), region_with_holes(&d, b, 1));
        d.apply(Command::Loft {
            profiles: vec![
                LoftRef::Region {
                    sketch: a,
                    region: ra,
                },
                LoftRef::Region {
                    sketch: b,
                    region: rb,
                },
            ],
            ruled: true,
            mode: LoftMode::NewBody,
            join: Default::default(),
        })
        .unwrap();
        assert!((d.bodies()[0].solid.volume().unwrap() - 5277.88).abs() < 0.05);
        // a disc and a ring: different numbers of holes, nothing changes
        let mut d = Document::new();
        let a = circle_sketch(&mut d, 0.0, 20.0, Some(18.0));
        let b = circle_sketch(&mut d, 30.0, 10.0, None);
        let ra = region_with_holes(&d, a, 1);
        let rev = d.revision();
        let e = d
            .apply(Command::Loft {
                profiles: vec![
                    LoftRef::Region {
                        sketch: a,
                        region: ra,
                    },
                    LoftRef::Region { sketch: b, region: 0 },
                ],
                ruled: true,
                mode: LoftMode::NewBody,
                join: Default::default(),
            })
            .unwrap_err();
        assert!(e.to_string().contains("same number of holes"), "{e}");
        assert_eq!(d.revision(), rev);
        // add: from the top face of a box to a smaller circle above it
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "B".into(),
            min: DVec3::new(-20.0, -20.0, 0.0),
            max: DVec3::new(20.0, 20.0, 10.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        let s = d.body(id).unwrap().solid.clone();
        let top = s
            .faces()
            .find(|f| s.face_info(*f).unwrap().normal.z > 0.99)
            .unwrap();
        let c = circle_sketch(&mut d, 40.0, 10.0, None);
        d.apply(Command::Loft {
            profiles: vec![
                LoftRef::Face { body: id, face: top },
                LoftRef::Region { sketch: c, region: 0 },
            ],
            ruled: true,
            mode: LoftMode::Add,
            join: Default::default(),
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 1);
        let v = d.bodies()[0].solid.volume().unwrap();
        assert!(v > 16000.0 + 100.0, "{v}");
        // saved loft body stays valid
        let e = Document::from_loaded(
            file::load_from_bytes(&file::save_to_bytes(&d, None, "t").unwrap()).unwrap(),
        );
        assert!((e.bodies()[0].solid.volume().unwrap() - v).abs() < 1e-6);
    }
}

#[cfg(test)]
mod loft_edge_tests {
    use super::*;

    #[test]
    fn loft_from_the_circular_edge_of_a_cylinder() {
        let mut d = Document::new();
        let plane = PlaneDef::base();
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New { plane, body: None },
                entity: Entity::Circle {
                    center: rolidium_sketch::DVec2::ZERO,
                    radius: 10.0,
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: 20.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        let id = d.bodies()[0].id;
        let s = d.body(id).unwrap().solid.clone();
        let top = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                i.kind == rolidium_kernel::EdgeKind::Circle
                    && i.start.z > 19.9
                    && (i.start - i.end).length() < 1e-6
            })
            .unwrap();
        // a smaller circle above: loft from the edge of the cylinder to it
        let c = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef {
                        origin: DVec3::new(0.0, 0.0, 50.0),
                        normal: DVec3::Z,
                        x_dir: DVec3::X,
                    },
                    body: None,
                },
                entity: Entity::Circle {
                    center: rolidium_sketch::DVec2::ZERO,
                    radius: 5.0,
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::Loft {
            profiles: vec![
                LoftRef::EdgeLoop {
                    body: id,
                    edge: top.0,
                },
                LoftRef::Region { sketch: c, region: 0 },
            ],
            ruled: true,
            mode: LoftMode::Add,
            join: Default::default(),
        })
        .unwrap();
        let v = d.bodies()[0].solid.volume().unwrap();
        let cyl = std::f64::consts::PI * 100.0 * 20.0;
        let cone = std::f64::consts::PI * 30.0 / 3.0 * (100.0 + 50.0 + 25.0);
        assert!((v - (cyl + cone)).abs() < 0.1, "{v}");
    }

    fn doc_with_box() -> (Document, BodyId) {
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let id = d.bodies()[0].id;
        (d, id)
    }

    /// The number that follows `marker` in a message.
    fn number_after(msg: &str, marker: &str) -> f64 {
        let rest = &msg[msg
            .find(marker)
            .unwrap_or_else(|| panic!("'{marker}' not in '{msg}'"))
            + marker.len()..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap();
        rest[..end].parse().unwrap()
    }

    fn vertical_edge(d: &Document, id: BodyId) -> u32 {
        let s = &d.body(id).unwrap().solid;
        s.edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x < 1.0
                    && i.start.y < 1.0
            })
            .unwrap()
            .0
    }

    #[test]
    fn a_round_or_chamfer_that_does_not_fit_says_the_largest_size_that_does() {
        for chamfer in [false, true] {
            let (mut d, id) = doc_with_box();
            let e = vertical_edge(&d, id);
            let cmd = |size: f64| Command::FilletEdges {
                body: id,
                edges: vec![e],
                size,
                chamfer,
            };
            let msg = d.apply(cmd(100.0)).unwrap_err().to_string();
            assert!(msg.contains("largest"), "{msg}");
            let best = number_after(&msg, "works is about ");
            assert!(best > 5.0 && best < 100.0, "{msg}");
            // the size in the message really works, and the document was not changed by the failure
            d.apply(cmd(best))
                .unwrap_or_else(|e| panic!("{best} does not work: {e}"));
        }
    }

    #[test]
    fn the_angled_chamfer_names_the_largest_distance_and_the_flip() {
        let (mut d, id) = doc_with_box();
        let e = vertical_edge(&d, id);
        let cmd = |distance: f64, flip: bool| Command::ChamferAngled {
            body: id,
            edges: vec![e],
            distance,
            angle_deg: 30.0,
            flip,
        };
        let msg = d.apply(cmd(100.0, false)).unwrap_err().to_string();
        assert!(
            msg.contains("at 30 degrees") && msg.contains("largest distance"),
            "{msg}"
        );
        let best = number_after(&msg, "works is about ");
        assert!(msg.contains("second distance is then"), "{msg}");
        d.apply(cmd(best, false))
            .unwrap_or_else(|e| panic!("{best} does not work: {e}"));
    }

    /// A pipe with a thin wall: a long distance on the narrow ring fails, and the message says what works and that Flip helps.
    #[test]
    fn a_long_chamfer_on_a_thin_pipe_wall_names_the_wall_and_the_flip() {
        use rolidium_kernel::{BooleanOp, EdgeKind, Solid};
        let outer = Solid::cylinder(32.5, 39.0, DVec3::ZERO, DVec3::Z).unwrap();
        let bore = Solid::cylinder(26.0, 39.0, DVec3::ZERO, DVec3::Z).unwrap();
        let pipe = outer.boolean(&bore, BooleanOp::Cut).unwrap().solid;
        let run = |flip: bool| {
            let mut d = Document::new();
            d.apply(Command::AddSolids {
                solids: vec![pipe.clone()],
            })
            .unwrap();
            let id = d.bodies()[0].id;
            let solid = d.body(id).unwrap().solid.clone();
            let edge = solid
                .edges()
                .find(|e| {
                    let i = solid.edge_info(*e).unwrap();
                    i.kind == EdgeKind::Circle && (i.radius - 26.0).abs() < 1e-6 && i.start.z > 38.0
                })
                .unwrap();
            d.apply(Command::ChamferAngled {
                body: id,
                edges: vec![edge.0],
                distance: 10.0,
                angle_deg: 3.0,
                flip,
            })
            .map_or_else(|e| e.to_string(), |_| "ok".into())
        };
        let msgs = vec![run(false), run(true)];
        // one of the two sides is the 6.5 mm wide ring: it fails, says about 6.4 mm, and the other side works
        let failing: Vec<&String> = msgs.iter().filter(|m| *m != "ok").collect();
        assert_eq!(failing.len(), 1, "{msgs:?}");
        let best = number_after(failing[0], "works is about ");
        assert!((6.0..6.5).contains(&best), "{}", failing[0]);
        assert!(failing[0].contains("Flip"), "{}", failing[0]);
    }

    #[test]
    fn a_largest_size_is_found_by_halving() {
        use rolidium_kernel::largest_working_size;
        let m = largest_working_size(10.0, |v| v <= 2.3).unwrap();
        assert!((2.2..=2.3).contains(&m), "{m}");
        assert_eq!(largest_working_size(10.0, |_| false), None);
        assert!(largest_working_size(10.0, |v| v < 0.01).is_none());
        assert!(largest_working_size(10.0, |v| v < 0.5).is_some());
    }
    /// Draws a square (side `side`, lower corner at x, y) on XY and pulls it up by `height` in Auto mode.
    fn pull_square(d: &mut Document, x: f64, y: f64, side: f64, height: f64) -> Result<Computed, DocError> {
        let sk = d
            .apply(Command::AddEntity {
                target: SketchTarget::New {
                    plane: PlaneDef::base(),
                    body: None,
                },
                entity: Entity::Rect {
                    a: rolidium_sketch::DVec2::new(x, y),
                    b: rolidium_sketch::DVec2::new(x + side, y + side),
                },
            })
            .unwrap()
            .created_sketch
            .unwrap();
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: height,
            mode: PullMode::Auto,
        })
    }

    #[test]
    fn a_new_volume_that_touches_or_overlaps_a_body_joins_it() {
        // touching with a face (side by side), overlapping, and a volume that grows on the body's own face level
        for (name, x, y) in [("face", 10.0, 0.0), ("overlap", 5.0, 5.0)] {
            let mut d = Document::new();
            pull_square(&mut d, 0.0, 0.0, 10.0, 10.0).unwrap();
            let c = pull_square(&mut d, x, y, 10.0, 10.0).unwrap();
            assert_eq!(d.bodies().len(), 1, "{name}: one body");
            assert!(c.notice.is_none(), "{name}");
            let v = d.bodies()[0].solid.volume().unwrap();
            let want = if name == "face" { 2000.0 } else { 2000.0 - 250.0 };
            assert!((v - want).abs() < 1e-6, "{name}: {v}");
            assert!(d.bodies()[0].solid.is_valid());
            // one step back brings the two bodies' state back
            assert!(d.undo());
            assert_eq!(d.bodies().len(), 1);
            assert!((d.bodies()[0].solid.volume().unwrap() - 1000.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_new_volume_that_touches_nothing_is_a_body_of_its_own() {
        let mut d = Document::new();
        pull_square(&mut d, 0.0, 0.0, 10.0, 10.0).unwrap();
        let c = pull_square(&mut d, 12.0, 0.0, 10.0, 10.0).unwrap();
        assert_eq!(d.bodies().len(), 2);
        assert!(c.notice.is_none(), "{:?}", c.notice);
    }

    #[test]
    fn a_new_volume_touching_only_along_an_edge_or_a_point_stays_apart_and_says_so() {
        {
            let (name, x, y) = ("edge", 10.0, 10.0);
            let mut d = Document::new();
            pull_square(&mut d, 0.0, 0.0, 10.0, 10.0).unwrap();
            let c = pull_square(&mut d, x, y, 10.0, 10.0).unwrap();
            assert_eq!(d.bodies().len(), 2, "{name}");
            assert!(c.notice.is_some(), "{name}");
        }
    }

    #[test]
    fn a_new_volume_bridging_two_bodies_joins_all_three_into_one() {
        let mut d = Document::new();
        pull_square(&mut d, 0.0, 0.0, 10.0, 10.0).unwrap();
        pull_square(&mut d, 20.0, 0.0, 10.0, 10.0).unwrap();
        assert_eq!(d.bodies().len(), 2);
        pull_square(&mut d, 10.0, 0.0, 10.0, 10.0).unwrap();
        assert_eq!(d.bodies().len(), 1);
        assert!((d.bodies()[0].solid.volume().unwrap() - 3000.0).abs() < 1e-6);
    }

    #[test]
    fn a_new_volume_inside_a_body_adds_nothing_and_says_so() {
        let mut d = Document::new();
        pull_square(&mut d, 0.0, 0.0, 10.0, 10.0).unwrap();
        let e = pull_square(&mut d, 2.0, 2.0, 4.0, 4.0).unwrap_err().to_string();
        assert!(e.contains("nothing to add"), "{e}");
        assert_eq!(d.bodies().len(), 1);
        assert!((d.bodies()[0].solid.volume().unwrap() - 1000.0).abs() < 1e-6);
    }
    fn pipe_doc() -> (Document, BodyId, u32) {
        use rolidium_kernel::{BooleanOp, EdgeKind, Solid};
        let outer = Solid::cylinder(20.0, 30.0, DVec3::ZERO, DVec3::Z).unwrap();
        let bore = Solid::cylinder(12.0, 30.0, DVec3::ZERO, DVec3::Z).unwrap();
        let pipe = outer.boolean(&bore, BooleanOp::Cut).unwrap().solid;
        let mut d = Document::new();
        d.apply(Command::AddSolids { solids: vec![pipe] }).unwrap();
        let id = d.bodies()[0].id;
        let s = d.body(id).unwrap().solid.clone();
        let e = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                i.kind == EdgeKind::Circle && (i.radius - 12.0).abs() < 1e-6 && i.start.z > 29.0
            })
            .unwrap();
        (d, id, e.0)
    }

    #[test]
    fn fill_the_inner_circle_of_a_pipe_and_pull_down_gives_a_full_cylinder() {
        let (mut d, id, e) = pipe_doc();
        let c = d
            .apply(Command::FillLoop {
                body: id,
                edges: vec![e],
            })
            .unwrap();
        let sk = c.created_sketch.unwrap();
        // the region is a disc of the exact radius, on the plane of the top
        let regions = d.sketch(sk).unwrap().sketch.regions();
        assert_eq!(regions.len(), 1);
        assert!(
            (regions[0].area() - std::f64::consts::PI * 144.0).abs() < 1e-9,
            "{}",
            regions[0].area()
        );
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -30.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 1, "the plug joins the pipe");
        let v = d.bodies()[0].solid.volume().unwrap();
        assert!((v - std::f64::consts::PI * 400.0 * 30.0).abs() < 1e-6, "{v}");
        assert!(d.bodies()[0].solid.is_valid());
        // one Undo takes the plug away again
        assert!(d.undo());
        assert!(
            (d.bodies()[0].solid.volume().unwrap() - std::f64::consts::PI * (400.0 - 144.0) * 30.0).abs()
                < 1e-6
        );
    }

    #[test]
    fn fill_and_pull_up_makes_a_plug_on_top_that_touches_the_pipe_only_along_the_circle() {
        let (mut d, id, e) = pipe_doc();
        let sk = d
            .apply(Command::FillLoop {
                body: id,
                edges: vec![e],
            })
            .unwrap()
            .created_sketch
            .unwrap();
        let c = d
            .apply(Command::PullRegion {
                sketch: sk,
                region: 0,
                distance: 10.0,
                mode: PullMode::Auto,
            })
            .unwrap();
        // one solid cannot be made of a contact along a line: the plug is a body of its own, and the user is told
        assert!(c.notice.is_some());
        assert_eq!(d.bodies().len(), 2);
        let plug = d
            .bodies()
            .iter()
            .map(|b| b.solid.volume().unwrap())
            .fold(f64::MAX, f64::min);
        assert!(
            (plug - std::f64::consts::PI * 144.0 * 10.0).abs() < 1e-6,
            "{plug}"
        );
    }

    #[test]
    fn fill_says_why_when_the_edges_do_not_make_a_loop() {
        let (mut d, id) = doc_with_box();
        let s = d.body(id).unwrap().solid.clone();
        let one = s.edges().next().unwrap().0;
        let err = d
            .apply(Command::FillLoop {
                body: id,
                edges: vec![one],
            })
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Several edges meet") || err.contains("closed loop"),
            "{err}"
        );
        assert!(d
            .apply(Command::FillLoop {
                body: id,
                edges: vec![]
            })
            .is_err());
    }

    /// A sketch on XY with the four sides of a 10 mm square, each shortened by `g` at both ends (a gap in every corner).
    fn gapped_square_sketch(d: &mut Document, g: f64) -> (SketchId, Vec<rolidium_sketch::EntityId>) {
        let v = rolidium_sketch::DVec2::new;
        let sides = [
            (v(g, 0.0), v(10.0 - g, 0.0)),
            (v(10.0, g), v(10.0, 10.0 - g)),
            (v(10.0 - g, 10.0), v(g, 10.0)),
            (v(0.0, 10.0 - g), v(0.0, g)),
        ];
        let mut sk = None;
        for (a, b) in sides {
            let c = d
                .apply(Command::AddEntity {
                    target: match sk {
                        None => SketchTarget::New {
                            plane: PlaneDef::base(),
                            body: None,
                        },
                        Some(id) => SketchTarget::Existing(id),
                    },
                    entity: Entity::Line { a, b },
                })
                .unwrap();
            sk = sk.or(c.created_sketch);
        }
        let sk = sk.unwrap();
        let ids = d
            .sketch(sk)
            .unwrap()
            .sketch
            .entities()
            .iter()
            .map(|(i, _)| *i)
            .collect();
        (sk, ids)
    }

    #[test]
    fn join_ends_closes_a_rectangle_with_gaps_and_the_regions_follow() {
        let mut d = Document::new();
        let (sk, _) = gapped_square_sketch(&mut d, 0.3);
        assert!(
            d.sketch(sk).unwrap().sketch.regions().is_empty(),
            "open: no region"
        );
        d.apply(Command::JoinEnds {
            sketch: sk,
            entities: vec![],
            max_gap: 1.0,
        })
        .unwrap();
        let regions = d.sketch(sk).unwrap().sketch.regions();
        assert_eq!(regions.len(), 1);
        // 4 bridges of 0.3 * sqrt(2) cut the corners: area = 100 - ... > 90
        assert!(
            regions[0].area() > 90.0 && regions[0].area() < 100.0,
            "{}",
            regions[0].area()
        );
        // one step back: the gaps are back, the whole join was one step
        assert!(d.undo());
        assert!(d.sketch(sk).unwrap().sketch.regions().is_empty());
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 4);
    }

    #[test]
    fn join_ends_leaves_gaps_above_the_limit_and_says_so() {
        let mut d = Document::new();
        let (sk, _) = gapped_square_sketch(&mut d, 3.0);
        let e = d
            .apply(Command::JoinEnds {
                sketch: sk,
                entities: vec![],
                max_gap: 1.0,
            })
            .unwrap_err()
            .to_string();
        assert!(e.contains("nothing to join"), "{e}");
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 4);
    }

    #[test]
    fn join_ends_with_a_selection_touches_only_the_selected_lines() {
        let mut d = Document::new();
        let (sk, ids) = gapped_square_sketch(&mut d, 0.3);
        // only two neighbouring sides: their shared corner is joined, the others are not
        d.apply(Command::JoinEnds {
            sketch: sk,
            entities: vec![ids[0], ids[1]],
            max_gap: 1.0,
        })
        .unwrap();
        assert_eq!(d.sketch(sk).unwrap().sketch.entities().len(), 5);
        // the whole sketch would have added four
    }

    #[test]
    fn join_ends_welds_a_tiny_gap_without_a_new_line() {
        let mut d = Document::new();
        let (sk, ids) = gapped_square_sketch(&mut d, 0.0);
        let before = d.sketch(sk).unwrap().sketch.entity(ids[0]).copied().unwrap();
        d.apply(Command::ReplaceEntity {
            sketch: sk,
            entity: ids[0],
            new: Entity::Line {
                a: rolidium_sketch::DVec2::new(0.0, 0.0),
                b: rolidium_sketch::DVec2::new(9.996, 0.0),
            },
        })
        .unwrap();
        let _ = before;
        d.apply(Command::JoinEnds {
            sketch: sk,
            entities: vec![],
            max_gap: 1.0,
        })
        .unwrap();
        assert_eq!(
            d.sketch(sk).unwrap().sketch.entities().len(),
            4,
            "welded: no new line"
        );
        assert_eq!(d.sketch(sk).unwrap().sketch.regions().len(), 1);
    }

    #[test]
    fn join_curves_makes_one_line_of_two_that_nearly_meet() {
        let mut d = Document::new();
        let add = |d: &mut Document, pts: Vec<DVec3>| {
            d.apply(Command::AddCurve {
                def: curves::CurveDef::Polyline {
                    points: pts,
                    radius: 0.0,
                },
            })
            .unwrap()
            .created_curve
            .unwrap()
        };
        let a = add(&mut d, vec![DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)]);
        let _b = add(
            &mut d,
            vec![DVec3::new(10.5, 0.0, 0.0), DVec3::new(10.5, 10.0, 0.0)],
        );
        d.apply(Command::JoinCurves {
            curves: vec![],
            max_gap: 1.0,
        })
        .unwrap();
        assert_eq!(d.curves().len(), 1);
        match &d.curve(a).unwrap().def {
            curves::CurveDef::Polyline { points, .. } => assert_eq!(points.len(), 4, "{points:?}"),
            _ => panic!(),
        }
    }
}

#[cfg(test)]
mod naming_tests {
    use super::*;
    use rolidium_kernel::DVec3;
    use rolidium_sketch::{DVec2, Entity};

    fn named_box(d: &mut Document, name: &str, at: f64) -> BodyId {
        d.apply(Command::AddBox {
            name: name.into(),
            min: DVec3::new(at, 0.0, 0.0),
            max: DVec3::new(at + 10.0, 10.0, 10.0),
        })
        .unwrap();
        d.bodies().last().unwrap().id
    }

    #[test]
    fn a_name_is_free_text_it_may_repeat_and_it_survives_operations() {
        let mut d = Document::new();
        let a = named_box(&mut d, "Frame profile left", 0.0);
        let b = named_box(&mut d, "Frame profile left", 30.0);
        assert_eq!(
            d.body(a).unwrap().name,
            d.body(b).unwrap().name,
            "names may repeat"
        );
        // an operation keeps the name: pull a face, round an edge
        let face = d.body(a).unwrap().solid.faces().find(|f| {
            let i = d.body(a).unwrap().solid.face_info(*f).unwrap();
            i.normal.z > 0.99
        });
        d.apply(Command::PullFace {
            body: a,
            face: face.unwrap(),
            distance: 5.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert_eq!(d.body(a).unwrap().name, "Frame profile left");
        // a copy has the same name
        let p = d.body(b).unwrap().solid.props().unwrap();
        d.apply(Command::Move {
            bodies: vec![b],
            translation: DVec3::new(0.0, 50.0, 0.0),
            pivot: (p.min + p.max) * 0.5,
            axis: DVec3::Z,
            angle: 0.0,
            copy: true,
        })
        .unwrap();
        assert_eq!(d.bodies().last().unwrap().name, "Frame profile left");
    }

    #[test]
    fn renaming_is_one_step_that_undo_takes_back() {
        let mut d = Document::new();
        let a = named_box(&mut d, "Plate", 0.0);
        d.apply(Command::Rename {
            target: ItemId::Body(a),
            name: "  Lid  ".into(),
        })
        .unwrap();
        assert_eq!(d.body(a).unwrap().name, "Lid");
        assert!(d.undo());
        assert_eq!(d.body(a).unwrap().name, "Plate");
        assert!(d
            .apply(Command::Rename {
                target: ItemId::Body(a),
                name: "  ".into()
            })
            .is_err());
    }

    #[test]
    fn a_merged_body_keeps_the_name_of_its_target_and_a_new_pull_mode_makes_a_body_of_its_own() {
        let mut d = Document::new();
        let a = named_box(&mut d, "Base", 0.0);
        let b = named_box(&mut d, "Tool", 10.0); // touches a face of Base
        d.apply(Command::Combine {
            tolerance: 0.0,
            target: a,
            tools: vec![b],
            op: CombineOp::Merge,
            keep_tools: false,
            source_colors: true,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 1);
        assert_eq!(d.bodies()[0].name, "Base");
        // New mode: the pulled volume touches the body but stays a body of its own
        let mut d = Document::new();
        named_box(&mut d, "Base", 0.0);
        d.apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::base(),
                body: None,
            },
            entity: Entity::Rect {
                a: DVec2::new(0.0, 0.0),
                b: DVec2::new(5.0, 5.0),
            },
        })
        .unwrap();
        let sk = d.sketches()[0].id;
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: 20.0,
            mode: PullMode::New,
        })
        .unwrap();
        assert_eq!(d.bodies().len(), 2, "a new body although it overlaps Base");
    }

    #[test]
    fn named_solids_are_added_with_their_names() {
        let mut d = Document::new();
        let s = Solid::cuboid(DVec3::ZERO, DVec3::new(1.0, 1.0, 1.0)).unwrap();
        d.apply(Command::AddNamedSolids {
            solids: vec![(s.clone(), "Z ball screw".into()), (s, String::new())],
        })
        .unwrap();
        assert_eq!(d.bodies()[0].name, "Z ball screw");
        // a body without a name is named by what it is
        assert_eq!(d.bodies()[1].name, "Box");
    }
}

/// The sketch `id` is a source of a link of the state (see `Document::sketch_is_used`).
fn sketch_used(st: &State, id: SketchId) -> bool {
    st.links.iter().any(|l| {
        generate::deps(&l.kind).sketches.contains(&id)
            || l.fill
                .as_ref()
                .is_some_and(|f| matches!(f.rect, links::RectRef::Sketch { sketch, .. } if sketch == id))
    })
}

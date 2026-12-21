// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Cuts through threads (R3-4, variant a of docs/design/thread-cuts.md). The faces of a thread made in the program are approximated: its crests and roots lie
//! on their cylinders only within about 1e-5 to 1e-4 mm. A tool lying exactly on such a radius makes the kernel intersect two nearly coincident surfaces along a
//! whole helix, which fails or leaves bodies of no volume. Here:
//!
//! * the bodies of no volume a cut or a merge leaves are dropped, and a cut that then removed nothing is refused as such;
//! * a failed pull of a sketch region whose border lies on (or touches) the radius of a crest or a root of a thread is made again with the tool 0.001 mm larger,
//!   then 0.001 mm smaller; the result goes through every check of a cut;
//! * a profile of a sweep along a helix whose base lies exactly on the surface of the body gets advice that says what to change.

use crate::{BodyId, DocError, LoftRef, State, SweepPath};
use rolidium_kernel::{KernelError, Solid};
use rolidium_sketch::{offset_chain, Contour, DVec2, PlaneDef, Region, Segment};
use std::cell::Cell;

/// How much the tool is made larger or smaller when it lies on a face of a thread (mm).
pub const THREAD_STEP: f64 = 0.001;
/// How near the border of a tool must lie to the radius of a crest or a root of a thread to count as lying on it (mm). Well under [`THREAD_STEP`], so that the
/// moved tool lies off the face; above the approximation of the faces of a thread (1e-5 to 1e-4 mm).
pub const ON_THREAD: f64 = 2e-4;

/// The text of a cut that removed nothing once the bodies of no volume the calculation left were dropped.
pub const NOTHING_TO_REMOVE_DROPPED: &str = "There is nothing to remove here: the shape only touches the body (the calculation left only pieces of no volume, which were dropped), so nothing was changed";
/// The text of a cut that left the body in one piece with its faces split but removed nothing: the tool shares no volume with the body (R3-6).
pub const NOTHING_TO_REMOVE_TOUCHES: &str =
    "There is nothing to remove here: the shape only touches the body (it shares no volume with it), so nothing was changed";

thread_local! {
    /// The step by which the tool of the pull of a sketch region is made larger (positive) or smaller, while the pull is made again off a face of a thread.
    static TOOL_GROW: Cell<f64> = const { Cell::new(0.0) };
    /// How many bodies of no volume the command running on this thread dropped.
    static DROPPED: Cell<usize> = const { Cell::new(0) };
    /// Whether a cut of the command running on this thread was found to only touch a body (R3-6).
    static TOUCHED: Cell<bool> = const { Cell::new(false) };
}

/// The step by which the tool of the pull of a region is made larger now (0: as drawn).
pub(crate) fn tool_grow() -> f64 {
    TOOL_GROW.with(|g| g.get())
}

/// Runs `f` with the tool of the pull of a region made larger by `d` (smaller when negative).
pub(crate) fn with_tool_grow<T>(d: f64, f: impl FnOnce() -> T) -> T {
    struct Reset(f64);
    impl Drop for Reset {
        fn drop(&mut self) {
            TOOL_GROW.with(|g| g.set(self.0));
        }
    }
    let _reset = Reset(TOOL_GROW.with(|g| g.replace(d)));
    f()
}

pub(crate) fn clear_dropped() {
    DROPPED.with(|d| d.set(0));
    TOUCHED.with(|t| t.set(false));
}

/// Whether a cut that left the body in one piece (of volume `after`) removed nothing: the volume differs from the body (`before`) by no more than the integral
/// of the kernel over freeform faces (as [`nothing_removed`]) and the kernel says, on its own, that the tool shares no volume with the body (R3-6: a ring from
/// the flat crests of a thread outwards, whose side lies on the crests, left the tube in one piece with its faces split and 0.0016 mm3 less).
pub(crate) fn only_touches(body: &Solid, tool: &Solid, before: f64, after: f64) -> Result<bool, KernelError> {
    let small = 1e-3f64.max(1e-6 * before.abs());
    let noise = small.max(2e-5 * before.abs());
    if (before - after).abs() > noise {
        return Ok(false);
    }
    // the common part decides by its own size, not by that of the body: a hole of 0.2 mm3 in a box of 240 000 mm3 lies within the noise of the body but is
    // a cut; under 0.001 mm3 it is a body of no volume (as the pieces of R3-4)
    let touches = !matches!(body.shared_volume(tool)?, Some(v) if v > 1e-3);
    if touches {
        TOUCHED.with(|t| t.set(true));
    }
    Ok(touches)
}

/// Whether bodies of no volume were dropped by the command running on this thread.
pub(crate) fn dropped_any() -> bool {
    DROPPED.with(|d| d.get()) > 0
}

/// A body of no volume left by a cut, a pull or a merge of a body of volume `original`: under 0.001 mm3 or under a millionth of the body (its volume may be
/// negative: a sliver turned inside out).
pub fn negligible(volume: f64, original: f64) -> bool {
    volume.abs() < 1e-3 || volume.abs() < 1e-6 * original.abs()
}

/// The pieces of a body of volume `original` without those of no volume ([`negligible`]); the number dropped is noted for the message.
pub(crate) fn drop_negligible(parts: Vec<Solid>, original: f64) -> Vec<Solid> {
    let n = parts.len();
    let kept: Vec<Solid> = parts
        .into_iter()
        .filter(|p| p.volume().map_or(true, |v| !negligible(v, original)))
        .collect();
    if kept.len() < n {
        DROPPED.with(|d| d.set(d.get() + n - kept.len()));
    }
    kept
}

/// After the pieces of no volume were dropped, whether the one piece left (of volume `after`) is the body as it was: the tool shares no volume with the body
/// (the kernel says so on its own), and the volume of what is left differs from the body only by the integral of the kernel over the faces of a thread (2e-5 of
/// it, measured in the study). A tool that shares volume with the body but whose cut lost it is a failure, not "nothing".
pub(crate) fn nothing_removed(
    body: &Solid,
    tool: &Solid,
    before: f64,
    after: f64,
) -> Result<bool, KernelError> {
    let small = 1e-3f64.max(1e-6 * before.abs());
    let noise = small.max(2e-5 * before.abs());
    if before - after > noise {
        return Ok(false);
    }
    // under the size of a body of no volume it is nothing; between that and the integral, the common part decides (it costs about as much as the cut)
    if before - after <= small {
        return Ok(true);
    }
    match body.shared_volume(tool)? {
        Some(v) if v > small => Err(KernelError::InvalidResult),
        _ => Ok(true),
    }
}

/// The region with its border moved outwards by `d` (inwards when negative): the outer loop grows, the holes shrink.
pub(crate) fn grown_region(reg: &Region, d: f64) -> Result<Region, DocError> {
    let moved = |c: &Contour, outer: bool| -> Result<Contour, DocError> {
        // a loop counter-clockwise has its outside on the right; a hole grows the region when it moves towards its own inside
        let ccw = c.signed_area() >= 0.0;
        let e = if ccw == outer { d } else { -d };
        Ok(Contour {
            segments: offset_chain(&c.segments, true, e).map_err(KernelError::Invalid)?,
        })
    };
    let mut r = reg.clone();
    r.outer = moved(&reg.outer, true)?;
    r.holes = reg
        .holes
        .iter()
        .map(|h| moved(h, false))
        .collect::<Result<_, _>>()?;
    // the arcs moved: no longer the pieces of the smooth curves they were
    r.smooth.clear();
    Ok(r)
}

/// The nearest and the farthest distance of a segment from `o`, each with whether it is reached inside the segment (not at an end): a border that reaches a radius
/// only at a corner neither lies on it nor touches it.
fn extremes(s: &Segment, o: DVec2) -> [(f64, bool); 2] {
    match *s {
        Segment::Line { a, b } => {
            let d = b - a;
            let len2 = d.length_squared();
            let t = if len2 > 0.0 { (o - a).dot(d) / len2 } else { 0.0 };
            let near = (o - (a + d * t.clamp(0.0, 1.0))).length();
            let far = (a - o).length().max((b - o).length());
            [(near, t > 1e-9 && t < 1.0 - 1e-9), (far, false)]
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let c = center - o;
            let dist = c.length();
            if dist < ON_THREAD {
                // round the point: every point is as far as the radius
                return [(radius, true), (radius, true)];
            }
            let holds = |ang: f64| {
                if sweep.abs() >= std::f64::consts::TAU - 1e-9 {
                    return true;
                }
                let along = if sweep >= 0.0 {
                    (ang - start).rem_euclid(std::f64::consts::TAU)
                } else {
                    (start - ang).rem_euclid(std::f64::consts::TAU)
                };
                along > 1e-9 && along < sweep.abs() - 1e-9
            };
            let away = c.to_angle();
            let toward = (-c).to_angle();
            [
                ((dist - radius).abs(), holds(toward)),
                (dist + radius, holds(away)),
            ]
        }
    }
}

/// Where the border of a tool lies on a thread: the name of the body and the radius.
#[derive(Debug, Clone, PartialEq)]
pub struct OnThread {
    pub body: BodyId,
    pub name: String,
    pub radius: f64,
}

/// Whether the border of `reg` (on `plane`) lies on the radius of a crest or a root of a thread of one of `bodies`, or touches that radius from inside or outside
/// (a circle off the axis whose edge reaches exactly the crests of an inside thread), within [`ON_THREAD`]. The plane must be square to the axis of the thread.
pub fn region_on_thread(st: &State, plane: &PlaneDef, reg: &Region, bodies: &[BodyId]) -> Option<OnThread> {
    for id in bodies {
        let Some(b) = st.bodies.iter().find(|b| b.id == *id && b.visible) else {
            continue;
        };
        for t in b.solid.thread_radii() {
            if plane.normal.normalize_or_zero().cross(t.axis).length() > 1e-9 {
                continue;
            }
            let o = plane.to_2d(t.origin);
            for seg in reg
                .outer
                .segments
                .iter()
                .chain(reg.holes.iter().flat_map(|h| h.segments.iter()))
            {
                for (r, inside) in extremes(seg, o) {
                    if !inside {
                        continue;
                    }
                    if let Some(rt) = t.radii.iter().find(|rt| (*rt - r).abs() <= ON_THREAD) {
                        return Some(OnThread {
                            body: b.id,
                            name: b.name.clone(),
                            radius: *rt,
                        });
                    }
                }
            }
        }
    }
    None
}

/// R3-5: whether a solid used as a tool (the tool of a cut by Combine) lies on the radius of a crest or a root of a thread of one of `bodies`, or touches it,
/// within [`ON_THREAD`]: a round face of the tool parallel to the axis of the thread whose nearest or farthest distance from the axis is that radius (a
/// cylinder of the radius of the roots on the axis, a cylinder off the axis that reaches the crests), or a flat face parallel to the axis at that distance.
pub fn solid_on_thread(st: &State, tool: &Solid, bodies: &[BodyId]) -> Option<OnThread> {
    for id in bodies {
        let Some(b) = st.bodies.iter().find(|b| b.id == *id && b.visible) else {
            continue;
        };
        for t in b.solid.thread_radii() {
            let axis = t.axis.normalize_or_zero();
            let across = |p: rolidium_kernel::DVec3| {
                let d = p - t.origin;
                d - axis * d.dot(axis)
            };
            for f in tool.faces() {
                let Ok(i) = tool.face_info(f) else { continue };
                let radii: Vec<f64> = match i.kind {
                    rolidium_kernel::FaceKind::Cylinder
                        if i.normal.normalize_or_zero().cross(axis).length() <= 1e-9 =>
                    {
                        let d = across(i.origin).length();
                        if d < ON_THREAD {
                            vec![i.radius]
                        } else {
                            vec![(d - i.radius).abs(), d + i.radius]
                        }
                    }
                    rolidium_kernel::FaceKind::Plane
                        if i.normal.normalize_or_zero().dot(axis).abs() <= 1e-9 =>
                    {
                        vec![across(i.origin).dot(i.normal.normalize_or_zero()).abs()]
                    }
                    _ => continue,
                };
                for r in radii {
                    if let Some(rt) = t.radii.iter().find(|rt| (*rt - r).abs() <= ON_THREAD) {
                        return Some(OnThread {
                            body: b.id,
                            name: b.name.clone(),
                            radius: *rt,
                        });
                    }
                }
            }
        }
    }
    None
}

/// R3-5: whether the border of the flat face `face` of `body` lies on the radius of a crest or a root of a thread of that body over a stretch (three points of
/// its outline in a row within [`ON_THREAD`] of the radius, round an axis square to the face): the prism of such a face, the tool of its pull, lies on the face
/// of the thread.
pub fn face_on_thread(st: &State, body: BodyId, face: rolidium_kernel::FaceId) -> Option<OnThread> {
    let b = st.bodies.iter().find(|b| b.id == body)?;
    let info = b.solid.face_info(face).ok()?;
    if info.kind != rolidium_kernel::FaceKind::Plane {
        return None;
    }
    let loops = b.solid.face_outline(face, 0.01).ok()?;
    for t in b.solid.thread_radii() {
        let axis = t.axis.normalize_or_zero();
        if info.normal.normalize_or_zero().cross(axis).length() > 1e-9 {
            continue;
        }
        let r_of = |p: rolidium_kernel::DVec3| {
            let d = p - t.origin;
            (d - axis * d.dot(axis)).length()
        };
        for rt in &t.radii {
            for l in &loops {
                let mut run = 0;
                for p in l {
                    if (r_of(p.as_dvec3()) - rt).abs() <= ON_THREAD {
                        run += 1;
                        if run >= 3 {
                            return Some(OnThread {
                                body: b.id,
                                name: b.name.clone(),
                                radius: *rt,
                            });
                        }
                    } else {
                        run = 0;
                    }
                }
            }
        }
    }
    None
}

/// The notice of a pull made with its tool moved off a face of a thread.
pub fn moved_off_thread_text(name: &str, radius: f64, step: f64) -> String {
    let by = crate::fmt_tolerance(step.abs());
    if step > 0.0 {
        format!("The tool lay on the radius of a crest or a root of the thread of '{name}' ({radius:.3} mm), where the calculation fails, so it was made larger by {by} mm")
    } else {
        format!("The tool lay on the radius of a crest or a root of the thread of '{name}' ({radius:.3} mm), where the calculation fails, so it was made smaller by {by} mm")
    }
}

/// The advice for a sweep along a helix whose profile lies with its base or its top exactly on a round face of a body round the axis of the helix (the flush
/// profile of a thread): the sweep meets that face along the whole helix, and the calculation fails or removes nothing. `None` when the profile is not such.
pub(crate) fn flush_profile_advice(st: &State, profile: &LoftRef, path: &SweepPath) -> Option<String> {
    let LoftRef::Region { sketch, region } = profile else {
        return None;
    };
    let SweepPath::Curve(cid) = path else { return None };
    let crate::CurveDef::Helix(h) = &st.curves.iter().find(|c| c.id == *cid)?.def else {
        return None;
    };
    if h.cone_deg.abs() > 1e-9 {
        return None;
    }
    let sd = st.sketches.iter().find(|s| s.id == *sketch)?;
    let reg = sd.sketch.regions().get(*region)?.clone();
    let axis = h.axis.normalize_or_zero();
    let radial = |p: rolidium_kernel::DVec3| {
        let d = p - h.origin;
        (d - axis * d.dot(axis)).length()
    };
    let pts: Vec<f64> = reg
        .outer
        .polyline(0.01)
        .into_iter()
        .map(|p| radial(sd.plane.to_3d(p)))
        .collect();
    let (rmin, rmax) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(*r), b.max(*r)));
    if pts.is_empty() {
        return None;
    }
    // the round faces of the bodies round the axis of the helix
    for b in st.bodies.iter().filter(|b| b.visible) {
        for f in b.solid.faces() {
            let Ok(i) = b.solid.face_info(f) else { continue };
            if i.kind != rolidium_kernel::FaceKind::Cylinder
                || i.normal.normalize_or_zero().cross(axis).length() > 1e-9
                || radial(i.origin) > 1e-6
            {
                continue;
            }
            for (r, toward) in [(rmin, true), (rmax, false)] {
                if (r - i.radius).abs() <= ON_THREAD {
                    return Some(flush_text(&b.name, i.radius, toward, 0.1 * h.pitch));
                }
            }
        }
    }
    None
}

/// The advice for a profile flush with a round face of `name` of `radius`; `toward`: the profile lies outside the face and its base must reach towards the axis.
pub fn flush_text(name: &str, radius: f64, toward: bool, tenth: f64) -> String {
    if toward {
        format!("The profile lies with its base exactly on the round face of '{name}' ({radius:.3} mm from the axis), so the sweep along the helix meets that face along the whole helix and cannot be calculated: draw the base of the profile past the face towards the axis, by a tenth of the pitch ({tenth:.3} mm) as the teeth of a thread are drawn; 0.001 mm is enough for the calculation")
    } else {
        format!("The profile lies with its top exactly on the round face of '{name}' ({radius:.3} mm from the axis), so the sweep along the helix meets that face along the whole helix and cannot be calculated: draw the top of the profile past the face away from the axis, by a tenth of the pitch ({tenth:.3} mm); 0.001 mm is enough for the calculation")
    }
}

/// The text of a cut that removed nothing: `plain`, or [`NOTHING_TO_REMOVE_DROPPED`] when the calculation left only pieces of no volume.
pub(crate) fn nothing_text(plain: &str) -> String {
    if dropped_any() {
        NOTHING_TO_REMOVE_DROPPED.to_string()
    } else if TOUCHED.with(|t| t.get()) {
        NOTHING_TO_REMOVE_TOUCHES.to_string()
    } else {
        plain.to_string()
    }
}

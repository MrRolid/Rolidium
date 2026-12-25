// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Two links that work on one body: a hollow body (the Shell) and text raised from a flat face or engraved into it. Both remember their numbers and the place they
//! work at (not the numbers of faces, which change), and are calculated again when a number or the body they start from changes.

use super::*;
use rolidium_kernel::{FaceKind, OpResult};
pub use rolidium_text::Align as TextAlign;

fn bad(msg: impl Into<String>) -> DocError {
    DocError::Kernel(KernelError::Invalid(msg.into()))
}

// ---------------------------------------------------------------- where a face is

/// A face found again by what it is and where it lies (the numbers of faces change with every operation).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceAnchor {
    pub kind: FaceKind,
    /// A plane: the outward normal; a round face: its axis.
    pub normal: DVec3,
    pub origin: DVec3,
    pub radius: f64,
    pub area: f64,
}

impl FaceAnchor {
    pub fn of(solid: &Solid, face: FaceId) -> Result<FaceAnchor, DocError> {
        let i = solid.face_info(face)?;
        Ok(FaceAnchor {
            kind: i.kind,
            normal: i.normal,
            origin: i.origin,
            radius: i.radius,
            area: i.area,
        })
    }

    /// The face of `solid` that this anchor describes best, `None` when nothing is near.
    pub fn find(&self, solid: &Solid) -> Option<FaceId> {
        let mut best: Option<(f64, FaceId)> = None;
        for f in solid.faces() {
            let Ok(i) = solid.face_info(f) else { continue };
            if i.kind != self.kind {
                continue;
            }
            let score = match self.kind {
                FaceKind::Plane => {
                    if i.normal.dot(self.normal) < 0.9999 {
                        continue;
                    }
                    let off = (i.origin - self.origin).dot(self.normal).abs();
                    if off > 1e-3 {
                        continue;
                    }
                    (i.area - self.area).abs() / self.area.max(1e-9)
                }
                _ => {
                    let axis_ok = i
                        .normal
                        .normalize_or_zero()
                        .dot(self.normal.normalize_or_zero())
                        .abs()
                        > 0.9999;
                    let d = (i.origin - self.origin)
                        .cross(self.normal.normalize_or_zero())
                        .length();
                    if !axis_ok || d > 1e-3 || (i.radius - self.radius).abs() > 1e-3 {
                        continue;
                    }
                    (i.area - self.area).abs() / self.area.max(1e-9)
                }
            };
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, f));
            }
        }
        best.map(|b| b.1)
    }
}

// ---------------------------------------------------------------- the shell

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellSide {
    /// The outside of the body stays, the walls grow inwards.
    #[default]
    Inwards,
    /// The inside stays, the walls grow outwards.
    Outwards,
    /// Half of the wall on each side of the surface.
    Centre,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShellParams {
    /// The body that is hollowed.
    pub target: BodyId,
    /// The faces that are taken away (the openings); none: a closed hollow body.
    pub open: Vec<FaceAnchor>,
    pub thickness: f64,
    pub side: ShellSide,
    /// Round the corners that stick out (otherwise they are mitred).
    pub round_corners: bool,
    /// Walls that are thicker (positive) or thinner (negative) than the rest, by this much; the wall is found by the face of the body it grew from.
    pub heavier: Vec<(FaceAnchor, f64)>,
    /// The inner edges of the hollow (the cavity) and the outer edges are rounded with these radii (0: not rounded).
    pub inner_round: f64,
    pub outer_round: f64,
    /// Where a radius does not fit, the largest one that does is used (else the edges stay sharp and the largest radius is told).
    pub round_fit: bool,
}

/// Rounds `es` of `cur` with `radius`. When that does not go through the largest radius that does is looked for: with `fit` it is used (and said), else it is told and the edges
/// stay sharp.
fn round_group(
    cur: &mut Solid,
    es: &[rolidium_kernel::EdgeId],
    radius: f64,
    fit: bool,
    which: &str,
    notes: &mut Vec<String>,
) {
    let inner = which == "inner";
    match cur.fillet(es, radius) {
        Ok(r) => *cur = r.solid,
        Err(e) => {
            let mut n = 0;
            let largest = rolidium_kernel::largest_working_size(radius, |v| {
                n += 1;
                crate::progress::set_try("Looking for the largest radius that fits", n, 15);
                cur.fillet(es, v).is_ok()
            });
            crate::progress::clear();
            if rolidium_kernel::cancel_requested() {
                return;
            }
            let floor2 = |m: f64| (m * 100.0).floor() / 100.0;
            match (largest, fit) {
                (Some(m), true) => match cur.fillet(es, m) {
                    Ok(r) => {
                        *cur = r.solid;
                        notes.push(if inner {
                            format!("The inner edges were rounded with {} mm instead of {radius} mm (the most that fits)", floor2(m))
                        } else {
                            format!("The outer edges were rounded with {} mm instead of {radius} mm (the most that fits)", floor2(m))
                        });
                    }
                    Err(e) => notes.push(if inner {
                        format!("The inner edges could not be rounded: {e}")
                    } else {
                        format!("The outer edges could not be rounded: {e}")
                    }),
                },
                (Some(m), false) => notes.push(if inner {
                    format!("The inner edges could not be rounded with {radius} mm: the largest radius that works is about {} mm", floor2(m))
                } else {
                    format!("The outer edges could not be rounded with {radius} mm: the largest radius that works is about {} mm", floor2(m))
                }),
                (None, _) => {
                    // no radius goes through on all the edges together: the edges that can be rounded one by one are looked for
                    // (one after another: an edge is taken in when the ones taken in before and it go through together)
                    let mut good: Vec<rolidium_kernel::EdgeId> = Vec::new();
                    for x in es.iter().take(40) {
                        let mut t = good.clone();
                        t.push(*x);
                        if cur.fillet(&t, radius).is_ok() {
                            good = t;
                        }
                    }
                    let done = if good.is_empty() || good.len() == es.len() {
                        None
                    } else {
                        cur.fillet(&good, radius).ok()
                    };
                    match done {
                        Some(r) if fit => {
                            *cur = r.solid;
                            notes.push(if inner {
                                format!("Only {} of the {} inner edges could be rounded with {radius} mm, the others stay sharp", good.len(), es.len())
                            } else {
                                format!("Only {} of the {} outer edges could be rounded with {radius} mm, the others stay sharp", good.len(), es.len())
                            });
                        }
                        Some(_) => notes.push(if inner {
                            format!("The inner edges could not be rounded with {radius} mm on {} of {} edges: a smaller radius or the option the most that fits makes the rest work", es.len() - good.len(), es.len())
                        } else {
                            format!("The outer edges could not be rounded with {radius} mm on {} of {} edges: a smaller radius or the option the most that fits makes the rest work", es.len() - good.len(), es.len())
                        }),
                        None => notes.push(if inner {
                            format!("The inner edges could not be rounded: {e}")
                        } else {
                            format!("The outer edges could not be rounded: {e}")
                        }),
                    }
                }
            }
        }
    }
}

impl ShellParams {
    pub fn new(target: BodyId, thickness: f64) -> ShellParams {
        ShellParams {
            target,
            open: Vec::new(),
            thickness,
            side: ShellSide::Inwards,
            round_corners: false,
            heavier: Vec::new(),
            inner_round: 0.0,
            outer_round: 0.0,
            round_fit: false,
        }
    }
}

fn shell_once(base: &Solid, p: &ShellParams, open: &[FaceId]) -> Result<OpResult, DocError> {
    Ok(match p.side {
        ShellSide::Inwards => base.shell(open, p.thickness, true, p.round_corners)?,
        ShellSide::Outwards => base.shell(open, p.thickness, false, p.round_corners)?,
        ShellSide::Centre => {
            // each half is a shell of its own and is looked at like one (the two together hide what is wrong with the inner one)
            for side in [ShellSide::Inwards, ShellSide::Outwards] {
                let mut half = p.clone();
                half.side = side;
                half.thickness = p.thickness / 2.0;
                let made = base.shell(open, half.thickness, side == ShellSide::Inwards, p.round_corners)?;
                shell_sanity(base, &half, open, &made.solid)?;
            }
            base.shell_centre(open, p.thickness, p.round_corners)?
        }
    })
}

/// The largest triangles of the faces of a body: the face, the middle and the direction out of the body; three of every face, `most` in all, taken evenly.
fn places(
    s: &Solid,
    deviation: f64,
    but: &[FaceId],
    most: usize,
) -> Result<Vec<(FaceId, DVec3, DVec3)>, DocError> {
    let m = s.mesh_private(deviation, 0.3)?;
    let mut faces: Vec<Vec<(f64, DVec3, DVec3)>> = vec![Vec::new(); s.face_count()];
    for t in 0..m.tri_face.len() {
        let f = m.tri_face[t] as usize;
        if f >= faces.len() || but.iter().any(|b| b.0 as usize == f) {
            continue;
        }
        let [a, b, c] = [0, 1, 2].map(|k| m.positions[m.indices[3 * t + k] as usize].as_dvec3());
        let n = (b - a).cross(c - a);
        let size = n.length();
        if size > 1e-9 {
            let list = &mut faces[f];
            list.push((size, (a + b + c) / 3.0, n / size));
            if list.len() > 8 {
                list.sort_by(|x, y| y.0.total_cmp(&x.0));
                list.truncate(3);
            }
        }
    }
    let mut all = Vec::new();
    for (f, mut list) in faces.into_iter().enumerate() {
        list.sort_by(|x, y| y.0.total_cmp(&x.0));
        all.extend(list.into_iter().take(3).map(|x| (FaceId(f as u32), x.1, x.2)));
    }
    let step = (all.len() / most.max(1)).max(1);
    Ok(all.into_iter().step_by(step).collect())
}

/// Whether the wall is there (R4-2): half a wall deep behind a face of the body there is material, and behind a face of the cavity nearly a whole wall of it. Open CASCADE answers a shell of a
/// body that is hollow already, or of a round smaller than the wall, with a valid body whose cavity is turned inside out or cuts through the wall. One place of `part` may be empty.
fn wall_stands(
    base: &Solid,
    p: &ShellParams,
    open: &[FaceId],
    made: &Solid,
    part: usize,
) -> Result<bool, DocError> {
    let t = p.thickness;
    let (lo, hi) = base.bounding_box()?;
    let fine = (0.03 * t).min(0.002 * (hi - lo).length()).max(1e-4);
    let (asked, mut wrong) = (std::cell::Cell::new(0), 0);
    // on a heavy body every place takes its time: what is known after some seconds decides
    let started = std::time::Instant::now();
    let enough =
        || (started.elapsed().as_secs() >= 8 && asked.get() >= 8) || rolidium_kernel::cancel_requested();
    let mut ask = |q: DVec3| {
        asked.set(asked.get() + 1);
        wrong += usize::from(!made.contains_point(q).unwrap_or(true));
    };
    let inside = |q: DVec3| base.contains_point(q).unwrap_or(false);
    // a cavity that is there twice (a hollow body made hollow again) counts twice in the volume, not in space: places spread evenly over the body tell the two apart
    if p.side != ShellSide::Outwards {
        let (mut of_body, mut of_made) = (0, 0);
        for k in 1..=400 {
            // (an even spread without chance: multiples of three irrational steps)
            let f = |a: f64| (f64::from(k) * a).fract();
            let q =
                lo + (hi - lo) * DVec3::new(f(0.819_172_513_396), f(0.671_043_606_704), f(0.549_700_477_901));
            if enough() {
                break;
            }
            if inside(q) {
                of_body += 1;
                of_made += i32::from(made.contains_point(q).unwrap_or(false));
                if of_body == 90 {
                    break;
                }
            }
        }
        if of_body >= 25 {
            let told = made.volume()? / base.volume()?;
            let seen = f64::from(of_made) / f64::from(of_body);
            if (told - seen).abs() > 0.3 {
                rolidium_kernel::journal::note("shell", || {
                    format!("the volume says {told:.2} of the body is left, its places say {seen:.2}")
                });
                return Ok(false);
            }
        }
    }
    // the wall ends at the plane of an opening, also behind a slanted face of the cavity
    let openings: Vec<_> = open.iter().filter_map(|f| base.face_info(*f).ok()).collect();
    let curved_opening = openings.iter().any(|i| i.kind != FaceKind::Plane);
    let beyond = |q: DVec3| {
        openings
            .iter()
            .any(|i| (q - i.origin).dot(i.normal.normalize_or_zero()) > -0.05 * t)
    };
    if p.side == ShellSide::Outwards {
        for (_, c, n) in places(base, fine, open, 60)? {
            let q = c + n * (0.5 * t);
            if !enough() && base.point_is_outside(q) && !beyond(q) {
                ask(q);
            }
        }
    } else {
        for (_, c, n) in places(base, fine, open, 60)? {
            let q = c - n * (0.5 * t);
            if !enough() && inside(q) {
                ask(q);
            }
        }
        for (_, c, n) in places(made, fine, &[], 60)? {
            if !enough() && inside(c) && inside(c + n * (0.3 * t)) {
                let q = c - n * (0.9 * t);
                if !beyond(q) && !(curved_opening && !inside(q)) {
                    ask(q);
                }
            }
        }
    }
    if rolidium_kernel::cancel_requested() {
        return Err(KernelError::Cancelled.into());
    }
    let asked = asked.get();
    if wrong > 0 {
        rolidium_kernel::journal::note("shell", || {
            format!("{wrong} of {asked} places in the wall are empty")
        });
    }
    Ok(wrong * part <= asked)
}

/// The shell of a body whose rounds and chamfers are smaller than the wall: the cavity has sharp corners there, so it is the cavity of the body without them (R4-2).
fn shell_over_small_rounds(base: &Solid, p: &ShellParams) -> Option<(Solid, Vec<String>)> {
    if p.side != ShellSide::Inwards || !p.heavier.is_empty() || p.inner_round > 0.0 || p.outer_round > 0.0 {
        return None;
    }
    let map = base.blend_map();
    let mut small: Vec<Vec<FaceId>> = map
        .components
        .iter()
        .filter(|c| c.roundings.iter().all(|r| r.size <= p.thickness * (1.0 + 1e-9)))
        .map(|c| c.faces.to_vec())
        .collect();
    if small.is_empty() {
        return None;
    }
    let without = |small: &[Vec<FaceId>]| Some(base.remove_faces(&small.concat()).ok()?.solid);
    // A round in an inner corner adds material: the shell of the body without it would have lost it from its outside. Such rounds stay: each group is taken out by itself, and the body has
    // to grow by it.
    let volume = base.volume().ok()?;
    if small.len() > 1 {
        small.retain(|c| {
            base.remove_faces(c)
                .ok()
                .and_then(|r| r.solid.volume().ok())
                .is_some_and(|v| v > volume)
        });
        if small.is_empty() {
            return None;
        }
    }
    let sharp = without(&small)?;
    // (whatever went out, the whole body has to lie in the one without it: also when one group rounds inner and outer edges)
    let kept = sharp
        .boolean_checked(base, BooleanOp::Common)
        .ok()?
        .solid
        .volume()
        .ok()?;
    if (kept - volume).abs() > 1e-7 * volume {
        return None;
    }
    let (hollow, mut notes) = shell(&sharp, p).ok()?;
    notes.push(
        "The cavity has sharp corners at the rounds and chamfers that are smaller than the wall".to_string(),
    );
    let made = hollow.boolean_checked(base, BooleanOp::Common).ok()?.solid;
    let open: Vec<FaceId> = p.open.iter().filter_map(|a| a.find(base)).collect();
    (open.len() == p.open.len() && made.is_valid() && shell_sanity(base, p, &open, &made).is_ok())
        .then_some((made, notes))
}

/// Open Cascade sometimes answers a shell with the body it was given (a wall that is too thick for the details of the body, the faces that were to be taken away still there):
/// the result is valid, so nothing else tells that it is not a shell. Such an answer is a failure, and the way that takes the details off is tried.
fn shell_sanity(base: &Solid, p: &ShellParams, open: &[FaceId], made: &Solid) -> Result<(), DocError> {
    let (v0, v1) = (base.volume()?, made.volume()?);
    if v1 <= 0.0 || (p.side == ShellSide::Inwards && v1 > v0 * (1.0 - 1e-9)) {
        return Err(bad(
            "the shell cannot be made (the wall leaves no cavity, or the small details of the body are thinner than the wall)",
        ));
    }
    let same_volume = (v1 - v0).abs() <= 1e-6 * v0.abs().max(1e-9);
    if same_volume && made.face_count() == base.face_count() && p.side != ShellSide::Outwards {
        return Err(bad(
            "the shell cannot be made (the wall leaves no cavity, or the small details of the body are thinner than the wall)",
        ));
    }
    // the wall lies inside the body that was hollowed (a wall that grows inwards) or outside it (one that grows outwards): a result that does not is not a shell
    // (Asked at corners of the result, spread over it: no corner of a wall that grows inwards is outside the body, none of a wall that grows outwards inside it. It was the common part of the
    // result and the body: on a fuselage of 153 freeform faces that took more than six minutes after a shell that was made in two seconds, because every face of the result lies on a face of the body.)
    if p.side != ShellSide::Centre {
        let corners = made.corner_sample(48);
        let bad_place = match p.side {
            ShellSide::Inwards => v1 > v0 * (1.0 + 1e-9) || corners.iter().any(|c| base.point_is_outside(*c)),
            _ => corners.iter().any(|c| base.contains_point(*c).unwrap_or(false)),
        };
        if bad_place {
            return Err(bad(
                "the shell cannot be made (the wall is not where it should be)",
            ));
        }
        if !wall_stands(base, p, open, made, 20)? {
            return Err(bad(
                "the shell cannot be made (the wall is not where it should be)",
            ));
        }
    }
    for f in open {
        let Ok(a) = FaceAnchor::of(base, *f) else { continue };
        let still_there = made.faces().any(|g| {
            made.face_info(g).is_ok_and(|i| {
                i.kind == a.kind
                    && i.normal.normalize_or_zero().dot(a.normal.normalize_or_zero()) > 0.9999
                    && (i.origin - a.origin).dot(a.normal.normalize_or_zero()).abs() < 1e-3
                    && (i.area - a.area).abs() <= 0.005 * a.area.max(1e-9)
            })
        });
        if still_there && same_volume {
            return Err(bad(
                "the shell cannot be made (the face that was to be taken away is still there)",
            ));
        }
    }
    Ok(())
}

/// The shell of `base`, with the remarks about how it was made. `Err` when it cannot be made.
pub fn shell(base: &Solid, p: &ShellParams) -> Result<(Solid, Vec<String>), DocError> {
    if !(p.thickness.is_finite() && p.thickness > 1e-6) {
        return Err(bad("The wall thickness must be a positive number"));
    }
    let mut open = Vec::new();
    for a in &p.open {
        open.push(
            a.find(base)
                .ok_or_else(|| bad("A face that was to be taken away is not on the body any more"))?,
        );
    }
    let mut r = shell_once(base, p, &open)?;
    shell_sanity(base, p, &open, &r.solid)?;
    let mut notes = Vec::new();
    // thicker or thinner single walls: the face of the wall that moves (the cavity side for walls growing inwards, the outer side for walls growing outwards)
    for (anchor, extra) in &p.heavier {
        if extra.abs() < 1e-9 {
            continue;
        }
        let Some(face) = anchor.find(base) else {
            notes.push("A wall that was to be thickened is not on the body any more".to_string());
            continue;
        };
        if open.contains(&face) {
            notes.push("A wall that is an opening cannot be thickened".to_string());
            continue;
        }
        let n = anchor.normal.normalize_or_zero();
        let want_normal = if p.side == ShellSide::Outwards { n } else { -n };
        let succ = r.history.successors(0, face);
        let moved = succ.into_iter().find(|f| {
            r.solid
                .face_info(*f)
                .map(|i| i.kind == FaceKind::Plane && i.normal.dot(want_normal) > 0.9999)
                .unwrap_or(false)
        });
        let Some(f) = moved else {
            notes.push("A wall that was to be thickened could not be found in the shell (only flat walls can be changed one by one)".to_string());
            continue;
        };
        if p.thickness + extra <= 1e-6 {
            return Err(bad("A wall would be thinner than nothing"));
        }
        let next = r.solid.pull_face(f, *extra)?;
        // the history of the later steps is not needed: the walls are found by their anchors in the base
        r = OpResult {
            solid: next.solid,
            history: History::default(),
        };
    }
    // The wall that grows outwards from a body with an opening, as Open CASCADE makes it, cannot be rounded (every round on it fails). The same body made from the closed one
    // with the part beyond the opening cut off can: that is what is rounded.
    let mut round_from = r.solid.clone();
    if p.side == ShellSide::Outwards
        && (p.inner_round > 0.0 || p.outer_round > 0.0)
        && !open.is_empty()
        && p.heavier.is_empty()
    {
        if let Some(rebuilt) = outward_with_openings(base, &open, p.thickness, p.round_corners) {
            round_from = rebuilt;
        }
    }
    let (solid, mut more) = round_shell(
        &round_from,
        base,
        p.inner_round,
        p.outer_round,
        p.thickness,
        p.round_fit,
        p.side,
    );
    notes.append(&mut more);
    Ok((solid, notes))
}

/// The closed hollow body that grows outwards, cut off at the planes of the opening faces (square to an axis): the shell with openings made so that it can be rounded.
fn outward_with_openings(
    base: &Solid,
    open: &[FaceId],
    thickness: f64,
    round_corners: bool,
) -> Option<Solid> {
    let mut cur = base.shell(&[], thickness, false, round_corners).ok()?.solid;
    for f in open {
        let i = base.face_info(*f).ok()?;
        if i.kind != FaceKind::Plane {
            return None;
        }
        let n = i.normal.normalize_or_zero();
        let (axis, big) = (0..3)
            .map(|k| (k, n[k].abs()))
            .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        if big < 0.999 {
            return None;
        }
        // a block on the outer side of the plane of the face, as big as the world
        let h = 10_000.0;
        let at = i.origin[axis];
        let (mut lo, mut hi) = (DVec3::splat(-h), DVec3::splat(h));
        if n[axis] > 0.0 {
            lo[axis] = at;
            hi[axis] = at + h;
        } else {
            lo[axis] = at - h;
            hi[axis] = at;
        }
        let block = Solid::cuboid(lo, hi).ok()?;
        cur = cur.boolean_checked(&block, BooleanOp::Cut).ok()?.solid;
    }
    cur.is_valid().then_some(cur)
}

/// The inner edges of the hollow and the outer edges of a shell rounded: a face is a face of the cavity when the point just beyond it (outside the material) lies inside
/// the body the shell started from; an edge between two faces of the cavity is an inner edge, an edge between two other faces an outer one.
fn round_shell(
    solid: &Solid,
    base: &Solid,
    inner: f64,
    outer: f64,
    wall: f64,
    fit: bool,
    side: ShellSide,
) -> (Solid, Vec<String>) {
    let mut notes = Vec::new();
    if inner <= 1e-9 && outer <= 1e-9 {
        return (solid.clone(), notes);
    }
    // How many of the six points a little way round a point lie inside the body the shell started from: 6 inside it (the cavity of a wall that grew inwards), none outside it
    // (the outer skin of a wall that grew outwards), else on its surface (the outer skin of a wall that grew inwards, the cavity of a wall that grew outwards).
    let around = |p: DVec3| {
        [
            DVec3::X,
            DVec3::NEG_X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::Z,
            DVec3::NEG_Z,
        ]
        .iter()
        .filter(|d| base.contains_point(p + **d * 0.05).unwrap_or(false))
        .count()
    };
    let in_cavity = |p: DVec3| {
        let n = around(p);
        match side {
            ShellSide::Outwards => (1..=5).contains(&n),
            _ => n == 6,
        }
    };
    let deep_edge = |e: rolidium_kernel::EdgeId| {
        solid
            .edge_info(e)
            .is_ok_and(|i| in_cavity(i.start) && in_cavity(i.end))
    };
    // a face of the cavity has an edge that lies in it
    let mut cavity: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for f in solid.faces() {
        if solid
            .face_edges(f)
            .is_ok_and(|es| es.iter().any(|e| deep_edge(*e)))
        {
            cavity.insert(f.0);
        }
    }
    let mut count: std::collections::HashMap<u32, (u32, u32)> = std::collections::HashMap::new();
    for f in solid.faces() {
        if let Ok(edges) = solid.face_edges(f) {
            for e in edges {
                let c = count.entry(e.0).or_default();
                if cavity.contains(&f.0) {
                    c.0 += 1;
                } else {
                    c.1 += 1;
                }
            }
        }
    }
    let mut cur = solid.clone();
    if inner > 1e-9 {
        let es: Vec<rolidium_kernel::EdgeId> = count
            .iter()
            .filter(|(_, c)| c.0 == 2)
            .map(|(e, _)| rolidium_kernel::EdgeId(*e))
            .collect();
        if !es.is_empty() {
            round_group(&mut cur, &es, inner, fit, "inner", &mut notes);
        }
    }
    // A radius that is (nearly) the thickness of the wall takes the whole rim of the wall away in one place: Open CASCADE faults on that (found by a stress test), so it is
    // not tried; the largest radius that is tried is a little less than the wall.
    let outer = if outer > 1e-9 && (outer - wall).abs() <= 0.03 * wall {
        notes.push(format!(
            "The outer edges were not rounded: a radius equal to the wall ({wall:.2} mm) cannot be made; use at most {:.2} mm",
            wall * 0.9
        ));
        0.0
    } else {
        outer
    };
    if outer > 1e-9 {
        // the edges of the solid as it is now (the numbers have changed): found again by their place
        let mids: Vec<DVec3> = count
            .iter()
            .filter(|(_, c)| c.0 == 0 && c.1 == 2)
            .filter_map(|(e, _)| solid.edge_info(rolidium_kernel::EdgeId(*e)).ok())
            .filter(|i| i.kind == rolidium_kernel::EdgeKind::Line)
            .map(|i| (i.start + i.end) * 0.5)
            .collect();
        let es: Vec<rolidium_kernel::EdgeId> = cur
            .edges()
            .filter(|e| {
                cur.edge_info(*e).is_ok_and(|i| {
                    i.kind == rolidium_kernel::EdgeKind::Line
                        && mids.iter().any(|m| m.distance((i.start + i.end) * 0.5) < 1e-4)
                })
            })
            .collect();
        if !es.is_empty() {
            round_group(&mut cur, &es, outer, fit, "outer", &mut notes);
        }
    }
    (cur, notes)
}

/// A hole or a pin of the body taken out so that the shell does not have to follow it (it is put back afterwards).
struct Detail {
    tool: Solid,
    is_hole: bool,
    /// A plain round hole (nothing but the cylinder): the wall round it is a pipe.
    round_hole: Option<rolidium_kernel::CylinderInfo>,
}

/// The holes and pins of `solid` (round faces that are features) taken out one by one: the plain body and the tools that make them again.
fn without_details(solid: &Solid) -> (Solid, Vec<Detail>) {
    let mut cur = solid.clone();
    let mut tools = Vec::new();
    let mut skip: Vec<FaceAnchor> = Vec::new();
    for _ in 0..400 {
        let mut found = None;
        for f in cur.faces() {
            let Ok(i) = cur.face_info(f) else { continue };
            if !matches!(i.kind, FaceKind::Cylinder | FaceKind::Cone) {
                continue;
            }
            let a = FaceAnchor::of(&cur, f);
            if a.as_ref().is_ok_and(|a| skip.contains(a)) {
                continue;
            }
            if let Ok(t) = cur.feature_tool(f) {
                // a plain round hole: the cylinder and its two ends
                let round = cur
                    .cylinder_info(f)
                    .ok()
                    .flatten()
                    .filter(|c| c.is_hole && t.solid.face_count() == 3);
                if let Ok(r) = cur.remove_feature(f) {
                    found = Some((a, t, r.solid, round));
                    break;
                }
            }
            if let Ok(a) = a {
                skip.push(a);
            }
        }
        let Some((_, t, next, round)) = found else { break };
        tools.push(Detail {
            tool: t.solid,
            is_hole: t.is_hole,
            round_hole: round,
        });
        cur = next;
    }
    (cur, tools)
}

/// The largest value below `failing` (which is known not to work) for which `works` says yes, by halving; 0 when none does.
fn largest_below(failing: f64, steps: usize, mut works: impl FnMut(f64) -> bool) -> f64 {
    let (mut lo, mut hi) = (0.0f64, failing);
    let stage = "Looking for the largest wall that fits";
    for n in 0..steps {
        // a cancel ends the search; the caller asks for it before it believes the answer (R3-6b)
        if rolidium_kernel::cancel_requested() {
            break;
        }
        crate::progress::set_try(stage, n + 1, steps);
        let mid = (lo + hi) / 2.0;
        if works(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The shell with the small features dealt with: when it cannot be made as the body is, the text of the links `texts` and the holes and pins are taken
/// off, the shell is made of the plain body, and they are put back (a text that sticks out or is engraved into a wall is thinner than the wall, so no
/// offset can follow it). Returns the solid, the remarks. When it cannot be made, the error says whether the wall leaves no cavity (and the largest wall that
/// does) or the details are in the way (and the largest wall that works).
pub fn shell_with_details(
    base: &Solid,
    p: &ShellParams,
    plain: Option<&Solid>,
    texts: &[TextParams],
) -> Result<(Solid, Vec<String>), DocError> {
    match shell_with_details_once(base, p, plain, texts) {
        Ok(r) => Ok(r),
        Err(e) => {
            if matches!(e, DocError::Kernel(KernelError::Cancelled)) || p.thickness <= 0.2 {
                return Err(e);
            }
            // the search for the largest wall may take this long, all tries together; what they do not finish says nothing about the wall, and the first error is the answer then
            const SEARCH: std::time::Duration = std::time::Duration::from_secs(60);
            if e.to_string() == rolidium_kernel::SHELL_NEVER_ENDS {
                return Err(e);
            }
            let first = e.to_string();
            let start_of_search = std::time::Instant::now();
            let found =
                rolidium_kernel::remote::with_limit(SEARCH, || why_no_shell(base, p, plain, texts, e));
            crate::progress::clear();
            if start_of_search.elapsed() >= SEARCH && !rolidium_kernel::cancel_requested() {
                return Err(bad(&first));
            }
            Err(found)
        }
    }
}

/// Why the shell cannot be made, with the largest wall that works.
fn why_no_shell(
    base: &Solid,
    p: &ShellParams,
    plain: Option<&Solid>,
    texts: &[TextParams],
    e: DocError,
) -> DocError {
    // Is it the cavity that is gone? The plain body (no holes, no pins, no text) made hollow with the same wall: when that does not work, the wall is thicker than
    // the body allows. The holes of the body may leave no cavity too (the walls round them meet). The largest wall that does leave a cavity is told.
    let start = plain.cloned().unwrap_or_else(|| base.clone());
    let (stripped, _) = without_details(&start);
    let plain_works = |t: f64| {
        let mut q = p.clone();
        q.thickness = t;
        q.heavier.clear();
        q.inner_round = 0.0;
        q.outer_round = 0.0;
        shell(&stripped, &q).is_ok()
    };
    let plain_fails = !plain_works(p.thickness);
    let cap = if plain_fails {
        largest_below(p.thickness, 12, plain_works)
    } else {
        p.thickness
    };
    if rolidium_kernel::cancel_requested() {
        return KernelError::Cancelled.into();
    }
    let works = |t: f64| {
        let mut q = p.clone();
        q.thickness = t;
        shell_with_details_once(base, &q, plain, texts).is_ok()
    };
    // A cavity of a wall `t` needs a ball of the radius `t` inside the body, and that needs two walls apart by 2 t in every direction in which the body is closed: the body
    // is certainly hollow no more when it is not that wide (the directions of the openings do not count).
    let gone_for_sure = {
        let t = if p.side == ShellSide::Centre {
            p.thickness / 2.0
        } else {
            p.thickness
        };
        let opened: Vec<usize> = p
            .open
            .iter()
            .filter_map(|a| {
                let n = a.normal.normalize_or_zero();
                (0..3).find(|k| n[*k].abs() > 0.999)
            })
            .collect();
        match stripped.bounding_box() {
            Ok((lo, hi)) if p.side != ShellSide::Outwards && opened.len() == p.open.len() => {
                let ext = hi - lo;
                (0..3)
                    .filter(|k| !opened.contains(k))
                    .map(|k| ext[k])
                    .fold(f64::MAX, f64::min)
                    <= 2.0 * t * 1.001
            }
            _ => false,
        }
    };
    if (plain_fails && gone_for_sure) || e.to_string().contains("leaves no cavity") {
        let lo = largest_below(cap, if plain_fails { 6 } else { 7 }, works);
        let lo = if plain_fails { lo.max(0.0) } else { lo };
        crate::progress::clear();
        if rolidium_kernel::cancel_requested() {
            return KernelError::Cancelled.into();
        }
        return KernelError::Invalid(if lo >= 0.1 {
                    format!(
                        "A wall of {:.2} mm leaves no cavity in this body: the largest wall that does is about {:.1} mm",
                        p.thickness,
                        (lo * 10.0).floor() / 10.0
                    )
                } else {
                    format!("A wall of {:.2} mm leaves no cavity in this body", p.thickness)
                })
                .into();
    }
    // the cavity is there, but the details of the body are in the way: the largest wall that works with them
    let lo = largest_below(p.thickness, 5, works);
    crate::progress::clear();
    if rolidium_kernel::cancel_requested() {
        return KernelError::Cancelled.into();
    }
    if lo >= 0.1 {
        let largest = (lo * 10.0).floor() / 10.0;
        KernelError::Invalid(format!(
                    "A wall of {:.2} mm cannot be made round the details of this body: the largest wall that works is about {largest:.1} mm",
                    p.thickness
                ))
                .into()
    } else {
        e
    }
}

/// A round hole made again in a hollow body whose wall is `t` thick: the pipe of the wall round it (inwards: the hole made wider by the wall, fused to the hollow body; outwards:
/// the wall inside the hole, a pipe that narrows it, with the hole through the skin narrower by the wall), cut to the plain body `start`.
fn hole_wall(
    s: Solid,
    start: &Solid,
    c: &rolidium_kernel::CylinderInfo,
    t: f64,
    inwards: bool,
) -> Result<Solid, DocError> {
    let axis = c.axis.normalize();
    let from = c.base - axis * (t + 1.0);
    let height = c.height + 2.0 * t + 2.0;
    if inwards {
        let pipe = Solid::cylinder(c.radius + t, height, from, axis)?;
        let w = s.boolean_checked(&pipe, BooleanOp::Fuse)?.solid;
        // what sticks out of the body is cut off
        return Ok(w.boolean_checked(start, BooleanOp::Common)?.solid);
    }
    // outwards: the skin is cut through by the hole made narrower by the wall (nothing when the wall fills the hole), and the wall inside the body is the pipe between that
    // and the hole
    let mut w = s;
    let narrow = c.radius - t;
    let mut wall = Solid::cylinder(c.radius, height, from, axis)?;
    if narrow > 1e-6 {
        let bore = Solid::cylinder(narrow, height, from, axis)?;
        w = w.boolean_checked(&bore, BooleanOp::Cut)?.solid;
        wall = wall.boolean_checked(&bore, BooleanOp::Cut)?.solid;
    }
    let inside = wall.boolean_checked(start, BooleanOp::Common)?.solid;
    Ok(w.boolean_checked(&inside, BooleanOp::Fuse)?.solid)
}

fn shell_with_details_once(
    base: &Solid,
    p: &ShellParams,
    plain: Option<&Solid>,
    texts: &[TextParams],
) -> Result<(Solid, Vec<String>), DocError> {
    match shell(base, p) {
        Ok(r) => Ok(r),
        // (the other ways would wait as long again)
        Err(e) if e.to_string() == rolidium_kernel::SHELL_NEVER_ENDS => Err(e),
        Err(first) => {
            if let Some(r) = shell_over_small_rounds(base, p) {
                return Ok(r);
            }
            // half of the wall each way: the two hollow bodies made one
            if p.side == ShellSide::Centre {
                let mut inner = p.clone();
                inner.thickness = p.thickness / 2.0;
                inner.side = ShellSide::Inwards;
                let mut outer = inner.clone();
                outer.side = ShellSide::Outwards;
                let (a, mut notes) = shell_with_details_once(base, &inner, plain, texts)?;
                let (b, mut more) = shell_with_details_once(base, &outer, plain, texts)?;
                notes.append(&mut more);
                let r = a.boolean_checked(&b, BooleanOp::Fuse)?;
                return Ok((r.solid.unify()?.solid, notes));
            }
            // the text: start again from the body before it (the first link of text)
            let mut notes = Vec::new();
            let mut start = plain.cloned().unwrap_or_else(|| base.clone());
            let (stripped, tools) = without_details(&start);
            let had_details = !tools.is_empty();
            if had_details {
                start = stripped;
            }
            if texts.is_empty() && !had_details {
                return Err(first);
            }
            let (mut s, mut n) = shell(&start, p).map_err(|e| {
                // the first message is the better one when nothing was taken off
                if plain.is_none() && !had_details {
                    first
                } else {
                    e
                }
            })?;
            notes.append(&mut n);
            // The walls round the holes: pipes (the hole made bigger by the wall) are added to the hollow body, cut to the body, and where pipes of neighbouring holes meet they
            // are one wall; for a wall that grows outwards the wall inside the hole. When it does not work the holes are only cut through the walls, as before.
            let inwards = p.side == ShellSide::Inwards;
            let holes: Vec<rolidium_kernel::CylinderInfo> =
                tools.iter().filter_map(|d| d.round_hole).collect();
            let mut walled = false;
            if !holes.is_empty() {
                let with_walls = (|| -> Result<Solid, DocError> {
                    let mut w = s.clone();
                    for c in &holes {
                        w = hole_wall(w, &start, c, p.thickness, inwards)?;
                    }
                    Ok(w)
                })();
                match with_walls {
                    Ok(w) => {
                        s = w;
                        walled = true;
                        // what is done as it should be is for the log, not for the person
                        rolidium_kernel::journal::note("shell", || {
                            format!(
                                "the walls round {} holes are pipes; where the pipes of neighbouring holes meet they are one wall",
                                holes.len()
                            )
                        });
                    }
                    Err(_) => notes.push(
                        "The pipes round the holes could not be made, so the holes only go through the walls"
                            .to_string(),
                    ),
                }
            }
            for d in &tools {
                // (the round hole of a wall that grows outwards has its wall already: cutting the hole would take that away)
                if walled && !inwards && d.round_hole.is_some() {
                    continue;
                }
                s = s
                    .boolean_checked(
                        &d.tool,
                        if d.is_hole {
                            BooleanOp::Cut
                        } else {
                            BooleanOp::Fuse
                        },
                    )?
                    .solid;
            }
            if had_details {
                rolidium_kernel::journal::note("shell", || {
                    format!(
                        "{} hole(s) or pin(s) were taken off for the shell and put back",
                        tools.len()
                    )
                });
            }
            for t in texts {
                s = apply_text(&s, t)?;
            }
            if !texts.is_empty() {
                rolidium_kernel::journal::note("shell", || {
                    "the text was taken off for the shell and put back".to_string()
                });
            }
            // the walls round the holes and the walls of the body met everywhere: nothing is hollow, the body is as it was
            if p.side == ShellSide::Inwards && texts.is_empty() {
                if let (Ok(v0), Ok(v1)) = (base.volume(), s.volume()) {
                    if v1 >= v0 * (1.0 - 1e-6) {
                        return Err(bad("the wall leaves no cavity"));
                    }
                }
            }
            // (the walls round small holes may be missing, and that is said; a body that lost its walls is no shell)
            let open: Vec<FaceId> = p.open.iter().filter_map(|a| a.find(base)).collect();
            if p.heavier.is_empty() && !wall_stands(base, p, &open, &s, 6)? {
                return Err(bad(
                    "the shell cannot be made (the wall is not where it should be)",
                ));
            }
            Ok((s, notes))
        }
    }
}

// ---------------------------------------------------------------- the text

#[derive(Debug, Clone, PartialEq)]
pub struct TextParams {
    /// The body the text is raised from or engraved into.
    pub target: BodyId,
    pub text: String,
    /// The font family (`rolidium_text::FAMILIES`).
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    /// The height of the capital letters, mm.
    pub height: f64,
    pub align: TextAlign,
    /// Degrees, about the point where the text stands.
    pub rotation: f64,
    /// mm added after each letter.
    pub spacing: f64,
    /// How far the letters stand out of the face, or go into it, mm.
    pub depth: f64,
    /// Engraved into the body (otherwise raised from it).
    pub engrave: bool,
    /// The plane of the face the text lies on: a point (where the text starts, or its middle or end for the other alignments), the outward normal and the
    /// direction of the writing.
    pub origin: DVec3,
    pub normal: DVec3,
    pub x_dir: DVec3,
}

impl TextParams {
    pub fn style(&self) -> rolidium_text::Style {
        rolidium_text::Style {
            family: self.font.clone(),
            bold: self.bold,
            italic: self.italic,
            height: self.height,
            align: self.align,
            spacing: self.spacing,
            line_spacing: 1.6,
            rotation: self.rotation,
        }
    }
}

/// How far a tool reaches out of the face so that the cut or the fuse does not leave a skin.
const OVER: f64 = 0.05;

/// The solid of the letters: prisms of the shapes of the text standing on the plane (going up from it for raised text, down into the body for engraved text).
pub fn text_tool(p: &TextParams) -> Result<Solid, DocError> {
    if !(p.depth.is_finite() && p.depth > 1e-6) {
        return Err(bad("The depth of the text must be a positive number"));
    }
    let n = p.normal.normalize_or_zero();
    let x = (p.x_dir - n * p.x_dir.dot(n)).normalize_or_zero();
    if n == DVec3::ZERO || x == DVec3::ZERO {
        return Err(bad("The plane of the text is not valid"));
    }
    let (shapes, _) = rolidium_text::text_shapes(&p.text, &p.style()).map_err(|e| bad(e.to_string()))?;
    let (start, dist) = if p.engrave {
        (p.origin + n * OVER, -(p.depth + OVER))
    } else {
        (p.origin - n * OVER, p.depth + OVER)
    };
    // the outlines are the curves of the font (exact Bezier curves), so a letter has a face for every piece of it, not for every short line
    let to_loop = |segs: &[rolidium_text::Seg]| -> Vec<ProfileSegment> {
        use rolidium_text::Run;
        let q = |p: glam::DVec2| [p.x, p.y];
        rolidium_text::merge_runs(segs)
            .into_iter()
            .map(|g| match g {
                Run::Line(a, b) => ProfileSegment::Line { a: q(a), b: q(b) },
                Run::Quad(a, c, b) => ProfileSegment::Quad {
                    a: q(a),
                    c: q(c),
                    b: q(b),
                },
                Run::Cubic(a, c1, c2, b) => ProfileSegment::Cubic {
                    a: q(a),
                    c1: q(c1),
                    c2: q(c2),
                    b: q(b),
                },
                Run::Spline2(p, k) => ProfileSegment::Spline2 {
                    poles: p.into_iter().map(q).collect(),
                    knots: k,
                },
            })
            .collect()
    };
    let mut solids: Vec<Solid> = Vec::new();
    for (k, s) in shapes.iter().enumerate() {
        crate::progress::set(
            "Making the letters",
            0.05 + 0.5 * k as f32 / shapes.len().max(1) as f32,
        );
        let mut loops = vec![to_loop(&s.outer_curves)];
        loops.extend(s.hole_curves.iter().map(|h| to_loop(h)));
        let prism = Solid::extrude_profile(&Profile { loops }, start, n, x, dist)?;
        solids.push(prism);
    }
    if solids.len() == 1 {
        return Ok(solids.remove(0));
    }
    // letters that touch (the parts of an accented letter that overlap) are fused first, so that the tool is a clean set of separate solids; only the pairs whose
    // boxes meet are looked at (the boxes are made once)
    let mut boxes: Vec<(DVec3, DVec3)> = Vec::with_capacity(solids.len());
    for s in &solids {
        boxes.push(s.bounding_box()?);
    }
    let meet = |a: &(DVec3, DVec3), b: &(DVec3, DVec3)| {
        let g = DVec3::splat(1e-6);
        (a.0 - g).cmple(b.1).all() && (b.0 - g).cmple(a.1).all()
    };
    let mut i = 0;
    while i < solids.len() {
        let mut merged = false;
        for j in (i + 1)..solids.len() {
            if meet(&boxes[i], &boxes[j])
                && solids[i]
                    .distance_to(&solids[j])
                    .map(|d| d < 1e-6)
                    .unwrap_or(false)
            {
                let f = solids[i].boolean_checked(&solids[j], BooleanOp::Fuse)?.solid;
                boxes[i] = f.bounding_box()?;
                solids[i] = f;
                solids.remove(j);
                boxes.remove(j);
                merged = true;
                break;
            }
        }
        if !merged {
            i += 1;
        }
    }
    let refs: Vec<&Solid> = solids.iter().collect();
    Ok(Solid::compound(&refs)?)
}

/// The text raised from `base` or engraved into it.
pub fn apply_text(base: &Solid, p: &TextParams) -> Result<Solid, DocError> {
    let tool = text_tool(p)?;
    crate::progress::set("Joining the letters to the body", 0.6);
    let op = if p.engrave {
        BooleanOp::Cut
    } else {
        BooleanOp::Fuse
    };
    // the faces of the letters are not coplanar with anything that could be merged: no unifying of faces (it took a tenth of the time for nothing)
    Ok(base.boolean_unify_opt(&tool, op, false)?.solid)
}

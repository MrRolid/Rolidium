// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Shapes that nearly lie on the round faces of the bodies (D178). A circle drawn by hand next to a round edge came out about 0.01 mm off its axis and its
//! radius some hundredths off (14.2609 for a face of 14.25): the faces of the body made from it then nearly touch the faces of the body beside it, and a
//! merge or a pull "up to" fails or loses volume. Here: the exact axes of the round faces of a body, the circles and arcs of a sketch moved onto them (the
//! centre on the axis, the radius to the radius of a face of the same axis), and the check that finds a shape or a face that is off by more than
//! [`SAME`] and less than [`NEAR`] before an operation is made with it.
use crate::{BodyId, State};
use glam::{DVec2, DVec3};
use rolidium_kernel::{FaceKind, Solid};
use rolidium_sketch::{Entity, EntityId, PlaneDef, Sketch};

/// Up to this distance (mm) a shape or a face is taken as meant to lie on the face of a body.
pub const NEAR: f64 = 0.05;
/// Below this distance (mm) a shape or a face lies on the face of the body (nothing to align).
pub const SAME: f64 = 1e-6;
/// A typed radius or diameter that is this close (mm) to the radius of a round edge of the same axis is taken as that radius.
pub const TYPED: f64 = 0.02;

/// The axis of a round face of a body: a point on it, its direction and the radius of the face (a cylinder; none for a cone, a sphere or a torus, whose circles
/// have other radii).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundAxis {
    pub point: DVec3,
    pub axis: DVec3,
    pub radius: Option<f64>,
}

/// The axes of the round faces of a solid (exact: from the surfaces of the kernel).
pub fn round_axes(solid: &Solid) -> Vec<RoundAxis> {
    let mut out = Vec::new();
    for f in solid.faces() {
        let Ok(i) = solid.face_info(f) else { continue };
        let radius = match i.kind {
            FaceKind::Cylinder => Some(i.radius),
            FaceKind::Cone | FaceKind::Torus => None,
            _ => continue,
        };
        if i.normal.length_squared() < 0.5 {
            continue;
        }
        out.push(RoundAxis {
            point: i.origin,
            axis: i.normal.normalize(),
            radius,
        });
    }
    out
}

/// A centre in the plane of a sketch where an axis square to it passes, with the radii of the cylinders of that axis (the same axis of several faces is one centre).
#[derive(Debug, Clone, PartialEq)]
pub struct Centre {
    pub at: DVec2,
    pub radii: Vec<f64>,
}

/// The centres that the axes square to `plane` give in it (an axis that is not square to the plane gives none).
pub fn centres_in_plane(axes: &[RoundAxis], plane: &PlaneDef) -> Vec<Centre> {
    let n = plane.normal.normalize();
    let mut out: Vec<Centre> = Vec::new();
    for a in axes {
        if a.axis.dot(n).abs() < 1.0 - 1e-9 {
            continue;
        }
        let at = plane.to_2d(a.point);
        let c = match out.iter_mut().find(|c| c.at.distance(at) < 1e-9) {
            Some(c) => c,
            None => {
                out.push(Centre {
                    at,
                    radii: Vec::new(),
                });
                out.last_mut().unwrap()
            }
        };
        if let Some(r) = a.radius {
            if !c.radii.iter().any(|x| (x - r).abs() < 1e-12) {
                c.radii.push(r);
            }
        }
    }
    out
}

/// The exact centre and radius for a circle (or arc) with `center` and `radius`: the nearest centre within `tol`, and the radius of a face of that axis within
/// `tol` (else the radius stays). None when no centre is that near.
pub fn snap_circle(center: DVec2, radius: f64, centres: &[Centre], tol: f64) -> Option<(DVec2, f64)> {
    // an axis with a face of (nearly) this radius first, the one least off in centre and radius; else the nearest axis (several axes can lie this close: a body
    // made from a shape drawn off the axis has its own axis there)
    let with_radius = centres
        .iter()
        .filter(|c| c.at.distance(center) < tol)
        .filter_map(|c| {
            c.radii
                .iter()
                .copied()
                .filter(|r| (r - radius).abs() < tol)
                .min_by(|a, b| (a - radius).abs().total_cmp(&(b - radius).abs()))
                .map(|r| (c.at, r))
        })
        .min_by(|a, b| {
            let off = |x: &(DVec2, f64)| x.0.distance(center).max((x.1 - radius).abs());
            off(a).total_cmp(&off(b))
        });
    if with_radius.is_some() {
        return with_radius;
    }
    let c = centres
        .iter()
        .filter(|c| c.at.distance(center) < tol)
        .min_by(|a, b| a.at.distance(center).total_cmp(&b.at.distance(center)))?;
    Some((c.at, radius))
}

/// The radius of a face whose axis passes exactly through `center` (within `SAME`) and that is within `tol` of `radius`.
pub fn edge_radius_at(center: DVec2, radius: f64, centres: &[Centre], tol: f64) -> Option<f64> {
    centres
        .iter()
        .filter(|c| c.at.distance(center) < SAME)
        .flat_map(|c| c.radii.iter().copied())
        .filter(|r| (r - radius).abs() < tol)
        .min_by(|a, b| (a - radius).abs().total_cmp(&(b - radius).abs()))
}

/// One shape moved onto a round face: how far its centre moved and how much its radius changed (mm), and the radius it has now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub entity: EntityId,
    pub moved: f64,
    pub resized: f64,
    pub radius: f64,
}

impl Change {
    /// The larger of the two differences.
    pub fn off(&self) -> f64 {
        self.moved.max(self.resized)
    }
}

/// The circles and arcs of the sketch (all, or the given ones) that lie within `tol` of a centre and a radius of `centres` and are off by more than [`SAME`].
pub fn changes(sketch: &Sketch, only: &[EntityId], centres: &[Centre], tol: f64) -> Vec<(Change, Entity)> {
    let mut out = Vec::new();
    for (id, e) in sketch.entities() {
        if !only.is_empty() && !only.contains(id) {
            continue;
        }
        let (center, radius) = match *e {
            Entity::Circle { center, radius } | Entity::Arc { center, radius, .. } => (center, radius),
            _ => continue,
        };
        let Some((c, r)) = snap_circle(center, radius, centres, tol) else {
            continue;
        };
        let (moved, resized) = (c.distance(center), (r - radius).abs());
        if moved.max(resized) <= SAME {
            continue;
        }
        let new = match *e {
            Entity::Circle { .. } => Entity::Circle { center: c, radius: r },
            Entity::Arc { start, sweep, .. } => {
                // the ends stay at the same angles seen from the new centre (they move by about as much as the centre and the radius)
                let at = |t: f64| center + DVec2::new(t.cos(), t.sin()) * radius;
                let ang = |p: DVec2| (p - c).y.atan2((p - c).x);
                let s = ang(at(start));
                let mut w = ang(at(start + sweep)) - s;
                // keep the direction and the size of the sweep
                while w - sweep > std::f64::consts::PI {
                    w -= std::f64::consts::TAU;
                }
                while sweep - w > std::f64::consts::PI {
                    w += std::f64::consts::TAU;
                }
                Entity::Arc {
                    center: c,
                    radius: r,
                    start: s,
                    sweep: w,
                }
            }
            _ => unreachable!(),
        };
        out.push((
            Change {
                entity: *id,
                moved,
                resized,
                radius: r,
            },
            new,
        ));
    }
    out
}

/// Moves the circles and arcs of the sketch (all, or the given ones) onto the round faces within `tol`; the lines and arcs whose ends met the ends of a moved
/// arc are made to meet them again (a line keeps its other end, an arc its other end and its middle), so the regions stay closed. Returns what changed.
pub fn align_sketch(sketch: &mut Sketch, only: &[EntityId], centres: &[Centre], tol: f64) -> Vec<Change> {
    let found = changes(sketch, only, centres, tol);
    let mut moved_ends: Vec<(DVec2, DVec2)> = Vec::new();
    for (ch, new) in &found {
        if let Some(old) = sketch.entity(ch.entity).cloned() {
            for (a, b) in old.end_points().into_iter().zip(new.end_points()) {
                moved_ends.push((a, b));
            }
        }
        let _ = sketch.replace(ch.entity, *new);
    }
    if !moved_ends.is_empty() {
        let changed: Vec<EntityId> = found.iter().map(|(c, _)| c.entity).collect();
        let others: Vec<(EntityId, Entity)> = sketch
            .entities()
            .iter()
            .filter(|(id, _)| !changed.contains(id))
            .cloned()
            .collect();
        let to = |p: DVec2| {
            moved_ends
                .iter()
                .find(|(a, _)| a.distance(p) < 1e-6)
                .map(|(_, b)| *b)
        };
        for (id, e) in others {
            let new = match e {
                Entity::Line { a, b } => match (to(a), to(b)) {
                    (None, None) => continue,
                    (na, nb) => Entity::Line {
                        a: na.unwrap_or(a),
                        b: nb.unwrap_or(b),
                    },
                },
                Entity::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let ends = e.end_points();
                    let (na, nb) = (to(ends[0]), to(ends[1]));
                    if na.is_none() && nb.is_none() {
                        continue;
                    }
                    let mid = center
                        + DVec2::new((start + sweep / 2.0).cos(), (start + sweep / 2.0).sin()) * radius;
                    match Entity::arc_through(na.unwrap_or(ends[0]), mid, nb.unwrap_or(ends[1])) {
                        Some(a) => a,
                        None => continue,
                    }
                }
                _ => continue,
            };
            let _ = sketch.replace(id, new);
        }
    }
    found.into_iter().map(|(c, _)| c).collect()
}

/// The centres of the round faces of the visible bodies near `plane` (all bodies when `bodies` is empty, else these).
pub fn centres_of_bodies(st: &State, bodies: &[BodyId], plane: &PlaneDef) -> Vec<Centre> {
    let axes: Vec<RoundAxis> = st
        .bodies
        .iter()
        .filter(|b| b.visible && (bodies.is_empty() || bodies.contains(&b.id)))
        .flat_map(|b| round_axes(&b.solid))
        .collect();
    centres_in_plane(&axes, plane)
}

/// A shape of a sketch, or a face of a body, that nearly lies on a face of another body.
#[derive(Debug, Clone, PartialEq)]
pub struct NearMiss {
    /// The first sentence of the message, whole for its translation ("The circle of radius 14.2609 nearly lies on a face of 'Tube'").
    pub what: String,
    /// The shape itself (the same shape near several bodies is counted once).
    pub shape: String,
    /// The body it nearly touches.
    pub body: String,
    pub body_id: BodyId,
    /// How far it is off (mm): the centre, the radius, the plane.
    pub moved: f64,
    pub resized: f64,
    pub shifted: f64,
}

impl NearMiss {
    /// The largest of the differences.
    pub fn off(&self) -> f64 {
        self.moved.max(self.resized).max(self.shifted)
    }

    /// The bodies of the misses, each once.
    pub fn bodies(misses: &[NearMiss]) -> Vec<BodyId> {
        let mut out: Vec<BodyId> = Vec::new();
        for m in misses {
            if !out.contains(&m.body_id) {
                out.push(m.body_id);
            }
        }
        out
    }

    /// "The circle of radius 14.2613 nearly lies on a face of 'Tube'; the centre is 0.0117 mm off its axis; the radius is 0.0113 mm off" (sentences joined by "; ",
    /// each translated by itself).
    pub fn text(&self) -> String {
        let mut parts = vec![self.what.clone()];
        if self.moved > SAME {
            parts.push(format!("the centre is {} mm off its axis", mm4(self.moved)));
        }
        if self.resized > SAME {
            parts.push(format!("the radius is {} mm off", mm4(self.resized)));
        }
        if self.shifted > SAME {
            parts.push(format!("the plane is {} mm off", mm4(self.shifted)));
        }
        parts.join("; ")
    }
}

/// The message of an operation refused because of shapes or faces that nearly lie on each other (sentences joined by "; "): the one that is least off first (the
/// same shape near the faces of several bodies counts once).
pub fn near_miss_text(misses: &[NearMiss]) -> String {
    let mut sorted: Vec<&NearMiss> = misses.iter().collect();
    sorted.sort_by(|a, b| a.off().total_cmp(&b.off()));
    let mut seen: Vec<&str> = Vec::new();
    for m in &sorted {
        if !seen.contains(&m.shape.as_str()) {
            seen.push(&m.shape);
        }
    }
    let mut t = sorted[0].text();
    if seen.len() > 1 {
        t.push_str(&format!("; and {} more", seen.len() - 1));
    }
    t.push_str(
        "; the operation was not made, because faces that nearly touch make the calculation unreliable",
    );
    t.push_str("; 'Align to the edge' moves the shapes onto the exact values and makes the operation");
    t
}

fn mm4(v: f64) -> String {
    let s = format!("{v:.4}");
    if s == "0.0000" {
        format!("{v:.6}")
    } else {
        s
    }
}

/// The shapes of a sketch (all, or the given ones) and its plane that nearly lie on the faces of the given bodies (more than [`SAME`] and less than [`NEAR`] off).
pub fn sketch_near_misses(st: &State, sketch: usize, only: &[EntityId], bodies: &[BodyId]) -> Vec<NearMiss> {
    let sd = &st.sketches[sketch];
    let plane = sd.plane;
    let n = plane.normal.normalize();
    let mut out = Vec::new();
    for b in st.bodies.iter().filter(|b| b.visible && bodies.contains(&b.id)) {
        let centres = centres_in_plane(&round_axes(&b.solid), &plane);
        // only a shape whose radius is (nearly) that of a round face makes faces that nearly touch; a circle round the same axis with another radius does not. A
        // circle exactly on the axis with a radius a little off is a fit (a screw in a hole, a clearance): the faces are round the same axis and do not cross, the
        // calculation is sound; the centre off the axis makes them cross along nearly tangent lines (the losses of volume of D177)
        for (ch, _) in changes(&sd.sketch, only, &centres, NEAR)
            .into_iter()
            .filter(|(ch, _)| {
                ch.moved > SAME
                    && centres
                        .iter()
                        .any(|c| c.radii.iter().any(|r| (r - ch.radius).abs() < 1e-12))
            })
        {
            let what = match sd.sketch.entity(ch.entity) {
                Some(Entity::Circle { radius, .. }) => format!(
                    "The circle of radius {} nearly lies on a face of '{}'",
                    mm4(*radius),
                    b.name
                ),
                Some(Entity::Arc { radius, .. }) => format!(
                    "The arc of radius {} nearly lies on a face of '{}'",
                    mm4(*radius),
                    b.name
                ),
                _ => continue,
            };
            out.push(NearMiss {
                what,
                shape: format!("{:?}", ch.entity),
                body: b.name.clone(),
                body_id: b.id,
                moved: ch.moved,
                resized: ch.resized,
                shifted: 0.0,
            });
        }
        // a flat face of the body parallel to the plane of the sketch and a little off it, where the shapes of the sketch lie over it
        if let Some(off) = plane_offset_to(&b.solid, &plane, n) {
            out.push(NearMiss {
                what: format!("The plane of the sketch nearly lies on a face of '{}'", b.name),
                shape: "plane".into(),
                body: b.name.clone(),
                body_id: b.id,
                moved: 0.0,
                resized: 0.0,
                shifted: off.abs(),
            });
        }
    }
    out
}

/// The signed distance along `n` from the plane to a flat face of the solid parallel to it that is more than [`SAME`] and less than [`NEAR`] away (the nearest).
fn plane_offset_to(solid: &Solid, plane: &PlaneDef, n: DVec3) -> Option<f64> {
    let mut best: Option<f64> = None;
    for f in solid.faces() {
        let Ok(i) = solid.face_info(f) else { continue };
        if i.kind != FaceKind::Plane || i.normal.normalize().dot(n).abs() < 1.0 - 1e-9 {
            continue;
        }
        let d = (i.origin - plane.origin).dot(n);
        if d.abs() > SAME && d.abs() < NEAR && best.is_none_or(|b| d.abs() < b.abs()) {
            best = Some(d);
        }
    }
    best
}

/// Aligns a sketch to the bodies (all visible ones when `bodies` is empty): its circles and arcs onto the round faces within [`NEAR`], and its plane onto a flat
/// face that is less than [`NEAR`] off. Returns the number of shapes changed and whether the plane moved.
pub fn align_sketch_in(st: &mut State, sketch: usize, only: &[EntityId], bodies: &[BodyId]) -> (usize, bool) {
    let plane = st.sketches[sketch].plane;
    let n = plane.normal.normalize();
    let mut shift: Option<f64> = None;
    for b in st
        .bodies
        .iter()
        .filter(|b| b.visible && (bodies.is_empty() || bodies.contains(&b.id)))
    {
        if let Some(d) = plane_offset_to(&b.solid, &plane, n) {
            if shift.is_none_or(|s| d.abs() < s.abs()) {
                shift = Some(d);
            }
        }
    }
    if let Some(d) = shift {
        st.sketches[sketch].plane.origin += n * d;
    }
    let plane = st.sketches[sketch].plane;
    let centres = centres_of_bodies(st, bodies, &plane);
    let changed = align_sketch(&mut st.sketches[sketch].sketch, only, &centres, NEAR);
    (changed.len(), shift.is_some())
}

/// Round faces and flat faces of `tool` that nearly lie on faces of `target` (parallel axes less than [`NEAR`] apart with radii less than [`NEAR`] apart; parallel
/// planes less than [`NEAR`] apart where their boxes overlap), each more than [`SAME`] off.
pub fn body_near_misses(tool: &Solid, tool_name: &str, target: &Solid, target_name: &str) -> Vec<NearMiss> {
    let mut out = Vec::new();
    if !tool.may_be_within(target, NEAR) {
        return out;
    }
    let ta = round_axes(target);
    let tt = round_axes(tool);
    for a in tt.iter().copied() {
        let Some(ra) = a.radius else { continue };
        // a face that lies exactly on a face of the other body is in contact as it should be (the other body may have another face of nearly the same
        // axis and radius of its own: that is no matter of this pair)
        if exact_partner(&a, ra, &ta) {
            continue;
        }
        for b in &ta {
            let Some(rb) = b.radius else { continue };
            if exact_partner(b, rb, &tt) {
                continue;
            }
            if a.axis.dot(b.axis).abs() < 1.0 - 1e-9 {
                continue;
            }
            let d = b.point - a.point;
            let moved = (d - a.axis * d.dot(a.axis)).length();
            let resized = (ra - rb).abs();
            // the axes a little apart (faces round the same axis with radii a little apart are a fit and calculate soundly: the screws of a machine in their
            // holes, 0.05 mm of clearance)
            if moved < NEAR && resized < NEAR && moved > SAME {
                out.push(NearMiss {
                    what: format!(
                        "The round face of radius {} of '{}' nearly lies on a face of '{}'",
                        mm4(ra),
                        tool_name,
                        target_name
                    ),
                    shape: format!("{}:{}", tool_name, mm4(ra)),
                    body: target_name.to_string(),
                    body_id: BodyId::default(),
                    moved,
                    resized,
                    shifted: 0.0,
                });
            }
        }
    }
    out.dedup();
    out
}

/// Whether a round face (axis `a`, radius `ra`) lies exactly on one of the round faces `others` (the same axis and radius within [`SAME`]).
fn exact_partner(a: &RoundAxis, ra: f64, others: &[RoundAxis]) -> bool {
    others.iter().any(|b| {
        let d = b.point - a.point;
        b.radius.is_some_and(|rb| (rb - ra).abs() <= SAME)
            && a.axis.dot(b.axis).abs() > 1.0 - 1e-9
            && (d - a.axis * d.dot(a.axis)).length() <= SAME
    })
}

/// Moves `tool` onto `target` where their round faces nearly lie on each other: by the offset of the axes (square to them), and the radius of each such face of the
/// tool to the radius of the face of the target. None when nothing is near.
pub fn align_body(tool: &Solid, target: &Solid) -> Result<Option<Solid>, rolidium_kernel::KernelError> {
    let ta = round_axes(target);
    let tt = round_axes(tool);
    let mut shift: Option<DVec3> = None;
    for a in tt.iter().copied() {
        let Some(ra) = a.radius else { continue };
        if exact_partner(&a, ra, &ta) {
            continue;
        }
        for b in &ta {
            let Some(rb) = b.radius else { continue };
            if exact_partner(b, rb, &tt) {
                continue;
            }
            if a.axis.dot(b.axis).abs() < 1.0 - 1e-9 {
                continue;
            }
            let d = b.point - a.point;
            let perp = d - a.axis * d.dot(a.axis);
            if perp.length() < NEAR && (ra - rb).abs() < NEAR && (perp.length().max((ra - rb).abs()) > SAME) {
                shift = Some(perp);
                break;
            }
        }
        if shift.is_some() {
            break;
        }
    }
    let Some(shift) = shift else { return Ok(None) };
    let mut s = if shift.length() > SAME {
        tool.moved(shift, DVec3::ZERO, DVec3::Z, 0.0)?.solid
    } else {
        tool.clone()
    };
    // the radii, face by face (the numbers of the faces stay when a radius changes)
    for f in s.clone().faces() {
        let Ok(i) = s.face_info(f) else { continue };
        if i.kind != FaceKind::Cylinder {
            continue;
        }
        let ax = i.normal.normalize();
        if let Some(rb) = ta
            .iter()
            .filter(|b| b.axis.dot(ax).abs() > 1.0 - 1e-9)
            .filter(|b| {
                let d = b.point - i.origin;
                (d - ax * d.dot(ax)).length() < SAME * 10.0
            })
            .filter_map(|b| b.radius)
            .find(|rb| (rb - i.radius).abs() < NEAR && (rb - i.radius).abs() > SAME)
        {
            s = s.set_cylinder_diameter(f, 2.0 * rb)?.solid;
        }
    }
    Ok(Some(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_next_to_the_axis_moves_onto_it_and_takes_its_radius() {
        let centres = vec![Centre {
            at: DVec2::new(1.0, 2.0),
            radii: vec![14.25, 9.0],
        }];
        let (c, r) = snap_circle(DVec2::new(1.0117, 2.001), 14.2609, &centres, NEAR).unwrap();
        assert_eq!(c, DVec2::new(1.0, 2.0));
        assert_eq!(r, 14.25);
        // a radius far from any face keeps its size, the centre still moves
        let (_, r) = snap_circle(DVec2::new(1.01, 2.0), 12.0, &centres, NEAR).unwrap();
        assert_eq!(r, 12.0);
        // too far
        assert!(snap_circle(DVec2::new(1.06, 2.0), 14.25, &centres, NEAR).is_none());
        assert_eq!(
            edge_radius_at(DVec2::new(1.0, 2.0), 14.26, &centres, TYPED),
            Some(14.25)
        );
        assert_eq!(edge_radius_at(DVec2::new(1.0, 2.0), 14.28, &centres, TYPED), None);
    }

    #[test]
    fn an_arc_moved_onto_the_axis_keeps_its_neighbours_joined() {
        let mut sk = Sketch::new();
        let arc = Entity::arc_through(
            DVec2::new(14.2709, 0.001),
            DVec2::new(0.0117, 14.2619),
            DVec2::new(-14.2501, 0.001),
        )
        .unwrap();
        let ends = arc.end_points();
        let a = sk.add(arc).unwrap();
        sk.add(Entity::Line {
            a: ends[1],
            b: ends[0],
        })
        .unwrap();
        assert_eq!(sk.regions().len(), 1);
        let centres = vec![Centre {
            at: DVec2::ZERO,
            radii: vec![14.25],
        }];
        let ch = align_sketch(&mut sk, &[], &centres, NEAR);
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0].entity, a);
        match sk.entity(a).unwrap() {
            Entity::Arc { center, radius, .. } => {
                assert_eq!(*center, DVec2::ZERO);
                assert_eq!(*radius, 14.25);
            }
            e => panic!("{e:?}"),
        }
        assert_eq!(sk.regions().len(), 1, "the region stays closed");
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#![forbid(unsafe_code)]
//! 2D sketch: entities (line, rectangle, circle) and detection of the closed regions they form.
//!
//! Regions are found from the planar arrangement of all curves: every curve is split at its
//! intersections with every other curve, bridges and dangling chains are dropped, the faces of the
//! remaining graph are walked, and components lying inside other faces become holes of those faces.
//! Overlapping, nested and touching shapes therefore all give the regions one expects.

pub mod edgedims;
pub mod join;
pub mod multi;
mod plane;
mod regions;
pub mod trim;

pub use plane::PlaneDef;
pub use regions::Region;
pub use rolidium_path2d::{offset::offset_chain, Contour, DVec2, Segment};

pub type EntityId = u32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entity {
    Line {
        a: DVec2,
        b: DVec2,
    },
    /// Axis-aligned rectangle (in sketch coordinates) given by two opposite corners.
    Rect {
        a: DVec2,
        b: DVec2,
    },
    Circle {
        center: DVec2,
        radius: f64,
    },
    /// An auxiliary axis (drawn dash-dotted): the straight line through `a` and `b`. It makes no regions, is no part of a profile or a
    /// path, and serves as the axis of a mirror, a circular pattern or a revolve. The two points only give the line a direction and a
    /// drawn length.
    Axis {
        a: DVec2,
        b: DVec2,
    },
    /// Circular arc: from angle `start` (radians) by `sweep` (positive counter-clockwise).
    Arc {
        center: DVec2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    Endpoint,
    Midpoint,
    Center,
    /// The exact centre of a round edge of a body (on its axis, also projected from another height, D178).
    EdgeCentre,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SketchError {
    #[error("The shape has no size (zero length, width, height or radius)")]
    Degenerate,
    #[error("The shape contains invalid numbers")]
    NotFinite,
    #[error("No such shape in the sketch")]
    NoSuchEntity,
}

pub const MIN_SIZE: f64 = 1e-6;

impl Entity {
    pub fn validate(&self) -> Result<(), SketchError> {
        let finite = match *self {
            Entity::Line { a, b } | Entity::Rect { a, b } | Entity::Axis { a, b } => {
                a.is_finite() && b.is_finite()
            }
            Entity::Circle { center, radius } => center.is_finite() && radius.is_finite(),
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => center.is_finite() && radius.is_finite() && start.is_finite() && sweep.is_finite(),
        };
        if !finite {
            return Err(SketchError::NotFinite);
        }
        let ok = match *self {
            Entity::Line { a, b } | Entity::Axis { a, b } => a.distance(b) > MIN_SIZE,
            Entity::Rect { a, b } => (a.x - b.x).abs() > MIN_SIZE && (a.y - b.y).abs() > MIN_SIZE,
            Entity::Circle { radius, .. } => radius > MIN_SIZE,
            Entity::Arc { radius, sweep, .. } => {
                radius > MIN_SIZE && sweep.abs() > 1e-6 && sweep.abs() <= std::f64::consts::TAU + 1e-9
            }
        };
        if ok {
            Ok(())
        } else {
            Err(SketchError::Degenerate)
        }
    }

    /// An auxiliary axis (no region, no profile, no path).
    /// The two ends of a line, an axis or an arc (none for a circle and a rectangle: they are closed).
    pub fn end_points(&self) -> Vec<DVec2> {
        match *self {
            Entity::Line { a, b } | Entity::Axis { a, b } => vec![a, b],
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let at = |t: f64| center + DVec2::new(t.cos(), t.sin()) * radius;
                vec![at(start), at(start + sweep)]
            }
            Entity::Circle { .. } | Entity::Rect { .. } => Vec::new(),
        }
    }

    /// The same curve within `tol` (a line or an arc in either direction).
    pub fn same_as(&self, other: &Entity, tol: f64) -> bool {
        let near = |a: DVec2, b: DVec2| a.distance(b) <= tol;
        match (*self, *other) {
            (Entity::Line { a, b }, Entity::Line { a: c, b: d }) => {
                (near(a, c) && near(b, d)) || (near(a, d) && near(b, c))
            }
            (Entity::Circle { center, radius }, Entity::Circle { center: c, radius: r }) => {
                near(center, c) && (radius - r).abs() <= tol
            }
            (Entity::Rect { a, b }, Entity::Rect { a: c, b: d }) => {
                near(a.min(b), c.min(d)) && near(a.max(b), c.max(d))
            }
            (
                Entity::Arc { center, radius, .. },
                Entity::Arc {
                    center: c, radius: r, ..
                },
            ) => {
                let (e1, e2) = (self.end_points(), other.end_points());
                near(center, c)
                    && (radius - r).abs() <= tol
                    && ((near(e1[0], e2[0]) && near(e1[1], e2[1]))
                        || (near(e1[0], e2[1]) && near(e1[1], e2[0])))
            }
            _ => false,
        }
    }

    /// The entity carried from the plane `from` to the plane `to` (the same points in space; the two planes lie in one plane, with either normal). A turned
    /// rectangle becomes its four sides; a frame seen from the other side mirrors the arcs (D171).
    pub fn between_planes(&self, from: &PlaneDef, to: &PlaneDef) -> Vec<Entity> {
        let map = |p: DVec2| to.to_2d(from.to_3d(p));
        let o = map(DVec2::ZERO);
        let ex = map(DVec2::X) - o;
        let ey = map(DVec2::Y) - o;
        let mirrored = ex.perp_dot(ey) < 0.0;
        let theta = ex.y.atan2(ex.x);
        match *self {
            Entity::Line { a, b } => vec![Entity::Line { a: map(a), b: map(b) }],
            Entity::Axis { a, b } => vec![Entity::Axis { a: map(a), b: map(b) }],
            Entity::Circle { center, radius } => vec![Entity::Circle {
                center: map(center),
                radius,
            }],
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                // a mirror sends the angle t to theta - t: the arc from start over sweep runs back, so it starts where it ended
                let start = if mirrored {
                    theta - start - sweep
                } else {
                    start + theta
                };
                vec![Entity::Arc {
                    center: map(center),
                    radius,
                    start,
                    sweep,
                }]
            }
            Entity::Rect { a, b } => {
                let c = Entity::rect_corners(a, b).map(map);
                let square = |v: DVec2| {
                    v.x.abs() < 1e-9 * v.length().max(1.0) || v.y.abs() < 1e-9 * v.length().max(1.0)
                };
                if square(c[1] - c[0]) && square(c[2] - c[1]) {
                    vec![Entity::Rect {
                        a: c[0].min(c[2]),
                        b: c[0].max(c[2]),
                    }]
                } else {
                    (0..4)
                        .map(|i| Entity::Line {
                            a: c[i],
                            b: c[(i + 1) % 4],
                        })
                        .collect()
                }
            }
        }
    }

    pub fn is_axis(&self) -> bool {
        matches!(self, Entity::Axis { .. })
    }

    /// The line through the two ends of a line or an axis: a point and the unit direction.
    pub fn axis_line(&self) -> Option<(DVec2, DVec2)> {
        match *self {
            Entity::Line { a, b } | Entity::Axis { a, b } if a.distance(b) > MIN_SIZE => {
                Some((a, (b - a).normalize()))
            }
            _ => None,
        }
    }

    /// The same line as an auxiliary axis (a line becomes an axis; anything else is not changed).
    pub fn as_axis(&self) -> Entity {
        match *self {
            Entity::Line { a, b } => Entity::Axis { a, b },
            e => e,
        }
    }

    /// The same axis as an ordinary line.
    pub fn as_line(&self) -> Entity {
        match *self {
            Entity::Axis { a, b } => Entity::Line { a, b },
            e => e,
        }
    }

    /// Corner points of a rectangle in drawing order.
    pub fn rect_corners(a: DVec2, b: DVec2) -> [DVec2; 4] {
        [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)]
    }

    /// Points other tools can snap to.
    pub fn snap_points(&self) -> Vec<(DVec2, SnapKind)> {
        match *self {
            Entity::Line { a, b } | Entity::Axis { a, b } => vec![
                (a, SnapKind::Endpoint),
                (b, SnapKind::Endpoint),
                ((a + b) * 0.5, SnapKind::Midpoint),
            ],
            Entity::Rect { a, b } => {
                let c = Self::rect_corners(a, b);
                let mut v: Vec<_> = c.iter().map(|p| (*p, SnapKind::Endpoint)).collect();
                v.extend((0..4).map(|i| ((c[i] + c[(i + 1) % 4]) * 0.5, SnapKind::Midpoint)));
                v
            }
            Entity::Circle { center, .. } => vec![(center, SnapKind::Center)],
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let seg = Segment::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                };
                vec![
                    (seg.start_point(), SnapKind::Endpoint),
                    (seg.end_point(), SnapKind::Endpoint),
                    (seg.mid_point(), SnapKind::Midpoint),
                    (center, SnapKind::Center),
                ]
            }
        }
    }

    /// Drawable outline as polylines (arcs of circles are sampled finely).
    pub fn polylines(&self) -> Vec<Vec<DVec2>> {
        match *self {
            Entity::Line { a, b } | Entity::Axis { a, b } => vec![vec![a, b]],
            Entity::Rect { a, b } => {
                let c = Self::rect_corners(a, b);
                vec![vec![c[0], c[1], c[2], c[3], c[0]]]
            }
            Entity::Circle { center, radius } => {
                let mut p = Segment::Arc {
                    center,
                    radius,
                    start: 0.0,
                    sweep: std::f64::consts::TAU,
                }
                .polyline(0.05);
                if let Some(f) = p.first().copied() {
                    *p.last_mut().unwrap() = f;
                }
                vec![p]
            }
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                vec![Segment::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                }
                .polyline(0.05)]
            }
        }
    }

    /// The arc from `a` through `mid` to `b` (`None` if the three points are in a line).
    pub fn arc_through(a: DVec2, mid: DVec2, b: DVec2) -> Option<Entity> {
        let d = 2.0 * (a.x * (mid.y - b.y) + mid.x * (b.y - a.y) + b.x * (a.y - mid.y));
        if d.abs() < 1e-12 {
            return None;
        }
        let (a2, m2, b2) = (a.length_squared(), mid.length_squared(), b.length_squared());
        let center = DVec2::new(
            (a2 * (mid.y - b.y) + m2 * (b.y - a.y) + b2 * (a.y - mid.y)) / d,
            (a2 * (b.x - mid.x) + m2 * (a.x - b.x) + b2 * (mid.x - a.x)) / d,
        );
        let radius = center.distance(a);
        let ang = |p: DVec2| (p - center).to_angle();
        let (sa, sm, sb) = (ang(a), ang(mid), ang(b));
        let ccw = |from: f64, to: f64| (to - from).rem_euclid(std::f64::consts::TAU);
        let mut sweep = ccw(sa, sb);
        if ccw(sa, sm) > sweep {
            sweep -= std::f64::consts::TAU;
        }
        Some(Entity::Arc {
            center,
            radius,
            start: sa,
            sweep,
        })
    }

    /// An arc from `a` to `b` with the given radius; of the four possible arcs the one whose middle is
    /// nearest to `near`. `None` if the radius is smaller than half the chord.
    pub fn arc_chord_radius(a: DVec2, b: DVec2, radius: f64, near: DVec2) -> Option<Entity> {
        let chord = a.distance(b);
        if radius < chord * 0.5 - 1e-9 || chord < 1e-9 {
            return None;
        }
        let m = (a + b) * 0.5;
        let h = (radius * radius - chord * chord * 0.25).max(0.0).sqrt();
        let n = DVec2::new(-(b - a).y, (b - a).x).normalize();
        let mut best: Option<(f64, Entity)> = None;
        for c in [m + n * h, m - n * h] {
            for ccw in [true, false] {
                let (sa, sb) = ((a - c).to_angle(), (b - c).to_angle());
                let mut sweep = (sb - sa).rem_euclid(std::f64::consts::TAU);
                if !ccw {
                    sweep -= std::f64::consts::TAU;
                }
                if sweep.abs() < 1e-9 {
                    continue;
                }
                let e = Entity::Arc {
                    center: c,
                    radius,
                    start: sa,
                    sweep,
                };
                let mid = Segment::Arc {
                    center: c,
                    radius,
                    start: sa,
                    sweep,
                }
                .mid_point();
                let d = mid.distance(near);
                if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, e));
                }
            }
        }
        best.map(|b| b.1)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Sketch {
    entities: Vec<(EntityId, Entity)>,
    next_id: EntityId,
    /// The arcs that are pieces of one smooth curve (a spline, an ellipse, a wing profile: D160). The sketch works with them as with any arcs; a body made from the region takes a run
    /// of such arcs that continue each other as ONE curve, so its wall is one face.
    smooth: Vec<EntityId>,
    /// The shapes made of several pieces (an ellipse, a superellipse, a wing profile, a profile from a file, a spline, an offset outline: D168). Each group is ONE
    /// shape: it is selected, moved, copied, deleted and counted as a whole; inside, the pieces are lines and arcs as any others (the regions, the trim and the
    /// bodies work with them as before). A group has at least two pieces.
    groups: Vec<Vec<EntityId>>,
    /// The pieces of the outline of a body in the plane of the sketch that a trim cut against (D171): the sketch keeps them as a frozen copy so that the trimmed
    /// shapes and the outline close regions (the ribs of a star on the end of a tube). They bound regions and cut other shapes, a trim never takes them, and a region
    /// that only they bound is not a region of the sketch (the face of the body itself).
    boundary: Vec<EntityId>,
}

/// A shape of a sketch as it is copied: its pieces, which of them are pieces of a smooth curve, and whether they are one shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeCopy {
    pub pieces: Vec<Entity>,
    /// Per piece: a piece of a smooth curve.
    pub smooth: Vec<bool>,
}

impl ShapeCopy {
    /// The shape carried from the plane `from` to the plane `to` (see `Entity::between_planes`).
    pub fn between_planes(&self, from: &PlaneDef, to: &PlaneDef) -> ShapeCopy {
        let mut pieces = Vec::new();
        let mut smooth = Vec::new();
        for (k, e) in self.pieces.iter().enumerate() {
            let s = self.smooth.get(k).copied().unwrap_or(false);
            for m in e.between_planes(from, to) {
                smooth.push(s && matches!(m, Entity::Arc { .. }));
                pieces.push(m);
            }
        }
        ShapeCopy { pieces, smooth }
    }
}

impl Sketch {
    pub fn new() -> Self {
        Sketch {
            entities: Vec::new(),
            next_id: 1,
            smooth: Vec::new(),
            groups: Vec::new(),
            boundary: Vec::new(),
        }
    }

    /// Adds a piece of the outline of a body (see `boundary`); the same curve that is already there is not added again. Returns its id.
    pub fn add_boundary(&mut self, e: Entity) -> Result<EntityId, SketchError> {
        if let Some(id) = self
            .boundary
            .iter()
            .copied()
            .find(|id| self.entity(*id).is_some_and(|b| b.same_as(&e, 1e-7)))
        {
            return Ok(id);
        }
        let id = self.add(e)?;
        self.boundary.push(id);
        Ok(id)
    }

    /// The entity is a piece of the outline of a body (see `boundary`).
    pub fn is_boundary(&self, id: EntityId) -> bool {
        self.boundary.contains(&id)
    }

    /// The places in the list of the entities of the pieces of outlines (for the file).
    pub fn boundary_places(&self) -> Vec<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| self.boundary.contains(id))
            .map(|(k, _)| k)
            .collect()
    }

    /// Marks the entities at these places of the list as pieces of outlines (when a file is read).
    pub fn set_boundary_places(&mut self, places: &[usize]) {
        self.boundary = places
            .iter()
            .filter_map(|k| self.entities.get(*k))
            .map(|(id, _)| *id)
            .collect();
    }

    /// Adds a piece of a smooth curve (see `smooth`).
    pub fn add_smooth(&mut self, e: Entity) -> Result<EntityId, SketchError> {
        let id = self.add(e)?;
        if matches!(e, Entity::Arc { .. }) {
            self.smooth.push(id);
        }
        Ok(id)
    }

    /// The entity is a piece of a smooth curve.
    pub fn is_smooth(&self, id: EntityId) -> bool {
        self.smooth.contains(&id)
    }

    /// The places in the list of the entities of the pieces of smooth curves (for the file: the ids are given again when a file is read).
    pub fn smooth_places(&self) -> Vec<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| self.smooth.contains(id))
            .map(|(k, _)| k)
            .collect()
    }

    /// Marks the entities at these places of the list as pieces of smooth curves (when a file is read).
    pub fn set_smooth_places(&mut self, places: &[usize]) {
        self.smooth = places
            .iter()
            .filter_map(|k| self.entities.get(*k))
            .filter(|(_, e)| matches!(e, Entity::Arc { .. }))
            .map(|(id, _)| *id)
            .collect();
    }

    pub fn entities(&self) -> &[(EntityId, Entity)] {
        &self.entities
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn add(&mut self, e: Entity) -> Result<EntityId, SketchError> {
        e.validate()?;
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.entities.push((id, e));
        Ok(id)
    }

    /// Replaces the geometry of an existing entity (its identity is kept).
    pub fn replace(&mut self, id: EntityId, e: Entity) -> Result<(), SketchError> {
        e.validate()?;
        let slot = self
            .entities
            .iter_mut()
            .find(|(i, _)| *i == id)
            .ok_or(SketchError::NoSuchEntity)?;
        slot.1 = e;
        Ok(())
    }

    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.iter().find(|(i, _)| *i == id).map(|(_, e)| e)
    }

    pub fn remove(&mut self, ids: &[EntityId]) {
        self.entities.retain(|(i, _)| !ids.contains(i));
        self.smooth.retain(|i| !ids.contains(i));
        self.boundary.retain(|i| !ids.contains(i));
        for g in self.groups.iter_mut() {
            g.retain(|i| !ids.contains(i));
        }
        self.groups.retain(|g| g.len() >= 2);
    }

    /// Makes the shapes `ids` ONE shape (a group; fewer than two pieces stay as they are). A piece that was in another group leaves it.
    pub fn group(&mut self, ids: &[EntityId]) {
        let ids: Vec<EntityId> = ids
            .iter()
            .copied()
            .filter(|i| self.entity(*i).is_some())
            .collect();
        if ids.len() < 2 {
            return;
        }
        for g in self.groups.iter_mut() {
            g.retain(|i| !ids.contains(i));
        }
        self.groups.retain(|g| g.len() >= 2);
        self.groups.push(ids);
    }

    /// The pieces of the shape that `id` is a piece of: its group, or `id` alone (empty when there is no such entity).
    pub fn shape_of(&self, id: EntityId) -> Vec<EntityId> {
        if self.entity(id).is_none() {
            return Vec::new();
        }
        match self.groups.iter().find(|g| g.contains(&id)) {
            Some(g) => self.in_order(g),
            None => vec![id],
        }
    }

    /// The given pieces in the order of the list of the sketch.
    fn in_order(&self, ids: &[EntityId]) -> Vec<EntityId> {
        self.entities
            .iter()
            .map(|(i, _)| *i)
            .filter(|i| ids.contains(i))
            .collect()
    }

    /// The pieces of all the shapes that any of `ids` belongs to (each once, in the order of the list).
    pub fn whole_shapes(&self, ids: &[EntityId]) -> Vec<EntityId> {
        let mut all: Vec<EntityId> = Vec::new();
        for id in ids {
            for p in self.shape_of(*id) {
                if !all.contains(&p) {
                    all.push(p);
                }
            }
        }
        self.in_order(&all)
    }

    /// The shapes of the sketch, each as the list of its pieces, in the order in which their first pieces are drawn.
    pub fn shapes(&self) -> Vec<Vec<EntityId>> {
        let mut out: Vec<Vec<EntityId>> = Vec::new();
        for (id, _) in &self.entities {
            if out.iter().any(|s| s.contains(id)) {
                continue;
            }
            out.push(self.shape_of(*id));
        }
        out
    }

    /// How many shapes the sketch has (a shape of several pieces counts once).
    pub fn shape_count(&self) -> usize {
        self.entities.len() - self.groups.iter().map(|g| g.len() - 1).sum::<usize>()
    }

    /// The piece is a part of a shape of several pieces.
    pub fn is_grouped(&self, id: EntityId) -> bool {
        self.groups.iter().any(|g| g.contains(&id))
    }

    /// The groups by the places of their pieces in the list of the entities (for the file).
    pub fn group_places(&self) -> Vec<Vec<usize>> {
        self.groups
            .iter()
            .map(|g| {
                self.entities
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, _))| g.contains(id))
                    .map(|(k, _)| k)
                    .collect()
            })
            .collect()
    }

    /// Sets the groups from the places of their pieces in the list (when a file is read).
    pub fn set_group_places(&mut self, groups: &[Vec<usize>]) {
        self.groups.clear();
        for g in groups {
            let ids: Vec<EntityId> = g
                .iter()
                .filter_map(|k| self.entities.get(*k))
                .map(|(id, _)| *id)
                .collect();
            self.group(&ids);
        }
    }

    /// For a file written before the groups (D168): the pieces of smooth curves that were drawn one after the other and continue each other end to end are one
    /// shape, as they were drawn by one tool (an ellipse, a wing profile, a spline). Only the grouping is set; no piece changes. A run ends where it closes or
    /// where the next piece does not start at the end of the one before.
    pub fn group_smooth_runs(&mut self) {
        let mut runs: Vec<Vec<EntityId>> = Vec::new();
        let mut run: Vec<EntityId> = Vec::new();
        let (mut first, mut last): (Option<DVec2>, Option<DVec2>) = (None, None);
        let ends = |e: &Entity| match *e {
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let s = Segment::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                };
                Some((s.start_point(), s.end_point(), radius))
            }
            _ => None,
        };
        for (id, e) in &self.entities {
            let piece = if self.smooth.contains(id) { ends(e) } else { None };
            match piece {
                Some((a, b, r)) => {
                    let tol = 1e-6 * r.max(1.0) + 1e-7;
                    let continues = last.is_some_and(|l| l.distance(a) <= tol);
                    if !continues && !run.is_empty() {
                        runs.push(std::mem::take(&mut run));
                    }
                    if run.is_empty() {
                        first = Some(a);
                    }
                    run.push(*id);
                    last = Some(b);
                    // a closed run ends here
                    if run.len() > 1 && first.is_some_and(|f| f.distance(b) <= tol) {
                        runs.push(std::mem::take(&mut run));
                        last = None;
                    }
                }
                None => {
                    if !run.is_empty() {
                        runs.push(std::mem::take(&mut run));
                    }
                    last = None;
                }
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
        for r in runs.into_iter().filter(|r| r.len() >= 2) {
            self.group(&r);
        }
    }

    /// Replaces the piece `id` by `pieces` (a trim): the new pieces take its place in a group.
    pub fn replace_with(&mut self, id: EntityId, pieces: Vec<Entity>) -> Result<Vec<EntityId>, SketchError> {
        for e in &pieces {
            e.validate()?;
        }
        // the other pieces of its group (the group may dissolve when the piece leaves it: it is put together again)
        let rest: Option<Vec<EntityId>> = self
            .groups
            .iter()
            .find(|g| g.contains(&id))
            .map(|g| g.iter().copied().filter(|i| *i != id).collect());
        self.remove(&[id]);
        let mut ids = Vec::new();
        for e in pieces {
            ids.push(self.add(e)?);
        }
        if let Some(mut all) = rest {
            all.extend(&ids);
            self.group(&all);
        }
        Ok(ids)
    }

    /// The piece `id` is trimmed into `pieces` (D171): the pieces of a smooth curve stay smooth, and what is left of its shape falls apart into the runs of pieces that
    /// still meet end to end: each run is one shape (a star whose tips were cut off at their bases gives one shape per tip). Returns the new pieces.
    pub fn replace_trimmed(
        &mut self,
        id: EntityId,
        pieces: Vec<Entity>,
    ) -> Result<Vec<EntityId>, SketchError> {
        for e in &pieces {
            e.validate()?;
        }
        let smooth = self.is_smooth(id);
        let rest: Option<Vec<EntityId>> = self
            .groups
            .iter()
            .find(|g| g.contains(&id))
            .map(|g| g.iter().copied().filter(|i| *i != id).collect());
        self.remove(&[id]);
        let mut ids = Vec::new();
        for e in pieces {
            ids.push(if smooth { self.add_smooth(e)? } else { self.add(e)? });
        }
        if let Some(mut all) = rest {
            all.extend(&ids);
            // out of the group first, then one group for each run that holds together
            for g in self.groups.iter_mut() {
                g.retain(|i| !all.contains(i));
            }
            self.groups.retain(|g| g.len() >= 2);
            for run in self.runs_of(&all) {
                self.group(&run);
            }
        }
        Ok(ids)
    }

    /// The pieces `ids` split into the sets that hang together: two pieces belong together when an end of one lies on an end of the other.
    fn runs_of(&self, ids: &[EntityId]) -> Vec<Vec<EntityId>> {
        let ends: Vec<Vec<DVec2>> = ids
            .iter()
            .map(|id| self.entity(*id).map_or(Vec::new(), |e| e.end_points()))
            .collect();
        let scale = ends
            .iter()
            .flatten()
            .fold(1.0_f64, |m, p| m.max(p.x.abs()).max(p.y.abs()));
        let tol = 1e-7 * scale;
        let mut set: Vec<usize> = (0..ids.len()).collect();
        fn find(set: &mut [usize], i: usize) -> usize {
            let mut r = i;
            while set[r] != r {
                r = set[r];
            }
            set[i] = r;
            r
        }
        for i in 0..ids.len() {
            for j in i + 1..ids.len() {
                if ends[i]
                    .iter()
                    .any(|p| ends[j].iter().any(|q| p.distance(*q) <= tol))
                {
                    let (a, b) = (find(&mut set, i), find(&mut set, j));
                    set[a] = b;
                }
            }
        }
        let mut runs: Vec<(usize, Vec<EntityId>)> = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            let r = find(&mut set, i);
            match runs.iter_mut().find(|(k, _)| *k == r) {
                Some((_, v)) => v.push(*id),
                None => runs.push((r, vec![*id])),
            }
        }
        runs.into_iter().map(|(_, v)| v).collect()
    }

    /// The shapes `ids` as they are copied (whole shapes: a piece takes its whole group).
    pub fn copy_shapes(&self, ids: &[EntityId]) -> Vec<ShapeCopy> {
        let mut out = Vec::new();
        let mut done: Vec<EntityId> = Vec::new();
        for (id, _) in &self.entities {
            if done.contains(id) || !self.shape_of(*id).iter().any(|p| ids.contains(p)) {
                continue;
            }
            let shape = self.shape_of(*id);
            done.extend(&shape);
            out.push(ShapeCopy {
                pieces: shape.iter().filter_map(|p| self.entity(*p).copied()).collect(),
                smooth: shape.iter().map(|p| self.smooth.contains(p)).collect(),
            });
        }
        out
    }

    /// Adds copied shapes (each with its smooth pieces and as one shape); returns the new pieces.
    pub fn paste_shapes(&mut self, shapes: &[ShapeCopy]) -> Result<Vec<EntityId>, SketchError> {
        for s in shapes {
            for e in &s.pieces {
                e.validate()?;
            }
        }
        let mut all = Vec::new();
        for s in shapes {
            let mut ids = Vec::new();
            for (k, e) in s.pieces.iter().enumerate() {
                let id = if s.smooth.get(k).copied().unwrap_or(false) {
                    self.add_smooth(*e)?
                } else {
                    self.add(*e)?
                };
                ids.push(id);
            }
            self.group(&ids);
            all.extend(ids);
        }
        Ok(all)
    }

    /// Moves and turns the shapes `ids` (whole shapes) in place: each point `p` goes to `pivot + R(angle) (p - pivot) + delta`. The pieces keep their ids, the
    /// marks of smooth pieces and their groups; a rectangle turned by an angle that is not a multiple of 90 degrees becomes its four sides (one shape). Returns
    /// the pieces of the moved shapes as they are now.
    pub fn transform(
        &mut self,
        ids: &[EntityId],
        delta: DVec2,
        angle: f64,
        pivot: DVec2,
    ) -> Result<Vec<EntityId>, SketchError> {
        let ids = self.whole_shapes(ids);
        if ids.is_empty() {
            return Err(SketchError::NoSuchEntity);
        }
        let (sn, cs) = angle.sin_cos();
        let map = |p: DVec2| {
            let d = p - pivot;
            pivot + DVec2::new(d.x * cs - d.y * sn, d.x * sn + d.y * cs) + delta
        };
        let quarter = (angle / std::f64::consts::FRAC_PI_2).round();
        let square = (angle - quarter * std::f64::consts::FRAC_PI_2).abs() < 1e-12;
        let mut new_list = Vec::new();
        let mut out = Vec::new();
        for id in &ids {
            let e = *self.entity(*id).ok_or(SketchError::NoSuchEntity)?;
            let moved: Vec<Entity> = match e {
                Entity::Line { a, b } => vec![Entity::Line { a: map(a), b: map(b) }],
                Entity::Axis { a, b } => vec![Entity::Axis { a: map(a), b: map(b) }],
                Entity::Rect { a, b } if square => vec![Entity::Rect { a: map(a), b: map(b) }],
                Entity::Rect { a, b } => {
                    let c = Entity::rect_corners(a, b).map(map);
                    (0..4)
                        .map(|k| Entity::Line {
                            a: c[k],
                            b: c[(k + 1) % 4],
                        })
                        .collect()
                }
                Entity::Circle { center, radius } => vec![Entity::Circle {
                    center: map(center),
                    radius,
                }],
                Entity::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => vec![Entity::Arc {
                    center: map(center),
                    radius,
                    start: start + angle,
                    sweep,
                }],
            };
            for m in &moved {
                m.validate()?;
            }
            new_list.push((*id, moved));
        }
        for (id, moved) in new_list {
            if moved.len() == 1 {
                self.replace(id, moved[0])?;
                out.push(id);
            } else {
                out.extend(self.replace_with(id, moved.clone())?);
                let pieces = &out[out.len() - moved.len()..];
                if !self.is_grouped(pieces[0]) {
                    let p = pieces.to_vec();
                    self.group(&p);
                }
            }
        }
        Ok(self.in_order(&out))
    }

    /// Closed regions formed by the curves (open chains are ignored).
    pub fn regions(&self) -> Vec<Region> {
        let mut regions = regions::find_regions(&self.entities);
        self.drop_annulus_discs(&mut regions);
        if !self.boundary.is_empty() {
            // the face of the body itself (bounded only by its outline) is not a region of the sketch, and the outline stays when a region next to it is used
            regions.retain(|r| r.border_entities.iter().any(|id| !self.boundary.contains(id)));
            for r in regions.iter_mut() {
                r.exclusive_entities.retain(|id| !self.boundary.contains(id));
            }
        }
        if !self.smooth.is_empty() {
            for r in regions.iter_mut() {
                r.smooth = r
                    .border_entities
                    .iter()
                    .filter(|id| self.smooth.contains(id))
                    .filter_map(|id| match self.entity(*id) {
                        Some(Entity::Arc { center, radius, .. }) => Some((*center, *radius)),
                        _ => None,
                    })
                    .collect();
            }
        }
        regions
    }

    /// An annulus (D170) is one shape of exactly two concentric circles: the ring is its one region, the disc inside the inner circle is its hole and not a
    /// region (a region whose outer border is the whole inner circle is left out). The inner circle then borders the ring alone and goes with it. Two circles
    /// drawn one by one are not a group and keep both regions.
    fn drop_annulus_discs(&self, regions: &mut Vec<Region>) {
        for g in &self.groups {
            let [a, b] = g[..] else { continue };
            let (
                Some(Entity::Circle {
                    center: ca,
                    radius: ra,
                }),
                Some(Entity::Circle {
                    center: cb,
                    radius: rb,
                }),
            ) = (self.entity(a), self.entity(b))
            else {
                continue;
            };
            if ca.distance(*cb) > 1e-9 * ra.max(*rb) || (ra - rb).abs() <= 1e-9 * ra.max(*rb) {
                continue;
            }
            let (inner, r) = if ra < rb { (a, *ra) } else { (b, *rb) };
            let disc = std::f64::consts::PI * r * r;
            let before = regions.len();
            regions.retain(|reg| {
                !(reg.border_entities.contains(&inner)
                    && (reg.outer.signed_area().abs() - disc).abs() <= 1e-6 * disc)
            });
            if regions.len() < before {
                let mut with: Vec<&mut Region> = regions
                    .iter_mut()
                    .filter(|reg| reg.border_entities.contains(&inner))
                    .collect();
                if let [only] = &mut with[..] {
                    if !only.exclusive_entities.contains(&inner) {
                        only.exclusive_entities.push(inner);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

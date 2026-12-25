// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Rounds and chamfers of an edge that a cut interrupts (R4-2): the way that is taken when the kernel cannot make them.
//!
//! The parts of an edge between a hole, a slot or a peephole are edges of their own. The kernel rounds one of them and often fails at the next one, or where the round runs into the side of
//! the cut. Here the corner is taken as it was before the cut: the wedge between the two flat faces and the round is a prism along the edge, and it is cut from the body (an outer edge) or
//! joined to it (an inner one). So the result is the one that the round made before the cut would have given. Where the edge goes on beyond the cut, the wedge reaches across the gap when
//! the next part is rounded too, or to the middle of the gap when it is not.
//!
//! A round that is deeper than the cut would end with a step in the middle of the gap; there it goes on along the next part, as the kernel does it.
//!
//! For straight edges between two flat faces, when each end of the edge is at a gap or at a flat face square to it, and for the rim of a round wall when all its parts are rounded together;
//! everything else keeps the answer of the kernel.

use crate::{BooleanOp, DVec3, EdgeId, EdgeKind, FaceId, FaceKind, OpResult, Result, Solid};
use crate::{Profile, ProfileSegment};

/// Two planes, two edges are the same within this (mm, and the sine of an angle).
const SAME: f64 = 1e-6;

/// A straight edge between two flat faces.
#[derive(Clone)]
struct Straight {
    edge: EdgeId,
    faces: [FaceId; 2],
    /// Along the edge.
    t: DVec3,
    /// The outward normals of the faces and their distances from the origin.
    n: [DVec3; 2],
    d: [f64; 2],
    /// The ends along `t`.
    from: f64,
    to: f64,
    /// A point of the line.
    at: DVec3,
    convex: bool,
}

impl Straight {
    /// The point of the line at `s` along it.
    fn point(&self, s: f64) -> DVec3 {
        self.at + self.t * (s - self.at.dot(self.t))
    }
    /// Another part of the same edge of the body before it was cut.
    fn continues(&self, o: &Straight) -> bool {
        let same = |i: usize, j: usize| {
            self.n[i].distance(o.n[j]) < SAME && (self.d[i] - o.d[j]).abs() < SAME * (1.0 + self.d[i].abs())
        };
        self.convex == o.convex && ((same(0, 0) && same(1, 1)) || (same(0, 1) && same(1, 0)))
    }
}

/// The size of the round or the chamfer.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Corner {
    Round(f64),
    Chamfer(f64),
}

/// The section of the wedge: the directions from the edge into the two faces, half the angle between them with the distance the round or the chamfer reaches along each, and the area.
fn section(p: &Straight, corner: Corner) -> ([DVec3; 2], (f64, f64), f64) {
    let into = |n: DVec3, m: DVec3| {
        let d = (m - n * n.dot(m)).normalize();
        if p.convex {
            -d
        } else {
            d
        }
    };
    let (d0, d1) = (into(p.n[0], p.n[1]), into(p.n[1], p.n[0]));
    let half = 0.5 * d0.dot(d1).clamp(-1.0, 1.0).acos();
    let (reach, area) = match corner {
        Corner::Round(r) => {
            // the kite of the corner and the centre without the sector of the circle
            let reach = r / half.tan();
            (
                reach,
                r * reach - 0.5 * r * r * (std::f64::consts::PI - 2.0 * half),
            )
        }
        Corner::Chamfer(d) => (d, 0.5 * d * d * (2.0 * half).sin()),
    };
    ([d0, d1], (half, reach), area)
}

/// What one try made.
enum Made<'a> {
    /// This is not such a case.
    Not,
    Body(Box<OpResult>),
    /// The round is deeper than the cut before this part and would end with a step in the gap.
    Step(&'a Straight),
}

impl Solid {
    /// The sharp straight edges between two flat faces.
    /// (`only`: of these).
    fn straight_edges(&self, only: Option<&[EdgeId]>) -> Result<Vec<Straight>> {
        let mut out = Vec::new();
        for (e, [a, b], convex) in self.sharp_two_faced()? {
            if only.is_some_and(|o| !o.contains(&e)) {
                continue;
            }
            let (Ok(ei), Ok(fa), Ok(fb)) = (self.edge_info(e), self.face_info(a), self.face_info(b)) else {
                continue;
            };
            if ei.kind != EdgeKind::Line || fa.kind != FaceKind::Plane || fb.kind != FaceKind::Plane {
                continue;
            }
            let n = [fa.normal.normalize(), fb.normal.normalize()];
            let t = n[0].cross(n[1]);
            if t.length() < 0.05 {
                continue;
            }
            let t = t.normalize();
            // (one direction for all parts of an edge, whichever of its faces comes first)
            let lead = [t.x, t.y, t.z]
                .into_iter()
                .find(|c| c.abs() > 1e-6)
                .unwrap_or(1.0);
            let t = if lead < 0.0 { -t } else { t };
            let (s0, s1) = (ei.start.dot(t), ei.end.dot(t));
            out.push(Straight {
                edge: e,
                faces: [a, b],
                t,
                n,
                d: [n[0].dot(fa.origin), n[1].dot(fb.origin)],
                from: s0.min(s1),
                to: s0.max(s1),
                at: ei.start,
                convex,
            });
        }
        Ok(out)
    }

    /// Rounds or chamfers the straight `edges` by the wedge of the corner. `Ok(None)`: this is not such a case.
    pub(crate) fn blend_interrupted(&self, edges: &[EdgeId], corner: Corner) -> Result<Option<OpResult>> {
        let size = match corner {
            Corner::Round(r) | Corner::Chamfer(r) => r,
        };
        if edges.is_empty() || !size.is_finite() || size <= 1e-3 {
            return Ok(None);
        }
        let all = self.straight_edges(None)?;
        let mut parts: Vec<&Straight> = Vec::new();
        for e in edges {
            let Some(s) = all.iter().find(|s| s.edge == *e) else {
                return self.blend_interrupted_circle(edges, corner);
            };
            if !parts.iter().any(|p| p.edge == s.edge) {
                parts.push(s);
            }
        }
        loop {
            match self.blend_parts(&all, &parts, corner)? {
                Made::Not => return Ok(None),
                Made::Body(r) => {
                    self.check_blend(
                        &r.solid,
                        size,
                        0.0,
                        if matches!(corner, Corner::Round(_)) {
                            "round"
                        } else {
                            "chamfer"
                        },
                    )?;
                    return Ok(Some(*r));
                }
                // the round is deeper than the cut: it goes on along the next part, as the kernel does it
                Made::Step(next) => parts.push(next),
            }
        }
    }

    /// One try with these parts.
    fn blend_parts<'a>(
        &self,
        all: &'a [Straight],
        parts: &[&'a Straight],
        corner: Corner,
    ) -> Result<Made<'a>> {
        let mut interrupted = false;
        let mut spans: Vec<(&Straight, f64, f64)> = Vec::new();
        // the ends in the middle of a gap, with the part beyond it
        let mut middles: Vec<(&Straight, f64, &'a Straight)> = Vec::new();
        for p in parts {
            let mut ends = [p.from, p.to];
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let end = ends[k];
                // the nearest part of the same edge beyond this end
                let next = all
                    .iter()
                    .filter(|o| o.edge != p.edge && p.continues(o))
                    .map(|o| (o, if side > 0.0 { o.from - end } else { end - o.to }))
                    .filter(|(_, gap)| *gap > SAME)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let rounded = self.round_beyond(p, end, side, corner)?;
                interrupted |= next.is_some() || rounded.is_some();
                match (next, rounded) {
                    (n, Some(gap)) if n.is_none_or(|n| gap < n.1) => ends[k] += side * gap,
                    (Some((o, gap)), _) => {
                        if parts.iter().any(|q| q.edge == o.edge) {
                            ends[k] += side * gap;
                        } else {
                            ends[k] += side * 0.5 * gap;
                            middles.push((p, ends[k], o));
                        }
                    }
                    (None, _) => {
                        if !self.ends_square(p, p.point(end), parts)? {
                            return Ok(Made::Not);
                        }
                    }
                }
            }
            spans.push((p, ends[0], ends[1]));
        }
        // an edge that nothing interrupts is the kernel's: what it refuses there stays refused
        if !interrupted {
            return Ok(Made::Not);
        }
        // one tool for the parts that meet in a gap
        spans.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut tools: Vec<(&Straight, f64, f64)> = Vec::new();
        for (p, a, b) in spans {
            match tools
                .iter_mut()
                .find(|(q, _, to)| q.continues(p) && a <= *to + SAME)
            {
                Some(t) => t.2 = t.2.max(b),
                None => tools.push((p, a, b)),
            }
        }
        let mut done: Option<OpResult> = None;
        for (p, a, b) in &tools {
            let Some((tool, area)) = self.wedge(p, *a, *b, corner)? else {
                return Ok(Made::Not);
            };
            let now = done.as_ref().map_or(self, |d| &d.solid);
            let before = now.volume()?;
            let r = now.boolean(&tool, if p.convex { BooleanOp::Cut } else { BooleanOp::Fuse })?;
            let change = (r.solid.volume()? - before) * if p.convex { -1.0 } else { 1.0 };
            let most = area * (b - a);
            if !(change > 0.0 && change <= most * (1.0 + 1e-6) + 1e-6) {
                return Ok(Made::Not);
            }
            done = Some(match done {
                Some(d) => OpResult {
                    history: d.history.compose(&r.history),
                    solid: r.solid,
                },
                None => r,
            });
        }
        let Some(r) = done else { return Ok(Made::Not) };
        // a face square to the edge in the middle of a gap: the round ended with a step there
        for (p, at, next) in middles {
            if self.faces_in_plane(&r.solid, p.t, at)? || self.faces_in_plane(&r.solid, -p.t, -at)? {
                return Ok(Made::Step(next));
            }
        }
        // a flat side of the wedge that was left as a face of the body, turned the other way than the face it lies in: the wedge undercut a wall that rises from the face, or hangs over a
        // hole in it
        for (p, _, _) in &tools {
            for k in 0..2 {
                if self.faces_in_plane(&r.solid, -p.n[k], -p.d[k])? {
                    return Ok(Made::Not);
                }
            }
        }
        for p in parts {
            if !self.whole_behind(&r.solid, p, corner)? {
                return Ok(Made::Not);
            }
        }
        if self.opens_a_hollow(&r.solid)? {
            return Ok(Made::Not);
        }
        Ok(Made::Body(Box::new(r)))
    }

    /// Whether the round that made `after` opened a hollow behind the edge, also behind a short piece of it: a closed hollow is a cavity less, one with a way out (a pocket, a vent) a hole
    /// through the body more.
    pub(crate) fn opens_a_hollow(&self, after: &Solid) -> Result<bool> {
        // (a mesh of its own: in the one of the display the seams of a face stay open)
        let (lo, hi) = self.bounding_box()?;
        let deviation = ((hi - lo).length() * 0.005).max(0.01);
        let shape = |s: &Solid| -> Result<_> { Ok(s.mesh_private(deviation, 0.5)?.topology()) };
        let (was, is) = (shape(self)?, shape(after)?);
        Ok(was.closed && is.closed && (is.cavities < was.cavities || is.through_holes > was.through_holes))
    }

    /// Whether the new face stands whole along the middle of the part: right behind a round there is the body (behind one that fills a corner there is none). A wall thinner than the round is
    /// deep would be opened by it, all along the part; holes that cross the part (a row of them too) take away some of the places and are as they would be with the round made before them.
    fn whole_behind(&self, after: &Solid, p: &Straight, corner: Corner) -> Result<bool> {
        let ([d0, d1], (half, reach), _) = section(p, corner);
        let middle = (d0 + d1).normalize();
        const PLACES: u32 = 15;
        let mut opened = 0;
        'places: for i in 0..PLACES {
            let along = (f64::from(i) + 0.5) / f64::from(PLACES);
            let edge = p.point(p.from + (p.to - p.from) * along);
            for k in 1..10 {
                let s = f64::from(k) / 10.0;
                let chord = (d0 * (1.0 - s) + d1 * s) * reach;
                let behind = match corner {
                    Corner::Round(r) => {
                        let centre = middle * (r / half.sin());
                        centre + (chord - centre).normalize() * (r - 0.01 * r.min(2.0))
                    }
                    Corner::Chamfer(d) => chord + middle * (0.01 * d.min(2.0)),
                };
                if after.contains_point(edge + behind)? != p.convex {
                    opened += 1;
                    continue 'places;
                }
            }
        }
        Ok(3 * opened <= 2 * PLACES)
    }

    /// Whether `after` has more area than this body in the plane at `d` along `n`, turned the way of `n`.
    fn faces_in_plane(&self, after: &Solid, n: DVec3, d: f64) -> Result<bool> {
        let area = |s: &Solid| -> Result<f64> {
            let mut sum = 0.0;
            for f in s.faces() {
                let i = s.face_info(f)?;
                if i.kind == FaceKind::Plane
                    && i.normal.normalize().distance(n) < SAME
                    && (i.origin.dot(n) - d).abs() < SAME * (1.0 + d.abs())
                {
                    sum += i.area;
                }
            }
            Ok(sum)
        };
        Ok(area(after)? > area(self)? + 1e-7)
    }

    /// The same for a circle between a flat face and a round wall square to it (the rim of a ring or of a hole) that cuts interrupt. All its parts have to be rounded together: the wedge goes
    /// all the way round.
    fn blend_interrupted_circle(&self, edges: &[EdgeId], corner: Corner) -> Result<Option<OpResult>> {
        struct Rim {
            centre: DVec3,
            axis: DVec3,
            radius: f64,
            plane: FaceId,
            wall: FaceId,
            convex: bool,
        }
        let sharp = self.sharp_two_faced()?;
        let rim = |e: EdgeId| -> Result<Option<Rim>> {
            let Some((_, [a, b], convex)) = sharp.iter().find(|s| s.0 == e) else {
                return Ok(None);
            };
            let i = self.edge_info(e)?;
            if i.kind != EdgeKind::Circle {
                return Ok(None);
            }
            let (_, centre, axis) = self.edge_geometry(e)?;
            let axis = axis.normalize();
            let (fa, fb) = (self.face_info(*a)?, self.face_info(*b)?);
            let (plane, wall, p, w) = match (fa.kind, fb.kind) {
                (FaceKind::Plane, FaceKind::Cylinder) => (*a, *b, fa, fb),
                (FaceKind::Cylinder, FaceKind::Plane) => (*b, *a, fb, fa),
                _ => return Ok(None),
            };
            let coaxial = w.normal.normalize().cross(axis).length() < SAME
                && (w.origin - centre).cross(axis).length() < SAME * (1.0 + i.radius)
                && (w.radius - i.radius).abs() < SAME * (1.0 + i.radius)
                && p.normal.normalize().cross(axis).length() < SAME;
            Ok(coaxial.then_some(Rim {
                centre,
                axis,
                radius: i.radius,
                plane,
                wall,
                convex: *convex,
            }))
        };
        let Some(first) = rim(edges[0])? else {
            return Ok(None);
        };
        let on_circle = |s: &Solid| -> Result<Vec<EdgeId>> {
            let mut out = Vec::new();
            for e in s.edges() {
                let i = s.edge_info(e)?;
                if i.kind == EdgeKind::Circle && (i.radius - first.radius).abs() < 1e-5 {
                    let (_, c, n) = s.edge_geometry(e)?;
                    if c.distance(first.centre) < 1e-5 && n.normalize().cross(first.axis).length() < SAME {
                        out.push(e);
                    }
                }
            }
            Ok(out)
        };
        let whole = on_circle(self)?;
        if whole.iter().any(|e| !edges.contains(e)) || edges.iter().any(|e| !whole.contains(e)) {
            return Ok(None);
        }
        // which way the two faces go from the rim, and how far
        let (mut radial, mut axial, mut narrow) = (0.0f64, 0.0f64, f64::MAX);
        for e in edges {
            let Some(p) = rim(*e)? else { return Ok(None) };
            if p.convex != first.convex {
                return Ok(None);
            }
            for f in self.face_edges(p.plane)? {
                let i = self.edge_info(f)?;
                let (mid, c, _) = self.edge_geometry(f)?;
                if i.kind == EdgeKind::Circle && (c - first.centre).cross(first.axis).length() < 1e-5 {
                    // the bore of a ring: the round has to end before it
                    let gap = (i.radius - first.radius).abs();
                    narrow = narrow.min(if gap > 1e-5 { gap } else { f64::MAX });
                }
                // (the ends of the arcs of a hole lie on the rim itself)
                for q in [i.start, i.end, mid] {
                    let r = (q - first.centre).cross(first.axis).length() - first.radius;
                    if r.abs() > radial.abs() {
                        radial = r;
                    }
                }
            }
            for f in self.face_edges(p.wall)? {
                let i = self.edge_info(f)?;
                let ends = [i.start, i.end].map(|q| (q - first.centre).dot(first.axis));
                for a in ends {
                    if a.abs() > axial.abs() {
                        axial = a;
                    }
                }
            }
        }
        let (size, reach, area) = match corner {
            Corner::Round(r) => (r, r, r * r * (1.0 - std::f64::consts::FRAC_PI_4)),
            Corner::Chamfer(d) => (d, d, 0.5 * d * d),
        };
        let room = if radial < 0.0 { first.radius } else { f64::MAX };
        if radial.abs() < SAME || room.min(narrow) < reach + SAME || axial.abs() < reach - SAME {
            return Ok(None);
        }
        // the section in the plane of the axis: x from the axis outwards, y along the axis
        let (dx, dy) = (radial.signum(), axial.signum());
        let at = |x: f64, y: f64| [first.radius + dx * x, dy * y];
        let x = first.axis.any_orthonormal_vector();
        let line = |a: [f64; 2], b: [f64; 2]| ProfileSegment::Line { a, b };
        let k = reach * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
        let last = match corner {
            Corner::Chamfer(_) => line(at(reach, 0.0), at(0.0, reach)),
            Corner::Round(_) => ProfileSegment::Arc {
                a: at(reach, 0.0),
                mid: at(k, k),
                b: at(0.0, reach),
            },
        };
        let profile = Profile {
            loops: vec![vec![
                line(at(0.0, 0.0), at(reach, 0.0)),
                last,
                line(at(0.0, reach), at(0.0, 0.0)),
            ]],
        };
        let tool = Solid::revolve_profile(
            &profile,
            first.centre,
            x.cross(first.axis),
            x,
            first.centre,
            first.axis,
            std::f64::consts::TAU,
        )?;
        let how = if first.convex {
            BooleanOp::Cut
        } else {
            BooleanOp::Fuse
        };
        let r = self.boolean(&tool, how)?;
        let change = (r.solid.volume()? - self.volume()?) * if first.convex { -1.0 } else { 1.0 };
        let most = area * std::f64::consts::TAU * (first.radius + reach);
        // the whole rim is gone, and no side of the wedge was left as a face turned the other way: the gap was a cut and not a wall that stands in the way
        let i = self.face_info(first.plane)?;
        let n = i.normal.normalize();
        if !(change > 0.0 && change <= most)
            || !on_circle(&r.solid)?.is_empty()
            || self.wall_left(&r.solid, first.centre, first.axis * dy, first.radius, reach)?
            || self.faces_in_plane(&r.solid, -n, -n.dot(i.origin))?
        {
            return Ok(None);
        }
        let what = if matches!(corner, Corner::Round(_)) {
            "round"
        } else {
            "chamfer"
        };
        self.check_blend(&r.solid, size, 0.0, what)?;
        Ok(Some(r))
    }

    /// Whether `after` has a piece of the round wall between the rim and `reach` along it: something stood out of the wall there, and the wedge has cut into it.
    fn wall_left(&self, after: &Solid, centre: DVec3, along: DVec3, radius: f64, reach: f64) -> Result<bool> {
        for f in after.faces() {
            let i = after.face_info(f)?;
            if i.kind != FaceKind::Cylinder
                || (i.radius - radius).abs() > 1e-5
                || i.normal.normalize().cross(along).length() > SAME
                || (i.origin - centre).cross(along).length() > 1e-5
            {
                continue;
            }
            for e in after.face_edges(f)? {
                let i = after.edge_info(e)?;
                for p in [i.start, i.end] {
                    let at = (p - centre).dot(along);
                    if at > -1e-5 && at < reach - 1e-5 {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// How far beyond the `end` of the edge the round of the same size starts that the next part of the same edge already has.
    fn round_beyond(&self, p: &Straight, end: f64, side: f64, corner: Corner) -> Result<Option<f64>> {
        let map = self.blend_map();
        let mut best: Option<f64> = None;
        for r in map.components.iter().flat_map(|c| &c.roundings) {
            let same_size = match corner {
                Corner::Round(s) => !r.chamfer && (r.size - s).abs() < SAME * (1.0 + s),
                Corner::Chamfer(s) => r.chamfer && (r.size - s).abs() < 1e-5 * (1.0 + s),
            };
            // (between the same two flat faces; a cut that goes through leaves two faces of one plane)
            let of_edge = |f: FaceId, k: usize| {
                self.face_info(f).is_ok_and(|i| {
                    i.kind == FaceKind::Plane
                        && i.normal.distance(p.n[k]) < SAME
                        && (i.origin.dot(p.n[k]) - p.d[k]).abs() < SAME * (1.0 + p.d[k].abs())
                })
            };
            if !same_size
                || !r
                    .pairs
                    .iter()
                    .any(|(a, b)| (of_edge(*a, 0) && of_edge(*b, 1)) || (of_edge(*a, 1) && of_edge(*b, 0)))
            {
                continue;
            }
            for f in &r.faces {
                let mut near = f64::MAX;
                for e in self.face_edges(*f)? {
                    let i = self.edge_info(e)?;
                    for q in [i.start, i.end] {
                        near = near.min((q.dot(p.t) - end) * side);
                    }
                }
                if near > SAME && near < f64::MAX && best.is_none_or(|b| near < b) {
                    best = Some(near);
                }
            }
        }
        Ok(best)
    }

    /// Whether the edge ends at a flat face square to it, with no other edge of the operation there.
    fn ends_square(&self, p: &Straight, end: DVec3, parts: &[&Straight]) -> Result<bool> {
        if parts
            .iter()
            .any(|q| q.edge != p.edge && [q.from, q.to].iter().any(|s| q.point(*s).distance(end) < 1e-5))
        {
            return Ok(false);
        }
        let mut square = false;
        for f in self.faces().filter(|f| !p.faces.contains(f)) {
            let touches = self.face_edges(f)?.iter().any(|e| {
                self.edge_info(*e)
                    .is_ok_and(|i| i.start.distance(end) < 1e-5 || i.end.distance(end) < 1e-5)
            });
            if touches {
                let i = self.face_info(f)?;
                if i.kind != FaceKind::Plane || i.normal.normalize().cross(p.t).length() > SAME {
                    return Ok(false);
                }
                square = true;
            }
        }
        Ok(square)
    }

    /// The prism between the corner and the round or the chamfer from `a` to `b` along the edge, and the area of its section. `None`: it does not fit on the two faces.
    fn wedge(&self, p: &Straight, a: f64, b: f64, corner: Corner) -> Result<Option<(Solid, f64)>> {
        let (d0, d1, area, half, reach) = {
            let ([d0, d1], (half, reach), area) = section(p, corner);
            (d0, d1, area, half, reach)
        };
        // the faces have to be as wide as the round needs, somewhere along the edge at least
        for (f, d) in [(p.faces[0], d0), (p.faces[1], d1)] {
            let mut far = 0.0f64;
            for e in self.face_edges(f)? {
                let i = self.edge_info(e)?;
                for q in [i.start, i.end] {
                    far = far.max((q - p.at).dot(d));
                }
            }
            if far < reach - SAME {
                return Ok(None);
            }
        }
        let origin = p.point(a);
        // x along the first face, y square to it on the side of the second one
        let y = (d1 - d0 * d0.dot(d1)).normalize();
        let normal = d0.cross(y);
        let q1 = [d1.dot(d0) * reach, d1.dot(y) * reach];
        let q0 = [reach, 0.0];
        let line = |a: [f64; 2], b: [f64; 2]| ProfileSegment::Line { a, b };
        let last = match corner {
            Corner::Chamfer(_) => line(q0, q1),
            Corner::Round(r) => {
                let far = r / half.sin();
                let mid = [half.cos() * (far - r), half.sin() * (far - r)];
                ProfileSegment::Arc { a: q0, mid, b: q1 }
            }
        };
        let profile = Profile {
            loops: vec![vec![line([0.0, 0.0], q0), last, line(q1, [0.0, 0.0])]],
        };
        let along = if normal.dot(p.t) > 0.0 { b - a } else { a - b };
        Ok(Some((
            Solid::extrude_profile(&profile, origin, normal, d0, along)?,
            area,
        )))
    }

    /// Whether the volume changed by something else than the corner along these edges; `false` when one of them is not a straight edge between flat faces.
    pub(crate) fn differs_from_the_corner(
        &self,
        edges: &[EdgeId],
        corner: Corner,
        after: &Solid,
    ) -> Result<bool> {
        let all = self.straight_edges(Some(edges))?;
        if edges.is_empty() || all.len() != edges.len() {
            return Ok(false);
        }
        let mut sum = 0.0;
        for p in &all {
            sum += section(p, corner).2 * (p.to - p.from) * if p.convex { -1.0 } else { 1.0 };
        }
        let change = after.volume()? - self.volume()?;
        Ok((change - sum).abs() > 1e-6 * sum.abs() + 1e-9 * self.volume()?.abs() + 1e-9)
    }

    /// Whether a round or a chamfer of these edges changed the body the wrong way: along outer edges only it takes material away, along inner edges only it adds some. Such a result was valid
    /// and closed and had grown by a round of an outer edge (R4-2).
    pub(crate) fn blend_went_wrong(&self, edges: &[EdgeId], after: &Solid) -> Result<bool> {
        let sharp = self.sharp_two_faced()?;
        let sides: Vec<bool> = edges
            .iter()
            .filter_map(|e| sharp.iter().find(|s| s.0 == *e).map(|s| s.2))
            .collect();
        let (Some(first), true) = (sides.first(), sides.len() == edges.len()) else {
            return Ok(false);
        };
        if sides.iter().any(|s| s != first) {
            return Ok(false);
        }
        let (a, b) = (self.volume()?, after.volume()?);
        let tol = 1e-7 * a.abs() + 1e-6;
        Ok(if *first { b > a + tol } else { b < a - tol })
    }
}

/// Whether two ways changed the volume `before` by the same amount.
pub(crate) fn same_volume(before: f64, a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * (a - before).abs() + 1e-6
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Picking of edges (solids) and shapes (sketches) by distance to the cursor in screen space.

use super::*;
use crate::sketchmode::SnapLabel;
use rolidium_doc::rolidium_sketch::{EntityId, PlaneDef};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Obj {
    Entity(SketchId, EntityId),
    Edge(BodyId, u32),
    Curve(rolidium_doc::CurveId),
}

/// Sorts candidates `(sort key, distance, object, point)` so the one to take first is at the front.
pub(super) fn rank_candidates(found: &mut [(f32, f32, Obj, Vec3)]) {
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
}

/// The index to take for a click at `pointer` among `len` candidates: the first one, and when the same place (within 3 pixels) is
/// clicked again, the one after the previously taken.
pub(super) fn cycle_index(previous: Option<(Pos2, usize)>, pointer: Pos2, len: usize) -> usize {
    match previous {
        Some((p, i)) if len > 0 && (p - pointer).length() <= 3.0 => (i + 1) % len,
        _ => 0,
    }
}

pub(super) fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let l2 = ab.length_sq();
    let t = if l2 < 1e-9 {
        0.0
    } else {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    };
    let q = a + ab * t;
    ((p - q).length(), t)
}

/// The point where the ray meets a face of a mesh, and the (outward) normal of the surface there.
pub(super) fn ray_mesh_face_hit(
    m: &rolidium_kernel::Mesh,
    face: u32,
    o: Vec3,
    d: Vec3,
) -> Option<(DVec3, DVec3)> {
    let mut best: Option<(f32, DVec3)> = None;
    for (t, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        if m.tri_face.get(t) != Some(&face) {
            continue;
        }
        let p = |i: u32| m.positions[i as usize];
        if let Some(h) = ray_triangle(o, d, p(tri[0]), p(tri[1]), p(tri[2])) {
            if best.is_none_or(|(b, _)| h < b) {
                let n =
                    (m.normals[tri[0] as usize] + m.normals[tri[1] as usize] + m.normals[tri[2] as usize])
                        .normalize_or_zero();
                best = Some((h, n.as_dvec3()));
            }
        }
    }
    best.map(|(h, n)| ((o + d * h).as_dvec3(), n))
}

/// The nearest hit of the ray with a mesh that is seen: a hit on the side that the section cuts away does not count, the ray goes on behind it.
pub(super) fn first_visible_hit(
    mesh: &rolidium_kernel::Mesh,
    bvh: Option<&super::pickcache::Bvh>,
    o: Vec3,
    d: Vec3,
    clip: Option<[f32; 4]>,
) -> Option<(f32, usize)> {
    let mut start = 0.0f32;
    for _ in 0..16 {
        let from = o + d * start;
        let hit = match bvh {
            Some(b) => b.nearest(from, d),
            None => {
                let mut near: Option<(f32, usize)> = None;
                for (t, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                    let q = |i: u32| mesh.positions[i as usize];
                    if let Some(h) = ray_triangle(from, d, q(tri[0]), q(tri[1]), q(tri[2])) {
                        if near.is_none_or(|b| h < b.0) {
                            near = Some((h, t));
                        }
                    }
                }
                near
            }
        };
        let (h, t) = hit?;
        let at = from + d * h;
        let cut = clip.is_some_and(|c| c[0] * at.x + c[1] * at.y + c[2] * at.z + c[3] < 0.0);
        if !cut {
            return Some((start + h, t));
        }
        start += h + 1e-3;
    }
    None
}

/// Möller–Trumbore: distance along the ray to the triangle, if hit. The barycentric coordinates may be a hair outside the triangle (`SLACK`): the same
/// number is computed from two triangles that share an edge with different rounding, and with none the ray that meets the shared edge fell through
/// between them (to the face behind, or to nothing): a face looked like going out for a pixel. A ray that hits two triangles takes the nearer one.
pub(super) fn ray_triangle(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    const SLACK: f32 = 2e-5;
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let t = o - a;
    let u = t.dot(p) * inv;
    if !(-SLACK..=1.0 + SLACK).contains(&u) {
        return None;
    }
    let q = t.cross(e1);
    let v = d.dot(q) * inv;
    if v < -SLACK || u + v > 1.0 + SLACK {
        return None;
    }
    let dist = e2.dot(q) * inv;
    (dist > 0.0).then_some(dist)
}

impl App {
    /// The pick ID (body slot and face) of the surface under the point `p` of the window, found now on the processor: the nearest triangle of the shown
    /// meshes (through the hierarchy of boxes when it is ready, else by looking at every triangle). The read-back of the graphics card answers for the
    /// place the pointer was a few frames ago; a click must never use that.
    pub(super) fn cpu_pick_id(&self, p: Pos2, rect: Rect) -> u32 {
        let started = Instant::now();
        let mut used_bvh = false;
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(p, rect), aspect);
        let clip = self.view_clip();
        let hidden = self.hidden_bodies();
        // the nearest thing that is drawn (the first of the bodies and of the preview), the nearest of the preview, and the nearest of a body a tool shows in another form
        let mut best: Option<(f32, usize, usize)> = None;
        let mut preview: Option<f32> = None;
        let mut hid: Option<(f32, usize, usize)> = None;
        for (slot, m) in self.meshes.iter().enumerate() {
            let ready = self.pick_cache.borrow_mut().bvh(m.stamp, &m.mesh);
            let bvh = ready.as_ref().and_then(|s| s.get());
            used_bvh |= bvh.is_some();
            let hit = first_visible_hit(&m.mesh, bvh, o, d, clip);
            let Some((h, t)) = hit else { continue };
            if hidden.contains(&m.id) {
                if hid.is_none_or(|b| h < b.0) {
                    hid = Some((h, slot, t));
                }
            } else if m.id == meshops::PREVIEW_ID {
                preview = Some(preview.map_or(h, |b: f32| b.min(h)));
                if best.is_none_or(|b| h < b.0) {
                    best = Some((h, slot, t));
                }
            } else if best.is_none_or(|b| h < b.0) {
                best = Some((h, slot, t));
            }
        }
        // A body that is hidden because a tool shows a result in its place is picked only where its surface is what is seen: nothing nearer in the scene, and the
        // result in the same place or nearer (a wall that the result has not got, an opening, is not under the pointer).
        if let Some((h, slot, t)) = hid {
            let tol = self.hidden_pick_tolerance();
            let seen = preview.is_none_or(|pv| pv <= h + tol);
            let ordinary = best
                .filter(|b| self.meshes[b.1].id != meshops::PREVIEW_ID)
                .map(|b| b.0);
            if seen && ordinary.is_none_or(|o| o >= h - 1e-4) {
                best = Some((h, slot, t));
            }
        }
        let n = self.pick_stats.get().2 + 1;
        self.pick_stats
            .set((started.elapsed().as_secs_f32() * 1000.0, used_bvh, n));
        match best {
            Some((_, slot, t)) => {
                let face = self.meshes[slot].mesh.tri_face.get(t).copied().unwrap_or(0);
                rolidium_render::encode_pick(slot as u32, face)
            }
            None => ID_NONE,
        }
    }

    /// Nearest edge or sketch shape within a few pixels of the pointer.
    /// `edges`/`entities` select which kinds may be picked.
    pub(super) fn pick_object(&self, pointer: Pos2, rect: Rect, edges: bool, entities: bool) -> Option<Obj> {
        self.pick_object_d(pointer, rect, edges, entities).map(|(o, _)| o)
    }

    /// Like [`Self::pick_object`], also giving the distance to the object in pixels.
    pub(super) fn pick_object_d(
        &self,
        pointer: Pos2,
        rect: Rect,
        edges: bool,
        entities: bool,
    ) -> Option<(Obj, f32)> {
        self.pick_candidates(pointer, rect, edges, entities)
            .into_iter()
            .next()
    }

    /// Everything close to the pointer, the one to take first at the front. A curve or a sketch shape wins over a body edge
    /// lying in the same place (it is what the person drew; the edge of a body is always there), so the sort uses the
    /// distance in pixels minus a few pixels for them. Clicking the same place again takes the next one
    /// ([`Self::pick_cycled`]).
    pub(super) fn pick_candidates(
        &self,
        pointer: Pos2,
        rect: Rect,
        edges: bool,
        entities: bool,
    ) -> Vec<(Obj, f32)> {
        self.pick_candidates_at(pointer, rect, edges, entities)
            .into_iter()
            .map(|(o, d, _)| (o, d))
            .collect()
    }

    /// [`Self::pick_candidates`] with the point of a body edge nearest to the pointer (zero for the others): the Pull compares its depth with the sketch
    /// under the pointer (D178).
    pub(super) fn pick_candidates_at(
        &self,
        pointer: Pos2,
        rect: Rect,
        edges: bool,
        entities: bool,
    ) -> Vec<(Obj, f32, Vec3)> {
        const DRAWN_BONUS: f32 = 4.0;
        let near = |pts: &mut dyn Iterator<Item = (Option<Pos2>, Option<Pos2>)>,
                    limit: f32|
         -> Option<(f32, f32, usize)> {
            let mut best: Option<(f32, f32, usize)> = None;
            for (i, (a, b)) in pts.enumerate() {
                if let (Some(a), Some(b)) = (a, b) {
                    let (d, t) = dist_to_segment(pointer, a, b);
                    if d <= limit && best.is_none_or(|(bd, _, _)| d < bd) {
                        best = Some((d, t, i));
                    }
                }
            }
            best
        };
        // the strips of a wing are a few pixels wide and have an edge between each two: while the analysis is set up a click takes the face unless it is on the edge
        let edge_px = if self.analysis.panel_open { 2.5 } else { 6.0 };
        // (sort key, distance, object, point on a body edge)
        let mut found: Vec<(f32, f32, Obj, Vec3)> = Vec::new();
        if entities {
            for s in self.doc.sketches().iter().filter(|s| s.visible) {
                for (id, e) in s.sketch.entities() {
                    let mut best: Option<f32> = None;
                    for pl in e.polylines() {
                        let pts: Vec<Option<Pos2>> = pl
                            .iter()
                            .map(|p| self.project(s.plane.to_3d(*p).as_vec3(), rect))
                            .collect();
                        let mut it = pts.windows(2).map(|w| (w[0], w[1]));
                        if let Some((d, _, _)) = near(&mut it, 7.0) {
                            best = Some(best.map_or(d, |b: f32| b.min(d)));
                        }
                    }
                    if let Some(d) = best {
                        found.push((d - DRAWN_BONUS, d, Obj::Entity(s.id, *id), Vec3::ZERO));
                    }
                }
            }
            for (id, pts) in &self.curve_cache.lines {
                if !self.doc.curve(*id).is_some_and(|c| c.visible) {
                    continue;
                }
                let proj: Vec<Option<Pos2>> = pts.iter().map(|p| self.project(*p, rect)).collect();
                let mut it = proj.windows(2).map(|w| (w[0], w[1]));
                if let Some((d, t, i)) = near(&mut it, 7.0) {
                    if self.curve_point_hidden(pts[i].lerp(pts[i + 1], t)) {
                        continue;
                    }
                    found.push((d - DRAWN_BONUS, d, Obj::Curve(*id), Vec3::ZERO));
                }
            }
        }
        if edges {
            for m in self.meshes.iter() {
                // the boxes of the edges on the screen are made once for a view (the camera and the size of the window), not for every move of the pointer
                let screen = self.edge_screen_boxes(m.stamp, &m.mesh, rect);
                for (e, sb) in m.mesh.edges.iter().zip(screen.iter()) {
                    // an edge whose box is far from the pointer on the screen is not looked at
                    if let Some(b) = sb {
                        if pointer.x < b[0] - 8.0
                            || pointer.x > b[2] + 8.0
                            || pointer.y < b[1] - 8.0
                            || pointer.y > b[3] + 8.0
                        {
                            continue;
                        }
                    }
                    let proj: Vec<Option<Pos2>> = e.points.iter().map(|p| self.project(*p, rect)).collect();
                    let mut it = proj.windows(2).map(|w| (w[0], w[1]));
                    if let Some((d, t, i)) = near(&mut it, edge_px) {
                        let pt = e.points[i].lerp(e.points[i + 1], t);
                        found.push((d, d, Obj::Edge(m.id, e.edge.0), pt));
                    }
                }
            }
        }
        rank_candidates(&mut found);
        found
            .into_iter()
            .filter(|(_, _, o, p)| !matches!(o, Obj::Edge(..)) || !self.edge_point_hidden(*p, pointer, rect))
            .map(|(_, d, o, p)| (o, d, p))
            .collect()
    }

    /// The candidate to take for a click: the first one, and when the same place is clicked again, the next one.
    pub(super) fn pick_cycled(
        &mut self,
        pointer: Pos2,
        rect: Rect,
        edges: bool,
        entities: bool,
    ) -> Option<Obj> {
        let c = self.pick_candidates(pointer, rect, edges, entities);
        if c.is_empty() {
            self.pick_cycle = None;
            return None;
        }
        let next = cycle_index(self.pick_cycle, pointer, c.len());
        self.pick_cycle = Some((pointer, next));
        Some(c[next].0)
    }

    /// The boxes of the edges of a mesh on the screen (`None`: a corner is not on the screen, the edge is always looked at), for the view the frame is drawn with.
    fn edge_screen_boxes(
        &self,
        stamp: u64,
        mesh: &Arc<rolidium_kernel::Mesh>,
        rect: Rect,
    ) -> Arc<Vec<Option<[f32; 4]>>> {
        let key = (self.camera, rect.size().x.to_bits(), rect.size().y.to_bits());
        if let Some((k, v)) = self.edge_screen.borrow().get(&stamp) {
            if *k == key {
                return v.clone();
            }
        }
        let boxes = self.pick_cache.borrow_mut().edge_boxes(stamp, mesh);
        let v: Vec<Option<[f32; 4]>> = boxes
            .iter()
            .map(|(lo, hi)| {
                let (mut min, mut max) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
                for i in 0..8 {
                    let c = Vec3::new(
                        if i & 1 == 0 { lo.x } else { hi.x },
                        if i & 2 == 0 { lo.y } else { hi.y },
                        if i & 4 == 0 { lo.z } else { hi.z },
                    );
                    let p = self.project(c, rect)?;
                    min = Pos2::new(min.x.min(p.x), min.y.min(p.y));
                    max = Pos2::new(max.x.max(p.x), max.y.max(p.y));
                }
                Some([min.x, min.y, max.x, max.y])
            })
            .collect();
        let v = Arc::new(v);
        self.edge_screen.borrow_mut().insert(stamp, (key, v.clone()));
        v
    }

    /// True if a body surface lies between the camera and the point. The triangles of every body are searched through a hierarchy of boxes
    /// that is made once per mesh on another thread; while it is not ready nothing is taken for hidden.
    fn edge_point_hidden(&self, point: Vec3, _pointer: Pos2, _rect: Rect) -> bool {
        self.hidden_by(point, |_| true)
    }

    /// A curve behind a body is not taken through it by a plain click (R4-2): a click on a threaded tube took the helix inside it instead of the face. A tool that works with curves (the
    /// path of a sweep often lies in the body it is swept around) still finds it, and so does a click through a body that is drawn as see-through or cut by the section.
    fn curve_point_hidden(&self, point: Vec3) -> bool {
        self.tool == Tool::Select
            && self.sk.is_none()
            && !self.xray
            && !self.section.on
            && self.hidden_by(point, |b| !self.xray_bodies.contains(&b))
    }

    fn hidden_by(&self, point: Vec3, counts: impl Fn(BodyId) -> bool) -> bool {
        let eye = self.camera.eye();
        let to = point - eye;
        let dist = to.length();
        if dist < 1e-9 {
            return false;
        }
        let dir = to / dist;
        let eps = dist * 1e-3 + 0.05;
        for m in self.meshes.iter().filter(|m| counts(m.id)) {
            let ready = self.pick_cache.borrow_mut().bvh(m.stamp, &m.mesh);
            if let Some(slot) = ready {
                if slot.get().is_some_and(|b| b.hit_before(eye, dir, dist - eps)) {
                    return true;
                }
            }
        }
        false
    }

    /// Edges (besides `edges`) that a round or chamfer of `edges` also treats: the kernel always follows
    /// edges that continue each other tangentially. Cached per document revision.
    /// Do the edges lie where another, separate body touches this one (a joint of two bodies that are not combined)?
    pub(super) fn edges_at_body_joint(&self, body: BodyId, edges: &[u32]) -> bool {
        let key = (self.doc.revision(), body, edges.to_vec());
        if let Some((k, v)) = &*self.joint_cache.borrow() {
            if *k == key {
                return *v;
            }
        }
        // asked on a thread of its own (a model of hundreds of bodies needs seconds for the distances; the window must not wait for them): until the answer comes it is "no"
        if !self.joint_pending.borrow_mut().insert(key.clone()) {
            return false;
        }
        let mids: Vec<DVec3> = edges
            .iter()
            .filter_map(|e| self.edge_polyline(body, *e))
            .map(|pl| pl[pl.len() / 2].as_dvec3())
            .collect();
        let others: Vec<rolidium_kernel::Solid> = self
            .doc
            .bodies()
            .iter()
            .filter(|b| b.id != body && b.visible)
            .map(|b| b.solid.clone())
            .collect();
        let inbox = self.joint_inbox.clone();
        let ctx = self.egui_ctx.clone();
        let k = key;
        let _ = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
            let found = body_joint_at(&mids, &others);
            if let Ok(mut g) = inbox.lock() {
                g.push((k, found));
            }
            ctx.request_repaint();
        });
        false
    }

    pub(super) fn chain_extra(&self, body: BodyId, edges: &[u32]) -> Vec<u32> {
        let key = (self.doc.revision(), body, edges.to_vec(), self.edge_chamfer);
        if let Some(v) = self.chain_cache.borrow().get(&key) {
            return v.clone();
        }
        let Some(b) = self.doc.body(body) else {
            return Vec::new();
        };
        let (solid, features, chamfer, edges_v) = (
            b.solid.clone(),
            b.features.clone(),
            self.edge_chamfer,
            edges.to_vec(),
        );
        // a body of many faces: the kernel needs seconds for it, so it is asked on a thread of its own and the answer is drawn when it comes (nothing extra is
        // shown until then); a small body is answered at once
        if solid.face_count() > 300 {
            if self.chain_pending.borrow_mut().insert(key.clone()) {
                let inbox = self.chain_inbox.clone();
                let ctx = self.egui_ctx.clone();
                let k = key.clone();
                let _ = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
                    let extra = chain_extra_of(&solid, &features, &edges_v, chamfer);
                    if let Ok(mut g) = inbox.lock() {
                        g.push((k, extra));
                    }
                    ctx.request_repaint();
                });
            }
            return Vec::new();
        }
        let extra = chain_extra_of(&solid, &features, &edges_v, chamfer);
        let mut c = self.chain_cache.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.insert(key, extra.clone());
        extra
    }

    /// Aids for placing a sketch point: points of 3D features projected into the plane, mirrored helper
    /// points, guide lines, extensions, crossings, parallel/perpendicular. `base` is the plain snap.
    pub(super) fn apply_aids(
        &mut self,
        base: Snap,
        raw: DVec2,
        mpp: f64,
        pointer: Option<Pos2>,
        rect: Rect,
        points: &[(DVec2, SnapKind)],
    ) -> Snap {
        use crate::sketchguides::{guided_snap, GuideInput};
        let Some(sm) = &self.sk else { return base };
        let plane = sm.plane;
        // lines and reference points of the sketch and the face
        let mut segments: Vec<(DVec2, DVec2)> = sm.outline.clone();
        let mut centres: Vec<DVec2> = Vec::new();
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible && s.plane.same_plane(&plane) && s.target == sm.body)
        {
            for (_, e) in s.sketch.entities() {
                match *e {
                    Entity::Line { a, b } | Entity::Axis { a, b } => segments.push((a, b)),
                    Entity::Rect { a, b } => {
                        let c = Entity::rect_corners(a, b);
                        for i in 0..4 {
                            segments.push((c[i], c[(i + 1) % 4]));
                        }
                        centres.push((a + b) * 0.5);
                    }
                    Entity::Circle { center, .. } | Entity::Arc { center, .. } => centres.push(center),
                }
            }
        }
        let mut refs: Vec<DVec2> = points.iter().map(|(p, _)| *p).collect();
        refs.extend(sm.corners.iter().copied());
        // the first point of the shape being drawn: a guide from it lines the next point up with it (D175)
        refs.extend(sm.drawing.as_ref().map(|d| d.start));
        // projections of the vertices of all bodies
        let mut n3 = 0;
        for m in self.meshes.iter() {
            for e in &m.mesh.edges {
                for p in [e.points.first(), e.points.last()].into_iter().flatten() {
                    if n3 < 4000 {
                        refs.push(plane.to_2d(p.as_dvec3()));
                        n3 += 1;
                    }
                }
            }
        }
        // mirrored helper points of a rectangular face
        let helpers = match crate::sketchguides::symmetry_axes(&sm.outline) {
            Some((c, fx, fy)) => crate::sketchguides::mirrored_over(&centres, c, fx, fy),
            None => Vec::new(),
        };
        let line_start = sm
            .drawing
            .as_ref()
            .filter(|_| sm.tool == SkTool::Line)
            .map(|d| d.start);
        let mut result = base;
        let mut guides = Vec::new();
        let mut real3d = None;
        let keep = matches!(
            base.label,
            SnapLabel::Endpoint
                | SnapLabel::Midpoint
                | SnapLabel::Center
                | SnapLabel::EdgeCentre
                | SnapLabel::EdgeRadius
                | SnapLabel::FaceVertex
                | SnapLabel::Quadrant
                | SnapLabel::Intersection
                | SnapLabel::Perpendicular
                | SnapLabel::Tangent
                | SnapLabel::OnCurve
        );
        if let Some(g) = guided_snap(&GuideInput {
            raw,
            mm_per_px: mpp,
            refs: &refs,
            segments: &segments,
            line_start,
            helpers: &helpers,
        }) {
            if !keep {
                // one guide along X or Y fixes one coordinate; the other one keeps the grid when the grid holds (a circle drawn level from its centre keeps a
                // radius on the grid, D175)
                let mut pos = g.pos;
                if let ([(a, b)], SnapLabel::Alignment, SnapLabel::Grid) =
                    (g.guides.as_slice(), g.label, base.label)
                {
                    if (a.x - b.x).abs() < 1e-12 {
                        pos.y = base.pos.y;
                    } else if (a.y - b.y).abs() < 1e-12 {
                        pos.x = base.pos.x;
                    }
                }
                result = Snap {
                    pos,
                    label: g.label,
                    horizontal: false,
                    vertical: false,
                };
                guides = g.guides;
                if let [(_, b)] = guides.as_mut_slice() {
                    *b = pos;
                }
            }
        }
        // an arc that continues a line or an arc tangentially
        if let (SkTool::Arc, Some(d)) = (sm.tool, sm.drawing.as_ref()) {
            if let Some(end) = sm.arc_end {
                let ents: Vec<Entity> = self
                    .doc
                    .sketches()
                    .iter()
                    .filter(|s| s.visible && s.plane.same_plane(&plane) && s.target == sm.body)
                    .flat_map(|s| s.sketch.entities().iter().map(|(_, e)| *e))
                    .collect();
                for t in crate::sketchguides::tangent_dirs(d.start, &ents) {
                    if let Some(m) = crate::sketchguides::tangent_arc_mid(d.start, t, end) {
                        if m.distance(raw) <= 12.0 * mpp {
                            result = Snap {
                                pos: m,
                                label: SnapLabel::Tangent,
                                horizontal: false,
                                vertical: false,
                            };
                            guides.clear();
                        }
                    }
                }
            }
        }
        // a 3D feature under the cursor wins over everything
        if let Some((p2, label, p3)) = pointer.and_then(|p| self.feature3d_snap(p, rect, &plane)) {
            result = Snap {
                pos: p2,
                label,
                horizontal: false,
                vertical: false,
            };
            real3d = Some(p3);
            guides.clear();
        }
        // the radius of a circle whose centre lies on the axis of a round edge: the exact radius of the edge when the pointer is within 8 px of it (D178; Ctrl turns
        // off the grid only, this stays)
        if let Some(sm) = &self.sk {
            if let (SkTool::Circle, Some(d)) = (sm.tool, sm.drawing.as_ref()) {
                let r = result.pos.distance(d.start);
                let centres = self.round_centres(&plane);
                if let Some(re) = rolidium_doc::align::edge_radius_at(d.start, r, &centres, 8.0 * mpp) {
                    let dir = (result.pos - d.start).try_normalize().unwrap_or(DVec2::X);
                    result = Snap {
                        pos: d.start + dir * re,
                        label: SnapLabel::EdgeRadius,
                        horizontal: false,
                        vertical: false,
                    };
                    real3d = None;
                    guides.clear();
                }
            }
        }
        // reference of the distance fields: the last point snapped to, else the nearest face vertex
        let is_point = matches!(
            result.label,
            SnapLabel::Endpoint
                | SnapLabel::Midpoint
                | SnapLabel::Center
                | SnapLabel::FaceVertex
                | SnapLabel::Vertex3D
                | SnapLabel::Mid3D
                | SnapLabel::Center3D
                | SnapLabel::EdgeCentre
        );
        if let Some(sm) = &mut self.sk {
            sm.helpers = helpers;
            sm.guides = guides;
            sm.real3d = real3d;
            if is_point {
                sm.ref_point = Some(result.pos);
            } else if sm.ref_point.is_none() {
                sm.ref_point = sm
                    .corners
                    .iter()
                    .min_by(|a, b| a.distance(raw).total_cmp(&b.distance(raw)))
                    .copied();
            }
        }
        result
    }

    /// The exact centres that the axes of the round faces of the visible bodies give in `plane` (axes square to it), with the radii of the cylinders of each
    /// axis (D178: from the surfaces of the kernel kept with the meshes, no call of the kernel).
    pub(super) fn round_centres(&self, plane: &PlaneDef) -> Vec<rolidium_doc::align::Centre> {
        use rolidium_doc::align::RoundAxis;
        let mut axes: Vec<RoundAxis> = Vec::new();
        for m in self.meshes.iter() {
            if !self.doc.body(m.id).is_some_and(|b| b.visible) {
                continue;
            }
            for f in m.faces.iter() {
                let radius = match f.kind {
                    FaceKind::Cylinder => Some(f.radius),
                    FaceKind::Cone | FaceKind::Torus => None,
                    _ => continue,
                };
                if f.normal.length_squared() < 0.5 {
                    continue;
                }
                let a = RoundAxis {
                    point: f.origin,
                    axis: f.normal.normalize(),
                    radius,
                };
                if !axes.contains(&a) {
                    axes.push(a);
                }
            }
        }
        rolidium_doc::align::centres_in_plane(&axes, plane)
    }

    /// The exact centre of a round edge near `c` (a centre fitted to the points of its mesh, in the plane): the axis of a round face within 0.05 mm (D178: a
    /// centre 0.01 mm off made faces that nearly touch).
    pub(super) fn exact_round_centre(&self, c: DVec2, r: f64, plane: &PlaneDef) -> Option<DVec2> {
        rolidium_doc::align::snap_circle(c, r, &self.round_centres(plane), rolidium_doc::align::NEAR)
            .map(|x| x.0)
    }

    /// The points of the visible bodies that a sketch on `plane` snaps to as its own points (D175): the centre of every round edge that lies in the plane or whose axis
    /// is square to it (projected: the circle of the far end of a cylinder has its centre on the axis too), and the vertices and the middles of the straight edges that lie
    /// in the plane. The centres are put on the exact axis of a round face when one passes there (the points of the mesh are single precision). Kept while the meshes
    /// and the plane stay.
    pub(super) fn body_points_in_plane(&self, plane: &PlaneDef) -> Vec<(DVec2, SnapKind)> {
        let stamp = self
            .meshes
            .iter()
            .filter(|m| self.doc.body(m.id).is_none_or(|b| b.visible))
            .fold(0u64, |a, m| a.wrapping_mul(31).wrapping_add(m.stamp));
        let key = [
            plane.origin.x.to_bits(),
            plane.origin.y.to_bits(),
            plane.origin.z.to_bits(),
            plane.normal.x.to_bits(),
            plane.normal.y.to_bits(),
            plane.x_dir.x.to_bits()
                ^ plane.x_dir.y.to_bits().rotate_left(1)
                ^ plane.normal.z.to_bits().rotate_left(2),
        ];
        if let Some((st, k, v)) = &*self.body_points_cache.borrow() {
            if *st == stamp && *k == key {
                return v.clone();
            }
        }
        let n = plane.normal.normalize();
        let off = |p: DVec3| (p - plane.origin).dot(n);
        let mut out: Vec<(DVec2, SnapKind)> = Vec::new();
        let push = |p: DVec3, k: SnapKind, out: &mut Vec<(DVec2, SnapKind)>| {
            let q = plane.to_2d(p);
            if !out.iter().any(|(o, kk)| *kk == k && o.distance(q) < 1e-6) {
                out.push((q, k));
            }
        };
        for m in self.meshes.iter() {
            if !self.doc.body(m.id).is_none_or(|b| b.visible) {
                continue;
            }
            for e in &m.mesh.edges {
                let pts = &e.points;
                if pts.len() < 2 {
                    continue;
                }
                let tol = 1e-3;
                let flat = pts.iter().all(|p| off(p.as_dvec3()).abs() < tol);
                // a circle: its centre, when it lies in the plane or its axis is square to the plane
                if pts.len() >= 8 {
                    let k = pts.len();
                    let closed = (pts[0] - pts[k - 1]).length() < 1e-3;
                    let idx = if closed {
                        [0, k / 3, 2 * k / 3]
                    } else {
                        [0, k / 2, k - 1]
                    };
                    let f = |p: Vec3| [p.x as f64, p.y as f64, p.z as f64];
                    if let Some(c) =
                        crate::sketchguides::circle_centre(f(pts[idx[0]]), f(pts[idx[1]]), f(pts[idx[2]]))
                    {
                        let c = DVec3::new(c[0], c[1], c[2]);
                        let r0 = (pts[idx[0]].as_dvec3() - c).length();
                        let axis = (pts[idx[1]] - pts[idx[0]])
                            .as_dvec3()
                            .cross((pts[idx[2]] - pts[idx[0]]).as_dvec3())
                            .normalize_or_zero();
                        if r0 > 1e-3
                            && axis.dot(n).abs() > 1.0 - 1e-6
                            && pts
                                .iter()
                                .all(|p| ((p.as_dvec3() - c).length() - r0).abs() < r0 * 0.01 + 1e-3)
                        {
                            // the exact centre: on the axis of the round face of the edge (D178), projected along the normal of the plane
                            let c2 = plane.to_2d(c - n * off(c));
                            match self.exact_round_centre(c2, r0, plane) {
                                Some(e) => {
                                    if !out.iter().any(|(o, _)| o.distance(e) < 1e-9) {
                                        out.push((e, SnapKind::EdgeCentre));
                                    }
                                }
                                None => {
                                    let c = self.onto_round_axis(c, n, 1e-3 * r0.max(1.0));
                                    push(c - n * off(c), SnapKind::Center, &mut out);
                                }
                            }
                            continue;
                        }
                    }
                }
                if !flat {
                    continue;
                }
                let (a, b) = (pts[0].as_dvec3(), pts[pts.len() - 1].as_dvec3());
                push(a, SnapKind::Endpoint, &mut out);
                push(b, SnapKind::Endpoint, &mut out);
                let ab = (b - a).normalize_or_zero();
                let straight =
                    ab.length() > 0.5 && pts.iter().all(|p| (p.as_dvec3() - a).cross(ab).length() < 1e-3);
                if straight {
                    push((a + b) * 0.5, SnapKind::Midpoint, &mut out);
                }
            }
        }
        *self.body_points_cache.borrow_mut() = Some((stamp, key, out.clone()));
        out
    }

    /// The vertex, edge midpoint, circle centre or point on an edge (at grid steps) of any body that the
    /// cursor is over in the 3D view, projected into the sketch plane.
    pub(super) fn feature3d_snap(
        &self,
        pointer: Pos2,
        rect: Rect,
        plane: &PlaneDef,
    ) -> Option<(DVec2, SnapLabel, Vec3)> {
        let mut best: Option<(f32, SnapLabel, Vec3)> = None;
        let mut on_edge: Option<(f32, Vec3)> = None;
        let step = self.settings.grid_step as f32;
        for m in self.meshes.iter() {
            for e in &m.mesh.edges {
                let pts = &e.points;
                if pts.len() < 2 {
                    continue;
                }
                let mut cands: Vec<(Vec3, SnapLabel)> = vec![
                    (pts[0], SnapLabel::Vertex3D),
                    (pts[pts.len() - 1], SnapLabel::Vertex3D),
                ];
                // arc length position of the middle
                let total: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                let mut acc = 0.0;
                let mut mid = pts[0];
                for w in pts.windows(2) {
                    let l = (w[1] - w[0]).length();
                    if acc + l >= total * 0.5 {
                        mid = w[0].lerp(w[1], ((total * 0.5 - acc) / l.max(1e-9)).clamp(0.0, 1.0));
                        break;
                    }
                    acc += l;
                }
                cands.push((mid, SnapLabel::Mid3D));
                // circular edge: its centre
                if pts.len() >= 8 {
                    let n = pts.len();
                    let closed = (pts[0] - pts[n - 1]).length() < 1e-3;
                    let idx = if closed {
                        [0, n / 3, 2 * n / 3]
                    } else {
                        [0, n / 2, n - 1]
                    };
                    let f = |p: Vec3| [p.x as f64, p.y as f64, p.z as f64];
                    if let Some(c) =
                        crate::sketchguides::circle_centre(f(pts[idx[0]]), f(pts[idx[1]]), f(pts[idx[2]]))
                    {
                        let c = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32);
                        let r0 = (pts[idx[0]] - c).length();
                        if r0 > 1e-3
                            && pts
                                .iter()
                                .all(|p| ((*p - c).length() - r0).abs() < r0 * 0.01 + 1e-3)
                        {
                            cands.push((c, SnapLabel::Center3D));
                        }
                    }
                }
                for (p, label) in cands {
                    if let Some(sp) = self.project(p, rect) {
                        let d = (sp - pointer).length();
                        if d <= 10.0 && best.is_none_or(|(bd, _, _)| d < bd) {
                            best = Some((d, label, p));
                        }
                    }
                }
                // a point on the edge, at grid steps from its start
                let mut s = 0.0;
                for w in pts.windows(2) {
                    let (Some(a), Some(b)) = (self.project(w[0], rect), self.project(w[1], rect)) else {
                        s += (w[1] - w[0]).length();
                        continue;
                    };
                    let (d, t) = dist_to_segment(pointer, a, b);
                    if d <= 6.0 && on_edge.is_none_or(|(bd, _)| d < bd) {
                        let seg = (w[1] - w[0]).length();
                        let along = s + seg * t;
                        let q = if step > 0.0 {
                            ((along / step).round() * step).clamp(0.0, total)
                        } else {
                            along
                        };
                        // walk back to the point at arc length q
                        let mut acc = 0.0;
                        let mut p = pts[0];
                        for ww in pts.windows(2) {
                            let l = (ww[1] - ww[0]).length();
                            if acc + l >= q {
                                p = ww[0].lerp(ww[1], ((q - acc) / l.max(1e-9)).clamp(0.0, 1.0));
                                break;
                            }
                            acc += l;
                            p = ww[1];
                        }
                        on_edge = Some((d, p));
                    }
                    s += (w[1] - w[0]).length();
                }
            }
        }
        let (label, p3) = match (best, on_edge) {
            (Some((_, l, p)), _) => (l, p),
            (None, Some((_, p))) => (SnapLabel::Edge3D, p),
            _ => return None,
        };
        if self.point_hidden(p3) {
            return None;
        }
        // points in the sketch plane itself are covered by the ordinary snaps
        if (p3.as_dvec3() - plane.origin).dot(plane.normal).abs() < 1e-4 {
            return None;
        }
        // the centre of a round edge whose axis is square to the plane: the exact one, on the axis of its round face (D178: the centre fitted to the points of
        // the mesh, single precision, was up to a hundredth of a millimetre off and won over every other snap)
        if label == SnapLabel::Center3D {
            let c2 = plane.to_2d(p3.as_dvec3());
            if let Some(e) = self.exact_round_centre(c2, 0.0, plane) {
                return Some((e, SnapLabel::EdgeCentre, p3));
            }
        }
        Some((plane.to_2d(p3.as_dvec3()), label, p3))
    }

    pub(super) fn point_hidden(&self, p: Vec3) -> bool {
        self.edge_point_hidden(p, Pos2::ZERO, Rect::NOTHING)
    }

    /// Where a ray meets the triangles of one face (nearest hit).
    pub(super) fn ray_face_point(&self, body: BodyId, face: u32, o: Vec3, d: Vec3) -> Option<DVec3> {
        let m = self.entry(body)?;
        let mut best: Option<f32> = None;
        for (t, tri) in m.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            if m.mesh.tri_face.get(t) != Some(&face) {
                continue;
            }
            let p = |i: u32| m.mesh.positions[i as usize];
            if let Some(h) = ray_triangle(o, d, p(tri[0]), p(tri[1]), p(tri[2])) {
                if best.is_none_or(|b| h < b) {
                    best = Some(h);
                }
            }
        }
        best.map(|h| (o + d * h).as_dvec3())
    }

    /// The point where the ray meets a face, and the (outward) normal of the surface there.
    pub(super) fn ray_face_hit(&self, body: BodyId, face: u32, o: Vec3, d: Vec3) -> Option<(DVec3, DVec3)> {
        ray_mesh_face_hit(&self.entry(body)?.mesh, face, o, d)
    }

    pub(super) fn edge_polyline(&self, body: BodyId, edge: u32) -> Option<&[Vec3]> {
        self.entry(body)?
            .mesh
            .edges
            .iter()
            .find(|e| e.edge.0 == edge)
            .map(|e| &e.points[..])
    }

    pub(super) fn clear_selection(&mut self) {
        // a new selection shows the panel of its sizes again, also when the panel was closed for the one before
        self.reopen_dim_panel();
        self.selection.clear();
        self.region_sel = None;
        self.entity_sel = None;
        self.edge_sel.clear();
        self.body_sel = None;
        self.sketch_sel = None;
        self.curve_sel = None;
        self.move_curves.clear();
        self.region_multi.clear();
        self.entity_multi.clear();
        self.sel_order.clear();
        self.move_sel.clear();
        self.layers_changed = true;
    }
}

/// The edges that a round or chamfer of `edges` treats too (the kernel follows edges that continue each other tangentially).
/// Whether another body of `others` touches one of the points `mids`: the boxes of the bodies tell which ones are near enough to be measured exactly.
fn body_joint_at(mids: &[DVec3], others: &[rolidium_kernel::Solid]) -> bool {
    let tol = DVec3::splat(2e-3);
    for mid in mids {
        let Ok(probe) = rolidium_kernel::Solid::cuboid(*mid - DVec3::splat(1e-3), *mid + DVec3::splat(1e-3))
        else {
            continue;
        };
        for o in others {
            let near = o
                .bounding_box()
                .map(|(lo, hi)| (*mid + tol).cmpge(lo).all() && (*mid - tol).cmple(hi).all())
                .unwrap_or(true);
            if near && o.distance_to(&probe).is_ok_and(|d| d < 2e-3) {
                return true;
            }
        }
    }
    false
}

fn chain_extra_of(
    solid: &rolidium_kernel::Solid,
    features: &[rolidium_doc::Feature],
    edges: &[u32],
    chamfer: bool,
) -> Vec<u32> {
    let ids: Vec<rolidium_kernel::EdgeId> = edges.iter().map(|e| rolidium_kernel::EdgeId(*e)).collect();
    let inputs: Vec<rolidium_kernel::BlendInput> = features
        .iter()
        .map(|f| rolidium_kernel::BlendInput {
            faces: f.faces.clone(),
            size: f.size,
            chamfer: f.kind == rolidium_doc::BlendKind::Chamfer,
        })
        .collect();
    let combined = solid
        .chain_touches_blends(&inputs, &ids, chamfer)
        .unwrap_or(false);
    // When the chain runs through existing rounds they are redone together with the new one, so the edges beyond them stay sharp: nothing extra to warn about.
    if combined {
        return Vec::new();
    }
    solid
        .blend_chain(&ids, chamfer)
        .map(|v| {
            v.into_iter()
                .map(|e| e.0)
                .filter(|e| !edges.contains(e))
                .collect()
        })
        .unwrap_or_default()
}

impl App {
    /// The answers of the threads that look for the edges a round also treats are taken into the cache (once a frame).
    pub(super) fn take_chain_answers(&mut self) {
        let got: Vec<_> = match self.chain_inbox.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => return,
        };
        let joints: Vec<_> = match self.joint_inbox.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        };
        for (k, v) in joints {
            self.joint_pending.borrow_mut().remove(&k);
            *self.joint_cache.borrow_mut() = Some((k, v));
            self.layers_changed = true;
        }
        if got.is_empty() {
            return;
        }
        let mut c = self.chain_cache.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        for (k, v) in got {
            self.chain_pending.borrow_mut().remove(&k);
            c.insert(k, v);
        }
        drop(c);
        self.layers_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWN_BONUS: f32 = 4.0;

    #[test]
    fn a_drawn_curve_wins_over_a_body_edge_in_the_same_place() {
        // the curve is 3 px from the pointer and the edge 2 px: the curve still comes first (bonus of a few pixels)
        let mut found = vec![
            (2.0, 2.0, Obj::Edge(1, 5), Vec3::ZERO),
            (3.0 - DRAWN_BONUS, 3.0, Obj::Curve(7), Vec3::ZERO),
        ];
        rank_candidates(&mut found);
        assert_eq!(found[0].2, Obj::Curve(7));
        assert_eq!(found[1].2, Obj::Edge(1, 5));
        // an edge that is clearly closer than the curve (curve 7 px away) wins
        let mut found = vec![
            (7.0 - DRAWN_BONUS, 7.0, Obj::Curve(7), Vec3::ZERO),
            (1.0, 1.0, Obj::Edge(1, 5), Vec3::ZERO),
        ];
        rank_candidates(&mut found);
        assert_eq!(found[0].2, Obj::Edge(1, 5));
    }

    #[test]
    fn repeated_clicks_cycle_through_the_candidates() {
        let at = Pos2::new(100.0, 100.0);
        let mut prev = None;
        let mut taken = Vec::new();
        for _ in 0..5 {
            let i = cycle_index(prev, at, 3);
            taken.push(i);
            prev = Some((at, i));
        }
        assert_eq!(taken, vec![0, 1, 2, 0, 1]);
        // a click somewhere else starts again at the first candidate
        assert_eq!(cycle_index(prev, Pos2::new(200.0, 100.0), 3), 0);
        // a click within 3 pixels counts as the same place
        assert_eq!(cycle_index(Some((at, 0)), Pos2::new(102.0, 101.0), 3), 1);
        // nothing to cycle through
        assert_eq!(cycle_index(Some((at, 0)), at, 0), 0);
    }
}

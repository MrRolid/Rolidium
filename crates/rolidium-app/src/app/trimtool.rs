// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Trim tool of the sketch (Z): a click on a line, an arc, a circle or a side of a rectangle removes the piece of it between the nearest crossings; dragging over
//! several shapes removes every piece that was passed over. The preview draws what would disappear in red. The cutting is `rolidium_sketch::trim` (unit tested).
//! The cuts come from all shapes of the sketches of the plane and from the outline of the bodies in it (D171): the edges of their flat faces that lie in the plane
//! and the cut of the bodies by the plane. The outline is not trimmed; what cut at the ends of a removed piece stays in the sketch as a copy of the outline.

use super::*;
use rolidium_doc::rolidium_sketch::trim::{pick_near, trim_at_with};

#[derive(Default)]
pub(super) struct TrimUi {
    pub on: bool,
    /// The button is down (a click or a drag).
    pub down: bool,
    /// What would go now: the piece as points in the plane of the sketch.
    pub preview: Option<Vec<DVec2>>,
    /// The edges of the flat faces of the bodies that lie in the plane of the open sketch, exact, in its coordinates (found when the tool is turned on).
    pub face_edges: Vec<Entity>,
}

/// The exact edges of the flat faces of `solid` that lie in `plane`, as shapes of the plane (lines, arcs, circles; an edge of another curve is left out).
pub(super) fn edges_in_plane(solid: &rolidium_kernel::Solid, plane: &PlaneDef) -> Vec<Entity> {
    let n = plane.normal.normalize();
    let mut out: Vec<Entity> = Vec::new();
    for f in solid.faces().take(2000) {
        let Ok(i) = solid.face_info(f) else { continue };
        if i.kind != FaceKind::Plane
            || i.normal.normalize().dot(n).abs() < 1.0 - 1e-6
            || (i.origin - plane.origin).dot(n).abs() > 1e-5
        {
            continue;
        }
        let Ok(edges) = solid.face_edges(f) else { continue };
        for e in edges {
            let Ok(info) = solid.edge_info(e) else { continue };
            let (a, b) = (plane.to_2d(info.start), plane.to_2d(info.end));
            let ent = match info.kind {
                rolidium_kernel::EdgeKind::Line => Some(Entity::Line { a, b }),
                rolidium_kernel::EdgeKind::Circle => {
                    let Ok((mid, center, _)) = solid.edge_geometry(e) else {
                        continue;
                    };
                    if a.distance(b) < 1e-9 {
                        Some(Entity::Circle {
                            center: plane.to_2d(center),
                            radius: info.radius,
                        })
                    } else {
                        Entity::arc_through(a, plane.to_2d(mid), b)
                    }
                }
                _ => None,
            };
            if let Some(ent) = ent.filter(|e| e.validate().is_ok()) {
                if !out.iter().any(|o| o.same_as(&ent, 1e-7)) {
                    out.push(ent);
                }
            }
        }
    }
    out
}

impl App {
    pub(super) fn toggle_trim(&mut self) {
        if self.sk.is_none() {
            self.set_status("Trim works in a sketch: press K to start one", true);
            return;
        }
        self.trim.on = !self.trim.on;
        self.trim.down = false;
        self.trim.preview = None;
        self.trim.face_edges.clear();
        if self.trim.on {
            self.shapes_cancel();
            self.spline_cancel();
            // the outline of the bodies in the plane: the edges of their flat faces that lie in it (the bodies do not change while the tool is on)
            if let Some(plane) = self.sk.as_ref().map(|sm| sm.plane) {
                let mut all: Vec<Entity> = Vec::new();
                for b in self.doc.bodies().iter().filter(|b| b.visible).take(200) {
                    for e in edges_in_plane(&b.solid, &plane) {
                        if !all.iter().any(|o| o.same_as(&e, 1e-7)) {
                            all.push(e);
                        }
                    }
                }
                self.trim.face_edges = all;
            }
            if let Some(sm) = &mut self.sk {
                sm.set_tool(SkTool::None);
            }
            self.set_status(
                "Trim: click a line, an arc or a circle to remove the piece between the nearest crossings, or drag over several (Z or Esc ends)",
                false,
            );
        }
        self.layers_changed = true;
    }

    /// What cuts a shape of the sketch `sid` besides its own shapes, in its coordinates: the shapes of the other visible sketches of the plane and the outline of the
    /// bodies in the plane (the edges of their flat faces in it and the cut of the bodies by it).
    fn trim_cutters(&self, sid: SketchId) -> Vec<Entity> {
        let (Some(sm), Some(target)) = (self.sk.as_ref(), self.doc.sketch(sid)) else {
            return Vec::new();
        };
        let to = target.plane;
        let mut out: Vec<Entity> = Vec::new();
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.id != sid && s.visible && coplanar(&s.plane, &to))
        {
            for (_, e) in s.sketch.entities() {
                if !e.is_axis() {
                    out.extend(e.between_planes(&s.plane, &to));
                }
            }
        }
        for e in self.trim.face_edges.iter().chain(&self.plane_section.exact) {
            for m in e.between_planes(&sm.plane, &to) {
                if !out.iter().any(|o| o.same_as(&m, 1e-7)) {
                    out.push(m);
                }
            }
        }
        out
    }

    /// The shape under the plane point `at` (within a few pixels) in the sketches on the plane of the open sketch: the sketch, the shape and what a trim would remove.
    fn trim_target(&self, at: DVec2, mpp: f64) -> Option<(SketchId, EntityId, Vec<DVec2>)> {
        let sm = self.sk.as_ref()?;
        let tol = (mpp * 8.0).max(1e-6);
        let mut best: Option<(f64, SketchId, EntityId)> = None;
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible && coplanar(&s.plane, &sm.plane))
        {
            // the point in the coordinates of that sketch (it may lie in the plane with the other normal)
            let at = s.plane.to_2d(sm.plane.to_3d(at));
            if let Some((e, d)) = pick_near(&s.sketch, at, tol) {
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, s.id, e));
                }
            }
        }
        let (_, sid, e) = best?;
        let sd = self.doc.sketch(sid)?;
        let local = sd.plane.to_2d(sm.plane.to_3d(at));
        let (t, _) = trim_at_with(&sd.sketch, e, local, &self.trim_cutters(sid))?;
        // the preview is drawn in the plane of the open sketch
        let removed = t
            .removed
            .iter()
            .map(|p| sm.plane.to_2d(sd.plane.to_3d(*p)))
            .collect();
        Some((sid, e, removed))
    }

    /// The pointer in the plane of the sketch while the tool is on: the preview, and the trim of a click or a drag. Gives true when the tool took the input.
    pub(super) fn trim_input(&mut self, resp: &egui::Response, raw: Option<DVec2>, mpp: f64) -> bool {
        if !self.trim.on {
            return false;
        }
        let Some(at) = raw else {
            self.trim.preview = None;
            return true;
        };
        let target = if resp.hovered() {
            self.trim_target(at, mpp)
        } else {
            None
        };
        let (pressed, down) = resp
            .ctx
            .input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
        if pressed && resp.hovered() {
            self.trim.down = true;
        }
        // (a quick click may be pressed and let go within one slow frame: it trims too)
        if !down && !pressed {
            self.trim.down = false;
        }
        if self.trim.down {
            // the piece under the pointer is removed now (a drag removes every piece it passes over)
            if let Some((sid, e, _)) = &target {
                let cutters = self.trim_cutters(*sid);
                let local = self
                    .doc
                    .sketch(*sid)
                    .zip(self.sk.as_ref())
                    .map_or(at, |(sd, sm)| sd.plane.to_2d(sm.plane.to_3d(at)));
                let outline_before = self.boundary_count(*sid);
                match self.doc.apply(Command::TrimEntity {
                    sketch: *sid,
                    entity: *e,
                    at: local,
                    cutters,
                }) {
                    Ok(_) => {
                        if self.boundary_count(*sid) > outline_before {
                            self.set_status(
                                "Trimmed against the outline of a body: the sketch keeps a copy of that outline as it is now; it closes the regions and is not trimmed",
                                false,
                            );
                        }
                        self.layers_changed = true;
                        self.regions_rev = u64::MAX;
                        self.trim.preview = None;
                        return true;
                    }
                    Err(err) => {
                        self.set_status(err.to_string(), true);
                    }
                }
            }
        }
        let now = target.map(|t| t.2);
        if now != self.trim.preview {
            self.trim.preview = now;
            resp.ctx.request_repaint();
        }
        true
    }

    /// The number of pieces of an outline of a body kept in the sketch.
    fn boundary_count(&self, sid: SketchId) -> usize {
        self.doc.sketch(sid).map_or(0, |s| {
            s.sketch
                .entities()
                .iter()
                .filter(|(i, _)| s.sketch.is_boundary(*i))
                .count()
        })
    }

    /// What a trim would remove, in red, drawn over the sketch.
    pub(super) fn trim_paint(&self, ui: &egui::Ui, rect: Rect) {
        let (Some(pts), Some(sm)) = (&self.trim.preview, &self.sk) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let screen: Vec<Pos2> = pts
            .iter()
            .filter_map(|p| self.project(sm.plane.to_3d(*p).as_vec3(), rect))
            .collect();
        for w in screen.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(4.0, Color32::from_rgb(255, 70, 60)));
        }
    }
}

/// The two planes lie in one plane (with either normal).
pub(super) fn coplanar(a: &PlaneDef, b: &PlaneDef) -> bool {
    let n = b.normal.normalize();
    a.normal.normalize().dot(n).abs() > 1.0 - 1e-9 && (a.origin - b.origin).dot(n).abs() < 1e-6
}

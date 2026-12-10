// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The arrow of a pull (D169): when a flat face or a region of a sketch is selected (tools Select and Pull), an arrow leaves the middle of it in the direction
//! of the pull; a drag that starts on the arrow pulls that face or region (the tool Pull is taken), also where the arrow lies over another face.

use super::*;

/// The length of the arrow on the screen.
const ARROW_PX: f32 = 80.0;

impl App {
    /// What the arrow pulls, where it starts and its direction.
    fn pull_arrow_target(&self) -> Option<(PullKind, Vec3, Vec3)> {
        if !matches!(self.tool, Tool::Pull | Tool::Select)
            || self.pull.is_some()
            || self.sk.is_some()
            || self.helpers_hidden()
            || self.analysis_active()
        {
            return None;
        }
        if let Some((s, i)) = self.region_sel {
            let sk = self.doc.sketch(s)?;
            let r = sk.sketch.regions().into_iter().nth(i)?;
            let tris = r.triangulate(1.0);
            let (mut sum, mut area) = (DVec2::ZERO, 0.0);
            for t in &tris {
                let a = ((t[1] - t[0]).perp_dot(t[2] - t[0]) * 0.5).abs();
                sum += (t[0] + t[1] + t[2]) / 3.0 * a;
                area += a;
            }
            if area <= 0.0 {
                return None;
            }
            let c = sk.plane.to_3d(sum / area).as_vec3();
            return Some((
                PullKind::Region { sketch: s, idx: i },
                c,
                sk.plane.normal.normalize().as_vec3(),
            ));
        }
        // one flat face, or several (the arrow stands on the last one chosen and the drag pulls all of them together: D171)
        let flat = |&(b, f): &(BodyId, u32)| {
            self.entry(b)
                .and_then(|m| m.faces.get(f as usize))
                .is_some_and(|m| m.kind == FaceKind::Plane)
        };
        if let Some(&(b, f)) = self.selection.last().filter(|_| self.selection.iter().all(flat)) {
            let meta = *self.entry(b)?.faces.get(f as usize)?;
            return Some((
                PullKind::Face { body: b, face: f },
                meta.centroid,
                meta.normal.as_vec3().normalize(),
            ));
        }
        None
    }

    /// The arrow on the screen (its start and its tip) and what it pulls.
    fn pull_arrow(&self, rect: Rect) -> Option<(Pos2, Pos2, PullKind)> {
        let (kind, c, n) = self.pull_arrow_target()?;
        let ppm = rect.height() / (2.0 * self.camera.distance * (self.camera.fov_y * 0.5).tan());
        let tip = c + n * (ARROW_PX / ppm.max(1e-6));
        let (a, b) = (self.project(c, rect)?, self.project(tip, rect)?);
        // an arrow that points at the eye is a dot: it is not offered
        ((b - a).length() > 12.0).then_some((a, b, kind))
    }

    /// A drag that starts on the arrow pulls what it belongs to. `true`: the pull started.
    pub(super) fn pull_arrow_begin(&mut self, resp: &egui::Response, rect: Rect) -> bool {
        if !resp.drag_started_by(PointerButton::Primary) || !self.idle() {
            return false;
        }
        let Some(press) = resp.ctx.input(|i| i.pointer.press_origin()) else {
            return false;
        };
        let Some((a, b, kind)) = self.pull_arrow(rect) else {
            return false;
        };
        let ab = b - a;
        let t = ((press - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
        if (press - (a + ab * t)).length() > 10.0 || t < 0.2 {
            return false;
        }
        let local_rect = Rect::from_min_size(Pos2::ZERO, rect.size());
        let local = press - rect.min;
        self.tool = Tool::Pull;
        if self.begin_pull(kind, Pos2::new(local.x, local.y), local_rect) {
            if let Some(s) = &mut self.pull {
                s.dragging = true;
            }
        }
        true
    }

    pub(super) fn pull_arrow_paint(&self, ui: &egui::Ui, rect: Rect) {
        let Some((a, b, _)) = self.pull_arrow(rect) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let col = crate::theme::rgb(255, 200, 80);
        painter.line_segment([a, b], Stroke::new(3.5, col));
        let dir = (b - a).normalized();
        let n = Vec2::new(-dir.y, dir.x);
        painter.add(egui::Shape::convex_polygon(
            vec![b + dir * 12.0, b - dir * 3.0 + n * 8.0, b - dir * 3.0 - n * 8.0],
            col,
            Stroke::NONE,
        ));
        painter.circle_filled(a, 3.5, col);
        self.probe_widget("pull_arrow", Rect::from_two_pos(a, b).expand(4.0));
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Trim tool of the sketch (Z): a click on a line, an arc, a circle or a side of a rectangle removes the piece of it between the nearest crossings; dragging over
//! several shapes removes every piece that was passed over. The preview draws what would disappear in red. The cutting is `rolidium_sketch::trim` (unit tested).

use super::*;
use rolidium_doc::rolidium_sketch::trim::{pick_near, trim_at};

#[derive(Default)]
pub(super) struct TrimUi {
    pub on: bool,
    /// The button is down (a click or a drag).
    pub down: bool,
    /// What would go now: the piece as points in the plane of the sketch.
    pub preview: Option<Vec<DVec2>>,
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
        if self.trim.on {
            self.shapes_disarm();
            self.spline_cancel();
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

    /// The shape under the plane point `at` (within a few pixels) in the sketches on the plane of the open sketch: the sketch, the shape and what a trim would remove.
    fn trim_target(&self, at: DVec2, mpp: f64) -> Option<(SketchId, EntityId, Vec<DVec2>)> {
        let sm = self.sk.as_ref()?;
        let tol = (mpp * 8.0).max(1e-6);
        let mut best: Option<(f64, SketchId, EntityId)> = None;
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible && s.plane.same_plane(&sm.plane))
        {
            if let Some((e, d)) = pick_near(&s.sketch, at, tol) {
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, s.id, e));
                }
            }
        }
        let (_, sid, e) = best?;
        let sk = &self.doc.sketch(sid)?.sketch;
        let t = trim_at(sk, e, at)?;
        Some((sid, e, t.removed))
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
        if !down {
            self.trim.down = false;
        }
        if self.trim.down {
            // the piece under the pointer is removed now (a drag removes every piece it passes over)
            if let Some((sid, e, _)) = &target {
                match self.doc.apply(Command::TrimEntity {
                    sketch: *sid,
                    entity: *e,
                    at,
                }) {
                    Ok(_) => {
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

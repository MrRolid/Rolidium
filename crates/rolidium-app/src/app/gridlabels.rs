// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The scale of the grid (D175): the main lines of the grid along its two axes from the origin are labelled with their distance ("10 mm", "20 mm", "30 mm"), in the 3D
//! view on the ground grid and in a sketch on the grid of the sketch.

use super::*;

/// At most this many labels along each axis.
const LABELS: usize = 3;

impl App {
    /// The distances of the labels along each axis: the main lines of the grid shown now (ten steps of the finest one, or five of 2 or four of 2.5 so that they stay round
    /// numbers; never a single step), so they follow the step of the grid and the zoom.
    pub(super) fn grid_label_spacing(&self, rect: Rect) -> f64 {
        let (_, major) = self.grid_levels(rect);
        major as f64
    }

    /// Paints the labels; a probe widget `grid_label_<axis><k>` for each one drawn.
    pub(super) fn paint_grid_labels(&self, ui: &egui::Ui, rect: Rect) {
        if !self.settings.grid_labels {
            return;
        }
        let (origin, u, v) = match &self.sk {
            Some(sm) => (sm.plane.origin, sm.plane.x_dir, sm.plane.y_dir()),
            None => (DVec3::ZERO, DVec3::X, DVec3::Y),
        };
        let step = self.grid_label_spacing(rect);
        if !(step.is_finite() && step > 0.0) {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        let font = egui::FontId::proportional(11.0);
        let col = crate::theme::rgb(150, 154, 162).gamma_multiply(0.85);
        for (axis, dir, other) in [("u", u, v), ("v", v, u)] {
            for k in 1..=LABELS {
                let d = step * k as f64;
                let p = origin + dir * d;
                let Some(sp) = self.project(p.as_vec3(), rect) else {
                    continue;
                };
                if !rect.shrink(4.0).contains(sp) || self.point_hidden(p.as_vec3()) {
                    continue;
                }
                // beside the line, on the side away from the other axis
                let side = self
                    .project((p - other * step * 0.08).as_vec3(), rect)
                    .map_or(Vec2::new(4.0, 4.0), |q| (q - sp).normalized() * 6.0);
                let text = format!("{} mm", fmt_num(d));
                let at = sp + side;
                let r = painter.text(at, egui::Align2::LEFT_TOP, text, font.clone(), col);
                self.probe_widget(&format!("grid_label_{axis}{k}"), r);
            }
        }
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The names of the axes in the view (D169): at the end of each coloured line of an axis that is seen, its direction with the sign (X+, Y-, Z+). The lines of
//! the grid plane go on without end, so their seen ends are where they leave the picture (or the horizon); the blue line goes up and down from the origin.

use super::*;

impl App {
    /// The farthest point of the line `o + t d` (t from 0 to `t_max`) that is in front of the camera and inside `area`, and its place on the screen.
    fn seen_end(&self, o: Vec3, d: Vec3, t_max: f32, rect: Rect, area: Rect) -> Option<Pos2> {
        let inside = |t: f32| self.project(o + d * t, rect).filter(|p| area.contains(*p));
        // samples that grow geometrically: the line may cross the picture at any scale
        let mut samples: Vec<f32> = vec![0.0];
        let mut t = t_max * 1e-4;
        while t < t_max {
            samples.push(t);
            t *= 1.25;
        }
        samples.push(t_max);
        let last = samples.iter().rposition(|t| inside(*t).is_some())?;
        let (mut lo, mut hi) = (samples[last], *samples.get(last + 1).unwrap_or(&samples[last]));
        for _ in 0..24 {
            let m = (lo + hi) * 0.5;
            if inside(m).is_some() {
                lo = m;
            } else {
                hi = m;
            }
        }
        let p = inside(lo)?;
        // a line seen only as a dot (it points at the eye, or only its start is in the picture) gets no name
        match self.project(o, rect) {
            Some(start) if area.contains(start) => ((p - start).length() > 24.0).then_some(p),
            _ => Some(p),
        }
    }

    pub(super) fn paint_axis_labels(&self, ui: &egui::Ui, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let (_, x_col, y_col) = rolidium_render::grid_colors(rolidium_render::background_lightness());
        let col = |c: [f32; 3]| {
            egui::Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8)
        };
        let (o, u, v) = match &self.sk {
            Some(sm) => (
                sm.plane.origin.as_vec3(),
                sm.plane.x_dir.as_vec3(),
                sm.plane.y_dir().as_vec3(),
            ),
            None => (Vec3::ZERO, Vec3::X, Vec3::Y),
        };
        // the name of a direction of the world (none when it is not along an axis)
        let name = |d: Vec3| -> Option<String> {
            let (k, c) = [(0, d.x), (1, d.y), (2, d.z)]
                .into_iter()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
            (c.abs() > 0.999).then(|| format!("{}{}", ["X", "Y", "Z"][k], if c > 0.0 { "+" } else { "-" }))
        };
        let far = self.camera.distance * 200.0;
        let area = rect.shrink(14.0);
        let mut lines: Vec<(Vec3, Vec3, f32, egui::Color32)> = Vec::new();
        for s in [1.0f32, -1.0] {
            lines.push((o, u * s, far, col(x_col)));
            lines.push((o, v * s, far, col(y_col)));
        }
        // the Z axis in both directions, as it is drawn (D178)
        for s in [1.0f32, -1.0] {
            lines.push((
                Vec3::ZERO,
                Vec3::Z * s,
                self.camera.distance * 0.35,
                egui::Color32::from_rgb(77, 115, 242),
            ));
        }
        let mut placed: Vec<Pos2> = Vec::new();
        // the direction in which the camera looks
        let look = (self.camera.target - self.camera.eye()).normalize_or_zero();
        for (o, d, t_max, c) in lines {
            let Some(text) = name(d) else { continue };
            // a line seen nearly end-on (within 20 degrees of the direction of the view: the Z axis in the plan view of a sketch) gets no name: its end runs towards the middle of
            // the picture in the perspective and its name lay on the fields of the distances beside the cursor (R3-1, the window test t77)
            if d.normalize_or_zero().dot(look).abs() > 20f32.to_radians().cos() {
                continue;
            }
            let Some(p) = self.seen_end(o, d, t_max, rect, area) else {
                continue;
            };
            // the name sits a little inside the picture from the end, away from the middle of the screen
            let toward = (rect.center() - p).normalized();
            let at = p + toward * 10.0;
            if placed.iter().any(|q| (*q - at).length() < 18.0) {
                continue;
            }
            placed.push(at);
            self.probe_widget(
                &format!("axis_label_{text}"),
                Rect::from_center_size(at, Vec2::splat(16.0)),
            );
            crate::viewlabel::text(
                &painter,
                at,
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(13.0),
                c,
            );
        }
    }
}

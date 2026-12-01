// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The recording mode (F10, or the button in the View block, or `rolidium --record`): the panels are hidden and only the view stays, in a picture of a fixed size (1920 x 1080,
//! or 1080 x 1920 upright for short videos), on a clean background with a gradient and a soft shadow under the model, with a small logo and the version in the corner; the grid
//! is optional. The window is made that size (or the biggest picture of that shape that fits on the screen) and OBS or another program records it. The sequence of pictures
//! (PNG) is an option. The shadow and the gradient are drawn by the blit of the scene (only on the pixels of the background) and turn themselves off on software drawing.

#![allow(deprecated)]

use super::*;
use std::time::Duration;

pub struct RecordUi {
    pub on: bool,
    pub portrait: bool,
    pub grid: bool,
    pub logo: bool,
    /// The gradient and the shadow (off by themselves when the graphics is software drawing).
    pub effects: bool,
    saved_size: Option<Vec2>,
    pub hint_until: Option<Instant>,
    pub exporting: bool,
    pub export_dir: Option<PathBuf>,
    frames: u32,
    last_export: Option<Instant>,
    pub export_note: String,
}

impl Default for RecordUi {
    fn default() -> Self {
        RecordUi {
            on: false,
            portrait: false,
            grid: true,
            logo: true,
            effects: true,
            saved_size: None,
            hint_until: None,
            exporting: false,
            export_dir: None,
            frames: 0,
            last_export: None,
            export_note: String::new(),
        }
    }
}

impl RecordUi {
    /// The size of the picture in pixels.
    pub fn size(&self) -> [u32; 2] {
        if self.portrait {
            [1080, 1920]
        } else {
            [1920, 1080]
        }
    }
}

impl App {
    /// `ROLIDIUM_RECORD_EFFECTS=1` keeps the gradient and the shadow on software drawing too (to look at them, and for the test).
    fn effects_forced() -> bool {
        std::env::var_os("ROLIDIUM_RECORD_EFFECTS").is_some()
    }

    pub(super) fn record_toggle(&mut self, ctx: &egui::Context) {
        self.record.on = !self.record.on;
        if self.record.on {
            // the gradient and the shadow only where the graphics can do them without a stutter
            if self.adapter_software && !Self::effects_forced() {
                self.record.effects = false;
            }
            self.record.hint_until = Some(Instant::now() + Duration::from_secs(4));
            self.record.saved_size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
            self.record_fit_window(ctx);
            self.live.panel_open = false;
        } else {
            rolidium_render::set_blit_params([0.0; 16]);
            self.record.exporting = false;
            if let Some(s) = self.record.saved_size.take() {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(s));
            }
        }
        self.layers_changed = true;
    }

    /// Makes the window the size of the picture, or the biggest picture of that shape that the screen holds.
    fn record_fit_window(&mut self, ctx: &egui::Context) {
        let [w, h] = self.record.size();
        let ppp = ctx.pixels_per_point();
        let mut size = Vec2::new(w as f32 / ppp, h as f32 / ppp);
        if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
            let k = ((m.x * 0.98) / size.x).min((m.y * 0.92) / size.y).min(1.0);
            size *= k;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }

    /// The rectangle of the picture inside `avail` (the shape of the picture is kept; what is left over is black).
    pub(super) fn record_rect(&self, avail: Rect) -> Rect {
        let [w, h] = self.record.size();
        let aspect = w as f32 / h as f32;
        let (mut cw, mut ch) = (avail.width(), avail.height());
        if cw / ch > aspect {
            cw = ch * aspect;
        } else {
            ch = cw / aspect;
        }
        Rect::from_center_size(avail.center(), Vec2::new(cw, ch))
    }

    /// Once a frame while recording: the effects of the background, the logo, the hidden controls, the sequence of pictures.
    pub(super) fn record_tick(&mut self, ctx: &egui::Context, vr: Rect) {
        if !self.record.on {
            return;
        }
        // the gradient and the shadow under the model
        if self.record.effects {
            let bg = rolidium_render::background_color();
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            scene_bounds(&self.meshes, &mut lo, &mut hi);
            let mut shadow = [0.5, 0.78, 0.25, 0.1];
            if lo.x <= hi.x {
                let z = lo.z;
                let pts: Vec<Pos2> = [
                    Vec3::new(lo.x, lo.y, z),
                    Vec3::new(hi.x, lo.y, z),
                    Vec3::new(hi.x, hi.y, z),
                    Vec3::new(lo.x, hi.y, z),
                ]
                .iter()
                .filter_map(|p| self.project(*p, vr))
                .collect();
                if pts.len() == 4 {
                    let (mut a, mut b) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
                    for p in &pts {
                        a = a.min(*p);
                        b = b.max(*p);
                    }
                    let c = (a + b.to_vec2()).to_vec2() * 0.5;
                    let c = Pos2::new(c.x, c.y);
                    shadow = [
                        (c.x - vr.min.x) / vr.width(),
                        (c.y - vr.min.y) / vr.height(),
                        ((b.x - a.x) / vr.width() * 0.62).clamp(0.05, 0.7),
                        ((b.y - a.y) / vr.height() * 0.55 + 0.03).clamp(0.04, 0.4),
                    ];
                }
            }
            rolidium_render::set_blit_params([
                1.0,
                bg[0],
                bg[1],
                bg[2],
                bg[0] * 0.70,
                bg[1] * 0.70,
                bg[2] * 0.72,
                0.55,
                bg[0] * 1.5 + 0.02,
                bg[1] * 1.5 + 0.02,
                bg[2] * 1.45 + 0.03,
                0.0,
                shadow[0],
                shadow[1],
                shadow[2],
                shadow[3],
            ]);
        } else {
            rolidium_render::set_blit_params([0.0; 16]);
        }
        // the logo and the version
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("record_logo"),
        ));
        if self.record.logo {
            let pos = Pos2::new(vr.max.x - 14.0, vr.max.y - 12.0);
            let text = format!("Rolidium {}", env!("CARGO_PKG_VERSION"));
            let galley = painter.layout_no_wrap(
                text,
                egui::FontId::proportional((vr.height() * 0.022).clamp(11.0, 26.0)),
                Color32::from_white_alpha(190),
            );
            let size = galley.size();
            let r = Rect::from_min_size(pos - size - Vec2::new(26.0, 0.0), size + Vec2::new(26.0, 0.0));
            // a small mark: an orange rounded square, like the icon
            let m = size.y * 0.8;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(r.min.x, r.min.y + (size.y - m) * 0.5), Vec2::splat(m)),
                m * 0.22,
                Color32::from_rgb(240, 150, 30),
            );
            painter.galley(Pos2::new(r.min.x + m + 6.0, r.min.y), galley, Color32::WHITE);
        }
        // the hint when the mode begins, and the controls when the pointer is in the corner (they are not in the picture the rest of the time)
        let near_corner = ctx
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|p| p.x < vr.min.x + 220.0 && p.y < vr.min.y + 120.0);
        let hint = self.record.hint_until.is_some_and(|t| t > Instant::now());
        if hint {
            painter.text(
                vr.min + Vec2::new(14.0, 12.0),
                egui::Align2::LEFT_TOP,
                tr("Recording mode. F10 leaves it; the controls are in this corner."),
                egui::FontId::proportional(16.0),
                Color32::from_white_alpha(220),
            );
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        if near_corner && !hint {
            let mut leave = false;
            let mut export = false;
            egui::Area::new(egui::Id::new("record_controls"))
                .fixed_pos(vr.min + Vec2::new(10.0, 10.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let r = ui.button(tr("Leave (F10)"));
                        self.probe_widget("record_leave", r.rect);
                        if r.clicked() {
                            leave = true;
                        }
                        let before = self.record.portrait;
                        let r = ui.selectable_value(&mut self.record.portrait, false, "1920 x 1080");
                        self.probe_widget("record_landscape", r.rect);
                        let r = ui.selectable_value(&mut self.record.portrait, true, "1080 x 1920");
                        self.probe_widget("record_portrait", r.rect);
                        if before != self.record.portrait {
                            self.record_fit_window(ctx);
                        }
                        let r = ui.checkbox(&mut self.record.grid, tr("Grid"));
                        self.probe_widget("record_grid", r.rect);
                        ui.checkbox(&mut self.record.logo, tr("Logo"));
                        ui.add_enabled(
                            !self.adapter_software,
                            egui::Checkbox::new(&mut self.record.effects, tr("Gradient and shadow")),
                        );
                        if ui
                            .button(if self.record.exporting {
                                tr("Stop the pictures")
                            } else {
                                tr("Save pictures (PNG)")
                            })
                            .clicked()
                        {
                            export = true;
                        }
                        if !self.record.export_note.is_empty() {
                            ui.label(egui::RichText::new(&self.record.export_note).small());
                        }
                    });
                });
            if leave {
                self.record_toggle(ctx);
                return;
            }
            if export {
                self.record.exporting = !self.record.exporting;
                if self.record.exporting {
                    let dir = self.record_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    self.record.export_note = trf("Pictures go to {}", &[dir.display().to_string()]);
                    self.record.export_dir = Some(dir);
                    self.record.frames = 0;
                }
            }
        }
        // the sequence of pictures: 30 a second at the size of the picture, drawn on the side (with the gradient and the shadow of the background when they are on)
        if self.record.exporting {
            let due = self
                .record
                .last_export
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(33));
            if due {
                self.record.last_export = Some(Instant::now());
                let [w, h] = self.record.size();
                if let (Some(dir), Ok(png)) = (self.record.export_dir.clone(), self.live_snapshot(w, h)) {
                    let f = dir.join(format!("frame_{:05}.png", self.record.frames));
                    if std::fs::write(&f, png).is_ok() {
                        self.record.frames += 1;
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    fn record_dir(&self) -> PathBuf {
        let base = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_default();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        base.join("rolidium-recordings").join(format!("take-{secs}"))
    }

    pub(super) fn record_probe(&self) -> serde_json::Value {
        serde_json::json!({
            "on": self.record.on,
            "portrait": self.record.portrait,
            "grid": self.record.grid,
            "effects": self.record.effects,
            "exporting": self.record.exporting,
            "frames": self.record.frames,
            "size": self.record.size(),
            "software": self.adapter_software,
        })
    }
}

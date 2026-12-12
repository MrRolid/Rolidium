// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The memory of the graphics card (D177). A maximised window on a card whose memory was full got no render target and stayed black: the renderer now
//! lowers the smoothing and then the resolution of the drawing by itself; here the window says so in the status line and the log, keeps the numbers for
//! the diagnostics (F12) and the probe, and gives the choice back in Settings.

use super::*;
use crate::i18n::{tr, trf};

/// What the renderer last said about the memory of the graphics card and the quality of the drawing.
#[derive(Default, Clone, Copy)]
pub struct GfxState {
    /// Bytes the program holds on the graphics card (all buffers and textures) and the part of them that the targets of the view are.
    pub gpu_bytes: u64,
    pub target_bytes: u64,
    /// Samples of the smoothing and the resolution of the drawing (part of the view) in use; `lowered`: the program went lower than Settings by itself.
    pub samples: u32,
    pub scale: f32,
    pub lowered: bool,
    /// The settings changed: the renderer takes them at the next frame.
    pub apply: bool,
}

fn quality_text(samples: u32, scale: f32) -> String {
    if samples > 1 {
        trf(
            "smoothing {}x at {} % resolution",
            &[samples.to_string(), format!("{:.0}", scale * 100.0)],
        )
    } else {
        trf(
            "no smoothing at {} % resolution",
            &[format!("{:.0}", scale * 100.0)],
        )
    }
}

impl App {
    /// Once a frame: takes what the renderer did about the memory of the graphics card and passes it the choice of Settings.
    pub(super) fn gfx_tick(&mut self) {
        let mut notices = Vec::new();
        {
            let mut r = self.render_state.renderer.write();
            if let Some(res) = r.callback_resources.get_mut::<Resources>() {
                if std::mem::take(&mut self.gfx.apply) {
                    res.renderer
                        .set_quality(self.settings.msaa, self.settings.render_scale_pct as f32 / 100.0);
                }
                notices = res.renderer.take_notices();
                let (samples, scale, lowered) = res.renderer.quality();
                self.gfx.gpu_bytes = res.gpu_bytes;
                self.gfx.target_bytes = res.renderer.target_bytes();
                self.gfx.samples = samples;
                self.gfx.scale = scale;
                self.gfx.lowered = lowered;
            }
        }
        let Some(last) = notices.last().cloned() else {
            return;
        };
        for n in &notices {
            logging::log(&format!(
                "graphics memory: the 3D view of {} x {} px did not fit with {} samples at {:.0} % ({}); {}",
                n.size[0],
                n.size[1],
                n.from.0,
                n.from.1 * 100.0,
                n.error,
                match n.to {
                    Some((s, k)) => format!("now {s} samples at {:.0} %", k * 100.0),
                    None => "nothing smaller fits: the view stays empty until its size changes".into(),
                }
            ));
        }
        let text = match last.to {
            Some((s, k)) => trf(
                "The graphics card has no memory for the 3D view at this size: it is drawn with {} now (Settings can set it back)",
                &[quality_text(s, k)],
            ),
            None => tr(
                "The graphics card has no memory for the 3D view even at half the resolution: make the window smaller or close programs that use the graphics card",
            ),
        };
        self.set_status(text, true);
    }

    /// The choice of the smoothing and the resolution in Settings. True when it changed (the settings are saved).
    pub(super) fn gfx_settings_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(tr("Smoothing of edges"));
            let before = self.settings.msaa;
            egui::ComboBox::from_id_salt("msaa")
                .selected_text(if self.settings.msaa > 1 {
                    format!("{}x", self.settings.msaa)
                } else {
                    tr("off")
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.msaa, 4, "4x");
                    ui.selectable_value(&mut self.settings.msaa, 2, "2x");
                    ui.selectable_value(&mut self.settings.msaa, 1, tr("off"));
                });
            ui.label(tr("Resolution of the 3D view"));
            let before_scale = self.settings.render_scale_pct;
            egui::ComboBox::from_id_salt("render_scale")
                .selected_text(format!("{} %", self.settings.render_scale_pct))
                .show_ui(ui, |ui| {
                    for p in [100, 75, 50] {
                        ui.selectable_value(&mut self.settings.render_scale_pct, p, format!("{p} %"));
                    }
                });
            if self.settings.msaa != before || self.settings.render_scale_pct != before_scale {
                changed = true;
            }
        });
        if self.gfx.lowered {
            ui.label(
                egui::RichText::new(trf(
                    "The graphics card had no memory: the view is drawn with {} now.",
                    &[quality_text(self.gfx.samples, self.gfx.scale)],
                ))
                .small(),
            );
            let b = ui.button(tr("Try the chosen quality again"));
            self.probe_widget("gfx_try_again", b.rect);
            if b.clicked() {
                self.gfx.apply = true;
            }
        }
        if changed {
            self.gfx.apply = true;
        }
        changed
    }

    /// The lines of the diagnostics (F12) about the graphics card.
    pub(super) fn gfx_debug_text(&self) -> String {
        let repeated: u64 = crate::graphics::repeated_errors().iter().map(|(_, n)| n).sum();
        format!(
            "graphics memory held: {:.0} MiB (view targets {:.0} MiB)\nsmoothing: {}x, resolution {:.0} %{}\ngraphics errors: {}{}",
            self.gfx.gpu_bytes as f64 / 1048576.0,
            self.gfx.target_bytes as f64 / 1048576.0,
            self.gfx.samples,
            self.gfx.scale * 100.0,
            if self.gfx.lowered { " (lowered for lack of memory)" } else { "" },
            crate::graphics::error_count(),
            if repeated > 0 { format!(" (repeats counted, not written: {repeated})") } else { String::new() }
        )
    }
}

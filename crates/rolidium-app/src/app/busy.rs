// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A long calculation: after 0.3 s the view shows that it is computing, with a Cancel button (and Esc). The calculation
//! itself runs on the worker thread, so the view can still be turned meanwhile; the kernel stops at the next check of its
//! cancel flag and the model stays exactly as it was.

use super::*;
use crate::i18n::{tr, trf};

/// The indication appears only for calculations longer than this, so it does not flicker.
pub const SHOW_AFTER: std::time::Duration = std::time::Duration::from_millis(300);

/// What the worker reports for a cancelled calculation.
pub const CANCELLED: &str = "Cancelled";

/// A cancelled calculation that has not ended after this is given up (D177): the window takes its next jobs on a new thread, the old one ends by itself and its
/// result is thrown away. The kernel stops at its checks within milliseconds; a calculation of Open CASCADE that does not look at the flag can run for minutes.
pub const GIVE_UP_AFTER: std::time::Duration = std::time::Duration::from_millis(1000);

impl App {
    /// Bookkeeping once a frame: since when the program has been busy.
    pub(super) fn busy_tick(&mut self) {
        self.take_chain_answers();
        if let Some(t) = crate::numfield::take_report() {
            self.set_status(t, true);
        }
        self.warm_big_bodies();
        // a fault inside the kernel was caught and the operation ended with an error: the memory of the kernel may be damaged, so the person is told to save and restart
        let caught = rolidium_kernel::journal::crashes_caught();
        if caught > self.crashes_seen {
            self.crashes_seen = caught;
            self.set_status(
                "The kernel crashed during the last operation, which was cancelled. Save your work and restart the program soon.",
                true,
            );
            // the memory of the kernel may be damaged: a copy of the document goes into a new file, so that the work is safe whatever happens next
            if self.crash_offer.is_none() {
                self.crash_offer = Some(self.recovery_path());
            }
        }
        // a tool that was left (another tool, a new document) takes its panel state and its preview with it
        if self.tool != Tool::Shell
            && (self.shell.body.is_some() || self.shell.preview_on || self.shell.editing.is_some())
        {
            self.shell_close();
        }
        if self.tool != Tool::Text && !self.text.wait_sketch && self.text.target.is_some() {
            self.text_close();
        }
        if self.text.wait_sketch && self.sk.is_none() {
            self.text_close();
        }
        self.take_shape_answers();
        self.long_work_tick();
        crate::memwatch::start();
        crate::memwatch::set_computing(!self.idle());
        if self.cancelling
            && self.can_cancel()
            && self.cancel_since.is_some_and(|t| t.elapsed() >= GIVE_UP_AFTER)
        {
            self.give_up_job();
        }
        if self.idle() && std::mem::take(&mut self.save_when_idle) {
            if self.cancelling {
                rolidium_kernel::reset_cancel();
                self.cancelling = false;
            }
            self.save_clicked(self.file_path.is_none());
        }
        if self.idle() {
            self.cancel_since = None;
            self.limit_waited = false;
            self.busy_since = None;
            rolidium_doc::progress::clear();
            if self.cancelling {
                // the flag is global: clear it so calculations on this thread are not stopped by mistake
                rolidium_kernel::reset_cancel();
            }
            self.cancelling = false;
        } else if self.busy_since.is_none() {
            self.busy_since = Some(Instant::now());
        }
    }

    /// A long operation (a check, a boolean, a round, a conversion, a file) that took longer than the time set in Settings ends with a tone; one that the person cancelled does not.
    fn long_work_tick(&mut self) {
        let working = matches!(self.busy, Busy::Command | Busy::Export | Busy::File)
            || self.checks.running()
            || self.mesh_ui.job.is_some();
        if working {
            if self.long_since.is_none() {
                self.long_since = Some(Instant::now());
                self.long_silent = false;
            }
            if self.cancelling {
                self.long_silent = true;
            }
            return;
        }
        let Some(since) = self.long_since.take() else {
            return;
        };
        if self.long_silent || self.cancelling {
            return;
        }
        if self.settings.long_beep && since.elapsed().as_secs() >= u64::from(self.settings.long_beep_secs) {
            self.long_beeps += 1;
            crate::sound::play_done(self.settings.volume);
        }
    }

    /// True while a calculation runs that can be cancelled.
    pub(super) fn can_cancel(&self) -> bool {
        matches!(self.busy, Busy::Command | Busy::Export | Busy::Meshes)
    }

    /// Called where a job is given to a thread: a cancel belongs to the job that it was asked for. The next job may be sent in the frame in which the answer of the cancelled one came, before
    /// [`Self::busy_tick`] has seen the window idle; the cancel then went on to the new job, which could not be cancelled any more and was given up a second later (R4-2).
    pub(super) fn new_job_begins(&mut self) {
        if !self.idle() {
            return;
        }
        if std::mem::take(&mut self.cancelling) {
            rolidium_kernel::reset_cancel();
        }
        self.cancel_since = None;
        self.busy_since = None;
    }

    pub(super) fn cancel_computation(&mut self) {
        if !self.can_cancel() || self.cancelling {
            return;
        }
        crate::logging::log(&format!(
            "cancel: asked for by the user after {:.1} s of the calculation",
            self.busy_since.map_or(0.0, |t| t.elapsed().as_secs_f64())
        ));
        self.cancelling = true;
        self.cancel_since = Some(Instant::now());
        rolidium_kernel::request_cancel();
        self.set_status("Cancelling…", false);
    }

    /// The cancelled job did not stop in time: it is given up and its cancel is answered at once (the model stays as it was, the result of the old thread is thrown away).
    fn give_up_job(&mut self) {
        let answer = match self.busy {
            Busy::Command => Done::Command(Err(CANCELLED.into())),
            Busy::Meshes => Done::Meshes(Err(CANCELLED.into())),
            // an export is not given up: the old thread could still write the file after the window said that its result is thrown away
            _ => return,
        };
        self.cancel_since = None;
        self.gave_up = true;
        self.worker.abandon(answer);
    }

    /// The result of a cancelled calculation arrived (or the text is something else: `false`).
    pub(super) fn was_cancelled(&mut self, msg: &str) -> bool {
        if msg == CANCELLED {
            if let Some(why) = crate::memwatch::take_stopped() {
                self.set_status(
                    match why {
                        crate::memwatch::Stop::Limit(mb) => trf(
                            "The calculation needed too much memory (more than {} MB) and was stopped. The model is unchanged. A smaller or simpler shape needs less",
                            &[mb.to_string()],
                        ),
                        crate::memwatch::Stop::Free(mb) => trf(
                            "The calculation was stopped because the computer was running out of memory ({} MB free). The model is unchanged. Close other programs or use a simpler shape",
                            &[mb.to_string()],
                        ),
                    },
                    true,
                );
            } else if std::mem::take(&mut self.gave_up) {
                self.set_status(
                    "Cancelled: the model is unchanged. The calculation could not be stopped at once; it ends by itself in the background and its result is thrown away",
                    false,
                );
            } else {
                self.set_status("Cancelled: the model is unchanged", false);
            }
            true
        } else {
            false
        }
    }

    #[allow(deprecated)]
    pub(super) fn busy_overlay(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(since) = self.busy_since else { return };
        if !self.can_cancel() || since.elapsed() < SHOW_AFTER {
            // keep repainting so the indication appears on time
            if self.can_cancel() {
                ctx.request_repaint_after(SHOW_AFTER);
            }
            return;
        }
        ctx.request_repaint();
        let secs = since.elapsed().as_secs_f32();
        let mut cancel = false;
        egui::Area::new(egui::Id::new("busy_overlay"))
            .fixed_pos(Pos2::new(rect.center().x - 110.0, rect.min.y + 12.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if self.cancelling {
                            tr("Cancelling…")
                        } else {
                            trf("Computing… {} s", &[format!("{secs:.1}")])
                        });
                        let r = ui.add_enabled(!self.cancelling, egui::Button::new(tr("Cancel")));
                        self.probe_widget("busy_cancel", r.rect);
                        if r.clicked() {
                            cancel = true;
                        }
                        ui.label(egui::RichText::new("(Esc)").weak());
                    });
                    // what a long conversion is doing now, and how far it is
                    if let Some((stage, fraction)) = rolidium_doc::progress::get() {
                        ui.label(tr(&stage));
                        // which try of a search runs (R3-6b): every one is a whole operation of the kernel and may take seconds
                        if let Some((n, most)) = rolidium_doc::progress::tries() {
                            let t = ui.label(trf("Try {} of at most {}", &[n.to_string(), most.to_string()]));
                            self.probe_widget("busy_try", t.rect);
                        }
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_width(300.0)
                                .animate(true),
                        );
                    }
                });
            });
        // an operation that runs longer than the limit of Settings offers to be cancelled by itself (D177)
        let limit = self.settings.op_limit_secs;
        if limit > 0 && secs >= limit as f32 && !self.cancelling && !self.limit_waited {
            let mut wait = false;
            egui::Window::new(tr("A long operation"))
                .id(egui::Id::new("op_limit_offer"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.label(trf(
                        "The operation has been running for {} s, longer than the limit of {} s (Settings). Cancel it? The model stays as it was.",
                        &[(secs as u32).to_string(), limit.to_string()],
                    ));
                    ui.horizontal(|ui| {
                        let c = ui.button(tr("Cancel the operation"));
                        self.probe_widget("limit_cancel", c.rect);
                        if c.clicked() {
                            cancel = true;
                        }
                        let w = ui.button(tr("Wait"));
                        self.probe_widget("limit_wait", w.rect);
                        if w.clicked() {
                            wait = true;
                        }
                    });
                });
            if wait {
                self.limit_waited = true;
            }
        }
        if cancel {
            self.cancel_computation();
        }
    }
}

impl App {
    /// A body of many faces needs seconds of the kernel for the things the window asks about it (the rounds it recognises, the box, the volume, the chains of
    /// edges): they are worked out once on a thread of its own, as soon as the body is there, so that the window finds them ready when the pointer comes.
    fn warm_big_bodies(&mut self) {
        for b in self.doc.bodies() {
            let n = b.solid.face_count();
            if n <= 200 {
                continue;
            }
            let id = b.solid.shape_id();
            if !self.warmed.insert(id) {
                continue;
            }
            let solid = b.solid.clone();
            let _ = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
                let _ = solid.bounding_box();
                let _ = solid.volume();
                let _ = solid.blend_map();
                let _ = solid.smooth_chain(&[rolidium_kernel::EdgeId(0)], rolidium_kernel::CHAIN_ANGLE_DEG);
            });
        }
        if self.warmed.len() > 64 {
            let alive: std::collections::HashSet<usize> =
                self.doc.bodies().iter().map(|b| b.solid.shape_id()).collect();
            self.warmed.retain(|k| alive.contains(k));
        }
    }
}

impl App {
    /// The file for the copy after a crash of the kernel: `<name>-recovered.rolidium` next to the document (or in the folder of the last files), never a file that exists.
    pub(super) fn recovery_path(&self) -> PathBuf {
        let (dir, stem) = match &self.file_path {
            Some(p) => (
                p.parent().map(|d| d.to_path_buf()).unwrap_or_default(),
                p.file_stem()
                    .map_or_else(|| "document".to_string(), |s| s.to_string_lossy().to_string()),
            ),
            None => (PathBuf::from(&self.settings.file_dir), "untitled".to_string()),
        };
        let stem = stem.trim_end_matches("-recovered").to_string();
        let mut n = 1;
        loop {
            let name = if n == 1 {
                format!("{stem}-recovered.rolidium")
            } else {
                format!("{stem}-recovered-{n}.rolidium")
            };
            let p = dir.join(name);
            if !p.exists() {
                return p;
            }
            n += 1;
        }
    }

    /// Writes the copy (on the thread of the autosave, so the document stays as it is: its file and its "saved" state do not change).
    pub(super) fn save_recovery_copy(&mut self, path: PathBuf) {
        let w = Work::SaveFile {
            doc: Box::new(self.doc.clone()),
            path: path.clone(),
            gpu: None,
            meshes: self.meshes.clone(),
            autosave: true,
        };
        if self.worker.send(w) {
            self.recovery_save = Some(path);
        }
    }

    #[allow(deprecated)]
    pub(super) fn crash_offer_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.crash_offer.clone() else {
            return;
        };
        let mut save = false;
        let mut later = false;
        egui::Window::new(tr("The kernel crashed"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(tr(
                    "A fault inside the geometry kernel was caught and the operation was cancelled. The memory of the kernel may be damaged, so save your work in a new file now and restart the program.",
                ));
                ui.add_space(4.0);
                ui.label(trf("The copy goes to {}. The original file is not changed.", &[path.display().to_string()]));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Save a copy"));
                    self.probe_widget("crash_save", r.rect);
                    if r.clicked() {
                        save = true;
                    }
                    let r = ui.button(tr("Not now"));
                    self.probe_widget("crash_later", r.rect);
                    if r.clicked() {
                        later = true;
                    }
                });
            });
        if save {
            self.crash_offer = None;
            self.save_recovery_copy(path);
        } else if later {
            self.crash_offer = None;
        }
    }
}

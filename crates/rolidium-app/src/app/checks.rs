// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Looking at the model without changing it (0.4.2): the check of collisions among the bodies (a list of pairs in the document column, a click on a row marks the two bodies), and the
//! shape of the selected body: closed or not, parts, cavities, holes that go right through it, and its shadow (the area seen along X, Y and Z).

use super::*;
use crate::i18n::{tr, trf, trn};
use rolidium_cli::check_cmd::{
    find_collisions_job, CollisionCache, CollisionJob, CollisionKind, CollisionPair, CollisionReport,
};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;

/// The shape of a body that a thread worked out: the body, the stamp of its mesh when the thread started, and the shape (`None` when it could not be made).
type ShapeAnswer = (BodyId, u64, Option<ShapeInfo>);

/// A check of collisions that is running on its threads.
pub struct Running {
    rx: Receiver<Result<CollisionReport, String>>,
    job: Arc<CollisionJob>,
    started: std::time::Instant,
}

#[derive(Default)]
pub struct CheckUi {
    /// The check runs on a thread of its own (a few hundred bodies take a moment; the window stays free).
    running: Option<Running>,
    /// The results of the last check: a check repeated after a change measures only the pairs of the bodies that changed.
    cache: Arc<Mutex<CollisionCache>>,
    numbers: rolidium_cli::numbers::Numbers,
    /// How long the last check took (seconds).
    pub last_secs: f64,
    /// The last result, with the revision of the document it is about.
    pub report: Option<(CollisionReport, u64)>,
    pub error: Option<String>,
    pub clearance: String,
    /// The topology and the shadows of bodies, by the body and the stamp of its display mesh.
    shape: std::collections::HashMap<BodyId, (u64, ShapeInfo)>,
    shape_pending: std::collections::HashSet<(BodyId, u64)>,
    shape_inbox: Arc<Mutex<Vec<ShapeAnswer>>>,
}

/// The shape of a solid from a mesh of its own: fine enough to keep the holes (the size of the body divided by two hundred), and the shadows.
fn shape_of_solid(solid: &rolidium_kernel::Solid) -> Option<ShapeInfo> {
    let (lo, hi) = solid.bounding_box().ok()?;
    let dev = ((hi - lo).length() * 0.005).max(0.01);
    let mesh = solid.mesh_private(dev, 0.5).ok()?;
    let topology = mesh.topology();
    let shadow = [
        mesh.projected_area(glam::Vec3::X, 600).0,
        mesh.projected_area(glam::Vec3::Y, 600).0,
        mesh.projected_area(glam::Vec3::Z, 600).0,
    ];
    Some(ShapeInfo {
        valid: solid.is_valid(),
        topology,
        shadow,
    })
}

#[derive(Clone, Debug)]
pub struct ShapeInfo {
    /// The kernel finds the body a valid solid (a closed shell, no fault of the faces).
    pub valid: bool,
    pub topology: rolidium_kernel::Topology,
    pub shadow: [f64; 3],
}

impl CheckUi {
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// While the check runs: the pairs done, the pairs to measure and the pairs found so far.
    pub fn progress(&self) -> Option<(usize, usize, usize)> {
        let r = self.running.as_ref()?;
        Some((
            r.job.done.load(Ordering::Relaxed),
            r.job.total.load(Ordering::Relaxed),
            r.job.found.lock().map_or(0, |f| f.len()),
        ))
    }

    pub fn cached_shape(&self, id: BodyId) -> Option<ShapeInfo> {
        self.shape.get(&id).map(|(_, i)| i.clone())
    }
}

impl App {
    /// Starts the check of collisions among the marked bodies (two or more), else among all the bodies. It runs on threads of its own with a progress, the pairs found so far
    /// are listed while it runs, and Cancel ends it (what was found stays).
    pub(super) fn collisions_start(&mut self) {
        if self.checks.running.is_some() {
            return;
        }
        let marked = self.marked_bodies();
        let ids: Vec<BodyId> = if marked.len() >= 2 {
            marked
        } else {
            self.doc.bodies().iter().map(|b| b.id).collect()
        };
        if ids.len() < 2 {
            self.set_status("There are fewer than two bodies to check", true);
            return;
        }
        let clearance = self
            .checks
            .clearance
            .replace(',', ".")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
            .max(0.0);
        let doc = self.doc.clone();
        let rev = doc.revision();
        let (tx, rx) = channel();
        let ctx_done = self.egui_ctx.clone();
        let job = Arc::new(CollisionJob::default());
        let (job2, cache) = (job.clone(), self.checks.cache.clone());
        let _ = std::thread::Builder::new()
            .name("rolidium-collisions".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let r = find_collisions_job(
                    &doc,
                    &ids,
                    clearance,
                    std::time::Duration::from_secs(24 * 3600),
                    Some(&cache),
                    &job2,
                );
                let _ = tx.send(r);
                ctx_done.request_repaint();
            });
        self.checks.running = Some(Running {
            rx,
            job,
            started: std::time::Instant::now(),
        });
        self.checks.error = None;
        self.checks.report = Some((CollisionReport::default(), rev));
        self.set_status("Checking the collisions among the bodies", false);
    }

    /// The status line after a check: how many pairs overlap, touch and are near.
    pub(super) fn collisions_status(r: &CollisionReport) -> String {
        trf(
            "Collisions: {}, {}, {}",
            &[
                trn("{} overlaps", "{} overlap", r.count(CollisionKind::Overlap)),
                trn("{} touches", "{} touch", r.count(CollisionKind::Touch)),
                trn("{} near", "{} near", r.count(CollisionKind::Near)),
            ],
        )
    }

    /// Once a frame: takes the result of the check when it is ready.
    pub(super) fn checks_tick(&mut self) {
        let Some(run) = &self.checks.running else { return };
        // while it runs the window is drawn again a few times a second (the progress and the pairs found)
        self.egui_ctx
            .request_repaint_after(std::time::Duration::from_millis(250));
        match run.rx.try_recv() {
            Ok(Ok(r)) => {
                let secs = run.started.elapsed().as_secs_f64();
                let rev = self.checks.report.as_ref().map_or(self.doc.revision(), |x| x.1);
                let text = Self::collisions_status(&r);
                let cancelled = r.cancelled;
                self.checks.report = Some((r, rev));
                self.checks.running = None;
                self.checks.last_secs = secs;
                self.set_status(
                    if cancelled {
                        format!("{text} ({})", tr("cancelled"))
                    } else {
                        text
                    },
                    false,
                );
            }
            Ok(Err(e)) => {
                self.checks.running = None;
                self.checks.report = None;
                self.checks.error = Some(e);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.checks.running = None;
            }
        }
    }

    /// The stable number of a body (the one the MCP tools use; the same body keeps it while the document is open), for the lists where two bodies have the same name.
    fn body_number(&mut self, id: BodyId) -> usize {
        self.checks.numbers.sync(&mut self.doc);
        self.live
            .numbers
            .body_number(id)
            .or_else(|| self.checks.numbers.body_number(id))
            .unwrap_or(0)
    }

    /// The header "Check" of the document column: the button, the clearance and the list of the pairs. The overlaps are listed first, in red; the touches and the near pairs are folded
    /// under their counts (a touch at a bearing, a screw in its hole or a fitted part is the way it should be).
    pub(super) fn checks_ui(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(tr("Check"))
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui
                        .add_enabled(self.checks.running.is_none(), egui::Button::new(tr("Check collisions")))
                        .on_hover_text(tr(
                            "Finds the bodies that overlap or touch (among the marked bodies, or all of them) and changes nothing",
                        ));
                    self.probe_widget("check_collisions", r.rect);
                    if r.clicked() {
                        self.collisions_start();
                    }
                    ui.label(tr("Clearance"));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.checks.clearance).desired_width(36.0).hint_text("0"));
                    self.probe_widget("check_clearance", r.rect);
                    ui.label("mm");
                });
                let mut live_pairs: Option<Vec<CollisionPair>> = None;
                let mut cancelled_now = false;
                if let Some(run) = &self.checks.running {
                    let (done, total) = (run.job.done.load(Ordering::Relaxed), run.job.total.load(Ordering::Relaxed));
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(trf("Checking {} of {} pairs", &[done.to_string(), total.to_string()]));
                        let r = ui.small_button(tr("Cancel"));
                        self.probe_widget("check_cancel", r.rect);
                        if r.clicked() {
                            run.job.cancel.store(true, Ordering::Relaxed);
                            cancelled_now = true;
                        }
                    });
                    let frac = if total == 0 { 0.0 } else { done as f32 / total as f32 };
                    ui.add(egui::ProgressBar::new(frac).desired_width(200.0).desired_height(6.0));
                    live_pairs = run.job.found.lock().ok().map(|f| f.clone());
                }
                if cancelled_now {
                    self.long_silent = true;
                }
                if let Some(e) = &self.checks.error {
                    ui.colored_label(crate::theme::rgb(240, 120, 110), e.clone());
                }
                let Some((rep, rev)) = self.checks.report.clone() else { return };
                let running = live_pairs.is_some();
                let pairs = live_pairs.unwrap_or(rep.pairs.clone());
                if !running && rev != self.doc.revision() {
                    ui.weak(tr("The model has changed since: check again"));
                }
                if !running && rep.unchecked > 0 {
                    ui.colored_label(
                        crate::theme::rgb(240, 200, 110),
                        trf("The check stopped: {} pairs were not measured", &[rep.unchecked.to_string()]),
                    );
                }
                if pairs.is_empty() {
                    if !running {
                        ui.label(tr("No collisions"));
                    }
                    return;
                }
                let count = |k: CollisionKind| pairs.iter().filter(|p| p.kind == k).count();
                let mut shown = pairs.clone();
                shown.sort_by_key(|p| {
                    (
                        match p.kind {
                            CollisionKind::Overlap => 0,
                            CollisionKind::Touch => 1,
                            CollisionKind::Near => 2,
                            CollisionKind::Boxes => 3,
                        },
                        p.a.min(p.b),
                        p.a.max(p.b),
                    )
                });
                let mut clicked: Option<(BodyId, BodyId)> = None;
                let mut row = |app: &mut Self, ui: &mut egui::Ui, i: usize, p: &CollisionPair, colour: egui::Color32| {
                    let label = |app: &mut Self, id: BodyId| {
                        let n = app.body_number(id);
                        let name = app.doc.body(id).map_or("?".to_string(), |b| b.name.clone());
                        format!("#{n} {name}")
                    };
                    let (na, nb) = (label(app, p.a), label(app, p.b));
                    let text = match p.kind {
                        CollisionKind::Overlap if p.value.is_nan() => trf("{} and {}: overlap (the volume could not be measured)", &[na, nb]),
                        CollisionKind::Overlap => trf("{} and {}: overlap {} mm³", &[na, nb, format!("{:.1}", p.value)]),
                        CollisionKind::Touch => trf("{} and {}: touch", &[na, nb]),
                        CollisionKind::Near => trf("{} and {}: {} mm apart", &[na, nb, format!("{:.2}", p.value)]),
                        CollisionKind::Boxes => trf("{} and {}: touch", &[na, nb]),
                    };
                    let r = ui.selectable_label(false, egui::RichText::new(text).color(colour));
                    app.probe_widget(&format!("collision_row_{i}"), r.rect);
                    if r.clicked() {
                        clicked = Some((p.a, p.b));
                    }
                };
                // the overlaps: the faults to look at
                let overlaps: Vec<&CollisionPair> = shown.iter().filter(|p| p.kind == CollisionKind::Overlap).collect();
                ui.label(
                    egui::RichText::new(trn("{} overlaps", "{} overlap", count(CollisionKind::Overlap)))
                        .color(if overlaps.is_empty() { crate::theme::rgb(150, 200, 150) } else { crate::theme::rgb(240, 120, 110) })
                        .strong(),
                );
                egui::ScrollArea::vertical().id_salt("collision-overlaps").max_height(160.0).show(ui, |ui| {
                    for (i, p) in overlaps.iter().enumerate() {
                        row(self, ui, i, p, crate::theme::rgb(240, 120, 110));
                    }
                });
                // the touches and the near pairs, folded: a touch is no fault
                let neutral = ui.visuals().weak_text_color();
                for (kind, head, single, id) in [
                    (CollisionKind::Touch, "{} touches", "{} touch", "collision-touches"),
                    (CollisionKind::Near, "{} near", "{} near", "collision-near"),
                ] {
                    let n = count(kind);
                    if n == 0 {
                        continue;
                    }
                    let title = trn(head, single, n);
                    let h = egui::CollapsingHeader::new(egui::RichText::new(title).color(neutral))
                        .id_salt(id)
                        .default_open(false)
                        .show(ui, |ui| {
                            if kind == CollisionKind::Touch {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(tr(
                                            "Bodies that touch are normal where parts fit together: bearings, screws in their holes, fitted parts. Only an overlap is a fault.",
                                        ))
                                        .weak(),
                                    )
                                    .wrap(),
                                );
                            }
                            egui::ScrollArea::vertical().id_salt(format!("{id}-list")).max_height(180.0).show(ui, |ui| {
                                let base = overlaps.len();
                                for (i, p) in shown.iter().filter(|p| p.kind == kind).enumerate() {
                                    row(self, ui, base + i, p, neutral);
                                }
                            });
                        });
                    self.probe_widget(&format!("{id}-header"), h.header_response.rect);
                }
                if let Some((a, b)) = clicked {
                    // the two bodies are marked: they are outlined in the view
                    self.clear_selection();
                    self.body_sel = Some(a);
                    self.move_sel = vec![b];
                    self.layers_changed = true;
                    self.flash_bodies(&[a, b]);
                }
            });
    }

    /// The shape of a body (cached until the body changes). It is made on a thread of its own from a mesh made for this (the display mesh is not watertight: the faces that are
    /// finer than their neighbours leave cracks that are no fault of the body), so the window does not wait for the kernel and does not report open edges that are not there.
    /// `None` until the answer comes.
    pub(super) fn shape_info(&mut self, id: BodyId) -> Option<ShapeInfo> {
        let entry = self.entry(id)?;
        let stamp = entry.stamp;
        if let Some((s, info)) = self.checks.shape.get(&id) {
            if *s == stamp {
                return Some(info.clone());
            }
        }
        if !self.checks.shape_pending.insert((id, stamp)) {
            return None;
        }
        let solid = self.doc.body(id)?.solid.clone();
        let inbox = self.checks.shape_inbox.clone();
        let ctx = self.egui_ctx.clone();
        let _ = std::thread::Builder::new()
            .name("rolidium-shape".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let info = shape_of_solid(&solid);
                if let Ok(mut g) = inbox.lock() {
                    g.push((id, stamp, info));
                }
                ctx.request_repaint();
            });
        None
    }

    /// Once a frame: the shapes that were worked out on the threads are taken in.
    pub(super) fn take_shape_answers(&mut self) {
        let got: Vec<_> = match self.checks.shape_inbox.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => return,
        };
        for (id, stamp, info) in got {
            self.checks.shape_pending.remove(&(id, stamp));
            if let Some(info) = info {
                self.checks.shape.insert(id, (stamp, info));
            }
        }
    }

    /// The rows of the shape of the selected body for the panel Selection.
    pub(super) fn shape_rows(&mut self, ui: &mut egui::Ui, id: BodyId) {
        let Some(info) = self.shape_info(id) else { return };
        let t = info.topology;
        let line = |ui: &mut egui::Ui, label: String, value: String| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{label}:")).weak());
                ui.label(egui::RichText::new(value).monospace());
            });
        };
        // short rows: a long one would widen the column and take the room of the view
        if t.closed && info.valid {
            line(ui, tr("Shape"), tr("closed"));
        } else if t.closed {
            line(ui, tr("Shape"), tr("not a valid solid"));
        } else {
            line(
                ui,
                tr("Shape"),
                trf("not closed: {} open edges", &[t.open_edges.to_string()]),
            );
        }
        line(ui, tr("Holes through"), t.through_holes.to_string());
        if t.parts > 1 {
            line(ui, tr("Parts"), t.parts.to_string());
        }
        if t.cavities > 0 {
            line(ui, tr("Cavities"), t.cavities.to_string());
        }
        line(
            ui,
            tr("Shadow X / Y / Z"),
            format!(
                "{:.0} / {:.0} / {:.0} mm²",
                info.shadow[0], info.shadow[1], info.shadow[2]
            ),
        );
    }
}

impl App {
    /// The bodies are outlined for a moment (the same outline the live MCP gives to what an agent changed).
    pub(super) fn flash_bodies(&mut self, ids: &[BodyId]) {
        let now = std::time::Instant::now();
        for id in ids {
            let Some(b) = self.doc.body(*id) else { continue };
            if let Ok((lo, hi)) = b.solid.bounding_box() {
                self.live.flashes.push(live::Flash {
                    body: *id,
                    lo: glam::Vec3::new(lo.x as f32, lo.y as f32, lo.z as f32),
                    hi: glam::Vec3::new(hi.x as f32, hi.y as f32, hi.z as f32),
                    start: now,
                });
            }
        }
        self.egui_ctx.request_repaint();
    }
}

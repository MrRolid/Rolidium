// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Looking at the model without changing it (0.4.2): the check of collisions among the bodies (a list of pairs in the document column, a click on a row marks the two bodies), and the
//! shape of the selected body: closed or not, parts, cavities, holes that go right through it, and its shadow (the area seen along X, Y and Z).

use super::*;
use crate::i18n::{tr, trf};
use rolidium_cli::check_cmd::{find_collisions, CollisionKind, CollisionReport};
use std::sync::mpsc::{channel, Receiver};

#[derive(Default)]
pub struct CheckUi {
    /// The check runs on a thread of its own (a few hundred bodies take a moment; the window stays free).
    running: Option<Receiver<Result<CollisionReport, String>>>,
    /// The last result, with the revision of the document it is about.
    pub report: Option<(CollisionReport, u64)>,
    pub error: Option<String>,
    pub clearance: String,
    /// The topology and the shadows of bodies, by the body and the stamp of its display mesh.
    shape: std::collections::HashMap<BodyId, (u64, ShapeInfo)>,
}

#[derive(Clone, Debug)]
pub struct ShapeInfo {
    pub topology: rolidium_kernel::Topology,
    pub shadow: [f64; 3],
}

impl CheckUi {
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    pub fn cached_shape(&self, id: BodyId) -> Option<ShapeInfo> {
        self.shape.get(&id).map(|(_, i)| i.clone())
    }
}

impl App {
    /// Starts the check of collisions among the marked bodies (two or more), else among all the bodies.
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
        let _ = std::thread::Builder::new()
            .name("rolidium-collisions".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let r = find_collisions(&doc, &ids, clearance, std::time::Duration::from_secs(120));
                let _ = tx.send(r);
                ctx_done.request_repaint();
            });
        self.checks.running = Some(rx);
        self.checks.error = None;
        self.checks.report = Some((CollisionReport::default(), rev));
        self.set_status("Checking the collisions among the bodies", false);
    }

    /// Once a frame: takes the result of the check when it is ready.
    pub(super) fn checks_tick(&mut self) {
        let Some(rx) = &self.checks.running else { return };
        match rx.try_recv() {
            Ok(Ok(r)) => {
                let rev = self.checks.report.as_ref().map_or(self.doc.revision(), |x| x.1);
                let (o, t, n) = (
                    r.count(CollisionKind::Overlap),
                    r.count(CollisionKind::Touch),
                    r.count(CollisionKind::Near),
                );
                self.checks.report = Some((r, rev));
                self.checks.running = None;
                self.set_status(
                    trf(
                        "Collisions: {} overlap, {} touch, {} near",
                        &[o.to_string(), t.to_string(), n.to_string()],
                    ),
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

    /// The header "Check" of the document column: the button, the clearance and the list of the pairs.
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
                if self.checks.running.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Checking..."));
                    });
                }
                if let Some(e) = &self.checks.error {
                    ui.colored_label(crate::theme::rgb(240, 120, 110), e.clone());
                }
                let Some((rep, rev)) = self.checks.report.clone() else { return };
                if self.checks.running.is_some() {
                    return;
                }
                if rev != self.doc.revision() {
                    ui.weak(tr("The model has changed since: check again"));
                }
                if rep.unchecked > 0 {
                    ui.colored_label(
                        crate::theme::rgb(240, 200, 110),
                        trf("The time limit ended the check: {} pairs were not measured", &[rep.unchecked.to_string()]),
                    );
                }
                if rep.pairs.is_empty() {
                    ui.label(tr("No collisions"));
                    return;
                }
                let mut shown = rep.pairs.clone();
                shown.sort_by_key(|p| match p.kind {
                    CollisionKind::Overlap => 0,
                    CollisionKind::Touch => 1,
                    CollisionKind::Near => 2,
                });
                egui::ScrollArea::vertical().id_salt("collision-list").max_height(180.0).show(ui, |ui| {
                    for (i, p) in shown.iter().enumerate() {
                        let name = |id: BodyId| self.doc.body(id).map_or("?".to_string(), |b| b.name.clone());
                        let text = match p.kind {
                            CollisionKind::Overlap => trf("{} and {}: overlap {} mm³", &[name(p.a), name(p.b), format!("{:.1}", p.value)]),
                            CollisionKind::Touch => trf("{} and {}: touch", &[name(p.a), name(p.b)]),
                            CollisionKind::Near => trf("{} and {}: {} mm apart", &[name(p.a), name(p.b), format!("{:.2}", p.value)]),
                        };
                        let colour = match p.kind {
                            CollisionKind::Overlap => crate::theme::rgb(240, 120, 110),
                            CollisionKind::Touch => crate::theme::rgb(240, 200, 110),
                            CollisionKind::Near => crate::theme::rgb(160, 200, 240),
                        };
                        let r = ui.selectable_label(false, egui::RichText::new(text).color(colour));
                        self.probe_widget(&format!("collision_row_{i}"), r.rect);
                        if r.clicked() {
                            // the two bodies are marked: they are outlined in the view
                            self.clear_selection();
                            self.body_sel = Some(p.a);
                            self.move_sel = vec![p.b];
                            self.layers_changed = true;
                            self.flash_bodies(&[p.a, p.b]);
                        }
                    }
                });
            });
    }

    /// The shape of a body from its display mesh (cached until the mesh changes).
    pub(super) fn shape_info(&mut self, id: BodyId) -> Option<ShapeInfo> {
        let entry = self.entry(id)?;
        let stamp = entry.stamp;
        if let Some((s, info)) = self.checks.shape.get(&id) {
            if *s == stamp {
                return Some(info.clone());
            }
        }
        let mesh = entry.mesh.clone();
        if mesh.indices.len() > 3_000_000 {
            return None;
        }
        let topology = mesh.topology();
        let shadow = [
            mesh.projected_area(glam::Vec3::X, 600).0,
            mesh.projected_area(glam::Vec3::Y, 600).0,
            mesh.projected_area(glam::Vec3::Z, 600).0,
        ];
        let info = ShapeInfo { topology, shadow };
        self.checks.shape.insert(id, (stamp, info.clone()));
        Some(info)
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
        if t.closed {
            line(ui, tr("Shape"), tr("closed"));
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

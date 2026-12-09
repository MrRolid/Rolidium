// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Triangle meshes (STL) in the window: the import (button, drag and drop, several files at once) with the dialog of the units and the check, the
//! recognition of walls and holes in the background (with progress and Cancel), and the translation of the commands of a face (pull, diameter of a
//! hole) into the commands of a mesh. A mesh is shown, picked and selected like a body: its walls and holes are the "faces" of its entry.

use super::*;
use crate::filedialog::Purpose;
use crate::worker::StlLoaded;
use rolidium_mesh::{check, regions, transform, TriMesh};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;

/// The walls and holes of a mesh are looked for in the background.
pub struct RegionJob {
    pub mesh: Arc<TriMesh>,
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Option<regions::Regions>>,
    started: Instant,
}

impl RegionJob {
    /// How far the search is, 0 to 1.
    pub fn fraction(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

struct PlanCache {
    body: BodyId,
    face: u32,
    mesh: Arc<TriMesh>,
    regions: Arc<regions::Regions>,
    plan: rolidium_mesh::edit::PullPlan,
}

/// What stands at the cursor when a wall of a mesh cannot be pulled.
pub fn short_reason(e: &rolidium_mesh::edit::EditError) -> String {
    use rolidium_mesh::edit::EditError as E;
    tr(match e {
        E::NeighbourNotSquare => {
            "The neighbouring wall is not square to this one: tick “Move anyway” in the panel"
        }
        E::Collapses => "Too far: the wall would go through the opposite one",
        E::SelfIntersects => "The mesh would cut through itself",
        E::NotClean => "The mesh has holes or turned triangles: check and repair it first",
        _ => "This wall cannot be pulled",
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnitChoice {
    Mm,
    Inch,
    Custom,
}

/// A mesh waiting in the import dialog, as it is in the file.
pub struct ImportItem {
    pub name: String,
    pub mesh: TriMesh,
    pub analysis: check::Analysis,
    /// A 3MF object: its size is in millimetres already (the unit is the one of the file).
    pub fixed_unit: bool,
    pub flat_share: Option<f64>,
    /// What the last repair did.
    pub note: String,
}

type Repaired = (usize, TriMesh, check::Analysis, String);

pub struct ImportDialog {
    pub items: Vec<ImportItem>,
    pub units: UnitChoice,
    pub custom: String,
    /// Import as solids (a mesh is made a solid after it is imported).
    pub as_solid: bool,
    /// The files that could not be read, with the reason.
    pub failed: Vec<String>,
    /// A repair runs on another thread.
    repairing: Option<mpsc::Receiver<Repaired>>,
}

impl ImportDialog {
    /// Millimetres per unit of the file.
    pub fn factor(&self) -> Option<f64> {
        match self.units {
            UnitChoice::Mm => Some(1.0),
            UnitChoice::Inch => Some(25.4),
            UnitChoice::Custom => parse_num(&self.custom).filter(|v| *v > 0.0 && v.is_finite()),
        }
    }
}

#[derive(Default)]
pub struct MeshUi {
    pub job: Option<RegionJob>,
    /// Meshes whose regions the person stopped looking for (the meshes are kept so that the address stays theirs).
    skip: Vec<Arc<TriMesh>>,
    pub dialog: Option<ImportDialog>,
    /// The regions were found while the program was busy: the display is made again as soon as it is not.
    rebuild: bool,
    /// How many files the person dropped into the window (for the scripted tests).
    pub dropped: u64,
    /// Files dropped while the program was busy: they are read as soon as it is not.
    queued: Vec<PathBuf>,
    /// The scale factors typed for the selected mesh, and whether they are one factor.
    pub scale: [String; 3],
    pub uniform: bool,
    /// "Move it anyway, the neighbouring walls slant": the choice for the pull of a wall of a mesh.
    pub tilt: bool,
    /// The check of a mesh (the mesh it was made for, kept so that the address stays its own) and the check that is running.
    pub report: Option<(Arc<TriMesh>, check::Analysis)>,
    checking: Option<(Arc<TriMesh>, mpsc::Receiver<check::Analysis>)>,
    /// The wall or hole of a mesh to select again after the command that is running.
    pub keep_face: Option<(BodyId, u32)>,
    /// The mesh to select again after the command that is running (a repair, a scale).
    pub keep_body: Option<BodyId>,
    /// The accuracy typed for a conversion, and whether the solid made is selected when it is done.
    pub conv_tol: String,
    pub select_new: bool,
    /// Meshes that were there before an import that is to make solids; the new ones are converted one after another.
    pub convert_after: Option<Vec<BodyId>>,
    pub convert_queue: Vec<BodyId>,
    /// The plan of the pull of one wall (what it touches), kept while the same wall is pulled or hovered.
    plan: Option<PlanCache>,
    /// Why the pull that is being made cannot be done (the preview then shows a red outline only).
    pub blocked: Option<rolidium_mesh::edit::EditError>,
    /// The check is made again by itself as soon as the mesh is another one (after a repair).
    auto_check: bool,
}

/// A repair the buttons offer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fix {
    Join,
    Turn,
    /// Parts that touch along an edge are separated.
    Split,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Good,
    Warn,
    Note,
}

/// One thing the check found, in plain words, and the repair (with the text of its button) that mends it, if there is one.
pub struct Finding {
    pub text: String,
    pub level: Level,
    pub fix: Option<(Fix, String)>,
}

/// What the check says, one finding after another. A button is offered only for a problem it mends.
pub fn findings(a: &check::Analysis) -> Vec<Finding> {
    if a.is_clean() {
        return vec![Finding {
            text: tr("The mesh is fine for printing"),
            level: Level::Good,
            fix: None,
        }];
    }
    let mut v = Vec::new();
    if a.loose_joints > 0 {
        v.push(Finding {
            text: trf(
                "The mesh has {} loose joints (points that lie next to each other were not joined)",
                &[a.loose_joints.to_string()],
            ),
            level: Level::Warn,
            fix: Some((Fix::Join, tr("Join the loose joints"))),
        });
    } else if a.inward > 0 {
        v.push(Finding {
            text: trf("{} triangles face inwards", &[a.inward.to_string()]),
            level: Level::Warn,
            fix: Some((Fix::Turn, tr("Turn them outwards"))),
        });
    }
    // what is left that no button mends (after the joints are joined, when they are to be)
    let rest = if a.loose_joints > 0 {
        &a.after_merge
    } else {
        &a.report
    };
    if rest.open_edges > 0 {
        v.push(Finding {
            text: trf(
                "{} edges have a triangle on one side only: the surface has holes. The buttons do not repair this",
                &[rest.open_edges.to_string()],
            ),
            level: Level::Note,
            fix: None,
        });
    }
    if rest.non_manifold_edges > 0 {
        if a.pinches > 0 {
            v.push(Finding {
                text: trf(
                    "{} edges are shared by more than two faces: two parts of the model touch along an edge. Separating them makes the mesh whole again, and it can then be made a solid (a piece each)",
                    &[rest.non_manifold_edges.to_string()],
                ),
                level: Level::Warn,
                fix: Some((Fix::Split, tr("Separate the parts that touch"))),
            });
        } else {
            v.push(Finding {
                text: trf(
                    "{} edges are shared by more than two faces (for example two parts touch along an edge). Slicers usually cope with this. The buttons do not repair it",
                    &[rest.non_manifold_edges.to_string()],
                ),
                level: Level::Note,
                fix: None,
            });
        }
    }
    if rest.degenerate > 0 {
        v.push(Finding {
            text: trf(
                "{} triangles have no area. The buttons do not repair this",
                &[rest.degenerate.to_string()],
            ),
            level: Level::Note,
            fix: None,
        });
    }
    if v.is_empty() {
        v.push(Finding {
            text: tr("The mesh has a flaw that the buttons do not repair"),
            level: Level::Note,
            fix: None,
        });
    }
    v
}

/// The findings as one text (for the scripted tests).
pub fn findings_text(a: &check::Analysis) -> String {
    findings(a)
        .iter()
        .map(|f| match &f.fix {
            Some((_, b)) => format!("{} [{b}]", f.text),
            None => f.text.clone(),
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// What a repair did, in one sentence.
pub fn repair_sentence(merged: usize, turned: usize, split: usize) -> String {
    if split > 0 {
        let base = repair_sentence(merged, turned, 0);
        let base = if merged == 0 && turned == 0 {
            String::new()
        } else {
            format!("{base}; ")
        };
        return format!(
            "{base}{}",
            trf("Separated {} edges where parts touched", &[split.to_string()])
        );
    }
    match (merged > 0, turned > 0) {
        (true, true) => trf(
            "Joined {} loose joints and turned {} triangles outwards",
            &[merged.to_string(), turned.to_string()],
        ),
        (true, false) => trf("Joined {} loose joints", &[merged.to_string()]),
        (false, true) => trf("Turned {} triangles outwards", &[turned.to_string()]),
        (false, false) => tr("The repair changed nothing: the mesh did not need it"),
    }
}

/// Reads the sentence of the document ("12 vertices merged, 8 triangles turned") back into numbers.
pub fn parse_repair_notice(n: &str) -> Option<(usize, usize, usize)> {
    let (a, b) = n.split_once(" vertices merged, ")?;
    let (b, rest) = b.split_once(" triangles turned")?;
    let split = rest
        .strip_prefix(", ")
        .and_then(|r| r.strip_suffix(" edges separated"))
        .and_then(|r| r.parse().ok())
        .unwrap_or(0);
    Some((a.parse().ok()?, b.parse().ok()?, split))
}

/// Draws the findings; the result is the repair whose button was clicked. `ids` are the names of the buttons for the scripted tests.
fn findings_ui(
    app: &App,
    ui: &mut egui::Ui,
    a: &check::Analysis,
    enabled: bool,
    ids: (&str, &str),
) -> Option<Fix> {
    let mut clicked = None;
    let list = findings(a);
    for f in &list {
        let color = match f.level {
            Level::Good => Color32::from_rgb(90, 180, 110),
            Level::Warn => Color32::from_rgb(230, 170, 60),
            Level::Note => Color32::from_rgb(190, 190, 190),
        };
        ui.add(egui::Label::new(egui::RichText::new(&f.text).color(color)).wrap());
        if let Some((fix, label)) = &f.fix {
            let r = ui.add_enabled(enabled, egui::Button::new(label));
            app.probe_widget(
                match fix {
                    Fix::Join => ids.0,
                    Fix::Turn => ids.1,
                    Fix::Split => "mesh_split",
                },
                r.rect,
            );
            if r.clicked() {
                clicked = Some(*fix);
            }
        }
    }
    clicked
}

/// The advice of the import dialog on what to import the files as: the text, and whether a solid is advised.
fn import_advice(items: &[ImportItem]) -> (String, bool) {
    let triangles: usize = items.iter().map(|i| i.mesh.triangles.len()).sum();
    let shares: Vec<f64> = items.iter().filter_map(|i| i.flat_share).collect();
    if triangles > 300_000 || shares.len() < items.len() {
        return (
            trf(
                "Advised: a mesh ({} triangles are many: a solid of it would take about {} s and be slow)",
                &[
                    triangles.to_string(),
                    format!("{:.0}", triangles as f64 / 20_000.0),
                ],
            ),
            false,
        );
    }
    let share = shares.iter().sum::<f64>() / shares.len().max(1) as f64;
    let secs = triangles as f64 / 20_000.0;
    if share >= 0.6 {
        (
            trf(
                "Advised: a solid ({} % of the surface is flat pieces; the conversion takes about {} s)",
                &[format!("{:.0}", share * 100.0), format!("{secs:.1}")],
            ),
            true,
        )
    } else {
        (
            trf(
                "Advised: a mesh (only {} % of the surface is flat pieces: a solid of it would be made of little triangles)",
                &[format!("{:.0}", share * 100.0)],
            ),
            false,
        )
    }
}

pub fn import_advice_text(items: &[ImportItem]) -> String {
    import_advice(items).0
}

/// An STL or 3MF file (what the import reads).
pub(super) fn is_mesh_file(p: &std::path::Path) -> bool {
    is_stl(p)
}

fn is_stl(p: &std::path::Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("stl") || e.eq_ignore_ascii_case("3mf"))
}

impl App {
    // ---- the list and the panel of a mesh ----

    /// The rows of the meshes in the list of bodies.
    pub(super) fn mesh_tree_rows(
        &mut self,
        ui: &mut egui::Ui,
        marked: &std::collections::HashSet<BodyId>,
        scroll_to: Option<BodyId>,
        tree_cmd: &mut Option<(Command, &'static str)>,
        clicked: &mut Option<BodyId>,
    ) {
        let meshes: Vec<rolidium_doc::MeshBody> = self.doc.meshes().to_vec();
        for m in &meshes {
            ui.horizontal(|ui| {
                let eye = icons::eye_button(ui, m.visible);
                self.probe_widget(&format!("mesh_eye_{}", m.id), eye.rect);
                if eye.clicked() {
                    *tree_cmd = Some((
                        Command::SetVisible {
                            target: ItemId::Body(m.id),
                            visible: !m.visible,
                        },
                        if m.visible { "Hidden" } else { "Shown" },
                    ));
                }
                let n = m.mesh.triangles.len().to_string();
                let t = if m.visible {
                    trf("▦ {}  ({} triangles)", &[m.name.clone(), n])
                } else {
                    format!("▦ {}  ({})", m.name, tr("hidden"))
                };
                let r = ui.selectable_label(marked.contains(&m.id), t);
                let r = r.interact(egui::Sense::click_and_drag());
                self.probe_widget(&format!("mesh_row_{}", m.id), r.rect);
                if r.drag_started() {
                    r.dnd_set_drag_payload(linktool::Dnd::Body(m.id));
                }
                let r = r.on_hover_text(tr("A mesh (STL): a skin of triangles, not a solid"));
                if scroll_to == Some(m.id) {
                    r.scroll_to_me(Some(egui::Align::Center));
                }
                if r.clicked() {
                    *clicked = Some(m.id);
                }
                if r.double_clicked() {
                    self.rename = Some((ItemId::Body(m.id), m.name.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button(tr("Delete")).clicked() {
                        *tree_cmd = Some((
                            Command::DeleteBody { body: m.id },
                            "Deleted (Ctrl+Z brings it back)",
                        ));
                        ui.close();
                    }
                    if ui.button(tr(if m.visible { "Hide" } else { "Show" })).clicked() {
                        *tree_cmd = Some((
                            Command::SetVisible {
                                target: ItemId::Body(m.id),
                                visible: !m.visible,
                            },
                            if m.visible { "Hidden" } else { "Shown" },
                        ));
                        ui.close();
                    }
                    if ui.button(tr("Rename")).clicked() {
                        self.rename = Some((ItemId::Body(m.id), m.name.clone()));
                        ui.close();
                    }
                });
            });
        }
    }

    /// The panel of the selected mesh: what it is, the check and its repairs, the scale.
    pub(super) fn mesh_selection_ui(&mut self, ui: &mut egui::Ui, id: BodyId) {
        let Some(mb) = self.doc.mesh(id).cloned() else {
            return;
        };
        // the check, made in the background when it is asked for
        if let Some((m, rx)) = &self.mesh_ui.checking {
            match rx.try_recv() {
                Ok(r) => {
                    let m = m.clone();
                    self.mesh_ui.report = Some((m, r));
                    self.mesh_ui.checking = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.mesh_ui.checking = None,
                Err(mpsc::TryRecvError::Empty) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(80)),
            }
        }
        ui.label(trf(
            "Mesh: {} (Delete removes it)",
            std::slice::from_ref(&mb.name),
        ));
        ui.weak(tr("F2 or a double click on the name renames it"));
        ui.label(trf("{} triangles", &[mb.mesh.triangles.len().to_string()]));
        if let Some((lo, hi)) = mb.mesh.bounding_box() {
            ui.label(trf(
                "Size {} × {} × {} mm",
                &[
                    fmt_len(hi[0] - lo[0]),
                    fmt_len(hi[1] - lo[1]),
                    fmt_len(hi[2] - lo[2]),
                ],
            ));
        }
        self.mesh_ops_ui(ui, id);
        self.mesh_convert_ui(ui, id, mb.mesh.triangles.len());
        // the check: the result stays, the button stays (to check again), and a repair is offered only where it helps
        let report = self
            .mesh_ui
            .report
            .as_ref()
            .filter(|(m, _)| Arc::ptr_eq(m, &mb.mesh))
            .map(|(_, r)| r.clone());
        if report.is_none() && self.mesh_ui.auto_check && self.mesh_ui.checking.is_none() {
            self.mesh_ui.auto_check = false;
            self.start_mesh_check(ui.ctx(), &mb.mesh);
        }
        let busy = self.mesh_ui.checking.is_some();
        ui.horizontal(|ui| {
            let r = ui.add_enabled(
                !busy,
                egui::Button::new(tr(if report.is_some() {
                    "Check again"
                } else {
                    "Check the mesh"
                })),
            );
            self.probe_widget("mesh_check", r.rect);
            if r.clicked() {
                self.start_mesh_check(ui.ctx(), &mb.mesh);
            }
            if busy {
                ui.spinner();
            }
        });
        if let Some(a) = &report {
            let idle = self.idle();
            if let Some(fix) = findings_ui(self, ui, a, idle, ("mesh_merge", "mesh_orient")) {
                self.mesh_ui.auto_check = true;
                self.submit(Command::MeshRepair {
                    body: id,
                    kind: rolidium_doc::RepairKind {
                        merge: fix == Fix::Join,
                        orient: fix == Fix::Turn,
                        split: fix == Fix::Split,
                    },
                });
            }
        }
        // the scale
        ui.add_space(4.0);
        ui.label(tr("Scale (factors)"));
        let mut apply = false;
        ui.horizontal(|ui| {
            for (k, name) in ["x", "y", "z"].iter().enumerate() {
                if self.mesh_ui.scale[k].is_empty() {
                    self.mesh_ui.scale[k] = "1".into();
                }
                ui.label(*name);
                let before = self.mesh_ui.scale[k].clone();
                let r = ui.add(egui::TextEdit::singleline(&mut self.mesh_ui.scale[k]).desired_width(46.0));
                self.probe_widget(&format!("mesh_scale_{name}"), r.rect);
                if self.mesh_ui.scale[k] != before && self.mesh_ui.uniform {
                    let v = self.mesh_ui.scale[k].clone();
                    self.mesh_ui.scale = [v.clone(), v.clone(), v];
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    apply = true;
                }
            }
        });
        ui.horizontal(|ui| {
            let r = ui.checkbox(&mut self.mesh_ui.uniform, tr("the same in all directions"));
            self.probe_widget("mesh_scale_uniform", r.rect);
            let r = ui.add_enabled(self.idle(), egui::Button::new(tr("Scale")));
            self.probe_widget("mesh_scale_apply", r.rect);
            if r.clicked() {
                apply = true;
            }
        });
        if apply {
            let f: Vec<Option<f64>> = self.mesh_ui.scale.iter().map(|t| parse_num(t)).collect();
            if let [Some(x), Some(y), Some(z)] = f[..] {
                if let Some((lo, hi)) = mb.mesh.bounding_box() {
                    let c = DVec3::new(
                        (lo[0] + hi[0]) / 2.0,
                        (lo[1] + hi[1]) / 2.0,
                        (lo[2] + hi[2]) / 2.0,
                    );
                    self.submit(Command::MeshScale {
                        body: id,
                        centre: c,
                        factors: DVec3::new(x, y, z),
                    });
                }
            } else {
                self.set_status("The scale factors must be numbers", true);
            }
        }
        ui.weak(tr(
            "M moves and turns the mesh, B mirrors it, T makes copies of it",
        ));
    }

    /// "Convert to a solid": the button, the accuracy, the rounding, whether the mesh stays; an estimate of the time is in the hint of the button.
    fn mesh_convert_ui(&mut self, ui: &mut egui::Ui, id: BodyId, triangles: usize) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr("Convert to a solid")).strong());
        if self.mesh_ui.conv_tol.is_empty() {
            self.mesh_ui.conv_tol = fmt_len(self.settings.convert_tolerance);
        }
        let ok = parse_num(&self.mesh_ui.conv_tol).filter(|t| (1e-4..=5.0).contains(t));
        let secs = (triangles as f64 / 20_000.0).max(0.1);
        let mut hint = trf(
            "{} triangles: the conversion takes about {} s",
            &[triangles.to_string(), format!("{secs:.1}")],
        );
        hint.push_str(". ");
        hint.push_str(&tr(
            "A solid works with every tool (round, combine, pattern, sizes). It takes longer and is a little off (within the accuracy). Organic and big models are better left as meshes",
        ));
        let r = ui
            .add_enabled(
                self.idle() && ok.is_some(),
                egui::Button::new(tr("Convert to solid")),
            )
            .on_hover_text(hint);
        self.probe_widget("mesh_convert", r.rect);
        let clicked = r.clicked();
        ui.horizontal(|ui| {
            ui.label(tr("Accuracy of the conversion (mm)"));
            let r = ui
                .add(egui::TextEdit::singleline(&mut self.mesh_ui.conv_tol).desired_width(40.0))
                .on_hover_text(tr(
                    "How far a point of the mesh may be from the surface of its face. The points of a mesh exported with a coarse tolerance lie a little off the surface they belong to (up to 0.05 mm): with a smaller number its round faces are not recognised and come out as many flat strips. 0.05 mm is the usual choice, up to 0.1 mm for a coarser mesh",
                ));
            self.probe_widget("mesh_convert_tol", r.rect);
        });
        let mut changed = false;
        let r = ui.checkbox(&mut self.settings.convert_round, tr("Round the sizes"));
        self.probe_widget("mesh_convert_round", r.rect);
        changed |= r.changed();
        let r = ui.checkbox(
            &mut self.settings.convert_keep,
            tr("Keep the original mesh, hidden"),
        );
        self.probe_widget("mesh_convert_keep", r.rect);
        changed |= r.changed();
        if triangles > 300_000 {
            ui.colored_label(
                Color32::from_rgb(230, 170, 60),
                tr("A big mesh: it is better left as a mesh (a solid of it is slow)"),
            );
        }
        if ok.is_none() {
            ui.colored_label(
                Color32::from_rgb(220, 90, 70),
                tr("The accuracy must be a number from 0.0001 to 5 mm"),
            );
        }
        if let (true, Some(t)) = (clicked, ok) {
            self.settings.convert_tolerance = t;
            changed = true;
            self.mesh_ui.select_new = true;
            self.submit(Command::ConvertMesh {
                body: id,
                tolerance: t,
                round: self.settings.convert_round,
                keep: self.settings.convert_keep,
            });
            self.set_status("Converting the mesh to a solid… (Esc stops it)", false);
        }
        if changed {
            self.settings.save();
        }
    }

    /// What the conversion that made the selected solid did: faces by kind, what is not recognised, the largest deviation, the volume and the time.
    pub(super) fn conversion_report_ui(&mut self, ui: &mut egui::Ui, body: BodyId) {
        let Some(r) = rolidium_doc::meshes::conversion_report(body) else {
            return;
        };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr("Made from a mesh")).strong());
        let names = ["Plane", "Cylinder", "Cone", "Sphere", "Torus", "Other"];
        let kinds: Vec<String> = r
            .kinds
            .iter()
            .zip(names)
            .filter(|(n, _)| **n > 0)
            .map(|(n, k)| format!("{n} × {}", tr(k)))
            .collect();
        ui.label(trf("Faces: {}", &[kinds.join(", ")]));
        ui.label(trf(
            "Not recognised as a flat piece (single triangles): {} faces, {} % of the surface",
            &[r.single.to_string(), format!("{:.1}", r.single_share * 100.0)],
        ));
        ui.label(trf(
            "Largest deviation from the mesh: {} mm (accuracy {} mm)",
            &[format!("{:.4}", r.max_deviation), fmt_len(r.tolerance)],
        ));
        let dv = if r.volume_mesh.abs() > 1e-9 {
            (r.volume_solid - r.volume_mesh) / r.volume_mesh * 100.0
        } else {
            0.0
        };
        ui.label(trf(
            "Volume: {} mm³ (the mesh {} mm³, difference {} %)",
            &[
                format!("{:.1}", r.volume_solid),
                format!("{:.1}", r.volume_mesh),
                format!("{dv:+.3}"),
            ],
        ));
        ui.label(trf(
            "Made in {} s from {} triangles{}",
            &[
                format!("{:.2}", r.seconds),
                r.triangles.to_string(),
                if r.kept {
                    format!(" ({})", tr("the mesh is kept, hidden"))
                } else {
                    String::new()
                },
            ],
        ));
    }

    /// The check of a mesh, in the background.
    fn start_mesh_check(&mut self, ctx: &egui::Context, mesh: &Arc<TriMesh>) {
        let (tx, rx) = mpsc::channel();
        let (m2, ctx) = (mesh.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(check::analyse(&m2));
            ctx.request_repaint();
        });
        self.mesh_ui.checking = Some((mesh.clone(), rx));
    }

    // ---- reading and the dialog ----

    pub(super) fn import_stl_dialog(&mut self) {
        self.file_dialog = Some(self.new_file_dialog(Purpose::ImportStl, ""));
    }

    /// Reads STL files in the background; the dialog of the units follows.
    pub(super) fn start_stl_read(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if !self.idle() {
            self.mesh_ui.queued.extend(paths);
            self.set_status("The files are read when the running operation is done", false);
            return;
        }
        // the files that are imported are in the list of the recent files like the documents (a click on one imports it again)
        for p in &paths {
            self.settings.remember(&p.display().to_string());
        }
        self.settings.save();
        if self.worker.send(Work::ReadStl { paths }) {
            self.busy = Busy::File;
            self.set_status("Reading the file…", false);
        }
    }

    /// Files dropped into the window: the STL files are imported, the rest is said to be skipped. A scripted test names its files in
    /// the file `ROLIDIUM_DROP` (the same way: the real drop of the window system cannot be made by a script).
    pub(super) fn handle_drops(&mut self, ctx: &egui::Context) {
        let mut paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if self.probe.is_some() {
            if std::env::var_os("ROLIDIUM_DROP_POLL").is_some() {
                // a test that counts the frames the program draws by itself (the probe does not wake it) names the files this way too: look now and then
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            if let Some(f) = std::env::var_os("ROLIDIUM_DROP") {
                if let Ok(text) = std::fs::read_to_string(&f) {
                    let _ = std::fs::remove_file(&f);
                    paths.extend(
                        text.lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(PathBuf::from),
                    );
                }
            }
        }
        if paths.is_empty() {
            return;
        }
        self.mesh_ui.dropped += paths.len() as u64;
        let (stl, other): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| is_stl(p));
        if !other.is_empty() && stl.is_empty() {
            self.set_status("Only STL and 3MF files can be dropped into the window", true);
            return;
        }
        self.start_stl_read(stl);
    }

    /// The files were read: the dialog shows them.
    pub(super) fn stl_read(&mut self, loaded: Vec<Result<StlLoaded, String>>) {
        let mut items = Vec::new();
        let mut failed = Vec::new();
        for l in loaded {
            match l {
                Ok(s) => items.push(ImportItem {
                    name: s.name,
                    mesh: s.mesh,
                    analysis: s.analysis,
                    fixed_unit: s.fixed_unit,
                    flat_share: s.flat_share,
                    note: String::new(),
                }),
                Err(e) => failed.push(e),
            }
        }
        if items.is_empty() {
            self.set_status(failed.first().cloned().unwrap_or_default(), true);
            return;
        }
        self.set_status("", false);
        let as_solid = import_advice(&items).1;
        self.mesh_ui.dialog = Some(ImportDialog {
            items,
            units: UnitChoice::Mm,
            custom: "1".into(),
            as_solid,
            failed,
            repairing: None,
        });
    }

    fn import_done(&mut self, d: ImportDialog) {
        let Some(f) = d.factor() else { return };
        let meshes: Vec<rolidium_doc::NewMesh> = d
            .items
            .into_iter()
            .map(|mut i| {
                if (f - 1.0).abs() > 1e-12 && !i.fixed_unit {
                    transform::scale(&mut i.mesh, [0.0; 3], [f, f, f]);
                }
                rolidium_doc::NewMesh {
                    name: i.name,
                    verified: i.analysis.report.is_watertight(),
                    mesh: Arc::new(i.mesh),
                }
            })
            .collect();
        let n = meshes.len();
        self.pending = None;
        self.end_tools();
        if d.as_solid {
            // they become solids as soon as they are in the document
            self.mesh_ui.convert_after = Some(self.doc.meshes().iter().map(|m| m.id).collect());
        }
        self.submit(Command::AddMeshes { meshes });
        self.fitted = false;
        self.set_status(trf("Imported {} mesh(es) from STL", &[n.to_string()]), false);
    }

    /// The dialog after a read: the size, the units, the check and the repairs.
    pub(super) fn import_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.mesh_ui.dialog.take() else {
            return;
        };
        // a repair that was running is done
        if let Some(rx) = &d.repairing {
            match rx.try_recv() {
                Ok((i, mesh, analysis, note)) => {
                    if let Some(it) = d.items.get_mut(i) {
                        it.mesh = mesh;
                        it.analysis = analysis;
                        it.note = note;
                    }
                    d.repairing = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => d.repairing = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        let mut action: Option<bool> = None; // Some(true) import, Some(false) cancel
        let mut repair: Option<(usize, bool, bool)> = None;
        let factor = d.factor();
        let working = d.repairing.is_some();
        let win = egui::Window::new(tr("Import STL or 3MF"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(430.0);
                for e in &d.failed {
                    ui.colored_label(Color32::from_rgb(220, 90, 70), e);
                }
                for (k, it) in d.items.iter().enumerate() {
                    ui.separator();
                    ui.label(egui::RichText::new(&it.name).strong());
                    let size = it.mesh.bounding_box().map(|(lo, hi)| {
                        let f = if it.fixed_unit { 1.0 } else { factor.unwrap_or(1.0) };
                        [(hi[0] - lo[0]) * f, (hi[1] - lo[1]) * f, (hi[2] - lo[2]) * f]
                    });
                    ui.label(trf("{} triangles", &[it.mesh.triangles.len().to_string()]));
                    if let Some(s) = size {
                        ui.label(trf(
                            "Size {} × {} × {} mm",
                            &[fmt_len(s[0]), fmt_len(s[1]), fmt_len(s[2])],
                        ));
                    }
                    let ids = (format!("stl_merge_{k}"), format!("stl_orient_{k}"));
                    if let Some(fix) = findings_ui(self, ui, &it.analysis, !working, (&ids.0, &ids.1)) {
                        repair = Some((k, fix == Fix::Join, fix == Fix::Turn));
                    }
                    if !it.note.is_empty() {
                        ui.weak(&it.note);
                    }
                }
                ui.separator();
                ui.label(tr("Units of the file"));
                if d.items.iter().any(|i| i.fixed_unit) {
                    ui.weak(tr("The objects of a 3MF file keep the unit of their file"));
                }
                ui.horizontal(|ui| {
                    for (u, label, id) in [
                        (UnitChoice::Mm, tr("millimetres"), "stl_units_mm"),
                        (UnitChoice::Inch, tr("inches"), "stl_units_inch"),
                        (UnitChoice::Custom, tr("custom scale"), "stl_units_custom"),
                    ] {
                        let r = ui.radio_value(&mut d.units, u, label);
                        self.probe_widget(id, r.rect);
                    }
                });
                if d.units == UnitChoice::Custom {
                    ui.horizontal(|ui| {
                        ui.label(tr("1 unit of the file is"));
                        let r = ui.add(egui::TextEdit::singleline(&mut d.custom).desired_width(70.0));
                        self.probe_widget("stl_custom_field", r.rect);
                        ui.label("mm");
                    });
                    if factor.is_none() {
                        ui.colored_label(
                            Color32::from_rgb(220, 90, 70),
                            tr("The scale must be a positive number"),
                        );
                    }
                }
                ui.separator();
                let advice = import_advice(&d.items);
                ui.label(tr("Import as"));
                ui.horizontal(|ui| {
                    let r = ui.radio_value(&mut d.as_solid, false, tr("mesh"));
                    self.probe_widget("stl_as_mesh", r.rect);
                    let r = ui.radio_value(&mut d.as_solid, true, tr("solid"));
                    self.probe_widget("stl_as_solid", r.rect);
                });
                ui.weak(advice.0.clone());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ok = ui.add_enabled(factor.is_some() && !working, egui::Button::new(tr("Import")));
                    self.probe_widget("stl_import_ok", ok.rect);
                    if ok.clicked() {
                        action = Some(true);
                    }
                    let no = ui.button(tr("Cancel"));
                    self.probe_widget("stl_import_cancel", no.rect);
                    if no.clicked() {
                        action = Some(false);
                    }
                    if working {
                        ui.spinner();
                    }
                });
            });
        if let Some(w) = win {
            self.probe_widget("stl_dialog", w.response.rect);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            action = Some(false);
        }
        if let Some((k, merge, orient)) = repair {
            if let Some(it) = d.items.get(k) {
                let mut mesh = it.mesh.clone();
                let (tx, rx) = mpsc::channel();
                d.repairing = Some(rx);
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let merged = if merge {
                        let tol = check::merge_tolerance(&mesh);
                        check::merge_vertices(&mut mesh, tol)
                    } else {
                        0
                    };
                    let turned = if orient {
                        check::orient_normals(&mut mesh)
                    } else {
                        0
                    };
                    let analysis = check::analyse(&mesh);
                    let note = repair_sentence(merged, turned, 0);
                    let _ = tx.send((k, mesh, analysis, note));
                    ctx2.request_repaint();
                });
            }
        }
        match action {
            Some(true) => self.import_done(d),
            Some(false) => self.set_status("Import cancelled", false),
            None => self.mesh_ui.dialog = Some(d),
        }
    }

    // ---- walls and holes, in the background ----

    /// Once a frame: collects the result of the search for walls and holes, and starts one for a mesh that has none.
    pub(super) fn mesh_tick(&mut self, ctx: &egui::Context) {
        // a preview belongs to the body that is selected
        if let Some(p) = &self.preview_mesh {
            let stale = match p.hides {
                Some(h) => {
                    self.body_sel != Some(h) && !(self.tool == Tool::Shell && self.shell.body == Some(h))
                }
                // (the body of a loft that the Loft tool shows belongs to no selected body)
                None => {
                    !self.simplify_result_for(self.body_sel)
                        && !(self.tool == Tool::Loft && self.loft.shown.is_some())
                }
            };
            // (a preview that is kept while the command of its tool runs belongs to no tool any more, and is not stale)
            if stale && !self.hold_preview {
                self.drop_mesh_previews();
            }
        }
        if let Some(job) = &self.mesh_ui.job {
            match job.rx.try_recv() {
                Ok(Some(r)) => {
                    let mesh = job.mesh.clone();
                    let secs = job.started.elapsed().as_secs_f32();
                    self.mesh_ui.job = None;
                    rolidium_doc::display::keep_regions(&mesh, Arc::new(r));
                    log(&format!("regions of a mesh found in {secs:.2} s"));
                    self.mesh_ui.rebuild = true;
                }
                Ok(None) => {
                    self.mesh_ui.skip.push(job.mesh.clone());
                    self.mesh_ui.job = None;
                    self.set_status(
                        "Stopped: the walls and holes of the mesh are not shown (the mesh can still be moved, turned and scaled)",
                        false,
                    );
                }
                Err(mpsc::TryRecvError::Disconnected) => self.mesh_ui.job = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100))
                }
            }
        }
        if self.idle() && !self.mesh_ui.queued.is_empty() && self.mesh_ui.dialog.is_none() {
            let paths = std::mem::take(&mut self.mesh_ui.queued);
            self.start_stl_read(paths);
        }
        if self.idle() {
            if let Some(before) = self.mesh_ui.convert_after.take() {
                self.mesh_ui.convert_queue = self
                    .doc
                    .meshes()
                    .iter()
                    .map(|m| m.id)
                    .filter(|id| !before.contains(id))
                    .collect();
            }
            if let Some(id) = self.mesh_ui.convert_queue.first().copied() {
                self.mesh_ui.convert_queue.remove(0);
                if self.doc.mesh(id).is_some() {
                    self.submit(Command::ConvertMesh {
                        body: id,
                        tolerance: self.settings.convert_tolerance,
                        round: self.settings.convert_round,
                        keep: false,
                    });
                    self.set_status("Converting the mesh to a solid… (Esc stops it)", false);
                }
            }
        }
        if self.mesh_ui.rebuild && self.idle() {
            self.mesh_ui.rebuild = false;
            self.request_meshes();
        }
        if self.mesh_ui.job.is_none() && self.idle() && !self.mesh_ui.rebuild {
            let todo = self
                .doc
                .meshes()
                .iter()
                .filter(|m| m.visible)
                .find(|m| {
                    rolidium_doc::display::regions_of(&m.mesh).is_none()
                        && !self.mesh_ui.skip.iter().any(|s| Arc::ptr_eq(s, &m.mesh))
                })
                .map(|m| m.mesh.clone());
            if let Some(mesh) = todo {
                let progress = Arc::new(AtomicU32::new(0));
                let cancel = Arc::new(AtomicBool::new(false));
                let (tx, rx) = mpsc::channel();
                let (m2, p2, c2, ctx2) = (mesh.clone(), progress.clone(), cancel.clone(), ctx.clone());
                // for the scripted tests: the search is made slower by this many ms at every report, so that its progress and Cancel can be tried reliably
                let slow = std::env::var("ROLIDIUM_TEST_REGIONS_DELAY_MS")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok());
                let spawned = std::thread::Builder::new()
                    .name("mesh-regions".into())
                    .spawn(move || {
                        let r = regions::find_with(&m2, 3.0, 4, &mut |f| {
                            if let Some(ms) = slow {
                                std::thread::sleep(std::time::Duration::from_millis(ms));
                            }
                            p2.store((f * 1000.0) as u32, Ordering::Relaxed);
                            !c2.load(Ordering::Relaxed)
                        });
                        let _ = tx.send(r);
                        ctx2.request_repaint();
                    });
                if spawned.is_ok() {
                    self.mesh_ui.job = Some(RegionJob {
                        mesh,
                        progress,
                        cancel,
                        rx,
                        started: Instant::now(),
                    });
                }
            }
        }
    }

    /// The little window with the progress of the search for walls and holes, and its Cancel button.
    #[allow(deprecated)]
    pub(super) fn mesh_overlay(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(job) = &self.mesh_ui.job else { return };
        if job.started.elapsed() < std::time::Duration::from_millis(250) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let frac = job.fraction();
        let mut cancel = false;
        let mut at = None;
        egui::Area::new(egui::Id::new("mesh_regions_overlay"))
            .fixed_pos(Pos2::new(rect.center().x - 170.0, rect.min.y + 52.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(trf(
                            "Looking for walls and holes… {} %",
                            &[format!("{:.0}", frac * 100.0)],
                        ));
                        ui.add(egui::ProgressBar::new(frac).desired_width(90.0));
                        let r = ui.button(tr("Cancel"));
                        at = Some(r.rect);
                        if r.clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if let Some(r) = at {
            self.probe_widget("mesh_job_cancel", r);
        }
        if cancel {
            log("the search for walls and holes is stopped by the person");
            if let Some(j) = &self.mesh_ui.job {
                j.cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    // ---- commands of a face become commands of a mesh ----

    /// The wall or the hole of a mesh that a "face" of its entry is, as the search found it.
    fn mesh_region(&self, body: BodyId, face: u32) -> Result<MeshRegion, String> {
        let mb = self
            .doc
            .mesh(body)
            .ok_or_else(|| tr("The body no longer exists"))?;
        let Some(r) = rolidium_doc::display::regions_of(&mb.mesh) else {
            return Err(tr("The walls and holes of the mesh are still being looked for"));
        };
        let f = face as usize;
        if f >= 1 && f <= r.planes.len() {
            Ok(MeshRegion::Wall(Arc::new(r.planes[f - 1].clone())))
        } else if f > r.planes.len() && f - 1 - r.planes.len() < r.cylinders.len() {
            Ok(MeshRegion::Hole(Arc::new(
                r.cylinders[f - 1 - r.planes.len()].clone(),
            )))
        } else {
            Err(tr("This part of the mesh is not a flat wall or a round hole"))
        }
    }

    /// Whether the round region of a mesh is a hole (else a pin); `None` when it is not a round region.
    pub(super) fn mesh_hole_is_hole(&self, body: BodyId, face: u32) -> Option<bool> {
        match self.mesh_region(body, face).ok()? {
            MeshRegion::Hole(h) => Some(h.is_hole),
            MeshRegion::Wall(_) => None,
        }
    }

    /// A command that names a face or a body of a mesh: what the mesh does for it (a pull of a wall, the diameter of a hole), or why it cannot.
    pub(super) fn mesh_translate(&self, command: Command) -> Result<Command, String> {
        let is_mesh = |b: &BodyId| self.doc.mesh(*b).is_some();
        match &command {
            Command::PullFace { body, face, distance, mode } if is_mesh(body) => {
                match self.mesh_region(*body, face.0)? {
                    MeshRegion::Wall(wall) => Ok(Command::MeshPull {
                        body: *body,
                        wall,
                        distance: mode.apply(*distance),
                        tilt: self.mesh_ui.tilt,
                    }),
                    // a hole or a pin of a mesh: the face moves along its normal, the diameter changes
                    MeshRegion::Hole(h) => {
                        let new_r = if h.is_hole { h.radius - distance } else { h.radius + distance };
                        // a diameter of nothing closes the hole (the pin is taken off): the cylinder is joined to the mesh or cut out of it with Manifold
                        Ok(Command::MeshHole {
                            body: *body,
                            hole: h,
                            diameter: (2.0 * new_r).max(0.0),
                        })
                    }
                }
            }
            Command::SetCylinderDiameter { body, face, diameter } if is_mesh(body) => {
                match self.mesh_region(*body, face.0)? {
                    MeshRegion::Hole(hole) => Ok(Command::MeshHole {
                        body: *body,
                        hole,
                        diameter: *diameter,
                    }),
                    MeshRegion::Wall(_) => Err(tr("This wall is not a round hole or pin")),
                }
            }
            Command::FilletEdges { body, .. }
            | Command::ChamferAngled { body, .. }
            | Command::EditBlend { body, .. }
            | Command::EditChamfer { body, .. }
            | Command::SetCapDiameter { body, .. }
            | Command::MoveFeature { body, .. }
            | Command::AddFeatureLink { body, .. }
            | Command::RevolveFace { body, .. }
            | Command::SetMaterial { body, .. }
                if is_mesh(body) =>
            {
                Err(tr("A mesh cannot be rounded or changed like a solid yet. What works on a mesh: pull a flat wall, the diameter of a hole, move, turn, mirror, scale and copies"))
            }
            Command::AddLink { sources, kind, .. }
                if sources.iter().any(is_mesh)
                    && !(sources.iter().all(is_mesh)
                        && matches!(
                            kind,
                            rolidium_doc::LinkKind::Linear(..)
                                | rolidium_doc::LinkKind::Circular(..)
                                | rolidium_doc::LinkKind::Mirror(_)
                        )) =>
            {
                Err(tr("A mesh and a solid cannot be patterned together; select only meshes or only solids"))
            }
            _ => Ok(command),
        }
    }

    /// Whether a wall of a mesh can be pulled by `distance` (None: it can, or it is no wall of a mesh whose walls are known), and if not, why. The plan of the wall is
    /// made once and kept while the same wall is asked about.
    pub(super) fn mesh_pull_check(
        &mut self,
        body: BodyId,
        face: u32,
        distance: f64,
    ) -> Option<rolidium_mesh::edit::EditError> {
        let (mesh, verified) = self.doc.mesh(body).map(|m| (m.mesh.clone(), m.verified))?;
        let regions = rolidium_doc::display::regions_of(&mesh)?;
        let f = face as usize;
        if f < 1 || f > regions.planes.len() {
            return None;
        }
        if !verified {
            return Some(rolidium_mesh::edit::EditError::NotClean);
        }
        let hit = self
            .mesh_ui
            .plan
            .as_ref()
            .is_some_and(|c| c.body == body && c.face == face && Arc::ptr_eq(&c.mesh, &mesh));
        if !hit {
            let plan = rolidium_mesh::edit::PullPlan::new(&mesh, &regions.planes[f - 1]);
            self.mesh_ui.plan = Some(PlanCache {
                body,
                face,
                mesh: mesh.clone(),
                regions: regions.clone(),
                plan,
            });
        }
        let c = self.mesh_ui.plan.as_ref()?;
        c.plan
            .check(&c.mesh, &c.regions.planes[f - 1], distance, self.mesh_ui.tilt)
            .err()
    }

    /// The sentence that says why a wall of a mesh cannot be moved by `distance`, with how far it can be moved in that direction: the same check for the mouse, a
    /// typed number, "Up to" and the distance to the opposite wall. `None` when it can be done.
    pub(super) fn mesh_pull_refusal(&mut self, body: BodyId, face: u32, distance: f64) -> Option<String> {
        use rolidium_mesh::edit::EditError;
        let e = self.mesh_pull_check(body, face, distance)?;
        let mut text = tr(&e.to_string());
        if matches!(e, EditError::Collapses | EditError::SelfIntersects) {
            let tilt = self.mesh_ui.tilt;
            if let Some(c) = self.mesh_ui.plan.as_ref() {
                let wall = &c.regions.planes[face as usize - 1];
                let most = c.plan.max_distance(&c.mesh, wall, distance, tilt);
                let n = wall.normal;
                let dir = [n[0], n[1], n[2]].map(|v| v * distance.signum());
                let word = if dir[2].abs() >= dir[0].abs().max(dir[1].abs()) {
                    if dir[2] > 0.0 {
                        "up"
                    } else {
                        "down"
                    }
                } else if dir[0].abs() >= dir[1].abs() {
                    if dir[0] > 0.0 {
                        "towards +X"
                    } else {
                        "towards -X"
                    }
                } else if dir[1] > 0.0 {
                    "towards +Y"
                } else {
                    "towards -Y"
                };
                text.push(' ');
                if most < 0.01 {
                    text.push_str(&tr("The wall cannot be moved in this direction at all"));
                } else {
                    text.push_str(&trf(
                        "The wall can be moved {} mm {} at most",
                        &[fmt_len(most), tr(word)],
                    ));
                }
            }
        }
        Some(text)
    }

    /// What a round surface of a mesh is called: a hole, a pin (the whole way round) or a part of a cylinder (a rounded edge).
    pub(super) fn mesh_round_kind(&self, body: BodyId, face: u32) -> &'static str {
        match self.mesh_region(body, face) {
            Ok(MeshRegion::Hole(c)) if c.arc < std::f64::consts::PI * 4.0 / 3.0 => "Cylindrical surface",
            Ok(MeshRegion::Hole(c)) if !c.is_hole => "Pin",
            _ => "Hole",
        }
    }

    /// The "face" 0 of a mesh is what no wall or hole covers.
    pub(super) fn is_mesh_rest(&self, body: BodyId, face: u32) -> bool {
        face == 0 && self.doc.mesh(body).is_some()
    }
}

pub enum MeshRegion {
    Wall(Arc<regions::Plane>),
    Hole(Arc<regions::Cylinder>),
}

pub(super) fn fmt_len(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

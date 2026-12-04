// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The panel Analysis of the document column (0.5, D122): the strength analysis of a body. The material comes from the list of the materials, the faces that are held and the faces that are loaded
//! (a force in newtons with a direction, or a pressure) are the ones marked in the view when the button is pressed, a printed material asks for the direction of printing. The calculation runs on
//! a thread of its own with a progress and Cancel, on up to three meshes until the stress that can be believed has settled; the result is the map of the von Mises stress with a scale, the
//! deformation that a slider makes larger, the smallest safety factor with its place and the state of the settling. The setup is saved in the file (`analysis` in `manifest.json`, docs/FILE-FORMAT.md),
//! and the tool `analyze` of the MCP uses the same setup when it is given none.

use super::*;
use crate::i18n::{tr, trf};
use rolidium_cli::analyze::{solve_settled, stress_image_with, Settled, SetupFile};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;

/// A face that holds or loads, found again by a point on it (the numbers of faces change with every operation).
#[derive(Clone, Debug, PartialEq)]
pub struct FaceSpec {
    pub body: usize,
    pub point: [f64; 3],
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadSpec {
    /// A force in newtons: the direction (a vector of length 1) and the size.
    Force {
        face: FaceSpec,
        newtons: f64,
        dir: [f64; 3],
    },
    Pressure {
        face: FaceSpec,
        mpa: f64,
    },
}

/// The setup of the analysis that is saved in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub material: String,
    pub size: String,
    pub fixed: Vec<FaceSpec>,
    pub loads: Vec<LoadSpec>,
    /// The direction of printing (0, 1, 2: X, Y, Z) and the strength across the layers in per cent of the strength along them.
    pub print_axis: usize,
    pub print_percent: f64,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            material: "aluminium 6061-T6".into(),
            size: String::new(),
            fixed: Vec::new(),
            loads: Vec::new(),
            print_axis: 2,
            print_percent: 50.0,
        }
    }
}

fn face_json(f: &FaceSpec) -> Value {
    json!({"body": f.body, "point": f.point, "label": f.label})
}

fn face_from(v: &Value) -> Option<FaceSpec> {
    let p = v.get("point")?.as_array()?;
    Some(FaceSpec {
        body: v.get("body")?.as_u64()? as usize,
        point: [p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?],
        label: v.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    })
}

impl Saved {
    pub fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "material": self.material,
            "size": self.size,
            "fixed": self.fixed.iter().map(face_json).collect::<Vec<_>>(),
            "loads": self.loads.iter().map(|l| match l {
                LoadSpec::Force { face, newtons, dir } => json!({"kind": "force", "face": face_json(face), "newtons": newtons, "dir": dir}),
                LoadSpec::Pressure { face, mpa } => json!({"kind": "pressure", "face": face_json(face), "mpa": mpa}),
            }).collect::<Vec<_>>(),
            "print_axis": self.print_axis,
            "print_percent": self.print_percent,
        })
    }

    pub fn from_json(v: &Value) -> Option<Saved> {
        let d = Saved::default();
        let fixed = v.get("fixed")?.as_array()?.iter().filter_map(face_from).collect();
        let loads = v
            .get("loads")?
            .as_array()?
            .iter()
            .filter_map(|l| {
                let face = face_from(l.get("face")?)?;
                match l.get("kind")?.as_str()? {
                    "force" => {
                        let a = l.get("dir")?.as_array()?;
                        Some(LoadSpec::Force {
                            face,
                            newtons: l.get("newtons")?.as_f64()?,
                            dir: [a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?],
                        })
                    }
                    "pressure" => Some(LoadSpec::Pressure {
                        face,
                        mpa: l.get("mpa")?.as_f64()?,
                    }),
                    _ => None,
                }
            })
            .collect();
        Some(Saved {
            material: v
                .get("material")
                .and_then(|x| x.as_str())
                .unwrap_or(&d.material)
                .to_string(),
            size: v.get("size").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            fixed,
            loads,
            print_axis: v
                .get("print_axis")
                .and_then(|x| x.as_u64())
                .map_or(d.print_axis, |x| (x as usize).min(2)),
            print_percent: v
                .get("print_percent")
                .and_then(|x| x.as_f64())
                .unwrap_or(d.print_percent),
        })
    }

    /// The setup as the analysis wants it (an error that says what is missing).
    pub fn setup_file(&self) -> Result<SetupFile, String> {
        rolidium_cli::analyze::setup_from_saved(&self.to_json()).map_err(|e| tr(&e))
    }
}

/// A calculation that is running on its thread.
struct Job {
    rx: Receiver<Result<Settled, String>>,
    progress: Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
    started: std::time::Instant,
}

/// What is shown of the last result.
struct Shown {
    settled: Settled,
    body_name: String,
    seconds: f64,
    /// How much larger than the natural size the deformation is drawn (1: the size chosen so that it is seen; 0: the part as it was).
    exaggeration: f32,
    drawn: f32,
    texture: Option<egui::TextureHandle>,
}

pub struct AnalysisUi {
    pub saved: Saved,
    /// The document the setup was read from (a new or opened document is read again).
    lineage: Option<u64>,
    force_newtons: String,
    force_dir: usize,
    pressure_mpa: String,
    job: Option<Job>,
    shown: Option<Shown>,
    error: Option<String>,
    /// The setup that was last written into the document.
    written: Option<Saved>,
}

impl Default for AnalysisUi {
    fn default() -> Self {
        AnalysisUi {
            saved: Saved::default(),
            lineage: None,
            force_newtons: "100".into(),
            force_dir: 0,
            pressure_mpa: "1".into(),
            job: None,
            shown: None,
            error: None,
            written: None,
        }
    }
}

const DIRECTIONS: [(&str, [f64; 3]); 6] = [
    ("+X", [1.0, 0.0, 0.0]),
    ("-X", [-1.0, 0.0, 0.0]),
    ("+Y", [0.0, 1.0, 0.0]),
    ("-Y", [0.0, -1.0, 0.0]),
    ("+Z", [0.0, 0.0, 1.0]),
    ("-Z", [0.0, 0.0, -1.0]),
];

const IMAGE_W: usize = 560;
const IMAGE_H: usize = 320;

impl App {
    /// Reads the saved setup when another document is shown, and writes it into the document when it changed.
    fn analysis_sync(&mut self) {
        let lineage = self.doc.lineage();
        if self.analysis.lineage != Some(lineage) {
            self.analysis.lineage = Some(lineage);
            self.analysis.shown = None;
            self.analysis.error = None;
            self.analysis.saved = self
                .doc
                .extras
                .manifest
                .get("analysis")
                .and_then(Saved::from_json)
                .unwrap_or_default();
            self.analysis.written = Some(self.analysis.saved.clone());
        } else if self.analysis.written.as_ref() != Some(&self.analysis.saved) {
            let empty = self.analysis.saved.fixed.is_empty() && self.analysis.saved.loads.is_empty();
            if empty {
                self.doc.extras.manifest.remove("analysis");
            } else {
                self.doc
                    .extras
                    .manifest
                    .insert("analysis".into(), self.analysis.saved.to_json());
            }
            self.analysis.written = Some(self.analysis.saved.clone());
        }
    }

    /// A point on a face of a body (the middle of its first triangle), for the setup.
    fn analysis_face(&self, body: BodyId, face: u32) -> Option<FaceSpec> {
        let index = self.doc.bodies().iter().position(|b| b.id == body)?;
        let m = self.meshes.iter().find(|m| m.id == body)?;
        let mesh = &m.mesh;
        let t = (0..mesh.tri_face.len()).find(|t| mesh.tri_face[*t] == face)?;
        let p = |k: usize| mesh.positions[mesh.indices[3 * t + k] as usize];
        let c = (p(0) + p(1) + p(2)) / 3.0;
        Some(FaceSpec {
            body: index + 1,
            point: [f64::from(c.x), f64::from(c.y), f64::from(c.z)],
            label: format!("{} #{}", self.doc.bodies()[index].name, face),
        })
    }

    fn analysis_selected_faces(&self) -> Vec<FaceSpec> {
        self.selection
            .iter()
            .filter_map(|(b, f)| self.analysis_face(*b, *f))
            .collect()
    }

    fn analysis_start(&mut self) {
        if self.analysis.job.is_some() {
            return;
        }
        self.analysis.error = None;
        let sf = match self.analysis.saved.setup_file() {
            Ok(s) => s,
            Err(e) => {
                self.analysis.error = Some(e);
                return;
            }
        };
        let Some(body) = self.doc.bodies().get(sf.body.saturating_sub(1)) else {
            self.analysis.error = Some(tr("The body of the analysis is not in the document"));
            return;
        };
        let (solid, name) = (body.solid.clone(), body.name.clone());
        let size = match sf.size {
            Some(s) => s,
            None => {
                let Ok(p) = solid.props() else {
                    self.analysis.error = Some(tr("The size of the body is not known"));
                    return;
                };
                let ext = p.max - p.min;
                (ext.max_element() / 20.0)
                    .min(ext.min_element() / 3.0)
                    .max(ext.max_element() / 60.0)
            }
        };
        let (tx, rx) = channel();
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (p2, c2, ctx) = (progress.clone(), cancel.clone(), self.egui_ctx.clone());
        let started = std::time::Instant::now();
        let _ = std::thread::Builder::new()
            .name("rolidium-analysis".into())
            .stack_size(256 << 20)
            .spawn(move || {
                let tell = |s: &str| {
                    if let Ok(mut g) = p2.lock() {
                        *g = s.to_string();
                    }
                    ctx.request_repaint();
                };
                let stop = || c2.load(Ordering::Relaxed);
                let r = solve_settled(&sf, &solid, size, false, &tell, &stop);
                let _ = tx.send(r);
                ctx.request_repaint();
            });
        self.analysis.job = Some(Job {
            rx,
            progress,
            cancel,
            started,
        });
        self.analysis.shown = Some(Shown {
            settled: Settled {
                levels: Vec::new(),
                text: String::new(),
                settled: None,
            },
            body_name: name,
            seconds: 0.0,
            exaggeration: 1.0,
            drawn: -1.0,
            texture: None,
        });
        self.set_status("Calculating the strength of the body", false);
    }

    /// Once a frame: takes the result of the calculation when it is ready.
    pub(super) fn analysis_tick(&mut self) {
        let Some(job) = &self.analysis.job else { return };
        self.egui_ctx
            .request_repaint_after(std::time::Duration::from_millis(300));
        match job.rx.try_recv() {
            Ok(Ok(settled)) => {
                let secs = job.started.elapsed().as_secs_f64();
                self.analysis.job = None;
                if let Some(s) = &mut self.analysis.shown {
                    s.settled = settled;
                    s.seconds = secs;
                    s.drawn = -1.0;
                }
                self.set_status("The strength analysis is done", false);
            }
            Ok(Err(e)) => {
                self.analysis.job = None;
                self.analysis.shown = None;
                if e.contains("Cancelled") {
                    self.set_status("The strength analysis was cancelled", false);
                } else {
                    self.analysis.error = Some(e);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.analysis.job = None;
            }
        }
    }

    /// Draws the map of the stress again when the slider moved (the deformation is drawn by the processor, a fraction of a second).
    fn analysis_image(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.analysis.shown else { return };
        let Some((_, a, _)) = s.settled.levels.last() else {
            return;
        };
        if (s.drawn - s.exaggeration).abs() < 1e-6 && s.texture.is_some() {
            return;
        }
        let rgba = stress_image_with(
            a,
            "iso",
            IMAGE_W as u32,
            IMAGE_H as u32,
            f64::from(s.exaggeration),
        );
        let img = egui::ColorImage::from_rgba_unmultiplied([IMAGE_W, IMAGE_H], &rgba);
        s.texture = Some(ctx.load_texture("analysis-stress", img, egui::TextureOptions::LINEAR));
        s.drawn = s.exaggeration;
    }

    fn face_rows(&mut self, ui: &mut egui::Ui, what: &str) {
        let mut remove: Option<usize> = None;
        match what {
            "fixed" => {
                for (i, f) in self.analysis.saved.fixed.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} {}", tr("Held:"), f.label));
                        if ui.small_button("x").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    self.analysis.saved.fixed.remove(i);
                }
            }
            _ => {
                for (i, l) in self.analysis.saved.loads.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let text = match l {
                            LoadSpec::Force { face, newtons, dir } => {
                                let d = DIRECTIONS.iter().find(|d| d.1 == *dir).map_or("", |d| d.0);
                                format!("{} {newtons} N {d} - {}", tr("Force"), face.label)
                            }
                            LoadSpec::Pressure { face, mpa } => {
                                format!("{} {mpa} MPa - {}", tr("Pressure"), face.label)
                            }
                        };
                        ui.label(text);
                        if ui.small_button("x").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    self.analysis.saved.loads.remove(i);
                }
            }
        }
    }

    /// What the probe of the window tests says about the analysis.
    pub(super) fn analysis_probe(&self) -> serde_json::Value {
        let a = &self.analysis;
        let result = a.shown.as_ref().and_then(|s| s.settled.levels.last());
        json!({
            "running": a.job.is_some(),
            "fixed": a.saved.fixed.len(),
            "loads": a.saved.loads.len(),
            "error": a.error,
            "levels": a.shown.as_ref().map_or(0, |s| s.settled.levels.len()),
            "settled": a.shown.as_ref().and_then(|s| s.settled.settled),
            "has_image": a.shown.as_ref().is_some_and(|s| s.texture.is_some()),
            "peak": result.map(|(_, an, _)| if an.peak_is_singular { an.max_von_mises_away } else { an.max_von_mises }),
            "safety": result.map(|(_, an, _)| an.safety),
            "movement": result.map(|(_, an, _)| an.max_displacement),
        })
    }

    /// The header "Analysis" of the document column.
    pub(super) fn analysis_ui(&mut self, ui: &mut egui::Ui) {
        self.analysis_sync();
        let ctx = ui.ctx().clone();
        let header = egui::CollapsingHeader::new(tr("Analysis"))
            .default_open(false)
            .show(ui, |ui| {
                let busy = self.analysis.job.is_some();
                // the material
                let materials = rolidium_materials::all();
                ui.horizontal(|ui| {
                    ui.label(tr("Material"));
                    let current = self.analysis.saved.material.clone();
                    let r = egui::ComboBox::from_id_salt("analysis_material")
                        .selected_text(current.clone())
                        .show_ui(ui, |ui| {
                            for m in &materials {
                                ui.selectable_value(
                                    &mut self.analysis.saved.material,
                                    m.name.to_string(),
                                    m.name.to_string(),
                                );
                            }
                        });
                    self.probe_widget("analysis_material", r.response.rect);
                });
                let printed =
                    rolidium_materials::by_any_name(&self.analysis.saved.material).is_some_and(|m| m.printed);
                if printed {
                    ui.horizontal(|ui| {
                        ui.label(tr("Printed upwards in"));
                        let names = ["X", "Y", "Z"];
                        egui::ComboBox::from_id_salt("analysis_print_axis")
                            .selected_text(names[self.analysis.saved.print_axis.min(2)])
                            .show_ui(ui, |ui| {
                                for (i, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut self.analysis.saved.print_axis, i, *n);
                                }
                            });
                        ui.label(tr("Strength across the layers"));
                        ui.add(
                            egui::DragValue::new(&mut self.analysis.saved.print_percent)
                                .range(5.0..=100.0)
                                .suffix(" %"),
                        );
                    });
                }
                // the faces that are held
                self.face_rows(ui, "fixed");
                let r = ui
                    .add_enabled(!busy, egui::Button::new(tr("Hold the marked faces")))
                    .on_hover_text(tr("The faces that are marked in the view will not move"));
                self.probe_widget("analysis_hold", r.rect);
                if r.clicked() {
                    let faces = self.analysis_selected_faces();
                    if faces.is_empty() {
                        self.set_status("Mark a face of the body in the view first", true);
                    }
                    for f in faces {
                        if !self.analysis.saved.fixed.contains(&f) {
                            self.analysis.saved.fixed.push(f);
                        }
                    }
                }
                // the loads
                self.face_rows(ui, "loads");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.analysis.force_newtons).desired_width(46.0));
                    ui.label("N");
                    egui::ComboBox::from_id_salt("analysis_dir")
                        .width(48.0)
                        .selected_text(DIRECTIONS[self.analysis.force_dir].0)
                        .show_ui(ui, |ui| {
                            for (i, d) in DIRECTIONS.iter().enumerate() {
                                ui.selectable_value(&mut self.analysis.force_dir, i, d.0);
                            }
                        });
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Force on the marked faces")))
                        .on_hover_text(tr(
                            "The force is spread over the marked faces, in the direction of the axis",
                        ));
                    self.probe_widget("analysis_force", r.rect);
                    if r.clicked() {
                        let faces = self.analysis_selected_faces();
                        let n = self
                            .analysis
                            .force_newtons
                            .replace(',', ".")
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(0.0);
                        if faces.is_empty() || n == 0.0 {
                            self.set_status("Mark a face and give the force in newtons", true);
                        }
                        for f in faces.into_iter().filter(|_| n != 0.0) {
                            self.analysis.saved.loads.push(LoadSpec::Force {
                                face: f,
                                newtons: n,
                                dir: DIRECTIONS[self.analysis.force_dir].1,
                            });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.analysis.pressure_mpa).desired_width(46.0));
                    ui.label("MPa");
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Pressure on the marked faces")))
                        .on_hover_text(tr(
                            "The pressure presses on the marked faces (a negative number pulls)",
                        ));
                    self.probe_widget("analysis_pressure", r.rect);
                    if r.clicked() {
                        let faces = self.analysis_selected_faces();
                        let p = self
                            .analysis
                            .pressure_mpa
                            .replace(',', ".")
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(0.0);
                        if faces.is_empty() || p == 0.0 {
                            self.set_status("Mark a face and give the pressure in MPa", true);
                        }
                        for f in faces.into_iter().filter(|_| p != 0.0) {
                            self.analysis
                                .saved
                                .loads
                                .push(LoadSpec::Pressure { face: f, mpa: p });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Size of the elements"));
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.analysis.saved.size)
                            .desired_width(40.0)
                            .hint_text(tr("auto")),
                    );
                    self.probe_widget("analysis_size", r.rect);
                    ui.label("mm");
                });
                // the calculation
                ui.horizontal(|ui| {
                    let r = ui.add_enabled(!busy, egui::Button::new(tr("Calculate")));
                    self.probe_widget("analysis_run", r.rect);
                    if r.clicked() {
                        self.analysis_start();
                    }
                    if let Some(job) = &self.analysis.job {
                        ui.spinner();
                        let what = job.progress.lock().map(|g| g.clone()).unwrap_or_default();
                        ui.label(format!("{} {}", tr("Calculating"), what));
                        let c = ui.small_button(tr("Cancel"));
                        self.probe_widget("analysis_cancel", c.rect);
                        if c.clicked() {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                });
                if let Some(e) = &self.analysis.error {
                    ui.colored_label(crate::theme::rgb(240, 120, 110), tr(e));
                }
                self.analysis_image(&ctx);
                self.analysis_result(ui);
            });
        self.probe_widget("analysis_header", header.header_response.rect);
    }

    fn analysis_result(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &mut self.analysis.shown else { return };
        let Some((size, a, setup)) = s.settled.levels.last() else {
            return;
        };
        if let Some(tex) = &s.texture {
            ui.image((tex.id(), egui::vec2(IMAGE_W as f32 * 0.5, IMAGE_H as f32 * 0.5)));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Deformation"));
            let r = ui.add(egui::Slider::new(&mut s.exaggeration, 0.0..=3.0).show_value(false));
            // the picture is made again when the slider is let go
            if r.dragged() {
                s.drawn = s.drawn.max(s.exaggeration);
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                s.drawn = -1.0;
            }
        });
        let believed = if a.peak_is_singular {
            a.max_von_mises_away
        } else {
            a.max_von_mises
        };
        ui.label(trf(
            "Largest stress {} MPa, largest movement {} mm",
            &[format!("{believed:.1}"), format!("{:.3}", a.max_displacement)],
        ));
        let p = a.max_von_mises_at;
        let q = if a.peak_is_singular {
            a.max_von_mises_away_at
        } else {
            p
        };
        ui.label(trf(
            "Smallest safety factor {} at ({}, {}, {}) mm",
            &[
                format!("{:.2}", a.safety),
                format!("{:.1}", q[0]),
                format!("{:.1}", q[1]),
                format!("{:.1}", q[2]),
            ],
        ));
        let (word, color) = match s.settled.settled {
            Some(true) => (tr("SETTLED"), crate::theme::rgb(120, 220, 130)),
            Some(false) => (tr("NOT SETTLED"), crate::theme::rgb(240, 200, 110)),
            None => (tr("NOT SETTLED (not checked)"), crate::theme::rgb(240, 200, 110)),
        };
        let levels: Vec<String> = s
            .settled
            .levels
            .iter()
            .map(|(sz, an, _)| {
                format!(
                    "{sz:.2} mm: {} {}, {:.1} MPa",
                    an.stats.elements,
                    tr("elements"),
                    if an.peak_is_singular {
                        an.max_von_mises_away
                    } else {
                        an.max_von_mises
                    }
                )
            })
            .collect();
        let verdict = s
            .settled
            .text
            .lines()
            .find(|l| l.starts_with("SETTLING:"))
            .unwrap_or("")
            .to_string();
        ui.colored_label(color, word)
            .on_hover_text(format!("{}\n{verdict}", levels.join("\n")));
        if a.peak_is_singular {
            ui.weak(tr("The largest stress is at the end of a support or a load: it grows with every refinement and is not counted"));
        }
        for w in &a.warnings {
            if w.contains("thinnest") {
                ui.weak(w.clone());
            }
        }
        if setup.material.printed {
            ui.colored_label(
                crate::theme::rgb(240, 200, 110),
                tr("A printed part is weaker than the solid material: the numbers are an estimate, test a print"),
            );
        }
        ui.weak(trf(
            "Body {}, element {} mm, {} s",
            &[
                s.body_name.clone(),
                format!("{size:.2}"),
                format!("{:.0}", s.seconds),
            ],
        ));
    }
}

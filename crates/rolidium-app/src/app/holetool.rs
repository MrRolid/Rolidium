// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Hole tool (D, 0.5): holes in a flat face, at many places in one step. A click on a flat face puts a hole there (the face is the one of the first click; a click on the circle of an edge puts a hole at its
//! centre; a click on a hole that is marked takes it away), the panel has the diameter or a screw size M2 to M10 with the kind (the hole for the thread, the hole the screw goes through, the counterbore for the
//! head), the depth or through, and the teardrop shape of a horizontal hole that is printed. Apply makes them all in one step: it calls the same operation as the tool `add_hole` of the MCP (`hole_cmd.rs`), on
//! a thread of its own with a copy of the document, so that the window and the agent make the same holes. The rings of the holes are drawn on the face while the panel is open.

use super::*;
use crate::i18n::{tr, trf};
use rolidium_cli::hole_cmd::SCREWS;
use rolidium_doc::display::FaceMeta;
use serde_json::json;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    Tap,
    Clearance,
    Counterbore,
}

/// What the thread of the holes sends back: the answer of the tool or its error, and the document with the holes.
type HoleJobResult = (Result<String, String>, Option<Document>);

pub struct HoleUi {
    /// The face the holes start in: the body and the number of the face.
    pub target: Option<(BodyId, u32)>,
    pub origin: DVec3,
    pub normal: DVec3,
    pub points: Vec<DVec3>,
    pub use_thread: bool,
    pub thread: usize,
    pub fit: Fit,
    pub diameter: f64,
    pub through: bool,
    pub depth: f64,
    pub teardrop: bool,
    pub error: Option<String>,
    pub last_answer: Option<String>,
    job: Option<Receiver<HoleJobResult>>,
}

impl Default for HoleUi {
    fn default() -> Self {
        HoleUi {
            target: None,
            origin: DVec3::ZERO,
            normal: DVec3::Z,
            points: Vec::new(),
            use_thread: false,
            thread: 2,
            fit: Fit::Clearance,
            diameter: 4.0,
            through: true,
            depth: 5.0,
            teardrop: false,
            error: None,
            last_answer: None,
            job: None,
        }
    }
}

impl HoleUi {
    /// The diameter of the hole that is made and, for a counterbore, of its head.
    pub fn diameters(&self) -> (f64, Option<f64>) {
        if self.use_thread {
            let s = &SCREWS[self.thread.min(SCREWS.len() - 1)];
            match self.fit {
                Fit::Tap => (s.tap, None),
                Fit::Clearance => (s.clearance, None),
                Fit::Counterbore => (s.clearance, Some(s.head + 0.5)),
            }
        } else {
            (self.diameter, None)
        }
    }

    /// The arguments of the tool `add_hole`.
    pub fn args(&self, body_number: usize) -> serde_json::Value {
        let f = self.target.map_or(0, |t| t.1);
        let mut pts: Vec<f64> = Vec::new();
        for p in &self.points {
            pts.extend([p.x, p.y, p.z]);
        }
        let mut a = json!({"points": pts, "face": format!("#{f}"), "body": body_number});
        if self.use_thread {
            a["thread"] = json!(SCREWS[self.thread.min(SCREWS.len() - 1)].name);
            a["fit"] = json!(match self.fit {
                Fit::Tap => "tap",
                Fit::Clearance => "clearance",
                Fit::Counterbore => "counterbore",
            });
        } else {
            a["diameter"] = json!(self.diameter);
        }
        if self.through {
            a["through"] = json!(true);
        } else {
            a["depth"] = json!(self.depth);
        }
        if self.teardrop {
            a["teardrop"] = json!(true);
        }
        a
    }
}

impl App {
    pub(super) fn activate_hole(&mut self) {
        self.leave_sketch();
        let keep = std::mem::take(&mut self.hole);
        // the numbers of the last holes are kept (the size, the kind, the depth); the places are new
        self.hole = HoleUi {
            use_thread: keep.use_thread,
            thread: keep.thread,
            fit: keep.fit,
            diameter: keep.diameter,
            through: keep.through,
            depth: keep.depth,
            teardrop: keep.teardrop,
            ..HoleUi::default()
        };
        self.drop_mesh_previews();
        self.tool = Tool::Hole;
        self.clear_selection();
        self.layers_changed = true;
        self.set_status(
            "Hole: click a flat face where the holes go (many clicks, many holes), or the circle of an edge for its centre; set the size in the panel and press Apply",
            false,
        );
    }

    pub(super) fn hole_close(&mut self) {
        self.hole.points.clear();
        self.hole.target = None;
        self.hole.error = None;
        self.layers_changed = true;
        if self.tool == Tool::Hole {
            self.tool = Tool::Select;
        }
    }

    /// A click: on a flat face a hole is put there; on the circle of an edge at its centre.
    pub(super) fn hole_input(
        &mut self,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        rect: Rect,
        hovered_face: Option<(BodyId, u32)>,
    ) {
        if !resp.clicked_by(PointerButton::Primary) || self.hole.job.is_some() {
            return;
        }
        let Some(p) = pointer else { return };
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(p, rect), aspect);
        let (o, d) = (o.as_dvec3(), d.as_dvec3());
        // the circle of an edge: its centre
        let mut place: Option<(BodyId, DVec3, Option<DVec3>)> = None;
        if let Some(Obj::Edge(b, e)) = self.pick_object(p, rect, true, false) {
            if let Some(pl) = self.edge_polyline(b, e) {
                let n = pl.len();
                if n >= 9 && pl[0].distance(pl[n - 1]) < 1e-3 {
                    let pts = &pl[..n - 1];
                    let c = pts.iter().fold(Vec3::ZERO, |a, v| a + *v) / pts.len() as f32;
                    let (a, b2) = (pts[0] - c, pts[pts.len() / 4] - c);
                    let axis = a.cross(b2).normalize_or_zero();
                    place = Some((b, c.as_dvec3(), Some(axis.as_dvec3())));
                }
            }
        }
        let (body, hit, face) = match place {
            Some((b, c, Some(axis))) => {
                // the flat face that contains the circle and looks to the viewer
                let eye = self.camera.eye().as_dvec3();
                let Some(f) = self.entry(b).and_then(|m| {
                    m.faces
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| {
                            f.kind == FaceKind::Plane
                                && f.normal.normalize_or_zero().dot(axis).abs() > 0.99
                                && (c - f.origin).dot(f.normal.normalize_or_zero()).abs() < 1e-3
                        })
                        .max_by(|x, y| {
                            let s = |f: &FaceMeta| f.normal.normalize_or_zero().dot(eye - c);
                            s(x.1).total_cmp(&s(y.1))
                        })
                        .map(|(i, _)| i as u32)
                }) else {
                    self.set_status("The circle is not on a flat face", true);
                    return;
                };
                (b, c, f)
            }
            _ => {
                let Some((b, f)) = hovered_face else { return };
                let Some(meta) = self.entry(b).and_then(|m| m.faces.get(f as usize)).cloned() else {
                    return;
                };
                if meta.kind != FaceKind::Plane {
                    self.set_status("A hole starts in a flat face; this face is curved", true);
                    return;
                }
                let n = meta.normal.normalize_or_zero();
                let denom = d.dot(n);
                let c = meta.centroid.as_dvec3();
                let hit = if denom.abs() > 1e-9 {
                    o + d * ((c - o).dot(n) / denom)
                } else {
                    c
                };
                (b, hit, f)
            }
        };
        let Some(meta) = self.entry(body).and_then(|m| m.faces.get(face as usize)).cloned() else {
            return;
        };
        let n = meta.normal.normalize_or_zero();
        let h = &mut self.hole;
        if h.target != Some((body, face)) {
            // another face: the holes of the first one are dropped (a step makes holes in one face)
            h.points.clear();
            h.target = Some((body, face));
            h.origin = meta.origin;
            h.normal = n;
        }
        let on_face = hit - n * (hit - meta.origin).dot(n);
        // a click on a hole that is there takes it away
        let r = h.diameters().0 * 0.5;
        if let Some(i) = h.points.iter().position(|q| q.distance(on_face) < r.max(0.5)) {
            h.points.remove(i);
        } else {
            h.points.push(on_face);
        }
        h.error = None;
        self.layers_changed = true;
    }

    /// The rings of the holes on the face.
    pub(super) fn hole_layers(&self) -> Vec<PreviewDraw> {
        let h = &self.hole;
        if self.tool != Tool::Hole || h.points.is_empty() {
            return Vec::new();
        }
        let n = h.normal;
        let any = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let u = (any - n * any.dot(n)).normalize();
        let v = n.cross(u);
        let (dia, head) = h.diameters();
        let mut thick: Vec<Vec3> = Vec::new();
        let mut lines: Vec<Vec3> = Vec::new();
        let lift = n * 0.02;
        for c in &h.points {
            for (r, out) in [(dia * 0.5, &mut thick), (head.unwrap_or(0.0) * 0.5, &mut lines)] {
                if r <= 0.0 {
                    continue;
                }
                let k = 48;
                for i in 0..k {
                    let (a0, a1) = (
                        i as f64 / k as f64 * std::f64::consts::TAU,
                        (i + 1) as f64 / k as f64 * std::f64::consts::TAU,
                    );
                    out.push((*c + lift + (u * a0.cos() + v * a0.sin()) * r).as_vec3());
                    out.push((*c + lift + (u * a1.cos() + v * a1.sin()) * r).as_vec3());
                }
            }
            // a cross at the centre
            let s = (dia * 0.2).max(0.3);
            lines.extend([(*c + lift - u * s).as_vec3(), (*c + lift + u * s).as_vec3()]);
            lines.extend([(*c + lift - v * s).as_vec3(), (*c + lift + v * s).as_vec3()]);
        }
        vec![PreviewDraw {
            thick,
            thick_color: [1.0, 0.72, 0.25, 1.0],
            lines,
            line_color: [1.0, 0.85, 0.5, 1.0],
            ..Default::default()
        }]
    }

    pub(super) fn hole_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut s = std::collections::hash_map::DefaultHasher::new();
        let h = &self.hole;
        (self.tool == Tool::Hole).hash(&mut s);
        h.points.len().hash(&mut s);
        h.use_thread.hash(&mut s);
        h.thread.hash(&mut s);
        (h.fit as u8).hash(&mut s);
        h.diameter.to_bits().hash(&mut s);
        h.target.hash(&mut s);
        s.finish()
    }

    /// Makes the holes: the tool `add_hole` on a copy of the document, on a thread.
    pub(super) fn hole_apply(&mut self) {
        if self.hole.job.is_some() {
            return;
        }
        let Some((body, _)) = self.hole.target else {
            self.set_status("Click a flat face first", true);
            return;
        };
        if self.hole.points.is_empty() {
            self.set_status("Click the places of the holes on the face first", true);
            return;
        }
        let Some(number) = self.doc.bodies().iter().position(|b| b.id == body).map(|i| i + 1) else {
            self.set_status("The body is not in the document", true);
            return;
        };
        let args = self.hole.args(number);
        self.new_job_begins();
        let doc = self.doc.clone();
        let (tx, rx) = channel();
        let ctx = self.egui_ctx.clone();
        let _ = std::thread::Builder::new()
            .name("rolidium-hole".into())
            .stack_size(128 << 20)
            .spawn(move || {
                let r = (|| -> Result<(String, Document), String> {
                    let mut server = rolidium_cli::mcp::Server::new(None, Duration::from_secs(120))
                        .map_err(|e| e.to_string())?;
                    let depth0 = doc.undo_depth();
                    server.runner.doc = doc;
                    let out = server.call_tool("add_hole", &args)?;
                    if out.is_error {
                        return Err(out.text);
                    }
                    let grown = server.runner.doc.undo_depth().saturating_sub(depth0);
                    if grown >= 2 {
                        server.runner.doc.merge_undo_steps(grown);
                    }
                    Ok((out.text, server.runner.doc.clone()))
                })();
                let _ = match r {
                    Ok((t, d)) => tx.send((Ok(t), Some(d))),
                    Err(e) => tx.send((Err(e), None)),
                };
                ctx.request_repaint();
            });
        self.hole.job = Some(rx);
        self.busy = Busy::Command;
        self.set_status("Computing…", false);
    }

    /// Once a frame: takes the document with the holes when it is ready.
    pub(super) fn hole_tick(&mut self) {
        let Some(rx) = &self.hole.job else { return };
        self.egui_ctx.request_repaint_after(Duration::from_millis(100));
        match rx.try_recv() {
            Ok((Ok(text), Some(doc))) => {
                self.hole.job = None;
                self.busy = Busy::No;
                self.doc = doc;
                self.after_history_jump("Holes");
                self.hole.last_answer = Some(text);
                self.hole_close();
                self.set_status("The holes are made", false);
            }
            Ok((Err(e), _)) | Ok((Ok(e), None)) => {
                self.hole.job = None;
                self.busy = Busy::No;
                self.hole.error = Some(e);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.hole.job = None;
                self.busy = Busy::No;
            }
        }
    }

    #[allow(deprecated)]
    pub(super) fn hole_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if self.tool != Tool::Hole {
            return;
        }
        let mut docks = std::mem::take(&mut self.docks);
        let mut u = std::mem::take(&mut self.hole);
        let body_name = u
            .target
            .and_then(|(b, f)| self.doc.body(b).map(|x| format!("{} #{f}", x.name)));
        let mut apply = false;
        let mut cancel = false;
        let probe_w: std::cell::RefCell<Vec<(String, Rect)>> = std::cell::RefCell::new(Vec::new());
        let busy = u.job.is_some();
        docks.panel(
            ctx,
            "hole",
            Pos2::new(rect.max.x - 290.0, rect.min.y + 10.0),
            None,
            270.0,
            &tr("Hole"),
            false,
            |ui| {
                match &body_name {
                    None => {
                        ui.colored_label(
                            crate::theme::rgb(255, 200, 100),
                            tr("Click a flat face where the holes go, or the circle of an edge for its centre"),
                        );
                    }
                    Some(n) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(crate::theme::rgb(255, 184, 64), tr("In"));
                            ui.label(trf("{} - {} holes", &[n.clone(), u.points.len().to_string()]));
                        });
                    }
                }
                ui.horizontal(|ui| {
                    let r1 = ui.selectable_label(!u.use_thread, tr("Diameter"));
                    let r2 = ui.selectable_label(u.use_thread, tr("Screw"));
                    probe_w.borrow_mut().push(("hole_diameter_mode".into(), r1.rect));
                    probe_w.borrow_mut().push(("hole_screw_mode".into(), r2.rect));
                    if r1.clicked() {
                        u.use_thread = false;
                    }
                    if r2.clicked() {
                        u.use_thread = true;
                    }
                });
                if u.use_thread {
                    ui.horizontal(|ui| {
                        let r = egui::ComboBox::from_id_salt("hole_thread")
                            .selected_text(SCREWS[u.thread.min(SCREWS.len() - 1)].name)
                            .show_ui(ui, |ui| {
                                for (i, s) in SCREWS.iter().enumerate() {
                                    ui.selectable_value(&mut u.thread, i, s.name);
                                }
                            });
                        probe_w.borrow_mut().push(("hole_thread".into(), r.response.rect));
                    });
                    ui.horizontal(|ui| {
                        for (f, l) in [
                            (Fit::Tap, tr("Thread")),
                            (Fit::Clearance, tr("Through for the screw")),
                            (Fit::Counterbore, tr("Counterbore")),
                        ] {
                            let r = ui.selectable_label(u.fit == f, l);
                            probe_w.borrow_mut().push((format!("hole_fit_{}", f as u8), r.rect));
                            if r.clicked() {
                                u.fit = f;
                            }
                        }
                    });
                    let (d, head) = u.diameters();
                    ui.weak(match head {
                        Some(h) => trf("Hole {} mm, head recess {} mm", &[format!("{d:.2}"), format!("{h:.1}")]),
                        None => trf("Hole {} mm", &[format!("{d:.2}")]),
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label(tr("Diameter"));
                        let r = ui.add(crate::numfield::drag(&mut u.diameter).speed(0.1).range(0.1..=1000.0).suffix(" mm"));
                        probe_w.borrow_mut().push(("hole_diameter".into(), r.rect));
                    });
                }
                ui.horizontal(|ui| {
                    let r1 = ui.selectable_label(u.through, tr("Through"));
                    let r2 = ui.selectable_label(!u.through, tr("Blind"));
                    probe_w.borrow_mut().push(("hole_through".into(), r1.rect));
                    probe_w.borrow_mut().push(("hole_blind".into(), r2.rect));
                    if r1.clicked() {
                        u.through = true;
                    }
                    if r2.clicked() {
                        u.through = false;
                    }
                    if !u.through {
                        let r = ui.add(crate::numfield::drag(&mut u.depth).speed(0.1).range(0.01..=1.0e5).suffix(" mm"));
                        probe_w.borrow_mut().push(("hole_depth".into(), r.rect));
                    }
                });
                let r = ui
                    .checkbox(&mut u.teardrop, tr("Teardrop (for a horizontal hole that is printed)"))
                    .on_hover_text(tr("The hole gets a point at the top (two lines at 45 degrees), so that it can be printed without support"));
                probe_w.borrow_mut().push(("hole_teardrop".into(), r.rect));
                if let Some(e) = &u.error {
                    ui.colored_label(crate::theme::rgb(255, 120, 120), crate::i18n::tr_joined(e));
                }
                ui.weak(tr("Click again on a ring to take that hole away"));
                ui.horizontal(|ui| {
                    let r = ui.add_enabled(!busy && !u.points.is_empty(), egui::Button::new(tr("Apply")));
                    probe_w.borrow_mut().push(("hole_apply".into(), r.rect));
                    if r.clicked() {
                        apply = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            },
        );
        self.docks = docks;
        for (n, r) in probe_w.into_inner() {
            self.probe_widget(&n, r);
        }
        self.hole = u;
        self.layers_changed = true;
        if cancel {
            self.hole_close();
        } else if apply {
            self.hole_apply();
        }
    }

    /// What the probe of the window tests says about the Hole tool.
    pub(super) fn hole_probe(&self) -> serde_json::Value {
        let h = &self.hole;
        json!({
            "active": self.tool == Tool::Hole,
            "points": h.points.len(),
            "face": h.target.map(|t| t.1),
            "diameters": h.diameters().0,
            "through": h.through,
            "teardrop": h.teardrop,
            "running": h.job.is_some(),
            "error": h.error,
            "answer": h.last_answer,
        })
    }
}

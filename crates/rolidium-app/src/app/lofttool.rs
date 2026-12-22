// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Loft tool: click two or more profiles (sketch regions or flat faces) in the order they should be joined.

use super::*;
use crate::i18n::tr;
use rolidium_doc::{LoftMode, LoftRef};
use rolidium_kernel::JoinKind;

pub struct LoftUi {
    pub profiles: Vec<LoftRef>,
    pub ruled: bool,
    /// Set once the user chose Ruled or Smooth; until then 3 or more profiles default to Smooth.
    pub chosen: bool,
    pub mode: LoftMode,
    /// The kind of join of two profiles (D173): direct, an arc elbow, a mitre elbow or the smooth join (the tangent join, with these lengths of the tangents, mm as typed).
    pub kind: JoinKind,
    /// Set once the user chose the kind; until then the kind offered for the profiles is taken.
    pub kind_chosen: bool,
    /// The bend radius of an arc elbow as typed (mm), whether the user typed it (otherwise it follows the largest radius) and the largest radius the room allows.
    pub radius: String,
    pub radius_typed: bool,
    pub largest: Option<f64>,
    /// The mitre elbow fits where the arc elbow does not: the panel offers it.
    pub offer_mitre: bool,
    /// The revision of the document the preview was made for: a move of a body works it out again.
    pub revision: u64,
    /// What the elbows need for the two profiles chosen (where the axes meet, whether the profiles are the same).
    pub advice: Option<rolidium_kernel::JoinAdvice>,
    pub start: String,
    pub end: String,
    /// Which of the two lengths the user typed; the others follow the natural lengths of the profiles chosen.
    pub typed: [bool; 2],
    /// The natural lengths of the tangents of the two profiles chosen (mm): how far the path runs on along each axis before it turns, for the gentlest bend.
    pub natural: Option<[f64; 2]>,
    /// The body of the loft worked out in the background for the preview, and what it was asked for.
    pub job: Option<LoftJob>,
    pub key: String,
    /// The preview shows the body that Apply makes (its volume, for the probe).
    pub shown: Option<f64>,
}

pub struct LoftJob {
    key: String,
    rx: std::sync::mpsc::Receiver<Result<(std::sync::Arc<rolidium_mesh::TriMesh>, f64), String>>,
}

impl Default for LoftUi {
    fn default() -> Self {
        LoftUi {
            profiles: Vec::new(),
            ruled: true,
            chosen: false,
            mode: LoftMode::NewBody,
            kind: JoinKind::Direct,
            kind_chosen: false,
            radius: String::new(),
            radius_typed: false,
            largest: None,
            offer_mitre: false,
            revision: 0,
            advice: None,
            start: String::new(),
            end: String::new(),
            typed: [false; 2],
            natural: None,
            job: None,
            key: String::new(),
            shown: None,
        }
    }
}

/// A length as typed (a comma is a decimal point), when it is a number above 0.
fn typed_mm(t: &str) -> Option<f64> {
    t.replace(',', ".")
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

impl LoftUi {
    /// The way the ends are joined, as the panel says it. The lengths typed are turned into the strengths the document keeps (the length over the natural one); a length that is not a number, or
    /// the natural length itself as the panel shows it, is the strength 1 (so the exact arc stays the exact arc).
    pub fn join(&self) -> rolidium_doc::LoftJoin {
        if self.profiles.len() != 2 {
            return rolidium_doc::LoftJoin::Direct;
        }
        match self.kind {
            JoinKind::Direct => return rolidium_doc::LoftJoin::Direct,
            JoinKind::Mitre => return rolidium_doc::LoftJoin::Mitre,
            JoinKind::Arc => {
                return rolidium_doc::LoftJoin::Arc {
                    radius: if self.radius_typed {
                        typed_mm(&self.radius)
                    } else {
                        None
                    },
                }
            }
            JoinKind::Smooth => {}
        }
        let factor = |i: usize, t: &str| -> f64 {
            let (Some(nat), Some(v)) = (self.natural.map(|n| n[i]), typed_mm(t)) else {
                return 1.0;
            };
            if !self.typed[i] || nat <= 0.0 || (v - nat).abs() < 0.05 {
                return 1.0;
            }
            v / nat
        };
        rolidium_doc::LoftJoin::Tangent {
            start: factor(0, &self.start),
            end: factor(1, &self.end),
        }
    }
}

/// `n` points evenly spaced along the closed polyline `pts` (by length), starting at its first point.
pub fn resample_loop(pts: &[Vec3], n: usize) -> Vec<Vec3> {
    if pts.len() < 2 || n == 0 {
        return pts.to_vec();
    }
    let mut closed: Vec<Vec3> = pts.to_vec();
    if (closed[0] - closed[closed.len() - 1]).length() > 1e-6 {
        closed.push(closed[0]);
    }
    let lens: Vec<f32> = closed.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total: f32 = lens.iter().sum();
    if total < 1e-9 {
        return vec![closed[0]; n];
    }
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let target = total * k as f32 / n as f32;
        let mut acc = 0.0;
        for (i, l) in lens.iter().enumerate() {
            if acc + l >= target || i + 1 == lens.len() {
                let t = if *l > 1e-9 {
                    ((target - acc) / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.push(closed[i].lerp(closed[i + 1], t));
                break;
            }
            acc += l;
        }
    }
    out
}

/// Rotates the start of `cur` and flips its direction so that it follows `prev` without twisting.
pub fn align_loop(prev: &[Vec3], cur: &[Vec3]) -> Vec<Vec3> {
    let n = cur.len();
    if n == 0 || prev.len() != n {
        return cur.to_vec();
    }
    let mut best: Option<(f32, Vec<Vec3>)> = None;
    for rev in [false, true] {
        let base: Vec<Vec3> = if rev {
            cur.iter().rev().copied().collect()
        } else {
            cur.to_vec()
        };
        for shift in 0..n {
            let cand: Vec<Vec3> = (0..n).map(|i| base[(i + shift) % n]).collect();
            // compare shapes after removing the offset between the loops, so that a loft between levels is not
            // dominated by the distance between them
            let (ca, cb) = (
                prev.iter().copied().sum::<Vec3>() / n as f32,
                cand.iter().copied().sum::<Vec3>() / n as f32,
            );
            let d: f32 = (0..n)
                .map(|i| ((prev[i] - ca) - (cand[i] - cb)).length_squared())
                .sum();
            if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, cand));
            }
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

impl App {
    /// A closed edge (a circle, for example) as a possible loft profile.
    fn closed_edge(&self, body: BodyId, edge: u32) -> bool {
        self.edge_polyline(body, edge)
            .is_some_and(|p| p.len() >= 8 && (p[0] - p[p.len() - 1]).length() < 1e-3)
    }

    /// A closed edge as a profile (D173): when it bounds a flat face with a hole (the circles of the end of a tube), the profile is that face (the ring); otherwise the flat face
    /// the edge closes (a full disc).
    pub(super) fn edge_profile(&self, body: BodyId, edge: u32) -> LoftRef {
        let ring = self.doc.body(body).and_then(|b| {
            b.solid.faces().find(|f| {
                b.solid
                    .face_info(*f)
                    .is_ok_and(|i| i.kind == FaceKind::Plane && i.inner_wires > 0)
                    && b.solid
                        .face_edges(*f)
                        .is_ok_and(|e| e.iter().any(|x| x.0 == edge))
            })
        });
        match ring {
            Some(face) => LoftRef::Face { body, face },
            None => LoftRef::EdgeLoop { body, edge },
        }
    }

    /// The profiles selected in the Select tool, in selection order: sketch regions, flat faces, closed edges.
    pub(super) fn sync_sel_order(&mut self) {
        let mut eligible: Vec<LoftRef> = Vec::new();
        for (b, f) in &self.selection {
            if self
                .entry(*b)
                .and_then(|m| m.faces.get(*f as usize))
                .is_some_and(|m| m.kind == FaceKind::Plane)
            {
                eligible.push(LoftRef::Face {
                    body: *b,
                    face: FaceId(*f),
                });
            }
        }
        let regions: Vec<(SketchId, usize)> = if self.region_multi.is_empty() {
            self.region_sel.into_iter().collect()
        } else {
            self.region_multi.clone()
        };
        eligible.extend(
            regions
                .into_iter()
                .map(|(s, i)| LoftRef::Region { sketch: s, region: i }),
        );
        for (b, e) in &self.edge_sel {
            if self.closed_edge(*b, *e) {
                let p = self.edge_profile(*b, *e);
                if !eligible.contains(&p) {
                    eligible.push(p);
                }
            }
        }
        let mut order: Vec<LoftRef> = self
            .sel_order
            .iter()
            .copied()
            .filter(|p| eligible.contains(p))
            .collect();
        for p in eligible {
            if !order.contains(&p) {
                order.push(p);
            }
        }
        self.sel_order = order;
    }

    /// The Loft button or key: the profiles selected so far become the profiles of the loft.
    pub(super) fn activate_loft(&mut self) {
        self.sync_sel_order();
        self.tool = Tool::Loft;
        self.leave_sketch();
        let pre = std::mem::take(&mut self.sel_order);
        if !pre.is_empty() {
            self.clear_selection();
            self.loft.profiles = pre;
            self.update_loft_preview();
            self.set_status(
                "Loft: the selected profiles are in the panel; press Enter to apply",
                false,
            );
        }
        self.layers_changed = true;
    }

    pub(super) fn loft_outline(&self, p: &LoftRef) -> Vec<Vec3> {
        self.loft_outline_with(p, true)
    }

    /// `loft_outline` for drawing in every frame: the outline of a face of a body that is not known yet is worked out on a thread of its own (`bgask`) and drawn when it is there.
    pub(super) fn loft_outline_drawn(&self, p: &LoftRef) -> Vec<Vec3> {
        self.loft_outline_with(p, false)
    }

    fn loft_outline_with(&self, p: &LoftRef, wait: bool) -> Vec<Vec3> {
        match *p {
            LoftRef::EdgeLoop { body, edge } => self
                .edge_polyline(body, edge)
                .map(|p| p.to_vec())
                .unwrap_or_default(),
            LoftRef::Region { sketch, region } => {
                let Some(sd) = self.doc.sketch(sketch) else {
                    return Vec::new();
                };
                self.regions
                    .iter()
                    .find(|r| r.id == sketch)
                    .and_then(|r| r.regions.get(region))
                    .map(|r| {
                        r.outer
                            .polyline(0.1)
                            .iter()
                            .map(|q| sd.plane.to_3d(*q).as_vec3())
                            .collect()
                    })
                    .unwrap_or_default()
            }
            LoftRef::Face { body, face } => self
                .doc
                .body(body)
                .and_then(|b| {
                    if wait {
                        b.solid.face_outline(face, 0.1).ok()
                    } else {
                        self.face_outline_soon(&b.solid, face, 0.1)
                    }
                })
                .and_then(|l| l.into_iter().next())
                .unwrap_or_default(),
        }
    }

    pub(super) fn loft_input(
        &mut self,
        resp: &egui::Response,
        hovered_face: Option<(BodyId, u32)>,
        pointer: Option<Pos2>,
        rect: Rect,
    ) {
        if !resp.clicked_by(PointerButton::Primary) {
            return;
        }
        let face = if let Some((s, i)) = self.hover_region {
            Some(LoftRef::Region { sketch: s, region: i })
        } else {
            hovered_face.and_then(|(b, f)| {
                let ok = self
                    .entry(b)
                    .and_then(|m| m.faces.get(f as usize))
                    .is_some_and(|m| m.kind == FaceKind::Plane);
                ok.then_some(LoftRef::Face {
                    body: b,
                    face: FaceId(f),
                })
            })
        };
        // where no flat face or region is under the pointer, a closed edge near it (the circle of the end of a tube seen from the side): the flat face with a hole it bounds,
        // or the disc it closes
        let pick = face.or_else(|| {
            pointer.and_then(|p| match self.pick_cycled(p, rect, true, false) {
                Some(super::pick::Obj::Edge(b, e)) if self.closed_edge(b, e) => Some(self.edge_profile(b, e)),
                _ => None,
            })
        });
        let Some(p) = pick else { return };
        if let Some(i) = self.loft.profiles.iter().position(|x| *x == p) {
            self.loft.profiles.remove(i);
        } else {
            self.loft.profiles.push(p);
        }
        if !self.loft.chosen {
            self.loft.ruled = self.loft.profiles.len() <= 2;
        }
        self.layers_changed = true;
        self.update_loft_preview();
    }

    /// The preview: at once the outlines of the profiles carried along the way the join takes (for a tangent join the sections the kernel builds it through, with the same pairing of their points),
    /// then the body that Apply makes, worked out in the background (the preview is the result).
    pub(super) fn update_loft_preview(&mut self) {
        self.loft.revision = self.doc.revision();
        let outlines: Vec<Vec<Vec3>> = self
            .loft
            .profiles
            .iter()
            .map(|p| resample_loop(&self.loft_outline(p), 64))
            .filter(|o| o.len() > 2)
            .collect();
        self.loft_path_note = None;
        self.loft.offer_mitre = false;
        if outlines.len() < 2 {
            self.loft.advice = None;
            self.clear_preview();
            self.drop_loft_solid();
            return;
        }
        let two = self.loft.profiles.len() == 2;
        // the kind of join offered for the two profiles (D173): on one axis direct, the same profiles whose axes meet an arc elbow (a mitre elbow where only that fits),
        // anything else the smooth join; the largest radius of the bend is what the field shows until a radius is typed
        self.loft.advice = if two {
            self.doc.loft_join_advice(&self.loft.profiles).ok()
        } else {
            None
        };
        if !self.loft.kind_chosen {
            self.loft.kind = self.loft.advice.map_or(JoinKind::Direct, |a| a.kind);
        }
        self.loft.largest = self.loft.advice.and_then(|a| a.meet).map(|m| m.largest_radius());
        if !self.loft.radius_typed {
            self.loft.radius = self.loft.largest.map(|r| format!("{r:.1}")).unwrap_or_default();
        }
        let mut aligned: Vec<Vec<Vec3>> = vec![outlines[0].clone()];
        for o in &outlines[1..] {
            let a = align_loop(aligned.last().unwrap(), o);
            aligned.push(a);
        }
        if self.loft.kind == JoinKind::Smooth && two {
            // the natural lengths first (the strengths of the panel are counted from them), then the sections of the join as it will be made
            let natural = self
                .doc
                .loft_preview(&self.loft.profiles, 1.0, 1.0)
                .map(|p| p.natural);
            if let Ok(n) = natural {
                self.loft.natural = Some(n);
                for (i, text) in [&mut self.loft.start, &mut self.loft.end].into_iter().enumerate() {
                    if !self.loft.typed[i] {
                        *text = format!("{:.1}", n[i]);
                    }
                }
            }
            if let rolidium_doc::LoftJoin::Tangent { start, end } = self.loft.join() {
                match self.doc.loft_preview(&self.loft.profiles, start, end) {
                    Ok(p) => {
                        aligned = p
                            .rings
                            .iter()
                            .map(|r| r.iter().map(|q| q.as_vec3()).collect())
                            .collect()
                    }
                    Err(e) => self.loft_path_note = Some(e.to_string()),
                }
            }
        }
        // an elbow is shown by its body only (the straight outlines of the direct join would mislead); a join that cannot be made shows nothing
        let elbow = two && matches!(self.loft.kind, JoinKind::Arc | JoinKind::Mitre);
        if elbow || self.loft_path_note.is_some() {
            if self.preview.take().is_some() {
                self.preview_changed = true;
            }
        } else {
            let mut tris = Vec::new();
            let mut lines = Vec::new();
            for w in aligned.windows(2) {
                let n = w[0].len().min(w[1].len());
                for i in 0..n {
                    let j = (i + 1) % n;
                    tris.extend([w[0][i], w[0][j], w[1][j], w[0][i], w[1][j], w[1][i]]);
                    if i % 8 == 0 {
                        lines.extend([w[0][i], w[1][i]]);
                    }
                }
            }
            self.preview = Some(PreviewDraw {
                triangles: tris,
                lines,
                color: [0.35, 0.65, 1.0, 0.33],
                line_color: [1.0, 0.85, 0.35, 0.8],
                ..Default::default()
            });
            self.preview_changed = true;
        }
        if self.loft_path_note.is_some() {
            self.drop_loft_solid();
        } else {
            self.start_loft_solid();
        }
    }

    /// Works out in the background the body of the loft as the panel says it now (unless it is being worked out or shown already).
    fn start_loft_solid(&mut self) {
        // the revision of the document too: a body moved under a profile gives another body
        let key = format!(
            "{:?} {} {:?} {}",
            self.loft.profiles,
            self.loft.ruled,
            self.loft.join(),
            self.doc.revision()
        );
        if self.loft.key == key {
            return;
        }
        self.loft.key = key.clone();
        if self.loft.job.is_some() {
            // the one that runs is let finish; the new one starts when it is done
            return;
        }
        let st = self.doc.state().clone();
        let (profiles, ruled, join) = (self.loft.profiles.clone(), self.loft.ruled, self.loft.join());
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().stack_size(128 << 20).spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rolidium_kernel::remote::with_limit(super::shelltool::PREVIEW_LIMIT, || {
                    rolidium_doc::Document::loft_solid(&st, &profiles, ruled, join)
                })
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    let v = s.volume().map_err(|e| e.to_string())?;
                    super::shelltool::solid_preview_mesh(&s).map(|m| (m, v))
                })
            }))
            .unwrap_or_else(|_| Err("The loft could not be calculated".to_string()));
            let _ = tx.send(r);
        });
        self.loft.job = Some(LoftJob { key, rx });
        self.egui_ctx
            .request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Takes the body of the background work when it is there: it is shown in place of the outlines (a few lines of the way stay), or the reason it could not be made is said in the panel.
    fn loft_tick(&mut self) {
        let Some(job) = &self.loft.job else { return };
        match job.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.egui_ctx
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loft.job = None,
            Ok(r) => {
                let done = self.loft.job.take().map(|j| j.key).unwrap_or_default();
                if done != self.loft.key {
                    // the panel changed meanwhile: work out the new one
                    self.loft.key.clear();
                    self.start_loft_solid();
                    return;
                }
                match r {
                    Ok((mesh, volume)) => {
                        self.loft.shown = Some(volume);
                        if let Some(p) = &mut self.preview {
                            p.triangles.clear();
                            self.preview_changed = true;
                        }
                        self.set_preview(Some(meshops::PreviewMesh { mesh, hides: None }));
                    }
                    Err(e) => {
                        // nothing of the join is left in the view: not the body of before, not the outlines (D173)
                        self.loft.shown = None;
                        if self.preview.take().is_some() {
                            self.preview_changed = true;
                        }
                        self.loft.offer_mitre = self.loft.kind == JoinKind::Arc
                            && self.loft.advice.is_some_and(|a| {
                                a.mitre_possible && a.meet.is_some_and(|m| m.mitre_missing() <= 0.0)
                            });
                        self.loft_path_note = Some(e);
                        self.set_preview(None);
                    }
                }
            }
        }
    }

    /// The body of the preview goes (the profiles changed, the tool ended).
    fn drop_loft_solid(&mut self) {
        self.loft.key.clear();
        if self.loft.shown.take().is_some() || self.preview_mesh.is_some() {
            self.set_preview(None);
        }
    }

    pub(super) fn apply_loft(&mut self) {
        if self.loft.profiles.len() < 2 {
            self.set_status("Click at least two profiles first", true);
            return;
        }
        if !self.idle() {
            return;
        }
        self.pending = None;
        // a loft is a link: it remembers its profiles and follows them when a sketch changes
        let kind = match self.doc.loft_link_joined(
            &self.loft.profiles,
            self.loft.ruled,
            self.loft.mode,
            self.loft.join(),
        ) {
            Ok(k) => k,
            Err(e) => {
                // the join cannot be made: its preview goes and the panel says why
                self.clear_preview();
                self.drop_loft_solid();
                self.loft_path_note = Some(e.to_string());
                self.set_status(e.to_string(), true);
                return;
            }
        };
        self.submit(Command::AddLink {
            kind,
            sources: Vec::new(),
            name: String::new(),
        });
        self.loft.profiles.clear();
        self.loft.kind_chosen = false;
        self.loft.radius_typed = false;
        self.loft.advice = None;
        self.loft_path_note = None;
        self.clear_preview();
        self.drop_loft_solid();
        self.layers_changed = true;
        self.set_status("Computing…", false);
    }

    pub(super) fn clear_loft(&mut self) {
        self.loft.profiles.clear();
        self.loft.natural = None;
        self.loft.typed = [false; 2];
        self.loft.kind_chosen = false;
        self.loft.radius_typed = false;
        self.loft.advice = None;
        self.loft_path_note = None;
        self.clear_preview();
        self.drop_loft_solid();
        self.layers_changed = true;
    }

    pub(super) fn loft_layers(&self) -> Option<PreviewDraw> {
        if self.tool != Tool::Loft || self.loft.profiles.is_empty() {
            return None;
        }
        let mut thick = Vec::new();
        for p in &self.loft.profiles {
            for w in self.loft_outline_drawn(p).windows(2) {
                thick.extend([w[0], w[1]]);
            }
        }
        Some(PreviewDraw {
            thick,
            thick_color: [1.0, 0.72, 0.25, 1.0],
            ..Default::default()
        })
    }

    pub(super) fn loft_paint(&self, ui: &egui::Ui, rect: Rect) {
        if self.tool != Tool::Loft {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        for (i, p) in self.loft.profiles.iter().enumerate() {
            let o = self.loft_outline_drawn(p);
            if o.is_empty() {
                continue;
            }
            let c = o.iter().copied().sum::<Vec3>() / o.len() as f32;
            if let Some(sp) = self.project(c, rect) {
                painter.circle_filled(sp, 10.0, crate::theme::rgb(255, 180, 60));
                painter.text(
                    sp,
                    egui::Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    egui::FontId::proportional(13.0),
                    Color32::BLACK,
                );
            }
        }
    }

    #[allow(deprecated)]
    pub(super) fn loft_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if self.tool != Tool::Loft {
            // the panel is closed: nothing of the join stays in the view
            if self.loft.shown.is_some() || self.loft.job.is_some() || !self.loft.key.is_empty() {
                self.loft.job = None;
                self.drop_loft_solid();
                self.loft_path_note = None;
            }
            return;
        }
        // a body moved (or Undo) under the profiles: the preview is worked out again
        if !self.loft.profiles.is_empty() && self.doc.revision() != self.loft.revision {
            self.update_loft_preview();
        }
        self.loft_tick();
        let mut apply = false;
        let mut clear = false;
        let mut changed = false;
        let mut docks = std::mem::take(&mut self.docks);
        let dock = docks.panel(
            ctx,
            "loft",
            Pos2::new(rect.max.x - 250.0, rect.min.y + 10.0),
            if docks.is_moved("loft") {
                self.loft
                    .profiles
                    .first()
                    .and_then(|p| self.loft_outline_drawn(p).first().copied())
                    .and_then(|p| self.project(p, rect))
            } else {
                None
            },
            230.0,
            &tr("Loft"),
            false,
            |ui| {
                if self.loft.profiles.is_empty() {
                    ui.label(tr(
                        "Click the profiles in the order they should be joined: sketch regions or flat faces",
                    ));
                }
                for (i, p) in self.loft.profiles.iter().enumerate() {
                    let name = match *p {
                        LoftRef::Region { sketch, .. } => {
                            self.doc.sketch(sketch).map_or("?".into(), |s| s.name.clone())
                        }
                        LoftRef::Face { body, .. } => {
                            self.doc.body(body).map_or("?".into(), |b| b.name.clone())
                        }
                        LoftRef::EdgeLoop { body, .. } => self
                            .doc
                            .body(body)
                            .map_or("?".into(), |b| format!("{} ({})", b.name, tr("edge"))),
                    };
                    ui.label(format!("{}. {name}", i + 1));
                }
                // a tangent join of two profiles is always smooth (it follows a curved path): Ruled and Smooth say nothing there and are not offered
                let tangent_join = self.loft.kind != JoinKind::Direct && self.loft.profiles.len() == 2;
                ui.add_enabled_ui(!tangent_join, |ui| {
                    ui.horizontal(|ui| {
                        let r = ui
                            .selectable_value(&mut self.loft.ruled, true, tr("Ruled"))
                            .on_hover_text(tr("Straight lines from each profile to the next one"))
                            .on_disabled_hover_text(tr("Ruled and Smooth are for the direct join: an elbow and a smooth transition follow their own path from the one profile to the other"));
                        self.probe_widget("loft_ruled", r.rect);
                        if r.clicked() {
                            self.loft.chosen = true;
                            changed = true;
                        }
                        let m = ui
                            .selectable_value(&mut self.loft.ruled, false, tr("Smooth"))
                            .on_hover_text(tr("One smooth surface through all the profiles"))
                            .on_disabled_hover_text(tr("Ruled and Smooth are for the direct join: an elbow and a smooth transition follow their own path from the one profile to the other"));
                        if m.clicked() {
                            self.loft.chosen = true;
                            changed = true;
                        }
                    });
                });
                if tangent_join {
                    ui.label(tr("Ruled and Smooth are for the direct join: an elbow and a smooth transition follow their own path from the one profile to the other"));
                }
                // the kind of join of two profiles (D173)
                if self.loft.profiles.len() == 2 {
                    ui.label(tr("Join"));
                    ui.horizontal_wrapped(|ui| {
                        for (k, name, id, hint) in [
                            (JoinKind::Direct, tr("Directly"), "loft_direct", tr("The shortest way from the one profile to the other")),
                            (JoinKind::Arc, tr("Arc elbow"), "loft_arc", tr("A straight run, a circular arc and a straight run: the same profiles whose axes meet. The faces are exact (a round profile gives cylinders and a part of a torus)")),
                            (JoinKind::Mitre, tr("Mitre elbow"), "loft_mitre", tr("Each profile goes on along its axis up to the plane that halves the angle between the axes: the same profiles whose axes meet")),
                            (JoinKind::Smooth, tr("Smooth transition"), "loft_smooth", tr("A free curve that leaves each profile square to its plane: axes that pass each other, parallel axes, different profiles")),
                        ] {
                            let r = ui.selectable_value(&mut self.loft.kind, k, name).on_hover_text(hint);
                            self.probe_widget(id, r.rect);
                            if r.clicked() {
                                self.loft.kind_chosen = true;
                                changed = true;
                            }
                        }
                    });
                    if self.loft.kind == JoinKind::Arc {
                        ui.horizontal(|ui| {
                            ui.label(tr("Bend radius"));
                            let r = ui
                                .add(egui::TextEdit::singleline(&mut self.loft.radius).desired_width(60.0))
                                .on_hover_text(tr("The radius of the arc at the axis (mm). The value given at first is the largest the room allows: the arc then starts at the nearer profile"));
                            ui.label("mm");
                            self.probe_widget("loft_radius", r.rect);
                            if r.changed() {
                                self.loft.radius_typed = true;
                                changed = true;
                            }
                            if self.loft.radius_typed {
                                let d = ui
                                    .small_button(tr("Largest"))
                                    .on_hover_text(tr("The largest radius the room allows"));
                                self.probe_widget("loft_radius_largest", d.rect);
                                if d.clicked() {
                                    self.loft.radius_typed = false;
                                    changed = true;
                                }
                            }
                        });
                    }
                    if self.loft.kind == JoinKind::Smooth {
                        ui.label(tr("Straight run along the axis of each profile before the join turns (the length of its tangent, mm):"));
                        let hint = tr("How far the join goes on along the axis of the profile before it turns. The value given at first is worked out from how far apart the profiles are and the angle of their axes (the gentlest bend); a longer run makes a tighter turn later, a shorter one a tighter turn sooner");
                        ui.horizontal(|ui| {
                            ui.label("1.");
                            let a = ui
                                .add(egui::TextEdit::singleline(&mut self.loft.start).desired_width(52.0))
                                .on_hover_text(&hint);
                            ui.label("2.");
                            let b = ui
                                .add(egui::TextEdit::singleline(&mut self.loft.end).desired_width(52.0))
                                .on_hover_text(&hint);
                            self.probe_widget("loft_start", a.rect);
                            self.probe_widget("loft_end", b.rect);
                            if a.changed() {
                                self.loft.typed[0] = true;
                                changed = true;
                            }
                            if b.changed() {
                                self.loft.typed[1] = true;
                                changed = true;
                            }
                            if self.loft.typed[0] || self.loft.typed[1] {
                                let d = ui
                                    .small_button(tr("Default"))
                                    .on_hover_text(tr("The lengths worked out from the profiles again"));
                                self.probe_widget("loft_default", d.rect);
                                if d.clicked() {
                                    self.loft.typed = [false; 2];
                                    changed = true;
                                }
                            }
                        });
                    }
                    if let Some(note) = &self.loft_path_note {
                        ui.colored_label(crate::theme::rgb(240, 120, 110), tr(note));
                        if self.loft.offer_mitre {
                            let m = ui.button(tr("Mitre elbow"));
                            self.probe_widget("loft_offer_mitre", m.rect);
                            if m.clicked() {
                                self.loft.kind = JoinKind::Mitre;
                                self.loft.kind_chosen = true;
                                changed = true;
                            }
                        }
                    } else if self.loft.job.is_some() {
                        ui.weak(tr("Working out the join…"));
                    }
                }
                ui.horizontal(|ui| {
                    for (m, n) in [
                        (LoftMode::NewBody, "New body"),
                        (LoftMode::Add, "Add"),
                        (LoftMode::Cut, "Cut"),
                    ] {
                        let r = ui.selectable_value(&mut self.loft.mode, m, tr(n));
                        self.probe_widget(&format!("loft_mode_{}", n.to_lowercase().replace(' ', "_")), r.rect);
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui.add_enabled(self.loft.profiles.len() >= 2, egui::Button::new(tr("Apply")));
                    self.probe_widget("loft_apply", r.rect);
                    if r.clicked() {
                        apply = true;
                    }
                    if ui.button(tr("Clear")).clicked() {
                        clear = true;
                    }
                });
            },
        );
        self.docks = docks;
        let _ = dock;
        if changed {
            self.layers_changed = true;
            self.update_loft_preview();
        }
        if apply {
            self.apply_loft();
        }
        if clear {
            self.clear_loft();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(z: f32, s: f32) -> Vec<Vec3> {
        vec![
            Vec3::new(-s, -s, z),
            Vec3::new(s, -s, z),
            Vec3::new(s, s, z),
            Vec3::new(-s, s, z),
        ]
    }

    #[test]
    fn resampling_is_even_and_alignment_removes_twist() {
        let a = resample_loop(&square(0.0, 10.0), 40);
        assert_eq!(a.len(), 40);
        // a rotated and reversed copy of a smaller square is brought back in line with the first
        let mut b = resample_loop(&square(30.0, 5.0), 40);
        b.reverse();
        b.rotate_left(13);
        let c = align_loop(&a, &b);
        for i in (0..40).step_by(5) {
            let da = a[i] - Vec3::new(0.0, 0.0, a[i].z);
            let dc = c[i] - Vec3::new(0.0, 0.0, c[i].z);
            assert!(da.normalize().dot(dc.normalize()) > 0.99, "{i}: {da:?} {dc:?}");
        }
    }
}

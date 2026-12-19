// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The strength analysis in the 3D view (0.5, D123): the surface of the body coloured by the von Mises stress with the scale in the view, the deformation (a slider, or a swing between the part as it was and
//! as it is), the value of the stress under the pointer, the place of the smallest safety, the singular places with the text what makes them singular and what to do about it, and the holds and the loads
//! as they are set (blue cones on the held faces, arrows of the forces with their size, arrows of a pressure square to the face). The result is the surface that the renderer draws in place of the body
//! (`Renderer::set_result`: the colours are the values, the section cuts it like a body, the picture of `snapshot_view` shows it); the arrows and the outlines are layers like the other overlays.

#![allow(deprecated)]

use super::analysis_ui::LoadSpec;
use super::*;
// R3-1: the numbers of the marks and of the scale with the decimal mark of the language
use crate::i18n::{local_number, tr, trf_num as trf};
use rolidium_cli::analyze::{colormap, result_surface, ResultSurface};
use rolidium_render::PreviewDraw;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkerKind {
    MinSafety,
    Singular,
}

/// A mark in the view: where it is (a vertex of the surface of the result, so that it follows the deformation), what it says and the advice.
#[derive(Clone, Debug)]
pub struct Marker {
    pub vertex: usize,
    pub kind: MarkerKind,
    pub text: String,
    pub advice: String,
}

/// The result that the view shows.
pub struct ResultView {
    /// What is drawn: the surface, with the cut of the section on it when the section is on.
    pub surface: Arc<ResultSurface>,
    /// The surface without the cut, and the plane of the section that the cut in `surface` was made for.
    pub base: Arc<ResultSurface>,
    pub cap_plane: Option<[f32; 4]>,
    pub serial: u64,
    /// The revision of the document it was calculated on (a changed model makes it stale).
    pub revision: u64,
    pub body: BodyId,
    pub markers: Vec<Marker>,
}

/// What a click on the arrow can aim: the point where the force acts, the end of the arrow that is away from the surface, and whether the force pulls away from the part.
#[derive(Clone, Copy, Debug)]
pub struct AimHandle {
    pub load: usize,
    pub point: Vec3,
    pub end: Vec3,
    pub pulls: bool,
}

const FORCE_COLOR: [f32; 4] = [1.0, 0.55, 0.10, 1.0];
const HOLD_COLOR: [f32; 4] = [0.25, 0.60, 1.0, 1.0];

fn pressure_label(mpa: f64) -> String {
    let (v, unit) = if mpa.abs() < 1.0e-3 && mpa != 0.0 {
        (mpa * 1.0e6, "Pa")
    } else if mpa.abs() < 1.0 && mpa != 0.0 {
        (mpa * 1.0e3, "kPa")
    } else {
        (mpa, "MPa")
    };
    format!("{} {unit}", (v * 100.0).round() / 100.0)
}

fn arrow(tail: Vec3, tip: Vec3, color: [f32; 4], out: &mut PreviewDraw) {
    let v = tip - tail;
    let l = v.length();
    if l < 1e-6 {
        return;
    }
    let d = v / l;
    let head = (l * 0.28).min(l);
    let base = tip - d * head;
    out.thick.extend([tail, base]);
    // the head is a cone of twelve sides with a base, so that it is seen as a cone from every side (four sides looked like flat squares)
    let a = if d.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = d.cross(a).normalize();
    let w = d.cross(u).normalize();
    let r = head * 0.34;
    const SIDES: usize = 12;
    let ring: Vec<Vec3> = (0..SIDES)
        .map(|i| {
            let t = i as f32 / SIDES as f32 * std::f32::consts::TAU;
            base + (u * t.cos() + w * t.sin()) * r
        })
        .collect();
    for i in 0..SIDES {
        let j = (i + 1) % SIDES;
        out.triangles.extend([tip, ring[i], ring[j]]);
        out.triangles.extend([base, ring[j], ring[i]]);
    }
    out.color = color;
    out.thick_color = color;
}

/// At most `max` of the points, spread over the lot: the first, then always the one that is farthest from those taken (so that the arrows of a force on many faces are not bunched in one place).
fn spread(points: &[Vec3], max: usize) -> Vec<usize> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut taken = vec![0usize];
    let mut dist: Vec<f32> = points.iter().map(|p| p.distance(points[0])).collect();
    while taken.len() < max.min(points.len()) {
        let (best, d) = dist
            .iter()
            .enumerate()
            .fold((0usize, -1.0f32), |a, (i, d)| if *d > a.1 { (i, *d) } else { a });
        if d <= 1e-6 {
            break;
        }
        taken.push(best);
        for (i, p) in points.iter().enumerate() {
            dist[i] = dist[i].min(p.distance(points[best]));
        }
    }
    taken
}

/// The most arrows that are drawn for one load on many faces.
const MAX_ARROWS: usize = 8;

/// A cone with its tip on the surface and its base `height` above it along `n`: the sign of a face that is held.
fn cone(tip: Vec3, n: Vec3, height: f32, color: [f32; 4], out: &mut PreviewDraw) {
    let a = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let u = n.cross(a).normalize() * height * 0.42;
    let w = n.cross(u).normalize() * height * 0.42;
    let base = tip + n * height;
    let ring = [base + u, base + w, base - u, base - w];
    for i in 0..4 {
        out.triangles.extend([tip, ring[i], ring[(i + 1) % 4]]);
    }
    out.color = color;
}

impl App {
    /// The mesh of body number `index` (1-based) and its entry.
    pub(super) fn analysis_entry(&self, index: usize) -> Option<&MeshEntry> {
        let id = self.doc.bodies().get(index.checked_sub(1)?)?.id;
        self.entry(id)
    }

    /// The face of a body that has the point `p` on it (the nearest triangle), its outward normal and the point on the triangle.
    pub(super) fn analysis_face_at(&self, index: usize, p: [f64; 3]) -> Option<(u32, Vec3)> {
        let e = self.analysis_entry(index)?;
        let m = &e.mesh;
        let q = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
        let mut best = (f32::MAX, 0usize);
        for (t, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let c =
                (m.positions[tri[0] as usize] + m.positions[tri[1] as usize] + m.positions[tri[2] as usize])
                    / 3.0;
            let d = c.distance_squared(q);
            if d < best.0 {
                best = (d, t);
            }
        }
        let tri = m.indices.as_chunks::<3>().0.get(best.1)?;
        let (a, b, c) = (
            m.positions[tri[0] as usize],
            m.positions[tri[1] as usize],
            m.positions[tri[2] as usize],
        );
        Some((m.tri_face[best.1], (b - a).cross(c - a).normalize_or_zero()))
    }

    /// Whether the face of the setup is still where it was: the point lies on the surface (to a small tolerance) and the surface faces the way it did. A body that was changed (a rib added over the face, a fillet that
    /// took the face away) leaves the face of the setup where it is not: it is not silently turned to a face that is near (D134).
    pub(super) fn analysis_face_valid(&self, f: &super::analysis_ui::FaceSpec) -> bool {
        // the version of what is looked at: the document and the mesh of the body that is shown (the mesh comes a little after the command)
        let stamp = self.analysis_entry(f.body).map_or(0, |e| e.stamp);
        let rev = self.doc.revision().wrapping_mul(1_000_003) ^ stamp;
        let key = format!("{}|{:?}", f.body, f.point.map(f64::to_bits));
        {
            let mut c = self.analysis.validity.borrow_mut();
            if c.0 != rev {
                c.0 = rev;
                c.1.clear();
            }
            if let Some(v) = c.1.get(&key) {
                return *v;
            }
        }
        let valid = (|| {
            let e = self.analysis_entry(f.body)?;
            let m = &e.mesh;
            let p = f.point;
            let mut best = (f64::MAX, [0.0f64; 3]);
            for tri in m.indices.as_chunks::<3>().0 {
                let v = |k: usize| {
                    let q = m.positions[tri[k] as usize];
                    [f64::from(q.x), f64::from(q.y), f64::from(q.z)]
                };
                let (a, b, c) = (v(0), v(1), v(2));
                let q = rolidium_fea::surface::closest_on_triangle(p, a, b, c);
                let d = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
                if d < best.0 {
                    let (u, w) = (
                        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                    );
                    let n = [
                        u[1] * w[2] - u[2] * w[1],
                        u[2] * w[0] - u[0] * w[2],
                        u[0] * w[1] - u[1] * w[0],
                    ];
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
                    best = (d, [n[0] / l, n[1] / l, n[2] / l]);
                }
            }
            let tol = 0.05f64.max(1e-4 * f64::from(self.analysis_diag(f.body)));
            let facing = f
                .normal
                .is_none_or(|n| n[0] * best.1[0] + n[1] * best.1[1] + n[2] * best.1[2] >= 0.7);
            Some(best.0 <= tol && facing)
        })()
        .unwrap_or(true);
        self.analysis.validity.borrow_mut().1.insert(key, valid);
        valid
    }

    /// The size of the part (the diagonal of its box) for the size of the arrows.
    pub(super) fn analysis_diag(&self, index: usize) -> f32 {
        let Some(e) = self.analysis_entry(index) else {
            return 100.0;
        };
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &e.mesh.positions {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        (hi - lo).length().max(1e-3)
    }

    /// The points of a face for the signs on it: up to `n` centres of triangles, spread over the face.
    fn analysis_samples(&self, index: usize, face: u32, n: usize) -> Vec<(Vec3, Vec3)> {
        let Some(e) = self.analysis_entry(index) else {
            return Vec::new();
        };
        let m = &e.mesh;
        let tris: Vec<usize> = (0..m.tri_face.len()).filter(|t| m.tri_face[*t] == face).collect();
        if tris.is_empty() {
            return Vec::new();
        }
        let step = (tris.len() / n.max(1)).max(1);
        tris.iter()
            .step_by(step)
            .take(n)
            .map(|t| {
                let tri = &m.indices[3 * t..3 * t + 3];
                let (a, b, c) = (
                    m.positions[tri[0] as usize],
                    m.positions[tri[1] as usize],
                    m.positions[tri[2] as usize],
                );
                ((a + b + c) / 3.0, (b - a).cross(c - a).normalize_or_zero())
            })
            .collect()
    }

    /// The overlay layers of the analysis: the held faces (an outline and cones), the forces (arrows), the pressures (arrows square to the face) and the forces on an edge or a point. Also leaves
    /// in `analysis.labels` what to write next to them and in `analysis.handles` the ends of the arrows that can be aimed.
    pub(super) fn analysis_layers(&self) -> Vec<PreviewDraw> {
        let a = &self.analysis;
        let mut labels = a.labels.borrow_mut();
        let mut handles = a.handles.borrow_mut();
        labels.clear();
        handles.clear();
        let mut out = Vec::new();
        if !a.show_marks || (a.saved.fixed.is_empty() && a.saved.loads.is_empty()) {
            return out;
        }
        let mut holds = PreviewDraw::default();
        for f in &a.saved.fixed {
            let Some((face, _)) = self.analysis_face_at(f.body, f.point) else {
                continue;
            };
            let diag = self.analysis_diag(f.body);
            if let Some(e) = self.analysis_entry(f.body) {
                let (segs, _) = rolidium_render::face_boundary(&e.mesh, face);
                holds.thick.extend(segs.iter().flat_map(|(p, q)| [*p, *q]));
            }
            for (p, n) in self.analysis_samples(f.body, face, 6) {
                cone(p, n, diag * 0.035, HOLD_COLOR, &mut holds);
            }
            if f.dofs != [true; 3] {
                let sample = self.analysis_samples(f.body, face, 1);
                if let Some((p, n)) = sample.first() {
                    let held: String = ["X", "Y", "Z"]
                        .iter()
                        .zip(f.dofs)
                        .filter(|(_, on)| *on)
                        .map(|(n, _)| *n)
                        .collect();
                    labels.push((
                        *p + *n * diag * 0.05,
                        format!("{} {held}", tr("holds")),
                        HOLD_COLOR,
                    ));
                }
            }
        }
        holds.thick_color = HOLD_COLOR;
        holds.color = HOLD_COLOR;
        if !holds.thick.is_empty() || !holds.triangles.is_empty() {
            out.push(holds);
        }
        let mut loads = PreviewDraw {
            color: FORCE_COLOR,
            thick_color: FORCE_COLOR,
            ..Default::default()
        };
        for (i, l) in a.saved.loads.iter().enumerate() {
            match l {
                LoadSpec::Force {
                    faces,
                    newtons,
                    dir,
                    each,
                } => {
                    let d = Vec3::new(dir[0] as f32, dir[1] as f32, dir[2] as f32).normalize_or_zero();
                    let _ = each;
                    // where the force acts: a point on each face; on many faces only a few arrows, spread over them (the first is the one that can be aimed and carries the number)
                    let mut spots: Vec<(Vec3, Vec3, usize)> = Vec::new();
                    for face in faces.iter() {
                        let Some((fid, n)) = self.analysis_face_at(face.body, face.point) else {
                            continue;
                        };
                        let at = self.analysis_samples(face.body, fid, 1).first().map_or(
                            Vec3::new(face.point[0] as f32, face.point[1] as f32, face.point[2] as f32),
                            |s| s.0,
                        );
                        spots.push((at, n, face.body));
                    }
                    let points: Vec<Vec3> = spots.iter().map(|s| s.0).collect();
                    for (k, idx) in spread(&points, MAX_ARROWS).into_iter().enumerate() {
                        let (at, n, body) = spots[idx];
                        let diag = self.analysis_diag(body);
                        let len = diag * if spots.len() > 1 { 0.12 } else { 0.18 };
                        if k == 0 {
                            self.force_arrow(
                                i,
                                at,
                                d,
                                n,
                                len,
                                *newtons,
                                &mut loads,
                                &mut labels,
                                &mut handles,
                            );
                        } else {
                            arrow(at - d * len, at, FORCE_COLOR, &mut loads);
                        }
                    }
                }
                LoadSpec::Span {
                    faces, newtons, dir, ..
                } => {
                    // a few arrows spread over the skin; the first carries the number
                    let d = Vec3::new(dir[0] as f32, dir[1] as f32, dir[2] as f32).normalize_or_zero();
                    let mut spots: Vec<(Vec3, Vec3, usize)> = Vec::new();
                    for face in faces.iter() {
                        let Some((fid, n)) = self.analysis_face_at(face.body, face.point) else {
                            continue;
                        };
                        for (at, _) in self.analysis_samples(face.body, fid, 2) {
                            spots.push((at, n, face.body));
                        }
                    }
                    let points: Vec<Vec3> = spots.iter().map(|s| s.0).collect();
                    for (k, idx) in spread(&points, MAX_ARROWS + 2).into_iter().enumerate() {
                        let (at, n, body) = spots[idx];
                        let diag = self.analysis_diag(body);
                        if k == 0 {
                            self.force_arrow(
                                i,
                                at,
                                d,
                                n,
                                diag * 0.14,
                                *newtons,
                                &mut loads,
                                &mut labels,
                                &mut handles,
                            );
                        } else {
                            arrow(at - d * diag * 0.14, at, FORCE_COLOR, &mut loads);
                        }
                    }
                }
                LoadSpec::Pressure { faces, mpa } => {
                    // a few arrows spread over the faces that are pressed
                    let mut spots: Vec<(Vec3, Vec3, usize)> = Vec::new();
                    for face in faces.iter() {
                        let Some((fid, _)) = self.analysis_face_at(face.body, face.point) else {
                            continue;
                        };
                        for (p, n) in
                            self.analysis_samples(face.body, fid, if faces.len() > 6 { 2 } else { 5 })
                        {
                            spots.push((p, n, face.body));
                        }
                    }
                    let points: Vec<Vec3> = spots.iter().map(|s| s.0).collect();
                    for (k, idx) in spread(&points, MAX_ARROWS + 4).into_iter().enumerate() {
                        let (p, n, body) = spots[idx];
                        let diag = self.analysis_diag(body);
                        // a pressure presses on the face (a negative one pulls): the arrows point into the part, or away from it
                        let (tail, tip) = if *mpa > 0.0 {
                            (p + n * diag * 0.12, p)
                        } else {
                            (p, p + n * diag * 0.12)
                        };
                        arrow(tail, tip, FORCE_COLOR, &mut loads);
                        if k == 0 {
                            labels.push((p + n * diag * 0.14, pressure_label(*mpa), FORCE_COLOR));
                        }
                    }
                }
                LoadSpec::Near {
                    body,
                    curve,
                    newtons,
                    dir,
                    ..
                } => {
                    if curve.is_empty() {
                        continue;
                    }
                    let diag = self.analysis_diag(*body);
                    let pts: Vec<Vec3> = curve
                        .iter()
                        .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
                        .collect();
                    for w in pts.windows(2) {
                        loads.thick.extend([w[0], w[1]]);
                    }
                    let mid = pts[pts.len() / 2];
                    let n = self
                        .analysis_face_at(*body, [f64::from(mid.x), f64::from(mid.y), f64::from(mid.z)])
                        .map_or(Vec3::Z, |f| f.1);
                    let d = Vec3::new(dir[0] as f32, dir[1] as f32, dir[2] as f32).normalize_or_zero();
                    self.force_arrow(
                        i,
                        mid,
                        d,
                        n,
                        diag * 0.18,
                        *newtons,
                        &mut loads,
                        &mut labels,
                        &mut handles,
                    );
                }
            }
        }
        if !loads.thick.is_empty() || !loads.triangles.is_empty() {
            out.push(loads);
        }
        out
    }

    /// The arrow of one force: the tip on the surface where the force pushes into the part, the tail on it where it pulls away.
    #[allow(clippy::too_many_arguments)]
    fn force_arrow(
        &self,
        index: usize,
        at: Vec3,
        d: Vec3,
        n: Vec3,
        len: f32,
        newtons: f64,
        out: &mut PreviewDraw,
        labels: &mut Vec<(Vec3, String, [f32; 4])>,
        handles: &mut Vec<AimHandle>,
    ) {
        let pulls = d.dot(n) > 0.0;
        let (tail, tip) = if pulls {
            (at, at + d * len)
        } else {
            (at - d * len, at)
        };
        arrow(tail, tip, FORCE_COLOR, out);
        let end = if pulls { tip } else { tail };
        labels.push((end, rolidium_cli::verdict::force_text(newtons), FORCE_COLOR));
        handles.push(AimHandle {
            load: index,
            point: at,
            end,
            pulls,
        });
    }

    /// Makes the view of a result that has just come: the surface, the marks of the smallest safety and of the singular places.
    pub(super) fn analysis_make_view(&mut self, body: BodyId, a: &rolidium_fea::Analysis) {
        let surface = Arc::new(result_surface(a));
        let nearest = |p: [f64; 3]| -> usize {
            let mut best = (f64::MAX, 0usize);
            for (i, v) in surface.draw.positions.iter().enumerate() {
                let d = (f64::from(v[0]) - p[0]).powi(2)
                    + (f64::from(v[1]) - p[1]).powi(2)
                    + (f64::from(v[2]) - p[2]).powi(2);
                if d < best.0 {
                    best = (d, i);
                }
            }
            best.1
        };
        let mut markers = Vec::new();
        // the mark of the safety that decides (D181): across the layers of a printed part when the joints are weaker, and it says so
        let deciding = rolidium_cli::verdict::deciding(a);
        let (pattern, values) = rolidium_cli::verdict::mark(a);
        markers.push(Marker {
            vertex: nearest(deciding.at),
            kind: MarkerKind::MinSafety,
            text: trf(pattern, &values),
            advice: if a.believed_at_zone_edge && deciding.decides == rolidium_cli::verdict::Decides::Along {
                tr("This number is taken at the edge of the place where the stress is not believed (about half a wall thickness from the end of the support or the sharp edge): the stress rises towards that place, so the number grows a little with the width that is left out. Read it as a guide")
            } else {
                String::new()
            },
        });
        for p in a.singular.iter().take(5) {
            markers.push(Marker {
                vertex: nearest(p.at),
                kind: MarkerKind::Singular,
                text: format!(
                    "{}: {}",
                    tr(p.kind.name()),
                    tr("the stress depends on the rounding or the spread of the load, not counted")
                ),
                advice: tr(p.kind.advice()),
            });
        }
        self.analysis.next_serial += 1;
        self.analysis.view = Some(ResultView {
            surface: surface.clone(),
            base: surface,
            cap_plane: None,
            serial: self.analysis.next_serial,
            revision: self.doc.revision(),
            body,
            markers,
        });
        self.analysis.show_result = true;
        self.analysis.show_walls = false;
        self.layers_changed = true;
    }

    /// True when the view shows the result in place of the body.
    pub(super) fn analysis_active(&self) -> bool {
        self.analysis
            .view
            .as_ref()
            .is_some_and(|v| self.analysis.show_result && v.revision == self.doc.revision())
    }

    /// The result is out of date: the model was changed after it was calculated.
    pub(super) fn analysis_stale(&self) -> bool {
        // while a calculation runs the result that is shown is the one being made
        if self.analysis.job.is_some() {
            return false;
        }
        self.analysis
            .view
            .as_ref()
            .is_some_and(|v| v.revision != self.doc.revision())
            || self
                .analysis
                .shown
                .as_ref()
                .is_some_and(|s| !s.settled.levels.is_empty() && s.asked != self.analysis_asked())
    }

    pub(super) fn analysis_hidden(&self) -> Vec<BodyId> {
        match (&self.analysis.view, self.analysis_active()) {
            (Some(v), true) => vec![v.body],
            _ => Vec::new(),
        }
    }

    /// The scale of the movement now: the size that makes it seen, times the slider, times the swing when it is on.
    pub(super) fn analysis_scale(&self, ctx: &egui::Context) -> f32 {
        let (Some(v), Some(s)) = (&self.analysis.view, &self.analysis.shown) else {
            return 1.0;
        };
        let swing = if self.analysis.swing {
            let t = ctx.input(|i| i.time) as f32;
            0.5 - 0.5 * (t * std::f32::consts::TAU / 2.4).cos()
        } else {
            1.0
        };
        v.surface.natural_scale * s.exaggeration * swing
    }

    /// The scale and the marks for a picture (`snapshot_view`): the same as the window writes over the view.
    pub(super) fn analysis_notes(&self) -> Option<crate::worker::ResultNotes> {
        if !self.analysis_active() {
            return None;
        }
        let v = self.analysis.view.as_ref()?;
        let scale = self.analysis_scale(&self.egui_ctx);
        let pos = |i: usize| -> Vec3 {
            Vec3::from(v.surface.draw.positions[i]) + Vec3::from(v.surface.draw.movements[i]) * scale
        };
        let singular = self
            .analysis
            .shown
            .as_ref()
            .and_then(|s| s.settled.levels.last())
            .is_some_and(|(_, a, _)| a.peak_is_singular);
        let mut first = true;
        let marks = v
            .markers
            .iter()
            .map(|m| {
                let min = m.kind == MarkerKind::MinSafety;
                let write = min || std::mem::take(&mut first);
                // the short name for a picture (the long sentence is for the view of the window)
                let short = m.text.split(':').next().unwrap_or(&m.text).trim().to_string();
                (
                    pos(m.vertex),
                    min,
                    if min { m.text.clone() } else { short },
                    write,
                )
            })
            .collect();
        Some(crate::worker::ResultNotes {
            top: v.surface.top,
            plus: singular,
            marks,
        })
    }

    /// What the callback of the view gets: a new surface to put on the card (when it changed), and the scale of the movement.
    pub(super) fn analysis_scene(
        &mut self,
        ctx: &egui::Context,
    ) -> (Option<Option<Arc<ResultSurface>>>, f32) {
        // the cut of the section is coloured with the stress inside the body: made again when the plane moves
        let plane = self.view_clip();
        if let (Some(v), Some((_, a, _))) = (
            self.analysis.view.as_mut(),
            self.analysis.shown.as_ref().and_then(|s| s.settled.levels.last()),
        ) {
            if v.cap_plane != plane {
                v.surface = match plane {
                    Some(pl) => Arc::new(v.base.with_cap(a, pl)),
                    None => v.base.clone(),
                };
                v.cap_plane = plane;
                self.analysis.next_serial += 1;
                v.serial = self.analysis.next_serial;
            }
        }
        let want = if self.analysis_active() {
            self.analysis.view.as_ref().map(|v| (v.serial, v.surface.clone()))
        } else {
            None
        };
        let serial = want.as_ref().map_or(0, |w| w.0);
        let sent = if serial != self.analysis.sent_serial {
            self.analysis.sent_serial = serial;
            Some(want.map(|w| w.1))
        } else {
            None
        };
        if self.analysis_active() && self.analysis.swing {
            ctx.request_repaint();
        }
        (sent, self.analysis_scale(ctx))
    }

    /// The stress under the pointer: the ray of the pointer against the triangles of the result at the shape that is drawn now.
    fn analysis_value_under(&self, ray: (Vec3, Vec3), scale: f32) -> Option<f32> {
        let v = self.analysis.view.as_ref()?;
        let d = &v.surface.draw;
        let pos = |i: u32| {
            let i = i as usize;
            Vec3::from(d.positions[i]) + Vec3::from(d.movements[i]) * scale
        };
        let (o, dir) = ray;
        let mut best: Option<(f32, f32)> = None;
        for t in d.indices.as_chunks::<3>().0 {
            let (a, b, c) = (pos(t[0]), pos(t[1]), pos(t[2]));
            let (e1, e2) = (b - a, c - a);
            let p = dir.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - a;
            let u = s.dot(p) * inv;
            if !(-1e-4..=1.0001).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let w = dir.dot(q) * inv;
            if w < -1e-4 || u + w > 1.0001 {
                continue;
            }
            let tt = e2.dot(q) * inv;
            if tt > 0.0 && best.is_none_or(|(bt, _)| tt < bt) {
                let val = v.surface.values[t[0] as usize] * (1.0 - u - w)
                    + v.surface.values[t[1] as usize] * u
                    + v.surface.values[t[2] as usize] * w;
                best = Some((tt, val));
            }
        }
        best.map(|b| b.1)
    }

    /// What is drawn over the view: the buttons Result and Model, the scale of the colours, the stress under the pointer, the marks, the texts of the arrows and the handle of an arrow that is aimed.
    pub(super) fn analysis_overlay(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        let has_view = self.analysis.view.is_some();
        let painter = ui.painter().with_clip_rect(rect);
        // the places that texts must not cover: the marks of the singular places and of the smallest safety, and the texts that are written (the buttons are in the corner)
        let mut taken: Vec<Rect> = vec![Rect::from_min_size(
            rect.min + Vec2::new(8.0, 8.0),
            Vec2::new(300.0, 70.0),
        )];
        if self.analysis.view.is_some() {
            taken.push(Rect::from_min_size(
                Pos2::new(rect.max.x - 135.0, rect.center().y - rect.height() * 0.25),
                Vec2::new(135.0, rect.height() * 0.5),
            ));
        }
        // (for the tests of the window: where every mark is on the model and on the screen)
        let mut mark_probe: Vec<(bool, [f32; 3], [f32; 2], bool)> = Vec::new();
        let eye = self.camera.eye();
        if let Some(v) = &self.analysis.view {
            let scale = self.analysis_scale(ctx);
            for m in &v.markers {
                let p = Vec3::from(v.surface.draw.positions[m.vertex])
                    + Vec3::from(v.surface.draw.movements[m.vertex]) * scale;
                if let Some(s) = self.project(p, rect) {
                    taken.push(Rect::from_center_size(s, Vec2::splat(26.0)));
                    // a mark on the side of the body that looks away from the eye
                    let behind = Vec3::from(v.surface.draw.normals[m.vertex]).dot(eye - p) < 0.0;
                    mark_probe.push((
                        m.kind == MarkerKind::MinSafety,
                        v.surface.draw.positions[m.vertex],
                        [s.x, s.y],
                        behind,
                    ));
                }
            }
        }
        self.analysis.mark_probe = mark_probe;
        // D179: the parts of a mesh that falls apart, each in a colour of its own with its number (the held ones green); the message says which are not held
        if let Some(r) = &self.analysis.refusal {
            const LOOSE: [[u8; 3]; 5] = [
                [235, 70, 70],
                [245, 160, 40],
                [200, 80, 220],
                [60, 160, 245],
                [240, 220, 60],
            ];
            for (i, part) in r.parts.iter().enumerate().take(40) {
                let c = Vec3::new(
                    part.centre[0] as f32,
                    part.centre[1] as f32,
                    part.centre[2] as f32,
                );
                let Some(s) = self.project(c, rect) else {
                    continue;
                };
                let edge = self.project(c + Vec3::new(part.radius as f32, 0.0, 0.0), rect);
                let radius = edge.map_or(10.0, |e| (e - s).length()).clamp(9.0, 60.0);
                let rgb = if part.held {
                    [90, 200, 110]
                } else {
                    LOOSE[i % LOOSE.len()]
                };
                let colour = crate::theme::rgb(rgb[0], rgb[1], rgb[2]);
                painter.circle_stroke(s, radius, egui::Stroke::new(2.5, colour));
                place_text(
                    &painter,
                    &mut taken,
                    rect,
                    s + Vec2::new(radius, -radius),
                    &format!("{}", i + 1),
                    &egui::FontId::proportional(15.0),
                    colour,
                );
            }
        }
        // the texts of the arrows
        if self.analysis.show_marks {
            let labels = self.analysis.labels.borrow().clone();
            for (p, text, c) in labels {
                if let Some(s) = self.project(p, rect) {
                    place_text(
                        &painter,
                        &mut taken,
                        rect,
                        s,
                        &text,
                        &egui::FontId::proportional(14.0),
                        crate::theme::rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8),
                    );
                }
            }
        }
        self.analysis_aim(ctx, ui, rect, pointer);
        if !has_view {
            return;
        }
        // the buttons
        let stale = self.analysis_stale();
        egui::Area::new(egui::Id::new("analysis_view_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min + Vec2::new(12.0, 12.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let r1 = ui.selectable_label(self.analysis.show_result && !stale, tr("Result"));
                        let r2 = ui.selectable_label(!self.analysis.show_result || stale, tr("Model"));
                        self.probe_widget("analysis_show_result", r1.rect);
                        self.probe_widget("analysis_show_model", r2.rect);
                        if r1.clicked() {
                            self.analysis.show_result = true;
                        }
                        if r2.clicked() {
                            self.analysis.show_result = false;
                        }
                        let r3 = ui.checkbox(&mut self.analysis.swing, tr("Swing"));
                        self.probe_widget("analysis_swing", r3.rect);
                        let r4 = ui.checkbox(&mut self.analysis.show_marks, tr("Marks"));
                        if r4.changed() {
                            self.layers_changed = true;
                        }
                        let r5 = ui
                            .checkbox(&mut self.analysis.show_walls, tr("Mesh through the walls"))
                            .on_hover_text(tr("Colours the body by the number of elements that lie through its wall at each place: red where there are fewer than two (bending is too stiff there and the stress is not to be trusted), green from four on"));
                        self.probe_widget("analysis_show_walls", r5.rect);
                        if r5.changed() {
                            self.analysis_set_layer();
                        }
                    });
                    if stale {
                        ui.colored_label(
                            crate::theme::rgb(240, 200, 110),
                            tr("The result is out of date: calculate again"),
                        );
                    }
                });
            });
        if !self.analysis_active() {
            return;
        }
        let scale = self.analysis_scale(ctx);
        let Some(v) = &self.analysis.view else { return };
        // the scale of the colours
        let top = v.surface.top;
        let singular = self
            .analysis
            .shown
            .as_ref()
            .and_then(|s| s.settled.levels.last())
            .is_some_and(|(_, a, _)| a.peak_is_singular);
        let bar = Rect::from_min_size(
            Pos2::new(rect.max.x - 120.0, rect.center().y - rect.height() * 0.22),
            Vec2::new(16.0, rect.height() * 0.44),
        );
        let steps = 48;
        for i in 0..steps {
            let t0 = 1.0 - (i as f64 + 1.0) / steps as f64;
            let c = colormap(t0 + 0.5 / steps as f64);
            let y0 = bar.min.y + bar.height() * i as f32 / steps as f32;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(bar.min.x, y0),
                    Pos2::new(bar.max.x, y0 + bar.height() / steps as f32 + 0.5),
                ),
                0.0,
                crate::theme::rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8),
            );
        }
        painter.rect_stroke(
            bar,
            0.0,
            Stroke::new(1.0, crate::viewlabel::BORDER),
            egui::StrokeKind::Outside,
        );
        let font = egui::FontId::proportional(13.0);
        let ink = crate::theme::rgb(235, 235, 235);
        let walls = v.surface.walls;
        let ticks = if walls {
            // the layer of the walls: red (the top of the colours) is no element through the wall, the bottom four and more
            [
                (1.0, "0".to_string()),
                (0.5, "2".to_string()),
                (0.0, "4+".to_string()),
            ]
        } else {
            [
                (
                    1.0,
                    format!(
                        "{}{}",
                        local_number(&format!("{top:.1}")),
                        if singular { "+" } else { "" }
                    ),
                ),
                (0.5, local_number(&format!("{:.1}", top * 0.5))),
                (0.0, "0".to_string()),
            ]
        };
        for (t, text) in ticks {
            crate::viewlabel::text(
                &painter,
                Pos2::new(bar.max.x + 6.0, bar.max.y - bar.height() * t),
                egui::Align2::LEFT_CENTER,
                text,
                font.clone(),
                ink,
            );
        }
        crate::viewlabel::text(
            &painter,
            // (the longer title of the layer of the walls ends at the edge of the view instead of starting at the bar)
            if walls {
                Pos2::new(rect.max.x - 10.0, bar.min.y - 10.0)
            } else {
                Pos2::new(bar.min.x, bar.min.y - 10.0)
            },
            if walls {
                egui::Align2::RIGHT_BOTTOM
            } else {
                egui::Align2::LEFT_BOTTOM
            },
            if walls {
                tr("Elements through the wall")
            } else {
                tr("von Mises, MPa")
            },
            font.clone(),
            ink,
        );
        // the warning that goes with every result stays in the picture (a screenshot of the view has it too)
        {
            let galley = painter.layout(
                tr(rolidium_cli::verdict::DISCLAIMER),
                egui::FontId::proportional(12.0),
                crate::theme::rgb(255, 214, 120),
                (rect.width() - 24.0).max(100.0),
            );
            let size = galley.size();
            let at = Pos2::new(rect.min.x + 8.0, rect.max.y - size.y - 8.0);
            painter.rect_filled(
                Rect::from_min_size(at - Vec2::new(4.0, 3.0), size + Vec2::new(8.0, 6.0)),
                3.0,
                Color32::from_rgba_unmultiplied(10, 10, 10, 190),
            );
            painter.galley(at, galley, crate::theme::rgb(255, 214, 120));
        }
        // the marks
        let pos = |i: usize| -> Vec3 {
            Vec3::from(v.surface.draw.positions[i]) + Vec3::from(v.surface.draw.movements[i]) * scale
        };
        let mut hovered_mark: Option<&Marker> = None;
        let mut first_singular = true;
        for m in &v.markers {
            let Some(s) = self.project(pos(m.vertex), rect) else {
                continue;
            };
            let near = pointer.is_some_and(|p| p.distance(s) < 14.0);
            // a yellow mark on the far side of the body (the end of a support under a plate) is drawn small and faint: it is not a place that is seen, and it must not look as if it lay on
            // what is in front of it (the mark of the smallest safety in a bend above it)
            let behind = Vec3::from(v.surface.draw.normals[m.vertex]).dot(eye - pos(m.vertex)) < 0.0;
            match m.kind {
                MarkerKind::Singular if behind && !near => {
                    let tri = [
                        s + Vec2::new(0.0, -5.0),
                        s + Vec2::new(4.5, 3.0),
                        s + Vec2::new(-4.5, 3.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri.to_vec(),
                        egui::Color32::from_rgba_unmultiplied(255, 214, 40, 70),
                        Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(40, 30, 0, 110)),
                    ));
                }
                MarkerKind::MinSafety => {
                    painter.circle_stroke(s, 8.0, Stroke::new(2.5, crate::theme::rgb(255, 255, 255)));
                    painter.circle_stroke(s, 10.5, Stroke::new(1.5, crate::theme::rgb(20, 20, 20)));
                    place_text(
                        &painter,
                        &mut taken,
                        rect,
                        s,
                        &m.text,
                        &font,
                        crate::theme::rgb(255, 255, 255),
                    );
                }
                MarkerKind::Singular => {
                    let tri = [
                        s + Vec2::new(0.0, -10.0),
                        s + Vec2::new(9.0, 6.0),
                        s + Vec2::new(-9.0, 6.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        tri.to_vec(),
                        crate::theme::rgb(255, 214, 40),
                        Stroke::new(1.5, crate::theme::rgb(40, 30, 0)),
                    ));
                    painter.text(
                        s + Vec2::new(0.0, 2.0),
                        egui::Align2::CENTER_CENTER,
                        "!",
                        egui::FontId::proportional(11.0),
                        crate::theme::rgb(40, 30, 0),
                    );
                    if near {
                        hovered_mark = Some(m);
                    } else if first_singular {
                        // the first one says in the view what it is, the others when the pointer is on them
                        first_singular = false;
                        place_text(
                            &painter,
                            &mut taken,
                            rect,
                            s,
                            &m.text,
                            &font,
                            crate::theme::rgb(255, 224, 120),
                        );
                    }
                }
            }
        }
        // the strain gauges: a ring with the reading
        if self.analysis.show_marks && !self.analysis.saved.gauges.is_empty() {
            if let Some((_, an, setup)) = self.analysis.shown.as_ref().and_then(|s| s.settled.levels.last()) {
                let list: Vec<rolidium_fea::Gauge> = self
                    .analysis
                    .saved
                    .gauges
                    .iter()
                    .map(|g| rolidium_fea::Gauge {
                        at: g.at,
                        dir: Some(g.dir),
                    })
                    .collect();
                for (i, g) in rolidium_fea::gauge_results(an, setup, &list).iter().enumerate() {
                    let at = Vec3::new(g.at[0] as f32, g.at[1] as f32, g.at[2] as f32)
                        + Vec3::new(
                            g.displacement[0] as f32,
                            g.displacement[1] as f32,
                            g.displacement[2] as f32,
                        ) * scale;
                    if let Some(s) = self.project(at, rect) {
                        painter.circle_stroke(s, 6.0, Stroke::new(2.0, crate::theme::rgb(80, 230, 255)));
                        painter.circle_filled(s, 2.0, crate::theme::rgb(80, 230, 255));
                        let text = format!(
                            "G{} {}",
                            i + 1,
                            g.microstrain
                                .map_or(local_number(&format!("{:.1} MPa", g.von_mises)), |m| format!(
                                    "{m:.0} \u{b5}\u{3b5}"
                                ))
                        );
                        place_text(
                            &painter,
                            &mut taken,
                            rect,
                            s,
                            &text,
                            &font,
                            crate::theme::rgb(120, 235, 255),
                        );
                    }
                }
            }
        }
        if let (Some(m), Some(p)) = (hovered_mark, pointer) {
            crate::viewlabel::text(
                &painter,
                p + Vec2::new(16.0, 18.0),
                egui::Align2::LEFT_TOP,
                format!("{}\n{}", m.text, m.advice),
                font.clone(),
                crate::theme::rgb(255, 224, 120),
            );
        } else if let Some(p) = pointer.filter(|p| rect.contains(*p)) {
            // the stress under the pointer
            let aspect = rect.width() / rect.height().max(1.0);
            let ray = self.camera.ray(Self::ndc(p, rect), aspect);
            if let Some(val) = self.analysis_value_under(ray, scale) {
                crate::viewlabel::text(
                    &painter,
                    p + Vec2::new(16.0, -16.0),
                    egui::Align2::LEFT_BOTTOM,
                    if walls {
                        trf(
                            "{} elements through the wall",
                            &[if val >= 4.0 {
                                "4+".to_string()
                            } else {
                                format!("{val:.1}")
                            }],
                        )
                    } else {
                        local_number(&format!("{val:.1} MPa"))
                    },
                    egui::FontId::proportional(15.0),
                    crate::theme::rgb(255, 255, 255),
                );
                self.analysis.hover_value = Some(val);
            } else {
                self.analysis.hover_value = None;
            }
        }
    }

    /// The handle of the arrow that is aimed: dragging it turns the force (the end of the arrow that is away from the surface follows the pointer on the plane square to the view).
    fn analysis_aim(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        let Some(i) = self.analysis.aim else { return };
        let Some(h) = self
            .analysis
            .handles
            .borrow()
            .iter()
            .find(|h| h.load == i)
            .copied()
        else {
            return;
        };
        let (Some(end), Some(origin)) = (self.project(h.end, rect), self.project(h.point, rect)) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        painter.line_segment([origin, end], Stroke::new(1.5, crate::theme::rgb(255, 255, 255)));
        painter.circle_filled(end, 9.0, crate::theme::rgb(255, 140, 30));
        painter.circle_stroke(end, 9.0, Stroke::new(2.0, crate::theme::rgb(255, 255, 255)));
        let id = egui::Id::new(("analysis_aim", i));
        let r = ui.interact(
            Rect::from_center_size(end, Vec2::splat(22.0)),
            id,
            egui::Sense::drag(),
        );
        self.probe_widget("analysis_aim_handle", r.rect);
        if r.dragged() {
            if let Some(p) = pointer {
                let aspect = rect.width() / rect.height().max(1.0);
                let (o, d) = self.camera.ray(Self::ndc(p, rect), aspect);
                // the plane through the point of the force, square to the way the camera looks
                let n = (self.camera.target - self.camera.eye()).normalize();
                let den = d.dot(n);
                if den.abs() > 1e-6 {
                    let t = (h.point - o).dot(n) / den;
                    let hit = o + d * t;
                    let out = (hit - h.point).normalize_or_zero();
                    if out != Vec3::ZERO {
                        // the end that is away from the surface follows the pointer; the force is along the arrow (it pulls away from the part) or against it (it pushes in)
                        let dir = if h.pulls { out } else { -out };
                        self.analysis_set_direction(
                            i,
                            [f64::from(dir.x), f64::from(dir.y), f64::from(dir.z)],
                        );
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    /// Sets the direction of force number `i` of the setup (a vector that is made of length 1).
    pub(super) fn analysis_set_direction(&mut self, i: usize, dir: [f64; 3]) {
        let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if l < 1e-9 {
            return;
        }
        let d = [dir[0] / l, dir[1] / l, dir[2] / l];
        match self.analysis.saved.loads.get_mut(i) {
            Some(LoadSpec::Force { dir, .. })
            | Some(LoadSpec::Near { dir, .. })
            | Some(LoadSpec::Span { dir, .. }) => *dir = d,
            _ => {}
        }
        self.layers_changed = true;
    }

    /// A signature of what the layers of the analysis show.
    pub(super) fn analysis_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let a = &self.analysis;
        a.show_marks.hash(&mut h);
        a.aim.hash(&mut h);
        format!("{:?}", a.saved.fixed).hash(&mut h);
        format!("{:?}", a.saved.loads).hash(&mut h);
        h.finish()
    }
}

/// Writes a text near `anchor` where it does not cover the marks and the texts that are already there (`taken`): the first of the places right, left, above and below it that is free and inside `bounds`.
fn place_text(
    painter: &egui::Painter,
    taken: &mut Vec<Rect>,
    bounds: Rect,
    anchor: Pos2,
    text: &str,
    font: &egui::FontId,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    let size = galley.size() + Vec2::new(8.0, 4.0);
    let candidates = [
        Vec2::new(14.0, -size.y - 4.0),
        Vec2::new(14.0, 10.0),
        Vec2::new(-size.x - 14.0, -size.y - 4.0),
        Vec2::new(-size.x - 14.0, 10.0),
        Vec2::new(-size.x / 2.0, -size.y - 18.0),
        Vec2::new(-size.x / 2.0, 18.0),
        Vec2::new(14.0, -size.y - 28.0),
        Vec2::new(14.0, 30.0),
    ];
    let mut chosen = Rect::from_min_size(anchor + candidates[0], size);
    for c in candidates {
        let r = Rect::from_min_size(anchor + c, size);
        if bounds.contains_rect(r) && !taken.iter().any(|t| t.intersects(r)) {
            chosen = r;
            break;
        }
    }
    taken.push(chosen);
    crate::viewlabel::text(
        painter,
        chosen.min + Vec2::new(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        text,
        font.clone(),
        color,
    );
}

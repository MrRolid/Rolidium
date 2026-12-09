// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The sketch plane in the view (D169): a half transparent surface a little larger than the bodies it cuts, the outline of its cut through the bodies in a strong
//! colour (live while the plane moves: from the triangles of the bodies), and, when the plane stands still, the exact cut (lines, arcs and circles from the
//! kernel) as curves of the sketch that the drawing snaps to.

use super::*;
use rolidium_kernel::SectionCurve;

/// The colour of the cut through the bodies.
pub const CUT_COLOR: [f32; 4] = [1.0, 0.25, 0.85, 1.0];

/// The plane and the bodies a cut was worked out for: the bits of the plane, the stamps of the meshes, how many bodies and hidden ones.
type CutKey = ([u64; 6], u64, usize);

/// What the plane cuts.
#[derive(Default)]
pub struct PlaneSection {
    /// The plane and the bodies (the stamps of their meshes, how many are hidden) it was worked out for.
    key: Option<CutKey>,
    /// The cut through the triangles of the bodies (pairs of points), for the view.
    pub segments: Vec<Vec3>,
    /// The corners of the surface of the plane.
    pub quad: Option<[Vec3; 4]>,
    /// The exact cut as shapes of the sketch (for the snaps), and for which key.
    pub exact: Vec<Entity>,
    exact_key: Option<CutKey>,
    /// The exact cut being worked out on its thread, for which key.
    job: Option<(CutKey, std::sync::mpsc::Receiver<Vec<Entity>>)>,
}

fn plane_key(p: &PlaneDef) -> [u64; 6] {
    [
        p.origin.x.to_bits(),
        p.origin.y.to_bits(),
        p.origin.z.to_bits(),
        p.normal.x.to_bits(),
        p.normal.y.to_bits(),
        p.normal.z.to_bits(),
    ]
}

const EPS: f32 = 1e-3;

/// The cut of the triangles of a mesh by the plane `n . x = d`: pairs of points.
fn slice_mesh(m: &rolidium_kernel::Mesh, n: Vec3, d: f32, out: &mut Vec<Vec3>) {
    for tri in m.indices.as_chunks::<3>().0 {
        let p = [
            m.positions[tri[0] as usize],
            m.positions[tri[1] as usize],
            m.positions[tri[2] as usize],
        ];
        // a corner within a thousandth of a millimetre of the plane lies on it: a face in the plane (a sketch on a face) is not a cut, whichever way the
        // rounding of single precision goes
        let side = p.map(|q| {
            let v = n.dot(q) - d;
            if v > EPS {
                1
            } else if v < -EPS {
                -1
            } else {
                0
            }
        });
        let s = p.map(|q| n.dot(q) - d);
        let mut pts: Vec<Vec3> = Vec::with_capacity(2);
        for k in 0..3 {
            // the plane through a corner, between the other two
            if side[k] == 0 && side[(k + 1) % 3] * side[(k + 2) % 3] < 0 {
                pts.push(p[k]);
            }
        }
        for k in 0..3 {
            let (a, b) = (k, (k + 1) % 3);
            if side[a] * side[b] < 0 {
                let t = s[a] / (s[a] - s[b]);
                pts.push(p[a] + (p[b] - p[a]) * t);
            }
        }
        if pts.len() == 2 && pts[0].distance(pts[1]) > 1e-6 {
            out.extend(pts);
        }
    }
}

impl App {
    /// Works the cut out again when the plane or the bodies changed; the exact cut only when the plane stands still (not while its arrow is dragged).
    pub(super) fn plane_section_update(&mut self) {
        let Some(sm) = &self.sk else {
            if self.plane_section.key.is_some() {
                self.plane_section = Default::default();
                self.layers_changed = true;
            }
            return;
        };
        let plane = sm.plane;
        // the bodies by the stamps of their meshes (a change of a sketch does not cut again)
        let stamps = self.meshes.iter().fold(0u64, |h, m| {
            h.rotate_left(7) ^ m.stamp ^ m.id.wrapping_mul(0x9e37_79b9)
        });
        let hidden = self.doc.bodies().iter().filter(|b| !b.visible).count();
        let key = (plane_key(&plane), stamps, self.meshes.len() * 1000 + hidden);
        let moving = self.plane_move.as_ref().is_some_and(|p| p.dragging());
        if self.plane_section.key != Some(key) {
            let n = plane.normal.normalize().as_vec3();
            let d = n.dot(plane.origin.as_vec3());
            let mut segs = Vec::new();
            for e in self.meshes.iter() {
                if self.doc.body(e.id).is_some_and(|b| !b.visible) {
                    continue;
                }
                slice_mesh(&e.mesh, n, d, &mut segs);
            }
            // the surface of the plane: a little larger than what it cuts (none when it cuts nothing: the grid shows the plane then)
            let (u, v) = (plane.x_dir.as_vec3(), plane.y_dir().as_vec3());
            let o = plane.origin.as_vec3();
            let quad = (!segs.is_empty()).then(|| {
                let (mut a, mut b) = (
                    glam::Vec2::splat(f32::INFINITY),
                    glam::Vec2::splat(f32::NEG_INFINITY),
                );
                for p in &segs {
                    let q = glam::Vec2::new((*p - o).dot(u), (*p - o).dot(v));
                    a = a.min(q);
                    b = b.max(q);
                }
                let m = ((b - a).max_element() * 0.12).max(2.0);
                let (a, b) = (a - glam::Vec2::splat(m), b + glam::Vec2::splat(m));
                let at = |x: f32, y: f32| o + u * x + v * y;
                [at(a.x, a.y), at(b.x, a.y), at(b.x, b.y), at(a.x, b.y)]
            });
            self.plane_section.key = Some(key);
            self.plane_section.segments = segs;
            self.plane_section.quad = quad;
            self.layers_changed = true;
        }
        // the result of the exact cut, when its thread is done (it is used when the plane and the bodies are still the same)
        if let Some((k, rx)) = &self.plane_section.job {
            match rx.try_recv() {
                Ok(exact) => {
                    if *k == key {
                        self.plane_section.exact = exact;
                        self.plane_section.exact_key = Some(key);
                    }
                    self.plane_section.job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.plane_section.job = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if !moving
            && self.plane_section.exact_key != Some(key)
            && self.plane_section.job.as_ref().is_none_or(|(k, _)| *k != key)
        {
            if self.plane_section.segments.is_empty() {
                self.plane_section.exact.clear();
                self.plane_section.exact_key = Some(key);
                self.plane_section.job = None;
                return;
            }
            // the bodies whose boxes the plane crosses, at most 40 (a large assembly keeps the snaps of the triangles only); the kernel cuts them on a thread of
            // its own, as a large freeform body takes most of a second
            let n = plane.normal.normalize();
            let solids: Vec<rolidium_kernel::Solid> = self
                .doc
                .bodies()
                .iter()
                .filter(|b| b.visible)
                .filter(|b| {
                    let Ok((lo, hi)) = b.solid.bounding_box() else {
                        return false;
                    };
                    let s: Vec<f64> = (0..8)
                        .map(|k| {
                            let c = DVec3::new(
                                if k & 1 == 0 { lo.x } else { hi.x },
                                if k & 2 == 0 { lo.y } else { hi.y },
                                if k & 4 == 0 { lo.z } else { hi.z },
                            );
                            (c - plane.origin).dot(n)
                        })
                        .collect();
                    !(s.iter().all(|x| *x > 1e-9) || s.iter().all(|x| *x < -1e-9))
                })
                .take(40)
                .map(|b| b.solid.clone())
                .collect();
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = self.egui_ctx.clone();
            std::thread::spawn(move || {
                let mut exact = Vec::new();
                for solid in solids {
                    let Ok(curves) = solid.section(plane.origin, n, 0.01) else {
                        continue;
                    };
                    for c in curves {
                        let e = match c {
                            SectionCurve::Line { a, b } => Some(Entity::Line {
                                a: plane.to_2d(a),
                                b: plane.to_2d(b),
                            }),
                            SectionCurve::Arc { a, mid, b } => {
                                Entity::arc_through(plane.to_2d(a), plane.to_2d(mid), plane.to_2d(b))
                            }
                            SectionCurve::Circle { center, radius, .. } => Some(Entity::Circle {
                                center: plane.to_2d(center),
                                radius,
                            }),
                        };
                        if let Some(e) = e.filter(|e| e.validate().is_ok()) {
                            exact.push(e);
                        }
                    }
                }
                let _ = tx.send(exact);
                ctx.request_repaint();
            });
            self.plane_section.job = Some((key, rx));
        }
    }

    /// The surface of the plane and the cut, for the view.
    pub(super) fn plane_section_layers(&self) -> Vec<PreviewDraw> {
        if self.sk.is_none() || self.helpers_hidden() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some(q) = self.plane_section.quad {
            out.push(PreviewDraw {
                triangles: vec![q[0], q[1], q[2], q[0], q[2], q[3]],
                color: [0.35, 0.6, 1.0, 0.10],
                lines: vec![q[0], q[1], q[1], q[2], q[2], q[3], q[3], q[0]],
                line_color: [0.45, 0.7, 1.0, 0.55],
                ..Default::default()
            });
        }
        if !self.plane_section.segments.is_empty() {
            out.push(PreviewDraw {
                thick: self.plane_section.segments.clone(),
                thick_color: CUT_COLOR,
                ..Default::default()
            });
        }
        out
    }

    pub(super) fn plane_section_probe(&self) -> serde_json::Value {
        serde_json::json!({
            "segments": self.plane_section.segments.len() / 2,
            "exact": self.plane_section.exact.len(),
            "quad": self.plane_section.quad.map(|q| q.map(|p| [p.x, p.y, p.z])),
        })
    }
}

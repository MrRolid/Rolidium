// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The sketch plane in the view (D169): a half transparent surface a little larger than the bodies it cuts, the outline of its cut through the bodies in a strong
//! colour (live while the plane moves: from the triangles of the bodies), and, when the plane stands still, the exact cut (lines, arcs and circles from the
//! kernel) as curves of the sketch that the drawing snaps to.

use super::*;
use rolidium_kernel::SectionCurve;

/// The colour of the cut through the bodies.
pub const CUT_COLOR: [f32; 4] = [1.0, 0.25, 0.85, 1.0];

/// What the plane cuts.
#[derive(Default)]
pub struct PlaneSection {
    /// The plane and the bodies (the stamps of their meshes, how many are hidden) it was worked out for.
    key: Option<([u64; 6], u64, usize)>,
    /// The cut through the triangles of the bodies (pairs of points), for the view.
    pub segments: Vec<Vec3>,
    /// The corners of the surface of the plane.
    pub quad: Option<[Vec3; 4]>,
    /// The exact cut as shapes of the sketch (for the snaps), and for which key.
    pub exact: Vec<Entity>,
    exact_key: Option<([u64; 6], u64, usize)>,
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

/// The cut of the triangles of a mesh by the plane `n . x = d`: pairs of points.
fn slice_mesh(m: &rolidium_kernel::Mesh, n: Vec3, d: f32, out: &mut Vec<Vec3>) {
    for tri in m.indices.as_chunks::<3>().0 {
        let p = [
            m.positions[tri[0] as usize],
            m.positions[tri[1] as usize],
            m.positions[tri[2] as usize],
        ];
        let s = p.map(|q| n.dot(q) - d);
        let mut pts: Vec<Vec3> = Vec::with_capacity(2);
        for k in 0..3 {
            let (a, b) = (k, (k + 1) % 3);
            if (s[a] > 0.0) != (s[b] > 0.0) {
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
        if !moving && self.plane_section.exact_key != Some(key) && self.idle() {
            let mut exact = Vec::new();
            if !self.plane_section.segments.is_empty() {
                // at most 40 bodies are cut exactly (a large assembly keeps the snaps of the triangles only)
                let mut cut = 0;
                for b in self.doc.bodies().iter().filter(|b| b.visible) {
                    if cut >= 40 {
                        break;
                    }
                    // only the bodies the plane cuts (their boxes)
                    let Ok((lo, hi)) = b.solid.bounding_box() else {
                        continue;
                    };
                    let n = plane.normal.normalize();
                    let corners = (0..8).map(|k| {
                        DVec3::new(
                            if k & 1 == 0 { lo.x } else { hi.x },
                            if k & 2 == 0 { lo.y } else { hi.y },
                            if k & 4 == 0 { lo.z } else { hi.z },
                        )
                    });
                    let s: Vec<f64> = corners.map(|c| (c - plane.origin).dot(n)).collect();
                    if s.iter().all(|x| *x > 1e-9) || s.iter().all(|x| *x < -1e-9) {
                        continue;
                    }
                    cut += 1;
                    let Ok(curves) = b.solid.section(plane.origin, n, 0.01) else {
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
            }
            self.plane_section.exact = exact;
            self.plane_section.exact_key = Some(key);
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

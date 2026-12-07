// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Where the stress of a calculation is not to be believed: it grows without limit with every refinement along the edge where a support ends (the held movement stops there in one element), along a sharp
//! inner (re-entrant) edge and at a force that has no width (on an edge or at a point). The end of a load that is spread over a face is no singularity (the stress stays finite there), and a rounded
//! transition is none either. The curves are found on the surface; the settling check looks at the largest stress away from them (D121, D125).

use crate::surface::{cross, dot, len, mul, sub, SurfaceMesh, V3};
use std::collections::HashMap;

type EdgeKey = ([i64; 3], [i64; 3]);

/// What makes a place singular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The edge where a face that is held ends.
    SupportEdge,
    /// The edge where a face that is loaded ends.
    LoadEdge,
    /// A sharp inner (concave) edge or corner.
    InnerEdge,
    /// A force that acts on an edge or at a point.
    ConcentratedForce,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::SupportEdge => "the end of a support",
            Kind::LoadEdge => "the end of a load",
            Kind::InnerEdge => "a sharp inner edge",
            Kind::ConcentratedForce => "a force on an edge or at a point",
        }
    }

    /// What the person can do about it.
    pub fn advice(self) -> &'static str {
        match self {
            Kind::SupportEdge => "the real part is held by a surface that gives a little, not by an edge that does not move at all: spread the support over more of the face, or round the edge",
            Kind::LoadEdge => "spread the load over a larger face, or round the edge where it ends",
            Kind::InnerEdge => "the stress in a sharp inner corner is infinite in the theory and in the real part it is set by the radius of the corner: round it (a radius of a few tenths of the thickness)",
            Kind::ConcentratedForce => "a force on a line or a point is infinite in the theory: give it a width (the size of the real contact) or put it on a face",
        }
    }
}

/// A piece of a singular curve: its ends, what makes it singular, how far from it the stress is left out of what is believed (`reach`: at most an element and a quarter of the thickness), and how far for the
/// check of the settling (`wide`: half of the thickness whatever the elements, so that the number that is followed does not depend on the size of the elements, D125).
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub a: V3,
    pub b: V3,
    pub kind: Kind,
    pub reach: f64,
    pub wide: f64,
}

/// The reach of the singularity around a piece: the size of the element, but not more than a quarter of the thickness of the body there (and not less than a third of the element, where the nodes of the
/// edge itself are).
pub fn reach_for(size: f64, thickness: f64) -> f64 {
    (0.25 * thickness).clamp(0.35 * size, size.max(1e-9))
}

/// The distance to the other side of the body from a point on the surface, along the inner directions at an edge of the faces with the outward normals `n1` and `n2` (the shortest of three rays).
fn thickness_at(surface: &SurfaceMesh, at: V3, n1: V3, n2: V3, eps: f64, diag: f64) -> f64 {
    let sum = [n1[0] + n2[0], n1[1] + n2[1], n1[2] + n2[2]];
    let l = len(sum);
    let bis = if l > 1e-6 {
        mul(sum, -1.0 / l)
    } else {
        mul(n1, -1.0)
    };
    let tilt = |n: V3| {
        let d = [
            -n[0] + 0.15 * bis[0],
            -n[1] + 0.15 * bis[1],
            -n[2] + 0.15 * bis[2],
        ];
        mul(d, 1.0 / len(d).max(1e-12))
    };
    let mut best = diag;
    for d in [bis, tilt(n1), tilt(n2)] {
        if let Some(t) = ray_hit(surface, at, d, eps) {
            best = best.min(t);
        }
    }
    best
}

/// The nearest hit of a ray with the surface farther than `eps` (the Moller-Trumbore test against every triangle).
fn ray_hit(surface: &SurfaceMesh, o: V3, d: V3, eps: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        let e1 = sub(p[1], p[0]);
        let e2 = sub(p[2], p[0]);
        let h = cross(d, e2);
        let a = dot(e1, h);
        if a.abs() < 1e-12 {
            continue;
        }
        let f = 1.0 / a;
        let s = sub(o, p[0]);
        let u = f * dot(s, h);
        if !(-1e-9..=1.0 + 1e-9).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let v = f * dot(d, q);
        if v < -1e-9 || u + v > 1.0 + 1e-9 {
            continue;
        }
        let tt = f * dot(e2, q);
        if tt > eps && best.is_none_or(|b| tt < b) {
            best = Some(tt);
        }
    }
    best
}

/// The curves of the surface (as pieces not longer than `size`) along which the stress is singular: the boundary of a face that holds (`held`) and the sharp inner (re-entrant) edges. The end of a face that
/// is loaded is not one (D125), and an edge where the faces meet in a rounded way (the angle between the normals under 30 degrees) is not a sharp one. Every piece has its reach (`reach_for`).
pub fn singular_pieces(surface: &SurfaceMesh, held: &[u32], size: f64) -> Vec<Piece> {
    let piece = size;
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let mut edges: HashMap<EdgeKey, Vec<(u32, V3, V3)>> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (p[e], p[(e + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            let k = if ka < kb { (ka, kb) } else { (kb, ka) };
            edges.entry(k).or_default().push((t as u32, a, b));
        }
    }
    let normal_centre = |t: usize| -> (V3, V3) {
        let p = surface.tri(t);
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(n);
        (
            if l > 0.0 { mul(n, 1.0 / l) } else { [0.0; 3] },
            [
                (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                (p[0][1] + p[1][1] + p[2][1]) / 3.0,
                (p[0][2] + p[1][2] + p[2][2]) / 3.0,
            ],
        )
    };
    let cos_limit = 30f64.to_radians().cos();
    let diag = len(sub(hi, lo));
    let mut thickness: HashMap<[i64; 3], f64> = HashMap::new();
    let mut list: Vec<_> = edges.into_iter().collect();
    list.sort_by_key(|a| a.0);
    let mut out = Vec::new();
    for (_, users) in list {
        if users.len() != 2 {
            continue;
        }
        let (t1, a, b) = users[0];
        let (t2, _, _) = users[1];
        let (f1, f2) = (surface.face_of_tri[t1 as usize], surface.face_of_tri[t2 as usize]);
        if f1 == f2 {
            continue;
        }
        let (n1, c1) = normal_centre(t1 as usize);
        let (n2, c2) = normal_centre(t2 as usize);
        let bc = held.contains(&f1) || held.contains(&f2);
        let kind = if bc { Kind::SupportEdge } else { Kind::InnerEdge };
        let concave = dot(n1, n2) < cos_limit && dot(n1, sub(c2, c1)) > 1e-9 * scale;
        if !(bc || concave) {
            continue;
        }
        let parts = (len(sub(b, a)) / piece).ceil().max(1.0) as usize;
        for i in 0..parts {
            let (s0, s1) = (i as f64 / parts as f64, (i + 1) as f64 / parts as f64);
            let at = |s: f64| {
                [
                    a[0] + (b[0] - a[0]) * s,
                    a[1] + (b[1] - a[1]) * s,
                    a[2] + (b[2] - a[2]) * s,
                ]
            };
            let (p0, p1) = (at(s0), at(s1));
            let mid = [
                (p0[0] + p1[0]) / 2.0,
                (p0[1] + p1[1]) / 2.0,
                (p0[2] + p1[2]) / 2.0,
            ];
            // the thickness is the same over a few elements: one ray for a cell
            let cell = [
                (mid[0] / (3.0 * size)).floor() as i64,
                (mid[1] / (3.0 * size)).floor() as i64,
                (mid[2] / (3.0 * size)).floor() as i64,
            ];
            let thick = *thickness
                .entry(cell)
                .or_insert_with(|| thickness_at(surface, mid, n1, n2, 0.05 * size, diag));
            out.push(Piece {
                a: p0,
                b: p1,
                kind,
                reach: reach_for(size, thick),
                wide: (0.5 * thick).max(reach_for(size, thick)),
            });
        }
    }
    out
}

/// A grid of the pieces for the question "is this point within the reach of a singular curve?" (every piece has its own reach).
pub struct Zone {
    cell: f64,
    grid: HashMap<[i64; 3], Vec<(V3, V3, f64)>>,
}

impl Zone {
    /// The zone of the reach of every piece (`wide`: of its wide reach).
    pub fn new(pieces: &[Piece], wide: bool) -> Zone {
        let reach_of = |p: &Piece| if wide { p.wide } else { p.reach };
        let cell = pieces.iter().map(reach_of).fold(0.0f64, f64::max).max(1e-9);
        let mut grid: HashMap<[i64; 3], Vec<(V3, V3, f64)>> = HashMap::new();
        let cell_of = |p: V3| {
            [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ]
        };
        for pc in pieces {
            let (a, b, reach) = (&pc.a, &pc.b, reach_of(pc));
            let lo = cell_of([
                a[0].min(b[0]) - reach,
                a[1].min(b[1]) - reach,
                a[2].min(b[2]) - reach,
            ]);
            let hi = cell_of([
                a[0].max(b[0]) + reach,
                a[1].max(b[1]) + reach,
                a[2].max(b[2]) + reach,
            ]);
            for k in lo[2]..=hi[2] {
                for j in lo[1]..=hi[1] {
                    for i in lo[0]..=hi[0] {
                        grid.entry([i, j, k]).or_default().push((*a, *b, reach));
                    }
                }
            }
        }
        Zone { cell, grid }
    }

    /// How far `p` is from the nearest singular piece in units of the reach of that piece (below 1: inside the zone; `f64::MAX` when no piece is near).
    pub fn nearness(&self, p: V3) -> f64 {
        let k = [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ];
        let Some(list) = self.grid.get(&k) else {
            return f64::MAX;
        };
        list.iter()
            .map(|(a, b, reach)| {
                let ab = sub(*b, *a);
                let l2 = dot(ab, ab);
                let t = if l2 > 0.0 {
                    (dot(sub(p, *a), ab) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
                len(sub(p, q)) / reach.max(1e-12)
            })
            .fold(f64::MAX, f64::min)
    }

    /// The distance of `p` from the nearest singular piece in units of the reach of that piece, and that reach (`None` when no piece is near).
    pub fn nearest(&self, p: V3) -> Option<(f64, f64)> {
        let k = [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ];
        let list = self.grid.get(&k)?;
        let mut best: Option<(f64, f64)> = None;
        for (a, b, reach) in list {
            let ab = sub(*b, *a);
            let l2 = dot(ab, ab);
            let t = if l2 > 0.0 {
                (dot(sub(p, *a), ab) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
            let n = len(sub(p, q)) / reach.max(1e-12);
            if best.is_none_or(|x| n < x.0) {
                best = Some((n, *reach));
            }
        }
        best
    }

    pub fn contains(&self, p: V3) -> bool {
        let k = [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ];
        let Some(list) = self.grid.get(&k) else {
            return false;
        };
        list.iter().any(|(a, b, reach)| {
            let ab = sub(*b, *a);
            let l2 = dot(ab, ab);
            let t = if l2 > 0.0 {
                (dot(sub(p, *a), ab) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
            len(sub(p, q)) <= *reach
        })
    }
}

/// The thickness of the body at the middle of about `samples` triangles of the surface, not sorted: the index of the triangle and the thickness (see `thickness_samples`).
pub fn thickness_by_triangle(surface: &SurfaceMesh, samples: usize) -> Vec<(usize, f64)> {
    let n = surface.triangles.len();
    if n == 0 {
        return Vec::new();
    }
    let (lo, hi) = surface.bounds();
    let diag = len(sub(hi, lo));
    let step = (n / samples.max(1)).max(1);
    let mut out = Vec::new();
    for t in (0..n).step_by(step) {
        let p = surface.tri(t);
        let nrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(nrm);
        if l <= 0.0 {
            continue;
        }
        let d = mul(nrm, -1.0 / l);
        let c = [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ];
        out.push((t, ray_hit(surface, c, d, 1e-6 * diag).unwrap_or(diag)));
    }
    out
}

/// The thickness of the body at about `samples` places of its surface: the distance from the centre of a triangle to the other side of the body along the inward normal (sorted, smallest first). Places where
/// the ray leaves through a thin neighbour of its own face are not told apart: it is an estimate of how thin the walls are, to see whether the elements can resolve them.
pub fn thickness_samples(surface: &SurfaceMesh, samples: usize) -> Vec<f64> {
    let n = surface.triangles.len();
    if n == 0 {
        return Vec::new();
    }
    let (lo, hi) = surface.bounds();
    let diag = len(sub(hi, lo));
    let step = (n / samples.max(1)).max(1);
    let mut out = Vec::new();
    for t in (0..n).step_by(step) {
        let p = surface.tri(t);
        let nrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(nrm);
        if l <= 0.0 {
            continue;
        }
        let d = mul(nrm, -1.0 / l);
        let c = [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ];
        out.push(ray_hit(surface, c, d, 1e-6 * diag).unwrap_or(diag));
    }
    out.sort_by(|a, b| a.total_cmp(b));
    out
}

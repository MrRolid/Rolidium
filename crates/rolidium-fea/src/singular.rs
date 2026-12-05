// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Where the stress of a calculation is not to be believed: it grows without limit with every refinement along the edge where a support or a load ends (the held movement or the force stops there in one
//! element), and along a sharp inner edge. The curves are found on the surface; the settling check looks at the largest stress away from them (D121).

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

/// The curves of the surface (as pieces not longer than `piece`) along which the stress is singular: the boundary of a face that holds or loads (`bc_faces`) and the sharp inner (concave) edges.
pub fn singular_curves(surface: &SurfaceMesh, bc_faces: &[u32], piece: f64) -> Vec<(V3, V3)> {
    singular_pieces(surface, bc_faces, &[], piece)
        .into_iter()
        .map(|(a, b, _)| (a, b))
        .collect()
}

/// The same with the kind of every piece: the faces that hold, the faces that load.
pub fn singular_pieces(
    surface: &SurfaceMesh,
    held: &[u32],
    loaded: &[u32],
    piece: f64,
) -> Vec<(V3, V3, Kind)> {
    let bc_faces: Vec<u32> = held.iter().chain(loaded.iter()).copied().collect();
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
    let cos_limit = 25f64.to_radians().cos();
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
        let bc = bc_faces.contains(&f1) || bc_faces.contains(&f2);
        let kind = if held.contains(&f1) || held.contains(&f2) {
            Kind::SupportEdge
        } else if loaded.contains(&f1) || loaded.contains(&f2) {
            Kind::LoadEdge
        } else {
            Kind::InnerEdge
        };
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
            out.push((at(s0), at(s1), kind));
        }
    }
    out
}

/// A grid of the pieces for the question "is this point within `reach` of a singular curve?".
pub struct Zone {
    cell: f64,
    reach: f64,
    grid: HashMap<[i64; 3], Vec<(V3, V3)>>,
}

impl Zone {
    pub fn new(pieces: &[(V3, V3)], reach: f64) -> Zone {
        let cell = reach.max(1e-9);
        let mut grid: HashMap<[i64; 3], Vec<(V3, V3)>> = HashMap::new();
        let cell_of = |p: V3| {
            [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ]
        };
        for (a, b) in pieces {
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
                        grid.entry([i, j, k]).or_default().push((*a, *b));
                    }
                }
            }
        }
        Zone { cell, reach, grid }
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
        list.iter().any(|(a, b)| {
            let ab = sub(*b, *a);
            let l2 = dot(ab, ab);
            let t = if l2 > 0.0 {
                (dot(sub(p, *a), ab) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
            len(sub(p, q)) <= self.reach
        })
    }
}

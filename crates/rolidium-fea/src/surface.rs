// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The surface of a body as a soup of triangles (what the kernel gives for display), and the two questions the volume mesher asks of it: the closest point of the surface to a point, and whether
//! a point is inside (a vertical line is cut by the triangles; the points below the first cut are outside, between the first and the second inside, and so on).

use std::collections::HashMap;

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// The closed surface of a body: points, triangles and the number of the face of the body each triangle belongs to.
#[derive(Debug, Clone, Default)]
pub struct SurfaceMesh {
    pub positions: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
    pub face_of_tri: Vec<u32>,
}

impl SurfaceMesh {
    pub fn tri(&self, t: usize) -> [V3; 3] {
        let i = self.triangles[t];
        [
            self.positions[i[0] as usize],
            self.positions[i[1] as usize],
            self.positions[i[2] as usize],
        ]
    }

    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// The faces of the body that have a triangle, in order.
    pub fn face_ids(&self) -> Vec<u32> {
        let mut v = self.face_of_tri.clone();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The enclosed volume (a closed, outward turned surface).
    pub fn volume(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.tri(t);
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }
}

/// The closest point of the triangle `abc` to `p` (the regions of the triangle are told apart by the signs of dot products, the textbook way).
pub fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return add(a, mul(ab, v));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return add(a, mul(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add(b, mul(sub(c, b), w));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    add(a, add(mul(ab, v), mul(ac, w)))
}

/// A grid of cells over the surface, each cell lists the triangles that touch it.
pub struct SurfaceIndex<'a> {
    pub mesh: &'a SurfaceMesh,
    lo: V3,
    cell: f64,
    dims: [usize; 3],
    cells: Vec<Vec<u32>>,
    /// Columns for the question "inside?": a cache of the heights at which a vertical line is cut, per (x, y) of the line.
    columns: std::cell::RefCell<HashMap<(i64, i64), Vec<f64>>>,
    xy: Vec<Vec<u32>>,
    xy_dims: [usize; 2],
}

impl<'a> SurfaceIndex<'a> {
    pub fn new(mesh: &'a SurfaceMesh, cell: f64) -> SurfaceIndex<'a> {
        let (lo, hi) = mesh.bounds();
        let cell = cell
            .max((hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]) / 200.0)
            .max(1e-9);
        let dims = [
            (((hi[0] - lo[0]) / cell).floor() as usize + 1).min(256),
            (((hi[1] - lo[1]) / cell).floor() as usize + 1).min(256),
            (((hi[2] - lo[2]) / cell).floor() as usize + 1).min(256),
        ];
        let mut cells = vec![Vec::new(); dims[0] * dims[1] * dims[2]];
        let mut xy = vec![Vec::new(); dims[0] * dims[1]];
        let at = |v: f64, k: usize| (((v - lo[k]) / cell).floor().max(0.0) as usize).min(dims[k] - 1);
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.tri(t);
            let mut tl = [f64::MAX; 3];
            let mut th = [f64::MIN; 3];
            for p in [a, b, c] {
                for k in 0..3 {
                    tl[k] = tl[k].min(p[k]);
                    th[k] = th[k].max(p[k]);
                }
            }
            let (i0, i1) = (at(tl[0], 0), at(th[0], 0));
            let (j0, j1) = (at(tl[1], 1), at(th[1], 1));
            let (k0, k1) = (at(tl[2], 2), at(th[2], 2));
            for k in k0..=k1 {
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        cells[i + dims[0] * (j + dims[1] * k)].push(t as u32);
                    }
                }
            }
            for j in j0..=j1 {
                for i in i0..=i1 {
                    xy[i + dims[0] * j].push(t as u32);
                }
            }
        }
        SurfaceIndex {
            mesh,
            lo,
            cell,
            dims,
            cells,
            columns: std::cell::RefCell::new(HashMap::new()),
            xy,
            xy_dims: [dims[0], dims[1]],
        }
    }

    /// The closest point of the surface to `p`: the point, the triangle it lies on and the distance.
    pub fn closest(&self, p: V3) -> (V3, u32, f64) {
        self.closest_in(p, None)
    }

    /// The closest point of the faces `faces` of the body (only their triangles count).
    pub fn closest_in_faces(&self, p: V3, faces: &[u32]) -> (V3, u32, f64) {
        self.closest_in(p, Some(faces))
    }

    fn closest_in(&self, p: V3, only: Option<&[u32]>) -> (V3, u32, f64) {
        let cell_of = |v: f64, k: usize| {
            (((v - self.lo[k]) / self.cell).floor().max(0.0) as i64).min(self.dims[k] as i64 - 1)
        };
        let c = [cell_of(p[0], 0), cell_of(p[1], 1), cell_of(p[2], 2)];
        let mut best = (p, u32::MAX, f64::MAX);
        let max_ring = *self.dims.iter().max().unwrap() as i64;
        for ring in 0..=max_ring {
            // the cells of the ring: at the distance `ring` from the cell of the point (in the largest coordinate)
            for k in (c[2] - ring).max(0)..=(c[2] + ring).min(self.dims[2] as i64 - 1) {
                for j in (c[1] - ring).max(0)..=(c[1] + ring).min(self.dims[1] as i64 - 1) {
                    for i in (c[0] - ring).max(0)..=(c[0] + ring).min(self.dims[0] as i64 - 1) {
                        if (i - c[0]).abs().max((j - c[1]).abs()).max((k - c[2]).abs()) != ring {
                            continue;
                        }
                        for &t in
                            &self.cells[i as usize + self.dims[0] * (j as usize + self.dims[1] * k as usize)]
                        {
                            if let Some(f) = only {
                                if !f.contains(&self.mesh.face_of_tri[t as usize]) {
                                    continue;
                                }
                            }
                            let [a, b, cc] = self.mesh.tri(t as usize);
                            let q = closest_on_triangle(p, a, b, cc);
                            let d = len(sub(p, q));
                            if d < best.2 {
                                best = (q, t, d);
                            }
                        }
                    }
                }
            }
            // every cell further out is at least `ring * cell` away
            if best.1 != u32::MAX && best.2 <= ring as f64 * self.cell {
                break;
            }
        }
        best
    }

    /// The first place where the segment from `a` to `b` meets the surface: the part of the way (0 to 1) and the triangle. The triangles of the cells that the box of the segment touches are tried
    /// (the intersection of a segment and a triangle, the textbook way, with a hair of slack at the edges of the triangle so that a segment through a shared edge is not lost).
    pub fn first_crossing(&self, a: V3, b: V3) -> Option<(f64, u32)> {
        let cell_of = |v: f64, k: usize| {
            (((v - self.lo[k]) / self.cell).floor().max(0.0) as i64).min(self.dims[k] as i64 - 1)
        };
        let lo = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
        let hi = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
        let d = sub(b, a);
        let mut best: Option<(f64, u32)> = None;
        let mut tried: Vec<u32> = Vec::new();
        for k in cell_of(lo[2], 2)..=cell_of(hi[2], 2) {
            for j in cell_of(lo[1], 1)..=cell_of(hi[1], 1) {
                for i in cell_of(lo[0], 0)..=cell_of(hi[0], 0) {
                    for &t in
                        &self.cells[i as usize + self.dims[0] * (j as usize + self.dims[1] * k as usize)]
                    {
                        if tried.contains(&t) {
                            continue;
                        }
                        tried.push(t);
                        let [p0, p1, p2] = self.mesh.tri(t as usize);
                        let (e1, e2) = (sub(p1, p0), sub(p2, p0));
                        let pv = cross(d, e2);
                        let det = dot(e1, pv);
                        if det.abs() < 1e-18 {
                            continue;
                        }
                        let inv = 1.0 / det;
                        let tv = sub(a, p0);
                        let u = dot(tv, pv) * inv;
                        const SLACK: f64 = 1e-9;
                        if !(-SLACK..=1.0 + SLACK).contains(&u) {
                            continue;
                        }
                        let q = cross(tv, e1);
                        let v = dot(d, q) * inv;
                        if v < -SLACK || u + v > 1.0 + SLACK {
                            continue;
                        }
                        let s = dot(e2, q) * inv;
                        if (0.0..=1.0).contains(&s) && best.is_none_or(|(bs, _)| s < bs) {
                            best = Some((s, t));
                        }
                    }
                }
            }
        }
        best
    }

    /// The faces of the body that the point lies on (within `tol`): two or more: the point is on an edge or at a corner of the body.
    pub fn faces_at(&self, p: V3, tol: f64) -> Vec<u32> {
        let cell_of = |v: f64, k: usize| {
            (((v - self.lo[k]) / self.cell).floor().max(0.0) as i64).min(self.dims[k] as i64 - 1)
        };
        let c = [cell_of(p[0], 0), cell_of(p[1], 1), cell_of(p[2], 2)];
        let mut faces: Vec<u32> = Vec::new();
        for k in (c[2] - 1).max(0)..=(c[2] + 1).min(self.dims[2] as i64 - 1) {
            for j in (c[1] - 1).max(0)..=(c[1] + 1).min(self.dims[1] as i64 - 1) {
                for i in (c[0] - 1).max(0)..=(c[0] + 1).min(self.dims[0] as i64 - 1) {
                    for &t in
                        &self.cells[i as usize + self.dims[0] * (j as usize + self.dims[1] * k as usize)]
                    {
                        let [a, b, cc] = self.mesh.tri(t as usize);
                        if len(sub(p, closest_on_triangle(p, a, b, cc))) <= tol {
                            let f = self.mesh.face_of_tri[t as usize];
                            if !faces.contains(&f) {
                                faces.push(f);
                            }
                        }
                    }
                }
            }
        }
        faces
    }

    /// The heights at which the vertical line through (x, y) cuts the surface, ascending.
    fn column(&self, x: f64, y: f64) -> Vec<f64> {
        let key = ((x * 1e6).round() as i64, (y * 1e6).round() as i64);
        if let Some(c) = self.columns.borrow().get(&key) {
            return c.clone();
        }
        let ci = (((x - self.lo[0]) / self.cell).floor().max(0.0) as usize).min(self.xy_dims[0] - 1);
        let cj = (((y - self.lo[1]) / self.cell).floor().max(0.0) as usize).min(self.xy_dims[1] - 1);
        let mut zs: Vec<f64> = Vec::new();
        for &t in &self.xy[ci + self.xy_dims[0] * cj] {
            let [a, b, c] = self.mesh.tri(t as usize);
            // the line passes through the triangle seen from above (barycentric coordinates in the plane x, y)
            let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if d.abs() < 1e-18 {
                continue;
            }
            let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / d;
            let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / d;
            if u >= 0.0 && v >= 0.0 && u + v < 1.0 {
                zs.push(a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]));
            }
        }
        zs.sort_by(|p, q| p.total_cmp(q));
        self.columns.borrow_mut().insert(key, zs.clone());
        zs
    }

    /// Is the point inside the body? The line is moved by a hair (a fixed, irrational one) so that it does not run along an edge of the triangles.
    pub fn inside(&self, p: V3) -> bool {
        let scale = self.cell;
        let zs = self.column(p[0] + scale * 1.2345e-6, p[1] + scale * 2.3456e-6);
        let below = zs.partition_point(|z| *z < p[2]);
        below % 2 == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::box_surface;

    #[test]
    fn a_box_knows_what_is_inside_and_the_closest_point() {
        let m = box_surface(2.0, 3.0, 4.0);
        assert!((m.volume() - 24.0).abs() < 1e-12);
        let idx = SurfaceIndex::new(&m, 1.0);
        assert!(idx.inside([1.0, 1.5, 2.0]));
        assert!(!idx.inside([3.0, 1.5, 2.0]));
        assert!(!idx.inside([1.0, 1.5, 5.0]));
        let (q, _, d) = idx.closest([1.0, 1.5, 4.5]);
        assert!((q[2] - 4.0).abs() < 1e-12 && (d - 0.5).abs() < 1e-12);
        let (q, t, d) = idx.closest([-1.0, -1.0, -1.0]);
        assert!(q == [0.0, 0.0, 0.0] && t != u32::MAX && (d - 3f64.sqrt()).abs() < 1e-12);
    }
}

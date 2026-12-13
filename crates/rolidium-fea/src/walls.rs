// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! How many elements lie through the wall of the body, place by place (0.5.0, D163). A wall needs at least two quadratic tetrahedra through its thickness before bending comes
//! out right; with fewer the result is too stiff and the stress is not to be trusted. For every triangle of the surface of the mesh a ray along the inward normal finds the
//! other side of the body (the thickness there), and the size of the element behind the triangle (the mean length of its sides) says how many such elements fit through.
//! The rays are found fast with a grid of boxes that hold the triangles of the surface.

use crate::mesh::TetMesh;
use crate::surface::{cross, dot, len, mul, sub, SurfaceMesh, V3};

/// The walls of a meshed body.
#[derive(Debug, Clone, Default)]
pub struct WallMap {
    /// For every triangle of the surface of the mesh (in the order of `TetMesh::boundary`): the thickness of the body behind it (mm).
    pub thickness: Vec<f32>,
    /// The same, as the number of elements of the size of the element behind the triangle that fit through.
    pub through: Vec<f32>,
    /// The thinnest wall (mm): the thickness below which 2 % of the surface lies (single rays that leave through a neighbouring edge are not the wall).
    pub thinnest: f64,
    /// The number of elements through the wall where that number is smallest (the same 2 % rule).
    pub fewest: f64,
    /// The share of the surface (by area) with fewer than two elements through the wall.
    pub coarse_share: f64,
}

/// A grid of boxes over the triangles of a surface, for rays.
struct Grid<'a> {
    surface: &'a SurfaceMesh,
    lo: V3,
    cell: f64,
    dims: [usize; 3],
    /// The triangles that touch each box.
    boxes: Vec<Vec<u32>>,
}

impl<'a> Grid<'a> {
    fn new(surface: &'a SurfaceMesh) -> Grid<'a> {
        let (lo, hi) = surface.bounds();
        let size = sub(hi, lo);
        let n = surface.triangles.len().max(1) as f64;
        // about two triangles to a box
        let volume = (size[0].max(1e-9) * size[1].max(1e-9) * size[2].max(1e-9)).max(1e-27);
        let cell = (volume / (n / 2.0)).cbrt().max(len(size) * 1e-3).max(1e-9);
        let dims = [0, 1, 2].map(|k| ((size[k] / cell).ceil() as usize).clamp(1, 256));
        let mut boxes = vec![Vec::new(); dims[0] * dims[1] * dims[2]];
        for t in 0..surface.triangles.len() {
            let p = surface.tri(t);
            let mut a = [usize::MAX; 3];
            let mut b = [0usize; 3];
            for k in 0..3 {
                let (mn, mx) = (
                    p[0][k].min(p[1][k]).min(p[2][k]),
                    p[0][k].max(p[1][k]).max(p[2][k]),
                );
                a[k] = (((mn - lo[k]) / cell).floor().max(0.0) as usize).min(dims[k] - 1);
                b[k] = (((mx - lo[k]) / cell).floor().max(0.0) as usize).min(dims[k] - 1);
            }
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        boxes[(x * dims[1] + y) * dims[2] + z].push(t as u32);
                    }
                }
            }
        }
        Grid {
            surface,
            lo,
            cell,
            dims,
            boxes,
        }
    }

    /// Where the ray from `o` along the unit direction `d` first meets the surface, further than `eps` (the distance).
    fn hit(&self, o: V3, d: V3, eps: f64) -> Option<f64> {
        // the box of the start and the steps of the walk through the boxes (the grid walk of the textbooks on ray tracing)
        let mut ix = [0isize; 3];
        let mut step = [0isize; 3];
        let mut next = [f64::INFINITY; 3];
        let mut delta = [f64::INFINITY; 3];
        for k in 0..3 {
            let rel = (o[k] - self.lo[k]) / self.cell;
            ix[k] = (rel.floor() as isize).clamp(0, self.dims[k] as isize - 1);
            if d[k] > 1e-15 {
                step[k] = 1;
                next[k] = ((ix[k] + 1) as f64 - rel) * self.cell / d[k];
                delta[k] = self.cell / d[k];
            } else if d[k] < -1e-15 {
                step[k] = -1;
                next[k] = (rel - ix[k] as f64) * self.cell / -d[k];
                delta[k] = self.cell / -d[k];
            }
        }
        let mut walked = 0.0f64;
        loop {
            let b =
                &self.boxes[(ix[0] as usize * self.dims[1] + ix[1] as usize) * self.dims[2] + ix[2] as usize];
            // the box ends at the nearest of the three next walls
            let k = (0..3).min_by(|a, b| next[*a].total_cmp(&next[*b])).unwrap();
            let end = next[k];
            let mut best: Option<f64> = None;
            for t in b {
                let p = self.surface.tri(*t as usize);
                // only where the ray LEAVES the body (the normals of the surface point outwards): the flat triangle of the mesh lies a hair outside a hollow round face,
                // and a ray that starts there first enters the body through the very face it belongs to
                if dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), d) <= 0.0 {
                    continue;
                }
                if let Some(tt) = ray_triangle(p, o, d) {
                    if tt > eps && best.is_none_or(|x| tt < x) {
                        best = Some(tt);
                    }
                }
            }
            // a hit counts when it lies in this box (a triangle that reaches into the box may be met behind it)
            if let Some(tt) = best {
                if tt <= end + 1e-9 * self.cell || !end.is_finite() {
                    return Some(tt);
                }
            }
            if !end.is_finite() {
                return best;
            }
            walked = walked.max(end);
            ix[k] += step[k];
            if ix[k] < 0 || ix[k] >= self.dims[k] as isize {
                return best.filter(|tt| *tt >= walked - 1e-9);
            }
            next[k] += delta[k];
        }
    }
}

/// The distance along the ray to the triangle (the test of Moller and Trumbore).
fn ray_triangle(p: [V3; 3], o: V3, d: V3) -> Option<f64> {
    let e1 = sub(p[1], p[0]);
    let e2 = sub(p[2], p[0]);
    let h = cross(d, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-14 {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(o, p[0]);
    let u = f * dot(s, h);
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(d, q);
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    Some(f * dot(e2, q))
}

/// The value below which the share `part` of the weights lies.
fn weighted_low(values: &[f32], weights: &[f64], part: f64) -> f64 {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
    let total: f64 = weights.iter().sum();
    let mut run = 0.0;
    for i in order {
        run += weights[i];
        if run >= part * total {
            return f64::from(values[i]);
        }
    }
    values.last().map_or(0.0, |v| f64::from(*v))
}

/// The walls of the body `surface` under the mesh `mesh`.
pub fn wall_map(surface: &SurfaceMesh, mesh: &TetMesh) -> WallMap {
    if surface.triangles.is_empty() || mesh.boundary.is_empty() {
        return WallMap::default();
    }
    let grid = Grid::new(surface);
    let (lo, hi) = surface.bounds();
    let diag = len(sub(hi, lo));
    let n = mesh.boundary.len();
    let mut thickness = Vec::with_capacity(n);
    let mut through = Vec::with_capacity(n);
    let mut areas = Vec::with_capacity(n);
    for b in &mesh.boundary {
        let p = [0, 1, 2].map(|k| mesh.nodes[b.nodes[k] as usize]);
        let nrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(nrm);
        let size = (len(sub(p[1], p[0])) + len(sub(p[2], p[1])) + len(sub(p[0], p[2]))) / 3.0;
        areas.push(0.5 * l);
        if l <= 0.0 || size <= 0.0 {
            thickness.push(diag as f32);
            through.push(f32::MAX);
            continue;
        }
        // into the body, from a little inside the triangle (the triangle of the mesh lies on the surface of the body, within the accuracy of the mesh)
        let d = mul(nrm, -1.0 / l);
        let c = [0, 1, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
        let start = [0, 1, 2].map(|k| c[k] + d[k] * 0.02 * size);
        let t = grid.hit(start, d, 1e-9 * diag).map_or(diag, |t| t + 0.02 * size);
        thickness.push(t as f32);
        through.push((t / size) as f32);
    }
    // the thinnest wall is measured on the surface of the body, not on the boundary of the mesh (D179): the same body gives the same number whatever mesh the calculation made
    // (the meshes of the check differ with the material when the error of the stress does; 1.42 and 1.21 mm were told for one body in steel and in a plastic)
    let thinnest = {
        let m = surface.triangles.len();
        let mut th = Vec::with_capacity(m);
        let mut ar = Vec::with_capacity(m);
        for t in 0..m {
            let p = surface.tri(t);
            let nrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let l = len(nrm);
            let size = (len(sub(p[1], p[0])) + len(sub(p[2], p[1])) + len(sub(p[0], p[2]))) / 3.0;
            if l <= 0.0 || size <= 0.0 {
                continue;
            }
            let d = mul(nrm, -1.0 / l);
            let c = [0, 1, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
            let start = [0, 1, 2].map(|k| c[k] + d[k] * 1e-6 * diag);
            let t = grid.hit(start, d, 1e-9 * diag).map_or(diag, |t| t + 1e-6 * diag);
            th.push(t as f32);
            ar.push(0.5 * l);
        }
        weighted_low(&th, &ar, 0.02)
    };
    let fewest = weighted_low(&through, &areas, 0.02);
    let total: f64 = areas.iter().sum();
    let coarse: f64 = areas
        .iter()
        .zip(&through)
        .filter(|(_, t)| **t < 2.0)
        .map(|(a, _)| *a)
        .sum();
    WallMap {
        thickness,
        through,
        thinnest,
        fewest,
        coarse_share: if total > 0.0 { coarse / total } else { 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as a surface of twelve triangles.
    fn box_surface(sx: f64, sy: f64, sz: f64) -> SurfaceMesh {
        let p = |x: f64, y: f64, z: f64| [x * sx, y * sy, z * sz];
        let positions = vec![
            p(0., 0., 0.),
            p(1., 0., 0.),
            p(1., 1., 0.),
            p(0., 1., 0.),
            p(0., 0., 1.),
            p(1., 0., 1.),
            p(1., 1., 1.),
            p(0., 1., 1.),
        ];
        // outward normals
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [1, 2, 6],
            [1, 6, 5],
            [3, 0, 4],
            [3, 4, 7],
        ];
        SurfaceMesh {
            face_of_tri: vec![0; triangles.len()],
            positions,
            triangles,
        }
    }

    #[test]
    fn a_ray_through_a_plate_finds_its_thickness_with_the_grid_as_without_it() {
        let s = box_surface(100.0, 60.0, 3.0);
        let g = Grid::new(&s);
        // from the bottom upwards, from the top downwards, from a side across
        assert!((g.hit([40.0, 20.0, 0.01], [0.0, 0.0, 1.0], 1e-9).unwrap() - 2.99).abs() < 1e-9);
        assert!((g.hit([77.0, 51.0, 2.9], [0.0, 0.0, -1.0], 1e-9).unwrap() - 2.9).abs() < 1e-9);
        assert!((g.hit([0.5, 30.0, 1.5], [1.0, 0.0, 0.0], 1e-9).unwrap() - 99.5).abs() < 1e-9);
        // slanted: to the top face
        let d = mul([1.0, 0.0, 1.0], 1.0 / 2f64.sqrt());
        assert!((g.hit([10.0, 30.0, 1.0], d, 1e-9).unwrap() - 2.0 * 2f64.sqrt()).abs() < 1e-9);
        // a ray that leaves the body's box meets nothing
        assert!(g.hit([50.0, 30.0, 5.0], [0.0, 0.0, 1.0], 1e-9).is_none());
        // a ray that starts a hair outside the body goes through the face it enters by and finds the far side
        assert!((g.hit([40.0, 20.0, -0.01], [0.0, 0.0, 1.0], 1e-9).unwrap() - 3.01).abs() < 1e-9);
    }

    #[test]
    fn the_low_value_by_weight() {
        let v = [5.0f32, 1.0, 3.0, 9.0];
        let w = [1.0, 1.0, 1.0, 1.0];
        assert_eq!(weighted_low(&v, &w, 0.02), 1.0);
        assert_eq!(weighted_low(&v, &w, 0.5), 3.0);
        // a value with a tiny weight is passed over
        assert_eq!(weighted_low(&v, &[1.0, 0.001, 1.0, 1.0], 0.02), 3.0);
    }
}

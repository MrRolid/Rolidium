// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The lattice mesh (the fallback of the mesh by Netgen, `netgen_mesh.rs`) and the ten-node elements. The volume mesh of tetrahedra with a node in the middle of every edge (ten nodes, quadratic), made from the surface of a body.
//!
//! The way (D96): a regular lattice of cubes cut into six tetrahedra each, all with the same diagonal so that the neighbours fit (the subdivision of a cube into six
//! tetrahedra along a diagonal that every textbook of the finite element method shows); the tetrahedra whose centre lies inside the body are kept; the points on the boundary of
//! what was kept are moved to the closest point of the surface of the body; a tetrahedron that the move flattened or turned inside out is dropped, and the new boundary is moved
//! the same way; the nodes in the middle of the edges of the boundary are moved to the surface too, where the element stays valid. On the sides of the box round the body the lattice
//! lies on the surface exactly, so a block is meshed without any distortion; a round surface is approached with the elements of the size asked for, and a feature that is smaller than
//! an element is lost (the mesh is asked for a size, and the number of elements through the thinnest wall is told).

use crate::surface::{add, closest_on_triangle, cross, dot, len, mul, sub, SurfaceIndex, SurfaceMesh, V3};
use std::collections::HashMap;

#[derive(Debug, thiserror::Error)]
pub enum FeaError {
    #[error("{0}")]
    Invalid(String),
    #[error("Cancelled")]
    Cancelled,
}

/// A triangle of the boundary of the mesh: six nodes (three corners, then the nodes in the middle of the edges 0-1, 1-2 and 2-0), turned outwards, and the face of the body it lies on.
#[derive(Debug, Clone, Copy)]
pub struct BoundaryTri {
    pub nodes: [u32; 6],
    pub face: u32,
}

#[derive(Debug, Clone, Default)]
pub struct TetMesh {
    /// Corner nodes first (`corners` of them), then the nodes in the middle of the edges.
    pub nodes: Vec<V3>,
    pub corners: usize,
    /// Four corners and then the nodes in the middle of the edges 0-1, 1-2, 0-2, 0-3, 1-3, 2-3.
    pub tets: Vec<[u32; 10]>,
    pub boundary: Vec<BoundaryTri>,
    /// What was dropped or left as it was, to be told to the person.
    pub notes: Vec<String>,
    /// How good the elements are (filled by the mesher that measures it).
    pub quality: Option<MeshQuality>,
}

/// The measures of the quality of a mesh of linear tetrahedra (the corners of the elements).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeshQuality {
    /// The smallest and the largest angle between two faces of an element (degrees).
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// The largest ratio of the longest edge to the diameter of the inscribed sphere over the elements divided by the ratio of the regular tetrahedron (1 is the best).
    pub worst_aspect: f64,
    /// The volume of the elements over the volume that the surface encloses (1 is the best: no element was lost at the boundary).
    pub volume_ratio: f64,
    /// The largest distance of a node of the boundary from the surface.
    pub boundary_gap: f64,
}

/// The four faces of a tetrahedron with a positive volume, turned outwards (the face opposite to corner 0, 1, 2, 3).
pub const TET_FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
/// The corners of the six edges, in the order of the nodes 4 to 9.
pub const TET_EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

pub fn tet_volume(p: &[V3; 4]) -> f64 {
    dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), sub(p[3], p[0])) / 6.0
}

/// The six paths along the edges of a cube from (0,0,0) to (1,1,1): the tetrahedra of the cube.
const PATHS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

/// Meshes the body with elements of about `size` (the edge of a lattice cube; the lattice is fitted to the box round the body).
pub fn mesh_body(surface: &SurfaceMesh, size: f64, stop: &dyn Fn() -> bool) -> Result<TetMesh, FeaError> {
    if surface.triangles.is_empty() {
        return Err(FeaError::Invalid("The body has no surface".into()));
    }
    if !(size.is_finite() && size > 0.0) {
        return Err(FeaError::Invalid(
            "The size of the elements must be a positive number".into(),
        ));
    }
    let (lo, hi) = surface.bounds();
    let mut n = [1usize; 3];
    for k in 0..3 {
        n[k] = (((hi[k] - lo[k]) / size).round() as usize).max(1);
    }
    let total = (n[0] as u64) * (n[1] as u64) * (n[2] as u64) * 6;
    if total > 4_000_000 {
        return Err(FeaError::Invalid(format!(
            "The elements of {} mm would be {total} before the empty ones are left out: ask for bigger elements",
            crate::mm(size)
        )));
    }
    let hs = [
        (hi[0] - lo[0]) / n[0] as f64,
        (hi[1] - lo[1]) / n[1] as f64,
        (hi[2] - lo[2]) / n[2] as f64,
    ];
    let ideal = hs[0] * hs[1] * hs[2] / 6.0;
    let index = SurfaceIndex::new(surface, size);
    let vid = |i: usize, j: usize, k: usize| i + (n[0] + 1) * (j + (n[1] + 1) * k);
    let pos_of = |i: usize, j: usize, k: usize| {
        [
            lo[0] + hs[0] * i as f64,
            lo[1] + hs[1] * j as f64,
            lo[2] + hs[2] * k as f64,
        ]
    };
    // the lattice tetrahedra whose centre is inside
    let mut kept: Vec<[u32; 4]> = Vec::new();
    for k in 0..n[2] {
        if stop() {
            return Err(FeaError::Cancelled);
        }
        for j in 0..n[1] {
            for i in 0..n[0] {
                for path in PATHS {
                    let mut c = [i, j, k];
                    let mut ids = [vid(i, j, k)];
                    let mut ps = [pos_of(i, j, k); 4];
                    let mut v = [0u32; 4];
                    v[0] = ids[0] as u32;
                    for (s, ax) in path.iter().enumerate() {
                        c[*ax] += 1;
                        ids[0] = vid(c[0], c[1], c[2]);
                        v[s + 1] = ids[0] as u32;
                        ps[s + 1] = pos_of(c[0], c[1], c[2]);
                    }
                    let centre = mul(add(add(ps[0], ps[1]), add(ps[2], ps[3])), 0.25);
                    if !index.inside(centre) {
                        continue;
                    }
                    if tet_volume(&ps) < 0.0 {
                        v.swap(1, 2);
                    }
                    kept.push(v);
                }
            }
        }
    }
    if kept.is_empty() {
        return Err(FeaError::Invalid(format!(
            "No element of {} mm fits in the body: ask for smaller elements",
            crate::mm(size)
        )));
    }
    // the lattice points that are used, in order
    let mut renumber: HashMap<u32, u32> = HashMap::new();
    let mut nodes: Vec<V3> = Vec::new();
    let lattice_pos = |id: u32| {
        let id = id as usize;
        let i = id % (n[0] + 1);
        let j = (id / (n[0] + 1)) % (n[1] + 1);
        let k = id / ((n[0] + 1) * (n[1] + 1));
        pos_of(i, j, k)
    };
    let mut tets: Vec<[u32; 4]> = kept
        .iter()
        .map(|t| {
            let mut o = [0u32; 4];
            for (s, id) in t.iter().enumerate() {
                o[s] = *renumber.entry(*id).or_insert_with(|| {
                    nodes.push(lattice_pos(*id));
                    (nodes.len() - 1) as u32
                });
            }
            o
        })
        .collect();
    drop(kept);
    // the boundary is moved to the surface; what that turned inside out or flat is dropped, and the boundary that this leaves is moved again.
    // Every triangle of the boundary belongs to the face of the body that is closest to its centre; a node moves to the closest point of the face of its triangles, and a node
    // between triangles of two faces (or more) to the place where the faces meet (an edge of the body), when that is not too far: this keeps the sides of a symmetric part flat
    // and the edge of a hole round.
    let mut snapped = vec![false; nodes.len()];
    let mut node_faces: Vec<Vec<u32>> = vec![Vec::new(); nodes.len()];
    let mut dropped = 0usize;
    for round in 0..6 {
        if stop() {
            return Err(FeaError::Cancelled);
        }
        let bfs = boundary_faces(&tets);
        let mut faces_of: HashMap<u32, Vec<u32>> = HashMap::new();
        for (f, _) in &bfs {
            let c = mul(
                add(
                    add(nodes[f[0] as usize], nodes[f[1] as usize]),
                    nodes[f[2] as usize],
                ),
                1.0 / 3.0,
            );
            let (_, t, _) = index.closest(c);
            let face = surface.face_of_tri[t as usize];
            for v in f {
                let e = faces_of.entry(*v).or_default();
                if !e.contains(&face) {
                    e.push(face);
                }
            }
        }
        let mut todo: Vec<(u32, Vec<u32>)> = faces_of
            .into_iter()
            .filter(|(v, _)| !snapped[*v as usize])
            .collect();
        todo.sort_unstable();
        for (v, faces) in todo {
            snapped[v as usize] = true;
            let p = nodes[v as usize];
            let (q, fs) = snap(&index, p, &faces, size);
            nodes[v as usize] = q;
            node_faces[v as usize] = fs;
        }
        let before = tets.len();
        tets.retain(|t| {
            let p = [
                nodes[t[0] as usize],
                nodes[t[1] as usize],
                nodes[t[2] as usize],
                nodes[t[3] as usize],
            ];
            tet_volume(&p) > 0.02 * ideal
        });
        let removed = before - tets.len();
        dropped += removed;
        if removed == 0 || round == 5 {
            break;
        }
    }
    if tets.is_empty() {
        return Err(FeaError::Invalid(format!(
            "No element of {} mm is left in the body: ask for smaller elements",
            crate::mm(size)
        )));
    }
    // the nodes that are still used
    let mut used = vec![u32::MAX; nodes.len()];
    let mut compact: Vec<V3> = Vec::new();
    let mut compact_faces: Vec<Vec<u32>> = Vec::new();
    for t in &mut tets {
        for v in t.iter_mut() {
            if used[*v as usize] == u32::MAX {
                used[*v as usize] = compact.len() as u32;
                compact.push(nodes[*v as usize]);
                compact_faces.push(std::mem::take(&mut node_faces[*v as usize]));
            }
            *v = used[*v as usize];
        }
    }
    let mut nodes = compact;
    smooth(&mut nodes, &tets, &index, &compact_faces, size, stop)?;
    Ok(quadratic(surface, &index, nodes, tets, dropped))
}

/// The ten-node elements from linear ones: the nodes in the middle of the edges (those of the boundary go to the surface where that keeps the element valid), the boundary with its faces.
pub(crate) fn quadratic(
    surface: &SurfaceMesh,
    index: &SurfaceIndex,
    nodes: Vec<V3>,
    tets: Vec<[u32; 4]>,
    dropped: usize,
) -> TetMesh {
    let corners = nodes.len();
    // the nodes in the middle of the edges
    let bfaces = boundary_faces(&tets);
    let mut boundary_edges: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    for (f, _) in &bfaces {
        for e in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
            boundary_edges.insert((e.0.min(e.1), e.0.max(e.1)));
        }
    }
    let mut all = nodes.clone();
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut tets10: Vec<[u32; 10]> = Vec::with_capacity(tets.len());
    let mut curved: Vec<(u32, V3, V3)> = Vec::new(); // (node, straight, moved)
    for t in &tets {
        let mut o = [0u32; 10];
        o[..4].copy_from_slice(t);
        for (s, e) in TET_EDGES.iter().enumerate() {
            let (a, b) = (t[e[0]], t[e[1]]);
            let key = (a.min(b), a.max(b));
            let id = *mid.entry(key).or_insert_with(|| {
                let straight = mul(add(nodes[a as usize], nodes[b as usize]), 0.5);
                let mut p = straight;
                if boundary_edges.contains(&key) {
                    let q = index.closest(straight).0;
                    if len(sub(q, straight)) < 0.5 * len(sub(nodes[a as usize], nodes[b as usize])) {
                        p = q;
                    }
                }
                all.push(p);
                if p != straight {
                    curved.push(((all.len() - 1) as u32, straight, p));
                }
                (all.len() - 1) as u32
            });
            o[4 + s] = id;
        }
        tets10.push(o);
    }
    // an element whose curved edges turn it inside out has them straight again
    let mut straightened = 0usize;
    let curved_of: HashMap<u32, V3> = curved.iter().map(|(n, s, _)| (*n, *s)).collect();
    for _pass in 0..2 {
        for t in &tets10 {
            if !jacobian_positive(&all, t) {
                for s in 4..10 {
                    if let Some(st) = curved_of.get(&t[s]) {
                        all[t[s] as usize] = *st;
                        straightened += 1;
                    }
                }
            }
        }
    }
    // the boundary with its faces
    let mut boundary = Vec::with_capacity(bfaces.len());
    for (f, _) in &bfaces {
        let m = |a: u32, b: u32| mid[&(a.min(b), a.max(b))];
        let c = mul(
            add(add(all[f[0] as usize], all[f[1] as usize]), all[f[2] as usize]),
            1.0 / 3.0,
        );
        let (_, t, _) = index.closest(c);
        boundary.push(BoundaryTri {
            nodes: [f[0], f[1], f[2], m(f[0], f[1]), m(f[1], f[2]), m(f[2], f[0])],
            face: surface.face_of_tri[t as usize],
        });
    }
    let mut notes = Vec::new();
    if dropped > 0 {
        notes.push(format!("{dropped} elements on the boundary were left out because they would have been flat or turned inside out"));
    }
    if straightened > 0 {
        notes.push(format!(
            "{straightened} nodes on curved edges were put back on the straight edge"
        ));
    }
    // a corner that only the elements that were left out used has no element: its row of the matrix would be empty and the system singular (the body "moves as a whole"), so it goes
    let mut used = vec![false; all.len()];
    for t in &tets10 {
        for &v in t {
            used[v as usize] = true;
        }
    }
    let unused = used.iter().filter(|u| !**u).count();
    let (all, corners, tets10, boundary) = if unused == 0 {
        (all, corners, tets10, boundary)
    } else {
        let mut new_index = vec![u32::MAX; all.len()];
        let mut kept = Vec::with_capacity(all.len() - unused);
        let mut new_corners = 0usize;
        for (i, p) in all.iter().enumerate() {
            if used[i] {
                new_index[i] = kept.len() as u32;
                kept.push(*p);
                if i < corners {
                    new_corners += 1;
                }
            }
        }
        let tets10: Vec<[u32; 10]> = tets10
            .into_iter()
            .map(|t| t.map(|v| new_index[v as usize]))
            .collect();
        let boundary: Vec<BoundaryTri> = boundary
            .into_iter()
            .map(|b| BoundaryTri {
                nodes: b.nodes.map(|v| new_index[v as usize]),
                face: b.face,
            })
            .collect();
        (kept, new_corners, tets10, boundary)
    };
    TetMesh {
        nodes: all,
        corners,
        tets: tets10,
        boundary,
        notes,
        quality: None,
    }
}

/// Where a node of the boundary goes: the closest point of its face; between several faces the place where they meet, when that is within three quarters of an element from it (else the
/// closest point of the closest of the faces). Returns the place and the faces the node belongs to (several: it is on an edge of the body).
fn snap(index: &SurfaceIndex, p: V3, faces: &[u32], size: f64) -> (V3, Vec<u32>) {
    if faces.len() == 1 {
        return (index.closest_in_faces(p, faces).0, faces.to_vec());
    }
    let mut q = p;
    for _ in 0..8 {
        for f in faces {
            q = index.closest_in_faces(q, &[*f]).0;
        }
    }
    // the place must lie on all the faces now
    let on_all = faces
        .iter()
        .all(|f| index.closest_in_faces(q, &[*f]).2 < 1e-3 * size);
    if on_all && len(sub(q, p)) <= 0.75 * size {
        return (q, faces.to_vec());
    }
    let mut best = (p, f64::MAX, faces[0]);
    for f in faces {
        let (c, _, d) = index.closest_in_faces(p, &[*f]);
        if d < best.1 {
            best = (c, d, *f);
        }
    }
    (best.0, vec![best.2])
}

/// Makes the elements rounder: every node moves towards the middle of its neighbours; a node of the boundary moves along the surface (it goes back to the surface after the move) and
/// stays where it is on an edge or at a corner of the body (on two faces at once), and a move that would flatten or turn over a tetrahedron is not made.
fn smooth(
    nodes: &mut [V3],
    tets: &[[u32; 4]],
    index: &SurfaceIndex,
    node_faces: &[Vec<u32>],
    size: f64,
    stop: &dyn Fn() -> bool,
) -> Result<(), FeaError> {
    let n = nodes.len();
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (ti, t) in tets.iter().enumerate() {
        for a in 0..4 {
            around[t[a] as usize].push(ti as u32);
            for b in 0..4 {
                if a != b {
                    neighbours[t[a] as usize].push(t[b]);
                }
            }
        }
    }
    for v in &mut neighbours {
        v.sort_unstable();
        v.dedup();
    }
    let mut boundary = vec![false; n];
    for (f, _) in boundary_faces(tets) {
        for v in f {
            boundary[v as usize] = true;
        }
    }
    // nodes on an edge or at a corner of the body stay
    let locked: Vec<bool> = (0..n).map(|i| boundary[i] && node_faces[i].len() != 1).collect();
    let quality = |nodes: &[V3], ts: &[u32]| -> f64 {
        ts.iter()
            .map(|t| {
                let tt = tets[*t as usize];
                tet_volume(&[
                    nodes[tt[0] as usize],
                    nodes[tt[1] as usize],
                    nodes[tt[2] as usize],
                    nodes[tt[3] as usize],
                ])
            })
            .fold(f64::MAX, f64::min)
    };
    for _ in 0..4 {
        if stop() {
            return Err(FeaError::Cancelled);
        }
        for i in 0..n {
            if locked[i] || neighbours[i].is_empty() {
                continue;
            }
            let mut c = [0.0; 3];
            let mut k = 0.0;
            for &j in &neighbours[i] {
                if !boundary[i] || boundary[j as usize] {
                    c = add(c, nodes[j as usize]);
                    k += 1.0;
                }
            }
            if k == 0.0 {
                continue;
            }
            let mut target = mul(c, 1.0 / k);
            if boundary[i] {
                target = index.closest_in_faces(target, &node_faces[i]).0;
            }
            let old = nodes[i];
            let before = quality(nodes, &around[i]);
            nodes[i] = target;
            let after = quality(nodes, &around[i]);
            if after <= 0.0 || (after < 0.5 * before && after < 1e-3 * size.powi(3)) {
                nodes[i] = old;
            }
        }
    }
    Ok(())
}

/// The faces of the tetrahedra that only one tetrahedron has, turned outwards, and the tetrahedron.
pub(crate) fn boundary_faces(tets: &[[u32; 4]]) -> Vec<([u32; 3], usize)> {
    let mut seen: HashMap<[u32; 3], (u32, [u32; 3], usize)> = HashMap::with_capacity(tets.len() * 2);
    for (ti, t) in tets.iter().enumerate() {
        for f in TET_FACES {
            let face = [t[f[0]], t[f[1]], t[f[2]]];
            let mut key = face;
            key.sort_unstable();
            let e = seen.entry(key).or_insert((0, face, ti));
            e.0 += 1;
        }
    }
    let mut out: Vec<([u32; 3], usize)> = seen
        .into_values()
        .filter(|e| e.0 == 1)
        .map(|e| (e.1, e.2))
        .collect();
    out.sort_unstable();
    out
}

/// The shape functions of the ten-node tetrahedron and their derivatives with respect to the natural coordinates (L1, L2, L3) at the point with the barycentric coordinates `l`.
pub fn shape_derivatives(l: [f64; 4]) -> [[f64; 3]; 10] {
    // derivatives of the shape functions with respect to the four barycentric coordinates
    let mut dl = [[0.0f64; 4]; 10];
    for i in 0..4 {
        dl[i][i] = 4.0 * l[i] - 1.0;
    }
    for (s, e) in TET_EDGES.iter().enumerate() {
        dl[4 + s][e[0]] = 4.0 * l[e[1]];
        dl[4 + s][e[1]] = 4.0 * l[e[0]];
    }
    let mut d = [[0.0f64; 3]; 10];
    for n in 0..10 {
        for m in 0..3 {
            d[n][m] = dl[n][m + 1] - dl[n][0];
        }
    }
    d
}

/// The Jacobian of the map from the natural coordinates to the place at the point `l` (3 x 3, row m is the derivative of the place with respect to the coordinate m) and its determinant.
pub fn jacobian(all: &[V3], t: &[u32; 10], l: [f64; 4]) -> ([[f64; 3]; 3], f64, [[f64; 3]; 10]) {
    let d = shape_derivatives(l);
    let mut j = [[0.0f64; 3]; 3];
    for n in 0..10 {
        let x = all[t[n] as usize];
        for m in 0..3 {
            for c in 0..3 {
                j[m][c] += d[n][m] * x[c];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1])
        - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0])
        + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    (j, det, d)
}

/// The points where the element is checked and integrated: the four points of the rule of degree two, and the ten nodes.
pub const GAUSS_A: f64 = 0.138_196_601_125_010_5;
pub const GAUSS_B: f64 = 0.585_410_196_624_968_5;

fn jacobian_positive(all: &[V3], t: &[u32; 10]) -> bool {
    let mut points: Vec<[f64; 4]> = Vec::new();
    for i in 0..4 {
        let mut l = [GAUSS_A; 4];
        l[i] = GAUSS_B;
        points.push(l);
    }
    for i in 0..4 {
        let mut l = [0.0; 4];
        l[i] = 1.0;
        points.push(l);
    }
    points.iter().all(|l| jacobian(all, t, *l).1 > 1e-12)
}

/// The closest point of the surface to a point, with the number of the triangle (for a test).
pub fn closest_point(surface: &SurfaceMesh, p: V3) -> V3 {
    let mut best = (p, f64::MAX);
    for t in 0..surface.triangles.len() {
        let [a, b, c] = surface.tri(t);
        let q = closest_on_triangle(p, a, b, c);
        let d = len(sub(p, q));
        if d < best.1 {
            best = (q, d);
        }
    }
    best.0
}

/// The parts of a mesh that hold together: elements that share a face (three corners) belong to the same part. Elements that touch only at an edge or a corner
/// turn round it freely and are parts of their own: the system of such a mesh cannot be solved when a part is not held (D179).
/// The answer is the part of every element (numbered from 0, the largest part first) and the number of the elements in every part.
pub fn parts(mesh: &TetMesh) -> (Vec<u32>, Vec<usize>) {
    let n = mesh.tets.len();
    let mut up: Vec<u32> = (0..n as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            let next = up[up[i as usize] as usize];
            up[i as usize] = next;
            i = next;
        }
        i
    }
    let mut faces: HashMap<[u32; 3], u32> = HashMap::with_capacity(n * 2);
    for (e, t) in mesh.tets.iter().enumerate() {
        for f in TET_FACES {
            let mut k = [t[f[0]], t[f[1]], t[f[2]]];
            k.sort_unstable();
            match faces.remove(&k) {
                Some(other) => {
                    let (a, b) = (root(&mut up, e as u32), root(&mut up, other));
                    if a != b {
                        up[a as usize] = b;
                    }
                }
                None => {
                    faces.insert(k, e as u32);
                }
            }
        }
    }
    let mut label: HashMap<u32, u32> = HashMap::new();
    let mut part = vec![0u32; n];
    let mut count: Vec<usize> = Vec::new();
    for e in 0..n {
        let r = root(&mut up, e as u32);
        let next = label.len() as u32;
        let l = *label.entry(r).or_insert(next);
        if l as usize == count.len() {
            count.push(0);
        }
        part[e] = l;
        count[l as usize] += 1;
    }
    // the largest part first
    let mut order: Vec<usize> = (0..count.len()).collect();
    order.sort_by_key(|&p| std::cmp::Reverse(count[p]));
    let mut new_of = vec![0u32; count.len()];
    for (new, &old) in order.iter().enumerate() {
        new_of[old] = new as u32;
    }
    for p in &mut part {
        *p = new_of[*p as usize];
    }
    let count = order.iter().map(|&o| count[o]).collect();
    (part, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::box_surface;

    #[test]
    fn a_box_is_meshed_without_distortion_and_the_volume_is_right() {
        let s = box_surface(20.0, 10.0, 10.0);
        let m = mesh_body(&s, 5.0, &|| false).unwrap();
        let mut vol = 0.0;
        for t in &m.tets {
            let p = [
                m.nodes[t[0] as usize],
                m.nodes[t[1] as usize],
                m.nodes[t[2] as usize],
                m.nodes[t[3] as usize],
            ];
            let v = tet_volume(&p);
            assert!(v > 0.0);
            vol += v;
        }
        assert!((vol - 2000.0).abs() < 1e-9, "{vol}");
        assert_eq!(m.tets.len(), 4 * 2 * 2 * 6);
        // the boundary: 6 faces, each of 2 x (cells on the face)
        let area: f64 = m
            .boundary
            .iter()
            .map(|b| {
                let (a, bb, c) = (
                    m.nodes[b.nodes[0] as usize],
                    m.nodes[b.nodes[1] as usize],
                    m.nodes[b.nodes[2] as usize],
                );
                len(cross(sub(bb, a), sub(c, a))) / 2.0
            })
            .sum();
        assert!((area - (2.0 * (200.0 + 200.0 + 100.0))).abs() < 1e-9, "{area}");
    }

    #[test]
    fn the_boundary_faces_turn_outwards_and_know_their_face() {
        let s = box_surface(10.0, 10.0, 10.0);
        let m = mesh_body(&s, 5.0, &|| false).unwrap();
        for b in &m.boundary {
            let (a, bb, c) = (
                m.nodes[b.nodes[0] as usize],
                m.nodes[b.nodes[1] as usize],
                m.nodes[b.nodes[2] as usize],
            );
            let n = cross(sub(bb, a), sub(c, a));
            let centre = mul(add(add(a, bb), c), 1.0 / 3.0);
            // from the middle of the cube to the face
            assert!(dot(n, sub(centre, [5.0, 5.0, 5.0])) > 0.0);
            // the face number says which side: face 1 is the top (z = 10)
            if b.face == 1 {
                assert!((centre[2] - 10.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_mesh_of_two_bodies_has_two_parts_the_larger_first() {
        let mut a = mesh_body(&box_surface(20.0, 10.0, 10.0), 5.0, &|| false).unwrap();
        let b = mesh_body(&box_surface(10.0, 10.0, 10.0), 5.0, &|| false).unwrap();
        let (na, ta) = (a.nodes.len() as u32, a.tets.len());
        // the smaller box beside the larger one, 5 mm away, with its own nodes
        a.nodes.extend(b.nodes.iter().map(|p| [p[0] + 25.0, p[1], p[2]]));
        a.tets.extend(b.tets.iter().map(|t| t.map(|i| i + na)));
        let (part, count) = parts(&a);
        assert_eq!(count, vec![ta, b.tets.len()]);
        assert!(part[..ta].iter().all(|&p| p == 0) && part[ta..].iter().all(|&p| p == 1));
        // one body: one part
        let (_, one) = parts(&b);
        assert_eq!(one, vec![b.tets.len()]);
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The volume mesh by Netgen (D121): the triangles of the surface of the body go to the mesh generator, which makes its own surface mesh (keeping the sharp edges) and fills the body with tetrahedra; the sizes
//! are the size asked for, smaller where the surface is curved (a hole, a round) and where the caller wants more (the places where the error of the stress was large). The nodes of the mesh lie on the
//! triangles of the surface; the nodes in the middle of the edges of the boundary are put on the surface afterwards (`mesh::quadratic`), which is what makes a round hole round.

use crate::mesh::{quadratic, tet_volume, FeaError, TetMesh};
use crate::quality::measure;
use crate::surface::{cross, dot, len, mul, sub, SurfaceIndex, SurfaceMesh, V3};
use std::collections::HashMap;

/// Places where the elements have to be smaller because the surface is curved there: the radius of curvature is found from the angle between two neighbouring triangles of one face; the size is a
/// part of the radius (an element of a third of the radius makes a circle of nineteen), but never more than `size` nor less than a sixth of it.
pub fn curvature_sizes(surface: &SurfaceMesh, size: f64) -> Vec<[f64; 4]> {
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let mut normal = Vec::with_capacity(surface.triangles.len());
    let mut centre = Vec::with_capacity(surface.triangles.len());
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(n);
        normal.push(if l > 0.0 { mul(n, 1.0 / l) } else { [0.0; 3] });
        centre.push([
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ]);
    }
    let mut edges: HashMap<([i64; 3], [i64; 3]), Vec<u32>> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (key(p[e]), key(p[(e + 1) % 3]));
            edges
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(t as u32);
        }
    }
    let min_h = size / 6.0;
    let mut best: HashMap<[i64; 3], (f64, V3)> = HashMap::new();
    let mut pairs: Vec<_> = edges.into_values().filter(|u| u.len() == 2).collect();
    pairs.sort();
    for u in pairs {
        let (a, b) = (u[0] as usize, u[1] as usize);
        if surface.face_of_tri[a] != surface.face_of_tri[b] {
            continue;
        }
        let cosv = dot(normal[a], normal[b]).clamp(-1.0, 1.0);
        let theta = cosv.acos();
        // a flat place, or a corner that is not a smooth curve
        if theta < 0.5f64.to_radians() || theta > 40f64.to_radians() {
            continue;
        }
        let d = len(sub(centre[a], centre[b]));
        let r = d / theta;
        let h = (0.35 * r).clamp(min_h, size);
        if h >= size * 0.999 {
            continue;
        }
        let at = mul(
            [
                centre[a][0] + centre[b][0],
                centre[a][1] + centre[b][1],
                centre[a][2] + centre[b][2],
            ],
            0.5,
        );
        let cell = (h * 0.5).max(1e-6);
        let k = [
            (at[0] / cell).floor() as i64,
            (at[1] / cell).floor() as i64,
            (at[2] / cell).floor() as i64,
        ];
        let e = best.entry(k).or_insert((h, at));
        if h < e.0 {
            *e = (h, at);
        }
    }
    let mut out: Vec<[f64; 4]> = best.into_values().map(|(h, p)| [p[0], p[1], p[2], h]).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // at most a few thousand places: the finest first
    if out.len() > 6000 {
        out.sort_by(|a, b| a[3].total_cmp(&b[3]));
        out.truncate(6000);
    }
    out
}

/// What decides how many elements the mesher makes of a surface, for the forecast: the area of the surface in units of the square of the local size of the elements (smaller than `size` where the surface is
/// curved, the same rule as `curvature_sizes`).
pub fn local_sizes(surface: &SurfaceMesh, size: f64) -> (Vec<f64>, Vec<f64>) {
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let n = surface.triangles.len();
    let mut normal = Vec::with_capacity(n);
    let mut centre = Vec::with_capacity(n);
    let mut area = Vec::with_capacity(n);
    for t in 0..n {
        let p = surface.tri(t);
        let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(c);
        area.push(0.5 * l);
        normal.push(if l > 0.0 { mul(c, 1.0 / l) } else { [0.0; 3] });
        centre.push([
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ]);
    }
    let mut edges: HashMap<([i64; 3], [i64; 3]), Vec<u32>> = HashMap::new();
    for t in 0..n {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (key(p[e]), key(p[(e + 1) % 3]));
            edges
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(t as u32);
        }
    }
    let mut h = vec![size; n];
    for u in edges.into_values().filter(|u| u.len() == 2) {
        let (a, b) = (u[0] as usize, u[1] as usize);
        if surface.face_of_tri[a] != surface.face_of_tri[b] {
            continue;
        }
        let theta = dot(normal[a], normal[b]).clamp(-1.0, 1.0).acos();
        if theta < 0.5f64.to_radians() || theta > 40f64.to_radians() {
            continue;
        }
        let r = len(sub(centre[a], centre[b])) / theta;
        let local = (0.35 * r).clamp(size / 6.0, size);
        h[a] = h[a].min(local);
        h[b] = h[b].min(local);
    }
    (area, h)
}

/// How many tetrahedra the mesher makes of a body with elements of about `size` (the first mesh, before any refinement). The body is `volume` mm3 of regular elements (about 3.8 per h^3) and, near the surface,
/// elements that are smaller where the surface is curved and where the wall is thin (the local size is the thickness over 1.2, but not below a sixth of `size`): a layer of two sizes beside the surface counts
/// with its local size. Fitted on the examples of the program and on a thin-walled model (the elements of the first mesh within 1.3 times, docs/SIMULATION.md).
pub fn estimate_elements(surface: &SurfaceMesh, volume: f64, size: f64) -> usize {
    const PER_CUBE: f64 = 3.8;
    const THICKNESS_OVER: f64 = 1.2;
    const LAYER: f64 = 2.0;
    const LOWEST: f64 = 1.0 / 6.0;
    let (area, curved) = local_sizes(surface, size);
    let total: f64 = area.iter().sum();
    let samples = crate::singular::thickness_by_triangle(surface, 400);
    let covered: f64 = samples.iter().map(|(t, _)| area[*t]).sum();
    let mut extra = 0.0;
    if covered > 0.0 {
        for (t, thickness) in &samples {
            let local = curved[*t]
                .min((thickness / THICKNESS_OVER).max(size * LOWEST))
                .max(size * LOWEST);
            let depth = (thickness / 2.0).min(LAYER * size);
            extra += (area[*t] / covered * total) * depth * (1.0 / local.powi(3) - 1.0 / size.powi(3));
        }
    }
    (PER_CUBE * (volume.abs() / size.powi(3) + extra)).max(500.0) as usize
}

pub fn surface_load(surface: &SurfaceMesh, size: f64) -> f64 {
    let (a, h) = local_sizes(surface, size);
    a.iter().zip(&h).map(|(a, h)| a / (h * h)).sum()
}

/// Meshes the body with Netgen, elements of about `size`; `extra` are more places (x, y, z, size) where the elements have to be smaller.
pub fn mesh_body_netgen(
    surface: &SurfaceMesh,
    size: f64,
    extra: &[[f64; 4]],
    stop: &dyn Fn() -> bool,
) -> Result<TetMesh, FeaError> {
    if surface.triangles.is_empty() {
        return Err(FeaError::Invalid("The body has no surface".into()));
    }
    if !(size.is_finite() && size > 0.0) {
        return Err(FeaError::Invalid(
            "The size of the elements must be a positive number".into(),
        ));
    }
    let t_all = std::time::Instant::now();
    let tris: Vec<[[f64; 3]; 3]> = (0..surface.triangles.len()).map(|t| surface.tri(t)).collect();
    let mut local = curvature_sizes(surface, size);
    local.extend_from_slice(extra);
    // Netgen does not know how to stop: it runs on a thread of its own and is let go when the person cancels
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .name("netgen".into())
        .spawn(move || {
            let r = rolidium_netgen::mesh_surface(&tris, size, 0.3, &local);
            let _ = tx.send(r);
        })
        .map_err(|e| FeaError::Invalid(e.to_string()))?;
    let made = loop {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(r) => break r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if stop() {
                    return Err(FeaError::Cancelled);
                }
            }
            Err(_) => {
                return Err(FeaError::Invalid(
                    "The mesh generator stopped without an answer".into(),
                ))
            }
        }
    };
    let t_netgen = t_all.elapsed().as_secs_f64();
    let made = made.map_err(|e| FeaError::Invalid(e.to_string()))?;
    let nodes: Vec<V3> = made.points;
    let mut tets: Vec<[u32; 4]> = Vec::with_capacity(made.tets.len());
    let mut flat = 0usize;
    let ideal = size * size * size / 100.0;
    for t in made.tets {
        let p = [
            nodes[t[0] as usize],
            nodes[t[1] as usize],
            nodes[t[2] as usize],
            nodes[t[3] as usize],
        ];
        let v = tet_volume(&p);
        if v.abs() < 1e-6 * ideal {
            flat += 1;
        } else if v < 0.0 {
            tets.push([t[0], t[2], t[1], t[3]]);
        } else {
            tets.push(t);
        }
    }
    if tets.is_empty() {
        return Err(FeaError::Invalid(format!(
            "No element of {} mm fits in the body: ask for smaller elements",
            crate::mm(size)
        )));
    }
    let t1 = std::time::Instant::now();
    let index = SurfaceIndex::new(surface, size);
    let t_index = t1.elapsed().as_secs_f64();
    let mut mesh = quadratic(surface, &index, nodes, tets, flat);
    let t_quad = t1.elapsed().as_secs_f64() - t_index;
    mesh.quality = Some(measure(&mesh, surface, &index));
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!(
            "mesh: netgen {t_netgen:.2} s, index {t_index:.2} s, quadratic {t_quad:.2} s, quality {:.2} s",
            t1.elapsed().as_secs_f64() - t_index - t_quad
        );
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::box_surface;

    #[test]
    fn a_box_is_filled_by_netgen_with_good_elements() {
        let s = box_surface(20.0, 10.0, 10.0);
        let m = mesh_body_netgen(&s, 2.5, &[], &|| false).unwrap();
        let q = m.quality.unwrap();
        assert!((q.volume_ratio - 1.0).abs() < 1e-6, "{q:?}");
        assert!(q.min_dihedral > 10.0, "{q:?}");
        assert!(q.boundary_gap < 1e-6, "{q:?}");
        // every face of the box has triangles on it
        for f in 0..6 {
            assert!(m.boundary.iter().any(|b| b.face == f), "face {f}");
        }
    }
}

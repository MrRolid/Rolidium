// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The measures of the quality of a mesh of tetrahedra (D121): the angles between the faces of the elements, the shape, the volume against that of the surface, how far the boundary is from it.

use crate::mesh::{MeshQuality, TetMesh, TET_EDGES};
use crate::surface::{cross, dot, len, mul, sub, SurfaceIndex, SurfaceMesh};

/// The measures of the quality of a mesh (the corners of the tetrahedra): the angles between faces, the shape, the volume against that of the surface and how far the boundary is from it.
pub fn measure(mesh: &TetMesh, surface: &SurfaceMesh, index: &SurfaceIndex) -> MeshQuality {
    let mut q = MeshQuality {
        min_dihedral: 180.0,
        max_dihedral: 0.0,
        worst_aspect: 1.0,
        volume_ratio: 0.0,
        boundary_gap: 0.0,
    };
    let mut vol = 0.0;
    // an edge of a regular tetrahedron over the diameter of its inscribed sphere is sqrt(6)
    let regular = 6f64.sqrt();
    for t in &mesh.tets {
        let p = [
            mesh.nodes[t[0] as usize],
            mesh.nodes[t[1] as usize],
            mesh.nodes[t[2] as usize],
            mesh.nodes[t[3] as usize],
        ];
        let v = crate::mesh::tet_volume(&p);
        vol += v;
        // the outward normals of the four faces and their areas
        let mut normals = [[0.0; 3]; 4];
        let mut area_sum = 0.0;
        for (i, f) in crate::mesh::TET_FACES.iter().enumerate() {
            let c = cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]]));
            let a = len(c) / 2.0;
            area_sum += a;
            normals[i] = if a > 0.0 {
                mul(c, 1.0 / (2.0 * a))
            } else {
                [0.0; 3]
            };
        }
        for i in 0..4 {
            for j in (i + 1)..4 {
                let cosd = (-dot(normals[i], normals[j])).clamp(-1.0, 1.0);
                let ang = cosd.acos().to_degrees();
                q.min_dihedral = q.min_dihedral.min(ang);
                q.max_dihedral = q.max_dihedral.max(ang);
            }
        }
        let longest = TET_EDGES
            .iter()
            .map(|e| len(sub(p[e[0]], p[e[1]])))
            .fold(0.0, f64::max);
        let inradius_diameter = 6.0 * v / area_sum.max(1e-300);
        q.worst_aspect = q
            .worst_aspect
            .max(longest / inradius_diameter.max(1e-300) / regular);
    }
    q.volume_ratio = vol / surface.volume().max(1e-300);
    let mut seen = vec![false; mesh.corners];
    for b in &mesh.boundary {
        for v in &b.nodes[..3] {
            if !seen[*v as usize] {
                seen[*v as usize] = true;
                let d = index.closest(mesh.nodes[*v as usize]).2;
                q.boundary_gap = q.boundary_gap.max(d);
            }
        }
    }
    q
}

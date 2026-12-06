// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The mesh generator Netgen (the library nglib, LGPL-2.1, linked statically like Open CASCADE; D121). One call: a closed surface of triangles (turned outwards) and the sizes wanted in, the tetrahedra (four
//! corners each) out. Netgen makes its own surface mesh from the triangles (it keeps the sharp edges and puts the triangles into good shape) and fills the body; the nodes of the surface lie on the triangles given.

use std::os::raw::{c_char, c_int};

#[repr(C)]
struct RnMesh {
    np: c_int,
    ne: c_int,
    points: *mut f64,
    tets: *mut c_int,
    err: [c_char; 256],
}

extern "C" {
    fn rn_mesh(
        tris: *const f64,
        ntri: c_int,
        maxh: f64,
        grading: f64,
        local: *const f64,
        nlocal: c_int,
        optsteps: c_int,
        out: *mut RnMesh,
    ) -> c_int;
    fn rn_free(m: *mut RnMesh);
}

#[derive(Debug, thiserror::Error)]
pub enum NetgenError {
    #[error("{0}")]
    Failed(String),
}

/// The tetrahedra that Netgen made.
#[derive(Debug, Clone, Default)]
pub struct Tets {
    pub points: Vec<[f64; 3]>,
    /// Four corners of every tetrahedron (indices of `points`).
    pub tets: Vec<[u32; 4]>,
}

/// Fills the body whose surface is `triangles` (three corners each, outward, counter-clockwise) with tetrahedra of about `maxh`; `local` are places where the elements must be smaller: (x, y, z, size).
/// `grading` (0.1 to 1) says how quickly the size may grow away from them. Only one mesh is made at a time in the process.
pub fn mesh_surface(
    triangles: &[[[f64; 3]; 3]],
    maxh: f64,
    grading: f64,
    local: &[[f64; 4]],
) -> Result<Tets, NetgenError> {
    if triangles.is_empty() {
        return Err(NetgenError::Failed("The surface has no triangles".into()));
    }
    let flat: Vec<f64> = triangles.iter().flatten().flatten().copied().collect();
    let loc: Vec<f64> = local.iter().flatten().copied().collect();
    let mut out = RnMesh {
        np: 0,
        ne: 0,
        points: std::ptr::null_mut(),
        tets: std::ptr::null_mut(),
        err: [0; 256],
    };
    // SAFETY: the arrays live for the call, `out` is filled by the call and freed by `rn_free`.
    let rc = unsafe {
        rn_mesh(
            flat.as_ptr(),
            triangles.len() as c_int,
            maxh,
            grading,
            loc.as_ptr(),
            local.len() as c_int,
            std::env::var("ROLIDIUM_NG_OPT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3),
            &mut out,
        )
    };
    if rc != 0 {
        let msg: String = out
            .err
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8 as char)
            .collect();
        unsafe { rn_free(&mut out) };
        return Err(NetgenError::Failed(if msg.is_empty() {
            "Netgen failed".into()
        } else {
            msg
        }));
    }
    let np = out.np.max(0) as usize;
    let ne = out.ne.max(0) as usize;
    // SAFETY: the call made `np` points and `ne` tetrahedra.
    let (pts, tets) = unsafe {
        (
            std::slice::from_raw_parts(out.points, 3 * np),
            std::slice::from_raw_parts(out.tets, 4 * ne),
        )
    };
    let result = Tets {
        points: pts.as_chunks::<3>().0.to_vec(),
        tets: tets
            .as_chunks::<4>()
            .0
            .iter()
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32, t[3] as u32])
            .collect(),
    };
    unsafe { rn_free(&mut out) };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box 10 x 8 x 6 as twelve triangles.
    fn box_triangles() -> Vec<[[f64; 3]; 3]> {
        let p = |x: f64, y: f64, z: f64| [x * 10.0, y * 8.0, z * 6.0];
        let q = [
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 1.0),
            p(1.0, 1.0, 1.0),
            p(0.0, 1.0, 1.0),
        ];
        let t = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        t.iter().map(|i| [q[i[0]], q[i[1]], q[i[2]]]).collect()
    }

    #[test]
    fn a_box_is_filled_and_the_volume_is_right() {
        let m = mesh_surface(&box_triangles(), 2.0, 0.3, &[]).unwrap();
        assert!(m.tets.len() > 50, "{} tetrahedra", m.tets.len());
        let mut vol = 0.0;
        for t in &m.tets {
            let p: Vec<[f64; 3]> = t.iter().map(|i| m.points[*i as usize]).collect();
            let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let c = [p[3][0] - p[0][0], p[3][1] - p[0][1], p[3][2] - p[0][2]];
            let v = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
            vol += v.abs();
        }
        assert!((vol - 480.0).abs() < 1e-6, "{vol}");
    }

    #[test]
    fn a_surface_that_is_not_closed_is_refused() {
        let mut t = box_triangles();
        t.truncate(10);
        assert!(mesh_surface(&t, 2.0, 0.3, &[]).is_err());
    }
}

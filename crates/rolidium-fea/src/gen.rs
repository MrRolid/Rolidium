// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Surfaces made by a few lines, for the tests and the examples of the documentation.

use crate::surface::SurfaceMesh;

/// A box `sx` x `sy` x `sz` with a corner at the origin, as 12 triangles of 6 faces (0: bottom, 1: top, 2: front, 3: right, 4: back, 5: left).
pub fn box_surface(sx: f64, sy: f64, sz: f64) -> SurfaceMesh {
    let p = vec![
        [0.0, 0.0, 0.0],
        [sx, 0.0, 0.0],
        [sx, sy, 0.0],
        [0.0, sy, 0.0],
        [0.0, 0.0, sz],
        [sx, 0.0, sz],
        [sx, sy, sz],
        [0.0, sy, sz],
    ];
    let t = vec![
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
    let f = vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
    SurfaceMesh {
        positions: p,
        triangles: t,
        face_of_tri: f,
    }
}

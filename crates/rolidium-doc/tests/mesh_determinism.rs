// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The conversion of a mesh to a solid gives the same result for the same mesh and the same settings, every time: the kinds and the number of the faces, and the volume. (A hash set was
//! iterated in the merging of the patches of one round surface, and the order of a hash set is different in every run, so that the same file was a cylinder in one run and flat strips in
//! the next.) A hash set is made again for every conversion with its own order, so ten conversions in one process are ten different orders.

use rolidium_doc::meshsolid::solid_from_mesh;
use rolidium_mesh::{gen, TriMesh};

/// What the result is, as a sentence that can be compared: the counts of the faces by kind, the deviation and the volume (rounded to 1e-6 of it).
fn describe(m: &TriMesh, tolerance: f64) -> String {
    let stop = || false;
    let (solid, made) = solid_from_mesh(m, tolerance, false, &stop).unwrap();
    let s = &made.stats;
    format!(
        "planes {} cylinders {} cones {} spheres {} tori {} singles {} lines {} circles {} ellipses {} dev {:.9} volume {:.6}",
        s.planes,
        s.cylinders,
        s.cones,
        s.spheres,
        s.tori,
        s.singles,
        s.lines,
        s.circles,
        s.ellipses,
        s.max_deviation,
        solid.volume().unwrap()
    )
}

fn same_ten_times(name: &str, m: &TriMesh, tolerance: f64) {
    let first = describe(m, tolerance);
    for i in 1..10 {
        assert_eq!(
            describe(m, tolerance),
            first,
            "{name} at {tolerance} mm, conversion {i} differs from the first"
        );
    }
}

/// A cylinder whose points lie 0.03 mm off its surface, one out and the next in.
fn rough_cylinder() -> TriMesh {
    let mut m = gen::cylinder(5.0, 20.0, 24);
    for (i, p) in m.positions.iter_mut().enumerate() {
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        if r > 1.0 {
            let k = 1.0 + if i % 2 == 0 { 0.03 } else { -0.03 } / r;
            p[0] *= k;
            p[1] *= k;
        }
    }
    m
}

#[test]
fn a_mesh_gives_the_same_solid_ten_times() {
    let rough = rough_cylinder();
    for tol in [0.02, 0.05] {
        same_ten_times("a cylinder with points off the surface", &rough, tol);
    }
    same_ten_times("a cylinder", &gen::cylinder(6.0, 12.0, 48), 0.05);
    same_ten_times(
        "a plate with a hole",
        &gen::plate_with_hole(40.0, 30.0, 5.0, 6.0, 48),
        0.05,
    );
    same_ten_times(
        "a plate with holes",
        &gen::plate_with_holes(3, 2, 20.0, 4.0, 4.0, 32),
        0.05,
    );
    same_ten_times("a sphere", &gen::sphere(8.0, 2000), 0.05);
    same_ten_times("a cone", &gen::frustum(8.0, 3.0, 15.0), 0.05);
}

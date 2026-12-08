// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A closed hollow body (a shell with no face taken away) of a body of many curved faces: the cavity is the body offset inwards, and the hollow body is put together from the outer shell and the
//! shell of the cavity. (It was the body minus the cavity: the two surfaces lie one wall apart everywhere, and on a fuselage of 153 freeform faces the subtraction looked at every pair of an edge and
//! a face for more than ten minutes to find that nothing meets.)

use rolidium_kernel::*;
use std::time::Instant;

/// A tube with a wavy outline of `m` arcs, `h` high.
fn wavy(m: usize, h: f64) -> Solid {
    let p = |k: f64| {
        let a = std::f64::consts::TAU * k / m as f64;
        let r = 150.0 + 12.0 * (9.0 * a).sin();
        [r * a.cos(), r * a.sin()]
    };
    let arcs: Vec<ProfileSegment> = (0..m)
        .map(|k| ProfileSegment::Arc {
            a: p(k as f64),
            mid: p(k as f64 + 0.5),
            b: p(((k + 1) % m) as f64),
        })
        .collect();
    Solid::extrude_profile(&Profile { loops: vec![arcs] }, DVec3::ZERO, DVec3::Z, DVec3::X, h).unwrap()
}

#[test]
fn a_closed_shell_of_a_body_of_many_curved_faces_is_put_together_from_two_shells() {
    let body = wavy(180, 300.0);
    assert_eq!(body.face_count(), 182);
    let full = body.volume().unwrap();
    let t0 = Instant::now();
    let hollow = body.shell(&[], 1.2, true, false).unwrap().solid;
    let took = t0.elapsed().as_secs_f64();
    let v = hollow.volume().unwrap();
    println!(
        "a closed shell of 1.2 mm of a body of 182 faces: {took:.2} s, {v:.0} mm3 of {full:.0} mm3, {} faces",
        hollow.face_count()
    );
    assert!(hollow.is_valid());
    // the wall: about the area of the surface times the thickness
    let wall = body.props().unwrap().area * 1.2;
    assert!(
        (v - wall).abs() < 0.05 * wall,
        "the volume of the wall {v} against {wall}"
    );
    // twice the faces: the outside and the cavity
    assert_eq!(hollow.face_count(), 2 * body.face_count());
    // the middle of the body is empty, a point in the wall is not
    assert!(!hollow.contains_point(DVec3::new(0.0, 0.0, 150.0)).unwrap());
    assert!(hollow.contains_point(DVec3::new(0.0, 0.0, 0.6)).unwrap());
    assert!(took < 60.0, "{took} s");
}

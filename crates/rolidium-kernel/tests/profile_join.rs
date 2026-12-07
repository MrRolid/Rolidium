// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The pieces of a profile that meet within the tolerance of the sketch (0.00001 mm) are joined when the face is made, and pieces that do not meet are named with the size of the gap.
//! (The ends of the arcs of a spline are worked out from a centre, a radius and an angle and were up to 0.0000008 mm apart; the wire of the kernel joined only within 0.0000001 mm.)

use rolidium_kernel::{DVec3, Profile, ProfileSegment, Solid};

fn pull(loops: Vec<Vec<ProfileSegment>>) -> Result<Solid, String> {
    Solid::extrude_profile(&Profile { loops }, DVec3::ZERO, DVec3::Z, DVec3::X, 5.0)
        .map_err(|e| e.to_string())
}

fn line(a: [f64; 2], b: [f64; 2]) -> ProfileSegment {
    ProfileSegment::Line { a, b }
}

#[test]
fn ends_that_are_a_little_apart_are_joined() {
    for gap in [0.0, 2.0e-7, 8.0e-7, 5.0e-6, 1.0e-5] {
        // a rectangle 20 x 10 whose pieces start `gap` away from the end of the piece before, the top side an arc
        let s = pull(vec![vec![
            line([0.0, 0.0], [20.0, 0.0]),
            line([20.0 + gap, 0.0], [20.0, 10.0]),
            ProfileSegment::Arc {
                a: [20.0, 10.0 + gap],
                mid: [10.0, 12.0],
                b: [0.0, 10.0],
            },
            line([gap * 0.7, 10.0 - gap * 0.7], [gap, 0.0]),
        ]])
        .unwrap_or_else(|e| panic!("a gap of {gap} mm: {e}"));
        let v = s.volume().unwrap();
        assert!(v > 1000.0 && v < 1200.0, "gap {gap}: volume {v}");
        assert!(
            s.max_tolerance() < 1e-6,
            "gap {gap}: the tolerance of the body is {}",
            s.max_tolerance()
        );
    }
}

#[test]
fn an_arc_that_is_as_good_as_straight_is_a_line() {
    // the middle of the arc leaves the chord by 0.00000001 mm (a radius of some thousand kilometres)
    let s = pull(vec![vec![
        line([0.0, 0.0], [20.0, 0.0]),
        line([20.0, 0.0], [20.0, 10.0]),
        ProfileSegment::Arc {
            a: [20.0, 10.0],
            mid: [10.0, 10.0 + 1.0e-8],
            b: [0.0, 10.0],
        },
        line([0.0, 10.0], [0.0, 0.0]),
    ]])
    .unwrap();
    assert!((s.volume().unwrap() - 1000.0).abs() < 1e-6);
    assert_eq!(s.face_count(), 6, "the flat arc is a flat face");
}

#[test]
fn pieces_that_do_not_meet_are_named_with_the_gap() {
    let e = pull(vec![vec![
        line([0.0, 0.0], [20.0, 0.0]),
        line([20.0, 0.0], [20.0, 10.0]),
        line([20.0, 10.002], [0.0, 10.0]),
        line([0.0, 10.0], [0.0, 0.0]),
    ]])
    .unwrap_err();
    println!("{e}");
    assert!(
        e.contains("segment 3 of 4") && e.contains("the end of segment 2"),
        "{e}"
    );
    assert!(e.contains("0.002 mm"), "the size of the gap: {e}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A join of two profiles that leaves each of them square to its plane (the elbow between two tubes; the direct loft of the same profiles is a skew cone). Test 1: two tubes 60/40 mm whose axes are
//! square to each other and meet, their ends 80 mm from where they meet: the join is the ring turned along an arc of 80 mm, a part of a torus with one face per wall, its volume by the theorem of
//! Pappus within 0.1 %, and it merges with both tubes. Test 2: the ends 80 and 120 mm away, the tubes 60 and 50 mm: a smooth join, tangent at both ends, that does not cut through itself. A path that
//! turns too sharply for the profiles says so, with what to do.

use rolidium_kernel::*;
use std::f64::consts::PI;

fn tube(outer: f64, bore: f64, from: DVec3, axis: DVec3, length: f64) -> Solid {
    let o = Solid::cylinder(outer / 2.0, length, from, axis).unwrap();
    let b = Solid::cylinder(bore / 2.0, length + 2.0, from - axis * 1.0, axis).unwrap();
    o.boolean(&b, BooleanOp::Cut).unwrap().solid
}

/// The flat face of `s` whose plane goes through `at` (an end of a tube whose axis goes through `at`).
fn end_face(s: &Solid, at: DVec3) -> FaceId {
    s.faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && (at - i.origin).dot(i.normal).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("no flat face at {at}"))
}

/// The area of the cut of `s` by the slab between two planes square to `n` at `from` and `from + n * thickness`, as volume over thickness, and the middle of the slice.
fn slice(s: &Solid, from: DVec3, n: DVec3, thickness: f64) -> (f64, DVec3) {
    let x = if n.cross(DVec3::Z).length() > 1e-6 {
        n.cross(DVec3::Z).normalize()
    } else {
        DVec3::X
    };
    let side = 400.0;
    let p = Profile {
        loops: vec![vec![
            ProfileSegment::Line {
                a: [-side, -side],
                b: [side, -side],
            },
            ProfileSegment::Line {
                a: [side, -side],
                b: [side, side],
            },
            ProfileSegment::Line {
                a: [side, side],
                b: [-side, side],
            },
            ProfileSegment::Line {
                a: [-side, side],
                b: [-side, -side],
            },
        ]],
    };
    let slab = Solid::extrude_profile(&p, from, n, x, thickness).unwrap();
    let cut = s.boolean(&slab, BooleanOp::Common).unwrap().solid;
    let props = cut.props().unwrap();
    (props.volume / thickness, props.centroid)
}

#[test]
fn two_tubes_square_to_each_other_are_joined_by_a_part_of_a_torus() {
    // the axes meet at the origin; the tubes end 80 mm from it
    let t1 = tube(60.0, 40.0, DVec3::new(-200.0, 0.0, 0.0), DVec3::X, 120.0);
    let t2 = tube(60.0, 40.0, DVec3::new(0.0, 80.0, 0.0), DVec3::Y, 120.0);
    let (f1, f2) = (
        end_face(&t1, DVec3::new(-80.0, 0.0, 0.0)),
        end_face(&t2, DVec3::new(0.0, 80.0, 0.0)),
    );
    let a = LoftInput::Face { solid: &t1, face: f1 };
    let b = LoftInput::Face { solid: &t2, face: f2 };
    // the direct loft of the same faces is the skew cone of the report: its axis is the straight line between the two ends
    let direct = Solid::loft(
        &[
            LoftInput::Face { solid: &t1, face: f1 },
            LoftInput::Face { solid: &t2, face: f2 },
        ],
        false,
    );
    if let Ok(d) = &direct {
        println!(
            "the direct loft: {:.0} mm3, {} faces",
            d.volume().unwrap(),
            d.face_count()
        );
    }
    let (elbow, made) = Solid::loft_tangent(&a, &b, 1.0, 1.0).unwrap();
    let JoinMade::Arc { radius, angle } = made else {
        panic!("the join of two equal tubes whose axes meet is an arc: {made:?}");
    };
    assert!(
        (radius - 80.0).abs() < 1e-6 && (angle - PI / 2.0).abs() < 1e-9,
        "an arc of 80 mm and a quarter turn: {radius}, {angle}"
    );
    // Pappus: the area of the ring times the length of the path of its middle
    let want = PI * (30.0f64.powi(2) - 20.0f64.powi(2)) * (PI / 2.0 * 80.0);
    let v = elbow.volume().unwrap();
    println!(
        "the elbow: {v:.1} mm3 (Pappus {want:.1}), {} faces",
        elbow.face_count()
    );
    assert!((want - 197_392.0).abs() < 1.0);
    assert!((v - want).abs() < 1e-3 * want, "{v} against {want}");
    // one face per wall: the outside and the bore are parts of tori, the two ends are flat rings
    let kinds: Vec<FaceKind> = elbow.faces().map(|f| elbow.face_info(f).unwrap().kind).collect();
    assert_eq!(
        kinds.iter().filter(|k| **k == FaceKind::Torus).count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(
        kinds.iter().filter(|k| **k == FaceKind::Plane).count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(elbow.face_count(), 4);
    // the axis of the elbow is the arc of 80 mm round (-80, 80, 0): the middle of a thin slice half way round lies on it
    let half = DVec3::new(
        -80.0 + 80.0 * (PI / 4.0).sin(),
        80.0 - 80.0 * (PI / 4.0).cos(),
        0.0,
    );
    let dir = DVec3::new((PI / 4.0).cos(), (PI / 4.0).sin(), 0.0);
    let (area, mid) = slice(&elbow, half - dir * 0.05, dir, 0.1);
    assert!(
        (mid - half).length() < 0.05,
        "the middle of the elbow half way round is on the arc: {mid} against {half}"
    );
    assert!(
        (area - PI * 500.0).abs() < 0.01 * PI * 500.0,
        "and its section is the ring: {area}"
    );
    // it merges with both tubes, and the walls go on smoothly: the merged body has no edge left where they met
    let all = t1
        .boolean(&elbow, BooleanOp::Fuse)
        .unwrap()
        .solid
        .boolean(&t2, BooleanOp::Fuse)
        .unwrap()
        .solid;
    assert!(all.is_valid());
    let sum = t1.volume().unwrap() + t2.volume().unwrap() + v;
    assert!(
        (all.volume().unwrap() - sum).abs() < 1e-6 * sum,
        "the three pieces only touch: {} against {sum}",
        all.volume().unwrap()
    );
    // tangent: just inside the elbow the section is still the ring of the tube, with its middle on the axis of the tube
    for (from, n) in [
        (DVec3::new(-80.0, 0.0, 0.0), DVec3::X),
        (DVec3::new(0.0, 80.0, 0.0), -DVec3::Y),
    ] {
        let (area, mid) = slice(&elbow, from + n * 0.2, n, 0.1);
        let off = (mid - from) - n * (mid - from).dot(n);
        assert!(
            (area - PI * 500.0).abs() < 2e-3 * PI * 500.0,
            "the section just inside the end is the ring: {area}"
        );
        assert!(
            off.length() < 0.01,
            "and it has not left the axis of the tube: {} mm",
            off.length()
        );
    }
}

#[test]
fn tubes_of_two_sizes_at_two_distances_are_joined_smoothly() {
    // 60/40 mm ending 80 mm from where the axes meet, 50/34 mm ending 120 mm from it
    let t1 = tube(60.0, 40.0, DVec3::new(-200.0, 0.0, 0.0), DVec3::X, 120.0);
    let t2 = tube(50.0, 34.0, DVec3::new(0.0, 120.0, 0.0), DVec3::Y, 100.0);
    let (f1, f2) = (
        end_face(&t1, DVec3::new(-80.0, 0.0, 0.0)),
        end_face(&t2, DVec3::new(0.0, 120.0, 0.0)),
    );
    let a = LoftInput::Face { solid: &t1, face: f1 };
    let b = LoftInput::Face { solid: &t2, face: f2 };
    let (join, made) = Solid::loft_tangent(&a, &b, 1.0, 1.0).unwrap();
    assert_eq!(made, JoinMade::Path);
    assert!(join.is_valid());
    let v = join.volume().unwrap();
    println!("the join: {v:.0} mm3, {} faces", join.face_count());
    // between a straight piece of the smaller ring and a quarter turn of the larger one over the longer way
    let (small, large) = (PI * (25.0f64.powi(2) - 17.0f64.powi(2)), PI * 500.0);
    let chord = (80.0f64.powi(2) + 120.0f64.powi(2)).sqrt();
    assert!(v > small * chord && v < large * 200.0, "{v}");
    assert!(join.face_count() <= 6, "few smooth faces: {}", join.face_count());
    // it does not cut through itself
    assert!(!join.cuts_itself());
    // tangent at both ends: just inside, the section is the ring of that end and its middle is on the axis of the tube
    let ends = [
        (DVec3::new(-80.0, 0.0, 0.0), DVec3::X, large),
        (DVec3::new(0.0, 120.0, 0.0), -DVec3::Y, small),
    ];
    for (from, n, ring) in ends {
        let (area, mid) = slice(&join, from + n * 0.5, n, 0.2);
        let off = (mid - from) - n * (mid - from).dot(n);
        assert!(
            (area - ring).abs() < 5e-3 * ring,
            "the section just inside the end is the ring of the tube: {area} against {ring}"
        );
        assert!(
            off.length() < 0.02,
            "and its middle is still on the axis of the tube: {} mm",
            off.length()
        );
    }
    // it merges with both tubes
    let all = t1
        .boolean(&join, BooleanOp::Fuse)
        .unwrap()
        .solid
        .boolean(&t2, BooleanOp::Fuse)
        .unwrap()
        .solid;
    let sum = t1.volume().unwrap() + t2.volume().unwrap() + v;
    assert!(all.is_valid() && (all.volume().unwrap() - sum).abs() < 1e-5 * sum);
    // a longer straight run at the start moves the turn towards the second tube
    let (longer, _) = Solid::loft_tangent(&a, &b, 2.0, 1.0).unwrap();
    assert!(longer.is_valid() && (longer.volume().unwrap() - v).abs() > 1e-3 * v);
}

#[test]
fn a_path_that_turns_too_sharply_says_so() {
    // two thick tubes close to each other at a right angle: no smooth path fits between them
    let t1 = tube(60.0, 40.0, DVec3::new(-150.0, 0.0, 0.0), DVec3::X, 120.0);
    let t2 = tube(50.0, 34.0, DVec3::new(0.0, 35.0, 0.0), DVec3::Y, 100.0);
    let (f1, f2) = (
        end_face(&t1, DVec3::new(-30.0, 0.0, 0.0)),
        end_face(&t2, DVec3::new(0.0, 35.0, 0.0)),
    );
    let a = LoftInput::Face { solid: &t1, face: f1 };
    let b = LoftInput::Face { solid: &t2, face: f2 };
    let e = Solid::loft_tangent(&a, &b, 1.0, 1.0).unwrap_err().to_string();
    assert!(
        e.contains("turns too sharply") && e.contains("Lower the strength of the tangents"),
        "{e}"
    );
    // profiles with a different number of holes say which has how many
    let rod = Solid::cylinder(30.0, 50.0, DVec3::new(0.0, 80.0, 0.0), DVec3::Y).unwrap();
    let fr = end_face(&rod, DVec3::new(0.0, 80.0, 0.0));
    let t3 = tube(60.0, 40.0, DVec3::new(-200.0, 0.0, 0.0), DVec3::X, 120.0);
    let f3 = end_face(&t3, DVec3::new(-80.0, 0.0, 0.0));
    let e = Solid::loft_tangent(
        &LoftInput::Face { solid: &t3, face: f3 },
        &LoftInput::Face {
            solid: &rod,
            face: fr,
        },
        1.0,
        1.0,
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("profile 1 has 1, profile 2 has 0"), "{e}");
}

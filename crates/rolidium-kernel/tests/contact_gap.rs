// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What `Solid::contact_with` (the measurement `contact_of` of the bridge) really says, and so when `Solid::join` tries a merge with a tolerance.
//!
//! Within ONE face it takes the largest distance of its sampled points that lie within `JOIN_GAP` (0.001 mm) of the other solid; over ALL faces it keeps the
//! SMALLEST of these (a face counts when two of its points are that close). So two solids whose faces lie on each other with different gaps are said to have
//! the smaller gap, and a merge with a tolerance is tried just above it. A touch at a point or along a line is no face contact: its faces have no two sampled
//! points that close, and no tolerance is tried.

use rolidium_kernel::{BooleanOp, Contact, DVec3, Joined, Solid};

fn cube() -> Solid {
    Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0)).unwrap()
}

#[test]
fn the_gap_of_two_faces_lying_on_each_other_is_the_smallest_of_their_gaps() {
    let (g1, g2) = (2e-4, 6e-4);
    // an L around the cube: one face 0.0002 mm from its side x = 10, the other 0.0006 mm from its side y = 10
    let a = Solid::cuboid(DVec3::new(10.0 + g1, 0.0, 0.0), DVec3::new(20.0, 20.0, 10.0)).unwrap();
    let b = Solid::cuboid(DVec3::new(0.0, 10.0 + g2, 0.0), DVec3::new(20.0, 20.0, 10.0)).unwrap();
    let l = a.boolean(&b, BooleanOp::Fuse).unwrap().solid;
    match cube().contact_with(&l).unwrap() {
        Contact::Face { gap } => {
            assert!(
                (gap - g1).abs() < 2e-6,
                "the smaller gap {g1} is said, not the larger {g2}: {gap}"
            );
        }
        c => panic!("the faces lie on each other: {c:?}"),
    }
}

#[test]
fn a_touch_at_a_corner_or_along_an_edge_is_no_face_contact_and_tries_no_tolerance() {
    let corner = Solid::cuboid(DVec3::splat(10.0), DVec3::splat(20.0)).unwrap();
    assert!(
        matches!(cube().contact_with(&corner).unwrap(), Contact::Point),
        "a corner on a corner"
    );
    let edge = Solid::cuboid(DVec3::new(10.0, 10.0, 0.0), DVec3::new(20.0, 20.0, 10.0)).unwrap();
    assert!(
        matches!(cube().contact_with(&edge).unwrap(), Contact::Edge),
        "an edge on an edge"
    );
    for (what, other) in [("corner", corner), ("edge", edge)] {
        match cube().join(&other).unwrap() {
            Joined::Separate(_) => {}
            Joined::One { tolerance, .. } => panic!("{what}: joined (tolerance {tolerance:?})"),
        }
    }
}

#[test]
fn a_cylinder_lying_on_a_face_touches_along_a_line_and_tries_no_tolerance() {
    // a cylinder of radius 5 lying along X on the top of the cube (touching it along the line y = 5, z = 10)
    let cyl = Solid::cylinder(5.0, 10.0, DVec3::new(0.0, 5.0, 15.0), DVec3::X).unwrap();
    let c = cube().contact_with(&cyl).unwrap();
    assert!(
        !matches!(c, Contact::Face { .. }),
        "a line is no face contact: {c:?}"
    );
    match cube().join(&cyl).unwrap() {
        Joined::Separate(_) => {}
        Joined::One { tolerance, .. } => {
            assert!(tolerance.is_none(), "no merge with a tolerance: {tolerance:?}")
        }
    }
}

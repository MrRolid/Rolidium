// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Faces of one body that nearly coincide (R3-2): a column whose lower wall is a cylinder with its axis 0.01 mm off the axis of the upper wall and of the
//! bore (the faces earlier operations leave when a circle was drawn a hundredth of a millimetre off). A cut by a circle on the axis of the bore leaves slivers
//! of the lower wall; the repair puts the lower wall on the axis of the others, the body stays valid, its volume changes only by what the move of the wall
//! takes, and the same cut takes the wall cleanly.

use glam::DVec3;
use rolidium_kernel::{BooleanOp, FaceKind, Solid};
use std::f64::consts::PI;

const OFF: f64 = 0.01;
const R: f64 = 20.0;
const BORE: f64 = 8.0;

/// A column of radius 20 and height 60: the lower part (z 0..30) round an axis 0.01 mm off in x, a neck of radius 17 (z 30..35), the upper part (z 35..60)
/// round the z axis, and a bore of radius 8 along the z axis.
fn column() -> Solid {
    let lower = Solid::cylinder(R, 30.0, DVec3::new(OFF, 0.0, 0.0), DVec3::Z).unwrap();
    let neck = Solid::cylinder(17.0, 7.0, DVec3::new(0.0, 0.0, 29.0), DVec3::Z).unwrap();
    let upper = Solid::cylinder(R, 25.0, DVec3::new(0.0, 0.0, 35.0), DVec3::Z).unwrap();
    let bore = Solid::cylinder(BORE, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    let s = lower.boolean(&neck, BooleanOp::Fuse).unwrap().solid;
    let s = s.boolean(&upper, BooleanOp::Fuse).unwrap().solid;
    s.boolean(&bore, BooleanOp::Cut).unwrap().solid
}

/// The volume left by a cut of a circle of radius 20 on the z axis from the top down to z = 20 (the pieces of a cut that divides the body, together).
fn cut_from_top(s: &Solid) -> (usize, f64) {
    let tool = Solid::cylinder(R, 50.0, DVec3::new(0.0, 0.0, 20.0), DVec3::Z).unwrap();
    let parts = s.boolean_pieces(&tool, BooleanOp::Cut).unwrap();
    (parts.len(), parts.iter().map(|p| p.volume().unwrap()).sum())
}

fn walls(s: &Solid) -> Vec<DVec3> {
    s.faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder && (i.radius - R).abs() < 1e-9)
        .map(|i| i.origin)
        .collect()
}

#[test]
fn the_wall_off_the_axis_is_found_and_put_on_the_axis_of_the_bore() {
    let s = column();
    let near = s.near_faces(0.02).unwrap();
    assert_eq!(
        near.len(),
        1,
        "the lower wall moves, the upper wall stays: {near:?}"
    );
    assert!((near[0].moved - OFF).abs() < 1e-6, "{near:?}");
    let wall = s.face_info(near[0].face).unwrap();
    assert!(
        (wall.origin.x - OFF).abs() < 1e-9,
        "the face off the axis moves: {wall:?}"
    );
    // a smaller tolerance finds nothing
    assert!(s.near_faces(0.005).unwrap().is_empty());

    let before = s.volume().unwrap();
    let faces = s.face_count();
    let r = s.repair_near_faces(0.02).unwrap().expect("something to repair");
    assert_eq!(r.faces, 1);
    assert!((r.moved - OFF).abs() < 1e-6);
    let fixed = &r.result.solid;
    assert!(fixed.is_valid());
    assert_eq!(fixed.mesh_gaps().unwrap(), 0, "the surface is closed");
    assert!(
        fixed.near_faces(0.02).unwrap().is_empty(),
        "nothing nearly coincides any more"
    );
    for o in walls(fixed) {
        assert!(
            o.x.abs() < 1e-9 && o.y.abs() < 1e-9,
            "every wall of radius 20 is on the z axis: {o:?}"
        );
    }
    // the volume changes by at most what moving the wall by 0.01 mm sweeps (its area times 0.01)
    let swept = 2.0 * PI * R * 30.0 * OFF;
    assert!(
        (r.volume_change).abs() <= swept,
        "{} of at most {swept}",
        r.volume_change
    );
    assert!((fixed.volume().unwrap() - before - r.volume_change).abs() < 1e-6);

    // the body of the document is not touched
    assert_eq!(s.face_count(), faces);
    assert_eq!(s.volume().unwrap(), before);
    assert_eq!(s.near_faces(0.02).unwrap().len(), 1);
}

#[test]
fn after_the_repair_a_cut_on_the_axis_takes_the_wall_cleanly() {
    let s = column();
    let expected = PI * (R * R - BORE * BORE) * 20.0;
    // before: a wall of the lower part, a crescent 0.01 mm thick at most, stays standing from z 20 to 30 outside the circle
    let (_, v) = cut_from_top(&s);
    let crescent = v - expected;
    assert!(
        crescent > 1.0,
        "before the repair a sliver of the wall stays: {crescent} mm3"
    );
    let fixed = s.repair_near_faces(0.02).unwrap().unwrap().result.solid;
    let (n, v) = cut_from_top(&fixed);
    assert_eq!(n, 1, "one body is left");
    assert!((v - expected).abs() < 1e-6 * expected, "{v} vs {expected}");
}

#[test]
fn a_body_without_near_faces_has_nothing_to_repair() {
    let s = Solid::cylinder(R, 60.0, DVec3::ZERO, DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(BORE, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    assert!(s.near_faces(0.02).unwrap().is_empty());
    assert!(s.repair_near_faces(0.02).unwrap().is_none());
    assert!(s.repair_near_faces(0.0).is_err(), "a tolerance must be positive");
}

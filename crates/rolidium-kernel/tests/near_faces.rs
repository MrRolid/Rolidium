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

/// A column whose wall is made of two pieces of cylinders of radius 20 with axes 0.0099 mm apart, side by side round the column (the union of the two
/// cylinders): the pieces meet along two straight edges that lie on both surfaces, and a bore of radius 8. (R3-5)
fn two_piece_wall() -> Solid {
    let a = Solid::cylinder(R, 60.0, DVec3::ZERO, DVec3::Z).unwrap();
    let b = Solid::cylinder(R, 60.0, DVec3::new(0.0099, 0.0, 0.0), DVec3::Z).unwrap();
    let bore = Solid::cylinder(BORE, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    let s = a.boolean(&b, BooleanOp::Fuse).unwrap().solid;
    s.boolean(&bore, BooleanOp::Cut).unwrap().solid
}

/// The tools of the cuts near the wall: a ring from 0.05 mm inside the wall outwards and a circle 0.5 mm off the axis reaching 0.1 mm short of the wall.
fn tools_near_the_wall() -> [Solid; 2] {
    let ring = Solid::cylinder(25.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(R - 0.05, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let circle = Solid::cylinder(R - 0.6, 70.0, DVec3::new(0.5, 0.0, -5.0), DVec3::Z).unwrap();
    [ring, circle]
}

/// R3-5: a wall made of two pieces of cylinders 0.0099 mm apart (a tube whose outside was cut twice with circles drawn a hundredth off, as a model of the
/// author has it) is put on one axis by the repair, and the edges where a moved piece meets a piece that stays (a seam on the same surface) are made again
/// where both pieces meet: before, the vertices of such an edge moved with the moved piece while the edge kept its old curve, and the edges got a tolerance of
/// 0.01 mm. Every cut near the wall is clean after the repair, with the volume of the same cut of one cylinder.
#[test]
fn a_wall_of_two_pieces_is_repaired_with_tight_edges() {
    let s = two_piece_wall();
    assert!(!s.near_faces(0.02).unwrap().is_empty());
    let r = s.repair_near_faces(0.02).unwrap().expect("the wall is repaired");
    let t = &r.result.solid;
    assert!(t.is_valid());
    assert!(t.near_faces(0.02).unwrap().is_empty());
    let worst = t.edge_tolerances().unwrap().into_iter().fold(0.0, f64::max);
    assert!(worst < 1e-6, "the largest tolerance of an edge is {worst}");
    // the volume changes by what the move of the piece takes (a crescent at most 0.0099 mm wide)
    let dv = (t.volume().unwrap() - s.volume().unwrap()).abs();
    assert!(dv < 2.0 * R * 0.0099 * 60.0, "{dv}");
    // the cuts near the wall: as the same cuts of one cylinder round either of the two axes
    let [ring, circle] = tools_near_the_wall();
    let bore = Solid::cylinder(BORE, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    for tool in [&ring, &circle] {
        let got = t.boolean(tool, BooleanOp::Cut).unwrap().solid;
        assert!(got.is_valid());
        let want: Vec<f64> = [0.0, 0.0099]
            .iter()
            .map(|x| {
                Solid::cylinder(R, 60.0, DVec3::new(*x, 0.0, 0.0), DVec3::Z)
                    .unwrap()
                    .boolean(&bore, BooleanOp::Cut)
                    .unwrap()
                    .solid
                    .boolean(tool, BooleanOp::Cut)
                    .unwrap()
                    .solid
                    .volume()
                    .unwrap()
            })
            .collect();
        let v = got.volume().unwrap();
        assert!(want.iter().any(|w| (v - w).abs() < 1e-3 * w), "{v} {want:?}");
    }
    // the ring leaves the wall inside 0.05 mm of its surface: the volume of a tube
    let left = t.boolean(&ring, BooleanOp::Cut).unwrap().solid.volume().unwrap();
    let tube = PI * ((R - 0.05) * (R - 0.05) - BORE * BORE) * 60.0;
    assert!((left - tube).abs() < 1e-6 * tube, "{left} {tube}");
}

/// R3-5, the state today (an item of the roadmap of rc.3): when the moved piece of a wall meets a face of another kind (here a flat along the axis), the
/// repair keeps that face where it is and the edge between the two gets a tolerance of the move (about 0.01 mm, the body stays valid). A ring cut through the
/// wall still passes on this body; on a model of the author three such cuts fail after the repair. When the edges are made again as the intersection of the
/// surfaces, the bound below becomes `< 1e-6`.
#[test]
fn a_flat_next_to_a_moved_piece_of_a_wall_keeps_an_edge_as_wide_as_the_move() {
    let flat = Solid::cuboid(DVec3::new(R - 2.0, -40.0, -5.0), DVec3::new(40.0, 40.0, 70.0)).unwrap();
    let body = two_piece_wall().boolean(&flat, BooleanOp::Cut).unwrap().solid;
    assert!(body.edge_tolerances().unwrap().into_iter().fold(0.0, f64::max) < 1e-6);
    let r = body
        .repair_near_faces(0.02)
        .unwrap()
        .expect("the wall is repaired");
    let t = &r.result.solid;
    assert!(t.is_valid());
    let tol = t.edge_tolerances().unwrap();
    let wide: Vec<f64> = tol.into_iter().filter(|x| *x > 1e-4).collect();
    assert_eq!(wide.len(), 2, "{wide:?}");
    assert!(wide.iter().all(|w| (0.005..0.012).contains(w)), "{wide:?}");
    let [ring, _] = tools_near_the_wall();
    assert!(t.boolean(&ring, BooleanOp::Cut).unwrap().solid.is_valid());
}

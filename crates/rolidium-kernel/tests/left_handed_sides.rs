// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A side of a prism on the round wall of a body (R3-6). The side of the prism of a sketch circle was a cylinder of a left-handed frame; lying on the
//! right-handed cylinder of a body turned off the main axes, the merge came out turned inside out (a ring or a disc on the end of a tube or a pin). The prism
//! of a sketch now has right-handed sides, and a boolean that fails on a body that still has a face of a left-handed frame (a body made before, a mirrored
//! body) is made again with its faces put on right-handed surfaces, a merge also with the operands the other way round.

use glam::{DQuat, DVec3};
use rolidium_kernel::{BooleanOp, Profile, ProfileSegment, Solid};
use std::f64::consts::PI;

/// The turns of the matrix: none, about two axes, about one axis off the main axes, onto a main axis.
fn turns() -> Vec<DQuat> {
    let q = |a: DVec3, d: f64| DQuat::from_axis_angle(a.normalize(), d.to_radians());
    vec![
        DQuat::IDENTITY,
        q(DVec3::Z, 30.0) * q(DVec3::X, 20.0),
        q(DVec3::Y, 45.0),
        q(DVec3::X, 90.0),
        q(DVec3::Y, 71.0) * q(DVec3::X, 33.0),
        q(DVec3::Z, 140.0) * q(DVec3::X, -50.0),
    ]
}

/// `s` turned by `q` about the origin and moved by (35, -20, 25).
fn place(s: &Solid, q: DQuat) -> Solid {
    let (axis, angle) = q.to_axis_angle();
    let s = if angle.abs() > 1e-12 {
        s.moved(DVec3::ZERO, DVec3::ZERO, axis, angle).unwrap().solid
    } else {
        s.clone()
    };
    s.moved(DVec3::new(35.0, -20.0, 25.0), DVec3::ZERO, DVec3::Z, 0.0)
        .unwrap()
        .solid
}

/// The prism of circles of the radii `r` round the axis of the end of the body at `top` with the normal `n`, `d` along the normal.
fn prism(top: DVec3, n: DVec3, r: &[f64], d: f64) -> Solid {
    let x = n.any_orthonormal_vector();
    let profile = Profile {
        loops: r
            .iter()
            .map(|r| {
                vec![ProfileSegment::Circle {
                    center: [0.0, 0.0],
                    radius: *r,
                }]
            })
            .collect(),
    };
    Solid::extrude_profile(&profile, top, n, x, d).unwrap()
}

fn check(label: &str, r: rolidium_kernel::Result<rolidium_kernel::OpResult>, want: f64) {
    let r = r.unwrap_or_else(|e| panic!("{label}: {e}"));
    assert!(r.solid.is_valid(), "{label}: not valid");
    let v = r.solid.volume().unwrap();
    assert!((v - want).abs() < 1e-6 * want, "{label}: {v} instead of {want}");
}

#[test]
fn the_sides_of_a_prism_of_a_sketch_are_right_handed() {
    for d in [10.0, -10.0] {
        let p = prism(
            DVec3::ZERO,
            DVec3::new(0.3, -0.5, 0.8).normalize(),
            &[25.0, 21.0],
            d,
        );
        assert!(!p.has_left_handed_faces(), "{d}");
    }
}

/// The start of a circle of a sketch (its seam) stays where the plane puts it, whichever way the prism goes: scripts pick an edge by the middle of its
/// ends, which for a circle is that point (the knob of the demos chamfered the wrong edges when the seam went to the other side).
#[test]
fn the_start_of_a_circle_does_not_move_with_the_side_of_the_pull() {
    let profile = Profile {
        loops: vec![vec![ProfileSegment::Circle {
            center: [0.0, 0.0],
            radius: 10.0,
        }]],
    };
    for d in [10.0, -10.0] {
        let p = Solid::extrude_profile(&profile, DVec3::ZERO, DVec3::Z, DVec3::X, d).unwrap();
        let mut starts = 0;
        for e in p.edges() {
            let i = p.edge_info(e).unwrap();
            if i.start.distance(i.end) < 1e-9 && (i.start.z.abs() < 1e-9 || (i.start.z - d).abs() < 1e-9) {
                assert!(
                    i.start.distance(DVec3::new(10.0, 0.0, i.start.z)) < 1e-9,
                    "{d}: {:?}",
                    i.start
                );
                starts += 1;
            }
        }
        assert_eq!(starts, 2, "{d}");
    }
}

/// A ring D 50/42 and a disc D 50 on the end of a tube D 50/40 and of a pin D 50 turned in six ways, added (merged in both orders) and cut 10 mm into the
/// end; the tools are made by the prism of a sketch (right-handed) and by its mirror image about a plane through its axis (left-handed, as a body of a file
/// made before R3-6).
#[test]
fn rings_and_discs_on_the_round_wall_of_a_turned_body() {
    let tube = Solid::cylinder(25.0, 60.0, DVec3::ZERO, DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(20.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let pin = Solid::cylinder(25.0, 60.0, DVec3::ZERO, DVec3::Z).unwrap();
    for (qi, q) in turns().into_iter().enumerate() {
        let n = q * DVec3::Z;
        let top = DVec3::new(35.0, -20.0, 25.0) + n * 60.0;
        for (bl, body, bore) in [("tube", place(&tube, q), 20.0f64), ("pin", place(&pin, q), 0.0)] {
            let v0 = body.volume().unwrap();
            for r in [vec![25.0, 21.0], vec![25.0]] {
                let inner = r.get(1).copied().unwrap_or(0.0);
                for mirror in [false, true] {
                    let side = n.any_orthonormal_vector();
                    let hand = |s: Solid| {
                        if mirror {
                            s.mirrored(top, side).unwrap().solid
                        } else {
                            s
                        }
                    };
                    let label = format!("turn {qi}, {bl}, circles {r:?}, mirrored {mirror}");
                    let add = hand(prism(top, n, &r, 10.0));
                    assert_eq!(add.has_left_handed_faces(), mirror, "{label}");
                    let added = PI * (625.0 - inner * inner) * 10.0;
                    check(
                        &format!("{label}: add"),
                        body.boolean(&add, BooleanOp::Fuse),
                        v0 + added,
                    );
                    check(
                        &format!("{label}: add, the tool first"),
                        add.boolean(&body, BooleanOp::Fuse),
                        v0 + added,
                    );
                    let cut = hand(prism(top, n, &r, -10.0));
                    let removed = PI * (625.0 - inner.max(bore).powi(2)) * 10.0;
                    check(
                        &format!("{label}: cut"),
                        body.boolean(&cut, BooleanOp::Cut),
                        v0 - removed,
                    );
                }
            }
        }
    }
}

/// The axis round which every face of a solid lies: a turned ring and a pin have it, a box and a plate with a hole do not (R3-6: such a tool is turned by half
/// a turn about it when a merge fails for where its seam lies).
#[test]
fn the_axis_of_revolution_of_rings_and_not_of_boxes() {
    let ring = place(&prism(DVec3::ZERO, DVec3::Z, &[25.0, 21.0], 10.0), turns()[4]);
    let (p, d) = ring.axis_of_revolution().expect("a ring");
    let n = turns()[4] * DVec3::Z;
    assert!(d.cross(n).length() < 1e-9, "{d}");
    assert!(
        (p - DVec3::new(35.0, -20.0, 25.0)).cross(n).length() < 1e-6,
        "{p}"
    );
    assert!(Solid::cylinder(5.0, 20.0, DVec3::ZERO, DVec3::X)
        .unwrap()
        .axis_of_revolution()
        .is_some());
    let plate = Solid::cuboid(DVec3::new(-20.0, -20.0, 0.0), DVec3::new(20.0, 20.0, 5.0)).unwrap();
    assert!(plate.axis_of_revolution().is_none());
    let holed = plate
        .boolean(
            &Solid::cylinder(5.0, 9.0, DVec3::new(0.0, 0.0, -2.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    assert!(holed.axis_of_revolution().is_none());
}

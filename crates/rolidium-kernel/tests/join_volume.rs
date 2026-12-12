// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The check of the volume after a merge (`Solid::join`, D176): two bodies that overlap give the two less what they share, V(A) + V(B) - V(common), to 0.01 %, and such a
//! merge is taken (a sleeve over a tube with ribs, a body wholly inside another); two bodies that touch with a face give the sum. A cut says that nothing is left only when
//! the tool covers the body whole. The faces made along a helix are found from the shape alone (the advice of a failed calculation, D176).

use rolidium_kernel::{
    BooleanOp, DVec3, HelixDef, Joined, KernelError, LoftInput, Path, PathSource, Profile, ProfileSegment,
    Solid, SweepOptions, NOTHING_LEFT,
};

fn tube(outer: f64, inner: f64, h: f64, z0: f64) -> Solid {
    let o = Solid::cylinder(outer, h, DVec3::new(0.0, 0.0, z0), DVec3::Z).unwrap();
    let i = Solid::cylinder(inner, h + 2.0, DVec3::new(0.0, 0.0, z0 - 1.0), DVec3::Z).unwrap();
    o.boolean(&i, BooleanOp::Cut).unwrap().solid
}

/// A tube of radius 10 (wall 2, height 40) with four ribs 2 mm thick and 3 mm high along its whole length.
fn ribbed_tube() -> Solid {
    let mut t = tube(10.0, 8.0, 40.0, 0.0);
    for k in 0..4 {
        let a = k as f64 * std::f64::consts::FRAC_PI_2;
        // a rib from radius 9 (inside the wall) to 13
        let rib = Solid::cuboid(DVec3::new(9.0, -1.0, 0.0), DVec3::new(13.0, 1.0, 40.0)).unwrap();
        let rib = rib.moved(DVec3::ZERO, DVec3::ZERO, DVec3::Z, a).unwrap().solid;
        t = match t.join(&rib).unwrap() {
            Joined::One { result, .. } => result.solid,
            Joined::Separate(c) => panic!("the rib {k} did not join the tube: {c:?}"),
        };
    }
    t
}

fn joined_volume(a: &Solid, b: &Solid) -> f64 {
    match a.join(b).unwrap() {
        Joined::One { result, tolerance } => {
            assert!(tolerance.is_none(), "an overlap needs no tolerance");
            assert!(result.solid.is_valid());
            result.solid.volume().unwrap()
        }
        Joined::Separate(c) => panic!("the merge was not taken: {c:?}"),
    }
}

fn common_volume(a: &Solid, b: &Solid) -> f64 {
    a.boolean_pieces(b, BooleanOp::Common)
        .unwrap()
        .iter()
        .map(|p| p.volume().unwrap())
        .sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b.abs().max(1e-9)
}

#[test]
fn a_sleeve_over_a_part_of_a_tube_with_ribs_is_the_two_less_what_they_share() {
    let t = ribbed_tube();
    // a sleeve over the upper half: its bore (radius 12) goes through the ribs, so it shares a part of each rib, and its wall reaches above the tube
    let sleeve = tube(16.0, 12.0, 30.0, 25.0);
    let (va, vb, vc) = (
        t.volume().unwrap(),
        sleeve.volume().unwrap(),
        common_volume(&t, &sleeve),
    );
    assert!(vc > 1.0, "they overlap: {vc}");
    assert!(vc < 0.5 * vb, "only in part: {vc} of {vb}");
    let vr = joined_volume(&t, &sleeve);
    assert!(close(vr, va + vb - vc), "{vr} is not {va} + {vb} - {vc}");
    // the other way round the same
    let vr2 = joined_volume(&sleeve, &t);
    assert!(close(vr2, va + vb - vc), "{vr2}");
}

#[test]
fn a_body_wholly_inside_another_leaves_the_larger_one() {
    let big = Solid::cuboid(DVec3::ZERO, DVec3::splat(20.0)).unwrap();
    let small = Solid::cylinder(3.0, 8.0, DVec3::new(10.0, 10.0, 6.0), DVec3::Z).unwrap();
    let vr = joined_volume(&big, &small);
    assert!(close(vr, 8000.0), "{vr}");
    let vr2 = joined_volume(&small, &big);
    assert!(close(vr2, 8000.0), "{vr2}");
    // a tube in the ribbed tube: inside its wall from z 5 to 15
    let t = ribbed_tube();
    let inner = tube(9.8, 8.2, 10.0, 5.0);
    let vt = t.volume().unwrap();
    assert!(close(joined_volume(&t, &inner), vt));
}

#[test]
fn bodies_that_touch_with_a_face_and_share_nothing_give_the_sum() {
    let a = Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0)).unwrap();
    let b = Solid::cuboid(DVec3::new(10.0, 2.0, 2.0), DVec3::new(15.0, 8.0, 8.0)).unwrap();
    assert!(close(joined_volume(&a, &b), 1000.0 + 180.0));
    // a sleeve whose bore is the outside of the tube: they touch along the whole round face
    let t = tube(10.0, 8.0, 40.0, 0.0);
    let s = tube(14.0, 10.0, 20.0, 10.0);
    let (vt, vs) = (t.volume().unwrap(), s.volume().unwrap());
    assert!(close(joined_volume(&t, &s), vt + vs));
}

#[test]
fn a_cut_says_nothing_is_left_only_when_the_tool_covers_the_body_whole() {
    let small = Solid::cuboid(DVec3::splat(2.0), DVec3::splat(6.0)).unwrap();
    let big = Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0)).unwrap();
    match small.boolean(&big, BooleanOp::Cut) {
        Err(KernelError::InvalidBecause(m)) => assert_eq!(m, NOTHING_LEFT),
        o => panic!(
            "a cut by a body around it leaves nothing: {:?}",
            o.map(|r| r.solid.volume())
        ),
    }
    // the same box exactly: nothing is left as well
    let same = Solid::cuboid(DVec3::splat(2.0), DVec3::splat(6.0)).unwrap();
    assert!(
        matches!(small.boolean(&same, BooleanOp::Cut), Err(KernelError::InvalidBecause(m)) if m == NOTHING_LEFT)
    );
    // a tool that covers only a part: a result
    let part = Solid::cuboid(DVec3::new(4.0, 0.0, 0.0), DVec3::splat(10.0)).unwrap();
    let r = small.boolean(&part, BooleanOp::Cut).unwrap();
    assert!(close(r.solid.volume().unwrap(), 32.0));
}

/// A thread: a trapezoid 1.2 mm wide swept along a helix of radius 10, pitch 3, `turns` turns, round the axis Z.
fn thread(turns: f64) -> Solid {
    let helix = HelixDef {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        x_dir: DVec3::X,
        radius: 10.0,
        pitch: 3.0,
        turns,
        right: true,
        start_deg: 0.0,
        cone_deg: 0.0,
    };
    let path = Path::build(PathSource::Helix(helix)).unwrap();
    let pts = [[9.6, -0.6], [10.4, -0.1], [10.4, 0.1], [9.6, 0.6]];
    let seg = (0..4)
        .map(|i| ProfileSegment::Line {
            a: pts[i],
            b: pts[(i + 1) % 4],
        })
        .collect();
    let profile = Profile { loops: vec![seg] };
    let input = LoftInput::Profile {
        profile: &profile,
        origin: DVec3::ZERO,
        normal: DVec3::new(0.0, -1.0, 0.0),
        x_dir: DVec3::X,
    };
    Solid::sweep(&input, &path, &SweepOptions::default())
        .unwrap()
        .solid
}

#[test]
fn faces_made_along_a_helix_are_found_from_the_shape() {
    for turns in [1.0, 5.0] {
        let th = thread(turns);
        assert!(th.has_helix_faces(), "a thread of {turns} turns");
        // merged with its cylinder (a file keeps no record of how a body was made)
        let cyl = Solid::cylinder(10.0, 3.0 * turns + 4.0, DVec3::new(0.0, 0.0, -2.0), DVec3::Z).unwrap();
        let with = match cyl.join(&th).unwrap() {
            Joined::One { result, .. } => result.solid,
            Joined::Separate(c) => panic!("{c:?}"),
        };
        assert!(
            with.has_helix_faces(),
            "a cylinder with a thread of {turns} turns"
        );
    }
    // no helix: boxes, cylinders, a tube with ribs, a sphere-like round, a torus-like ring, a straight sweep
    assert!(!Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0))
        .unwrap()
        .has_helix_faces());
    assert!(!ribbed_tube().has_helix_faces());
    assert!(!tube(16.0, 12.0, 30.0, 25.0).has_helix_faces());
}

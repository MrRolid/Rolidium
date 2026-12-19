// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Thin parts along faces that nearly coincide (R3-3): the sliver a cut leaves between its wall and a wall of the body a hundredth of a millimetre off is found,
//! with its thickness; pieces of one wall, the two sides of a narrow gap, a body cut cleanly and a plain body are not thin parts. And what the check costs on a
//! body of about 200 faces.

use rolidium_kernel::{BooleanOp, DVec3, Solid};

/// A column whose lower wall is a cylinder with its axis 0.01 mm off the axis of the upper wall and of the bore (the body of the tests of R3-2).
fn column() -> Solid {
    let lower = Solid::cylinder(20.0, 30.0, DVec3::new(0.01, 0.0, 0.0), DVec3::Z).unwrap();
    let neck = Solid::cylinder(17.0, 7.0, DVec3::new(0.0, 0.0, 29.0), DVec3::Z).unwrap();
    let upper = Solid::cylinder(20.0, 25.0, DVec3::new(0.0, 0.0, 35.0), DVec3::Z).unwrap();
    let bore = Solid::cylinder(8.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    let s = lower.boolean(&neck, BooleanOp::Fuse).unwrap().solid;
    let s = s.boolean(&upper, BooleanOp::Fuse).unwrap().solid;
    s.boolean(&bore, BooleanOp::Cut).unwrap().solid
}

fn cut(s: &Solid, tool: &Solid) -> Solid {
    s.boolean(tool, BooleanOp::Cut).unwrap().solid
}

#[test]
fn the_sliver_of_a_cut_along_a_wall_off_the_axis_is_found() {
    let c = column();
    // the column has two walls 0.01 mm apart, both with the material inside: no thin part
    assert!(c.thin_parts(0.02).unwrap().is_empty());
    // a circle of radius 20 on the axis, cut 40 mm down from the top: the lower wall sticks out of it by up to 0.01 mm between z 20 and 30
    let tool = Solid::cylinder(20.0, 41.0, DVec3::new(0.0, 0.0, 20.0), DVec3::Z).unwrap();
    let r = cut(&c, &tool);
    let thin = r.thin_parts(0.02).unwrap();
    assert!(!thin.is_empty(), "the sliver is found");
    let t = thin.iter().map(|t| t.thickness).fold(0.0, f64::max);
    assert!((t - 0.01).abs() < 1e-4, "{t}");
    // a smaller tolerance than the sliver is thick does not find it
    assert!(r.thin_parts(0.005).unwrap().is_empty());
    // the same cut by a circle of radius 20.5 takes the wall whole: nothing thin is left
    let wide = Solid::cylinder(20.5, 41.0, DVec3::new(0.0, 0.0, 20.0), DVec3::Z).unwrap();
    assert!(cut(&c, &wide).thin_parts(0.02).unwrap().is_empty());
    // a small hole away from the walls leaves nothing thin either
    let hole = Solid::cylinder(3.0, 41.0, DVec3::new(12.0, 0.0, 20.0), DVec3::Z).unwrap();
    assert!(cut(&c, &hole).thin_parts(0.02).unwrap().is_empty());
}

#[test]
fn a_thin_skin_is_found_and_a_narrow_gap_is_not() {
    let block = Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap();
    // a pocket from the top that stops 0.015 mm above the bottom: a skin 0.015 mm thick
    let pocket = Solid::cuboid(DVec3::new(10.0, 10.0, 0.015), DVec3::new(30.0, 20.0, 25.0)).unwrap();
    let skin = cut(&block, &pocket);
    let thin = skin.thin_parts(0.02).unwrap();
    assert_eq!(thin.len(), 1, "{thin:?}");
    assert!((thin[0].thickness - 0.015).abs() < 1e-6, "{thin:?}");
    // a slot 0.015 mm wide through the block: the faces face each other across air, not a thin part
    let slot = Solid::cuboid(DVec3::new(20.0, -1.0, -1.0), DVec3::new(20.015, 31.0, 10.0)).unwrap();
    assert!(cut(&block, &slot).thin_parts(0.02).unwrap().is_empty());
    // a plain block and a cylinder have none
    assert!(block.thin_parts(0.02).unwrap().is_empty());
    assert!(Solid::cylinder(5.0, 10.0, DVec3::ZERO, DVec3::Z)
        .unwrap()
        .thin_parts(0.02)
        .unwrap()
        .is_empty());
}

/// A plate of 202 faces: 196 holes in a grid.
fn plate() -> Solid {
    let mut s = Solid::cuboid(DVec3::ZERO, DVec3::new(150.0, 150.0, 10.0)).unwrap();
    for i in 0..14 {
        for j in 0..14 {
            let h = Solid::cylinder(
                2.0,
                12.0,
                DVec3::new(10.0 + 10.0 * i as f64, 10.0 + 10.0 * j as f64, -1.0),
                DVec3::Z,
            )
            .unwrap();
            s = cut(&s, &h);
        }
    }
    s
}

/// What the check costs: on a plate of about 200 faces, against the cut that makes it look (printed; the check must stay a small part of the cut).
#[test]
fn the_check_is_cheap_next_to_a_cut() {
    let p = plate();
    assert!(p.face_count() >= 200, "{}", p.face_count());
    let tool = Solid::cuboid(DVec3::new(-1.0, 70.0, 5.0), DVec3::new(151.0, 73.0, 11.0)).unwrap();
    let t = std::time::Instant::now();
    let r = cut(&p, &tool);
    let cut_s = t.elapsed().as_secs_f64();
    let t = std::time::Instant::now();
    let n = 20;
    for _ in 0..n {
        assert!(r.thin_parts(0.02).unwrap().is_empty());
    }
    let check_s = t.elapsed().as_secs_f64() / n as f64;
    println!(
        "a plate of {} faces: the cut {:.1} ms, the check of thin parts {:.2} ms ({:.1} % of the cut)",
        r.face_count(),
        cut_s * 1e3,
        check_s * 1e3,
        100.0 * check_s / cut_s
    );
    // a generous bound for a debug build on a busy machine; the release numbers are in DECISIONS.md (R3-3)
    assert!(check_s < 0.5, "{check_s} s");
}

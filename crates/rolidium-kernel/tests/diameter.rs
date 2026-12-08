// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The diameter of a cylindrical face, larger and smaller, with the volume by the formula of the shape: the outside and the bore of a tube (the case of the report: a tube of 60 mm with a bore of 40 mm,
//! the outside to 100 mm: "the operation made an invalid body"), a solid cylinder, a through hole and a blind hole in a plate, a pin on a plate, a face with a chamfer or a round on its end, a round of a
//! corner of a plate (a part of a cylinder), bodies read from a STEP file, a cylinder pulled from a circle and one turned from a rectangle. And the changes that cannot be made, with the reason and the limit.

use rolidium_kernel::*;
use std::f64::consts::PI;

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} != {b} (tol {tol})");
}

/// The full cylindrical face with the radius `r` (a hole when `hole`).
fn cyl_face(s: &Solid, r: f64, hole: bool) -> FaceId {
    s.faces()
        .find(|f| {
            s.cylinder_info(*f)
                .ok()
                .flatten()
                .is_some_and(|c| (c.radius - r).abs() < 1e-6 && c.is_hole == hole)
        })
        .unwrap_or_else(|| {
            panic!(
                "no {} of radius {r}",
                if hole { "hole" } else { "outer cylinder" }
            )
        })
}

fn resized(s: &Solid, r: f64, hole: bool, diameter: f64) -> Solid {
    let out = s
        .set_cylinder_diameter(cyl_face(s, r, hole), diameter)
        .unwrap_or_else(|e| panic!("radius {r} to diameter {diameter}: {e}"))
        .solid;
    assert!(out.is_valid(), "radius {r} to diameter {diameter}: a valid solid");
    out
}

fn refusal(s: &Solid, r: f64, hole: bool, diameter: f64) -> String {
    match s.set_cylinder_diameter(cyl_face(s, r, hole), diameter) {
        Ok(_) => panic!("radius {r} to diameter {diameter} must be refused"),
        Err(e) => e.to_string(),
    }
}

fn tube(outer: f64, bore: f64, h: f64) -> Solid {
    let o = Solid::cylinder(outer / 2.0, h, DVec3::ZERO, DVec3::Z).unwrap();
    let b = Solid::cylinder(bore / 2.0, h + 2.0, DVec3::new(0.0, 0.0, -1.0), DVec3::Z).unwrap();
    o.boolean(&b, BooleanOp::Cut).unwrap().solid
}

fn plate() -> Solid {
    Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 10.0)).unwrap()
}

const PLATE: f64 = 60.0 * 40.0 * 10.0;

#[test]
fn the_outside_and_the_bore_of_a_tube() {
    // the tube of the report: 60 mm outside, a bore of 40 mm, 37 mm high, four faces
    let t = tube(60.0, 40.0, 37.0);
    assert_eq!(t.face_count(), 4);
    let v = |ro: f64, ri: f64| PI * (ro * ro - ri * ri) * 37.0;
    close(t.volume().unwrap(), v(30.0, 20.0), 1e-6);
    let info = t.cylinder_info(cyl_face(&t, 30.0, false)).unwrap().unwrap();
    assert!(
        !info.is_hole,
        "the outside of a tube is not a hole (its axis lies in the bore)"
    );
    close(
        resized(&t, 30.0, false, 100.0).volume().unwrap(),
        v(50.0, 20.0),
        1e-3,
    );
    close(
        resized(&t, 30.0, false, 45.0).volume().unwrap(),
        v(22.5, 20.0),
        1e-3,
    );
    close(
        resized(&t, 20.0, true, 50.0).volume().unwrap(),
        v(30.0, 25.0),
        1e-3,
    );
    close(
        resized(&t, 20.0, true, 20.0).volume().unwrap(),
        v(30.0, 10.0),
        1e-3,
    );
    // the result is a tube of four faces again
    assert_eq!(resized(&t, 30.0, false, 100.0).face_count(), 4);
    assert_eq!(resized(&t, 20.0, true, 20.0).face_count(), 4);
    // what cannot be: the reason and the limit
    let m = refusal(&t, 30.0, false, 40.0);
    assert!(m.contains("larger than the hole of 40 mm"), "{m}");
    let m = refusal(&t, 30.0, false, 25.0);
    assert!(m.contains("larger than the hole of 40 mm"), "{m}");
    let m = refusal(&t, 20.0, true, 60.0);
    assert!(m.contains("smaller than the outer diameter of 60 mm"), "{m}");
    let m = refusal(&t, 20.0, true, 80.0);
    assert!(m.contains("smaller than the outer diameter of 60 mm"), "{m}");
    close(t.volume().unwrap(), v(30.0, 20.0), 1e-9);
}

#[test]
fn a_solid_cylinder() {
    let c = Solid::cylinder(10.0, 20.0, DVec3::new(5.0, -3.0, 2.0), DVec3::X).unwrap();
    close(
        resized(&c, 10.0, false, 30.0).volume().unwrap(),
        PI * 225.0 * 20.0,
        1e-3,
    );
    close(
        resized(&c, 10.0, false, 10.0).volume().unwrap(),
        PI * 25.0 * 20.0,
        1e-3,
    );
    assert_eq!(resized(&c, 10.0, false, 30.0).face_count(), 3);
}

#[test]
fn a_through_hole_and_a_blind_hole_in_a_plate() {
    let through = Solid::cylinder(5.0, 30.0, DVec3::new(20.0, 20.0, -10.0), DVec3::Z).unwrap();
    let s = plate().boolean(&through, BooleanOp::Cut).unwrap().solid;
    close(
        resized(&s, 5.0, true, 14.0).volume().unwrap(),
        PLATE - PI * 49.0 * 10.0,
        1e-3,
    );
    close(
        resized(&s, 5.0, true, 6.0).volume().unwrap(),
        PLATE - PI * 9.0 * 10.0,
        1e-3,
    );
    let blind = Solid::cylinder(5.0, 16.0, DVec3::new(20.0, 20.0, 4.0), DVec3::Z).unwrap();
    let s = plate().boolean(&blind, BooleanOp::Cut).unwrap().solid;
    close(s.volume().unwrap(), PLATE - PI * 25.0 * 6.0, 1e-6);
    close(
        resized(&s, 5.0, true, 14.0).volume().unwrap(),
        PLATE - PI * 49.0 * 6.0,
        1e-3,
    );
    close(
        resized(&s, 5.0, true, 6.0).volume().unwrap(),
        PLATE - PI * 9.0 * 6.0,
        1e-3,
    );
    // a hole that would break out of the plate: the centre is 20 mm from the nearest side
    let m = refusal(&s, 5.0, true, 50.0);
    assert!(
        m.contains("break through") && m.contains("40 mm") || m.contains("39.99"),
        "{m}"
    );
}

#[test]
fn a_pin_on_a_plate_and_a_pin_next_to_another() {
    let pin = |x: f64| Solid::cylinder(4.0, 8.0, DVec3::new(x, 20.0, 10.0), DVec3::Z).unwrap();
    let s = plate().boolean(&pin(20.0), BooleanOp::Fuse).unwrap().solid;
    close(
        resized(&s, 4.0, false, 14.0).volume().unwrap(),
        PLATE + PI * 49.0 * 8.0,
        1e-3,
    );
    close(
        resized(&s, 4.0, false, 6.0).volume().unwrap(),
        PLATE + PI * 9.0 * 8.0,
        1e-3,
    );
    // a second pin 20 mm away: the first one may grow until it meets it (a radius of 16 mm)
    let two = s.boolean(&pin(40.0), BooleanOp::Fuse).unwrap().solid;
    let first = two
        .faces()
        .find(|f| {
            two.cylinder_info(*f)
                .ok()
                .flatten()
                .is_some_and(|c| (c.base.x - 20.0).abs() < 1e-6 && !c.is_hole)
        })
        .unwrap();
    close(
        two.set_cylinder_diameter(first, 20.0)
            .unwrap()
            .solid
            .volume()
            .unwrap(),
        PLATE + PI * (100.0 + 16.0) * 8.0,
        1e-3,
    );
    let m = two.set_cylinder_diameter(first, 40.0).unwrap_err().to_string();
    assert!(
        m.contains("run into what stands next to it") && (m.contains("32 mm") || m.contains("31.99")),
        "{m}"
    );
}

/// The volume that a chamfer `c` takes from the outer edge of a cylinder of radius `r`, and adds at the mouth of a hole of radius `r`.
fn chamfer_out(r: f64, c: f64) -> f64 {
    PI * (r * c * c - c * c * c / 3.0)
}
fn chamfer_in(r: f64, c: f64) -> f64 {
    PI * (r * c * c + c * c * c / 3.0)
}
/// The volume that a round `f` takes from the outer edge of a cylinder of radius `r` (the integral of the ring between the cylinder and the round, by Simpson's rule).
fn round_out(r: f64, f: f64) -> f64 {
    let n = 2000;
    let g = |z: f64| PI * (r * r - ((r - f) + (f * f - z * z).max(0.0).sqrt()).powi(2));
    let h = f / n as f64;
    let mut sum = g(0.0) + g(f);
    for i in 1..n {
        sum += g(i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

fn top_circle(s: &Solid, r: f64, z: f64) -> EdgeId {
    s.edges()
        .find(|e| {
            let i = s.edge_info(*e).unwrap();
            i.kind == EdgeKind::Circle && (i.radius - r).abs() < 1e-6 && (i.start.z - z).abs() < 1e-6
        })
        .unwrap()
}

#[test]
fn a_face_with_a_chamfer_or_a_round_on_its_end() {
    let pin = Solid::cylinder(6.0, 8.0, DVec3::new(20.0, 20.0, 10.0), DVec3::Z).unwrap();
    let s = plate().boolean(&pin, BooleanOp::Fuse).unwrap().solid;
    // a chamfer of 1 mm on the top edge of the pin
    let ch = s.chamfer(&[top_circle(&s, 6.0, 18.0)], 1.0).unwrap().solid;
    close(
        ch.volume().unwrap(),
        PLATE + PI * 36.0 * 8.0 - chamfer_out(6.0, 1.0),
        1e-3,
    );
    for d in [16.0, 9.0] {
        let r = d / 2.0;
        // the face of the pin is shorter by the chamfer: it is found by its radius
        let out = resized(&ch, 6.0, false, d);
        close(
            out.volume().unwrap(),
            PLATE + PI * r * r * 8.0 - chamfer_out(r, 1.0),
            2e-3,
        );
        assert_eq!(
            out.face_count(),
            ch.face_count(),
            "the chamfer is there again at {d} mm"
        );
    }
    // a round of 1.5 mm on the top edge of the pin
    let rd = s.fillet(&[top_circle(&s, 6.0, 18.0)], 1.5).unwrap().solid;
    close(
        rd.volume().unwrap(),
        PLATE + PI * 36.0 * 8.0 - round_out(6.0, 1.5),
        1e-2,
    );
    for d in [16.0, 9.0] {
        let r = d / 2.0;
        let out = resized(&rd, 6.0, false, d);
        close(
            out.volume().unwrap(),
            PLATE + PI * r * r * 8.0 - round_out(r, 1.5),
            1e-2,
        );
        assert_eq!(
            out.face_count(),
            rd.face_count(),
            "the round is there again at {d} mm"
        );
    }
    // a hole with a chamfer of 1 mm at its mouth
    let hole = Solid::cylinder(4.0, 30.0, DVec3::new(40.0, 20.0, -10.0), DVec3::Z).unwrap();
    let h = plate().boolean(&hole, BooleanOp::Cut).unwrap().solid;
    let hc = h.chamfer(&[top_circle(&h, 4.0, 10.0)], 1.0).unwrap().solid;
    close(
        hc.volume().unwrap(),
        PLATE - PI * 16.0 * 10.0 - chamfer_in(4.0, 1.0),
        1e-3,
    );
    for d in [12.0, 5.0] {
        let r = d / 2.0;
        let out = resized(&hc, 4.0, true, d);
        close(
            out.volume().unwrap(),
            PLATE - PI * r * r * 10.0 - chamfer_in(r, 1.0),
            2e-3,
        );
        assert_eq!(
            out.face_count(),
            hc.face_count(),
            "the chamfer of the hole is there again at {d} mm"
        );
    }
}

#[test]
fn a_round_of_a_corner_of_a_plate() {
    let p = plate();
    // the vertical edge at the corner (0, 0)
    let edge = p
        .edges()
        .find(|e| {
            let i = p.edge_info(*e).unwrap();
            i.start.x.abs() < 1e-9 && i.start.y.abs() < 1e-9 && i.end.x.abs() < 1e-9 && i.end.y.abs() < 1e-9
        })
        .unwrap();
    let r5 = p.fillet(&[edge], 5.0).unwrap().solid;
    let v = |r: f64| PLATE - (1.0 - PI / 4.0) * r * r * 10.0;
    close(r5.volume().unwrap(), v(5.0), 1e-3);
    let arc = r5
        .faces()
        .find(|f| r5.face_info(*f).unwrap().kind == FaceKind::Cylinder)
        .unwrap();
    assert!(r5.cylinder_info(arc).unwrap().is_none(), "a part of a cylinder");
    let r8 = r5.set_cylinder_diameter(arc, 16.0).unwrap().solid;
    close(r8.volume().unwrap(), v(8.0), 1e-3);
    let r3 = r5.set_cylinder_diameter(arc, 6.0).unwrap().solid;
    close(r3.volume().unwrap(), v(3.0), 1e-3);
    assert!(r8.is_valid() && r3.is_valid());
    // a round larger than the plate is wide says why it cannot be
    let m = r5.set_cylinder_diameter(arc, 200.0).unwrap_err().to_string();
    assert!(m.contains("The round cannot have the radius 100 mm here"), "{m}");
}

#[test]
fn a_part_of_a_cylinder_that_is_no_round_says_why() {
    // a plate with one end made a half cylinder: the arc is fixed by the two sides
    let end = Solid::cylinder(20.0, 10.0, DVec3::new(60.0, 20.0, 0.0), DVec3::Z).unwrap();
    let s = plate().boolean(&end, BooleanOp::Fuse).unwrap().solid;
    let arc = s
        .faces()
        .find(|f| s.face_info(*f).unwrap().kind == FaceKind::Cylinder)
        .unwrap();
    let m = s.set_cylinder_diameter(arc, 30.0).unwrap_err().to_string();
    assert!(m.contains("only a part of a cylinder of 40 mm"), "{m}");
}

#[test]
fn a_hole_and_a_pin_of_a_body_read_from_a_step_file() {
    let pin = Solid::cylinder(4.0, 8.0, DVec3::new(15.0, 20.0, 10.0), DVec3::Z).unwrap();
    let hole = Solid::cylinder(5.0, 30.0, DVec3::new(40.0, 20.0, -10.0), DVec3::Z).unwrap();
    let made = plate()
        .boolean(&pin, BooleanOp::Fuse)
        .unwrap()
        .solid
        .boolean(&hole, BooleanOp::Cut)
        .unwrap()
        .solid;
    let s = Solid::read_step(&made.write_step().unwrap()).unwrap();
    let base = PLATE + PI * 16.0 * 8.0 - PI * 25.0 * 10.0;
    close(s.volume().unwrap(), base, 1e-3);
    close(
        resized(&s, 5.0, true, 14.0).volume().unwrap(),
        base - PI * (49.0 - 25.0) * 10.0,
        1e-3,
    );
    close(
        resized(&s, 5.0, true, 6.0).volume().unwrap(),
        base + PI * (25.0 - 9.0) * 10.0,
        1e-3,
    );
    close(
        resized(&s, 4.0, false, 12.0).volume().unwrap(),
        base + PI * (36.0 - 16.0) * 8.0,
        1e-3,
    );
    close(
        resized(&s, 4.0, false, 5.0).volume().unwrap(),
        base - PI * (16.0 - 6.25) * 8.0,
        1e-3,
    );
}

#[test]
fn a_cylinder_pulled_from_a_circle_and_one_turned_from_a_rectangle() {
    let circle = Profile {
        loops: vec![vec![ProfileSegment::Circle {
            center: [0.0, 0.0],
            radius: 8.0,
        }]],
    };
    let pulled =
        Solid::extrude_profile(&circle, DVec3::new(1.0, 2.0, 3.0), DVec3::Z, DVec3::X, 25.0).unwrap();
    close(pulled.volume().unwrap(), PI * 64.0 * 25.0, 1e-6);
    close(
        resized(&pulled, 8.0, false, 24.0).volume().unwrap(),
        PI * 144.0 * 25.0,
        1e-3,
    );
    close(
        resized(&pulled, 8.0, false, 10.0).volume().unwrap(),
        PI * 25.0 * 25.0,
        1e-3,
    );
    // a rectangle 8 x 25 in the plane XZ, turned round the axis Z: a cylinder of radius 8
    let line = |a: [f64; 2], b: [f64; 2]| ProfileSegment::Line { a, b };
    let rect = Profile {
        loops: vec![vec![
            line([0.0, 0.0], [8.0, 0.0]),
            line([8.0, 0.0], [8.0, 25.0]),
            line([8.0, 25.0], [0.0, 25.0]),
            line([0.0, 25.0], [0.0, 0.0]),
        ]],
    };
    let turned = Solid::revolve_profile(
        &rect,
        DVec3::ZERO,
        -DVec3::Y,
        DVec3::X,
        DVec3::ZERO,
        DVec3::Z,
        std::f64::consts::TAU,
    )
    .unwrap();
    close(turned.volume().unwrap(), PI * 64.0 * 25.0, 1e-3);
    close(
        resized(&turned, 8.0, false, 24.0).volume().unwrap(),
        PI * 144.0 * 25.0,
        1e-3,
    );
    close(
        resized(&turned, 8.0, false, 10.0).volume().unwrap(),
        PI * 25.0 * 25.0,
        1e-3,
    );
    // a ring turned from a rectangle away from the axis: its outside and its bore
    let ring = Profile {
        loops: vec![vec![
            line([10.0, 0.0], [16.0, 0.0]),
            line([16.0, 0.0], [16.0, 12.0]),
            line([16.0, 12.0], [10.0, 12.0]),
            line([10.0, 12.0], [10.0, 0.0]),
        ]],
    };
    let r = Solid::revolve_profile(
        &ring,
        DVec3::ZERO,
        -DVec3::Y,
        DVec3::X,
        DVec3::ZERO,
        DVec3::Z,
        std::f64::consts::TAU,
    )
    .unwrap();
    close(
        resized(&r, 16.0, false, 40.0).volume().unwrap(),
        PI * (400.0 - 100.0) * 12.0,
        1e-3,
    );
    close(
        resized(&r, 10.0, true, 12.0).volume().unwrap(),
        PI * (256.0 - 36.0) * 12.0,
        1e-3,
    );
}

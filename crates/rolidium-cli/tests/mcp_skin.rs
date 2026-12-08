// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `loft_sections` with guide curves, round ends and a wall (D161). The fuselage of the test has 15 sections; its back has a hump (a canopy) between the sections that the
//! sections alone do not describe, and its belly a curve of its own. With the two guide curves the surface follows both within 1 mm; without them it does not follow the hump.

use rolidium_cli::mcp::Server;
use rolidium_doc::rolidium_sketch::DVec2;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

/// The back, the belly and the half width of the fuselage at `x` (0 to 1400).
fn back(x: f64) -> f64 {
    let t = x / 1400.0;
    60.0 * (std::f64::consts::PI * t).sin().powf(0.6) + 45.0 * (-((x - 430.0) / 70.0).powi(2)).exp() + 12.0
}

fn belly(x: f64) -> f64 {
    let t = x / 1400.0;
    -(50.0 * (std::f64::consts::PI * t).sin().powf(0.8) + 18.0 * (-((x - 800.0) / 90.0).powi(2)).exp() + 10.0)
}

fn half_width(x: f64) -> f64 {
    let t = x / 1400.0;
    70.0 * (std::f64::consts::PI * t).sin().powf(0.7) + 9.0
}

/// A section: 24 points from the top round the side to the belly and back.
fn section(x: f64) -> Vec<f64> {
    let (zt, zb, w) = (back(x), belly(x), half_width(x));
    let (zc, h) = ((zt + zb) / 2.0, (zt - zb) / 2.0);
    (0..24)
        .flat_map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 24.0;
            // a superellipse of the exponent 2.5
            let p = |v: f64| v.signum() * v.abs().powf(0.8);
            [w * p(a.sin()), zc + h * p(a.cos())]
        })
        .collect()
}

fn sections() -> Vec<Value> {
    (0..15)
        .map(|k| json!({"at": k as f64 * 100.0, "points": section(k as f64 * 100.0)}))
        .collect()
}

fn guide(f: fn(f64) -> f64) -> Vec<f64> {
    (0..=140)
        .flat_map(|k| [k as f64 * 10.0, 0.0, f(k as f64 * 10.0)])
        .collect()
}

/// How far the surface of the last body is from the curve `f` in the plane of symmetry, at most.
fn off(s: &Server, f: fn(f64) -> f64) -> f64 {
    let pts: Vec<glam::DVec3> = (0..=280)
        .map(|k| glam::DVec3::new(k as f64 * 5.0, 0.0, f(k as f64 * 5.0)))
        .collect();
    s.runner
        .doc
        .bodies()
        .last()
        .unwrap()
        .solid
        .surface_distances(&pts)
        .unwrap()
        .into_iter()
        .fold(0.0, f64::max)
}

/// The same fuselage through the same sections with no guide: added to the document as a body.
fn plain(s: &mut Server) {
    use rolidium_cli::skin_cmd::{skin, SkinInput};
    let input = SkinInput {
        axis: 0,
        sections: (0..15)
            .map(|k| {
                (
                    k as f64 * 100.0,
                    section(k as f64 * 100.0)
                        .chunks(2)
                        .map(|c| glam::DVec2::new(c[0], c[1]))
                        .collect(),
                )
            })
            .collect(),
        guides: vec![],
        nose: None,
        tail: None,
        wall: None,
    };
    let made = skin(&input).unwrap();
    s.runner
        .doc
        .apply(rolidium_doc::Command::AddNamedSolids {
            solids: vec![(made.solid, "Plain".into())],
        })
        .unwrap();
}

#[test]
fn a_fuselage_of_fifteen_sections_follows_its_two_guides_within_a_millimetre() {
    let mut s = Server::new(None, Duration::from_secs(600)).unwrap();
    // without the guides: the hump of the back between the sections is missed
    plain(&mut s);
    let (plain_back, plain_belly) = (off(&s, back), off(&s, belly));
    // with the guides
    let t0 = std::time::Instant::now();
    let text = ok(
        &mut s,
        "loft_sections",
        json!({"axis": "x", "sections": sections(), "guide1": guide(back), "guide2": guide(belly), "name": "Fuselage"}),
    );
    println!("{text}\n({:.1} s)", t0.elapsed().as_secs_f64());
    assert!(
        text.contains("guide 1: leads point 1 of the sections")
            && text.contains("guide 2: leads point 13 of the sections"),
        "{text}"
    );
    let (with_back, with_belly) = (off(&s, back), off(&s, belly));
    println!("the back: {plain_back:.3} mm without the guide, {with_back:.3} mm with it; the belly: {plain_belly:.3} and {with_belly:.3} mm");
    assert!(
        with_back <= 1.0 && with_belly <= 1.0,
        "within 1 mm of the guides: {with_back} {with_belly}"
    );
    assert!(
        plain_back > 2.0 * with_back.max(0.05),
        "the guide is what makes the back right: {plain_back} without, {with_back} with"
    );
    let b = s.runner.doc.bodies().last().unwrap();
    assert_eq!(b.name, "Fuselage");
    assert_eq!(
        b.solid.face_count(),
        3,
        "one smooth face along the body and two flat ends"
    );
    // the given sections stay where they are: their sides are on the surface
    let side: Vec<glam::DVec3> = (0..15)
        .map(|k| {
            glam::DVec3::new(
                k as f64 * 100.0,
                half_width(k as f64 * 100.0),
                (back(k as f64 * 100.0) + belly(k as f64 * 100.0)) / 2.0,
            )
        })
        .collect();
    let far = b
        .solid
        .surface_distances(&side)
        .unwrap()
        .into_iter()
        .fold(0.0, f64::max);
    assert!(
        far < 0.05,
        "the sides of the given sections are on the surface: {far}"
    );
}

#[test]
fn round_ends_and_a_wall() {
    let mut s = Server::new(None, Duration::from_secs(600)).unwrap();
    // a tube of circles with a round nose and a round tail: the ends of an ellipsoid
    let ring = |r: f64| -> Vec<f64> {
        (0..16)
            .flat_map(|i| {
                let p = DVec2::from_angle(i as f64 * std::f64::consts::TAU / 16.0) * r;
                [p.x, p.y]
            })
            .collect()
    };
    let rows: Vec<Value> = (0..5)
        .map(|k| json!({"at": k as f64 * 50.0, "points": ring(30.0)}))
        .collect();
    let text = ok(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": rows, "nose": 40.0, "tail": 60.0}),
    );
    let b = s.runner.doc.bodies().last().unwrap().solid.clone();
    let p = b.props().unwrap();
    assert!(
        (p.min.z + 40.0).abs() < 0.02 && (p.max.z - 260.0).abs() < 0.02,
        "{text}: {} to {}",
        p.min.z,
        p.max.z
    );
    assert_eq!(b.face_count(), 1, "one face, closed in two round ends");
    // a cylinder and two halves of ellipsoids: pi r^2 (200 + 2/3 (40 + 60))
    let exact = std::f64::consts::PI * 900.0 * (200.0 + 100.0 * 2.0 / 3.0);
    assert!(
        (p.volume - exact).abs() < exact * 0.01,
        "{} against {exact}",
        p.volume
    );

    // a skin: the same tube with flat ends and a wall of 2 mm inwards
    let text = ok(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": rows, "wall": 2.0, "name": "Skin"}),
    );
    assert!(text.contains("a wall of 2 mm inside"), "{text}");
    let b = s.runner.doc.bodies().last().unwrap().solid.clone();
    let exact = std::f64::consts::PI * (900.0 - 784.0) * 200.0;
    let v = b.volume().unwrap();
    assert!((v - exact).abs() < exact * 0.01, "{v} against {exact}");
    assert_eq!(
        b.face_count(),
        4,
        "the outer and the inner wall and two flat rings"
    );
    // outwards
    ok(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": rows, "wall": -2.0}),
    );
    let v = s.runner.doc.bodies().last().unwrap().solid.volume().unwrap();
    let exact = std::f64::consts::PI * (1024.0 - 900.0) * 200.0;
    assert!((v - exact).abs() < exact * 0.01, "{v} against {exact}");
    // a closed skin: round ends and a wall
    ok(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": rows, "wall": 2.0, "nose": 40.0, "tail": 40.0}),
    );
    let b = s.runner.doc.bodies().last().unwrap().solid.clone();
    assert_eq!(b.face_count(), 2, "the outside and the inside");
    let whole = std::f64::consts::PI * 900.0 * (200.0 + 80.0 * 2.0 / 3.0);
    let hollow = std::f64::consts::PI * 784.0 * (200.0 + 76.0 * 2.0 / 3.0);
    let v = b.volume().unwrap();
    // (the difference of two large volumes, each right to some thousandths)
    assert!(
        (v - (whole - hollow)).abs() < whole * 0.012,
        "{v} against {}",
        whole - hollow
    );

    // refused in words
    let bad = |s: &mut Server, args: Value| -> String {
        match s.call_tool("loft_sections", &args) {
            Ok(r) => {
                assert!(r.is_error, "{}", r.text);
                r.text
            }
            Err(e) => e,
        }
    };
    let n0 = s.runner.doc.bodies().len();
    let mut uneven = rows.clone();
    uneven[2] = json!({"at": 100.0, "points": ring(30.0)[..24].to_vec()});
    let e = bad(&mut s, json!({"axis": "z", "sections": uneven, "nose": 10.0}));
    assert!(e.contains("same number of points"), "{e}");
    let e = bad(&mut s, json!({"axis": "z", "sections": rows, "wall": 40.0}));
    assert!(e.contains("wall"), "{e}");
    let e = bad(
        &mut s,
        json!({"axis": "z", "sections": rows, "guide1": [0.0, 30.0, 0.0, 0.0, 30.0, 0.0]}),
    );
    assert!(e.contains("without turning back"), "{e}");
    assert_eq!(
        s.runner.doc.bodies().len(),
        n0,
        "a refused call leaves the model as it was"
    );
}

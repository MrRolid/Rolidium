// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The curves of a sketch that are given by a formula or by a table (D160): the ellipse, the superellipse, the wing profile of the four-digit and the five-digit series, a profile from a file of
//! coordinates and the offset. The numbers they are checked against are the ones of the formulas: the area of an ellipse and of a superellipse (with the gamma function), the area
//! of the symmetric profile (0.68504 t c^2 for the classic formula), the offset of a circle and of a rectangle.

use rolidium_cli::curves_cmd::{profile_points, Naca4};
use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

fn err(s: &mut Server, tool: &str, args: Value) -> String {
    match s.call_tool(tool, &args) {
        Ok(r) => {
            assert!(r.is_error, "{tool} should be refused: {}", r.text);
            r.text
        }
        Err(e) => e,
    }
}

/// The area of the only (or the largest) region of the current sketch, from a pull by 1 mm, and the number of faces of the body.
fn pulled(s: &mut Server) -> (f64, usize) {
    // the label of the first region of the list
    let list = ok(s, "list_regions", json!({}));
    let label: u64 = list
        .split("region ")
        .nth(1)
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or_else(|| panic!("{list}"));
    ok(
        s,
        "pull_region",
        json!({"region": label, "distance": 1.0, "mode": "new"}),
    );
    let b = s.runner.doc.bodies().last().unwrap();
    (b.solid.volume().unwrap(), b.solid.face_count())
}

fn gamma(x: f64) -> f64 {
    // the approximation of Lanczos (g = 7, nine coefficients), good to many more digits than the test asks for
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let x = x - 1.0;
    let t = x + 7.5;
    let mut a = C[0];
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    (2.0 * std::f64::consts::PI).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

#[test]
fn an_ellipse_and_a_superellipse_have_the_area_of_the_formula_and_one_wall() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_ellipse",
        json!({"rx": 30.0, "ry": 12.0, "center": [5.0, -3.0], "angle": 25.0}),
    );
    let (area, faces) = pulled(&mut s);
    let exact = std::f64::consts::PI * 30.0 * 12.0;
    assert_eq!(faces, 3, "one wall and two ends");
    assert!((area - exact).abs() < exact * 1e-4, "{area} against {exact}");
    for e in [1.5, 2.5, 4.0, 8.0] {
        ok(&mut s, "start_sketch", json!({"on": "xy"}));
        ok(
            &mut s,
            "sketch_superellipse",
            json!({"rx": 30.0, "ry": 20.0, "exponent": e}),
        );
        let (area, faces) = pulled(&mut s);
        let exact = 4.0 * 30.0 * 20.0 * gamma(1.0 + 1.0 / e).powi(2) / gamma(1.0 + 2.0 / e);
        assert!(
            (area - exact).abs() < exact * 2e-3,
            "exponent {e}: {area} against {exact}"
        );
        assert!(faces <= 3 + 8, "exponent {e}: {faces} faces");
        println!("superellipse exponent {e}: area {area:.3} (formula {exact:.3}), {faces} faces");
    }
    let e = err(
        &mut s,
        "sketch_superellipse",
        json!({"rx": 30.0, "ry": 20.0, "exponent": 0.5}),
    );
    assert!(e.contains("1.2"), "{e}");
}

#[test]
fn the_profile_of_four_digits_follows_the_formulas() {
    // the numbers of the formulas themselves
    let n = Naca4::from_code("0012").unwrap();
    // the largest thickness is 12 % and lies at 30 % of the chord
    let (u, l) = n.at(0.3);
    assert!((u.y - l.y - 0.12).abs() < 2e-4, "{}", u.y - l.y);
    assert!(
        n.half_thickness(1.0).abs() < 1e-12,
        "the closed trailing edge is a point"
    );
    let open = Naca4 { closed: false, ..n };
    assert!(
        (open.half_thickness(1.0) - 0.00126).abs() < 1e-5,
        "the classic formula leaves 0.126 % of half thickness"
    );
    let c = Naca4::from_code("2412").unwrap();
    assert!(
        (c.mean_line(0.4).0 - 0.02).abs() < 1e-12 && c.mean_line(0.4).1.abs() < 1e-12,
        "the camber 2 % at 40 %"
    );
    assert!(c.mean_line(0.0).0.abs() < 1e-12 && c.mean_line(1.0).0.abs() < 1e-12);
    assert!(Naca4::from_code("24x2").is_err() && Naca4::from_code("241").is_err());

    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    // the symmetric profile with the classic trailing edge: the area is 0.68504 t c^2 (the integral of the formula of the thickness)
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(
        &mut s,
        "sketch_naca",
        json!({"code": "0012", "chord": 200.0, "open_trailing_edge": true, "points": 60}),
    );
    assert!(t.contains("closed by a line"), "{t}");
    let (area, faces) = pulled(&mut s);
    let exact = 0.685_04 * 0.12 * 200.0 * 200.0;
    assert!((area - exact).abs() < exact * 2e-3, "{area} against {exact}");
    assert_eq!(
        faces, 5,
        "the upper and the lower side (parted at the nose), the flat trailing edge and two ends"
    );
    // the profile with a camber and a closed trailing edge: one face round it, the size of the formula
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(
        &mut s,
        "sketch_naca",
        json!({"code": "2412", "chord": 150.0, "at": [10.0, 5.0]}),
    );
    assert!(t.contains("closed to a point"), "{t}");
    let (_, faces) = pulled(&mut s);
    assert_eq!(
        faces, 4,
        "the upper and the lower side (one face each, parted at the nose) and two ends"
    );
    let b = s.runner.doc.bodies().last().unwrap().solid.props().unwrap();
    assert!(
        (b.min.x - 10.0).abs() < 0.05 && (b.max.x - 160.0).abs() < 1e-6,
        "the chord runs from the nose at x = 10: {} to {}",
        b.min.x,
        b.max.x
    );
    let thickness = b.max.y - b.min.y;
    assert!(
        (thickness - 0.12 * 150.0).abs() < 0.35,
        "about 12 % of the chord: {thickness}"
    );
    // thickness, camber and its place as numbers that are not whole
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(
        &mut s,
        "sketch_naca",
        json!({"thickness": 9.5, "camber": 3.2, "camber_position": 35.0, "chord": 100.0, "angle": 4.0}),
    );
    assert!(t.contains("9.5") && t.contains("3.2"), "{t}");
    pulled(&mut s);
    // refused in words
    let e = err(&mut s, "sketch_naca", json!({"chord": 100.0}));
    assert!(e.contains("code") && e.contains("thickness"), "{e}");
    let e = err(&mut s, "sketch_naca", json!({"code": "26012", "chord": 100.0}));
    assert!(
        e.contains("four digits") && e.contains("five digits LPQXX"),
        "{e}"
    );
}

/// The five-digit series (D170): the points of 23012 (plain mean line) and 23112 (reflexed) against the numbers worked out by hand from the formulas of the literature
/// (the cubic mean line with m = 0.2025, k1 = 15.957 and m = 0.2170, k1 = 15.793, k2/k1 = 0.00677; the thickness of the classic formula laid off square to the mean line).
#[test]
fn the_profile_of_five_digits_follows_the_formulas() {
    type Row = (f64, [f64; 2], [f64; 2]);
    let table: [(&str, [Row; 5]); 2] = [
        (
            "23012",
            [
                (
                    0.05,
                    [0.044265405474, 0.046628787719],
                    [0.055734594526, -0.023533693874],
                ),
                (
                    0.15,
                    [0.150004977630, 0.071838048989],
                    [0.149995022370, -0.035065154956],
                ),
                (
                    0.3,
                    [0.301325090108, 0.075461341898],
                    [0.298674909892, -0.044543931346],
                ),
                (
                    0.6,
                    [0.601007522596, 0.054456112890],
                    [0.598992477404, -0.036789021147],
                ),
                (
                    0.9,
                    [0.900319633990, 0.016682030236],
                    [0.899680366010, -0.012265257300],
                ),
            ],
        ),
        (
            "23112",
            [
                (
                    0.05,
                    [0.043541168103, 0.047819701177],
                    [0.056458831897, -0.022090599087],
                ),
                (
                    0.15,
                    [0.150000174827, 0.074238647840],
                    [0.149999825173, -0.032664556568],
                ),
                (
                    0.3,
                    [0.302104253901, 0.076251660831],
                    [0.297895746099, -0.043709072427],
                ),
                (
                    0.6,
                    [0.601259410048, 0.052243364114],
                    [0.598740589952, -0.038989253067],
                ),
                (
                    0.9,
                    [0.900152182602, 0.015144674160],
                    [0.899847817398, -0.013808071497],
                ),
            ],
        ),
    ];
    for (code, rows) in table {
        let n = Naca4 {
            closed: false,
            ..Naca4::from_code(code).unwrap()
        };
        let f = n.five.expect("a profile of five digits");
        assert!(
            (f.lift - 0.3).abs() < 1e-12 && (f.position - 0.15).abs() < 1e-12,
            "{code}: {f:?}"
        );
        assert_eq!(f.reflex, code == "23112");
        for (x, up, lo) in rows {
            let (u, l) = n.at(x);
            for (got, want) in [(u.x, up[0]), (u.y, up[1]), (l.x, lo[0]), (l.y, lo[1])] {
                assert!((got - want).abs() < 1e-9, "{code} at {x}: {got} against {want}");
            }
        }
        // the mean line starts and ends on the chord, the largest camber lies at 15 % of the chord
        assert!(
            n.mean_line(0.0).0.abs() < 1e-12 && n.mean_line(1.0).0.abs() < 1e-12,
            "{code}"
        );
        let top = (0..=10000)
            .map(|i| i as f64 / 10000.0)
            .max_by(|a, b| n.mean_line(*a).0.total_cmp(&n.mean_line(*b).0))
            .unwrap();
        assert!((top - 0.15).abs() < 2e-3, "{code}: the largest camber at {top}");
    }
    // the largest camber of 23012 is 1.84 % of the chord; the design lift coefficient scales the mean line (43012: 0.6, twice the camber)
    let a = Naca4::from_code("23012").unwrap();
    assert!((a.mean_line(0.15).0 - 0.018386).abs() < 2e-6);
    let b = Naca4::from_code("43012").unwrap();
    assert!((b.mean_line(0.3).0 - 2.0 * a.mean_line(0.3).0).abs() < 1e-12);
    // the reflexed mean line bends up behind its largest camber: its slope at the trailing edge is smaller (less steep) than that of the plain one
    let r = Naca4::from_code("23112").unwrap();
    assert!(
        r.mean_line(0.99).1 > a.mean_line(0.99).1,
        "{} {}",
        r.mean_line(0.99).1,
        a.mean_line(0.99).1
    );
    // what does not belong to the series
    for bad in ["03012", "26012", "21112", "23212", "230120", "23O12"] {
        let e = Naca4::from_code(bad).unwrap_err();
        assert!(e.contains("five digits LPQXX"), "{bad}: {e}");
    }
    assert!(
        Naca4::from_code("2312").is_ok() && Naca4::from_code("2012").is_err(),
        "four digits: a camber needs its place"
    );

    // drawn through the MCP: the chord, the nose and one face on each side
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(&mut s, "sketch_naca", json!({"code": "23112", "chord": 120.0}));
    assert!(t.contains("five-digit") && t.contains("reflexed"), "{t}");
    let (_, faces) = pulled(&mut s);
    assert_eq!(faces, 4, "the upper and the lower side and two ends");
    let p = s.runner.doc.bodies().last().unwrap().solid.props().unwrap();
    // the lower side round the nose lies a little ahead of it (the thickness is laid off square to the mean line, which rises steeply there)
    assert!(
        p.min.x.abs() < 0.15 && (p.max.x - 120.0).abs() < 1e-6,
        "{} {}",
        p.min.x,
        p.max.x
    );
}

#[test]
fn a_profile_from_a_file_of_coordinates_in_both_usual_orders() {
    let n = Naca4 {
        closed: false,
        ..Naca4::from_code("4415").unwrap()
    };
    let run = n.outline(30);
    // one run, with a title
    let mut one = String::from("MY PROFILE 15 %\n");
    for p in &run {
        one.push_str(&format!("  {:.6}  {:.6}\n", p.x, p.y));
    }
    // two blocks after the counts, each from the nose
    let upper: Vec<_> = run[..31].iter().rev().collect();
    let lower: Vec<_> = run[30..].iter().collect();
    let mut two = format!("my profile\n {}.  {}.\n\n", upper.len(), lower.len());
    for p in upper.iter() {
        two.push_str(&format!("{:.6} {:.6}\n", p.x, p.y));
    }
    two.push('\n');
    for p in lower.iter() {
        two.push_str(&format!("{:.6} {:.6}\n", p.x, p.y));
    }
    let a = profile_points(&one).unwrap();
    let b = profile_points(&two).unwrap();
    assert_eq!(a.len(), run.len());
    assert_eq!(a.len(), b.len(), "the two orders give the same run");
    for (p, q) in a.iter().zip(&b) {
        assert!(p.distance(*q) < 1e-9);
    }
    assert!(profile_points("title\n1 2\n").is_err());

    let dir = std::env::temp_dir().join(format!("rolidium-profile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("one.dat"), &one).unwrap();
    std::fs::write(dir.join("two.dat"), &two).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(120)).unwrap();
    let mut areas = Vec::new();
    for f in ["one.dat", "two.dat"] {
        ok(&mut s, "start_sketch", json!({"on": "xy"}));
        let t = ok(&mut s, "sketch_profile_file", json!({"path": f, "chord": 180.0}));
        assert!(t.contains("61 points") && t.contains("chord 180"), "{t}");
        let (area, faces) = pulled(&mut s);
        assert_eq!(faces, 5);
        areas.push(area);
    }
    assert!((areas[0] - areas[1]).abs() < 1e-6, "{areas:?}");
    // and it is the profile of the formulas at this chord
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_naca",
        json!({"code": "4415", "chord": 180.0, "points": 30, "open_trailing_edge": true}),
    );
    let (area, _) = pulled(&mut s);
    // (the chord of a file is the extent of its points along x; the nose of a profile with a camber reaches a hair in front of x = 0)
    assert!(
        (area - areas[0]).abs() < area * 1e-3,
        "{area} against {}",
        areas[0]
    );
    let e = err(
        &mut s,
        "sketch_profile_file",
        json!({"path": "none.dat", "chord": 100.0}),
    );
    assert!(e.contains("none.dat"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_offset_of_an_outline_and_of_an_open_curve() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    // a circle of smooth arcs (an ellipse with equal axes) and its offset inwards: a ring
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_ellipse", json!({"rx": 20.0, "ry": 20.0}));
    let t = ok(&mut s, "sketch_offset", json!({"distance": -2.0}));
    assert!(t.contains("the outline by -2 mm"), "{t}");
    let regions = ok(&mut s, "list_regions", json!({}));
    assert_eq!(
        regions.lines().filter(|l| l.contains("region")).count(),
        2,
        "{regions}"
    );
    // the ring is the region with the hole
    let sk = s.runner.doc.sketches().last().unwrap().sketch.regions();
    let ring = sk.iter().position(|r| !r.holes.is_empty()).unwrap();
    let exact = std::f64::consts::PI * (400.0 - 324.0);
    assert!(
        (sk[ring].area() - exact).abs() < exact * 1e-3,
        "{} against {exact}",
        sk[ring].area()
    );
    // (the ring is the first region of the list)
    let label: u64 = regions
        .split("region ")
        .nth(1)
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap();
    assert!(regions.lines().next().unwrap().contains("1 hole"), "{regions}");
    ok(
        &mut s,
        "pull_region",
        json!({"region": label, "distance": 5.0, "mode": "new"}),
    );
    assert_eq!(
        s.runner.doc.bodies().last().unwrap().solid.face_count(),
        4,
        "a tube: two walls and two ends"
    );
    // a rectangle outwards: the corners are rounded with the distance
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 20.0}),
    );
    ok(&mut s, "sketch_offset", json!({"distance": 3.0}));
    let sk = s.runner.doc.sketches().last().unwrap().sketch.regions();
    let whole: f64 = sk.iter().map(|r| r.area()).sum();
    let exact = 800.0 + 2.0 * 3.0 * (40.0 + 20.0) + std::f64::consts::PI * 9.0;
    assert!((whole - exact).abs() < 1e-6, "{whole} against {exact}");
    // inwards: the corners stay sharp
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 20.0}),
    );
    ok(&mut s, "sketch_offset", json!({"distance": -3.0}));
    let sk = s.runner.doc.sketches().last().unwrap().sketch.regions();
    let inner = sk.iter().find(|r| r.holes.is_empty()).unwrap().area();
    assert!((inner - 34.0 * 14.0).abs() < 1e-6, "{inner}");
    // too far inwards: refused in words, nothing is drawn
    let before = s.runner.doc.sketches().last().unwrap().sketch.entities().len();
    let list = ok(&mut s, "list_regions", json!({}));
    let inner_label: u64 = list
        .lines()
        .find(|l| l.contains("0 hole"))
        .and_then(|l| l.split("region ").nth(1))
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap();
    let e = err(
        &mut s,
        "sketch_offset",
        json!({"distance": -12.0, "region": inner_label}),
    );
    assert!(e.contains("too large"), "{e}");
    assert_eq!(
        s.runner.doc.sketches().last().unwrap().sketch.entities().len(),
        before
    );
    // an open curve: the curve drawn last, to the left of its direction
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": [0.0, 0.0, 20.0, 6.0, 40.0, 6.0, 60.0, 0.0]}),
    );
    let n0 = s.runner.doc.sketches().last().unwrap().sketch.entities().len();
    let t = ok(&mut s, "sketch_offset", json!({"distance": 4.0, "curve": true}));
    assert!(t.contains("the open curve by 4 mm"), "{t}");
    let sk = &s.runner.doc.sketches().last().unwrap().sketch;
    let es = sk.entities();
    assert_eq!(es.len(), 2 * n0, "the same pieces again");
    // every end of a new piece is 4 mm from the curve, on its left (above it)
    use rolidium_doc::rolidium_sketch::Entity;
    for (k, (_, e)) in es[n0..].iter().enumerate() {
        if let (
            Entity::Arc {
                center,
                radius,
                start,
                ..
            },
            Entity::Arc {
                center: c0,
                radius: r0,
                start: s0,
                ..
            },
        ) = (e, &es[k].1)
        {
            let p = *center + glam::DVec2::from_angle(*start) * *radius;
            let q = *c0 + glam::DVec2::from_angle(*s0) * *r0;
            assert!(
                (p.distance(q) - 4.0).abs() < 1e-9 && p.y > q.y,
                "piece {k}: {p} {q}"
            );
        }
    }
}

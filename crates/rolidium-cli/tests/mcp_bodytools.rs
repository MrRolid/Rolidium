// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The offset of a body, the split by a plane and the section of a body as a sketch (D161), against volumes and areas that are known exactly.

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

fn volume(s: &Server, name: &str) -> f64 {
    s.runner
        .doc
        .bodies()
        .iter()
        .find(|b| b.name == name)
        .unwrap_or_else(|| panic!("no body {name}"))
        .solid
        .volume()
        .unwrap()
}

#[test]
fn the_offset_of_a_box_is_the_box_grown_all_round() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_box",
        json!({"x": 40.0, "y": 30.0, "z": 20.0, "name": "Block"}),
    );
    // rounded edges and corners: the box, six slabs, twelve quarter cylinders and eight eighths of a sphere
    let d = 2.0;
    let t = ok(&mut s, "offset_body", json!({"distance": d}));
    assert!(t.contains("the offset is a new body"), "{t}");
    let exact = 24000.0
        + 2.0 * d * (40.0 * 30.0 + 30.0 * 20.0 + 40.0 * 20.0)
        + std::f64::consts::PI * d * d * (40.0 + 30.0 + 20.0)
        + 4.0 / 3.0 * std::f64::consts::PI * d.powi(3);
    let v = volume(&s, "Block offset");
    assert!((v - exact).abs() < 1e-3, "{v} against {exact}");
    assert_eq!(s.runner.doc.bodies().len(), 2);
    // sharp: the larger box
    ok(
        &mut s,
        "offset_body",
        json!({"distance": d, "sharp": true, "body": 1, "replace": true}),
    );
    assert_eq!(s.runner.doc.bodies().len(), 2, "the body is replaced");
    let v = s.runner.doc.bodies().last().unwrap().solid.volume().unwrap();
    assert!((v - 44.0 * 34.0 * 24.0).abs() < 1e-6, "{v}");
    assert!(s.runner.doc.undo());
    assert_eq!(volume(&s, "Block"), 24000.0, "one Undo brings the body back");
    // inwards
    ok(&mut s, "offset_body", json!({"distance": -3.0, "body": 1}));
    let v = s.runner.doc.bodies().last().unwrap().solid.volume().unwrap();
    assert!((v - 34.0 * 24.0 * 14.0).abs() < 1e-6, "{v}");
    // more than the body allows
    let n = s.runner.doc.bodies().len();
    let e = err(&mut s, "offset_body", json!({"distance": -15.0, "body": 1}));
    assert!(e.contains("offset"), "{e}");
    assert_eq!(s.runner.doc.bodies().len(), n);
}

#[test]
fn a_body_is_split_by_a_plane_into_two() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_box",
        json!({"x": 40.0, "y": 30.0, "z": 20.0, "name": "Block"}),
    );
    ok(
        &mut s,
        "add_hole",
        json!({"points": [20.0, 15.0, 20.0], "diameter": 10.0, "through": true}),
    );
    let whole = volume(&s, "Block");
    let t = ok(&mut s, "split_body", json!({"axis": "x", "position": 15.0}));
    assert!(t.contains("'Block A'") && t.contains("'Block B'"), "{t}");
    assert_eq!(s.runner.doc.bodies().len(), 2);
    let (a, b) = (volume(&s, "Block A"), volume(&s, "Block B"));
    assert!((a + b - whole).abs() < 1e-6, "{a} + {b} against {whole}");
    assert!(a > b, "the part on the side of +x is the larger one: {a} {b}");
    let pa = s
        .runner
        .doc
        .bodies()
        .iter()
        .find(|b| b.name == "Block A")
        .unwrap()
        .solid
        .props()
        .unwrap();
    assert!((pa.min.x - 15.0).abs() < 1e-6 && (pa.max.x - 40.0).abs() < 1e-6);
    assert!(s.runner.doc.undo());
    assert_eq!(
        s.runner.doc.bodies().len(),
        1,
        "one Undo: the body is whole again"
    );
    // a slanted plane through the middle: two equal halves
    ok(
        &mut s,
        "split_body",
        json!({"point": [20.0, 15.0, 10.0], "normal": [1.0, 1.0, 0.0]}),
    );
    let (a, b) = (volume(&s, "Block A"), volume(&s, "Block B"));
    assert!((a - b).abs() < 1e-6 && (a + b - whole).abs() < 1e-6, "{a} {b}");
    // a plane that misses the body
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    let a_number = d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "Block A")
        .unwrap()["number"]
        .as_u64()
        .unwrap();
    let e = err(
        &mut s,
        "split_body",
        json!({"axis": "z", "position": 50.0, "body": a_number}),
    );
    assert!(e.contains("does not go through"), "{e}");
    assert_eq!(s.runner.doc.bodies().len(), 2);
}

#[test]
fn the_sections_of_a_body_are_sketches_whose_regions_can_be_pulled() {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    // a tube along x: the section is a ring
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 20.0, "height": 100.0, "axis": "x", "name": "Tube"}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 15.0, "height": 100.0, "axis": "x", "name": "Bore"}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    );
    let t = ok(
        &mut s,
        "section_sketch",
        json!({"axis": "x", "position": 10.0, "count": 4, "step": 25.0}),
    );
    println!("{t}");
    assert!(t.contains("4 section(s) of 'Tube'"), "{t}");
    assert_eq!(s.runner.doc.sketches().len(), 4);
    let ring = std::f64::consts::PI * (400.0 - 225.0);
    for (k, sk) in s.runner.doc.sketches().iter().enumerate() {
        assert!((sk.plane.origin.x - (10.0 + 25.0 * k as f64)).abs() < 1e-9);
        let regions = sk.sketch.regions();
        let with_hole = regions.iter().find(|r| !r.holes.is_empty()).expect("the ring");
        assert!((with_hole.area() - ring).abs() < 1e-6, "{}", with_hole.area());
    }
    assert!(s.runner.doc.undo());
    assert_eq!(
        s.runner.doc.sketches().len(),
        0,
        "one Undo takes the row of sections back"
    );
    // a freeform body: the section of a lofted skin is a smooth curve whose region is the section
    let ring_pts = |r: f64| -> Vec<f64> {
        (0..16)
            .flat_map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 16.0;
                [1.4 * r * a.cos(), r * a.sin()]
            })
            .collect()
    };
    let rows: Vec<Value> = [20.0, 30.0, 26.0, 14.0]
        .iter()
        .enumerate()
        .map(|(k, r)| json!({"at": k as f64 * 60.0, "points": ring_pts(*r)}))
        .collect();
    ok(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": rows, "nose": 20.0, "name": "Pod"}),
    );
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    let pod = d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "Pod")
        .unwrap()["number"]
        .as_u64()
        .unwrap();
    let t = ok(
        &mut s,
        "section_sketch",
        json!({"axis": "z", "positions": [60.0, 90.0], "body": pod}),
    );
    println!("{t}");
    let sk = s.runner.doc.sketches();
    assert_eq!(sk.len(), 2);
    // at the given section the outline is the ellipse-like curve through its 16 points: the area of the polygon is a little below, that of the ellipse a little above
    let area = sk[0].sketch.regions().iter().map(|r| r.area()).sum::<f64>();
    let ellipse = std::f64::consts::PI * 1.4 * 30.0 * 30.0;
    assert!(
        (area - ellipse).abs() < ellipse * 0.01,
        "{area} against {ellipse}"
    );
    assert!(
        !sk[0].sketch.smooth_places().is_empty(),
        "a freeform outline is a smooth curve of the sketch"
    );
    // a rib: the region of the last section pulled by 2 mm has one face round it
    let list = ok(&mut s, "list_regions", json!({}));
    let label: u64 = list
        .split("region ")
        .nth(1)
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap();
    ok(
        &mut s,
        "pull_region",
        json!({"region": label, "distance": 2.0, "mode": "new", "name": "Rib"}),
    );
    let rib = s.runner.doc.bodies().iter().find(|b| b.name == "Rib").unwrap();
    assert_eq!(
        rib.solid.face_count(),
        3,
        "one face round the rib and two flat sides"
    );
    let e = err(
        &mut s,
        "section_sketch",
        json!({"axis": "z", "position": 10.0, "count": 3, "body": pod}),
    );
    assert!(e.contains("step"), "{e}");
}

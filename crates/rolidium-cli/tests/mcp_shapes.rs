// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Shapes of a sketch through the MCP (D168): an ellipse of 80 pieces is one shape in describe_model, `move_shapes` moves and turns it (and puts in copies),
//! `copy_sketch` copies a whole sketch onto its plane or onto another one; one Undo takes each step back; a body pulled before stays as it is.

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

fn sketches(s: &mut Server) -> Vec<Value> {
    let t = ok(s, "describe_model", json!({"detail": "full"}));
    let j: Value = serde_json::from_str(&t).unwrap_or_else(|_| panic!("{t}"));
    j["sketches"].as_array().unwrap().clone()
}

fn areas(s: &Server, k: usize) -> Vec<f64> {
    let sk = &s.runner.doc.sketches()[k].sketch;
    let mut a: Vec<f64> = sk
        .regions()
        .iter()
        .map(|r| (r.area() * 1e3).round() / 1e3)
        .collect();
    a.sort_by(f64::total_cmp);
    a
}

#[test]
fn an_ellipse_is_one_shape_that_moves_turns_and_is_copied() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_ellipse", json!({"rx": 30.0, "ry": 12.0}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 50.0, "y1": -5.0, "x2": 70.0, "y2": 5.0}),
    );
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": -80.0, "cy": 0.0, "diameter": 20.0}),
    );
    // a body from the circle first (the pull uses its shape up): it stays as it is
    let label = ok(&mut s, "list_regions", json!({}));
    let circle_label: u64 = label
        .lines()
        .find(|l| l.contains("314.1"))
        .and_then(|l| l.split("region ").nth(1))
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or_else(|| panic!("{label}"));
    ok(
        &mut s,
        "pull_region",
        json!({"region": circle_label, "distance": 4.0, "mode": "new"}),
    );
    let bodies: Vec<f64> = s
        .runner
        .doc
        .bodies()
        .iter()
        .map(|b| b.solid.volume().unwrap())
        .collect();
    assert!(
        (bodies[0] - std::f64::consts::PI * 400.0).abs() < 1e-3,
        "{bodies:?}"
    );
    let sk = sketches(&mut s);
    assert_eq!(
        sk[0]["shapes"],
        json!(2),
        "an ellipse of many pieces and a rectangle: {sk:?}"
    );
    let list = sk[0]["shape_list"].as_array().unwrap();
    assert_eq!(list[0]["kind"], json!("curve"));
    assert!(list[0]["pieces"].as_u64().unwrap() > 10);
    assert_eq!(list[1]["kind"], json!("rectangle"));
    let before = areas(&s, 0);
    assert_eq!(before.len(), 2, "{before:?}");
    // the ellipse moved by (10, 5) and turned by 90 degrees about its middle: every piece goes, the area stays
    let t = ok(
        &mut s,
        "move_shapes",
        json!({"sketch": 1, "shapes": [1], "dx": 10.0, "dy": 5.0, "angle": 90.0}),
    );
    assert!(
        t.contains("1 shape(s) moved") && t.contains("round (10.000, 5.000)"),
        "{t}"
    );
    let sk = sketches(&mut s);
    let m = &sk[0]["shape_list"][0]["middle"];
    assert_eq!(m, &json!([10.0, 5.0]), "{sk:?}");
    assert_eq!(areas(&s, 0), before);
    // turned by 90 degrees: the long axis is along y now
    let lo_hi = {
        let sketch = &s.runner.doc.sketches()[0].sketch;
        let ids = &sketch.shapes()[0];
        let mut lo = glam::DVec2::splat(1e9);
        let mut hi = glam::DVec2::splat(-1e9);
        for id in ids {
            for p in sketch.entity(*id).unwrap().polylines().into_iter().flatten() {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        hi - lo
    };
    assert!(
        (lo_hi.x - 24.0).abs() < 0.05 && (lo_hi.y - 60.0).abs() < 0.05,
        "{lo_hi}"
    );
    let after: Vec<f64> = s
        .runner
        .doc
        .bodies()
        .iter()
        .map(|b| b.solid.volume().unwrap())
        .collect();
    assert_eq!(after, bodies, "the body made before stays");
    // a copy of the rectangle 30 mm higher: three shapes, one region more
    let t = ok(
        &mut s,
        "move_shapes",
        json!({"shapes": [2], "dy": 30.0, "copy": true}),
    );
    assert!(t.contains("copied"), "{t}");
    let sk = sketches(&mut s);
    assert_eq!(sk[0]["shapes"], json!(3));
    assert_eq!(areas(&s, 0).len(), before.len() + 1);
    // one Undo takes the copy back
    ok(&mut s, "undo", json!({}));
    assert_eq!(sketches(&mut s)[0]["shapes"], json!(2));
    // a shape that does not exist
    let e = err(&mut s, "move_shapes", json!({"shapes": [7], "dx": 1.0}));
    assert!(e.contains("no shape 7"), "{e}");
}

#[test]
fn a_whole_sketch_is_copied_onto_its_plane_or_onto_another() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_naca", json!({"code": "2412", "chord": 100.0}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 150.0, "cy": 0.0, "diameter": 20.0}),
    );
    let n0 = sketches(&mut s)[0]["shapes"].clone();
    assert_eq!(n0, json!(2), "the wing profile is one shape");
    // on its own plane
    let t = ok(&mut s, "copy_sketch", json!({"sketch": 1, "dx": 0.0, "dy": 50.0}));
    assert!(t.contains("copied as sketch 2"), "{t}");
    assert_eq!(areas(&s, 1), areas(&s, 0));
    // onto the plane xz: a new sketch there with the same regions
    ok(&mut s, "start_sketch", json!({"on": "xz", "offset": 10.0}));
    let t = ok(
        &mut s,
        "copy_sketch",
        json!({"sketch": 1, "here": true, "angle": 45.0}),
    );
    assert!(t.contains("copied as sketch 3"), "{t}");
    let sk = sketches(&mut s);
    assert_eq!(sk.len(), 3);
    assert_eq!(sk[2]["shapes"], json!(2));
    assert_eq!(sk[2]["plane"]["normal"], json!([0.0, -1.0, 0.0]));
    assert_eq!(areas(&s, 2), areas(&s, 0));
    ok(&mut s, "undo", json!({}));
    assert_eq!(sketches(&mut s).len(), 2, "one Undo takes the copy back");
}

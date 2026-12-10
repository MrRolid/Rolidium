// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Several flat faces pulled together (D171): each along its own normal by the same distance, in one step of Undo, with the modes add and cut; and several
//! regions of a sketch the same way.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

fn volume(s: &Server) -> f64 {
    s.runner
        .doc
        .bodies()
        .iter()
        .map(|b| b.solid.volume().unwrap())
        .sum()
}

/// The id of the face of the first body whose outward normal is `n`.
fn face(s: &Server, n: [f64; 3]) -> u32 {
    let solid = &s.runner.doc.bodies()[0].solid;
    solid
        .faces()
        .find(|f| {
            solid
                .face_info(*f)
                .is_ok_and(|i| (i.normal.normalize() - glam::DVec3::from_array(n)).length() < 1e-6)
        })
        .unwrap()
        .0
}

#[test]
fn faces_of_a_body_are_pulled_together_in_one_step() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "add_box", json!({"x": 20, "y": 10, "z": 10}));
    let v0 = volume(&s);
    let (top, right) = (face(&s, [0.0, 0.0, 1.0]), face(&s, [1.0, 0.0, 0.0]));
    let t = ok(
        &mut s,
        "pull_face",
        json!({"faces": [top, right], "distance": 5.0, "mode": "add"}),
    );
    assert!(t.contains("2 faces"), "{t}");
    let (lo, hi) = s.runner.doc.bodies()[0].solid.bounding_box().unwrap();
    // each face went along its own normal by 5 mm
    assert!(
        (hi.z - lo.z - 15.0).abs() < 1e-6 && (hi.x - lo.x - 25.0).abs() < 1e-6,
        "{lo} {hi}"
    );
    assert!(volume(&s) > v0 + 1.0);
    ok(&mut s, "undo", json!({}));
    assert!((volume(&s) - v0).abs() < 1e-6, "one Undo takes both back");
    // cut: both faces go in by 3 mm
    let t = ok(
        &mut s,
        "pull_face",
        json!({"faces": [top, right], "distance": -3.0, "mode": "cut"}),
    );
    assert!(t.contains("2 faces"), "{t}");
    let want = 17.0 * 10.0 * 7.0;
    assert!((volume(&s) - want).abs() < 1e-6, "{} against {want}", volume(&s));
    ok(&mut s, "undo", json!({}));
    assert!((volume(&s) - v0).abs() < 1e-6);
}

#[test]
fn regions_of_a_sketch_are_pulled_together_in_one_step() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 10.0}),
    );
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 30.0, "cy": 0.0, "diameter": 10.0}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"regions": [0, 1], "distance": 4.0, "mode": "new"}),
    );
    let want = 2.0 * std::f64::consts::PI * 25.0 * 4.0;
    assert!((volume(&s) - want).abs() < 1e-3, "{} against {want}", volume(&s));
    ok(&mut s, "undo", json!({}));
    assert!(
        s.runner.doc.bodies().is_empty(),
        "one Undo takes both bodies back"
    );
}

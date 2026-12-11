// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The ways to give the plane of a sketch over the MCP (D175): the plane of a face, the plane square to a face through its axis (turned by an angle) and the plane through
//! the axis of a cylindrical face. Whatever the plane, the sketch point (0, 0) is the world origin projected onto it and the axes are the main axes where they lie in it.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool} {args}: {}", r.text);
    r.text
}

/// The three numbers after `what = (` (or `is at (`) in the answer of start_sketch.
fn vec_after(text: &str, what: &str) -> [f64; 3] {
    let rest = text
        .split(what)
        .nth(1)
        .unwrap_or_else(|| panic!("no '{what}' in {text}"));
    let inner = rest.split('(').nth(1).unwrap().split(')').next().unwrap();
    let v: Vec<f64> = inner.split(',').map(|x| x.trim().parse().unwrap()).collect();
    [v[0], v[1], v[2]]
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
}

/// A pin of diameter 20 and height 30 whose axis is not on the grid (3.37, 7.21).
fn pin() -> Server {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 10.0, "height": 30.0, "at": [3.37, 7.21, 0.0]}),
    );
    s
}

#[test]
fn the_plane_of_the_top_face_has_its_origin_above_the_world_origin() {
    let mut s = pin();
    let t = ok(&mut s, "start_sketch", json!({"on": "+z"}));
    assert!(near(vec_after(&t, "is at"), [0.0, 0.0, 30.0]), "{t}");
    assert!(near(vec_after(&t, "x axis ="), [1.0, 0.0, 0.0]), "{t}");
    assert!(near(vec_after(&t, "y axis ="), [0.0, 1.0, 0.0]), "{t}");
    // a circle drawn round the sketch point of the axis lies on the axis of the pin
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 3.37, "cy": 7.21, "diameter": 5.0}),
    );
}

#[test]
fn the_planes_square_to_the_top_face_go_through_the_axis_of_the_pin() {
    let mut s = pin();
    // angle 0: along X, so its normal is -Y (as xz seen from the front) and it holds the axis (y = 7.21)
    let t = ok(&mut s, "start_sketch", json!({"on": "+z", "plane": "square"}));
    assert!(near(vec_after(&t, "normal ="), [0.0, -1.0, 0.0]), "{t}");
    assert!(
        near(vec_after(&t, "is at"), [0.0, 7.21, 0.0]),
        "the origin is the world origin projected: {t}"
    );
    assert!(
        near(vec_after(&t, "x axis ="), [1.0, 0.0, 0.0]) && near(vec_after(&t, "y axis ="), [0.0, 0.0, 1.0]),
        "{t}"
    );
    // turned by 90 degrees: the plane x = 3.37
    let t = ok(
        &mut s,
        "start_sketch",
        json!({"on": "+z", "plane": "square", "angle": 90.0}),
    );
    assert!(near(vec_after(&t, "normal ="), [1.0, 0.0, 0.0]), "{t}");
    assert!(near(vec_after(&t, "is at"), [3.37, 0.0, 0.0]), "{t}");
    assert!(
        near(vec_after(&t, "x axis ="), [0.0, 1.0, 0.0]) && near(vec_after(&t, "y axis ="), [0.0, 0.0, 1.0]),
        "{t}"
    );
}

#[test]
fn the_plane_through_the_axis_of_the_round_face() {
    let mut s = pin();
    let d: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "surface": "cylinder"}),
    ))
    .unwrap();
    let id = d["faces"][0]["id"].as_u64().unwrap();
    // without plane = axis a round face is refused as before
    let r = s
        .call_tool("start_sketch", &json!({"on": format!("#{id}")}))
        .unwrap();
    assert!(r.is_error && r.text.contains("plane axis"), "{}", r.text);
    let t = ok(
        &mut s,
        "start_sketch",
        json!({"on": format!("#{id}"), "plane": "axis"}),
    );
    assert!(near(vec_after(&t, "normal ="), [0.0, -1.0, 0.0]), "{t}");
    assert!(near(vec_after(&t, "is at"), [0.0, 7.21, 0.0]), "{t}");
    let t = ok(
        &mut s,
        "start_sketch",
        json!({"on": format!("#{id}"), "plane": "axis", "angle": 90.0}),
    );
    assert!(near(vec_after(&t, "normal ="), [1.0, 0.0, 0.0]), "{t}");
    assert!(near(vec_after(&t, "is at"), [3.37, 0.0, 0.0]), "{t}");
}

#[test]
fn a_moved_base_plane_and_a_side_face_keep_the_rule() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "add_box", json!({"x": 10.0, "y": 20.0, "z": 5.0}));
    let t = ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 12.5}));
    assert!(near(vec_after(&t, "is at"), [0.0, 0.0, 12.5]), "{t}");
    let t = ok(&mut s, "start_sketch", json!({"on": "+x"}));
    assert!(near(vec_after(&t, "is at"), [10.0, 0.0, 0.0]), "{t}");
    assert!(
        near(vec_after(&t, "x axis ="), [0.0, 1.0, 0.0]) && near(vec_after(&t, "y axis ="), [0.0, 0.0, 1.0]),
        "{t}"
    );
}

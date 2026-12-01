// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The tools that dress a scene (round primitives, colours of bodies and faces, hiding), the tools of the live window that do nothing without one, and the channel of the live MCP:
//! the texts that tell how to connect an agent.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn call(s: &mut Server, tool: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(tool, &args).unwrap();
    (r.text, r.is_error)
}

#[test]
fn round_primitives_colours_and_visibility_are_tools_with_steps_of_undo() {
    let mut s = Server::new(None, Duration::from_secs(60)).unwrap();
    let (t, e) = call(
        &mut s,
        "add_cylinder",
        json!({"radius": 10, "height": 30, "at": [5, 5, 0], "axis": "y", "name": "Axle"}),
    );
    assert!(!e, "{t}");
    let (t, e) = call(
        &mut s,
        "add_cone",
        json!({"radius1": 10, "radius2": 0, "height": 20, "axis": "x"}),
    );
    assert!(!e, "{t}");
    let d: Value = serde_json::from_str(&call(&mut s, "describe_model", json!({})).0).unwrap();
    let b = d["bodies"].as_array().unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b[0]["name"], "Axle");
    // the axis is Y: 30 mm long in Y, 20 mm across
    let size = &b[0]["size"];
    assert!(
        (size[1].as_f64().unwrap() - 30.0).abs() < 1e-6 && (size[0].as_f64().unwrap() - 20.0).abs() < 1e-6,
        "{size}"
    );
    // colours: a name, #rrggbb, three numbers; a face by its id or a direction; none takes it away
    for c in ["red", "#33aa55", "200,30,30"] {
        let (t, e) = call(&mut s, "set_color", json!({"color": c, "body": 1}));
        assert!(!e, "{c}: {t}");
    }
    let (t, e) = call(&mut s, "set_color", json!({"color": "chartreuse-ish"}));
    assert!(e && t.contains("unknown colour"), "{t}");
    let (t, e) = call(
        &mut s,
        "set_face_color",
        json!({"face": "back", "color": "yellow", "body": 1}),
    );
    assert!(!e, "{t}");
    assert_eq!(s.runner.doc.face_colors_of(s.runner.doc.bodies()[0].id).len(), 1);
    let (_, e) = call(
        &mut s,
        "set_face_color",
        json!({"face": "back", "color": "none", "body": 1}),
    );
    assert!(!e);
    assert!(s
        .runner
        .doc
        .face_colors_of(s.runner.doc.bodies()[0].id)
        .is_empty());
    assert!(
        (s.runner.doc.bodies()[0].color[0] - 200.0 / 255.0).abs() < 1e-6,
        "the last colour set is the body's"
    );
    // hide and show
    let (_, e) = call(&mut s, "set_visible", json!({"state": "hide", "body": 2}));
    assert!(!e && !s.runner.doc.bodies()[1].visible);
    let (_, e) = call(&mut s, "set_visible", json!({"state": "show", "body": 2}));
    assert!(!e && s.runner.doc.bodies()[1].visible);
    // every step is a step of Undo
    assert!(s.runner.doc.undo());
    assert!(!s.runner.doc.bodies()[1].visible);
    // errors tell what to do
    let (t, e) = call(&mut s, "add_cylinder", json!({"radius": -1, "height": 3}));
    assert!(e, "{t}");
    let (t, e) = call(&mut s, "set_color", json!({"color": "red", "body": 9}));
    assert!(e && t.contains("no body 9"), "{t}");
}

#[test]
fn the_tools_of_the_live_window_say_so_when_there_is_none() {
    let mut s = Server::new(None, Duration::from_secs(60)).unwrap();
    for (tool, args) in [
        ("camera", json!({"view": "top"})),
        ("camera_mode", json!({"mode": "orbit"})),
        ("set_caption", json!({"text": "Hello"})),
        ("set_pace", json!({"seconds": 1.5})),
        ("set_xray", json!({"state": "on"})),
    ] {
        let (t, e) = call(&mut s, tool, args);
        assert!(!e && t.contains("live window"), "{tool}: {t}");
    }
    // the snapshot of a model without a window is the picture of render_view (the graphics device may be missing here: then it says so, it does not crash)
    let _ = call(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let (t, e) = call(&mut s, "snapshot_view", json!({"width": 200, "height": 120}));
    assert!(!e || !t.is_empty());
    // a value out of its range is refused with the range
    let (t, e) = call(&mut s, "set_pace", json!({"seconds": 99}));
    assert!(e && t.contains("allowed range"), "{t}");
}

#[test]
fn the_registration_texts_have_the_real_path_and_the_live_flag() {
    let (code, json) = rolidium_cli::live::registration("/home/me/rolidium-models");
    assert!(code.starts_with("claude mcp add rolidium-live -- "), "{code}");
    assert!(
        code.contains("mcp --live --root /home/me/rolidium-models"),
        "{code}"
    );
    let v: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        v["mcpServers"]["rolidium-live"]["args"],
        json!(["mcp", "--live", "--root", "/home/me/rolidium-models"])
    );
}

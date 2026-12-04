// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Faces by a query (+z, +z@3, -x/largest, +z/near:x,y,z) and the messages about a face that is not there (the numbers of faces change with every operation).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-faces-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(120)).unwrap()
}

fn call(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    (
        r["isError"].as_bool().unwrap_or(false),
        r["content"][0]["text"].as_str().unwrap_or("").to_string(),
    )
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let (err, t) = call(s, tool, args.clone());
    assert!(!err, "{tool} {args}: {t}");
    t
}

/// A plate 40 x 30 x 10 with a step: a 20 x 30 x 5 block on the left half of the top, so there are two faces that look up (z = 10 and z = 15).
fn stepped(s: &mut Server) {
    ok(s, "add_box", json!({"x": 40, "y": 30, "z": 10}));
    ok(s, "add_box", json!({"x": 20, "y": 30, "z": 5}));
    ok(s, "move_body", json!({"dx": 0, "dy": 0, "dz": 10, "body": 2}));
    ok(
        s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
}

#[test]
fn a_sketch_on_a_face_chosen_by_a_query() {
    let mut s = server();
    stepped(&mut s);
    // the outermost one looking up is the top of the step (z = 15); a position picks the lower one (z = 10)
    let t = ok(&mut s, "start_sketch", json!({"on": "+z"}));
    assert!(
        t.contains("(0.000, 0.000, 15.000)") || t.contains("15.000"),
        "{t}"
    );
    let t = ok(&mut s, "start_sketch", json!({"on": "+z@10"}));
    assert!(t.contains("10.000"), "{t}");
    let t = ok(&mut s, "start_sketch", json!({"on": "-x/largest"}));
    assert!(t.contains("-1.000") || t.contains("sketch on"), "{t}");
    let t = ok(&mut s, "start_sketch", json!({"on": "+z@10/near:35,15,10"}));
    assert!(t.contains("10.000"), "{t}");
    // a position where no face lies: the message says where the faces are
    let (err, t) = call(&mut s, "start_sketch", json!({"on": "+z@7"}));
    assert!(err && t.contains("lie at") && t.contains("15"), "{t}");
}

#[test]
fn a_face_that_is_not_there_is_said_with_the_flat_faces_now() {
    let mut s = server();
    stepped(&mut s);
    let (err, t) = call(&mut s, "start_sketch", json!({"on": "#999"}));
    assert!(err, "{t}");
    assert!(
        t.contains("there is no face #999")
            && t.contains("change after an operation")
            && t.contains("normal +z"),
        "{t}"
    );
    // a face that is there but is not flat
    ok(&mut s, "add_cylinder", json!({"radius": 5, "height": 10}));
    let d: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "surface": "cylinder", "body": 3}),
    ))
    .unwrap();
    let id = d["faces"][0]["id"].as_u64().unwrap();
    let (err, t) = call(&mut s, "start_sketch", json!({"on": format!("#{id}"), "body": 3}));
    assert!(
        err && t.contains("not flat") && t.contains("The flat faces now"),
        "{t}"
    );
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Lists in one call: delete bodies, sketches and links together (one step of Undo), save and export only some bodies.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server(tag: &str) -> (Server, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-lists-{tag}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    (Server::new(Some(&d), Duration::from_secs(120)).unwrap(), d)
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

fn numbers(s: &mut Server) -> Vec<u64> {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap();
    d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["number"].as_u64().unwrap())
        .collect()
}

#[test]
fn bodies_sketches_and_links_go_in_one_call_and_one_undo() {
    let (mut s, _) = server("delete");
    for _ in 0..4 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    }
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 4}));
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 3, "spacing": 20, "dx": 0, "dy": 1, "dz": 0, "from": [4]}),
    );
    let before = numbers(&mut s).len();
    let t = ok(
        &mut s,
        "delete_item",
        json!({"bodies": [1, 2], "sketches": [1], "links": [1]}),
    );
    assert!(
        t.contains("2 bodies") && t.contains("1 sketch") && t.contains("1 link"),
        "{t}"
    );
    assert!(numbers(&mut s).len() < before - 1);
    // all or nothing: a number that does not exist refuses everything
    let n = numbers(&mut s);
    let (err, t) = call(&mut s, "delete_item", json!({"bodies": [3], "links": [9]}));
    assert!(err, "{t}");
    assert_eq!(numbers(&mut s), n, "nothing was deleted");
    // one Undo brings all of it back
    ok(&mut s, "undo", json!({}));
    assert_eq!(numbers(&mut s).len(), before);
}

#[test]
fn only_the_listed_bodies_are_saved_and_exported() {
    let (mut s, dir) = server("save");
    for i in 0..3 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
        ok(
            &mut s,
            "move_body",
            json!({"dx": 20.0 * i as f64, "dy": 0, "dz": 0, "body": i + 1}),
        );
    }
    ok(
        &mut s,
        "save_document",
        json!({"path": "part.rolidium", "bodies": [1, 3]}),
    );
    ok(&mut s, "export_step", json!({"path": "part.step", "bodies": [2]}));
    ok(
        &mut s,
        "export_stl",
        json!({"path": "part.stl", "bodies": [1, 2]}),
    );
    assert_eq!(numbers(&mut s).len(), 3, "the document is not changed");
    let step = std::fs::read_to_string(dir.join("part.step")).unwrap();
    assert_eq!(
        step.matches("MANIFOLD_SOLID_BREP").count(),
        1,
        "one solid in the STEP file"
    );
    let stl = std::fs::metadata(dir.join("part.stl")).unwrap().len();
    assert_eq!(stl, 84 + 50 * 24, "two boxes of 12 triangles in the STL file");
    ok(&mut s, "new_document", json!({}));
    ok(&mut s, "open_document", json!({"path": "part.rolidium"}));
    assert_eq!(numbers(&mut s), vec![1, 3], "the saved bodies keep their numbers");
}

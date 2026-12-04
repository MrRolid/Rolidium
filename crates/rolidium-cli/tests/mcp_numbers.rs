// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The numbers of bodies are stable also through a file: a body keeps its number after the document is saved and opened again (0.4.2); a file without numbers is numbered in its order.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server(tag: &str) -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-numbers-{tag}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(120)).unwrap()
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    let text = r["content"][0]["text"].as_str().unwrap_or("").to_string();
    assert!(r["isError"].is_null(), "{tool} {args}: {text}");
    text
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
fn a_body_keeps_its_number_through_save_and_open() {
    let mut s = server("keep");
    for _ in 0..4 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    }
    ok(&mut s, "delete_item", json!({"what": "body", "number": 2}));
    assert_eq!(numbers(&mut s), vec![1, 3, 4]);
    ok(&mut s, "save_document", json!({"path": "n.rolidium"}));
    ok(&mut s, "new_document", json!({}));
    ok(&mut s, "open_document", json!({"path": "n.rolidium"}));
    assert_eq!(
        numbers(&mut s),
        vec![1, 3, 4],
        "the numbers are the same after the file is opened"
    );
    // a number that was handed out is not given again, also not after the file was opened
    let t = ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert!(t.contains("body 5"), "{t}");
    // the body 4 was the last one: deleting it and saving does not let the next one take 4 again
    ok(&mut s, "delete_item", json!({"what": "body", "number": 5}));
    ok(&mut s, "save_document", json!({"path": "n.rolidium"}));
    ok(&mut s, "open_document", json!({"path": "n.rolidium"}));
    let t = ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert!(t.contains("body 6"), "{t}");
}

#[test]
fn a_file_without_numbers_is_numbered_in_its_order() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/live-maker-box.rolidium");
    let copy = std::env::temp_dir().join(format!("rolidium-old-numbers-{}.rolidium", std::process::id()));
    std::fs::copy(&path, &copy).unwrap();
    let mut s2 = Server::new(Some(copy.parent().unwrap()), Duration::from_secs(120)).unwrap();
    ok(
        &mut s2,
        "open_document",
        json!({"path": copy.file_name().unwrap().to_str().unwrap()}),
    );
    let n = numbers(&mut s2);
    assert_eq!(n, (1..=n.len() as u64).collect::<Vec<_>>());
}

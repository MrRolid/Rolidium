// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The tool `analyze` of the MCP: a cantilever beam (the deflection and the stress that the theory gives), the answer says whether the result is settled, and the refusals say what to give.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-analyze-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(300)).unwrap()
}

fn call(s: &mut Server, tool: &str, args: Value) -> (bool, String, bool) {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    let has_image = r["content"]
        .as_array()
        .is_some_and(|c| c.iter().any(|x| x["type"] == "image"));
    (
        r["isError"].as_bool().unwrap_or(false),
        r["content"][0]["text"].as_str().unwrap_or("").to_string(),
        has_image,
    )
}

fn number_after(text: &str, key: &str) -> f64 {
    let i = text.find(key).unwrap_or_else(|| panic!("no '{key}' in {text}")) + key.len();
    text[i..]
        .trim_start()
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn a_cantilever_beam_gives_the_deflection_of_the_theory_and_the_answer_says_if_it_is_settled() {
    let mut s = server();
    let (e, t, _) = call(&mut s, "add_box", json!({"x": 100, "y": 10, "z": 10}));
    assert!(!e, "{t}");
    let (err, text, image) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "-x@0", "force": "+x@100 0 0 -100", "size": 2.5}),
    );
    assert!(!err, "{text}");
    assert!(image, "the picture of the stress map comes with the answer");
    // the theory: F L^3 / (3 E I) = 100 * 1e6 / (3 * 210000 * 833.3) = 0.19 mm
    let movement = number_after(&text, "Largest movement:");
    assert!((movement - 0.192).abs() < 0.192 * 0.08, "{movement} in {text}");
    assert!(
        text.contains("SETTLING:") && (text.contains("SETTLED") || text.contains("NOT SETTLED")),
        "{text}"
    );
    assert!(text.contains("Smallest safety factor"), "{text}");
    // the quick mode solves once and gives no statement about settling
    let (err, quick, _) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "-x@0", "force": "+x@100 0 0 -100", "size": 2.5, "quick": true, "image": false}),
    );
    assert!(!err && !quick.contains("SETTLING"), "{quick}");
}

#[test]
fn the_refusals_say_what_to_give() {
    let mut s = server();
    call(&mut s, "add_box", json!({"x": 100, "y": 10, "z": 10}));
    let (err, t, _) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "force": "+x@100 0 0 -100"}),
    );
    assert!(err && t.contains("fix"), "{t}");
    let (err, t, _) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "-x@0"}),
    );
    assert!(err && t.contains("force"), "{t}");
    let (err, t, _) = call(
        &mut s,
        "analyze",
        json!({"material": "unobtainium", "fix": "-x@0", "force": "+x@100 0 0 -1"}),
    );
    assert!(err && t.contains("no material"), "{t}");
    // a face that is not there is answered with the flat faces
    let (err, t, _) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "-x@55", "force": "+x@100 0 0 -1"}),
    );
    assert!(err && t.contains("lie at"), "{t}");
}

#[test]
fn the_setup_saved_by_the_window_in_the_document_is_what_analyze_calculates_without_arguments() {
    let mut s = server();
    let (e, t, _) = call(&mut s, "add_box", json!({"x": 100, "y": 10, "z": 10}));
    assert!(!e, "{t}");
    // no setup anywhere: the refusal says what to give
    let (err, text, _) = call(&mut s, "analyze", json!({}));
    assert!(err && text.contains("panel Analysis"), "{text}");
    // the window saved this (faces by a point on them)
    s.runner.doc.extras.manifest.insert(
        "analysis".into(),
        json!({"version": 1, "material": "steel S235", "size": "2.5",
               "fixed": [{"body": 1, "point": [0.0, 5.0, 5.0], "label": "Body 1 #5"}],
               "loads": [{"kind": "force", "face": {"body": 1, "point": [100.0, 5.0, 5.0], "label": "Body 1 #6"}, "newtons": 100.0, "dir": [0.0, 0.0, -1.0]}],
               "print_axis": 2, "print_percent": 50.0}),
    );
    let (err, text, image) = call(&mut s, "analyze", json!({"quick": true}));
    assert!(!err, "{text}");
    assert!(image);
    let movement = number_after(&text, "Largest movement:");
    assert!((movement - 0.192).abs() < 0.192 * 0.08, "{movement} in {text}");
}

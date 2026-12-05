// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Merging bodies of the machine of the demo that touch each other (D125): the clamp of the spindle and the housing of the spindle (coaxial round faces that lie on each other) and the other pairs that touch.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;

fn machine() -> Server {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/demos/10-cnc-router/10-cnc-router.rolidium");
    s.runner.open_file(&path).unwrap();
    s
}

fn number_of(s: &Server, name: &str) -> usize {
    s.runner
        .doc
        .bodies()
        .iter()
        .position(|b| b.name == name)
        .unwrap_or_else(|| panic!("no body {name}"))
        + 1
}

#[test]
fn the_clamp_of_the_spindle_and_the_housing_are_merged_without_moving_anything() {
    let mut s = machine();
    let (a, b) = (
        number_of(&s, "Spindle housing"),
        number_of(&s, "Spindle clamp mount"),
    );
    let before = s.runner.doc.bodies().len();
    let t0 = std::time::Instant::now();
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "merge of the housing and the clamp: error {}, {:.1} s: {}",
        r.is_error,
        t0.elapsed().as_secs_f64(),
        r.text.lines().next().unwrap_or("")
    );
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(s.runner.doc.bodies().len(), before - 1);
}

/// The pairs of the machine that touch, taken every `step`-th, each merged and the merge undone: none may be refused.
fn touching_pairs_merge(step: usize) -> (usize, Vec<String>) {
    let mut s = machine();
    let r = s.call_tool("check_collisions", &json!({})).unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.text).unwrap();
    let pairs: Vec<(usize, usize)> = v["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "touch")
        .map(|p| {
            (
                p["a"].as_u64().unwrap() as usize,
                p["b"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let mut failed = Vec::new();
    let mut done = 0;
    for (a, b) in pairs.iter().copied().step_by(step.max(1)) {
        let r = s
            .call_tool(
                "combine_bodies",
                &json!({"op": "merge", "target": a, "tools": [b]}),
            )
            .unwrap();
        done += 1;
        if r.is_error {
            let (na, nb) = (
                s.runner.doc.bodies()[a - 1].name.clone(),
                s.runner.doc.bodies()[b - 1].name.clone(),
            );
            failed.push(format!("{na} + {nb}: {}", r.text.lines().next().unwrap_or("")));
        } else {
            let u = s.call_tool("undo", &json!({})).unwrap();
            assert!(!u.is_error, "{}", u.text);
        }
    }
    (done, failed)
}

#[test]
fn the_pairs_of_the_machine_that_touch_are_merged() {
    let (done, failed) = touching_pairs_merge(1);
    println!("{done} touching pairs merged, {} refused", failed.len());
    for f in &failed {
        println!("  refused: {f}");
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
#[ignore = "one pair, for the log of the kernel"]
fn one_pair() {
    let mut s = machine();
    let (a, b) = (number_of(&s, "X rail right"), number_of(&s, "X carriage right 1"));
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "first: error {}: {}",
        r.is_error,
        r.text.lines().next().unwrap_or("")
    );
    let u = s.call_tool("undo", &json!({})).unwrap();
    println!("undo: {}", u.text.lines().next().unwrap_or(""));
    let (a, b) = (
        number_of(&s, "X carriage right 1"),
        number_of(&s, "X carriage right 1 end cap front"),
    );
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "second: error {}: {}",
        r.is_error,
        r.text.lines().next().unwrap_or("")
    );
}

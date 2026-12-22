// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A merge that loses one of the bodies is noticed also when the operation is slow (R3-7). A slow operation gets no second opinion; the volume of the larger body alone is a possible
//! volume of a merge (the smaller one could lie in it), so on a busy machine a spring wound on a cylinder was lost without a word. A test program of its own: it sets the
//! environment of the process.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).expect("an answer")).unwrap();
    let r = &ans["result"];
    assert!(r["isError"].is_null(), "{tool} {args}: {ans}");
    r["content"][0]["text"].as_str().unwrap().to_string()
}

fn total_volume(s: &mut Server) -> f64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap();
    let bodies = d["bodies"].as_array().unwrap();
    bodies.iter().map(|b| b["volume_mm3"].as_f64().unwrap()).sum()
}

#[test]
fn a_slow_merge_that_lost_the_spring_is_not_taken() {
    // every operation counts as a slow one
    std::env::set_var("ROLIDIUM_SLOW_BOOLEAN_MS", "0");
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 20}));
    ok(&mut s, "pull_region", json!({"region": 0, "distance": 50}));
    ok(
        &mut s,
        "add_helix",
        json!({"radius": 10, "pitch": 6, "turns": 5.5}),
    );
    ok(&mut s, "start_sketch", json!({"on": "xz"}));
    ok(&mut s, "sketch_circle", json!({"cx": 10, "cy": 0, "diameter": 4}));
    ok(
        &mut s,
        "sweep_along_path",
        json!({"region": 0, "curve": 1, "mode": "new"}),
    );
    let cylinder = std::f64::consts::PI * 100.0 * 50.0;
    let spring = total_volume(&mut s) - cylinder;
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let merged = total_volume(&mut s);
    assert!(
        merged > cylinder + 0.3 * spring && merged < cylinder + 0.8 * spring,
        "the cylinder {cylinder:.1}, the spring {spring:.1}, merged {merged:.1}"
    );
    // a body that lies in the other one is still merged away, without other ways
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    ok(&mut s, "add_box", json!({"x": 40, "y": 30, "z": 20}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 20, "at": [15, 15, 0]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let v = total_volume(&mut s);
    assert!((v - 24000.0).abs() < 0.1, "{v}");
}

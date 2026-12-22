// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A slow cut or common part with a wrong volume is not taken (R3-8): any possible volume of a slow operation was taken as it was. A slow result is compared with an estimate that
//! does not come from the booleans, and one that disagrees is calculated again. A test program of its own: it sets the environment of the process.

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

/// A cylinder of radius 10 and a coil of wire on it: the bodies 1 and 2 of a new document, and their volumes.
fn cylinder_and_coil(turns: f64, pitch: f64, wire: f64, cone: f64) -> (Server, f64, f64) {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    // the cylinder is shorter than the coil, whose ends stick out of it
    let full = pitch * turns + wire + 2.0;
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 10, "height": 0.6 * full, "at": [0, 0, 0.15 * full]}),
    );
    let cylinder = total_volume(&mut s);
    ok(
        &mut s,
        "add_helix",
        json!({"radius": 10, "pitch": pitch, "turns": turns, "cone": cone}),
    );
    ok(&mut s, "start_sketch", json!({"on": "xz"}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 10, "cy": 0, "diameter": wire}),
    );
    ok(
        &mut s,
        "sweep_along_path",
        json!({"region": 0, "curve": 1, "mode": "new"}),
    );
    let coil = total_volume(&mut s) - cylinder;
    (s, cylinder, coil)
}

/// Combines the two bodies: the volume after it, or the message of the refusal. A refusal leaves both as they were.
fn combine(s: &mut Server, op: &str) -> Result<f64, String> {
    let before = total_volume(s);
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "combine_bodies", "arguments": {"op": op, "target": 1, "tools": [2]}}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).expect("an answer")).unwrap();
    let after = total_volume(s);
    if ans["result"]["isError"].is_null() {
        return Ok(after);
    }
    assert!(
        (after - before).abs() < 1e-6,
        "a refused {op} changed the bodies: {before} to {after}"
    );
    Err(ans["result"]["content"][0]["text"].as_str().unwrap().to_string())
}

/// The three operations on a coil whose common part with the cylinder is known from counting points: each gives that volume within `off`, or it is refused with a message.
fn right_or_refused(turns: f64, pitch: f64, wire: f64, cone: f64, common: f64, off: f64) {
    for slow in ["0", "600000"] {
        std::env::set_var("ROLIDIUM_SLOW_BOOLEAN_MS", slow);
        for op in ["merge", "cut", "intersect"] {
            let (mut s, cylinder, coil) = cylinder_and_coil(turns, pitch, wire, cone);
            match combine(&mut s, op) {
                Ok(v) => {
                    let shared = match op {
                        "merge" => cylinder + coil - v,
                        "cut" => cylinder - v,
                        _ => v,
                    };
                    println!("slow from {slow} ms, {op}: they share {shared:.3} mm3 ({common} by points)");
                    assert!(
                        (shared - common).abs() <= off,
                        "slow from {slow} ms, {op}: {shared:.3} mm3 shared, by points {common} +- {off}"
                    );
                }
                Err(m) => {
                    println!("slow from {slow} ms, {op}: refused: {m}");
                    assert!(m.len() > 20, "{m}");
                }
            }
        }
    }
}

#[test]
fn a_slow_cut_that_removed_too_much_is_not_taken() {
    // the cut removes 60 or 66 mm3 of the 50 that the two bodies share
    right_or_refused(12.0, 3.0, 2.0, 4.0, 48.5, 5.0);
}

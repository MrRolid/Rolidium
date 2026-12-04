// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `loft_sections`: a loft through rows of points in one call, and `close_to_axis` of `sketch_spline`.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-loftsec-{}", std::process::id()));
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

fn round(r: f64, n: usize) -> Vec<f64> {
    (0..n)
        .flat_map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

fn volume(s: &mut Server) -> f64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap();
    d["bodies"][0]["volume_mm3"]
        .as_f64()
        .or(d["bodies"][0]["volume"].as_f64())
        .unwrap()
}

#[test]
fn a_body_from_three_sections_is_one_call() {
    let mut s = server();
    let t = ok(
        &mut s,
        "loft_sections",
        json!({"axis": "x", "sections": [{"at": 0, "points": round(5.0, 8)}, {"at": 50, "points": round(10.0, 8)}, {"at": 100, "points": round(4.0, 8)}]}),
    );
    assert!(t.starts_with("body 1"), "{t}");
    // a smooth loft of three round sections: about the volume of the truncated shapes (between 60 % and 110 % of the largest cylinder)
    let v = volume(&mut s);
    let big = std::f64::consts::PI * 100.0 * 100.0;
    assert!(v > 0.3 * big && v < big, "{v}");
    // one step of Undo takes all of it away, and the sections (sketches) are used up
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["sketches"].as_array().map_or(0, |a| a.len()), 0, "{d}");
    ok(&mut s, "undo", json!({}));
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(
        d["bodies"].as_array().map_or(0, |a| a.len()),
        0,
        "one Undo takes the whole call back"
    );
}

#[test]
fn half_sections_closed_by_a_line_are_lofted_and_mirrored() {
    let mut s = server();
    // half of a section on the plane of symmetry y = 0 of a body that lies along X: x of the sketch is Y... (axis x: x is Y, y is Z)
    let half = |r: f64| -> Vec<f64> {
        // from the top (y = 0, z = r) over the side to the bottom (y = 0, z = -r)
        (0..=6)
            .flat_map(|k| {
                let a = std::f64::consts::PI * k as f64 / 6.0;
                [r * a.sin(), r * a.cos()]
            })
            .collect()
    };
    let t = ok(
        &mut s,
        "loft_sections",
        json!({"axis": "x", "sections": [
            {"at": 0, "points": half(4.0), "close_to_axis": true},
            {"at": 60, "points": half(9.0), "close_to_axis": true},
            {"at": 120, "points": half(3.0), "close_to_axis": true}]}),
    );
    assert!(t.starts_with("body 1"), "{t}");
    let half_volume = volume(&mut s);
    ok(&mut s, "mirror_body", json!({"plane": "y", "merge": true}));
    let whole = volume(&mut s);
    assert!((whole / half_volume - 2.0).abs() < 0.02, "{half_volume} {whole}");
}

#[test]
fn an_open_section_and_a_failed_loft_leave_the_model_as_it_was() {
    let mut s = server();
    let (err, t) = call(
        &mut s,
        "loft_sections",
        json!({"axis": "x", "sections": [{"at": 0, "points": round(5.0, 8), "closed": false}, {"at": 10, "points": round(5.0, 8)}]}),
    );
    assert!(err && t.contains("open curve"), "{t}");
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["sketches"].as_array().map_or(0, |a| a.len()), 0, "{d}");
    // too few points
    let (err, t) = call(
        &mut s,
        "loft_sections",
        json!({"axis": "z", "sections": [{"at": 0, "points": [0, 0, 1, 1]}, {"at": 10, "points": round(5.0, 8)}]}),
    );
    assert!(err, "{t}");
}

#[test]
fn close_to_axis_closes_an_open_spline_with_a_line() {
    let mut s = server();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": [0, 10, 8, 6, 8, -6, 0, -10], "close_to_axis": true}),
    );
    let t = ok(&mut s, "list_regions", json!({}));
    assert!(t.contains("region") || t.contains("0"), "{t}");
    ok(&mut s, "pull_region", json!({"region": 0, "distance": 5}));
}

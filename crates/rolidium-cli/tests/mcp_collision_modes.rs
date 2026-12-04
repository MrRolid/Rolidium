// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The check of collisions by meshes (default) gives the same kinds of pairs as the exact kernel, and the fast mode lists the pairs whose boxes meet.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    let t = r["content"][0]["text"].as_str().unwrap_or("").to_string();
    assert!(r["isError"].is_null(), "{tool} {args}: {t}");
    t
}

fn pairs(s: &mut Server, mode: &str) -> Vec<(u64, u64, String, f64)> {
    let d: Value = serde_json::from_str(&ok(
        s,
        "check_collisions",
        json!({"mode": mode, "clearance": 1.0}),
    ))
    .unwrap();
    let mut v: Vec<(u64, u64, String, f64)> = d["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["a"].as_u64().unwrap(),
                p["b"].as_u64().unwrap(),
                p["kind"].as_str().unwrap().to_string(),
                p["overlap_mm3"]
                    .as_f64()
                    .or(p["distance_mm"].as_f64())
                    .unwrap_or(0.0),
            )
        })
        .collect();
    v.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    v
}

#[test]
fn meshes_and_the_kernel_agree_on_overlap_touch_nearness_and_a_body_inside_another() {
    let d = std::env::temp_dir().join(format!("rolidium-colmodes-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let mut s = Server::new(Some(&d), Duration::from_secs(120)).unwrap();
    // 1: a box; 2: overlaps it by 10 mm; 3: touches it with a face; 4: 0.5 mm from it; 5: a cylinder inside it; 6: far away
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 10, "dy": 30, "dz": 0, "body": 2}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 30, "dz": 0, "body": 1}),
    );
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": -20, "dy": 30, "dz": 0, "body": 3}),
    );
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 30.0 - 20.5, "dz": 0, "body": 4}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 4, "height": 10, "at": [10, 40, 5]}),
    );
    ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 500, "dy": 0, "dz": 0, "body": 6}),
    );
    let mesh = pairs(&mut s, "mesh");
    let exact = pairs(&mut s, "exact");
    let kinds =
        |v: &Vec<(u64, u64, String, f64)>| v.iter().map(|p| (p.0, p.1, p.2.clone())).collect::<Vec<_>>();
    assert_eq!(kinds(&mesh), kinds(&exact), "mesh {mesh:?}\nexact {exact:?}");
    // the overlap of the two boxes (10 x 20 x 20) and the cylinder inside the box are overlaps, a face on a face is a touch, 0.5 mm is near
    let kind = |a: u64, b: u64| mesh.iter().find(|p| (p.0, p.1) == (a, b)).map(|p| p.2.clone());
    assert_eq!(kind(1, 2).as_deref(), Some("overlap"), "{mesh:?}");
    assert_eq!(kind(1, 3).as_deref(), Some("touch"), "{mesh:?}");
    assert_eq!(kind(1, 4).as_deref(), Some("near"), "{mesh:?}");
    assert_eq!(
        kind(1, 5).as_deref(),
        Some("overlap"),
        "a body that lies inside another has no surface that cuts: {mesh:?}"
    );
    // the volumes agree to a percent
    for (m, e) in mesh.iter().zip(&exact) {
        if m.2 == "overlap" {
            assert!((m.3 - e.3).abs() <= 0.01 * e.3.max(1.0), "{m:?} {e:?}");
        }
    }
    // the fast mode lists the pairs whose boxes meet, nothing is measured
    let boxes = pairs(&mut s, "boxes");
    assert!(boxes.iter().all(|p| p.2 == "boxes_meet"));
    assert!(boxes.len() >= mesh.len(), "{boxes:?}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `check_collisions` on bodies with spline faces: a body that lies on another with its spline face touches it, and the same body moved a few hundredths of a millimetre into the other
//! overlaps it, in the default mode (meshes) and in the exact one, with the same volume. In 0.5.0-rc.1 the ribs of a wing that cut into the volume of a tank were told to `touch`:
//! the meshes took an overlap shallower than twice their deviation plus 0.01 mm for a touch, and a failure of the kernel in the common part counted as "nothing shared".

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap();
    assert!(!r.is_error, "{tool} {args}: {}", r.text);
    r.text
}

/// The half thickness of a symmetric profile of 12 % at the place `x` (0 to 1) of the chord.
fn half_thickness(x: f64) -> f64 {
    0.6 * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4))
}

/// The outline of the profile with the chord `chord`, its nose at `x0`: the upper side from the nose to the tail, the lower side back.
fn section(chord: f64, x0: f64) -> Vec<f64> {
    let xs = [0.0, 0.01, 0.03, 0.07, 0.15, 0.3, 0.5, 0.7, 0.85, 0.95, 1.0];
    let mut p = Vec::new();
    for x in xs {
        p.extend([x0 + chord * x, chord * half_thickness(x)]);
    }
    for x in xs[1..xs.len() - 1].iter().rev() {
        p.extend([x0 + chord * x, -chord * half_thickness(*x)]);
    }
    p
}

/// The pair of the bodies 1 and 2 in the answer of the check: its kind and the volume or the distance.
fn pair(s: &mut Server, mode: &str, clearance: f64) -> (String, f64) {
    let t = ok(
        s,
        "check_collisions",
        json!({"mode": mode, "clearance": clearance}),
    );
    let v: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(v["complete"], true, "{t}");
    match v["pairs"].as_array().unwrap().first() {
        Some(p) => (
            p["kind"].as_str().unwrap().to_string(),
            p["overlap_mm3"]
                .as_f64()
                .or(p["distance_mm"].as_f64())
                .unwrap_or(f64::NAN),
        ),
        None => ("apart".to_string(), 0.0),
    }
}

#[test]
fn a_rib_on_a_lofted_tank_touches_it_and_overlaps_when_it_is_moved_in_a_little() {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    // the tank: a smooth loft through three profiles (spline surfaces)
    ok(
        &mut s,
        "loft_sections",
        json!({"axis": "y", "name": "Tank", "sections": [
            {"at": 0, "points": section(200.0, 0.0)},
            {"at": 100, "points": section(180.0, 10.0)},
            {"at": 200, "points": section(150.0, 25.0)}]}),
    );
    // the rib: a block over the upper side of the tank, with the tank cut out of it, so its lower face is the spline face of the tank
    ok(
        &mut s,
        "add_box",
        json!({"x": 60, "y": 60, "z": 40, "name": "Rib"}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 40, "dy": 70, "dz": 0, "body": 2}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 2, "tools": [1], "keep": true}),
    );
    for mode in ["mesh", "exact"] {
        let (kind, _) = pair(&mut s, mode, 0.0);
        assert_eq!(
            kind, "touch",
            "{mode}: the rib lies on the tank with its spline face"
        );
    }
    // moved into the tank: the overlap is the footprint of the rib (60 x 60 mm) times the depth
    let mut depth = 0.0;
    for step in [0.01, 0.04, 0.25] {
        ok(
            &mut s,
            "move_body",
            json!({"dx": 0, "dy": 0, "dz": -step, "body": 2}),
        );
        depth += step;
        let want = 3600.0 * depth;
        let mut volumes = Vec::new();
        for mode in ["mesh", "exact"] {
            let (kind, v) = pair(&mut s, mode, 0.0);
            println!(
                "{depth:.2} mm in, {mode}: {kind} {v:.2} mm3 (the footprint times the depth: {want:.1})"
            );
            assert_eq!(kind, "overlap", "{mode}: the rib is {depth:.2} mm in the tank");
            assert!(
                (v / want - 1.0).abs() < 0.02,
                "{mode} at {depth}: {v} mm3, about {want} expected"
            );
            volumes.push(v);
        }
        assert!(
            (volumes[0] - volumes[1]).abs() < 1e-6 * want,
            "the two modes give the same volume: {volumes:?}"
        );
    }
    // lifted off by 0.5 mm: apart (near with a clearance)
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 0, "dz": depth + 0.5, "body": 2}),
    );
    for mode in ["mesh", "exact"] {
        let (kind, d) = pair(&mut s, mode, 1.0);
        println!("0.5 mm above, {mode}: {kind} {d:.3}");
        assert_eq!(kind, "near", "{mode}");
        assert!((d - 0.5).abs() < 0.12, "{mode}: {d} mm apart");
        assert_eq!(
            pair(&mut s, mode, 0.0).0,
            "apart",
            "{mode}: no pair without a clearance"
        );
    }
}

#[test]
fn a_spar_that_sits_a_little_in_a_skin_of_arcs_overlaps_it() {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    // the profile as a closed spline of the sketch (arcs), pulled 100 mm
    ok(&mut s, "start_sketch", json!({"on": "xz"}));
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": section(200.0, 0.0), "closed": true}),
    );
    ok(&mut s, "pull_region", json!({"region": 0, "distance": 100}));
    // a spar 10 x 60 x 30 mm on the upper side at the thickest place (z = 12 mm), sunk by `depth`
    ok(
        &mut s,
        "add_box",
        json!({"x": 10, "y": 60, "z": 30, "name": "Spar"}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 55, "dy": -80, "dz": 12.05, "body": 2}),
    );
    for mode in ["mesh", "exact"] {
        assert_eq!(pair(&mut s, mode, 0.0).0, "apart", "{mode}: 0.05 mm above");
    }
    let mut last = 0.0;
    for step in [0.07, 0.08, 0.2] {
        ok(
            &mut s,
            "move_body",
            json!({"dx": 0, "dy": 0, "dz": -step, "body": 2}),
        );
        let (kind_mesh, v_mesh) = pair(&mut s, "mesh", 0.0);
        let (kind_exact, v_exact) = pair(&mut s, "exact", 0.0);
        println!("sunk by {step} more: mesh {kind_mesh} {v_mesh:.3}, exact {kind_exact} {v_exact:.3}");
        assert_eq!(kind_exact, "overlap");
        assert_eq!(
            kind_mesh, "overlap",
            "the default mode sees the same as the exact one"
        );
        assert!((v_mesh - v_exact).abs() < 1e-6 * v_exact.max(1.0));
        assert!(v_exact > last, "deeper in, more volume shared");
        last = v_exact;
    }
    // two flat faces on each other (a box on the flat end of the body): a touch, and sunk by 0.05 mm an overlap
    ok(
        &mut s,
        "add_box",
        json!({"x": 20, "y": 20, "z": 10, "name": "Pad"}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 60, "dy": 0, "dz": -5, "body": 3}),
    );
    let t = ok(&mut s, "check_collisions", json!({"bodies": [1, 3]}));
    assert!(
        t.contains("\"kind\":\"touch\""),
        "a pad on the flat end touches: {t}"
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": -0.05, "dz": 0, "body": 3}),
    );
    let t = ok(&mut s, "check_collisions", json!({"bodies": [1, 3]}));
    assert!(
        t.contains("\"kind\":\"overlap\""),
        "sunk by 0.05 mm it overlaps: {t}"
    );
}

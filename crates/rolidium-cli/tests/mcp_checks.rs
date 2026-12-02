//! The tools that look at the model: collisions, topology and the projected area (0.4.2, D).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-chk-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(300)).unwrap()
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let o = s.call_tool(tool, &args).unwrap();
    assert!(!o.is_error, "{tool} {args}: {}", o.text);
    o.text
}

fn json_of(s: &mut Server, tool: &str, args: Value) -> Value {
    serde_json::from_str(&ok(s, tool, args)).unwrap()
}

#[test]
fn collisions_tell_overlap_from_touching_and_leave_the_bodies_alone() {
    let mut s = server();
    // 1 and 2 overlap by 5 x 10 x 10; 3 touches 2 with a face; 4 is far away
    for _ in 0..4 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    }
    ok(&mut s, "move_body", json!({"dx": 5, "dy": 0, "dz": 0, "body": 2}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 15, "dy": 0, "dz": 0, "body": 3}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 200, "dy": 0, "dz": 0, "body": 4}),
    );
    let before = s.runner.doc.revision();
    let r = json_of(&mut s, "check_collisions", json!({}));
    assert_eq!(s.runner.doc.revision(), before, "nothing changed");
    assert_eq!(r["overlapping"], 1, "{r}");
    assert_eq!(r["touching"], 1, "{r}");
    let pairs = r["pairs"].as_array().unwrap();
    assert_eq!(pairs[0]["kind"], "overlap");
    assert_eq!(
        (pairs[0]["a"].as_u64(), pairs[0]["b"].as_u64()),
        (Some(1), Some(2))
    );
    assert!(
        (pairs[0]["overlap_mm3"].as_f64().unwrap() - 500.0).abs() < 1e-3,
        "{r}"
    );
    assert_eq!(pairs[1]["kind"], "touch");
    assert_eq!(
        (pairs[1]["a"].as_u64(), pairs[1]["b"].as_u64()),
        (Some(2), Some(3))
    );
    // with a clearance the gap to the far box is not reported (200 mm) but a near one is
    ok(
        &mut s,
        "move_body",
        json!({"dx": -170, "dy": 0, "dz": 0, "body": 4}),
    );
    let r = json_of(&mut s, "check_collisions", json!({"clearance": 10}));
    let near: Vec<&Value> = r["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "near")
        .collect();
    // 1 and 3 are 5 mm apart (2 lies between them), and 3 and 4
    assert_eq!(near.len(), 2, "{r}");
    assert!(
        near.iter()
            .all(|p| (p["distance_mm"].as_f64().unwrap() - 5.0).abs() < 1e-3),
        "{r}"
    );
    // only some bodies
    let r = json_of(&mut s, "check_collisions", json!({"bodies": [3, 4]}));
    assert_eq!(r["overlapping"], 0);
}

#[test]
fn a_few_hundred_bodies_are_checked_in_a_moment() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    // a row of 300 boxes, each 12 mm from the one before, made by a pattern and turned into bodies; two of them are moved into their neighbour
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 300, "spacing": 12, "dx": 1, "dy": 0, "dz": 0}),
    );
    ok(&mut s, "unlink", json!({"link": 1}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 4, "dy": 0, "dz": 0, "body": 100}),
    );
    ok(
        &mut s,
        "move_body",
        json!({"dx": 4, "dy": 0, "dz": 0, "body": 200}),
    );
    let t0 = std::time::Instant::now();
    let r = json_of(&mut s, "check_collisions", json!({}));
    let took = t0.elapsed().as_secs_f64();
    assert_eq!(r["bodies"], 300);
    assert_eq!(r["overlapping"], 2, "{r}");
    assert!(took < 20.0, "{took} s");
    assert!(
        r["candidate_pairs"].as_u64().unwrap() < 20,
        "the broad phase prunes: {r}"
    );
}

#[test]
fn topology_counts_parts_cavities_and_holes_through() {
    let mut s = server();
    // a plate with a hole through it and a blind hole
    ok(&mut s, "add_box", json!({"x": 60, "y": 40, "z": 10}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 5, "height": 30, "at": [15, 20, -10]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 4, "height": 5, "at": [45, 20, 5]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [3]}),
    );
    let r = json_of(&mut s, "check_topology", json!({"body": 1}));
    let b = &r["bodies"][0];
    assert_eq!(b["closed"], true, "{r}");
    assert_eq!(b["through_holes"], 1, "the blind hole does not count: {r}");
    assert_eq!(b["parts"], 1);
    assert_eq!(b["cavities"], 0);
    // a second hole through
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 30, "at": [30, 10, -10]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [4]}),
    );
    let r = json_of(&mut s, "check_topology", json!({"body": 1}));
    assert_eq!(r["bodies"][0]["through_holes"], 2, "{r}");
    // a hollow box (a cavity inside)
    ok(&mut s, "add_box", json!({"x": 40, "y": 40, "z": 40}));
    ok(&mut s, "shell_body", json!({"thickness": 3, "from": [5]}));
    let r = json_of(&mut s, "check_topology", json!({"body": 5}));
    assert_eq!(r["bodies"][0]["cavities"], 1, "{r}");
    assert_eq!(r["bodies"][0]["through_holes"], 0, "{r}");
}

#[test]
fn the_projected_area_of_a_box_a_cylinder_and_a_pipe() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 20, "y": 30, "z": 40}));
    let r = json_of(&mut s, "projected_area", json!({"direction": "x"}));
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - 1200.0).abs() < 4.0,
        "{r}"
    );
    let r = json_of(&mut s, "projected_area", json!({"direction": "z"}));
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - 600.0).abs() < 3.0,
        "{r}"
    );
    // a cylinder of radius 10 seen from the side and from the end
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 10, "height": 50, "at": [100, 0, 0]}),
    );
    let r = json_of(&mut s, "projected_area", json!({"direction": "z", "bodies": [2]}));
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - std::f64::consts::PI * 100.0).abs() < 3.0,
        "{r}"
    );
    let r = json_of(&mut s, "projected_area", json!({"direction": "x", "bodies": [2]}));
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - 1000.0).abs() < 4.0,
        "{r}"
    );
    // a pipe: seen along its axis the hole does not count
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 6, "height": 80, "at": [100, 0, -10]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 2, "tools": [3]}),
    );
    let r = json_of(&mut s, "projected_area", json!({"direction": "z", "bodies": [2]}));
    let want = std::f64::consts::PI * (100.0 - 36.0);
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - want).abs() < 3.0,
        "{r} want {want}"
    );
    // an oblique direction: a cube seen along its diagonal is a hexagon of area sqrt(3) * a^2
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let r = json_of(
        &mut s,
        "projected_area",
        json!({"direction": "1 1 1", "bodies": [4]}),
    );
    assert!(
        (r["projected_area_mm2"].as_f64().unwrap() - 3f64.sqrt() * 100.0).abs() < 2.0,
        "{r}"
    );
}

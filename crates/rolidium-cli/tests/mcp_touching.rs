//! Bodies that touch with a face on a face are joined by a merge (0.4.2, A7); a failing combine says why (A8).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-touch-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(120)).unwrap()
}

fn run(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    let o = s.call_tool(tool, &args).unwrap();
    (o.is_error, o.text)
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let (e, t) = run(s, tool, args.clone());
    assert!(!e, "{tool} {args}: {t}");
    t
}

fn volume_and_count(s: &Server) -> (f64, usize) {
    let d = &s.runner.doc;
    (
        d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum(),
        d.bodies().len(),
    )
}

#[test]
fn a_box_standing_on_a_plate_is_merged_with_it() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 60, "z": 10}));
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 30}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 40, "dy": 20, "dz": 10, "body": 2}),
    );
    let t = ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let (v, n) = volume_and_count(&s);
    assert_eq!(n, 1, "{t}");
    assert!((v - (60000.0 + 12000.0)).abs() < 1e-3, "{v}");
}

#[test]
fn two_boxes_side_by_side_are_merged() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 20, "dy": 0, "dz": 0, "body": 2}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let (v, n) = volume_and_count(&s);
    assert_eq!(n, 1);
    assert!((v - 16000.0).abs() < 1e-3, "{v}");
}

#[test]
fn a_cylinder_that_fits_a_hole_exactly_is_merged_with_the_plate() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 60, "y": 60, "z": 10}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 10, "height": 10, "at": [30, 30, 0]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2], "keep": true}),
    );
    // the cylinder is still there and fits the hole to the micron
    let (_, n) = volume_and_count(&s);
    assert_eq!(n, 2);
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let (v, n) = volume_and_count(&s);
    assert_eq!(n, 1);
    assert!((v - 36000.0).abs() < 1.0, "{v}");
}

#[test]
fn apart_bodies_are_refused_with_the_cause_and_a_way_out() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 50, "dy": 0, "dz": 0, "body": 2}),
    );
    let (e, t) = run(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    assert!(e);
    assert!(
        t.contains("are apart") && t.contains("40.000 mm"),
        "the cause and the distance are told: {t}"
    );
    assert!(t.contains("move_body"), "and what to try: {t}");
}

#[test]
fn a_chain_of_bodies_is_merged_in_one_call_whatever_the_order_of_the_list() {
    let mut s = server();
    // four boxes in a row, 10 mm each; the target is the first, the tools are listed from the far end
    for _ in 0..4 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    }
    for (n, x) in [(2, 10), (3, 20), (4, 30)] {
        ok(&mut s, "move_body", json!({"dx": x, "dy": 0, "dz": 0, "body": n}));
    }
    let t = ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [4, 3, 2]}),
    );
    let (v, n) = volume_and_count(&s);
    assert_eq!(n, 1, "{t}");
    assert!((v - 4000.0).abs() < 1e-3, "{v}");
}

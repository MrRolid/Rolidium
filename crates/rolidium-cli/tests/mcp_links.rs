//! Links (patterns, mirrors, shells): stable numbers, deleting what they made, mirrors that follow the original (0.4.2, A6 and E).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-lnk-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(300)).unwrap()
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

fn volume_of(s: &mut Server, n: u64) -> f64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({"body": n}))).unwrap();
    d["bodies"][0]["volume_mm3"].as_f64().unwrap()
}

#[test]
fn link_numbers_do_not_change_when_a_link_is_removed() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 50, "dz": 0, "body": 2}),
    );
    for from in [1, 2] {
        ok(
            &mut s,
            "linear_pattern",
            json!({"count": 3, "spacing": 20, "dx": 1, "dy": 0, "dz": 0, "from": [from]}),
        );
    }
    let list = ok(&mut s, "list_links", json!({}));
    assert!(list.contains("link 1:") && list.contains("link 2:"), "{list}");
    ok(&mut s, "unlink", json!({"link": 1}));
    // link 2 is still link 2
    let list = ok(&mut s, "list_links", json!({}));
    assert!(list.contains("link 2:") && !list.contains("link 1:"), "{list}");
    ok(&mut s, "edit_link", json!({"link": 2, "count": 5}));
    // a number that is gone answers with the links there are
    let (e, t) = run(&mut s, "edit_link", json!({"link": 1, "count": 5}));
    assert!(e && t.contains("there is no link 1") && t.contains("2 '"), "{t}");
    let (e, t) = run(&mut s, "unlink", json!({"link": 9}));
    assert!(e && t.contains("there is no link 9"), "{t}");
}

#[test]
fn a_shelled_body_is_deleted_without_unlink() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 30, "y": 30, "z": 20}));
    ok(&mut s, "shell_body", json!({"thickness": 2, "open": "z+"}));
    let (e, t) = run(&mut s, "delete_item", json!({"what": "body", "number": 1}));
    assert!(!e, "{t}");
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["bodies"].as_array().unwrap().len(), 0);
    let list = ok(&mut s, "list_links", json!({}));
    assert!(list.contains("no links"), "the link goes with the body: {list}");
}

#[test]
fn a_mirror_that_follows_the_original_takes_an_edit_of_it() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    ok(
        &mut s,
        "mirror_body",
        json!({"plane": "x", "at": -5, "live": true, "name": "Twin"}),
    );
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["bodies"].as_array().unwrap().len(), 2, "{d}");
    assert_eq!(d["bodies"][1]["name"], "Twin", "{d}");
    let v0 = volume_of(&mut s, 2);
    // an edit of the original (a pocket) shows in the mirror image
    ok(&mut s, "start_sketch", json!({"on": "top", "body": 1}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 10, "cy": 10, "diameter": 8}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": -5, "mode": "cut"}),
    );
    let v1 = volume_of(&mut s, 2);
    assert!(
        v1 < v0 - 200.0,
        "the mirror image has the pocket too: {v0} -> {v1}"
    );
}

#[test]
fn the_second_direction_of_a_grid_is_edited_too() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 3, "spacing": 20, "dx": 1, "dy": 0, "dz": 0, "second": "2 30 0 1 0"}),
    );
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["bodies"].as_array().unwrap().len(), 6);
    ok(
        &mut s,
        "edit_link",
        json!({"link": 1, "second_count": 4, "second_spacing": 25}),
    );
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({}))).unwrap();
    assert_eq!(d["bodies"].as_array().unwrap().len(), 12, "3 x 4 pieces");
    let (e, t) = run(&mut s, "edit_link", json!({"link": 1, "second_count": 1}));
    assert!(!e, "{t}");
    // a line of pieces has no second direction
    ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 200, "dz": 0, "body": 13}),
    );
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 2, "spacing": 20, "dx": 1, "dy": 0, "dz": 0, "from": [13]}),
    );
    let (e, t) = run(&mut s, "edit_link", json!({"link": 2, "second_count": 3}));
    assert!(e && t.contains("only one direction"), "{t}");
}

#[test]
fn a_plate_with_holes_from_a_pattern_is_rounded_without_removing_the_link() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 40, "z": 10}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 30, "at": [15, 20, -5]}),
    );
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 4, "spacing": 25, "dx": 1, "dy": 0, "dz": 0, "from": [2], "cut": [1]}),
    );
    let v0 = volume_of(&mut s, 1);
    // the outer edges of the top face: ask for the edges of the face looking up that are lines
    let top: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "normal": "+z", "extreme": "+z"}),
    ))
    .unwrap();
    let face = top["faces"][0]["id"].as_u64().unwrap();
    let edges: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "edge", "of_face": face, "edge_kind": "line"}),
    ))
    .unwrap();
    let ids: Vec<u64> = edges["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 4);
    let (e, t) = run(&mut s, "round_edges", json!({"size": 2, "edges": ids}));
    assert!(!e, "a round on a body of a link: {t}");
    let v1 = volume_of(&mut s, 1);
    assert!(v1 < v0 - 10.0, "the plate is rounded: {v0} -> {v1}");
    let list = ok(&mut s, "list_links", json!({}));
    assert!(list.contains("link 1:"), "the link stays: {list}");
    // the link is calculated again with more holes and the round is still there
    ok(&mut s, "edit_link", json!({"link": 1, "count": 3}));
    let v2 = volume_of(&mut s, 1);
    assert!(
        v2 < 40000.0 - 3.0 * std::f64::consts::PI * 9.0 * 10.0 - 10.0,
        "one hole fewer, the round stays: {v2}"
    );
    assert!(v2 > v1, "{v1} -> {v2}");
}

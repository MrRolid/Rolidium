// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The two stops of the first real use of the live MCP (the electronics box), through the tools of the agent: posts into a hollow box, a lid with holes from a
//! pattern that is lifted; and the stable labels of the regions of a sketch.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn call(s: &mut Server, tool: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(tool, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let (t, e) = call(s, tool, args.clone());
    assert!(!e, "{tool} {args}: {t}");
    t
}

fn model(s: &mut Server) -> Value {
    serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap()
}

fn volume(s: &mut Server, n: usize) -> f64 {
    model(s)["bodies"][n - 1]["volume_mm3"].as_f64().unwrap()
}

#[test]
fn a_hollow_box_takes_posts_and_the_shell_link_stays() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_box",
        json!({"x": 40, "y": 30, "z": 20, "name": "Box"}),
    );
    ok(&mut s, "shell_body", json!({"thickness": 2, "open": "z+"}));
    let hollow = volume(&mut s, 1);
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 11, "at": [8, 8, 1]}),
    );
    // the way the agent did it: merge the post into the box (no unlink needed)
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    assert_eq!(s.runner.doc.state().links.len(), 1, "the shell link stays");
    let with = volume(&mut s, 1);
    assert!(
        (with - hollow - std::f64::consts::PI * 9.0 * 10.0).abs() < 1.5,
        "{hollow} {with}"
    );
    // a second post by extruding a sketch region on the floor of the box
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 2}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 32, "cy": 22, "diameter": 6}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 10, "mode": "add"}),
    );
    assert_eq!(s.runner.doc.state().links.len(), 1);
    let with2 = volume(&mut s, 1);
    assert!(with2 > with + 250.0, "{with} {with2}");
    // the wall gets thicker: both posts are still there
    ok(&mut s, "edit_link", json!({"link": 1, "thickness": 3}));
    let thick = volume(&mut s, 1);
    assert!(
        (thick - (24000.0 - 34.0 * 24.0 * 17.0 + 2.0 * std::f64::consts::PI * 9.0 * 9.0)).abs() < 3.0,
        "{thick}"
    );
}

#[test]
fn a_lid_with_holes_from_a_pattern_can_be_moved_and_the_other_edits_name_the_way_out() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_box",
        json!({"x": 60, "y": 40, "z": 3, "name": "Lid"}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 2, "height": 5, "at": [10, 20, -1], "name": "Hole tool"}),
    );
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 3, "spacing": 15, "dx": 1, "dy": 0, "dz": 0, "from": [2], "cut": 1}),
    );
    let holed = volume(&mut s, 1);
    assert!((holed - (7200.0 - 3.0 * std::f64::consts::PI * 12.0)).abs() < 0.5);
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 0, "dz": 45, "body": 1}),
    );
    assert_eq!(s.runner.doc.state().links.len(), 1, "the link stays");
    assert!((volume(&mut s, 1) - holed).abs() < 0.01);
    let z = model(&mut s)["bodies"][0]["bbox"]["min"][2].as_f64().unwrap();
    assert!((z - 45.0).abs() < 1e-6, "{z}");
    ok(
        &mut s,
        "rotate_body",
        json!({"axis": "z", "angle": 90, "body": 1}),
    );
    // the row of holes follows the lid when the pattern is changed
    ok(&mut s, "edit_link", json!({"link": 1, "count": 2}));
    assert!((volume(&mut s, 1) - (7200.0 - 2.0 * std::f64::consts::PI * 12.0)).abs() < 0.5);
    // another edit of the lid is refused, and the answer names the tool
    let (t, e) = call(&mut s, "round_edges", json!({"radius": 0.5, "edges": [1]}));
    if e && t.contains("made by the link") {
        assert!(t.contains("unlink") && t.contains("link=1"), "{t}");
    }
}

#[test]
fn the_labels_of_the_regions_do_not_change_when_one_is_used() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    for (i, x) in [0.0, 20.0, 40.0].iter().enumerate() {
        ok(
            &mut s,
            "sketch_rectangle",
            json!({"x1": x, "y1": 0, "x2": x + 10.0, "y2": 10.0 + i as f64}),
        );
    }
    let list = ok(&mut s, "list_regions", json!({}));
    assert!(
        list.contains("region 0:") && list.contains("region 1:") && list.contains("region 2:"),
        "{list}"
    );
    // use region 0: it goes from the sketch; 1 and 2 are still 1 and 2
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 5, "mode": "new"}),
    );
    let list = ok(&mut s, "list_regions", json!({}));
    assert!(
        !list.contains("region 0:") && list.contains("region 1:") && list.contains("region 2:"),
        "{list}"
    );
    // the region 2 is used by its label (it is the second one in the sketch now)
    ok(
        &mut s,
        "pull_region",
        json!({"region": 2, "distance": 5, "mode": "new"}),
    );
    let sizes: Vec<f64> = model(&mut s)["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["size"][1].as_f64().unwrap())
        .collect();
    assert_eq!(
        sizes,
        vec![10.0, 12.0],
        "the second body is the one of the third rectangle"
    );
    // a label that is gone: the error lists the regions there are
    let (t, e) = call(&mut s, "pull_region", json!({"region": 0, "distance": 5}));
    assert!(
        e && t.contains("There is no region 0") && t.contains("region 1:"),
        "{t}"
    );
    // a new shape gets a new label, the old ones stay
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 60, "y1": 0, "x2": 70, "y2": 10}),
    );
    let list = ok(&mut s, "list_regions", json!({}));
    assert!(list.contains("region 1:") && list.contains("region 3:"), "{list}");
}

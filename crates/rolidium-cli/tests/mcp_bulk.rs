//! The MCP tools of 0.4.2: stable numbers, answers that tell only what changed, and the operations on many bodies or faces at once.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-bulk-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(120)).unwrap()
}

fn call(s: &mut Server, tool: &str, args: Value) -> Value {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).expect("an answer")).unwrap();
    assert!(ans.get("error").is_none(), "{tool}: {ans}");
    ans["result"].clone()
}

fn text(r: &Value) -> String {
    r["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "text")
        .map(|c| c["text"].as_str().unwrap().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = call(s, tool, args.clone());
    assert!(r["isError"].is_null(), "{tool} {args} failed: {}", text(&r));
    text(&r)
}

fn fails(s: &mut Server, tool: &str, args: Value) -> String {
    let r = call(s, tool, args.clone());
    assert_eq!(r["isError"], true, "{tool} {args} should fail: {}", text(&r));
    text(&r)
}

fn describe(s: &mut Server) -> Value {
    serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap()
}

fn numbers(s: &mut Server) -> Vec<u64> {
    describe(s)["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["number"].as_u64().unwrap())
        .collect()
}

fn bbox_min_x(s: &mut Server, n: u64) -> f64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({"body": n}))).unwrap();
    d["bodies"][0]["bbox"]["min"][0].as_f64().unwrap()
}

fn three_boxes(s: &mut Server) {
    for i in 0..3 {
        ok(s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
        if i > 0 {
            // the new body is the last one: put it aside
        }
    }
    ok(s, "move_body", json!({"dx": 20, "dy": 0, "dz": 0, "body": 2}));
    ok(s, "move_body", json!({"dx": 40, "dy": 0, "dz": 0, "body": 3}));
}

#[test]
fn move_body_answers_with_the_box_of_the_body_that_moved_not_of_the_last_one() {
    let mut s = server();
    three_boxes(&mut s);
    let t = ok(
        &mut s,
        "move_body",
        json!({"dx": 100, "dy": 0, "dz": 0, "body": 1}),
    );
    // body 1 now spans x 100..110; the last body of the document (3) spans 40..50
    assert!(t.contains("body 1") && t.contains("100.000"), "{t}");
    assert!(!t.contains("40.000 0.000 0.000 .. 50"), "{t}");
    // a copy: the answer is about the copy, with the name that was asked for
    let t = ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 50, "dz": 0, "body": 2, "copy": true, "name": "Spare"}),
    );
    assert!(t.contains("'Spare'") && t.contains("body 4"), "{t}");
    let d = describe(&mut s);
    assert_eq!(d["bodies"][3]["name"], "Spare");
}

#[test]
fn an_answer_tells_only_what_changed() {
    let mut s = server();
    three_boxes(&mut s);
    ok(&mut s, "rename_body", json!({"name": "Alpha", "body": 1}));
    ok(&mut s, "rename_body", json!({"name": "Gamma", "body": 3}));
    let t = ok(&mut s, "move_body", json!({"dx": 5, "dy": 0, "dz": 0, "body": 2}));
    assert!(t.contains("body 2"), "{t}");
    assert!(
        !t.contains("Alpha") && !t.contains("Gamma"),
        "unchanged bodies are not listed: {t}"
    );
    assert!(t.contains("Now 3 bodies"), "{t}");
}

#[test]
fn the_numbers_of_the_bodies_stay_when_another_body_is_deleted() {
    let mut s = server();
    three_boxes(&mut s);
    ok(&mut s, "delete_item", json!({"what": "body", "number": 1}));
    assert_eq!(numbers(&mut s), vec![2, 3]);
    // body 3 is still body 3
    assert!((bbox_min_x(&mut s, 3) - 40.0).abs() < 1e-6);
    // a new body gets a new number, not the one of the deleted body
    ok(&mut s, "add_box", json!({"x": 1, "y": 1, "z": 1}));
    assert_eq!(numbers(&mut s), vec![2, 3, 4]);
    // a number that is gone is answered with the bodies there are
    let e = fails(&mut s, "move_body", json!({"dx": 1, "dy": 0, "dz": 0, "body": 1}));
    assert!(
        e.contains("there is no body 1") && e.contains("2 '") && e.contains("4 '"),
        "{e}"
    );
    // undo brings the body back with its old number
    ok(&mut s, "undo", json!({}));
    ok(&mut s, "undo", json!({}));
    assert_eq!(numbers(&mut s), vec![1, 2, 3]);
}

#[test]
fn a_call_that_fails_does_not_use_up_numbers() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    fails(&mut s, "round_edges", json!({"size": 500, "edges": [0]}));
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    assert_eq!(numbers(&mut s), vec![1, 2]);
}

#[test]
fn bulk_move_colour_hide_rename_and_delete_work_on_a_list() {
    let mut s = server();
    three_boxes(&mut s);
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 30, "dz": 0, "bodies": [1, 3]}),
    );
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({"body": 3}))).unwrap();
    assert!((d["bodies"][0]["bbox"]["min"][1].as_f64().unwrap() - 30.0).abs() < 1e-6);
    let d: Value = serde_json::from_str(&ok(&mut s, "describe_model", json!({"body": 2}))).unwrap();
    assert!(d["bodies"][0]["bbox"]["min"][1].as_f64().unwrap().abs() < 1e-6);

    ok(&mut s, "set_color", json!({"color": "red", "bodies": [1, 2]}));
    ok(&mut s, "set_visible", json!({"state": "hide", "bodies": [2, 3]}));
    let d = describe(&mut s);
    assert_eq!(d["bodies"][0]["visible"], true);
    assert_eq!(d["bodies"][1]["visible"], false);
    assert_eq!(d["bodies"][2]["visible"], false);

    ok(
        &mut s,
        "rename_body",
        json!({"renames": [{"body": 1, "name": "Left"}, {"body": 3, "name": "Right"}]}),
    );
    let d = describe(&mut s);
    assert_eq!(d["bodies"][0]["name"], "Left");
    assert_eq!(d["bodies"][2]["name"], "Right");

    // all or nothing: a number that does not exist leaves everything as it was
    let e = fails(&mut s, "delete_item", json!({"what": "body", "numbers": [1, 9]}));
    assert!(e.contains("there is no body 9"), "{e}");
    assert_eq!(numbers(&mut s), vec![1, 2, 3]);
    ok(&mut s, "delete_item", json!({"what": "body", "numbers": [1, 3]}));
    assert_eq!(numbers(&mut s), vec![2]);
}

#[test]
fn many_faces_are_coloured_in_one_call() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let t = ok(
        &mut s,
        "set_face_color",
        json!({"faces": [0, 1, 2], "color": "orange"}),
    );
    assert!(t.contains("recoloured"), "{t}");
    let e = fails(
        &mut s,
        "set_face_color",
        json!({"faces": [0, 99], "color": "orange"}),
    );
    assert!(e.contains("no face 99"), "{e}");
}

#[test]
fn describe_is_short_by_default_and_full_in_parts() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let short = ok(&mut s, "describe_model", json!({}));
    assert!(!short.contains("\"faces\""), "{short}");
    let part: Value =
        serde_json::from_str(&ok(&mut s, "describe_model", json!({"body": 1, "limit": 4}))).unwrap();
    assert_eq!(part["bodies"][0]["faces"].as_array().unwrap().len(), 4);
    assert!(part["bodies"][0]["note"].as_str().unwrap().contains("offset 4"));
    let rest: Value = serde_json::from_str(&ok(
        &mut s,
        "describe_model",
        json!({"body": 1, "limit": 4, "offset": 4}),
    ))
    .unwrap();
    assert_eq!(rest["bodies"][0]["faces"].as_array().unwrap().len(), 2);
}

#[test]
fn a_loft_uses_only_the_sketches_that_are_named() {
    let mut s = server();
    // three circles on three planes; the loft joins sketches 1 and 3 and leaves sketch 2 alone
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 20}));
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 20}));
    ok(&mut s, "sketch_circle", json!({"cx": 50, "cy": 0, "diameter": 8}));
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 40}));
    ok(&mut s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 10}));
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "sketches": [1, 3]}),
    );
    assert!(t.contains("new"), "{t}");
    let d = describe(&mut s);
    assert_eq!(d["bodies"].as_array().unwrap().len(), 1);
    let v = d["bodies"][0]["volume_mm3"].as_f64().unwrap();
    // a truncated cone of height 40 between radii 10 and 5 is 7 330 mm3; the circle of sketch 2 (r 4, at x 50) is not part of it
    assert!((v - 7330.0).abs() < 400.0, "{v}");
    let e = fails(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "sketches": [1, 9]}),
    );
    assert!(e.contains("there is no sketch 9"), "{e}");
}

#[test]
fn many_circles_of_one_sketch_are_cut_in_one_call() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 60, "z": 10}));
    ok(&mut s, "start_sketch", json!({"on": "top", "body": 1}));
    let centres = [
        (10.0, 10.0),
        (30.0, 22.0),
        (55.0, 14.0),
        (80.0, 40.0),
        (20.0, 45.0),
        (65.0, 48.0),
    ];
    for (x, y) in centres {
        ok(&mut s, "sketch_circle", json!({"cx": x, "cy": y, "diameter": 6}));
    }
    let list = ok(&mut s, "list_regions", json!({}));
    assert!(list.contains("region"), "{list}");
    let t = ok(
        &mut s,
        "pull_region",
        json!({"regions": [0, 1, 2, 3, 4, 5], "distance": -10, "mode": "cut"}),
    );
    assert!(t.contains("6 regions"), "{t}");
    let d = describe(&mut s);
    let v = d["bodies"][0]["volume_mm3"].as_f64().unwrap();
    let want = 100.0 * 60.0 * 10.0 - 6.0 * std::f64::consts::PI * 9.0 * 10.0;
    assert!((v - want).abs() < 1.0, "{v} vs {want}");
    // one step of Undo takes all the holes back
    ok(&mut s, "undo", json!({}));
    let d = describe(&mut s);
    assert!((d["bodies"][0]["volume_mm3"].as_f64().unwrap() - 60000.0).abs() < 1e-6);
}

#[test]
fn several_faces_are_pulled_in_one_call() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 20}));
    let d: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "normal": "+x"}),
    ))
    .unwrap();
    let fx = d["faces"][0]["id"].as_u64().unwrap();
    let d: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "normal": "+z"}),
    ))
    .unwrap();
    let fz = d["faces"][0]["id"].as_u64().unwrap();
    ok(
        &mut s,
        "pull_face",
        json!({"faces": [fx, fz], "distance": 5, "mode": "add"}),
    );
    let d = describe(&mut s);
    // 25 x 20 x 25 = 12 500 (the box grew 5 mm along x and along z)
    assert!(
        (d["bodies"][0]["volume_mm3"].as_f64().unwrap() - 12500.0).abs() < 1e-3,
        "{d}"
    );
}

#[test]
fn a_pattern_cuts_several_bodies_at_once_and_leaves_no_link_and_no_tool() {
    let mut s = server();
    // two plates one above the other and a cylinder that goes through both
    ok(&mut s, "add_box", json!({"x": 100, "y": 30, "z": 5}));
    ok(&mut s, "add_box", json!({"x": 100, "y": 30, "z": 5}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 0, "dy": 0, "dz": 10, "body": 2}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 30, "at": [10, 15, -5]}),
    );
    let t = ok(
        &mut s,
        "linear_pattern",
        json!({"count": 4, "spacing": 25, "dx": 1, "dy": 0, "dz": 0, "from": [3], "cut": [1, 2], "free": true}),
    );
    assert!(t.contains("no link kept"), "{t}");
    assert_eq!(numbers(&mut s), vec![1, 2], "the cylinder is gone");
    let links = ok(&mut s, "list_links", json!({}));
    assert!(links.contains("no links"), "{links}");
    let d = describe(&mut s);
    let hole = std::f64::consts::PI * 9.0 * 5.0;
    for b in d["bodies"].as_array().unwrap() {
        let v = b["volume_mm3"].as_f64().unwrap();
        assert!((v - (15000.0 - 4.0 * hole)).abs() < 1.0, "{v}");
    }
    // without `free` the links stay (one for each target)
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 2, "height": 30, "at": [10, 5, -5]}),
    );
    let t = ok(
        &mut s,
        "linear_pattern",
        json!({"count": 2, "spacing": 30, "dx": 1, "dy": 0, "dz": 0, "from": [4], "cut": [1, 2]}),
    );
    assert!(t.contains("2 links"), "{t}");
}

#[test]
fn default_names_say_what_the_body_is() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 60, "z": 5}));
    ok(&mut s, "add_box", json!({"x": 30, "y": 30, "z": 30}));
    ok(&mut s, "add_cylinder", json!({"radius": 10, "height": 40}));
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 200, "cy": 0, "diameter": 20}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 30, "mode": "new"}),
    );
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 300, "y1": 0, "x2": 340, "y2": 20}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 25, "mode": "new"}),
    );
    let d = describe(&mut s);
    let names: Vec<&str> = d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["Plate", "Box", "Cylinder", "Cylinder 2", "Box 2"],
        "{names:?}"
    );
}

#[test]
fn the_material_of_the_document_is_set_in_one_step_and_new_bodies_have_it() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 100, "z": 10}));
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let t = ok(
        &mut s,
        "set_material",
        json!({"material": "PLA", "document": true}),
    );
    assert!(t.contains("PLA"), "{t}");
    let d = describe(&mut s);
    // 100 x 100 x 10 mm = 100 cm3 of PLA (1.24 g/cm3)
    assert!(
        (d["bodies"][0]["mass_g"].as_f64().unwrap() - 124.0).abs() < 0.01,
        "{d}"
    );
    // a body that is made later has it too, also one that a pull makes
    ok(&mut s, "add_cylinder", json!({"radius": 10, "height": 10}));
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 50}));
    ok(&mut s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 20}));
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 10, "mode": "new"}),
    );
    let d = describe(&mut s);
    for b in d["bodies"].as_array().unwrap() {
        let mass = b["mass_g"].as_f64().unwrap();
        let v = b["volume_mm3"].as_f64().unwrap();
        assert!((mass - v / 1000.0 * 1.24).abs() < 0.01, "{b}");
    }
    // a material of the analysis list, with a space in its name, for one body
    ok(
        &mut s,
        "set_material",
        json!({"material": "aluminium 6061-T6", "body": 2}),
    );
    let d = describe(&mut s);
    assert!(
        (d["bodies"][1]["mass_g"].as_f64().unwrap() - 1.0 * 2.7).abs() < 0.01,
        "{d}"
    );
    // the document material survives Undo of the later steps and a save and open
    ok(&mut s, "save_document", json!({"path": "mat.rolidium"}));
    ok(&mut s, "new_document", json!({}));
    ok(&mut s, "open_document", json!({"path": "mat.rolidium"}));
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    let d = describe(&mut s);
    let last = d["bodies"].as_array().unwrap().last().unwrap().clone();
    assert!(
        (last["mass_g"].as_f64().unwrap() - 1.24).abs() < 0.01,
        "a new body after opening the file: {last}"
    );
    let e = fails(&mut s, "set_material", json!({"material": "unobtainium"}));
    assert!(e.contains("the materials are"), "{e}");
}

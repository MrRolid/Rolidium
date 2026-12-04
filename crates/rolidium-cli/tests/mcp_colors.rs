//! The colours of bodies and of faces survive the operations that change a body.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-col-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(120)).unwrap()
}

fn call(s: &mut Server, tool: &str, args: Value) -> Value {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).expect("an answer")).unwrap();
    ans["result"].clone()
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = call(s, tool, args.clone());
    let t = r["content"][0]["text"].as_str().unwrap_or("").to_string();
    assert!(r["isError"].is_null(), "{tool} {args} failed: {t}");
    t
}

/// The colour of the body with this stable number and how many of its faces have a colour of their own.
fn colours(s: &Server, n: usize) -> ([f32; 3], usize) {
    let doc = &s.runner.doc;
    let b = doc
        .bodies()
        .iter()
        .find(|b| s.runner.body_label(b.id) == n)
        .unwrap_or_else(|| panic!("no body {n}"));
    (b.color, doc.face_colors_of(b.id).len())
}

fn steel_box(s: &mut Server) {
    ok(s, "add_box", json!({"x": 40, "y": 30, "z": 20}));
    ok(s, "set_color", json!({"color": "#336699", "body": 1}));
    ok(
        s,
        "set_face_color",
        json!({"face": "top", "color": "red", "body": 1}),
    );
    ok(
        s,
        "set_face_color",
        json!({"face": "front", "color": "green", "body": 1}),
    );
}

const BLUE: [f32; 3] = [0.2, 0.4, 0.6];

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn colours_survive_a_shell() {
    let mut s = server();
    steel_box(&mut s);
    ok(&mut s, "shell_body", json!({"thickness": 2, "open": "z+"}));
    let (c, faces) = colours(&s, 1);
    println!(
        "shell: body colour {c:?}, coloured faces {faces}, bodies {}",
        s.runner.doc.bodies().len()
    );
    for b in s.runner.doc.bodies() {
        println!("  body {} colour {:?}", s.runner.body_label(b.id), b.color);
    }
    assert!(close(c, BLUE), "the body colour is kept: {c:?}");
    assert!(faces >= 1, "the colours of faces stay: {faces}");
}

#[test]
fn colours_survive_boolean_operations_and_pulls() {
    let mut s = server();
    steel_box(&mut s);
    // a hole from a sketch on the top face
    ok(&mut s, "start_sketch", json!({"on": "top", "body": 1}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 20, "cy": 15, "diameter": 10}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": -20, "mode": "cut"}),
    );
    let (c, faces) = colours(&s, 1);
    println!("pull cut: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert!(faces >= 1, "faces after a pocket: {faces}");
    // a cylinder cut with combine
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 40, "at": [8, 8, -5]}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    );
    let (c, faces) = colours(&s, 1);
    println!("combine cut: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert!(faces >= 1, "faces after combine cut: {faces}");
    // merge another box
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 35, "dy": 10, "dz": 5, "body": 3}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [3]}),
    );
    let (c, faces) = colours(&s, 1);
    println!("combine merge: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert!(faces >= 1, "faces after combine merge: {faces}");
    // rounds
    ok(
        &mut s,
        "select_geometry",
        json!({"kind": "edge", "of_face": 0, "limit": 1}),
    );
}

#[test]
fn colours_survive_patterns_and_mirrors() {
    let mut s = server();
    steel_box(&mut s);
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 2, "height": 40, "at": [5, 5, -5]}),
    );
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 3, "spacing": 10, "dx": 1, "dy": 0, "dz": 0, "cut": 1, "from": [2]}),
    );
    let (c, faces) = colours(&s, 1);
    println!("pattern cut: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert!(faces >= 1, "faces after a pattern cut: {faces}");
}

#[test]
fn the_colours_of_the_faces_of_a_tool_body_come_with_it_into_a_merge() {
    let mut s = server();
    steel_box(&mut s);
    ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
    ok(
        &mut s,
        "move_body",
        json!({"dx": 40, "dy": 10, "dz": 5, "body": 2}),
    );
    ok(
        &mut s,
        "set_face_color",
        json!({"face": "top", "color": "yellow", "body": 2}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let (_, faces) = colours(&s, 1);
    println!("merge with coloured tool: {faces}");
    // the two faces of the target, the yellow top of the tool and the other four faces of the tool in the colour of the tool body (a merge keeps it)
    assert_eq!(faces, 7, "faces with a colour of their own");
}

#[test]
fn the_colours_of_faces_come_with_a_mirror_and_a_pattern_copy() {
    let mut s = server();
    steel_box(&mut s);
    ok(
        &mut s,
        "mirror_body",
        json!({"plane": "x", "at": -10, "keep": true, "name": "Twin"}),
    );
    let n = s.runner.doc.bodies().len();
    assert_eq!(n, 2);
    let (c, faces) = colours(&s, 2);
    println!("mirror: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert_eq!(faces, 2, "the mirror image has the coloured faces too");
    assert_eq!(s.runner.doc.bodies()[1].name, "Twin");
    ok(
        &mut s,
        "linear_pattern",
        json!({"count": 3, "spacing": 60, "dx": 0, "dy": 1, "dz": 0, "from": [1]}),
    );
    let last = s.runner.doc.bodies().len();
    let (c, faces) = colours(&s, last);
    println!("pattern copy: {c:?} {faces}");
    assert!(close(c, BLUE));
    assert_eq!(faces, 2, "a copy of a pattern has the coloured faces");
}

#[test]
fn colours_survive_shells_of_all_kinds() {
    for (label, args) in [
        ("closed", json!({"thickness": 2})),
        (
            "outwards",
            json!({"thickness": 2, "open": "z+", "outwards": true}),
        ),
        ("both", json!({"thickness": 2, "open": "z+", "both": true})),
        ("round", json!({"thickness": 2, "open": "z+", "round": true})),
        ("two openings", json!({"thickness": 2, "open": "z+ z-"})),
    ] {
        let mut s = server();
        steel_box(&mut s);
        // a second body first, so that the shelled body is not the first of the document
        ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
        ok(
            &mut s,
            "move_body",
            json!({"dx": 100, "dy": 0, "dz": 0, "body": 2}),
        );
        let mut a = args.clone();
        a["from"] = json!([1]);
        ok(&mut s, "shell_body", a);
        let (c, faces) = colours(&s, 1);
        println!("{label}: {c:?} {faces}");
        assert!(close(c, BLUE), "{label}: the body colour {c:?}");
    }
    // a shell of a rounded body
    let mut s = server();
    steel_box(&mut s);
    ok(&mut s, "round_edges", json!({"size": 3, "edges": [0]}));
    ok(&mut s, "shell_body", json!({"thickness": 2, "open": "z+"}));
    let (c, _) = colours(&s, 1);
    assert!(close(c, BLUE), "rounded: {c:?}");
}

/// The number of the faces of body `n` that have a colour of their own and the set of their colours.
fn own_colours(s: &Server, n: usize) -> Vec<[f32; 3]> {
    let doc = &s.runner.doc;
    let b = doc
        .bodies()
        .iter()
        .find(|b| s.runner.body_label(b.id) == n)
        .unwrap_or_else(|| panic!("no body {n}"));
    let mut c: Vec<[f32; 3]> = doc.face_colors_of(b.id).into_iter().map(|(_, c)| c).collect();
    c.dedup();
    c
}

/// A frame (grey) and a ring (orange body colour, one face red): the pattern that adds the ring to the frame keeps the colours on the faces of every copy, in all the variants.
#[test]
fn the_colours_of_a_pattern_that_adds_survive_for_free_and_for_a_link() {
    for free in [true, false] {
        let mut s = server();
        ok(&mut s, "add_box", json!({"x": 100, "y": 100, "z": 4}));
        ok(
            &mut s,
            "add_cylinder",
            json!({"radius": 6, "height": 10, "at": [20, 20, 0]}),
        );
        ok(&mut s, "set_color", json!({"color": "orange", "body": 2}));
        ok(
            &mut s,
            "set_face_color",
            json!({"face": "top", "color": "red", "body": 2}),
        );
        let mut args = json!({"count": 4, "angle": "full", "ax": 0, "ay": 0, "az": 1, "through": [50, 50, 0], "add": 1, "from": [2]});
        if free {
            args["free"] = json!(true);
        }
        ok(&mut s, "circular_pattern", args);
        let n = if free { 1 } else { 1 };
        let own = own_colours(&s, n);
        let orange = own
            .iter()
            .filter(|c| c[0] > 0.9 && c[1] > 0.4 && c[1] < 0.7 && c[2] < 0.2)
            .count();
        let red = own.iter().filter(|c| c[0] > 0.7 && c[1] < 0.2).count();
        assert!(
            orange >= 1 && red >= 1,
            "free={free}: the colours of the faces of the added pieces are kept: {own:?}"
        );
        let faces = s.runner.doc.face_colors_of(s.runner.doc.bodies()[0].id).len();
        // four copies: each has a side face and a red top, so at least 8 coloured faces
        assert!(
            faces >= 8,
            "free={free}: {faces} faces with a colour of their own"
        );
    }
}

/// A merge keeps the colour of every source body on the faces that come from it (the tool is green, the target blue).
#[test]
fn a_merge_keeps_the_colour_of_each_body_on_its_faces() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 40, "y": 40, "z": 10}));
    ok(&mut s, "set_color", json!({"color": "#336699", "body": 1}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 5, "height": 20, "at": [20, 20, 5]}),
    );
    ok(&mut s, "set_color", json!({"color": "green", "body": 2}));
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    let own = own_colours(&s, 1);
    assert!(
        own.iter().any(|c| c[1] > 0.4 && c[0] < 0.2),
        "the faces of the green cylinder are green: {own:?}"
    );
    // the target colour stays the body colour, the box faces are not coloured on their own
    assert!(
        colours(&s, 1).1 >= 2,
        "the side and the top of the cylinder: {:?}",
        colours(&s, 1)
    );
    // the other choice: every face the colour of the target
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 40, "y": 40, "z": 10}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 5, "height": 20, "at": [20, 20, 5]}),
    );
    ok(&mut s, "set_color", json!({"color": "green", "body": 2}));
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2], "target_colors": true}),
    );
    assert_eq!(colours(&s, 1).1, 0);
}

/// A mirror that merges (the copy joins the body) keeps the colours of the faces of the copy.
#[test]
fn a_mirror_that_merges_keeps_the_colours_of_the_faces() {
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 20, "y": 20, "z": 10}));
    ok(
        &mut s,
        "set_face_color",
        json!({"face": "top", "color": "red", "body": 1}),
    );
    ok(&mut s, "set_color", json!({"color": "orange", "body": 1}));
    let before = colours(&s, 1).1;
    ok(
        &mut s,
        "mirror_body",
        json!({"plane": "x", "at": 20, "merge": true, "from": [1]}),
    );
    let after = colours(&s, 1).1;
    assert!(
        after >= before,
        "the red top is on the merged body: {before} then {after}"
    );
    let own = own_colours(&s, 1);
    assert!(own.iter().any(|c| c[0] > 0.7 && c[1] < 0.2), "red kept: {own:?}");
}

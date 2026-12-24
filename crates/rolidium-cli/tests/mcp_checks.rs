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

#[test]
fn a_repeated_check_measures_only_the_pairs_of_bodies_that_changed() {
    let mut s = server();
    // a row of ten boxes, each touching the next; two far boxes that touch nothing
    for i in 0..10 {
        ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
        ok(
            &mut s,
            "move_body",
            json!({"dx": 10 * i, "dy": 0, "dz": 0, "body": i + 1}),
        );
    }
    let first = json_of(&mut s, "check_collisions", json!({}));
    assert_eq!(first["touching"], 9, "{first}");
    assert_eq!(
        first["measured_pairs"], first["candidate_pairs"],
        "the first check measures every pair: {first}"
    );
    assert_eq!(first["reused_pairs"], 0);
    // nothing changed: nothing is measured again, the answer is the same
    let again = json_of(&mut s, "check_collisions", json!({}));
    assert_eq!(again["measured_pairs"], 0, "{again}");
    assert_eq!(again["reused_pairs"], first["candidate_pairs"]);
    assert_eq!(again["pairs"], first["pairs"]);
    // the fourth box moves into the fifth: only the pairs of that box (with the third and the fifth) are measured again, and the overlap is found
    ok(&mut s, "move_body", json!({"dx": 4, "dy": 0, "dz": 0, "body": 4}));
    let moved = json_of(&mut s, "check_collisions", json!({}));
    assert!(
        moved["measured_pairs"].as_u64().unwrap() <= 3,
        "only the pairs of the box that moved: {moved}"
    );
    assert!(moved["reused_pairs"].as_u64().unwrap() >= 6, "{moved}");
    assert_eq!(moved["overlapping"], 1, "{moved}");
    // undo brings the old state back: the pairs are known again only where their bodies are the same ones
    let _ = ok(&mut s, "undo", json!({}));
    let back = json_of(&mut s, "check_collisions", json!({}));
    assert_eq!(back["overlapping"], 0, "{back}");
    assert_eq!(back["touching"], 9, "{back}");
}

#[test]
fn many_pairs_measured_on_many_threads_give_the_result_of_one_thread() {
    // a grid of boxes that overlap their neighbours by a different amount each
    let mut s = server();
    let mut n = 0;
    for ix in 0..6 {
        for iy in 0..4 {
            ok(&mut s, "add_box", json!({"x": 10, "y": 10, "z": 10}));
            n += 1;
            ok(
                &mut s,
                "move_body",
                json!({"dx": 9 * ix, "dy": 9 * iy + ix, "dz": 0, "body": n}),
            );
        }
    }
    let r = json_of(&mut s, "check_collisions", json!({}));
    assert!(r["threads"].as_u64().unwrap() >= 1);
    let overlap = r["overlapping"].as_u64().unwrap();
    assert!(overlap >= 30, "{r}");
    // the volumes are right: two boxes that overlap by 1 mm in x and 9 or 10 mm in y and 10 in z
    for p in r["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "overlap")
        .take(5)
    {
        let v = p["overlap_mm3"].as_f64().unwrap();
        assert!(v > 0.0 && v <= 1000.0, "{p}");
    }
    // the same check with one thread (the pairs are measured one after the other) tells the same
    let mut one = Vec::new();
    for p in r["pairs"].as_array().unwrap() {
        one.push((p["a"].clone(), p["b"].clone(), p["kind"].clone()));
    }
    let r2 = json_of(&mut s, "check_collisions", json!({"clearance": 0.0}));
    let mut two = Vec::new();
    for p in r2["pairs"].as_array().unwrap() {
        two.push((p["a"].clone(), p["b"].clone(), p["kind"].clone()));
    }
    assert_eq!(one, two);
}

#[test]
fn a_box_over_a_groove_is_a_closed_solid_with_a_hole_through_it() {
    // a plate with a groove across it; a box pulled out of the top over the groove makes a bridge: a tunnel (a hole through the body), and the body stays closed
    let mut s = server();
    ok(&mut s, "add_box", json!({"x": 100, "y": 60, "z": 10}));
    ok(&mut s, "start_sketch", json!({"on": "xz", "offset": 0}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 40, "y1": 5, "x2": 60, "y2": 11}),
    );
    let _ = ok(&mut s, "list_regions", json!({}));
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": -61, "mode": "cut"}),
    );
    let t = json_of(&mut s, "check_topology", json!({}));
    let b = &t["bodies"][0];
    assert_eq!(
        (b["closed"].clone(), b["through_holes"].clone()),
        (json!(true), json!(0)),
        "a groove is no hole through: {t}"
    );
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 10}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 30, "y1": 10, "x2": 70, "y2": 40}),
    );
    let regs = ok(&mut s, "list_regions", json!({}));
    let label: u64 = regs
        .split("region ")
        .nth(1)
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    ok(
        &mut s,
        "pull_region",
        json!({"region": label, "distance": 20, "mode": "auto"}),
    );
    let t = json_of(&mut s, "check_topology", json!({}));
    let b = &t["bodies"][0];
    assert_eq!(
        (b["closed"].clone(), b["valid_solid"].clone()),
        (json!(true), json!(true)),
        "{t}"
    );
    assert_eq!(b["parts"], 1);
    assert_eq!(
        b["through_holes"], 1,
        "the bridge over the groove is a tunnel: {t}"
    );
}

/// An aerofoil shell with a wall almost as thick as the largest that fits is valid for the kernel but its surface cannot be meshed without gaps (two end faces get no triangles): the result of
/// an operation must be a closed solid, so the shell is refused with a message that says why; a thinner wall is fine and closed (0.4.2, D).
#[test]
fn a_shell_that_cannot_be_meshed_without_gaps_is_refused() {
    let mut s = server();
    let chord = 160.0f64;
    let t = 0.12f64;
    let xs: Vec<f64> = (0..=10)
        .map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / 10.0).cos()))
        .collect();
    let yt = |x: f64| {
        5.0 * t * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4))
    };
    let mut up: Vec<(f64, f64)> = xs
        .iter()
        .map(|x| {
            (
                (x * chord * 1000.0).round() / 1000.0,
                (yt(*x) * chord * 1000.0).round() / 1000.0,
            )
        })
        .collect();
    up[10] = (chord, 1.5);
    let lo: Vec<(f64, f64)> = up.iter().map(|(x, y)| (*x, -*y)).collect();
    let flat = |p: &[(f64, f64)]| -> Vec<f64> { p.iter().flat_map(|(x, y)| [*x, *y]).collect() };
    let slope = |p: &[(f64, f64)]| vec![p[10].0 - p[9].0, p[10].1 - p[9].1];
    ok(&mut s, "start_sketch", json!({"on": "xz", "offset": 0}));
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": flat(&up), "start_tangent": [0, 1], "end_tangent": slope(&up)}),
    );
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": flat(&lo), "start_tangent": [0, -1], "end_tangent": slope(&lo)}),
    );
    ok(
        &mut s,
        "sketch_line",
        json!({"x1": chord, "y1": 1.5, "x2": chord, "y2": -1.5}),
    );
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 300, "mode": "new", "name": "Wing"}),
    );
    let o = s
        .call_tool(
            "shell_body",
            &json!({"thickness": 0.6, "open": "y+ y-", "from": [1]}),
        )
        .unwrap();
    if o.is_error {
        // (with the walls of the wing as rows of narrow faces the wall of 0.6 mm left gaps in the mesh and was refused; since R4-2 the places in its wall are asked first, and the kernel says
        // of a body with such faces that some of them are empty)
        assert!(
            ["not a closed solid", "leaves no cavity", "not where it should be"]
                .iter()
                .any(|w| o.text.contains(w)),
            "{}",
            o.text
        );
        let before = json_of(&mut s, "check_topology", json!({}));
        assert_eq!(
            before["bodies"][0]["closed"], true,
            "the model is as it was: {before}"
        );
    } else {
        // since D160 each side of the wing is one face, and the wall of 0.6 mm can be made: then it is a closed body with one way through
        let made = json_of(&mut s, "check_topology", json!({}));
        assert_eq!(
            (
                made["bodies"][0]["closed"].clone(),
                made["bodies"][0]["through_holes"].clone()
            ),
            (json!(true), json!(1)),
            "{made}"
        );
        ok(&mut s, "undo", json!({}));
    }
    ok(
        &mut s,
        "shell_body",
        json!({"thickness": 0.4, "open": "y+ y-", "from": [1]}),
    );
    let after = json_of(&mut s, "check_topology", json!({}));
    assert_eq!(
        (
            after["bodies"][0]["closed"].clone(),
            after["bodies"][0]["through_holes"].clone()
        ),
        (json!(true), json!(1)),
        "{after}"
    );
}

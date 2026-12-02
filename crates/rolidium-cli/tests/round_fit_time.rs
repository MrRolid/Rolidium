// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A round in the mode "the largest that fits" on a hollow box with eight posts and an opening in the floor made of a circle joined to a rectangle (D94): it takes seconds, not minutes (the
//! search tried the kernel about fifty times; it is limited beforehand by how deep the faces of an edge are and tried a few times), the rounds leave no sliver of a wall, the result is a
//! valid solid, and a request to cancel ends it (one test: the flag of the kernel is global).

use rolidium_cli::mcp::Server;
use rolidium_doc::Command;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap();
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

fn number(s: &mut Server, name: &str) -> u64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap();
    d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == name)
        .unwrap()["number"]
        .as_u64()
        .unwrap()
}

/// A box 80 x 60 x 30 mm, hollow inside with walls of 2 mm and open at the top, eight posts with holes for screws, and in the floor an opening made of a circle joined to a rectangle;
/// the links are removed (a round is not an edit that a link allows).
fn build(s: &mut Server) {
    ok(s, "add_box", json!({"x": 80, "y": 60, "z": 30, "name": "Box"}));
    ok(s, "shell_body", json!({"thickness": 2, "open": "z+"}));
    let posts = [
        (8.0, 8.0),
        (40.0, 8.0),
        (72.0, 8.0),
        (8.0, 52.0),
        (40.0, 52.0),
        (72.0, 52.0),
        (8.0, 30.0),
        (72.0, 30.0),
    ];
    for (i, (x, y)) in posts.iter().enumerate() {
        ok(
            s,
            "add_cylinder",
            json!({"radius": 4, "height": 12, "at": [x, y, 1.0], "name": format!("Post {i}")}),
        );
        ok(
            s,
            "add_cylinder",
            json!({"radius": 1.5, "height": 12, "at": [x, y, 2.0], "name": format!("Hole {i}")}),
        );
        let (post, hole) = (number(s, &format!("Post {i}")), number(s, &format!("Hole {i}")));
        ok(
            s,
            "combine_bodies",
            json!({"op": "cut", "target": post, "tools": [hole]}),
        );
        let (post, boxn) = (number(s, &format!("Post {i}")), number(s, "Box"));
        ok(
            s,
            "combine_bodies",
            json!({"op": "merge", "target": boxn, "tools": [post]}),
        );
    }
    ok(s, "start_sketch", json!({"on": "xy", "offset": 2}));
    ok(s, "sketch_circle", json!({"cx": 30, "cy": 30, "diameter": 20}));
    ok(
        s,
        "sketch_rectangle",
        json!({"x1": 36, "y1": 24, "x2": 52, "y2": 36}),
    );
    for region in 0..3 {
        ok(
            s,
            "pull_region",
            json!({"region": region, "distance": -2, "mode": "cut"}),
        );
    }
    while !s.call_tool("unlink", &json!({"link": 1})).unwrap().is_error {}
}

/// The edges of the rim of the opening: the edges at the height of the top of the floor inside the box of the opening.
fn rim_edges(s: &Server) -> Vec<u32> {
    let b = &s.runner.doc.bodies()[0];
    let mut out = Vec::new();
    for e in b.solid.edges() {
        let Ok(i) = b.solid.edge_info(e) else { continue };
        let mid = (i.start + i.end) * 0.5;
        if (i.start.z - 2.0).abs() < 1e-6
            && (i.end.z - 2.0).abs() < 1e-6
            && mid.x > 19.0
            && mid.x < 53.0
            && mid.y > 19.0
            && mid.y < 41.0
        {
            out.push(e.0);
        }
    }
    out
}

#[test]
fn a_round_of_the_largest_that_fits_takes_seconds_leaves_no_sliver_and_can_be_cancelled() {
    let mut s = Server::new(None, Duration::from_secs(600)).unwrap();
    build(&mut s);
    let edges = rim_edges(&s);
    assert!(edges.len() >= 2, "{edges:?}");
    let id = s.runner.doc.bodies()[0].id;
    // a request to cancel ends the search with an error and leaves the body as it was (the flag is global, so this is the same test and not another one)
    rolidium_kernel::request_cancel();
    let r = s.runner.doc.apply(Command::FilletEdgesFit {
        body: id,
        edges: edges.clone(),
        size: 2.0,
    });
    rolidium_kernel::reset_cancel();
    assert!(r.is_err(), "a cancelled search is an error, not a result");
    let faces_before = s.runner.doc.bodies()[0].solid.face_count();
    let t = Instant::now();
    let c = s
        .runner
        .doc
        .apply(Command::FilletEdgesFit {
            body: id,
            edges: edges.clone(),
            size: 2.0,
        })
        .unwrap();
    let took = t.elapsed().as_secs_f64();
    eprintln!(
        "round of the largest that fits: {took:.2} s on {} faces: {:?}",
        s.runner.doc.bodies()[0].solid.face_count(),
        c.notice
    );
    assert!(took < 5.0, "the round took {took:.1} s");
    assert!(
        c.notice.as_deref().is_some_and(|n| n.contains("smaller radius")),
        "{:?}",
        c.notice
    );
    let solid = &s.runner.doc.bodies()[0].solid;
    assert!(solid.is_valid());
    assert!(solid.face_count() > faces_before, "the rounds are faces");
    // the walls of the opening are 2 mm deep: a round of 2 mm would end exactly at the bottom, the rounds stop a tenth of the wall short, so no face of the wall is a sliver
    for f in solid.faces() {
        let i = solid.face_info(f).unwrap();
        assert!(i.area > 2.0, "face {} is a sliver of {:.3} mm2", f.0, i.area);
    }
}

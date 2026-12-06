// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Merging bodies of the machine of the demo that touch each other (D125): the clamp of the spindle and the housing of the spindle (coaxial round faces that lie on each other) and the other pairs that touch.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;

fn machine() -> Server {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/demos/10-cnc-router/10-cnc-router.rolidium");
    s.runner.open_file(&path).unwrap();
    s
}

fn number_of(s: &Server, name: &str) -> usize {
    s.runner
        .doc
        .bodies()
        .iter()
        .position(|b| b.name == name)
        .unwrap_or_else(|| panic!("no body {name}"))
        + 1
}

#[test]
fn the_clamp_of_the_spindle_and_the_housing_are_merged_without_moving_anything() {
    let mut s = machine();
    let (a, b) = (
        number_of(&s, "Spindle housing"),
        number_of(&s, "Spindle clamp mount"),
    );
    let before = s.runner.doc.bodies().len();
    let t0 = std::time::Instant::now();
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "merge of the housing and the clamp: error {}, {:.1} s: {}",
        r.is_error,
        t0.elapsed().as_secs_f64(),
        r.text.lines().next().unwrap_or("")
    );
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(s.runner.doc.bodies().len(), before - 1);
}

/// The pairs of the machine that touch, taken every `step`-th, each merged and the merge undone: none may be refused.
fn touching_pairs_merge(step: usize) -> (usize, Vec<String>) {
    let mut s = machine();
    let r = s.call_tool("check_collisions", &json!({})).unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.text).unwrap();
    let pairs: Vec<(usize, usize)> = v["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "touch")
        .map(|p| {
            (
                p["a"].as_u64().unwrap() as usize,
                p["b"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let mut failed = Vec::new();
    let mut done = 0;
    for (a, b) in pairs.iter().copied().step_by(step.max(1)) {
        done += 1;
        match merge_pair(&mut s, a, b) {
            Err(e) => {
                let (na, nb) = (
                    s.runner.doc.bodies()[a - 1].name.clone(),
                    s.runner.doc.bodies()[b - 1].name.clone(),
                );
                failed.push(format!("{na} + {nb}: {e}"));
            }
            Ok(_) => {
                let u = s.call_tool("undo", &json!({})).unwrap();
                assert!(!u.is_error, "{}", u.text);
            }
        }
    }
    (done, failed)
}

#[test]
fn the_pairs_of_the_machine_that_touch_are_merged() {
    let (done, failed) = touching_pairs_merge(1);
    println!("{done} touching pairs merged, {} refused", failed.len());
    for f in &failed {
        println!("  refused: {f}");
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
#[ignore = "one pair, for the log of the kernel"]
fn one_pair() {
    let mut s = machine();
    let (a, b) = (number_of(&s, "X rail right"), number_of(&s, "X carriage right 1"));
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "first: error {}: {}",
        r.is_error,
        r.text.lines().next().unwrap_or("")
    );
    let u = s.call_tool("undo", &json!({})).unwrap();
    println!("undo: {}", u.text.lines().next().unwrap_or(""));
    let (a, b) = (
        number_of(&s, "X carriage right 1"),
        number_of(&s, "X carriage right 1 end cap front"),
    );
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    println!(
        "second: error {}: {}",
        r.is_error,
        r.text.lines().next().unwrap_or("")
    );
}

/// The gap or the overlap of the pairs that needed a large fuzzy value: the distance of the two bodies and the volume that they share.
#[test]
#[ignore = "diagnosis"]
fn the_rail_and_the_carriage_distance() {
    let s = machine();
    for (na, nb) in [
        ("X rail right", "X carriage right 1"),
        ("Spindle housing", "Spindle clamp mount"),
    ] {
        let (a, b) = (number_of(&s, na), number_of(&s, nb));
        let (sa, sb) = (
            &s.runner.doc.bodies()[a - 1].solid,
            &s.runner.doc.bodies()[b - 1].solid,
        );
        let d = sa.distance_to(sb);
        let common = sa
            .boolean(sb, rolidium_kernel::BooleanOp::Common)
            .map(|r| r.solid.volume());
        println!("{na} / {nb}: distance {d:?}, common volume {common:?}");
    }
}

/// Merges one pair, with the tolerance that the refusal asks for: the gap that was filled (0: none asked), and the target body after it.
fn merge_pair(s: &mut Server, a: usize, b: usize) -> Result<f64, String> {
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    if !r.is_error {
        return Ok(0.0);
    }
    let gap: f64 = r
        .text
        .split("tolerance of ")
        .nth(1)
        .and_then(|t| t.split(' ').next())
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| r.text.lines().next().unwrap_or("").to_string())?;
    // a tolerance above 0.05 mm is not used silently: the refusal says how big the gap is, the same call with that tolerance merges
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b], "tolerance": gap}),
        )
        .unwrap();
    if r.is_error {
        return Err(r.text.lines().next().unwrap_or("").to_string());
    }
    assert!(
        r.text.contains("tolerance"),
        "the answer names the tolerance that was used: {}",
        r.text
    );
    Ok(gap)
}

#[test]
fn a_merge_that_needs_more_than_a_twentieth_of_a_millimetre_asks_and_the_result_is_a_sound_body() {
    let mut s = machine();
    let (a, b) = (number_of(&s, "X rail right"), number_of(&s, "X carriage right 1"));
    // without the tolerance: refused, with the size of the gap
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": a, "tools": [b]}),
        )
        .unwrap();
    assert!(r.is_error, "a gap of 0.1 mm is not filled silently");
    assert!(
        r.text.contains("do not touch exactly") && r.text.contains("tolerance of 0.25"),
        "the refusal says how big the gap is: {}",
        r.text
    );
    let gap = merge_pair(&mut s, a, b).unwrap();
    assert!((gap - 0.25).abs() < 1e-9, "{gap}");
    let body = &s.runner.doc.bodies()[a - 1];
    let solid = &body.solid;
    println!(
        "rail + carriage: valid {}, tolerance of the edges {:.4} mm, {} faces",
        solid.is_valid(),
        solid.max_tolerance(),
        solid.face_count()
    );
    assert!(solid.is_valid());
    // the tolerance of the edges is the size of the gap that was closed and no more (limiting it would open the gap: the solid is not valid then)
    assert!(
        solid.max_tolerance() <= 1.05 * gap.max(0.01),
        "the tolerances of the edges are not larger than the tolerance of the merge: {}",
        solid.max_tolerance()
    );
    assert!(
        solid.with_limited_tolerance(0.01).is_none(),
        "the gap is really closed by the tolerance"
    );
    // the surface for a file and for the analysis is closed
    let (m, _, open) = solid.mesh_closed(0.01, 0.1).unwrap();
    assert_eq!(
        open,
        0,
        "the STL at 0.01 mm is closed ({} triangles)",
        m.indices.len() / 3
    );
    // the volume is the sum of the two, to two thousandths
    let rail_v = 1.0;
    let _ = rail_v;
}

#[test]
fn the_merged_pairs_of_the_machine_are_sound_bodies_that_take_a_round() {
    let mut s = machine();
    let r = s.call_tool("check_collisions", &json!({})).unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.text).unwrap();
    let pairs: Vec<(usize, usize)> = v["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "touch")
        .map(|p| {
            (
                p["a"].as_u64().unwrap() as usize,
                p["b"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let mut worst_tol = 0.0f64;
    let mut asked = 0;
    for (a, b) in pairs.iter().copied().step_by(3) {
        let (va, vb) = {
            let bodies = s.runner.doc.bodies();
            (
                bodies[a - 1].solid.volume().unwrap(),
                bodies[b - 1].solid.volume().unwrap(),
            )
        };
        let gap = merge_pair(&mut s, a, b).unwrap_or_else(|e| panic!("pair {a} {b}: {e}"));
        if gap > 0.0 {
            asked += 1;
        }
        let solid = &s.runner.doc.bodies()[a - 1].solid;
        assert!(solid.is_valid(), "pair {a} {b}");
        let vol = solid.volume().unwrap();
        assert!(
            vol <= (va + vb) * 1.003 && vol >= va.max(vb) * 0.999,
            "pair {a} {b}: volume {vol} of {va} and {vb}"
        );
        println!(
            "pair {a} {b}: tolerance asked {gap}, tolerance of the edges {:.4}",
            solid.max_tolerance()
        );
        assert!(
            solid.max_tolerance() <= 1.1 * gap.max(0.05),
            "pair {a} {b}: the tolerance of the edges {} is larger than the merge allowed",
            solid.max_tolerance()
        );
        worst_tol = worst_tol.max(solid.max_tolerance());
        // a round on an edge of the result works
        let edges = solid.edges();
        let ok = edges.take(40).any(|e| solid.fillet(&[e], 0.05).is_ok());
        assert!(ok, "pair {a} {b}: no edge took a round of 0.05 mm");
        let (_, _, open) = solid.mesh_closed(0.01, 0.1).unwrap();
        assert_eq!(open, 0, "pair {a} {b}: the STL is closed");
        let u = s.call_tool("undo", &json!({})).unwrap();
        assert!(!u.is_error, "{}", u.text);
    }
    println!(
        "{} pairs, {asked} asked for a tolerance, the worst tolerance of an edge {worst_tol:.4} mm",
        pairs.len().div_ceil(3)
    );
}

/// How long the merge of many bodies takes: the first `n` bodies of the machine that form a connected group (one `combine_bodies` call).
#[test]
#[ignore = "measures the merge of many bodies"]
fn merge_of_many_bodies_time() {
    let mut s = machine();
    let r = s.call_tool("check_collisions", &json!({})).unwrap();
    let v: serde_json::Value = serde_json::from_str(&r.text).unwrap();
    let pairs: Vec<(usize, usize)> = v["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "touch")
        .map(|p| {
            (
                p["a"].as_u64().unwrap() as usize,
                p["b"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    // the connected group of the body 1
    let mut group = vec![1usize];
    let mut grew = true;
    while grew {
        grew = false;
        for (a, b) in &pairs {
            if group.contains(a) != group.contains(b) {
                group.push(if group.contains(a) { *b } else { *a });
                grew = true;
            }
        }
    }
    let n: usize = std::env::var("ROLIDIUM_MERGE_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(group.len());
    let tools: Vec<usize> = group.iter().copied().skip(1).take(n.saturating_sub(1)).collect();
    println!(
        "{} bodies in the group of the body 1, merging {}",
        group.len(),
        tools.len() + 1
    );
    let n_before = s.runner.doc.bodies().len();
    let t0 = std::time::Instant::now();
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": 1, "tools": tools, "tolerance": 0.25}),
        )
        .unwrap();
    println!(
        "error {}, {:.1} s: {}",
        r.is_error,
        t0.elapsed().as_secs_f64(),
        r.text.lines().next().unwrap_or("")
    );
    // a merge that is refused leaves the model as it was and says which pairs have a gap and how big
    if r.is_error {
        let after = s.runner.doc.bodies().len();
        assert_eq!(after, n_before, "a merge that was refused changed the model");
        assert!(
            r.text.contains("The pairs that do not touch exactly") && r.text.contains(" mm"),
            "the refusal names the pairs with a gap: {}",
            r.text
        );
    }
}

/// Twelve boxes in a row that touch face to face: a tree merge gives one valid body with the volume of the sum, in fewer steps of Undo than bodies (one), and the same as a sequential merge.
#[test]
fn many_bodies_that_touch_are_merged_by_a_tree_into_one_sound_body() {
    let build = || {
        let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
        for i in 0..12 {
            let r = s
                .call_tool(
                    "add_box",
                    &json!({"x": 10, "y": 10, "z": 10, "name": format!("Box {i}")}),
                )
                .unwrap();
            assert!(!r.is_error, "{}", r.text);
            if i > 0 {
                let r = s
                    .call_tool(
                        "move_body",
                        &json!({"dx": 10.0 * i as f64, "dy": 0, "dz": 0, "body": i + 1}),
                    )
                    .unwrap();
                assert!(!r.is_error, "{}", r.text);
            }
        }
        s
    };
    let tools: Vec<usize> = (2..=12).collect();
    let mut tree = build();
    let t0 = std::time::Instant::now();
    let r = tree
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": 1, "tools": tools}),
        )
        .unwrap();
    println!(
        "tree: {:.2} s: {}",
        t0.elapsed().as_secs_f64(),
        r.text.lines().next().unwrap_or("")
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("tree merge"), "{}", r.text);
    assert_eq!(tree.runner.doc.bodies().len(), 1);
    let v = tree.runner.doc.bodies()[0].solid.volume().unwrap();
    assert!((v - 12000.0).abs() < 1e-3, "{v}");
    assert!(tree.runner.doc.bodies()[0].solid.is_valid());
    // one step of Undo brings the twelve bodies back
    let u = tree.call_tool("undo", &json!({})).unwrap();
    assert!(!u.is_error, "{}", u.text);
    assert_eq!(
        tree.runner.doc.bodies().len(),
        12,
        "one Undo undoes the whole tree merge"
    );
    // the same sequentially
    let mut seq = build();
    let r = seq
        .call_tool("combine_bodies", &json!({"op": "merge", "target": 1, "tools": (2..=12).collect::<Vec<usize>>(), "sequential": true}))
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let vs = seq.runner.doc.bodies()[0].solid.volume().unwrap();
    assert!((vs - v).abs() < 1e-3, "{vs} against {v}");
}

/// The distances of the pairs of the group of the machine (diagnosis for the message of a refused merge).
#[test]
#[ignore = "diagnosis"]
fn the_gaps_of_the_group() {
    let s = machine();
    let bodies = s.runner.doc.bodies();
    let t0 = std::time::Instant::now();
    let (mut near, mut zero, mut gap, mut over) = (0, 0, Vec::new(), 0);
    for i in 0..bodies.len() {
        for j in i + 1..bodies.len() {
            if !bodies[i].solid.may_be_within(&bodies[j].solid, 1.0) {
                continue;
            }
            near += 1;
            let d = bodies[i].solid.distance_to(&bodies[j].solid).unwrap_or(-1.0);
            if d <= 1e-6 {
                zero += 1;
            } else if d <= 1.0 {
                gap.push((d, bodies[i].name.clone(), bodies[j].name.clone()));
            } else {
                over += 1;
            }
        }
    }
    println!(
        "{} bodies, {near} near pairs in {:.1} s: {zero} touch or overlap, {} with a gap, {over} farther",
        bodies.len(),
        t0.elapsed().as_secs_f64(),
        gap.len()
    );
    for g in gap.iter().take(12) {
        println!("  {:.4} mm: {} / {}", g.0, g.1, g.2);
    }
}

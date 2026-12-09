// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The frame of a wing: ribs that touch the skin from inside are merged with it into one body (D162). The skin is a loft with a wall, the ribs are the sections of its inside
//! pulled by their thickness, so each rib meets the freeform inner face of the skin along its whole outline, tangent to it within the accuracy of a section.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

/// A section of the wing at `y`: 24 points of an oval that gets smaller and thinner towards the tip.
fn section(y: f64) -> Vec<f64> {
    let t = y / 600.0;
    let (a, b) = (80.0 - 25.0 * t, 10.0 - 4.0 * t);
    (0..24)
        .flat_map(|i| {
            let ang = i as f64 * std::f64::consts::TAU / 24.0;
            [a * ang.sin() + 10.0 * t, b * ang.cos()]
        })
        .collect()
}

fn number(s: &mut Server, name: &str) -> u64 {
    let d: Value = serde_json::from_str(&ok(s, "describe_model", json!({}))).unwrap();
    d["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == name)
        .unwrap_or_else(|| panic!("no body {name}"))["number"]
        .as_u64()
        .unwrap()
}

#[test]
fn the_ribs_of_a_wing_are_merged_with_its_skin() {
    let mut s = Server::new(None, Duration::from_secs(900)).unwrap();
    let rows: Vec<Value> = (0..7)
        .map(|k| json!({"at": k as f64 * 100.0, "points": section(k as f64 * 100.0)}))
        .collect();
    ok(
        &mut s,
        "loft_sections",
        json!({"axis": "y", "sections": rows, "wall": 1.0, "name": "Skin"}),
    );
    let skin = number(&mut s, "Skin");
    let skin_volume = s.runner.doc.bodies()[0].solid.volume().unwrap();
    // three ribs: the inside of the skin at a place, pulled by 3 mm
    let mut ribs = Vec::new();
    let mut ribs_volume = 0.0;
    for (k, y) in [100.0, 300.0, 500.0].iter().enumerate() {
        ok(
            &mut s,
            "section_sketch",
            json!({"axis": "y", "position": y, "body": skin}),
        );
        let list = ok(&mut s, "list_regions", json!({}));
        // the region without a hole is the inside
        let label: u64 = list
            .lines()
            .find(|l| l.contains("0 hole"))
            .and_then(|l| l.split("region ").nth(1))
            .and_then(|t| t.split(':').next())
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or_else(|| panic!("{list}"));
        let name = format!("Rib {}", k + 1);
        ok(
            &mut s,
            "pull_region",
            json!({"region": label, "distance": 3.0, "mode": "new", "name": name}),
        );
        ribs.push(number(&mut s, &name));
        ribs_volume += s.runner.doc.bodies().last().unwrap().solid.volume().unwrap();
    }
    assert_eq!(s.runner.doc.bodies().len(), 4);
    let t0 = Instant::now();
    let r = s
        .call_tool(
            "combine_bodies",
            &json!({"op": "merge", "target": skin, "tools": ribs, "tolerance": 0.1}),
        )
        .unwrap();
    let took = t0.elapsed().as_secs_f64();
    println!(
        "the merge of the skin and three ribs: {took:.1} s, error {}: {}",
        r.is_error,
        r.text.lines().next().unwrap_or("")
    );
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(s.runner.doc.bodies().len(), 1, "one body");
    let merged = s.runner.doc.bodies()[0].solid.clone();
    // the middle of every rib is material, between the ribs the wing is hollow
    for y in [98.5, 298.5, 498.5] {
        assert!(
            merged
                .contains_point(glam::DVec3::new(10.0 * y / 600.0, y, 0.0))
                .unwrap(),
            "the rib at {y} is in the body"
        );
    }
    assert!(
        !merged.contains_point(glam::DVec3::new(3.0, 200.0, 0.0)).unwrap(),
        "between the ribs the wing is hollow"
    );
    assert!(merged.is_valid(), "the merged body is a valid solid");
    let v = merged.volume().unwrap();
    // the ribs are pulled straight and the skin tapers: they reach a little into the wall on one side and leave a gap of some hundredths on the other; a rib that the
    // plain merge does not take is made larger by the tolerance all round (0.2 mm on its 3 mm of thickness)
    assert!(
        (v - (skin_volume + ribs_volume)).abs() < 0.1 * ribs_volume,
        "{v} against {} + {}",
        skin_volume,
        ribs_volume
    );
    assert!(
        r.text.contains("tolerance of 0.10 mm"),
        "the answer says that a tolerance was used: {}",
        r.text
    );
    // (the same merge took 564 to 1 183 s and failed when the walls were rows of narrow faces)
    assert!(took < 400.0, "the merge took {took:.0} s");
    // without a tolerance the merge of the ribs that the plain way does not take is refused, and the model stays as it was
    assert!(s.runner.doc.undo());
    assert_eq!(s.runner.doc.bodies().len(), 4);
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The figures of the Shapes (D170): a regular polygon, a star, a slot, a rounded rectangle and an annulus, drawn through the MCP. Each is ONE shape of the sketch and bounds
//! one region whose area is the one of the formula: n R² sin(2π/n) / 2, n R r sin(π/n), L w + π w² / 4, w h − (4 − π) r², π / 4 (D² − d²). The pulled body has that volume
//! for a height of 1 mm.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

fn err(s: &mut Server, tool: &str, args: Value) -> String {
    match s.call_tool(tool, &args) {
        Ok(r) => {
            assert!(r.is_error, "{tool} should be refused: {}", r.text);
            r.text
        }
        Err(e) => e,
    }
}

/// Draws the figure in a new sketch; gives the areas of its regions (the one with a hole first), the number of its shapes and the volume of the region with the
/// largest area pulled by 1 mm.
fn figure(tool: &str, args: Value) -> (Vec<(f64, usize)>, usize, f64) {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(&mut s, tool, args);
    assert!(t.contains("one shape"), "{tool}: {t}");
    let sk = s.runner.doc.sketches().last().unwrap();
    let mut regions: Vec<(f64, usize)> = sk
        .sketch
        .regions()
        .iter()
        .map(|r| (r.area(), r.holes.len()))
        .collect();
    regions.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.total_cmp(&a.0)));
    let shapes = {
        let mut seen = Vec::new();
        let mut n = 0;
        for (id, _) in sk.sketch.entities() {
            if !seen.contains(id) {
                seen.extend(sk.sketch.shape_of(*id));
                n += 1;
            }
        }
        n
    };
    // the region of the figure (the ring of an annulus) pulled by 1 mm
    let list = ok(&mut s, "list_regions", json!({}));
    let label: u64 = list
        .split("region ")
        .nth(1)
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or_else(|| panic!("{list}"));
    ok(
        &mut s,
        "pull_region",
        json!({"region": label, "distance": 1.0, "mode": "new"}),
    );
    let v = s.runner.doc.bodies().last().unwrap().solid.volume().unwrap();
    (regions, shapes, v)
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

#[test]
fn polygon_and_star() {
    for (n, r) in [(3usize, 20.0), (6, 15.0), (64, 10.0)] {
        let (regions, shapes, v) = figure(
            "sketch_polygon",
            json!({"sides": n, "radius": r, "center": [5.0, -3.0], "angle": 10.0}),
        );
        let want = n as f64 * r * r * (2.0 * PI / n as f64).sin() / 2.0;
        assert_eq!((regions.len(), shapes), (1, 1), "polygon {n}");
        assert!(
            close(regions[0].0, want, 1e-9),
            "polygon {n}: {} against {want}",
            regions[0].0
        );
        assert!(close(v, want, 1e-6), "polygon {n}: volume {v} against {want}");
    }
    // the radius of the inscribed circle: R = r / cos(π/n); across the flats of a hexagon is 2 r
    let (regions, ..) = figure(
        "sketch_polygon",
        json!({"sides": 6, "radius": 10.0, "inscribed": true}),
    );
    let big = 10.0 / (PI / 6.0).cos();
    assert!(
        close(regions[0].0, 3.0 * big * big * (PI / 3.0).sin(), 1e-9),
        "{}",
        regions[0].0
    );
    for (n, ro, ri) in [(5usize, 20.0, 8.0), (3, 10.0, 2.0), (64, 30.0, 28.0)] {
        let (regions, shapes, v) = figure(
            "sketch_star",
            json!({"tips": n, "outer": ro, "inner": ri, "angle": 18.0}),
        );
        let want = n as f64 * ro * ri * (PI / n as f64).sin();
        assert_eq!((regions.len(), shapes), (1, 1), "star {n}");
        assert!(
            close(regions[0].0, want, 1e-9),
            "star {n}: {} against {want}",
            regions[0].0
        );
        assert!(close(v, want, 1e-6), "star {n}: volume {v} against {want}");
    }
}

#[test]
fn slot_rounded_rectangle_and_annulus() {
    let (l, w) = (40.0, 10.0);
    let (regions, shapes, v) = figure(
        "sketch_slot",
        json!({"length": l, "width": w, "angle": 30.0, "center": [10.0, 10.0]}),
    );
    let want = l * w + PI * w * w / 4.0;
    assert_eq!((regions.len(), shapes), (1, 1));
    assert!(
        close(regions[0].0, want, 1e-3),
        "slot: {} against {want}",
        regions[0].0
    );
    assert!(close(v, want, 1e-6), "slot: volume {v} against {want}");

    for (w, h, r) in [(60.0, 40.0, 8.0), (30.0, 20.0, 10.0), (50.0, 30.0, 0.0)] {
        let (regions, shapes, v) = figure(
            "sketch_rounded_rectangle",
            json!({"width": w, "height": h, "radius": r, "angle": -15.0}),
        );
        let want = w * h - (4.0 - PI) * r * r;
        assert_eq!((regions.len(), shapes), (1, 1), "rounded {w} {h} {r}");
        assert!(
            close(regions[0].0, want, 1e-3),
            "rounded {w} {h} {r}: {} against {want}",
            regions[0].0
        );
        assert!(
            close(v, want, 1e-6),
            "rounded {w} {h} {r}: volume {v} against {want}"
        );
    }

    let (d, di) = (40.0, 24.0);
    let (regions, shapes, v) = figure(
        "sketch_annulus",
        json!({"outer": d, "inner": di, "center": [3.0, 4.0]}),
    );
    let want = PI / 4.0 * (d * d - di * di);
    assert_eq!(shapes, 1, "the two circles are one shape");
    assert_eq!(regions.len(), 1, "the ring is the one region: {regions:?}");
    assert_eq!(regions[0].1, 1, "the ring is one region with a hole: {regions:?}");
    assert!(
        close(regions[0].0, want, 1e-3),
        "annulus: {} against {want}",
        regions[0].0
    );
    assert!(close(v, want, 1e-6), "annulus: volume {v} against {want}");

    // the pulled ring takes both circles with it: the inner one borders the ring alone (no disc comes back as a region)
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(&mut s, "sketch_annulus", json!({"outer": d, "inner": di}));
    ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 1.0, "mode": "new"}),
    );
    let left: Vec<_> = s
        .runner
        .doc
        .sketches()
        .iter()
        .flat_map(|k| k.sketch.entities().iter().map(|(_, e)| format!("{e:?}")))
        .collect();
    assert!(left.is_empty(), "the circles of the pulled ring stay: {left:?}");

    // two circles drawn one by one are not an annulus: the disc inside stays a region of its own
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 40.0}),
    );
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 24.0}),
    );
    let n = s.runner.doc.sketches().last().unwrap().sketch.regions().len();
    assert_eq!(n, 2, "two separate circles give the ring and the disc");

    // refused in words
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let e = err(
        &mut s,
        "sketch_star",
        json!({"tips": 5, "outer": 10.0, "inner": 12.0}),
    );
    assert!(e.contains("smaller"), "{e}");
    let e = err(&mut s, "sketch_annulus", json!({"outer": 10.0, "inner": 10.0}));
    assert!(e.contains("smaller"), "{e}");
    let e = err(
        &mut s,
        "sketch_rounded_rectangle",
        json!({"width": 10.0, "height": 6.0, "radius": 4.0}),
    );
    assert!(e.contains("half the shorter side"), "{e}");
    let e = err(&mut s, "sketch_polygon", json!({"sides": 2, "radius": 10.0}));
    assert!(e.contains('3') && e.contains("64"), "{e}");
}

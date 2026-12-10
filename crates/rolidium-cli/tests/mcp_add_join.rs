// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Add over the MCP (D172): a tip of a star on the end of a tube pulled down along the tube is a rib of the tube (one body), and a loft between the ends of two tubes
//! joins them into one tube.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool} {args}: {}", r.text);
    r.text
}

fn bodies(s: &Server) -> Vec<(f64, f64, f64)> {
    s.runner
        .doc
        .bodies()
        .iter()
        .map(|b| {
            let (lo, hi) = b.solid.bounding_box().unwrap();
            (b.solid.volume().unwrap(), lo.z, hi.z)
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b
}

/// The labels and areas of the regions whose centre lies at the radius of the tips (19.5 mm) of the star.
fn tips(text: &str) -> Vec<(u32, f64)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let label: u32 = l
                .strip_prefix("region ")?
                .split(':')
                .next()?
                .trim()
                .parse()
                .ok()?;
            let area: f64 = l.split("area ").nth(1)?.split(' ').next()?.parse().ok()?;
            let c = l.split("centre (").nth(1)?.split(')').next()?;
            let v: Vec<f64> = c.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            ((v[0].hypot(v[1]) - 19.5).abs() < 0.3).then_some((label, area))
        })
        .collect()
}

#[test]
fn a_tip_pulled_with_add_along_the_tube_is_a_rib_of_it() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "add_cylinder", json!({"radius": 17.0, "height": 100.0}));
    ok(
        &mut s,
        "add_hole",
        json!({"points": [0.0, 0.0, 100.0], "diameter": 30.0, "through": true}),
    );
    let v0 = bodies(&s)[0].0;
    ok(&mut s, "start_sketch", json!({"on": "top"}));
    ok(
        &mut s,
        "sketch_star",
        json!({"tips": 6, "outer": 25.0, "inner": 14.0}),
    );
    // the outline of the tube in the sketch: the tips outside it are regions of their own
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 34.0}),
    );
    let list = ok(&mut s, "list_regions", json!({}));
    let t = tips(&list);
    assert_eq!(t.len(), 6, "{list}");
    let t = ok(
        &mut s,
        "pull_region",
        json!({"region": t[0].0, "distance": -100.0, "mode": "add"}),
    );
    let b = bodies(&s);
    assert_eq!(b.len(), 1, "the rib is one body with the tube: {t} {b:?}");
    let area = tips(&list)[0].1;
    assert!(
        close(b[0].0, v0 + area * 100.0),
        "{b:?} against {}",
        v0 + area * 100.0
    );
    assert!(
        b[0].1.abs() < 1e-6 && (b[0].2 - 100.0).abs() < 1e-6,
        "down along the tube: {b:?}"
    );
    // two more at once: still one body
    let list = ok(&mut s, "list_regions", json!({}));
    let more: Vec<u32> = tips(&list).iter().take(2).map(|x| x.0).collect();
    ok(
        &mut s,
        "pull_region",
        json!({"regions": more, "distance": -100.0, "mode": "add"}),
    );
    let b = bodies(&s);
    assert_eq!(b.len(), 1, "{b:?}");
    assert!(close(b[0].0, v0 + 3.0 * area * 100.0), "{b:?}");
}

#[test]
fn a_loft_with_add_joins_two_tubes_into_one() {
    for gap in [2.0, 5.0, 20.0] {
        let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
        ok(&mut s, "add_cylinder", json!({"radius": 30.0, "height": 50.0}));
        ok(
            &mut s,
            "add_hole",
            json!({"body": 1, "points": [0.0, 0.0, 50.0], "diameter": 40.0, "through": true}),
        );
        ok(
            &mut s,
            "add_cylinder",
            json!({"radius": 30.0, "height": 50.0, "at": [0.0, 0.0, 50.0 + gap]}),
        );
        ok(
            &mut s,
            "add_hole",
            json!({"body": 2, "points": [0.0, 0.0, 100.0 + gap], "diameter": 40.0, "through": true}),
        );
        let t = ok(
            &mut s,
            "loft_profiles",
            json!({"kind": "ruled", "mode": "add", "faces": format!("1 +z@50 2 -z@-{}", 50.0 + gap)}),
        );
        let b = bodies(&s);
        let want = PI / 4.0 * (60.0 * 60.0 - 40.0 * 40.0) * (100.0 + gap);
        assert_eq!(b.len(), 1, "gap {gap}: one tube: {t} {b:?}");
        assert!(close(b[0].0, want), "gap {gap}: {b:?} against {want}");
        assert!(
            b[0].1.abs() < 1e-6 && (b[0].2 - 100.0 - gap).abs() < 1e-6,
            "{b:?}"
        );
    }
}

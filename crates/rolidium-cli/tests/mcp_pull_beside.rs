// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A region beside a body and a cut that divides a body, over the MCP (D174): a tip of a star on the top of a pin pulled down along the pin in auto and in add is a rib of
//! the pin, down to the bottom of the pin it has the volume of the pin and the tip times the height; a slice of 10 mm cut through the middle of the pin leaves two bodies,
//! which the answer names.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    assert!(!r.is_error, "{tool} {args}: {}", r.text);
    r.text
}

fn volumes(s: &Server) -> Vec<f64> {
    s.runner
        .doc
        .bodies()
        .iter()
        .map(|b| b.solid.volume().unwrap())
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b
}

/// The label and the area of a region whose centre lies at the radius of the tips (19.5 mm) of the star.
fn tip(text: &str) -> (u32, f64) {
    text.lines()
        .find_map(|l| {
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
        .unwrap_or_else(|| panic!("no tip in {text}"))
}

/// A pin 34 x 100 with a star of six tips (diameters 50 and 28) and the outline of the pin drawn on its top.
fn pin() -> (Server, f64) {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "add_cylinder", json!({"radius": 17.0, "height": 100.0}));
    let v0 = volumes(&s)[0];
    ok(&mut s, "start_sketch", json!({"on": "top"}));
    ok(
        &mut s,
        "sketch_star",
        json!({"tips": 6, "outer": 25.0, "inner": 14.0}),
    );
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 34.0}),
    );
    (s, v0)
}

#[test]
fn a_tip_pulled_down_in_auto_and_in_add_is_a_rib_of_the_pin() {
    for mode in ["auto", "add"] {
        let (mut s, v0) = pin();
        let (label, area) = tip(&ok(&mut s, "list_regions", json!({})));
        // down to the bottom of the pin: what "up to" its bottom edge, face or vertex gives in the window
        let t = ok(
            &mut s,
            "pull_region",
            json!({"region": label, "distance": -100.0, "mode": mode}),
        );
        let v = volumes(&s);
        assert_eq!(v.len(), 1, "{mode}: one body: {t}");
        assert!(
            close(v[0], v0 + area * 100.0),
            "{mode}: {v:?} against {}",
            v0 + area * 100.0
        );
        assert!(!t.contains("nothing to remove"), "{t}");
    }
}

#[test]
fn a_tip_pulled_up_in_auto_says_to_pull_the_other_way() {
    let (mut s, v0) = pin();
    let (label, area) = tip(&ok(&mut s, "list_regions", json!({})));
    let r = s
        .call_tool(
            "pull_region",
            &json!({"region": label, "distance": 20.0, "mode": "auto"}),
        )
        .unwrap();
    let v = volumes(&s);
    assert_eq!(v.len(), 2, "{}", r.text);
    assert!(close(v.iter().sum(), v0 + area * 20.0));
    // the answer says why it is a body of its own and that the other way it joins
    assert!(
        r.text.contains("only along an edge") && r.text.contains("Pulled the other way it shares a face"),
        "{}",
        r.text
    );
}

#[test]
fn a_slice_cut_through_the_middle_of_the_pin_leaves_two_bodies_named_in_the_answer() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(&mut s, "add_cylinder", json!({"radius": 17.0, "height": 100.0}));
    let v0 = volumes(&s)[0];
    ok(&mut s, "start_sketch", json!({"on": "xy", "offset": 40.0}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 60.0}),
    );
    let t = ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 10.0, "mode": "cut"}),
    );
    let v = volumes(&s);
    let slice = PI * 17.0 * 17.0 * 10.0;
    assert_eq!(v.len(), 2, "{t}");
    assert!(close(v.iter().sum(), v0 - slice), "{v:?}");
    assert!(t.contains("divided") && t.contains("2 separate bodies"), "{t}");
    assert!(t.contains("body 1") && t.contains("body 2"), "{t}");
    // one undo
    ok(&mut s, "undo", json!({}));
    let v = volumes(&s);
    assert_eq!(v.len(), 1);
    assert!(close(v[0], v0));
}

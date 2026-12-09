// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The offset of the Shapes tool: a click into a closed region makes its offset (`curves_cmd::offset_at`, what the window does with the point of the click). For an ellipse, a superellipse, a
//! wing profile, a rectangle, a circle and a closed spline, outwards and inwards: the click inside the shape finds its region, and the offset is a closed region whose area differs from the area of
//! the shape as the formula of Steiner says (the length of the outline times the distance, and the turn round the corners), within 1 %.

use rolidium_cli::curves_cmd::offset_at;
use rolidium_cli::mcp::Server;
use rolidium_doc::Command;
use serde_json::{json, Value};

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let r = s.call_tool(name, &args).unwrap();
    assert!(!r.is_error, "{name}: {}", r.text);
    r.text
}

#[test]
fn a_click_into_every_closed_shape_makes_its_offset() {
    let shapes: Vec<(&str, &str, Value, [f64; 2])> = vec![
        (
            "ellipse",
            "sketch_ellipse",
            json!({"rx": 30.0, "ry": 12.0}),
            [0.0, 0.0],
        ),
        (
            "superellipse",
            "sketch_superellipse",
            json!({"rx": 30.0, "ry": 20.0, "exponent": 2.5}),
            [5.0, 3.0],
        ),
        (
            "wing profile",
            "sketch_naca",
            json!({"code": "2412", "chord": 200.0}),
            [60.0, 4.0],
        ),
        (
            "rectangle",
            "sketch_rectangle",
            json!({"x1": -20.0, "y1": -10.0, "x2": 20.0, "y2": 10.0}),
            [0.0, 0.0],
        ),
        (
            "circle",
            "sketch_circle",
            json!({"cx": 0.0, "cy": 0.0, "diameter": 40.0}),
            [3.0, -2.0],
        ),
        (
            "closed spline",
            "sketch_spline",
            json!({"points": [0.0, 0.0, 30.0, -5.0, 40.0, 20.0, 10.0, 30.0], "closed": true}),
            [20.0, 10.0],
        ),
    ];
    let mut failed = Vec::new();
    for (name, tool, args, at) in shapes {
        // the nose of the wing profile has a radius of 3.2 mm: inwards it takes a smaller distance
        let ds = if name == "wing profile" {
            [2.0, -1.0]
        } else {
            [2.0, -2.0]
        };
        for d in ds {
            let mut s = Server::new(None, std::time::Duration::from_secs(300)).unwrap();
            ok(&mut s, "start_sketch", json!({"on": "xy"}));
            ok(&mut s, tool, args.clone());
            let sk = s.runner.doc.sketches().last().unwrap();
            let (id, regions) = (sk.id, sk.sketch.regions());
            let before: f64 = regions.iter().map(|r| r.area().abs()).fold(0.0, f64::max);
            let length: f64 = regions
                .iter()
                .max_by(|a, b| a.area().abs().total_cmp(&b.area().abs()))
                .map(|r| r.outer.length())
                .unwrap_or(0.0);
            let made = offset_at(&sk.sketch, glam::DVec2::new(at[0], at[1]), d);
            let (es, smooth) = match made {
                Ok(x) => x,
                Err(e) => {
                    failed.push(format!(
                        "{name} {d}: {e} (the sketch has {} region(s))",
                        regions.len()
                    ));
                    continue;
                }
            };
            let target = rolidium_doc::SketchTarget::Existing(id);
            let cmd = if smooth {
                Command::AddSmooth { target, entities: es }
            } else {
                Command::AddEntities { target, entities: es }
            };
            s.runner.doc.apply(cmd).unwrap();
            let after = s.runner.doc.sketch(id).unwrap().sketch.regions();
            // outwards: the new outer region; inwards: the inner one is the shape that is left
            let areas: Vec<f64> = after.iter().map(|r| r.area().abs()).collect();
            // the area of a parallel curve (Steiner): the area, the length times the distance, and pi d² for the turn round a convex outline (4 d² where the inward offset cuts the four corners of
            // the rectangle)
            let corners = if name == "rectangle" && d < 0.0 {
                4.0
            } else {
                std::f64::consts::PI
            };
            let want = before + length * d + corners * d * d;
            // outwards: the ring and the shape together are the grown shape; inwards: the ring and the smaller shape are the shape, and the smaller one is the region that is not the ring
            let total: f64 = areas.iter().sum();
            let got = if d > 0.0 {
                total
            } else {
                areas
                    .iter()
                    .cloned()
                    .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
                    .unwrap_or(0.0)
            };
            let err = (got - want).abs() / want;
            println!(
                "{name} {d:+}: {} regions, area {got:.1} against about {want:.1} ({:.2} %)",
                after.len(),
                err * 100.0
            );
            if after.len() != 2 || err > 0.01 {
                failed.push(format!(
                    "{name} {d}: {} regions, area {got:.1} against {want:.1}",
                    after.len()
                ));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

//! The smooth curve in a sketch: a closed section is a region, a loft through sections of a fuselage is a valid body (0.4.2, F).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-spl-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(300)).unwrap()
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let o = s.call_tool(tool, &args).unwrap();
    assert!(!o.is_error, "{tool} {args}: {}", o.text);
    o.text
}

fn ellipse_points(a: f64, b: f64, n: usize, cx: f64, cy: f64) -> Vec<f64> {
    (0..n)
        .flat_map(|k| {
            let t = k as f64 * 2.0 * PI / n as f64;
            [cx + a * t.cos(), cy + b * t.sin()]
        })
        .collect()
}

#[test]
fn a_closed_spline_is_one_region_with_the_area_of_the_ellipse_it_follows() {
    let mut s = server();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let t = ok(
        &mut s,
        "sketch_spline",
        json!({"points": ellipse_points(30.0, 15.0, 12, 0.0, 0.0), "closed": true}),
    );
    assert!(t.contains("24 arcs"), "{t}");
    let list = ok(&mut s, "list_regions", json!({}));
    assert!(
        list.contains("\"region\":0") || list.contains("region 0") || list.contains("0:"),
        "{list}"
    );
    let t = ok(&mut s, "pull_region", json!({"region": 0, "distance": 10}));
    assert!(t.contains("body"), "{t}");
    let v = s.runner.doc.bodies()[0].solid.volume().unwrap();
    let want = PI * 30.0 * 15.0 * 10.0;
    assert!((v - want).abs() < want * 0.01, "{v} vs {want}");
}

#[test]
fn a_fuselage_of_smooth_sections_is_a_valid_body_that_the_sections_make_up() {
    let mut s = server();
    // five sections along X, each an ellipse that grows and shrinks (a spindle), made at planes square to X
    let sections = [
        (0.0, 4.0, 3.0),
        (30.0, 12.0, 9.0),
        (80.0, 15.0, 11.0),
        (130.0, 10.0, 7.0),
        (160.0, 3.0, 2.0),
    ];
    for (x, a, b) in sections {
        ok(&mut s, "start_sketch", json!({"on": "yz", "offset": x}));
        ok(
            &mut s,
            "sketch_spline",
            json!({"points": ellipse_points(a, b, 10, 0.0, 0.0), "closed": true}),
        );
    }
    let t = ok(&mut s, "loft_profiles", json!({"kind": "smooth"}));
    assert!(t.contains("loft"), "{t}");
    let d = &s.runner.doc.bodies()[0];
    assert!(d.solid.is_valid());
    let v = d.solid.volume().unwrap();
    // the volume of the spindle between the sections: a rough bound from the areas with the trapezoid rule (the smooth loft bulges between them)
    let area = |a: f64, b: f64| PI * a * b;
    let mut trap = 0.0;
    for w in sections.windows(2) {
        trap += (w[1].0 - w[0].0) * (area(w[0].1, w[0].2) + area(w[1].1, w[1].2)) / 2.0;
    }
    assert!(v > trap * 0.8 && v < trap * 1.25, "volume {v} against {trap}");
    // a smooth surface of few faces, not a pile of facets: the faces of the sides are made of the arcs of the sections
    let faces = d.solid.face_count();
    assert!(faces < 200, "{faces} faces");
}

#[test]
fn an_open_curve_with_tangents_and_a_line_close_a_profile_that_is_pulled() {
    let mut s = server();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    // a half-lens: an open curve from (0,0) to (40,0) bulging up, closed by the straight line between the ends
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": [0, 0, 20, 12, 40, 0], "start_tangent": [1, 1], "end_tangent": [1, -1]}),
    );
    ok(
        &mut s,
        "sketch_line",
        json!({"x1": 40, "y1": 0, "x2": 0, "y2": 0}),
    );
    ok(&mut s, "pull_region", json!({"region": 0, "distance": 5}));
    let v = s.runner.doc.bodies()[0].solid.volume().unwrap();
    assert!(v > 40.0 * 12.0 * 5.0 * 0.5 && v < 40.0 * 12.0 * 5.0, "{v}");
}

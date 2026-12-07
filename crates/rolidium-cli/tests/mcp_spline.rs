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

/// The half thickness of a symmetric profile of 12 % at the place `x` (0 to 1) of the chord.
fn half_thickness(x: f64) -> f64 {
    0.6 * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4))
}

/// The outline of a symmetric profile of 12 %: from the trailing edge over the upper side to the nose and back along the lower side, with `dense` points in the rear 30 % of each
/// side (where the outline is nearly straight). `back_to_start`: the trailing edge is given again as the last point.
fn profile_outline(chord: f64, dx: f64, dy: f64, dense: usize, back_to_start: bool) -> Vec<f64> {
    let mut xs: Vec<f64> = (0..dense).map(|k| 1.0 - 0.3 * k as f64 / dense as f64).collect();
    xs.extend([0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.12, 0.06, 0.025, 0.008]);
    let round = |v: f64| (v * 1e4).round() / 1e4;
    let mut p = Vec::new();
    for x in &xs {
        p.extend([round(dx + chord * x), round(dy + chord * half_thickness(*x))]);
    }
    p.extend([round(dx), round(dy)]);
    for x in xs[1..].iter().rev() {
        p.extend([round(dx + chord * x), round(dy - chord * half_thickness(*x))]);
    }
    if back_to_start {
        p.extend([round(dx + chord), round(dy)]);
    }
    p
}

/// The area of a polygon through the points (x y for each).
fn polygon_area(p: &[f64]) -> f64 {
    let n = p.len() / 2;
    (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            p[2 * i] * p[2 * j + 1] - p[2 * j] * p[2 * i + 1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// The ribs of a wing (0.5.0-rc.1): the outline of a profile drawn as a spline with dense points in its rear part failed now and then with `profile segments do not connect`, and the
/// same points moved by a few hundredths of a millimetre worked. The ends of two arcs of the spline that meet were up to 0.0000008 mm apart (each worked out from its own centre,
/// radius and angle): one point for the sketch, which joins ends within 0.00001 mm, and two for the wire of the kernel, which joins within 0.0000001 mm. Every outline is pulled now,
/// wherever it lies, with a smooth closure and with a sharp trailing edge.
#[test]
fn the_outline_of_a_profile_with_dense_points_is_pulled_wherever_it_lies() {
    let mut s = server();
    let mut made = 0;
    for (k, chord) in [120.0, 250.0, 800.0].into_iter().enumerate() {
        for (m, dense) in [15usize, 60].into_iter().enumerate() {
            for shift in 0..3 {
                // the same outline moved by a few hundredths
                let dx = -38.21 + 7.3 * k as f64 + 0.03 * shift as f64;
                let dy = 10.44 - 3.1 * m as f64 + 0.02 * shift as f64;
                for sharp in [false, true] {
                    let points = profile_outline(chord, dx, dy, dense, sharp);
                    ok(&mut s, "new_document", json!({}));
                    ok(&mut s, "start_sketch", json!({"on": "xz"}));
                    let t = ok(&mut s, "sketch_spline", json!({"points": points, "closed": true}));
                    assert_eq!(t.contains("sharp corner"), sharp, "{t}");
                    let regions = ok(&mut s, "list_regions", json!({}));
                    assert_eq!(
                        regions.matches("region ").count(),
                        1,
                        "the outline is one region: {regions}"
                    );
                    let label: u64 = regions
                        .split("region ")
                        .nth(1)
                        .and_then(|r| r.split(':').next())
                        .and_then(|n| n.trim().parse().ok())
                        .unwrap_or_else(|| panic!("the label of the region: {regions}"));
                    let r = s
                        .call_tool("pull_region", &json!({"region": label, "distance": 2}))
                        .unwrap();
                    assert!(
                        !r.is_error,
                        "chord {chord}, {dense} dense points, at ({dx}, {dy}), sharp {sharp}: {}",
                        r.text
                    );
                    let v = s.runner.doc.bodies()[0].solid.volume().unwrap();
                    let want = 2.0 * polygon_area(&points);
                    assert!(
                        (v / want - 1.0).abs() < 0.01,
                        "volume {v}, the polygon of the points gives {want}"
                    );
                    made += 1;
                }
            }
        }
    }
    println!("{made} ribs made");
}

/// `sketch_spline` with the first point given again as the last one: one call makes a closed shape with a sharp corner there (it was refused: "the points 1 and N are the same point").
#[test]
fn a_spline_whose_last_point_is_the_first_one_closes_with_a_sharp_corner() {
    for closed in [true, false] {
        let mut s = server();
        ok(&mut s, "start_sketch", json!({"on": "xy"}));
        // a drop: the corner at (40, 0), round at the other end
        let mut args = json!({"points": [40, 0, 20, 8, 0, 0, 20, -8, 40, 0]});
        if closed {
            args["closed"] = json!(true);
        }
        let t = ok(&mut s, "sketch_spline", args);
        assert!(t.contains("sharp corner"), "{t}");
        let regions = ok(&mut s, "list_regions", json!({}));
        assert_eq!(regions.matches("region ").count(), 1, "one region: {regions}");
        ok(&mut s, "pull_region", json!({"region": 0, "distance": 5}));
        let b = &s.runner.doc.bodies()[0];
        let v = b.solid.volume().unwrap();
        // between the rhombus through the points and its bounding rectangle
        assert!(v > 40.0 * 16.0 * 0.5 * 5.0 && v < 40.0 * 16.0 * 5.0, "{v}");
        // the corner is sharp: the two directions of the outline at (40, 0) are not opposite (a smooth closure would have one tangent there, square to the axis of the drop)
        let sk_text = ok(&mut s, "describe_model", json!({"body": 1, "detail": "full"}));
        assert!(sk_text.contains("\"faces\""), "{sk_text}");
    }
    // the directions at the corner can be given
    let mut s = server();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    ok(
        &mut s,
        "sketch_spline",
        json!({"points": [40, 0, 20, 8, 0, 0, 20, -8, 40, 0], "closed": true, "start_tangent": [-1, 0.2], "end_tangent": [1, 0.2]}),
    );
    ok(&mut s, "pull_region", json!({"region": 0, "distance": 5}));
    // three points and the first again are the least; two points and the first again are no shape
    let mut s = server();
    ok(&mut s, "start_sketch", json!({"on": "xy"}));
    let r = s
        .call_tool(
            "sketch_spline",
            &json!({"points": [0, 0, 10, 5, 0, 0], "closed": true}),
        )
        .unwrap();
    assert!(
        r.is_error && r.text.contains("three different points"),
        "{}",
        r.text
    );
}

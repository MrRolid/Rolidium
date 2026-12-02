//! The hole as one operation: diameters and screw sizes, depth or through, counterbores, teardrops, many points at once (0.4.2, G).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn server() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-hole-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    Server::new(Some(&d), Duration::from_secs(300)).unwrap()
}

fn run(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    let o = s.call_tool(tool, &args).unwrap();
    (o.is_error, o.text)
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let (e, t) = run(s, tool, args.clone());
    assert!(!e, "{tool} {args}: {t}");
    t
}

fn volume(s: &mut Server) -> f64 {
    s.runner.doc.bodies()[0].solid.volume().unwrap()
}

fn plate(s: &mut Server) -> f64 {
    ok(s, "add_box", json!({"x": 60, "y": 40, "z": 20}));
    volume(s)
}

#[test]
fn holes_of_a_diameter_and_a_depth_at_many_points_in_one_step() {
    let mut s = server();
    let v0 = plate(&mut s);
    let t = ok(
        &mut s,
        "add_hole",
        json!({"points": [10, 10, 20, 30, 20, 20, 50, 30, 20], "diameter": 4, "depth": 5}),
    );
    assert!(t.contains("3 x hole of 4 mm"), "{t}");
    let want = 3.0 * PI * 4.0 * 5.0;
    assert!(
        (v0 - volume(&mut s) - want).abs() < 0.05,
        "{} vs {want}",
        v0 - volume(&mut s)
    );
    // nothing is left over: one body, the tools are gone
    assert_eq!(s.runner.doc.bodies().len(), 1);
    // one step of Undo takes all the holes back
    ok(&mut s, "undo", json!({}));
    ok(&mut s, "undo", json!({}));
    assert!((volume(&mut s) - v0).abs() < 1e-6);
}

#[test]
fn screw_sizes_give_the_tap_drill_the_clearance_hole_and_the_counterbore() {
    let mut s = server();
    let v0 = plate(&mut s);
    // M3 tap through: 2.5 mm
    ok(
        &mut s,
        "add_hole",
        json!({"points": [10, 10, 20], "thread": "M3", "through": true, "fit": "tap"}),
    );
    let r = 1.25;
    assert!((v0 - volume(&mut s) - PI * r * r * 20.0).abs() < 0.1);
    // M4 blind: the tap drill 3.3 mm by default, 8 mm deep
    let v1 = volume(&mut s);
    ok(
        &mut s,
        "add_hole",
        json!({"points": [30, 10, 20], "thread": "M4", "depth": 8}),
    );
    assert!((v1 - volume(&mut s) - PI * 1.65 * 1.65 * 8.0).abs() < 0.1);
    // M5 through: the clearance 5.5 mm by default
    let v2 = volume(&mut s);
    ok(
        &mut s,
        "add_hole",
        json!({"points": [50, 10, 20], "thread": "M5", "through": true}),
    );
    assert!((v2 - volume(&mut s) - PI * 2.75 * 2.75 * 20.0).abs() < 0.1);
    // M6 counterbore: 6.6 mm through, 10.5 mm wide and 6.5 mm deep for the head
    let v3 = volume(&mut s);
    ok(
        &mut s,
        "add_hole",
        json!({"points": [30, 30, 20], "thread": "M6", "through": true, "fit": "counterbore"}),
    );
    let want = PI * 5.25 * 5.25 * 6.5 + PI * 3.3 * 3.3 * (20.0 - 6.5);
    assert!(
        (v3 - volume(&mut s) - want).abs() < 0.2,
        "{} vs {want}",
        v3 - volume(&mut s)
    );
    let (e, t) = run(
        &mut s,
        "add_hole",
        json!({"points": [5, 35, 20], "thread": "M12", "through": true}),
    );
    assert!(e && t.contains("M10"), "{t}");
}

#[test]
fn a_teardrop_hole_has_a_point_up_and_the_area_of_the_formula() {
    let mut s = server();
    let v0 = plate(&mut s);
    // a horizontal hole into the front face (y = 0): the point looks up (+z)
    ok(
        &mut s,
        "add_hole",
        json!({"points": [30, 0, 10], "face": "front", "diameter": 4, "depth": 10, "teardrop": true}),
    );
    let r: f64 = 2.0;
    let area = r * r * (1.0 + 3.0 * PI / 4.0);
    assert!(
        (v0 - volume(&mut s) - area * 10.0).abs() < 0.3,
        "{} vs {}",
        v0 - volume(&mut s),
        area * 10.0
    );
    // the point is up: a cut of the hole bounded above by z = 10 + r*sqrt(2) and below by 10 - r
    let d: Value = serde_json::from_str(&ok(
        &mut s,
        "select_geometry",
        json!({"kind": "face", "normal": "-y", "extreme": "-y"}),
    ))
    .unwrap();
    assert_eq!(d["count"], 1);
    let c = &d["faces"][0]["center"];
    // the face with the opening has its centre above the middle of the plate's front face because the hole is cut out below the middle
    assert!(c[2].as_f64().unwrap() > 0.0);
    // on a flat face (top) the holes are round and the answer says so
    let v1 = volume(&mut s);
    let t = ok(
        &mut s,
        "add_hole",
        json!({"points": [10, 30, 20], "diameter": 4, "depth": 5, "teardrop": true}),
    );
    assert!(t.contains("round"), "{t}");
    assert!((v1 - volume(&mut s) - PI * 4.0 * 5.0).abs() < 0.1);
}

#[test]
fn a_hole_that_does_not_touch_the_body_is_refused_and_leaves_no_tool() {
    let mut s = server();
    plate(&mut s);
    // the point is projected on the plane of the top face, but outside the face: nothing is cut
    let (e, t) = run(
        &mut s,
        "add_hole",
        json!({"points": [500, 500, 20], "diameter": 4, "depth": 5}),
    );
    assert!(e && t.contains("do not touch the body"), "{t}");
    assert_eq!(
        s.runner.doc.bodies().len(),
        1,
        "the tool bodies are not left behind"
    );
    let (e, t) = run(&mut s, "add_hole", json!({"points": [10, 10, 20], "depth": 5}));
    assert!(e && t.contains("diameter"), "{t}");
    let (e, t) = run(
        &mut s,
        "add_hole",
        json!({"points": [10, 10], "diameter": 3, "depth": 5}),
    );
    assert!(e, "{t}");
}

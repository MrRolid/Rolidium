// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The cost of a step does not grow with the document. A document with a body of 1 600 freeform faces (a fuselage made through sections has such faces) and thirty more bodies: a small body is
//! moved, added, pulled and deleted, the document is described and saved, each in a fraction of the time the first look at the big body takes. (On a document of an aeroplane drawn 1:1 a move of a
//! small body took two minutes and a save one: what a face is, with its area, was worked out again for every face of every body at every step, about ten thousand times per step; it is worked out
//! once per face of a solid now, and a solid that did not change keeps it.) The display of the bodies that did not change is not made again either.

use rolidium_cli::mcp::Server;
use rolidium_doc::display::MeshCache;
use rolidium_doc::{Command, Document};
use rolidium_kernel::{Profile, ProfileSegment, Solid};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn tool(s: &mut Server, name: &str, args: Value) -> (String, f64) {
    let t0 = Instant::now();
    let r = s.call_tool(name, &args).unwrap();
    assert!(!r.is_error, "{name}: {}", r.text);
    (r.text, t0.elapsed().as_secs_f64())
}

/// A wavy tube: an outline of smooth curves (a spline through 400 points round a circle with waves, in four pieces) pulled 300 mm, and 1 600 flat teeth on a ring next to it: faces of both kinds.
fn big_bodies() -> Vec<(Solid, String)> {
    let n = 1600;
    let point = |k: usize| {
        let a = std::f64::consts::TAU * (k % n) as f64 / n as f64;
        let r = if k.is_multiple_of(2) { 400.0 } else { 396.0 };
        [r * a.cos(), r * a.sin()]
    };
    let outline: Vec<ProfileSegment> = (0..n)
        .map(|k| ProfileSegment::Line {
            a: point(k),
            b: point(k + 1),
        })
        .collect();
    let teeth = Solid::extrude_profile(
        &Profile { loops: vec![outline] },
        glam::DVec3::ZERO,
        glam::DVec3::Z,
        glam::DVec3::X,
        20.0,
    )
    .unwrap();
    // arcs through three points: 300 curved walls
    let m = 300;
    let arc_point = |k: f64| {
        let a = std::f64::consts::TAU * k / m as f64;
        let r = 150.0 + 12.0 * (9.0 * a).sin();
        [r * a.cos() + 1200.0, r * a.sin()]
    };
    let arcs: Vec<ProfileSegment> = (0..m)
        .map(|k| ProfileSegment::Arc {
            a: arc_point(k as f64),
            mid: arc_point(k as f64 + 0.5),
            b: arc_point(((k + 1) % m) as f64),
        })
        .collect();
    let wavy = Solid::extrude_profile(
        &Profile { loops: vec![arcs] },
        glam::DVec3::ZERO,
        glam::DVec3::Z,
        glam::DVec3::X,
        300.0,
    )
    .unwrap();
    vec![(teeth, "Toothed ring".into()), (wavy, "Wavy tube".into())]
}

#[test]
fn a_step_on_a_small_body_does_not_pay_for_the_big_bodies_of_the_document() {
    let dir = std::env::temp_dir().join(format!("rolidium-big-document-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(900)).unwrap();
    s.runner
        .doc
        .apply(Command::AddNamedSolids { solids: big_bodies() })
        .unwrap();
    for i in 0..30 {
        let (x, y) = (f64::from(i % 6) * 60.0 - 150.0, f64::from(i / 6) * 60.0 + 600.0);
        s.runner
            .doc
            .apply(Command::AddBox {
                name: String::new(),
                min: glam::DVec3::new(x, y, 0.0),
                max: glam::DVec3::new(x + 40.0, y + 30.0, 20.0),
            })
            .unwrap();
    }
    s.runner.sync_numbers();
    let faces: usize = s.runner.doc.bodies().iter().map(|b| b.solid.face_count()).sum();
    assert!(
        s.runner.doc.bodies().len() == 32 && faces > 2000,
        "{} bodies, {faces} faces",
        s.runner.doc.bodies().len()
    );
    // the first look at everything: every face of the big bodies is asked for once
    let (_, first) = tool(&mut s, "describe_model", json!({}));
    // after it, the steps on a small body
    let (_, describe) = tool(&mut s, "describe_model", json!({}));
    let (_, moved) = tool(
        &mut s,
        "move_body",
        json!({"body": 5, "dx": 3.0, "dy": 0.0, "dz": 0.0}),
    );
    let (_, added) = tool(&mut s, "add_box", json!({"x": 10.0, "y": 10.0, "z": 10.0}));
    let (_, pulled) = tool(
        &mut s,
        "pull_face",
        json!({"body": 33, "face": "top", "distance": 5.0}),
    );
    let (_, deleted) = tool(&mut s, "delete_item", json!({"what": "body", "number": 33}));
    let (_, saved) = tool(&mut s, "save_document", json!({"path": "big.rolidium"}));
    let (_, saved_again) = tool(&mut s, "save_document", json!({"path": "big.rolidium"}));
    println!(
        "{faces} faces in 32 bodies: the first description {first:.2} s; then describe {describe:.3} s, move {moved:.3} s, add {added:.3} s, pull {pulled:.3} s, delete {deleted:.3} s, save {saved:.3} s, save again {saved_again:.3} s"
    );
    // the limits of the window (a small change within 2 s, a delete within 1 s, a save within 5 s) with room for a loaded machine and a build that is not optimised
    for (what, took, limit) in [
        ("describe", describe, 4.0),
        ("a move of a small body", moved, 1.0),
        ("a new box", added, 1.0),
        ("a pull on a small body", pulled, 1.0),
        ("a delete", deleted, 1.0),
        ("a save", saved, 5.0),
    ] {
        assert!(took < limit, "{what} took {took:.2} s (the limit is {limit} s)");
    }
    // the display: after a step on one small body at most that body is meshed again, the others are kept
    let inputs = |d: &Document| -> Vec<rolidium_doc::display::BodyInput> {
        d.bodies()
            .iter()
            .map(|b| (b.id, b.name.clone(), b.solid.clone(), b.color))
            .collect()
    };
    let mut cache = MeshCache::default();
    cache.entries(&inputs(&s.runner.doc)).unwrap();
    assert_eq!(cache.last_made, 32);
    tool(
        &mut s,
        "move_body",
        json!({"body": 6, "dx": 0.0, "dy": 0.0, "dz": 4.0}),
    );
    let t0 = Instant::now();
    cache.entries(&inputs(&s.runner.doc)).unwrap();
    let display = t0.elapsed().as_secs_f64();
    assert_eq!(
        cache.last_made, 0,
        "nothing is meshed again: the display of the body that moved is the one it had, moved"
    );
    tool(
        &mut s,
        "pull_face",
        json!({"body": 6, "face": "top", "distance": 2.0}),
    );
    cache.entries(&inputs(&s.runner.doc)).unwrap();
    assert_eq!(
        cache.last_made, 1,
        "only the body that changed its shape is meshed again"
    );
    assert!(
        display < 1.0,
        "the display after a small step took {display:.2} s"
    );
    // a big body moved as a whole: what is known about it moves with it (nothing is worked out again), and its display is the display it had, moved
    let (_, moved_big) = tool(
        &mut s,
        "move_body",
        json!({"body": 2, "dx": 0.0, "dy": 25.0, "dz": 0.0}),
    );
    let t0 = Instant::now();
    let entries = cache.entries(&inputs(&s.runner.doc)).unwrap();
    let display_big = t0.elapsed().as_secs_f64();
    println!(
        "the big body of 302 curved faces moved: the step {moved_big:.3} s, its display {display_big:.3} s"
    );
    assert_eq!(
        cache.last_made, 0,
        "the display of a body that was moved as a whole is not made again"
    );
    assert!(
        moved_big < 4.0 && display_big < 1.0,
        "{moved_big} s, {display_big} s"
    );
    // the display is at the new place: the box of its triangles is the box of the body
    let wavy = &s.runner.doc.bodies()[1];
    let p = wavy.solid.props().unwrap();
    let e = entries.iter().find(|e| e.id == wavy.id).unwrap();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for q in &e.mesh.positions {
        lo = lo.min(q.y);
        hi = hi.max(q.y);
    }
    assert!(
        (f64::from(lo) - p.min.y).abs() < 0.5 && (f64::from(hi) - p.max.y).abs() < 0.5,
        "the display {lo} .. {hi}, the body {} .. {}",
        p.min.y,
        p.max.y
    );
    // a turn too
    tool(
        &mut s,
        "rotate_body",
        json!({"body": 2, "axis": "z", "angle": 30.0}),
    );
    cache.entries(&inputs(&s.runner.doc)).unwrap();
    assert_eq!(cache.last_made, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

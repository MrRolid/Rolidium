// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The kinds of join of `loft_profiles` (D173) between two tubes 60/40 mm whose axes meet square at the origin, their ends 80 mm from it: the arc elbow (the largest radius
//! and 50 mm), the mitre elbow, the smooth join (axes that pass each other), `auto` (what the window offers), the case that does not fit (ends 20 mm from the meeting of the axes:
//! the answer says how many mm are missing) and Add (one body of the two tubes and the elbow). The link of the window remembers the kind and the radius: after the second tube is
//! moved it is made again with the same radius, and so after it is saved and read back.

use rolidium_cli::mcp::Server;
use rolidium_doc::{Command, LinkKind, LoftJoin, LoftMode, LoftRef};
use rolidium_kernel::{FaceId, FaceKind};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

const S: f64 = PI / 4.0 * (3600.0 - 1600.0);

fn tool(s: &mut Server, name: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(name, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let (t, e) = tool(s, name, args);
    assert!(!e, "{name}: {t}");
    t
}

/// Two tubes 60/40 mm along X and Y whose ends are `d` mm from the origin, where their axes meet; the second one is shifted by `z` along Z (its axis passes the first one).
fn two_tubes(s: &mut Server, d: f64, z: f64) {
    ok(
        s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 120.0, "at": [-d - 120.0, 0.0, 0.0], "axis": "x", "name": "Tube A"}),
    );
    ok(
        s,
        "add_hole",
        json!({"body": 1, "face": format!("+x@{}", -d), "points": [-d, 0.0, 0.0], "diameter": 40.0, "through": true}),
    );
    ok(
        s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 120.0, "at": [0.0, d, z], "axis": "y", "name": "Tube B"}),
    );
    ok(
        s,
        "add_hole",
        json!({"body": 2, "face": format!("-y@{}", -d), "points": [0.0, d, z], "diameter": 40.0, "through": true}),
    );
}

fn faces(d: f64) -> String {
    format!("1 +x@{} 2 -y@{}", -d, -d)
}

fn volume_of(s: &Server, i: usize) -> f64 {
    s.runner.doc.bodies()[i].solid.volume().unwrap()
}

#[test]
fn arc_mitre_smooth_auto_and_what_does_not_fit_over_the_mcp() {
    // the arc elbow, the largest radius: 80 mm, one part of a torus
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    two_tubes(&mut s, 80.0, 0.0);
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "arc"}),
    );
    assert!(
        t.contains("join arc, bend radius 80 mm") && t.contains("the join adds 197392."),
        "{t}"
    );
    assert!((volume_of(&s, 2) - 197_392.0).abs() < 1e-3 * 197_392.0);
    ok(&mut s, "undo", json!({}));
    // R 50: cylinders of 30 mm and the torus
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "arc", "radius": 50.0}),
    );
    assert!(t.contains("bend radius 50 mm"), "{t}");
    let want = S * (50.0 * PI / 2.0 + 60.0);
    assert!((volume_of(&s, 2) - want).abs() < 1e-3 * want, "{t}");
    let e = &s.runner.doc.bodies()[2].solid;
    let kinds: Vec<FaceKind> = e.faces().map(|f| e.face_info(f).unwrap().kind).collect();
    assert!(
        kinds.contains(&FaceKind::Torus) && kinds.contains(&FaceKind::Cylinder),
        "{kinds:?}"
    );
    ok(&mut s, "undo", json!({}));
    // the mitre
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "mitre"}),
    );
    assert!(
        t.contains("join mitre") && (volume_of(&s, 2) - 251_327.0).abs() < 1e-3 * 251_327.0,
        "{t}"
    );
    ok(&mut s, "undo", json!({}));
    // auto: the same profiles whose axes meet are given the arc
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "auto"}),
    );
    assert!(t.contains("join arc, bend radius 80 mm"), "{t}");
    ok(&mut s, "undo", json!({}));
    // Add: the two tubes and the elbow are one body
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "mode": "add", "faces": faces(80.0), "join": "arc"}),
    );
    assert_eq!(s.runner.doc.bodies().len(), 1, "{t}");
    let all = S * 240.0 + 197_392.0;
    assert!((volume_of(&s, 0) - all).abs() < 1e-3 * all, "{t}");

    // axes that pass each other 30 mm apart: no elbow, the smooth join and auto takes it
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    two_tubes(&mut s, 80.0, 30.0);
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "arc"}),
    );
    assert!(e && t.contains("axes meet"), "{t}");
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(80.0), "join": "auto"}),
    );
    assert!(t.contains("join smooth") && t.contains("3 body(ies)"), "{t}");

    // the ends 20 mm from the meeting of the axes: the arc and the mitre say how many mm are missing
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    two_tubes(&mut s, 20.0, 0.0);
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(20.0), "join": "arc"}),
    );
    assert!(
        e && t.contains("10 mm are missing") && t.contains("mitre elbow needs as much room"),
        "{t}"
    );
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": faces(20.0), "join": "mitre"}),
    );
    assert!(e && t.contains("10 mm are missing"), "{t}");
    assert_eq!(s.runner.doc.bodies().len(), 2);
}

/// The flat face of body `i` whose plane goes through `at`.
fn end_face(s: &Server, i: usize, at: glam::DVec3) -> FaceId {
    let solid = &s.runner.doc.bodies()[i].solid;
    solid
        .faces()
        .find(|f| {
            let info = solid.face_info(*f).unwrap();
            info.kind == FaceKind::Plane && (at - info.origin).dot(info.normal).abs() < 1e-6
        })
        .unwrap()
}

#[test]
fn the_link_remembers_the_kind_and_the_radius_when_a_tube_moves_and_in_the_file() {
    let dir = std::env::temp_dir().join(format!("rolidium-elbow-kinds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(300)).unwrap();
    two_tubes(&mut s, 80.0, 0.0);
    let ids: Vec<u64> = s.runner.doc.bodies().iter().map(|b| b.id).collect();
    let profiles = vec![
        LoftRef::Face {
            body: ids[0],
            face: end_face(&s, 0, glam::DVec3::new(-80.0, 0.0, 0.0)),
        },
        LoftRef::Face {
            body: ids[1],
            face: end_face(&s, 1, glam::DVec3::new(0.0, 80.0, 0.0)),
        },
    ];
    // the window offers the arc elbow with the largest radius
    let advice = s.runner.doc.loft_join_advice(&profiles).unwrap();
    assert_eq!(advice.kind, rolidium_kernel::JoinKind::Arc);
    // a link with the arc of 50 mm, and one with the largest radius: the link keeps the number (80)
    for (radius, kept) in [(Some(50.0), 50.0), (None, 80.0)] {
        let kind = s
            .runner
            .doc
            .loft_link_joined(&profiles, false, LoftMode::NewBody, LoftJoin::Arc { radius })
            .unwrap();
        assert!(
            matches!(&kind, LinkKind::Loft { join: LoftJoin::Arc { radius: Some(r) }, .. } if (*r - kept).abs() < 1e-9),
            "{kind:?}"
        );
        if radius.is_none() {
            break;
        }
        s.runner
            .doc
            .apply(Command::AddLink {
                kind,
                sources: Vec::new(),
                name: String::new(),
            })
            .unwrap();
    }
    let want = S * (50.0 * PI / 2.0 + 60.0);
    assert!((volume_of(&s, 2) - want).abs() < 1e-3 * want);
    // the second tube moves 20 mm away: the same arc of 50 mm, the straight run at it 20 mm longer
    ok(
        &mut s,
        "move_body",
        json!({"body": 2, "dx": 0.0, "dy": 20.0, "dz": 0.0}),
    );
    let link = &s.runner.doc.state().links[0];
    assert!(link.error.is_none(), "{:?}", link.error);
    assert!(
        matches!(&link.kind, LinkKind::Loft { join: LoftJoin::Arc { radius: Some(r) }, .. } if (*r - 50.0).abs() < 1e-9)
    );
    let moved = S * (50.0 * PI / 2.0 + 30.0 + 50.0);
    assert!(
        (volume_of(&s, 2) - moved).abs() < 1e-3 * moved,
        "{} against {moved}",
        volume_of(&s, 2)
    );
    // saved and read back: still the arc of 50 mm
    ok(&mut s, "save_document", json!({"path": "elbow.rolidium"}));
    ok(&mut s, "new_document", json!({}));
    ok(&mut s, "open_document", json!({"path": "elbow.rolidium"}));
    let link = &s.runner.doc.state().links[0];
    assert!(
        matches!(&link.kind, LinkKind::Loft { join: LoftJoin::Arc { radius: Some(r) }, .. } if (*r - 50.0).abs() < 1e-9)
    );
    assert!((volume_of(&s, 2) - moved).abs() < 1e-3 * moved);
    // a mitre link is kept as a mitre
    let ids: Vec<u64> = s.runner.doc.bodies().iter().map(|b| b.id).collect();
    let profiles = vec![
        LoftRef::Face {
            body: ids[0],
            face: end_face(&s, 0, glam::DVec3::new(-80.0, 0.0, 0.0)),
        },
        LoftRef::Face {
            body: ids[1],
            face: end_face(&s, 1, glam::DVec3::new(0.0, 100.0, 0.0)),
        },
    ];
    let kind = s
        .runner
        .doc
        .loft_link_joined(&profiles, false, LoftMode::NewBody, LoftJoin::Mitre)
        .unwrap();
    s.runner
        .doc
        .apply(Command::AddLink {
            kind,
            sources: Vec::new(),
            name: String::new(),
        })
        .unwrap();
    ok(&mut s, "save_document", json!({"path": "elbow.rolidium"}));
    ok(&mut s, "open_document", json!({"path": "elbow.rolidium"}));
    assert!(s.runner.doc.state().links.iter().any(|l| matches!(
        &l.kind,
        LinkKind::Loft {
            join: LoftJoin::Mitre,
            ..
        }
    )));
    let mitre = S * (80.0 + 100.0);
    assert!(s
        .runner
        .doc
        .bodies()
        .iter()
        .any(|b| (b.solid.volume().unwrap() - mitre).abs() < 1e-3 * mitre));
    let _ = std::fs::remove_dir_all(&dir);
}

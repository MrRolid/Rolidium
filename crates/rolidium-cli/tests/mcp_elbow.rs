// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The elbow between two tubes through the tools of the agent and as a link of the document. `loft_profiles` with `faces` (the ring ends of the two tubes) and `ends tangent` makes the part of a torus
//! (its volume by the theorem of Pappus), which merges with both tubes; the direct join of the same faces is the skew cone. The link remembers the tangent join: after the diameter of one tube is
//! changed it is made again, tangent, and it is saved in the file and read back. The message of profiles with different numbers of holes names the profiles.

use rolidium_cli::mcp::Server;
use rolidium_doc::{Command, LinkKind, LoftJoin, LoftMode, LoftRef};
use rolidium_kernel::{FaceId, FaceKind};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

fn tool(s: &mut Server, name: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(name, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let (t, e) = tool(s, name, args);
    assert!(!e, "{name}: {t}");
    t
}

/// Two tubes 60/40 mm whose axes (X and Y) meet at the origin; their ends are 80 mm from it.
fn two_tubes(s: &mut Server) {
    ok(
        s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 120.0, "at": [-200.0, 0.0, 0.0], "axis": "x", "name": "Tube A"}),
    );
    ok(
        s,
        "add_hole",
        json!({"body": 1, "face": "+x@-80", "points": [-80.0, 0.0, 0.0], "diameter": 40.0, "through": true}),
    );
    ok(
        s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 120.0, "at": [0.0, 80.0, 0.0], "axis": "y", "name": "Tube B"}),
    );
    ok(
        s,
        "add_hole",
        json!({"body": 2, "face": "-y@-80", "points": [0.0, 80.0, 0.0], "diameter": 40.0, "through": true}),
    );
}

const RING: f64 = PI * (900.0 - 400.0);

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
fn the_agent_joins_two_tubes_by_an_elbow_and_merges_the_three() {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    two_tubes(&mut s);
    let tubes = RING * 120.0;
    assert!((s.runner.doc.bodies()[0].solid.volume().unwrap() - tubes).abs() < 1e-3 * tubes);
    // the direct join is the skew cone of the report
    let t = ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": "1 +x@-80 2 -y@-80"}),
    );
    let direct = s.runner.doc.bodies()[2].solid.volume().unwrap();
    // (the two rings joined by straight lines: the ring times 80 mm, well short of the elbow of 197 392 mm3)
    assert!(
        (direct - RING * 80.0).abs() < 0.03 * direct,
        "the direct join runs straight between the two ends: {direct} ({t})"
    );
    ok(&mut s, "undo", json!({}));
    // the tangent join is the elbow
    ok(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": "1 +x@-80 2 -y@-80", "ends": "tangent", "name": "Elbow"}),
    );
    let d = &s.runner.doc;
    assert_eq!(d.bodies().len(), 3);
    let elbow = &d.bodies()[2].solid;
    let want = RING * (PI / 2.0 * 80.0);
    assert!(
        (elbow.volume().unwrap() - want).abs() < 1e-3 * want,
        "Pappus: {} against {want}",
        elbow.volume().unwrap()
    );
    assert_eq!(
        elbow
            .faces()
            .filter(|f| elbow.face_info(*f).unwrap().kind == FaceKind::Torus)
            .count(),
        2
    );
    // pictures of the elbow between its tubes, for the eye (kept in target/verification)
    for (name, args) in [
        (
            "elbow-top.png",
            json!({"view": "top", "width": 1000, "height": 760}),
        ),
        (
            "elbow-iso.png",
            json!({"view": "custom", "azimuth": 35.0, "elevation": 30.0, "width": 1000, "height": 760}),
        ),
    ] {
        let r = s.call_tool("render_view", &args).unwrap();
        if let Some(png) = r.image.as_ref() {
            let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verification");
            let _ = std::fs::create_dir_all(&out);
            let _ = std::fs::write(out.join(name), png);
        }
    }
    // it merges with both tubes into one body
    let t = ok(
        &mut s,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2, 4]}),
    );
    let d = &s.runner.doc;
    assert_eq!(d.bodies().len(), 1, "{t}");
    let all = d.bodies()[0].solid.volume().unwrap();
    assert!((all - (2.0 * tubes + want)).abs() < 1e-4 * all, "{all}");
    assert!(d.bodies()[0].solid.is_valid());
    // more than two profiles, or a strength that is no strength, say what is wrong
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": "1 +x@-80 1 -x@200", "ends": "tangent", "start": 50.0}),
    );
    assert!(e, "{t}");
}

#[test]
fn the_link_remembers_the_tangent_join_when_a_tube_changes_and_in_the_file() {
    let dir = std::env::temp_dir().join(format!("rolidium-elbow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(300)).unwrap();
    two_tubes(&mut s);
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
    // what the Loft tool of the window does: a link with the tangent join
    let join = LoftJoin::Tangent { start: 1.0, end: 1.0 };
    let kind = s
        .runner
        .doc
        .loft_link_joined(&profiles, false, LoftMode::NewBody, join)
        .unwrap();
    assert!(matches!(
        &kind,
        LinkKind::Loft {
            join: LoftJoin::Tangent { .. },
            ..
        }
    ));
    let c = s
        .runner
        .doc
        .apply(Command::AddLink {
            kind,
            sources: Vec::new(),
            name: String::new(),
        })
        .unwrap();
    let elbow = c.touched_body.unwrap();
    let want = RING * (PI / 2.0 * 80.0);
    let volume = |s: &Server| s.runner.doc.body(elbow).unwrap().solid.volume().unwrap();
    assert!((volume(&s) - want).abs() < 1e-3 * want);
    // the outside of the second tube becomes 50 mm: the two rings differ now, the join is made again, smooth and still tangent
    let outer = {
        let solid = &s.runner.doc.bodies()[1].solid;
        solid
            .faces()
            .find(|f| {
                solid
                    .cylinder_info(*f)
                    .ok()
                    .flatten()
                    .is_some_and(|c| !c.is_hole && (c.radius - 30.0).abs() < 1e-9)
            })
            .unwrap()
    };
    s.runner
        .doc
        .apply(Command::SetCylinderDiameter {
            body: ids[1],
            face: outer,
            diameter: 50.0,
        })
        .unwrap();
    let link = &s.runner.doc.state().links[0];
    assert!(
        link.error.is_none(),
        "the link was calculated again: {:?}",
        link.error
    );
    assert!(
        matches!(
            &link.kind,
            LinkKind::Loft {
                join: LoftJoin::Tangent { .. },
                ..
            }
        ),
        "and it is still a tangent join"
    );
    let after = volume(&s);
    let (small, large) = (PI * (625.0 - 400.0), RING);
    assert!(
        after < want && after > small * (PI / 2.0 * 80.0) * 0.9,
        "between the two rings along the turn: {after} (it was {want}; rings {small} and {large})"
    );
    let solid = s.runner.doc.body(elbow).unwrap().solid.clone();
    assert!(solid.is_valid());
    // and the direct join of two rings follows a change of a tube as well (the same number of holes in both profiles)
    let direct = s.runner.doc.loft_link_joined(
        &[
            LoftRef::Face {
                body: ids[0],
                face: end_face(&s, 0, glam::DVec3::new(-200.0, 0.0, 0.0)),
            },
            LoftRef::Face {
                body: ids[1],
                face: end_face(&s, 1, glam::DVec3::new(0.0, 200.0, 0.0)),
            },
        ],
        true,
        LoftMode::NewBody,
        LoftJoin::Direct,
    );
    assert!(direct.is_ok(), "{:?}", direct.err());
    // saved and read back: the join is still tangent, the elbow the same
    ok(&mut s, "save_document", json!({"path": "elbow.rolidium"}));
    ok(&mut s, "new_document", json!({}));
    ok(&mut s, "open_document", json!({"path": "elbow.rolidium"}));
    let link = &s.runner.doc.state().links[0];
    assert!(
        matches!(&link.kind, LinkKind::Loft { join: LoftJoin::Tangent { start, end }, .. } if *start == 1.0 && *end == 1.0)
    );
    let again = s.runner.doc.bodies()[2].solid.volume().unwrap();
    assert!((again - after).abs() < 1e-6 * after);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profiles_with_different_numbers_of_holes_are_named() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    two_tubes(&mut s);
    // a solid rod in place of the second tube: its end has no hole
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 60.0, "at": [200.0, 0.0, 0.0], "axis": "x", "name": "Rod"}),
    );
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": "1 +x@-80 3 -x@-200"}),
    );
    assert!(e && t.contains("profile 1 has 1, profile 2 has 0"), "{t}");
    let (t, e) = tool(
        &mut s,
        "loft_profiles",
        json!({"kind": "smooth", "faces": "1 +x@-80 3 -x@-200", "ends": "tangent"}),
    );
    assert!(e && t.contains("profile 1 has 1, profile 2 has 0"), "{t}");
}

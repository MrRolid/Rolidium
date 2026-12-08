// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Copies of bodies: the tool `duplicate_body` of the agent and the command of the document behind Ctrl+C / Ctrl+V and Duplicate of the window. A copy is a body of its own with the material, the
//! colours and the visibility of the original and a numbered name; a change of the original does not change the copy; one step of Undo takes all the copies back; a copy goes into another document;
//! a copy of a body of 1 500 faces is made well inside a second (the geometry and the display are shared, nothing is calculated again).

use rolidium_cli::mcp::Server;
use rolidium_doc::display::MeshCache;
use rolidium_doc::{Command, Document};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn tool(s: &mut Server, name: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(name, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let (t, e) = tool(s, name, args);
    assert!(!e, "{name}: {t}");
    t
}

fn volume(d: &Document, i: usize) -> f64 {
    d.bodies()[i].solid.volume().unwrap()
}

#[test]
fn the_tool_makes_copies_in_a_row_with_the_material_the_colours_and_a_numbered_name() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 30.0, "height": 37.0, "name": "Tube"}),
    );
    ok(
        &mut s,
        "add_hole",
        json!({"points": [0.0, 0.0, 37.0], "diameter": 40.0, "through": true}),
    );
    ok(
        &mut s,
        "set_material",
        json!({"body": 1, "material": "aluminium"}),
    );
    ok(&mut s, "set_color", json!({"body": 1, "color": "#ff8000"}));
    let v = volume(&s.runner.doc, 0);
    let t = ok(
        &mut s,
        "duplicate_body",
        json!({"body": 1, "count": 3, "dx": 80.0, "axis": "z", "angle": 30.0}),
    );
    assert!(t.contains("3 copies made"), "{t}");
    let d = &s.runner.doc;
    assert_eq!(d.bodies().len(), 4);
    let names: Vec<&str> = d.bodies().iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Tube", "Tube (2)", "Tube (3)", "Tube (4)"]);
    for (k, b) in d.bodies().iter().enumerate().skip(1) {
        assert!(
            (b.solid.volume().unwrap() - v).abs() < 1e-6 * v,
            "copy {k} has the volume of the original"
        );
        assert_eq!(b.material, d.bodies()[0].material, "copy {k}: the material");
        assert!(b.material.is_some());
        assert_eq!(b.color, d.bodies()[0].color, "copy {k}: the colour");
        assert!(b.visible);
        let p = b.solid.props().unwrap();
        let centre = (p.min.x + p.max.x) * 0.5;
        assert!(
            (centre - 80.0 * k as f64).abs() < 1e-6,
            "copy {k} is {k} shifts away: {centre}"
        );
    }
    // a copy of a copy counts on: "Tube (5)", not "Tube (2) (2)"
    ok(&mut s, "duplicate_body", json!({"body": 2}));
    assert_eq!(s.runner.doc.bodies()[4].name, "Tube (5)");
    // the copy is a body of its own: the original changes, the copy does not
    ok(
        &mut s,
        "pull_face",
        json!({"body": 1, "face": "top", "distance": 13.0}),
    );
    let d = &s.runner.doc;
    assert!(
        (volume(d, 0) - v * 50.0 / 37.0).abs() < 1e-3 * v,
        "the original is 50 mm high now"
    );
    assert!(
        (volume(d, 1) - v).abs() < 1e-6 * v && (volume(d, 4) - v).abs() < 1e-6 * v,
        "the copies are as they were"
    );
    // Undo: the pull, then the one copy, then the three copies in one step
    ok(&mut s, "undo", json!({}));
    ok(&mut s, "undo", json!({}));
    assert_eq!(s.runner.doc.bodies().len(), 4);
    ok(&mut s, "undo", json!({}));
    assert_eq!(
        s.runner.doc.bodies().len(),
        1,
        "one step of Undo takes the three copies back"
    );
    // nothing to copy is an error with words
    let (t, e) = tool(&mut s, "duplicate_body", json!({"body": 7}));
    assert!(e, "{t}");
}

#[test]
fn a_copy_goes_into_another_document_and_several_bodies_and_a_group_are_copied_at_once() {
    let mut a = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut a,
        "add_box",
        json!({"x": 20.0, "y": 10.0, "z": 5.0, "name": "Plate"}),
    );
    ok(
        &mut a,
        "add_cylinder",
        json!({"radius": 4.0, "height": 12.0, "at": [40.0, 0.0, 0.0], "name": "Pin"}),
    );
    ok(&mut a, "set_material", json!({"body": 2, "material": "brass"}));
    ok(&mut a, "set_visible", json!({"body": 2, "state": "hide"}));
    let ids: Vec<u64> = a.runner.doc.bodies().iter().map(|b| b.id).collect();
    // what Ctrl+C takes: it does not belong to the document
    let clip = a.runner.doc.copies_of(&ids);
    assert_eq!(clip.len(), 2);
    // another document (Ctrl+V after a file was opened): the two bodies arrive as they were, in one step
    let mut b = Document::new();
    b.apply(Command::AddBox {
        name: "Plate".into(),
        min: glam::DVec3::ZERO,
        max: glam::DVec3::splat(3.0),
    })
    .unwrap();
    b.apply(Command::AddCopies {
        copies: clip.clone(),
        group: Some("Fixture".into()),
    })
    .unwrap();
    assert_eq!(b.bodies().len(), 3);
    // the document already has a "Plate": the copy is "Plate (2)"; "Pin" is free, but a copy is still a copy
    assert_eq!(b.bodies()[1].name, "Plate (2)");
    assert_eq!(b.bodies()[2].name, "Pin (2)");
    assert_eq!(
        b.bodies()[2].material.as_ref().map(|m| m.name.as_str()),
        Some("brass")
    );
    assert!(!b.bodies()[2].visible, "a hidden body stays hidden as a copy");
    assert!((b.bodies()[1].solid.volume().unwrap() - 1000.0).abs() < 1e-9);
    // the copies of a whole group form a group of their own
    let g = &b.state().groups;
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name, "Fixture");
    assert_eq!(g[0].bodies, vec![b.bodies()[1].id, b.bodies()[2].id]);
    b.undo();
    assert!(
        b.bodies().len() == 1 && b.state().groups.is_empty(),
        "one step of Undo"
    );
    // the source is as it was
    assert_eq!(a.runner.doc.bodies().len(), 2);
}

#[test]
fn a_copy_of_a_body_of_1500_faces_is_made_in_a_fraction_of_a_second_and_shares_its_display() {
    // a toothed disc: an outline of 1 600 straight pieces pulled 20 mm, 1 602 flat faces
    use rolidium_kernel::{Profile, ProfileSegment, Solid};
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
    let solid = Solid::extrude_profile(
        &Profile { loops: vec![outline] },
        glam::DVec3::ZERO,
        glam::DVec3::Z,
        glam::DVec3::X,
        20.0,
    )
    .unwrap();
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    s.runner
        .doc
        .apply(Command::AddNamedSolids {
            solids: vec![(solid, "Sieve".into())],
        })
        .unwrap();
    let faces = s.runner.doc.bodies()[0].solid.face_count();
    assert!(faces >= 1500, "{faces} faces");
    // the display of the original is made once
    let mut cache = MeshCache::default();
    let inputs = |d: &Document| -> Vec<rolidium_doc::display::BodyInput> {
        d.bodies()
            .iter()
            .map(|b| (b.id, b.name.clone(), b.solid.clone(), b.color))
            .collect()
    };
    cache.entries(&inputs(&s.runner.doc)).unwrap();
    assert_eq!(cache.last_made, 1);
    let id = s.runner.doc.bodies()[0].id;
    let copies = s.runner.doc.copies_of(&[id]);
    let t0 = Instant::now();
    s.runner
        .doc
        .apply(Command::AddCopies { copies, group: None })
        .unwrap();
    let entries = cache.entries(&inputs(&s.runner.doc)).unwrap();
    let took = t0.elapsed().as_secs_f64();
    println!(
        "a copy of a body of {faces} faces with its display: {:.1} ms",
        took * 1e3
    );
    assert!(took < 1.0, "{took} s");
    assert_eq!(entries.len(), 2);
    assert_eq!(
        cache.last_made, 0,
        "the display of the copy is the display of the original: nothing was made"
    );
    assert!(
        std::sync::Arc::ptr_eq(&entries[0].mesh, &entries[1].mesh),
        "the triangles are shared"
    );
    assert_ne!(entries[0].stamp, entries[1].stamp);
    let d = &s.runner.doc;
    assert_eq!(d.bodies()[1].solid.face_count(), faces);
    assert_eq!(d.bodies()[1].name, "Sieve (2)");
}

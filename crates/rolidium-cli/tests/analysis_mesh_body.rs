// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The strength analysis of a body that was made from a triangle mesh and then edited: a cylinder is added to it (a circle on a face, pulled, mode auto) and removed again (its end face
//! pulled back through the body, mode cut), which leaves a round hole. On a body of this kind (a box of 1 728 flat faces from a 3MF file) the mesh generator ended the whole program: the analysis must end with a result or
//! with a message. Also the check of a body before the analysis, and the repair that the message offers.

use rolidium_cli::mcp::Server;
use rolidium_doc::{Command, Document, NewMesh};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn tool(s: &mut Server, name: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(name, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let (t, e) = tool(s, name, args);
    assert!(!e, "{name}: {t}");
    t
}

fn work_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("rolidium-mesh-body-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A plate of 6 x 4 cells of 20 mm, 4 mm thick, with a hole of 8 mm in every cell, as a triangle mesh made a body of flat and round faces, saved as a document.
fn plate_document(dir: &std::path::Path) -> (Document, f64) {
    let mesh = rolidium_mesh::gen::plate_with_holes(6, 4, 20.0, 4.0, 4.0, 24);
    let volume = mesh.signed_volume();
    let mut d = Document::new();
    d.apply(Command::AddMeshes {
        meshes: vec![NewMesh {
            name: "plate".into(),
            mesh: Arc::new(mesh),
            verified: true,
        }],
    })
    .unwrap();
    let id = d.meshes()[0].id;
    d.apply(Command::ConvertMesh {
        body: id,
        tolerance: 0.02,
        round: true,
        keep: false,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    rolidium_doc::file::save_file(&d, &dir.join("plate.rolidium"), None, "test").unwrap();
    (d, volume)
}

fn volume_of(s: &Server, number: usize) -> f64 {
    s.runner.doc.bodies()[number - 1].solid.volume().unwrap()
}

#[test]
fn a_cylinder_added_to_a_body_of_a_triangle_mesh_and_removed_again_is_analysed() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = work_dir("cylinder");
    let (_, plate) = plate_document(&dir);
    let mut s = Server::new(Some(&dir), Duration::from_secs(900)).unwrap();
    ok(&mut s, "open_document", json!({"path": "plate.rolidium"}));
    let faces_before = s.runner.doc.bodies()[0].solid.face_count();
    assert!(
        (volume_of(&s, 1) - plate).abs() < 0.01 * plate,
        "the body has the volume of the mesh"
    );
    // the round holes of the body are circles, those of the mesh polygons: the volume of the body is the base from here on
    let plate = volume_of(&s, 1);
    // a circle of 12 mm on the plate, where four cells meet (no hole there), pulled 26 mm up: the mode auto adds a cylinder
    ok(&mut s, "start_sketch", json!({"on": "top", "body": 1}));
    ok(
        &mut s,
        "sketch_circle",
        json!({"cx": 60.0, "cy": 40.0, "diameter": 12.0}),
    );
    let t = ok(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": 26.0, "mode": "auto"}),
    );
    let with_pin = volume_of(&s, 1);
    let pin = std::f64::consts::PI * 36.0 * 26.0;
    assert!(
        s.runner.doc.bodies().len() == 1 && (with_pin - plate - pin).abs() < 0.02 * pin,
        "a cylinder of 26 mm stands on the plate: {with_pin} against {} ({t})",
        plate + pin
    );
    // its end face pulled back through the plate, mode cut: the cylinder is gone and a hole of 12 mm is left
    ok(
        &mut s,
        "pull_face",
        json!({"body": 1, "face": "top", "distance": -40.0, "mode": "cut"}),
    );
    let with_hole = volume_of(&s, 1);
    let hole = std::f64::consts::PI * 36.0 * 4.0;
    assert!(
        (with_hole - (plate - hole)).abs() < 0.02 * hole,
        "the plate with one more hole: {with_hole} against {}",
        plate - hole
    );
    let faces_after = s.runner.doc.bodies()[0].solid.face_count();
    println!("faces: {faces_before} before, {faces_after} after the cylinder was added and removed");
    assert!(
        faces_after > faces_before,
        "the wall of the new hole is a face more"
    );
    // the body is one valid closed solid, and the analysis ends with a result
    rolidium_cli::analyze::check_body(&s.runner.doc.bodies()[0].solid).unwrap();
    let (t, e) = tool(
        &mut s,
        "analyze",
        json!({"body": 1, "material": "PLA", "fix": "-x", "force": "+x 0 0 -20", "size": 2.5, "quick": true, "image": false}),
    );
    assert!(!e, "{t}");
    assert!(t.starts_with("RESULT:"), "{}", &t[..t.len().min(300)]);
}

#[test]
fn a_body_of_two_pieces_is_refused_before_the_meshing_with_what_to_do() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = work_dir("pieces");
    let mut s = Server::new(Some(&dir), Duration::from_secs(300)).unwrap();
    ok(&mut s, "add_box", json!({"x": 20.0, "y": 20.0, "z": 20.0}));
    // one valid box passes
    rolidium_cli::analyze::check_body(&s.runner.doc.bodies()[0].solid).unwrap();
    // a slot cut right through the middle leaves two pieces in one body
    ok(&mut s, "start_sketch", json!({"on": "top", "body": 1}));
    ok(
        &mut s,
        "sketch_rectangle",
        json!({"x1": 8.0, "y1": -5.0, "x2": 12.0, "y2": 25.0}),
    );
    let (t, e) = tool(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": -20.0, "mode": "cut"}),
    );
    if e || s.runner.doc.bodies().len() != 1 {
        // the program does not leave a body of two pieces (it refuses the cut or splits the body): nothing to check
        println!("the cut did not leave one body of two pieces: {t}");
        return;
    }
    let r = rolidium_cli::analyze::check_body(&s.runner.doc.bodies()[0].solid);
    let msg = r.expect_err("a body of two pieces is not analysed");
    assert!(msg.starts_with(rolidium_cli::analyze::BODY_CHECK), "{msg}");
    assert!(
        msg.contains("separate pieces") || msg.contains("not one valid closed solid"),
        "{msg}"
    );
    let (t, e) = tool(
        &mut s,
        "analyze",
        json!({"body": 1, "material": "PLA", "fix": "-x", "force": "+x 0 0 -20", "image": false}),
    );
    assert!(e && t.contains(rolidium_cli::analyze::BODY_CHECK), "{t}");
}

#[test]
fn the_repair_of_a_body_merges_the_faces_on_one_surface_and_keeps_the_volume() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = work_dir("repair");
    let (mut d, _) = plate_document(&dir);
    let id = d.bodies()[0].id;
    let (v0, f0) = (
        d.bodies()[0].solid.volume().unwrap(),
        d.bodies()[0].solid.face_count(),
    );
    d.apply(Command::RepairBody { body: id }).unwrap();
    let (v1, f1) = (
        d.bodies()[0].solid.volume().unwrap(),
        d.bodies()[0].solid.face_count(),
    );
    assert!((v1 - v0).abs() < 1e-4 * v0, "the volume stays: {v0} -> {v1}");
    assert!(f1 <= f0 && d.bodies()[0].solid.is_valid(), "{f0} -> {f1} faces");
    d.undo();
    assert_eq!(d.bodies()[0].solid.face_count(), f0, "one step of Undo");
}

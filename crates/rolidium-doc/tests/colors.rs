// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The colour of a body and of single faces: set by commands (one step of Undo each), kept in the file, found again by the anchor of the face; a file with colours opens in an
//! older program that does not know the key of the faces (it keeps the key when it saves the file again).
use rolidium_doc::{Command, Document};
use rolidium_kernel::{DVec3, FaceKind, Solid};

fn doc() -> (Document, u64) {
    let mut d = Document::new();
    d.apply(Command::AddNamedSolids {
        solids: vec![(
            Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap(),
            "box".into(),
        )],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    (d, id)
}

fn top(d: &Document, id: u64) -> rolidium_kernel::FaceId {
    let s = &d.body(id).unwrap().solid;
    s.faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && i.normal.dot(DVec3::Z) > 0.999
        })
        .unwrap()
}

#[test]
fn body_and_face_colours_are_set_undone_saved_and_found_again() {
    let (mut d, id) = doc();
    d.apply(Command::SetBodyColor {
        body: id,
        color: [0.9, 0.1, 0.1],
    })
    .unwrap();
    assert_eq!(d.body(id).unwrap().color, [0.9, 0.1, 0.1]);
    let f = top(&d, id);
    d.apply(Command::SetFaceColor {
        body: id,
        face: f,
        color: Some([0.1, 0.9, 0.1]),
    })
    .unwrap();
    assert_eq!(d.face_colors_of(id), vec![(f.0, [0.1, 0.9, 0.1])]);
    // the same face again: replaced, not added
    d.apply(Command::SetFaceColor {
        body: id,
        face: f,
        color: Some([0.2, 0.2, 0.9]),
    })
    .unwrap();
    assert_eq!(d.face_colors_of(id), vec![(f.0, [0.2, 0.2, 0.9])]);
    // the file
    let bytes = rolidium_doc::file::save_to_bytes(&d, None, "test").unwrap();
    let d2 = Document::from_loaded(rolidium_doc::file::load_from_bytes(&bytes).unwrap());
    assert_eq!(d2.body(id).unwrap().color, [0.9, 0.1, 0.1]);
    assert_eq!(d2.face_colors_of(id).len(), 1);
    // saved again by a program that does not know the colours of faces (its extras keep the key) comes back the same: saving the loaded document again keeps them
    let bytes2 = rolidium_doc::file::save_to_bytes(&d2, None, "test").unwrap();
    let d3 = Document::from_loaded(rolidium_doc::file::load_from_bytes(&bytes2).unwrap());
    assert_eq!(d3.face_colors_of(id).len(), 1);
    // the face has the colour of the body again
    d.apply(Command::SetFaceColor {
        body: id,
        face: f,
        color: None,
    })
    .unwrap();
    assert!(d.face_colors_of(id).is_empty());
    // Undo goes back one step at a time
    assert!(d.undo());
    assert_eq!(d.face_colors_of(id).len(), 1);
    // a body edited afterwards (moved by a pull of its top) keeps the colour of the face that did not move
    let side = d
        .body(id)
        .unwrap()
        .solid
        .faces()
        .find(|g| {
            let i = d.body(id).unwrap().solid.face_info(*g).unwrap();
            i.kind == FaceKind::Plane && i.normal.dot(DVec3::X) > 0.999
        })
        .unwrap();
    d.apply(Command::SetFaceColor {
        body: id,
        face: side,
        color: Some([0.5, 0.5, 0.5]),
    })
    .unwrap();
    d.apply(Command::PullFace {
        body: id,
        face: top(&d, id),
        distance: 5.0,
        mode: rolidium_doc::PullMode::Auto,
    })
    .unwrap();
    let colours = d.face_colors_of(id);
    assert!(
        colours.iter().any(|(_, c)| *c == [0.5, 0.5, 0.5]),
        "the side wall keeps its colour: {colours:?}"
    );
}

#[test]
fn a_bad_colour_is_refused() {
    let (mut d, id) = doc();
    assert!(d
        .apply(Command::SetBodyColor {
            body: id,
            color: [2.0, 0.0, 0.0]
        })
        .is_err());
    assert!(d
        .apply(Command::SetBodyColor {
            body: id,
            color: [f32::NAN, 0.0, 0.0]
        })
        .is_err());
}

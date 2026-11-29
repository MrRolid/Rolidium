// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! "Up to" with several faces selected: each goes to the target by its own distance in one step; a refusal names the face and nothing changes.
use rolidium_doc::{Command, Document, PullItem, PullMode};
use rolidium_kernel::{DVec3, FaceId, FaceKind, Solid};

fn top_face(s: &Solid) -> FaceId {
    s.faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && i.normal.dot(DVec3::Z) > 0.999
        })
        .unwrap()
}

fn doc() -> Document {
    let mut d = Document::new();
    d.apply(Command::AddNamedSolids {
        solids: vec![
            (
                Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 10.0, 10.0)).unwrap(),
                "low".into(),
            ),
            (
                Solid::cuboid(DVec3::new(30.0, 0.0, 0.0), DVec3::new(40.0, 10.0, 15.0)).unwrap(),
                "high".into(),
            ),
        ],
    })
    .unwrap();
    d
}

#[test]
fn every_selected_face_goes_to_the_target_by_its_own_distance() {
    let mut d = doc();
    let (a, b) = (d.bodies()[0].id, d.bodies()[1].id);
    let (fa, fb) = (
        top_face(&d.body(a).unwrap().solid),
        top_face(&d.body(b).unwrap().solid),
    );
    d.apply(Command::PullEach {
        items: vec![
            (PullItem::Face { body: a, face: fa }, 15.0),
            (PullItem::Face { body: b, face: fb }, 10.0),
        ],
        mode: PullMode::Auto,
    })
    .unwrap();
    for id in [a, b] {
        let (_, hi) = d.body(id).unwrap().solid.bounding_box().unwrap();
        assert!((hi.z - 25.0).abs() < 1e-6, "both tops are at 25: {}", hi.z);
    }
    assert!(d.undo());
    assert!(
        (d.body(a).unwrap().solid.bounding_box().unwrap().1.z - 10.0).abs() < 1e-6,
        "one step of Undo takes both back"
    );
}

#[test]
fn a_face_that_cannot_reach_the_target_is_named_and_nothing_changes() {
    let mut d = doc();
    let (a, b) = (d.bodies()[0].id, d.bodies()[1].id);
    let (fa, fb) = (
        top_face(&d.body(a).unwrap().solid),
        top_face(&d.body(b).unwrap().solid),
    );
    // the second one would have to go 40 mm down through a body that is 15 mm high
    let e = d
        .apply(Command::PullEach {
            items: vec![
                (PullItem::Face { body: a, face: fa }, 5.0),
                (PullItem::Face { body: b, face: fb }, -40.0),
            ],
            mode: PullMode::Auto,
        })
        .unwrap_err()
        .to_string();
    assert!(e.contains("selected face number 2") && e.contains("high"), "{e}");
    assert!(
        (d.body(a).unwrap().solid.bounding_box().unwrap().1.z - 10.0).abs() < 1e-6,
        "nothing changed"
    );
}

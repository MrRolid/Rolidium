// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The origin of a sketch plane (D175): new planes get the world origin projected onto them, but a sketch saved before keeps its own origin when the file is opened;
//! nothing in it is worked out again.

use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef, ShapeCopy};
use rolidium_doc::*;
use rolidium_kernel::DVec3;

#[test]
fn a_sketch_saved_with_its_origin_at_a_clicked_point_keeps_it_when_opened() {
    let mut d = Document::new();
    // the plane of a sketch made before D175 on a top face at 100: the origin at the clicked point, not above the world origin
    let plane = PlaneDef {
        origin: DVec3::new(5.5, 7.25, 100.0),
        normal: DVec3::Z,
        x_dir: DVec3::X,
    };
    let sk = d
        .apply(Command::AddShapes {
            target: SketchTarget::New { plane, body: None },
            shapes: vec![ShapeCopy {
                pieces: vec![Entity::Circle {
                    center: DVec2::new(1.0, 2.0),
                    radius: 3.0,
                }],
                smooth: vec![false],
            }],
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let centre = |d: &Document| {
        let s = d.sketch(sk).unwrap();
        let c = s
            .sketch
            .entities()
            .iter()
            .find_map(|(_, e)| match e {
                Entity::Circle { center, .. } => Some(*center),
                _ => None,
            })
            .unwrap();
        (s.plane, s.plane.to_3d(c))
    };
    let (p0, c0) = centre(&d);
    let bytes = file::save_to_bytes(&d, None, "test").unwrap();
    let d2 = Document::from_loaded(file::load_from_bytes(&bytes).unwrap());
    let (p1, c1) = centre(&d2);
    assert_eq!(p1, p0, "the plane with its origin is kept");
    assert!(
        (c1 - c0).length() < 1e-12,
        "the circle stays where it was: {c1:?}"
    );
    assert!((c1 - DVec3::new(6.5, 9.25, 100.0)).length() < 1e-12);
}

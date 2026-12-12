// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What a cut says when it would take a whole body (D176): a region of a sketch on a free plane pulled down with Cut through two bodies, one of them wholly inside the
//! volume. The pull is refused, the message names that body and says that the cut takes all of it (not a failure of the calculation); a cut that takes only parts goes on.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, Document, ItemId, PullMode, SketchTarget};
use rolidium_kernel::Solid;

fn setup(small_inside: bool) -> (Document, u64) {
    let mut d = Document::new();
    let small = if small_inside {
        Solid::cuboid(DVec3::new(2.0, 2.0, 8.0), DVec3::new(6.0, 6.0, 12.0)).unwrap()
    } else {
        // reaches below the volume of the cut (z from 5): only its top is taken
        Solid::cuboid(DVec3::new(2.0, 2.0, 0.0), DVec3::new(6.0, 6.0, 12.0)).unwrap()
    };
    let wide = Solid::cuboid(DVec3::new(20.0, 0.0, 0.0), DVec3::new(50.0, 10.0, 25.0)).unwrap();
    d.apply(Command::AddSolids {
        solids: vec![small, wide],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    d.apply(Command::Rename {
        target: ItemId::Body(id),
        name: "Little block".into(),
    })
    .unwrap();
    // a square 30 x 30 on the plane z = 20 (no body)
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z);
    let corners = [
        DVec2::new(0.0, 0.0),
        DVec2::new(30.0, 0.0),
        DVec2::new(30.0, 30.0),
        DVec2::new(0.0, 30.0),
    ];
    let mut sk = None;
    for k in 0..4 {
        let target = match sk {
            None => SketchTarget::New { plane, body: None },
            Some(s) => SketchTarget::Existing(s),
        };
        let c = d
            .apply(Command::AddEntity {
                target,
                entity: Entity::Line {
                    a: corners[k],
                    b: corners[(k + 1) % 4],
                },
            })
            .unwrap();
        sk = sk.or(c.created_sketch);
    }
    (d, sk.unwrap())
}

#[test]
fn a_cut_that_takes_a_whole_body_names_it_and_is_no_failure_of_the_kernel() {
    let (mut d, sk) = setup(true);
    let before: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    let Err(e) = d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -15.0,
        mode: PullMode::Cut,
    }) else {
        panic!("the cut would take the whole little block")
    };
    let t = e.to_string();
    assert!(
        t.contains("'Little block'") && t.contains("takes all of it"),
        "{t}"
    );
    assert!(!t.contains("kernel"), "{t}");
    // nothing changed
    let after: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert_eq!(before, after);
}

#[test]
fn a_cut_that_takes_parts_of_the_bodies_goes_on() {
    let (mut d, sk) = setup(false);
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -15.0,
        mode: PullMode::Cut,
    })
    .unwrap();
    let v: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    // the little block keeps z 0..5, the wide one loses x 20..30, y 0..10, z 5..20
    assert!((v[0] - 4.0 * 4.0 * 5.0).abs() < 1e-6, "{v:?}");
    assert!(
        (v[1] - (30.0 * 10.0 * 25.0 - 10.0 * 10.0 * 15.0)).abs() < 1e-6,
        "{v:?}"
    );
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A cut through several bodies, one of them wholly inside its volume (D176, D178): a region of a sketch on a free plane pulled down with Cut. The cut is made on the
//! other bodies and the body inside is left as it is and named (it used to block the whole cut); deleting it after the cut is one step of Undo with the cut. A cut
//! that would take only whole bodies is refused, naming them (not a failure of the calculation). A cut that takes only parts goes on.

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
fn a_cut_through_two_bodies_leaves_the_one_inside_and_deleting_it_is_one_undo_with_the_cut() {
    let (mut d, sk) = setup(true);
    let little = d.bodies()[0].id;
    let before: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -15.0,
            mode: PullMode::Cut,
        })
        .expect("the cut is made on the other body");
    assert_eq!(c.swallowed, vec![little], "the body inside is named");
    let v: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert_eq!(v[0], before[0], "the little block is left as it was");
    assert!(
        (v[1] - (30.0 * 10.0 * 25.0 - 10.0 * 10.0 * 15.0)).abs() < 1e-6,
        "the wide body lost x 20..30, y 0..10, z 5..20: {v:?}"
    );
    let t = rolidium_doc::swallowed_text(&["Little block".to_string()]);
    assert!(t.contains("'Little block'") && t.contains("wholly inside"), "{t}");
    // "Delete also Little block": one Undo brings back the cut and the body
    let depth = d.undo_depth();
    d.apply(Command::DeleteSwallowed {
        bodies: vec![little],
        join_undo: true,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert_eq!(d.undo_depth(), depth, "the delete joined the step of the cut");
    d.undo();
    let v: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert_eq!(v, before, "one Undo brings back both");
}

#[test]
fn a_cut_that_would_take_only_whole_bodies_is_refused_and_names_them() {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cuboid(DVec3::new(2.0, 2.0, 8.0), DVec3::new(6.0, 6.0, 12.0)).unwrap()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New { plane, body: None },
            entity: Entity::Circle {
                center: DVec2::new(4.0, 4.0),
                radius: 10.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    for mode in [PullMode::Cut, PullMode::Auto] {
        let Err(e) = d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -15.0,
            mode,
        }) else {
            panic!("{mode:?}: the cut would take the whole block and nothing else")
        };
        match &e {
            rolidium_doc::DocError::Swallowed { bodies, text, .. } => {
                assert_eq!(bodies, &vec![id]);
                assert!(
                    text.contains("takes all of it") && !text.contains("kernel"),
                    "{text}"
                );
            }
            e => panic!("{mode:?}: {e}"),
        }
        assert_eq!(d.bodies().len(), 1);
    }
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

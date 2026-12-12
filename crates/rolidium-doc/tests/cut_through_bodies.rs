// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Remove takes from every visible body the volume of the cut goes through (D177). A circle drawn on the top of the upper of two bodies and cut down through
//! both used to take only from the upper body (the one the sketch was drawn on); the lower stayed whole. A hidden body is not cut; one Undo brings all back.
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::*;
use rolidium_kernel::DVec3;

const R: f64 = 5.0;

/// Two boxes 40 x 30, the lower from z 0 to 10, the upper from 10 to 20, and a circle of radius 5 on the top of the upper one (the sketch belongs to it).
fn two_boxes() -> (Document, BodyId, BodyId, SketchId) {
    let mut d = Document::new();
    d.apply(Command::AddBox {
        name: "Lower".into(),
        min: DVec3::ZERO,
        max: DVec3::new(40.0, 30.0, 10.0),
    })
    .unwrap();
    d.apply(Command::AddBox {
        name: "Upper".into(),
        min: DVec3::new(0.0, 0.0, 10.0),
        max: DVec3::new(40.0, 30.0, 20.0),
    })
    .unwrap();
    let (lower, upper) = (d.bodies()[0].id, d.bodies()[1].id);
    let sk = d
        .apply(Command::AddEntities {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z),
                body: Some(upper),
            },
            entities: vec![Entity::Circle {
                center: DVec2::new(20.0, 15.0),
                radius: R,
            }],
        })
        .unwrap()
        .created_sketch
        .unwrap();
    (d, lower, upper, sk)
}

fn volume(d: &Document, id: BodyId) -> f64 {
    d.body(id).unwrap().solid.volume().unwrap()
}

#[test]
fn a_region_cut_down_through_two_bodies_takes_from_both() {
    let (mut d, lower, upper, sk) = two_boxes();
    let (vl, vu) = (volume(&d, lower), volume(&d, upper));
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -15.0,
            mode: PullMode::Cut,
        })
        .unwrap();
    let hole = std::f64::consts::PI * R * R;
    // the upper body loses the whole depth of 10, the lower the 5 that remain
    assert!(
        (vu - volume(&d, upper) - hole * 10.0).abs() < 1e-3 * hole,
        "upper"
    );
    assert!((vl - volume(&d, lower) - hole * 5.0).abs() < 1e-3 * hole, "lower");
    assert_eq!(
        c.cut_from,
        vec![upper, lower],
        "the status line names both, the body of the sketch first"
    );
    // one Undo brings both back
    d.undo();
    assert!((volume(&d, upper) - vu).abs() < 1e-6);
    assert!((volume(&d, lower) - vl).abs() < 1e-6);
}

#[test]
fn a_hidden_body_is_not_cut() {
    let (mut d, lower, upper, sk) = two_boxes();
    d.apply(Command::SetVisible {
        target: ItemId::Body(lower),
        visible: false,
    })
    .unwrap();
    let vl = volume(&d, lower);
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -15.0,
            mode: PullMode::Cut,
        })
        .unwrap();
    assert_eq!(c.cut_from, vec![upper]);
    assert!(
        (volume(&d, lower) - vl).abs() < 1e-6,
        "the hidden body stays whole"
    );
}

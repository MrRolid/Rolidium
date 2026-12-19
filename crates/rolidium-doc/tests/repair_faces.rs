// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The repair of faces of a body that nearly coincide (R3-2): a column whose lower wall is a cylinder with its axis 0.01 mm off the axis of the upper wall and of
//! the bore. The repair puts the lower wall on the common axis (one step of Undo, the volume changes only by what the move of the wall sweeps), after it a cut by
//! a circle on the axis takes the wall cleanly (before it a sliver 0.01 mm thick stayed), and a body with nothing to repair is refused with the reason.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, Document, PullMode, SketchTarget};
use rolidium_kernel::{BooleanOp, Solid};
use std::f64::consts::PI;

fn column() -> Solid {
    let lower = Solid::cylinder(20.0, 30.0, DVec3::new(0.01, 0.0, 0.0), DVec3::Z).unwrap();
    let neck = Solid::cylinder(17.0, 7.0, DVec3::new(0.0, 0.0, 29.0), DVec3::Z).unwrap();
    let upper = Solid::cylinder(20.0, 25.0, DVec3::new(0.0, 0.0, 35.0), DVec3::Z).unwrap();
    let bore = Solid::cylinder(8.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    let s = lower.boolean(&neck, BooleanOp::Fuse).unwrap().solid;
    let s = s.boolean(&upper, BooleanOp::Fuse).unwrap().solid;
    s.boolean(&bore, BooleanOp::Cut).unwrap().solid
}

/// A circle of radius 20 on the z axis on the plane of the top, cut 40 mm down: the bodies left and their volumes.
fn cut_wall(d: &mut Document) -> Vec<f64> {
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 60.0), DVec3::Z);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New { plane, body: None },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: 20.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -40.0,
        mode: PullMode::Cut,
    })
    .unwrap();
    d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect()
}

#[test]
fn the_repair_puts_the_wall_on_the_common_axis_and_the_cut_takes_it_cleanly() {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![column()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let v0 = d.bodies()[0].solid.volume().unwrap();
    let expected = PI * (400.0 - 64.0) * 20.0;

    // before: the sliver of the lower wall outside the circle stays (z 20..30, at most 0.01 mm thick)
    let mut before = d.clone();
    let v = cut_wall(&mut before);
    assert!(v.iter().sum::<f64>() - expected > 1.0, "{v:?}");

    let depth = d.undo_depth();
    let c = d
        .apply(Command::RepairFaces {
            bodies: vec![id],
            tolerance: rolidium_doc::REPAIR_TOLERANCE,
            then: None,
        })
        .unwrap();
    let notice = c.notice.unwrap();
    assert!(
        notice.contains("were repaired: 1 put on the surface") && notice.contains("0.0100 mm"),
        "{notice}"
    );
    assert_eq!(d.undo_depth(), depth + 1, "one step of Undo");
    let v1 = d.bodies()[0].solid.volume().unwrap();
    assert!((v1 - v0).abs() <= 2.0 * PI * 20.0 * 30.0 * 0.01, "{v0} -> {v1}");
    assert!(d.bodies()[0].solid.near_faces(0.02).unwrap().is_empty());

    let mut after = d.clone();
    let v = cut_wall(&mut after);
    assert_eq!(v.len(), 1);
    assert!((v[0] - expected).abs() < 1e-6 * expected, "{v:?} vs {expected}");

    d.undo();
    assert_eq!(
        d.bodies()[0].solid.volume().unwrap(),
        v0,
        "Undo brings back the body as it was"
    );
}

#[test]
fn nothing_to_repair_is_said() {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(20.0, 60.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let e = d
        .apply(Command::RepairFaces {
            bodies: vec![id],
            tolerance: 0.02,
            then: None,
        })
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("Nothing to repair") && e.contains("within 0.02 mm"),
        "{e}"
    );
    // a smaller tolerance than the faces are apart finds nothing on the column either
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![column()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let e = d
        .apply(Command::RepairFaces {
            bodies: vec![id],
            tolerance: 0.005,
            then: None,
        })
        .unwrap_err()
        .to_string();
    assert!(e.contains("within 0.005 mm"), "{e}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The offer to repair faces that nearly coincide after an operation failed on them (R3-2). The generic body of the test makes the kernel leave a sliver
//! rather than fail, so the failure of such a cut is made by the test switch `ROLIDIUM_TEST_NEAR_FACES_FAIL` (a cut of a body with such faces fails as the
//! cuts of a model of the author did); the offer, the repair and the cut made again after it are the real ones.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, DocError, Document, PullMode, SketchTarget};
use rolidium_kernel::{BooleanOp, Solid};
use std::f64::consts::PI;

/// The column of `repair_faces.rs`: the lower wall 0.01 mm off the axis of the upper wall and of the bore.
fn column() -> Solid {
    let lower = Solid::cylinder(20.0, 30.0, DVec3::new(0.01, 0.0, 0.0), DVec3::Z).unwrap();
    let neck = Solid::cylinder(17.0, 7.0, DVec3::new(0.0, 0.0, 29.0), DVec3::Z).unwrap();
    let upper = Solid::cylinder(20.0, 25.0, DVec3::new(0.0, 0.0, 35.0), DVec3::Z).unwrap();
    let bore = Solid::cylinder(8.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap();
    let s = lower.boolean(&neck, BooleanOp::Fuse).unwrap().solid;
    let s = s.boolean(&upper, BooleanOp::Fuse).unwrap().solid;
    s.boolean(&bore, BooleanOp::Cut).unwrap().solid
}

/// A document with the column and a circle of radius 20 on the z axis on the plane of its top.
fn column_and_circle() -> (Document, u64, u64) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![column()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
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
    (d, id, sk)
}

// one test: the switch is an environment variable of the process
#[test]
fn a_failed_cut_on_near_faces_offers_the_repair_only_when_it_helps() {
    // the cut fails whatever the faces are: the repair does not help, the error stays as it was and nothing is offered
    std::env::set_var("ROLIDIUM_TEST_NEAR_FACES_FAIL", "always");
    let (mut d, _, sk) = column_and_circle();
    let e = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -40.0,
            mode: PullMode::Cut,
        })
        .unwrap_err();
    assert!(matches!(e, DocError::Kernel(_)), "{e:?}");
    assert!(!e.to_string().contains("nearly coincide"), "{e}");

    // the cut fails on the faces that nearly coincide: the repair is offered, and the button repairs them and makes the cut
    std::env::set_var("ROLIDIUM_TEST_NEAR_FACES_FAIL", "1");
    let (mut d, id, sk) = column_and_circle();
    let depth = d.undo_depth();
    let e = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: -40.0,
            mode: PullMode::Cut,
        })
        .unwrap_err();
    let DocError::NearFaces { text, fix } = e else {
        panic!("the repair is offered: {e}")
    };
    assert!(
        text.contains("inside out") && text.contains("nearly coincide") && text.contains("'Repair faces'"),
        "{text}"
    );
    assert!(
        matches!(&*fix, Command::RepairFaces { bodies, then: Some(_), .. } if bodies == &vec![id]),
        "{fix:?}"
    );
    // the button: the faces are repaired and the cut is made, one step of Undo
    let c = d.apply(*fix).unwrap();
    assert!(c.notice.unwrap_or_default().contains("were repaired"));
    assert_eq!(d.undo_depth(), depth + 1);
    let expected = PI * (400.0 - 64.0) * 20.0;
    let v: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert_eq!(v.len(), 1);
    assert!((v[0] - expected).abs() < 1e-6 * expected, "{v:?}");
    std::env::remove_var("ROLIDIUM_TEST_NEAR_FACES_FAIL");
}

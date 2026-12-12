// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Shapes that nearly lie on the round faces of a body (D178). A circle drawn 0.011 mm off the axis of a cylinder, pulled onto it, makes faces that nearly touch:
//! the pull is not made blindly; the offered fix aligns the circle (the centre onto the axis, the radius to the radius of the cylinder) and makes the pull, and
//! the result is one body of the right volume; one Undo takes back both. The alignment works also on a plane above the cylinder (its axis gives the centre
//! there). Two bodies whose round faces nearly lie on each other are aligned before a merge.
use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{CombineOp, Command, DocError, Document, PullMode, SketchTarget};
use rolidium_kernel::Solid;
use std::f64::consts::PI;

const R: f64 = 10.0;

fn cylinder() -> Document {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(R, 20.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    d
}

fn circle_on(d: &mut Document, z: f64, body: bool, center: DVec2, radius: f64) -> u64 {
    let id = d.bodies()[0].id;
    d.apply(Command::AddEntity {
        target: SketchTarget::New {
            plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z),
            body: body.then_some(id),
        },
        entity: Entity::Circle { center, radius },
    })
    .unwrap()
    .created_sketch
    .unwrap()
}

fn the_circle(d: &Document, sk: u64) -> (DVec2, f64) {
    let s = d.sketches().iter().find(|s| s.id == sk).unwrap();
    match s.sketch.entities()[0].1 {
        Entity::Circle { center, radius } => (center, radius),
        ref e => panic!("{e:?}"),
    }
}

#[test]
fn a_circle_off_by_a_hundredth_is_aligned_and_pulled_into_one_body() {
    let mut d = cylinder();
    let sk = circle_on(&mut d, 20.0, true, DVec2::new(0.011, 0.0), R);
    let pull = Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: 10.0,
        mode: PullMode::Add,
    };
    let Err(DocError::NearMiss { text, fix }) = d.apply(pull) else {
        panic!("the circle nearly lies on the round face: the pull is not made blindly")
    };
    assert!(text.contains("0.0110 mm off its axis"), "{text}");
    assert_eq!(d.bodies().len(), 1);
    assert!((d.bodies()[0].solid.volume().unwrap() - PI * R * R * 20.0).abs() < 1e-6);
    // "Align to the edge": the circle onto the axis and the pull made, one body of the right volume
    let depth = d.undo_depth();
    let c = d.apply(*fix).unwrap();
    assert!(c.notice.unwrap_or_default().contains("aligned"));
    assert_eq!(d.bodies().len(), 1, "one body");
    let v = d.bodies()[0].solid.volume().unwrap();
    assert!((v - PI * R * R * 30.0).abs() < 1e-6, "volume {v}");
    assert_eq!(d.undo_depth(), depth + 1, "one step of Undo");
    d.undo();
    assert!((d.bodies()[0].solid.volume().unwrap() - PI * R * R * 20.0).abs() < 1e-6);
    let (c, r) = the_circle(&d, sk);
    assert_eq!(
        (c, r),
        (DVec2::new(0.011, 0.0), R),
        "Undo brings back the circle as it was drawn"
    );
}

#[test]
fn a_circle_on_a_plane_above_the_cylinder_takes_its_axis_and_radius() {
    let mut d = cylinder();
    let sk = circle_on(&mut d, 60.0, false, DVec2::new(0.0087, -0.004), R + 0.0123);
    let c = d
        .apply(Command::AlignSketch {
            sketch: sk,
            entities: Vec::new(),
            bodies: Vec::new(),
            then: None,
        })
        .unwrap();
    assert_eq!(c.notice.as_deref(), Some("Shapes aligned to the edges: 1"));
    let (c, r) = the_circle(&d, sk);
    assert!(c.length() < 1e-12, "the centre is on the axis: {c:?}");
    assert_eq!(r, R, "the radius of the cylinder");
    // nothing more to align
    let c = d
        .apply(Command::AlignSketch {
            sketch: sk,
            entities: Vec::new(),
            bodies: Vec::new(),
            then: None,
        })
        .unwrap();
    assert!(c.notice.unwrap().starts_with("Nothing to align"));
}

#[test]
fn bodies_whose_round_faces_nearly_lie_on_each_other_are_aligned_before_a_merge() {
    let mut d = cylinder();
    // a sleeve round the top of the cylinder, its hole 0.01 mm off the axis and 0.005 mm too wide
    let outer = Solid::cylinder(15.0, 10.0, DVec3::new(0.01, 0.0, 15.0), DVec3::Z).unwrap();
    let hole = Solid::cylinder(R + 0.005, 12.0, DVec3::new(0.01, 0.0, 14.0), DVec3::Z).unwrap();
    let sleeve = outer
        .boolean(&hole, rolidium_kernel::BooleanOp::Cut)
        .unwrap()
        .solid;
    d.apply(Command::AddSolids { solids: vec![sleeve] }).unwrap();
    let (a, b) = (d.bodies()[0].id, d.bodies()[1].id);
    let merge = Command::Combine {
        target: a,
        tools: vec![b],
        op: CombineOp::Merge,
        keep_tools: false,
        source_colors: true,
        tolerance: 0.0,
    };
    let Err(DocError::NearMiss { text, fix }) = d.apply(merge) else {
        panic!("the hole of the sleeve nearly lies on the cylinder")
    };
    assert!(text.contains("nearly lies on a face of"), "{text}");
    d.apply(*fix).unwrap();
    assert_eq!(d.bodies().len(), 1, "one body");
    let v = d.bodies()[0].solid.volume().unwrap();
    // the simpler body of the two (the cylinder: 3 faces, the sleeve 4) is moved onto the axis of the hole and takes its radius: the cylinder (r 10.005, z 0..20)
    // and the sleeve (r 15, z 15..25) with its hole of the same radius
    let r = R + 0.005;
    let want = PI * r * r * 20.0 + PI * (15.0 * 15.0 - r * r) * 10.0;
    assert!((v - want).abs() < 1e-3, "volume {v} (expected {want})");
}

#[test]
fn a_pull_up_to_a_target_is_checked_too() {
    let mut d = cylinder();
    let sk = circle_on(&mut d, 20.0, true, DVec2::new(0.011, 0.0), R);
    // the way "Up to" pulls: each item by its own distance
    let each = Command::PullEach {
        items: vec![(
            rolidium_doc::PullItem::Region {
                sketch: sk,
                region: 0,
            },
            10.0,
        )],
        mode: PullMode::Add,
    };
    let Err(DocError::NearMiss { fix, .. }) = d.apply(each) else {
        panic!("the circle nearly lies on the round face: the pull up to a target is not made blindly either")
    };
    d.apply(*fix).unwrap();
    assert_eq!(d.bodies().len(), 1, "one body");
    let v = d.bodies()[0].solid.volume().unwrap();
    assert!((v - PI * R * R * 30.0).abs() < 1e-6, "volume {v}");
}

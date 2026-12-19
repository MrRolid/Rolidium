// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A thin part after a cut (R3-3): a cut that passes but leaves a sliver along faces that nearly coincide (the generic column of R3-2, whose lower wall is a
//! cylinder 0.01 mm off the axis, cut by a circle of the radius of the wall on the axis) says so and carries the command that repairs the faces and makes the
//! cut again in its place: one step of Undo for both, Redo brings it back, and a step made in between refuses it. A clean cut says nothing; a thin part with
//! nothing to repair is said without the command.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{CombineOp, Command, Document, PullMode, SketchTarget};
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

fn doc_with(s: Solid) -> Document {
    let mut d = Document::new();
    d.apply(Command::AddSolids { solids: vec![s] }).unwrap();
    d
}

/// A circle of `radius` at (x, 0) on the plane of the top (z 60), cut `depth` down.
fn cut_circle(d: &mut Document, x: f64, radius: f64, depth: f64) -> rolidium_doc::Computed {
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 60.0), DVec3::Z);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New { plane, body: None },
            entity: Entity::Circle {
                center: DVec2::new(x, 0.0),
                radius,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -depth,
        mode: PullMode::Cut,
    })
    .unwrap()
}

fn volumes(d: &Document) -> Vec<f64> {
    d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect()
}

#[test]
fn a_sliver_is_said_and_the_repair_makes_the_cut_again_in_one_step() {
    let mut d = doc_with(column());
    let v0 = volumes(&d);
    let start = d.undo_depth();
    let c = cut_circle(&mut d, 0.0, 20.0, 40.0);
    let notice = c.notice.clone().unwrap_or_default();
    assert!(
        notice.contains("The operation left a part 0.0100 mm thin in 'Body 1'")
            && notice.contains("with the faces repaired first it leaves none"),
        "{notice}"
    );
    let fix = c.thin_fix.clone().expect("the repair is offered");
    assert!(matches!(fix, Command::ReplaceLast { .. }));
    // the cut was made: the sliver is there
    let after_cut = d.undo_depth();
    let want = PI * (400.0 - 64.0) * 20.0;
    assert!(volumes(&d)[0] - want > 1.0, "{:?}", volumes(&d));

    // the button: the faces repaired and the cut made again in place of the cut
    let r = d.apply(fix.clone()).unwrap();
    assert!(r.replace_last && r.thin_fix.is_none());
    assert!(r.notice.unwrap_or_default().contains("were repaired"));
    assert_eq!(d.undo_depth(), after_cut, "the cut and the repair are one step");
    let v = volumes(&d);
    assert!(
        v.len() == 1 && (v[0] - want).abs() < 1e-6 * want,
        "{v:?} vs {want}"
    );
    assert!(d.bodies()[0].solid.thin_parts(0.02).unwrap().is_empty());

    // one Undo brings back the column as it was, Redo the clean cut
    d.undo();
    assert_eq!(d.undo_depth(), start + 1, "only the sketch before the cut stays");
    assert_eq!(volumes(&d), v0);
    assert!(
        !d.bodies()[0].solid.near_faces(0.02).unwrap().is_empty(),
        "not repaired"
    );
    d.redo();
    let v = volumes(&d);
    assert!((v[0] - want).abs() < 1e-6 * want, "{v:?}");
}

#[test]
fn the_repair_is_refused_after_another_step() {
    let mut d = doc_with(column());
    let c = cut_circle(&mut d, 0.0, 20.0, 40.0);
    let fix = c.thin_fix.unwrap();
    d.apply(Command::AddBox {
        name: String::new(),
        min: DVec3::new(50.0, 0.0, 0.0),
        max: DVec3::new(60.0, 10.0, 10.0),
    })
    .unwrap();
    let depth = d.undo_depth();
    let v = volumes(&d);
    let e = d.apply(fix).unwrap_err().to_string();
    assert!(e.contains("no longer the last one"), "{e}");
    assert_eq!(d.undo_depth(), depth);
    assert_eq!(volumes(&d), v);
}

#[test]
fn a_clean_cut_says_nothing_and_a_thin_part_with_nothing_to_repair_has_no_button() {
    // a hole away from the walls of the column, a cut that takes the wall whole, and a cut of a plain cylinder by a circle of its radius
    let mut d = doc_with(column());
    let c = cut_circle(&mut d, 12.0, 3.0, 40.0);
    assert!(c.notice.is_none() && c.thin_fix.is_none(), "{:?}", c.notice);
    let mut d = doc_with(column());
    let c = cut_circle(&mut d, 0.0, 20.5, 40.0);
    assert!(c.thin_fix.is_none(), "{:?}", c.notice);
    assert!(!c.notice.unwrap_or_default().contains("thin"));
    let mut d = doc_with(Solid::cylinder(20.0, 60.0, DVec3::ZERO, DVec3::Z).unwrap());
    let c = cut_circle(&mut d, 0.0, 20.0, 40.0);
    assert!(!c.notice.unwrap_or_default().contains("thin") && c.thin_fix.is_none());

    // a pocket that stops 0.015 mm above the bottom of a block: said, but the block has no faces to repair
    let mut d = doc_with(Solid::cuboid(DVec3::new(-20.0, -20.0, 0.0), DVec3::new(20.0, 20.0, 60.0)).unwrap());
    let c = cut_circle(&mut d, 0.0, 10.0, 60.0 - 0.015);
    let notice = c.notice.unwrap_or_default();
    assert!(
        notice.contains("The operation left a part 0.0150 mm thin in 'Box'")
            && !notice.contains("repaired first"),
        "{notice}"
    );
    assert!(c.thin_fix.is_none());
}

#[test]
fn a_merge_cut_of_a_body_leaves_the_same_offer() {
    let mut d = doc_with(column());
    let tool = Solid::cylinder(20.0, 41.0, DVec3::new(0.0, 0.0, 20.0), DVec3::Z).unwrap();
    d.apply(Command::AddSolids { solids: vec![tool] }).unwrap();
    let (target, tool) = (d.bodies()[0].id, d.bodies()[1].id);
    let c = d
        .apply(Command::Combine {
            target,
            tools: vec![tool],
            op: CombineOp::Cut,
            keep_tools: false,
            source_colors: true,
            tolerance: 0.0,
        })
        .unwrap();
    assert!(c.thin_fix.is_some(), "{:?}", c.notice);
    let depth = d.undo_depth();
    d.apply(c.thin_fix.unwrap()).unwrap();
    assert_eq!(d.undo_depth(), depth);
    let want = PI * (400.0 - 64.0) * 20.0;
    let v = volumes(&d);
    assert!(v.len() == 1 && (v[0] - want).abs() < 1e-6 * want, "{v:?}");
}

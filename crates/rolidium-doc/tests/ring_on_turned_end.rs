// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A ring drawn on the end of a tube that was turned and moved, its circles on the edges of the end, pulled outwards (R3-5, found by the round of tests in the
//! window, scenario S6): the merge of the ring with the tube came out turned inside out at the faces that lie on each other, and the pull was refused; the same
//! ring on a tube that was not turned merged. A region that covers a flat face of the body exactly is now made as the pull of that face when the merge fails:
//! the volume of the ring is added, the cut of the same ring is as before, and a region that is not the whole face is not taken for it.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, Document, PullMode, SketchTarget};
use rolidium_kernel::{BooleanOp, Solid};
use std::f64::consts::PI;

/// A tube D 50 / 40, 60 long, turned 20 degrees about X and 30 degrees about Z through the origin and moved by (35, -20, 25) when `turned`; the centre and the
/// normal of its upper end.
fn tube(turned: bool) -> (Document, DVec3, DVec3) {
    let t = Solid::cylinder(25.0, 60.0, DVec3::ZERO, DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(20.0, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let mut d = Document::new();
    d.apply(Command::AddSolids { solids: vec![t] }).unwrap();
    let id = d.bodies()[0].id;
    let (mut c, mut n) = (DVec3::new(0.0, 0.0, 60.0), DVec3::Z);
    if turned {
        for (axis, deg) in [(DVec3::X, 20.0f64), (DVec3::Z, 30.0)] {
            d.apply(Command::Move {
                bodies: vec![id],
                translation: DVec3::ZERO,
                pivot: DVec3::ZERO,
                axis,
                angle: deg.to_radians(),
                copy: false,
            })
            .unwrap();
            let q = glam::DQuat::from_axis_angle(axis, deg.to_radians());
            c = q * c;
            n = q * n;
        }
        let by = DVec3::new(35.0, -20.0, 25.0);
        d.apply(Command::Move {
            bodies: vec![id],
            translation: by,
            pivot: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
            copy: false,
        })
        .unwrap();
        c += by;
    }
    (d, c, n)
}

/// A sketch on the end of the tube with the circles of the radii `r` round its centre; the region of the area `area`.
fn ring(d: &mut Document, c: DVec3, n: DVec3, r: &[f64], area: f64) -> (u64, usize) {
    let id = d.bodies()[0].id;
    let plane = PlaneDef::from_face(c, n);
    let centre: DVec2 = plane.to_2d(c);
    let mut sk = None;
    for radius in r {
        let target = match sk {
            None => SketchTarget::New {
                plane,
                body: Some(id),
            },
            Some(s) => SketchTarget::Existing(s),
        };
        let made = d
            .apply(Command::AddEntity {
                target,
                entity: Entity::Circle {
                    center: centre,
                    radius: *radius,
                },
            })
            .unwrap();
        sk = sk.or(made.created_sketch);
    }
    let sk = sk.unwrap();
    let regions = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
    let i = (0..regions.len())
        .find(|i| (regions[*i].area() - area).abs() < 1e-3 * area)
        .unwrap();
    (sk, i)
}

#[test]
fn a_ring_on_the_end_of_a_turned_tube_is_added_as_the_pull_of_the_end() {
    let end = PI * (25.0 * 25.0 - 20.0 * 20.0);
    for turned in [false, true] {
        for (mode, distance) in [
            (PullMode::Auto, 10.0),
            (PullMode::Add, 10.0),
            (PullMode::Add, -10.0),
        ] {
            let (mut d, c, n) = tube(turned);
            let before = d.bodies()[0].solid.volume().unwrap();
            let (sk, region) = ring(&mut d, c, n, &[25.0, 20.0], end);
            d.apply(Command::PullRegion {
                sketch: sk,
                region,
                distance,
                mode,
            })
            .unwrap_or_else(|e| panic!("turned {turned}, {mode:?} {distance}: {e}"));
            assert_eq!(d.bodies().len(), 1);
            let b = &d.bodies()[0].solid;
            assert!(b.is_valid());
            let added = b.volume().unwrap() - before;
            assert!(
                (added - end * 10.0).abs() < 1e-6 * before,
                "turned {turned}, {mode:?} {distance}: {added}"
            );
            // the outer circle of the ring is used up, as after every pull of a region; the inner one bounds the disc inside it and stays
            let left: Vec<usize> = d.sketches().iter().map(|s| s.sketch.regions().len()).collect();
            assert_eq!(left, [1], "turned {turned}");
        }
    }
    // the cut of the same ring on the turned tube removes it as before
    let (mut d, c, n) = tube(true);
    let before = d.bodies()[0].solid.volume().unwrap();
    let (sk, region) = ring(&mut d, c, n, &[25.0, 20.0], end);
    d.apply(Command::PullRegion {
        sketch: sk,
        region,
        distance: -10.0,
        mode: PullMode::Auto,
    })
    .unwrap();
    let removed = before - d.bodies()[0].solid.volume().unwrap();
    assert!((removed - end * 10.0).abs() < 1e-6 * before, "{removed}");
}

/// The regions that are not the whole end, on the turned tube (the state of R3-5): a ring with its inner circle on the bore merges as drawn; a ring or a disc
/// with its outer circle on the outer wall is still refused as turned inside out (the merge of a prism whose side lies on the outer wall of a turned body; in
/// the roadmap of rc.3), and the body stays as it was. On the tube that is not turned all three merge.
#[test]
fn regions_that_are_not_the_whole_end_of_a_turned_tube() {
    for turned in [false, true] {
        for (label, r, area, merges) in [
            (
                "ring D48/40",
                vec![24.0, 20.0],
                PI * (24.0f64 * 24.0 - 400.0),
                true,
            ),
            (
                "ring D50/42",
                vec![25.0, 21.0],
                PI * (625.0 - 21.0f64 * 21.0),
                !turned,
            ),
            ("disc D50", vec![25.0], PI * 625.0, !turned),
        ] {
            let (mut d, c, n) = tube(turned);
            let before = d.bodies()[0].solid.volume().unwrap();
            let (sk, region) = ring(&mut d, c, n, &r, area);
            let res = d.apply(Command::PullRegion {
                sketch: sk,
                region,
                distance: 10.0,
                mode: PullMode::Add,
            });
            let added = d.bodies()[0].solid.volume().unwrap() - before;
            if merges {
                res.unwrap_or_else(|e| panic!("turned {turned}, {label}: {e}"));
                assert!(
                    (added - area * 10.0).abs() < 1e-6 * before,
                    "turned {turned}, {label}: {added}"
                );
            } else {
                let e = res.err().unwrap_or_else(|| {
                    panic!("turned {turned}, {label}: merged now; the roadmap item of rc.3 can be closed")
                });
                assert!(e.to_string().contains("turned inside out"), "{e}");
                assert_eq!(added, 0.0);
            }
        }
    }
}

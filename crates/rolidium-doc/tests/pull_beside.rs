// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A region of a sketch that lies beside a body (D174): the tips of a star on the end of a pin (a full cylinder), trimmed against its outline. Pulled down along the pin
//! the tip is a rib that shares the round face with it: Add and Auto join it, a pull up to the bottom of the pin ends exactly there.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef, ShapeCopy};
use rolidium_doc::{Command, Document, PullItem, PullMode, SketchTarget};
use rolidium_kernel::Solid;

fn star(n: usize, ro: f64, ri: f64) -> ShapeCopy {
    let p = |k: usize| {
        let r = if k.is_multiple_of(2) { ro } else { ri };
        let a = std::f64::consts::PI * k as f64 / n as f64;
        DVec2::new(r * a.cos(), r * a.sin())
    };
    let pieces: Vec<Entity> = (0..2 * n)
        .map(|k| Entity::Line { a: p(k), b: p(k + 1) })
        .collect();
    let smooth = vec![false; pieces.len()];
    ShapeCopy { pieces, smooth }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b.abs().max(1e-9)
}

fn total(d: &Document) -> f64 {
    d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum()
}

fn setup(r: f64, h: f64, n: usize, ro: f64, ri: f64) -> (Document, u64, f64) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(r, h, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let body = d.bodies()[0].id;
    let v0 = d.bodies()[0].solid.volume().unwrap();
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, h), DVec3::Z);
    let sk = d
        .apply(Command::AddShapes {
            target: SketchTarget::New {
                plane,
                body: Some(body),
            },
            shapes: vec![star(n, ro, ri)],
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let cutters = vec![Entity::Circle {
        center: DVec2::ZERO,
        radius: r,
    }];
    for _ in 0..200 {
        let s = &d.sketch(sk).unwrap().sketch;
        let hit = s.entities().iter().find_map(|(eid, e)| {
            if s.is_boundary(*eid) {
                return None;
            }
            let Entity::Line { a, b } = *e else { return None };
            let (lo, hi) = if a.length() < b.length() { (a, b) } else { (b, a) };
            let m = lo + (hi - lo).normalize() * ((hi - lo).length() * 0.5).min(0.3);
            (m.length() < r - 1e-6).then_some((*eid, m))
        });
        let Some((entity, at)) = hit else { break };
        d.apply(Command::TrimEntity {
            sketch: sk,
            entity,
            at,
            cutters: cutters.clone(),
        })
        .unwrap();
    }
    (d, sk, v0)
}

/// The pin 34 x 100 and a star of 6 tips (diameters 50 and 28) on its top, trimmed against the outline of the top: six tips outside the pin.
fn pin_setup() -> (Document, u64, f64) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(17.0, 100.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let body = d.bodies()[0].id;
    let v0 = d.bodies()[0].solid.volume().unwrap();
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, 100.0), DVec3::Z);
    let sk = d
        .apply(Command::AddShapes {
            target: SketchTarget::New {
                plane,
                body: Some(body),
            },
            shapes: vec![star(6, 25.0, 14.0)],
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let cutters = vec![Entity::Circle {
        center: DVec2::ZERO,
        radius: 17.0,
    }];
    for _ in 0..200 {
        let s = &d.sketch(sk).unwrap().sketch;
        let hit = s.entities().iter().find_map(|(eid, e)| {
            if s.is_boundary(*eid) {
                return None;
            }
            let Entity::Line { a, b } = *e else { return None };
            let (lo, hi) = if a.length() < b.length() { (a, b) } else { (b, a) };
            let m = lo + (hi - lo).normalize() * ((hi - lo).length() * 0.5).min(0.3);
            (m.length() < 17.0 - 1e-6).then_some((*eid, m))
        });
        let Some((entity, at)) = hit else { break };
        d.apply(Command::TrimEntity {
            sketch: sk,
            entity,
            at,
            cutters: cutters.clone(),
        })
        .unwrap();
    }
    assert_eq!(d.sketch(sk).unwrap().sketch.regions().len(), 6, "six tips");
    (d, sk, v0)
}

fn tip_region(d: &Document, sk: u64) -> usize {
    let s = &d.sketch(sk).unwrap().sketch;
    s.regions()
        .iter()
        .position(|r| r.outer.contains(DVec2::new(21.0, 0.0)))
        .expect("a region at the tip")
}

fn tip_area(d: &Document, sk: u64) -> f64 {
    let s = &d.sketch(sk).unwrap().sketch;
    s.regions()[tip_region(d, sk)].area()
}

fn pull(d: &mut Document, sk: u64, distance: f64, mode: PullMode) -> Result<Option<String>, String> {
    let r = tip_region(d, sk);
    d.apply(Command::PullRegion {
        sketch: sk,
        region: r,
        distance,
        mode,
    })
    .map(|c| c.notice)
    .map_err(|e| e.to_string())
}

fn z_range(d: &Document, i: usize) -> (f64, f64) {
    let (lo, hi) = d.bodies()[i].solid.bounding_box().unwrap();
    ((lo.z * 1e6).round() / 1e6, (hi.z * 1e6).round() / 1e6)
}

#[test]
fn auto_and_add_pull_a_tip_down_along_the_pin_into_a_rib() {
    // the pull down by 100 mm is also what Up to the bottom edge, the bottom face or a vertex of the bottom gives
    for mode in [PullMode::Auto, PullMode::Add] {
        let (mut d, sk, v0) = pin_setup();
        let area = tip_area(&d, sk);
        let n = pull(&mut d, sk, -100.0, mode).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        assert!(n.is_none(), "{mode:?}: {n:?}");
        assert_eq!(d.bodies().len(), 1, "{mode:?}: the rib is one body with the pin");
        let want = v0 + area * 100.0;
        assert!(close(total(&d), want), "{mode:?}: {} against {want}", total(&d));
        assert_eq!(
            z_range(&d, 0),
            (0.0, 100.0),
            "{mode:?}: down to the bottom of the pin"
        );
        assert_eq!(
            d.sketch(sk).unwrap().sketch.regions().len(),
            5,
            "the tip is used up"
        );
        assert!(d.undo());
        assert!(close(total(&d), v0));
        assert_eq!(d.sketch(sk).unwrap().sketch.regions().len(), 6);
    }
}

#[test]
fn auto_down_by_part_of_the_height_is_a_shorter_rib() {
    let (mut d, sk, v0) = pin_setup();
    let area = tip_area(&d, sk);
    pull(&mut d, sk, -37.5, PullMode::Auto).unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), v0 + area * 37.5));
}

#[test]
fn auto_up_makes_a_body_of_its_own_and_says_to_pull_the_other_way() {
    let (mut d, sk, v0) = pin_setup();
    let area = tip_area(&d, sk);
    let n = pull(&mut d, sk, 20.0, PullMode::Auto)
        .unwrap()
        .unwrap_or_default();
    assert_eq!(d.bodies().len(), 2, "a body of its own above the top");
    assert!(close(total(&d), v0 + area * 20.0));
    assert!(n.contains("only along an edge"), "{n}");
    assert!(n.contains("Pulled the other way it shares a face"), "{n}");
}

#[test]
fn cut_of_a_tip_beside_the_pin_removes_nothing_and_keeps_the_region() {
    // on a small and on large pins: the volume of a large body is measured to about 1e-14 of it, which once counted as a cut and used the region up
    for (r, h, ro, ri) in [
        (17.0, 100.0, 25.0, 14.0),
        (50.0, 200.0, 70.0, 40.0),
        (100.0, 300.0, 140.0, 80.0),
        (12.5, 47.3, 19.1, 9.7),
    ] {
        for n in [5usize, 6, 7] {
            let (mut d, sk, v0) = setup(r, h, n, ro, ri);
            let regions = d.sketch(sk).unwrap().sketch.regions().len();
            let area = d.sketch(sk).unwrap().sketch.regions()[0].area();
            let e = d
                .apply(Command::PullRegion {
                    sketch: sk,
                    region: 0,
                    distance: -h,
                    mode: PullMode::Cut,
                })
                .map(|_| ())
                .unwrap_err()
                .to_string();
            assert!(e.contains("nothing to remove"), "r{r} n{n}: {e}");
            assert_eq!(
                d.sketch(sk).unwrap().sketch.regions().len(),
                regions,
                "r{r} n{n}: the region stays"
            );
            assert!(close(total(&d), v0));
            // Auto adds the rib instead
            d.apply(Command::PullRegion {
                sketch: sk,
                region: 0,
                distance: -h,
                mode: PullMode::Auto,
            })
            .unwrap();
            assert_eq!(d.bodies().len(), 1, "r{r} n{n}");
            assert!(
                close(total(&d), v0 + area * h),
                "r{r} n{n}: {} against {}",
                total(&d),
                v0 + area * h
            );
        }
    }
}

#[test]
fn auto_still_cuts_a_pocket_and_a_region_partly_over_the_pin() {
    // a tip of an untrimmed star reaches into the pin: Auto down cuts what lies over the pin
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(17.0, 100.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let body = d.bodies()[0].id;
    let v0 = total(&d);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 100.0), DVec3::Z),
                body: Some(body),
            },
            entity: Entity::Circle {
                center: DVec2::new(17.0, 0.0),
                radius: 4.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -10.0,
        mode: PullMode::Auto,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert!(
        total(&d) < v0 - 100.0,
        "a notch is cut: {} against {v0}",
        total(&d)
    );
}

/// A pin 34 x 100 and a sketch on the plane z = `z` (on no body) with a circle of 60 mm round the axis of the pin.
fn pin_and_disc(z: f64) -> (Document, u64, f64) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(17.0, 100.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let v0 = total(&d);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: 30.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    (d, sk, v0)
}

#[test]
fn a_cut_through_the_middle_divides_the_pin_into_two_bodies() {
    // the plane at 40 mm, a slice of 10 mm up: 40 mm stay below, 50 mm above; the larger part keeps the pin
    let (mut d, sk, v0) = pin_and_disc(40.0);
    let id = d.bodies()[0].id;
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance: 10.0,
            mode: PullMode::Cut,
        })
        .unwrap();
    assert_eq!(d.bodies().len(), 2, "two bodies");
    let slice = std::f64::consts::PI * 17.0 * 17.0 * 10.0;
    assert!(
        close(total(&d), v0 - slice),
        "{} against {}",
        total(&d),
        v0 - slice
    );
    let pin = d
        .bodies()
        .iter()
        .find(|b| b.id == id)
        .expect("the pin is still there");
    assert_eq!(pin.name, d.bodies()[0].name);
    let (lo, hi) = pin.solid.bounding_box().unwrap();
    assert!(
        (lo.z - 50.0).abs() < 1e-6 && (hi.z - 100.0).abs() < 1e-6,
        "the larger part keeps the pin: {lo} {hi}"
    );
    let other = d.bodies().iter().find(|b| b.id != id).unwrap();
    let (lo, hi) = other.solid.bounding_box().unwrap();
    assert!(lo.z.abs() < 1e-6 && (hi.z - 40.0).abs() < 1e-6, "{lo} {hi}");
    assert_eq!(c.split.len(), 1);
    assert_eq!(c.split[0].0, id);
    assert_eq!(c.split[0].1, vec![other.id]);
    // one Undo
    assert!(d.undo());
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), v0));
    assert_eq!(d.bodies()[0].id, id);
}

#[test]
fn a_cut_from_the_middle_in_auto_and_with_several_regions_divides_too() {
    // Auto pulled down from a plane inside the pin cuts too, and several regions at once
    let (mut d, sk, v0) = pin_and_disc(55.0);
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -10.0,
        mode: PullMode::Auto,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 2);
    let slice = std::f64::consts::PI * 17.0 * 17.0 * 10.0;
    assert!(close(total(&d), v0 - slice));
    let (mut d, sk, v0) = pin_and_disc(45.0);
    let c = d
        .apply(Command::PullMany {
            items: vec![PullItem::Region {
                sketch: sk,
                region: 0,
            }],
            distance: 10.0,
            mode: PullMode::Cut,
        })
        .unwrap();
    assert_eq!(d.bodies().len(), 2);
    assert!(close(total(&d), v0 - slice));
    assert_eq!(c.split.len(), 1);
}

#[test]
fn the_colour_of_the_preview_says_what_the_pull_does() {
    // a tip beside the pin pulled down adds in Auto and Add, cuts in Cut
    let (d, sk, _) = pin_setup();
    let r = tip_region(&d, sk);
    assert!(d.region_pull_adds(sk, r, -50.0, PullMode::Auto));
    assert!(d.region_pull_adds(sk, r, -50.0, PullMode::Add));
    assert!(d.region_pull_adds(sk, r, 20.0, PullMode::Auto));
    assert!(!d.region_pull_adds(sk, r, -50.0, PullMode::Cut));
    // a disc on a plane through the pin: up adds (a body of its own or joined), down cuts the pin
    let (d, sk, _) = pin_and_disc(40.0);
    assert!(d.region_pull_adds(sk, 0, 10.0, PullMode::Auto));
    assert!(!d.region_pull_adds(sk, 0, -10.0, PullMode::Auto));
    // a circle inside the top of the pin pulled in cuts a pocket
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cylinder(17.0, 100.0, DVec3::ZERO, DVec3::Z).unwrap()],
    })
    .unwrap();
    let body = d.bodies()[0].id;
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 100.0), DVec3::Z),
                body: Some(body),
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: 5.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    assert!(!d.region_pull_adds(sk, 0, -10.0, PullMode::Auto));
    assert!(d.region_pull_adds(sk, 0, 10.0, PullMode::Auto));
}

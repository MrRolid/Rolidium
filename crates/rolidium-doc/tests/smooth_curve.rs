// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A smooth curve of a sketch (D160). The sketch holds it as arcs that continue each other, as before (D104); the arcs are marked as the pieces of one curve, and a body made from
//! the region takes a run of them as ONE curve through their ends and middles: the wall is one face. Arcs that are not marked (every document made before) give the faces they gave.

use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, Document, PullMode, SketchTarget};

/// Eight arcs of 45 degrees that make a circle of the radius 20, and four that with two lines make a slot.
fn ring() -> Vec<Entity> {
    (0..8)
        .map(|k| Entity::Arc {
            center: DVec2::ZERO,
            radius: 20.0,
            start: k as f64 * std::f64::consts::FRAC_PI_4,
            sweep: std::f64::consts::FRAC_PI_4,
        })
        .collect()
}

fn pulled(d: &mut Document, smooth: bool, entities: Vec<Entity>) -> (usize, f64) {
    let target = SketchTarget::New {
        plane: PlaneDef::base(),
        body: None,
    };
    let c = if smooth {
        d.apply(Command::AddSmooth { target, entities })
    } else {
        d.apply(Command::AddEntities { target, entities })
    }
    .unwrap();
    let sketch = c.created_sketch.unwrap();
    d.apply(Command::PullRegion {
        sketch,
        region: 0,
        distance: 10.0,
        mode: PullMode::Auto,
    })
    .unwrap();
    let b = d.bodies().last().unwrap();
    (b.solid.face_count(), b.solid.volume().unwrap())
}

#[test]
fn a_closed_smooth_curve_gives_one_wall_and_plain_arcs_give_what_they_gave() {
    let exact = std::f64::consts::PI * 400.0 * 10.0;
    let mut d = Document::new();
    let (faces, volume) = pulled(&mut d, false, ring());
    assert_eq!(
        faces, 10,
        "eight arcs that are not marked: eight walls, as before"
    );
    assert!((volume - exact).abs() < 1e-6, "{volume}");
    let mut d = Document::new();
    let (faces, volume) = pulled(&mut d, true, ring());
    assert_eq!(faces, 3, "one smooth curve: one wall and two ends");
    // the curve goes through the ends and the middles of the arcs: it is the circle to a hair
    assert!((volume - exact).abs() < exact * 2e-5, "{volume} against {exact}");
}

#[test]
fn a_run_of_smooth_arcs_between_lines_is_one_wall() {
    // a half circle of four arcs closed by a line
    let mut es: Vec<Entity> = (0..4)
        .map(|k| Entity::Arc {
            center: DVec2::ZERO,
            radius: 20.0,
            start: k as f64 * std::f64::consts::FRAC_PI_4,
            sweep: std::f64::consts::FRAC_PI_4,
        })
        .collect();
    es.push(Entity::Line {
        a: DVec2::new(-20.0, 0.0),
        b: DVec2::new(20.0, 0.0),
    });
    let exact = std::f64::consts::PI * 400.0 * 10.0 / 2.0;
    let mut d = Document::new();
    let (faces, volume) = pulled(&mut d, true, es.clone());
    assert_eq!(faces, 4, "the round wall, the flat wall and two ends");
    assert!((volume - exact).abs() < exact * 2e-5, "{volume} against {exact}");
    let mut d = Document::new();
    let (faces, _) = pulled(&mut d, false, es);
    assert_eq!(faces, 7);
}

#[test]
fn the_mark_is_kept_in_the_file_and_a_file_without_it_is_as_before() {
    for smooth in [true, false] {
        let mut d = Document::new();
        let target = SketchTarget::New {
            plane: PlaneDef::base(),
            body: None,
        };
        let mut entities = vec![Entity::Circle {
            center: DVec2::new(100.0, 0.0),
            radius: 3.0,
        }];
        entities.extend(ring());
        let c = if smooth {
            d.apply(Command::AddSmooth { target, entities })
        } else {
            d.apply(Command::AddEntities { target, entities })
        }
        .unwrap();
        let sketch = c.created_sketch.unwrap();
        let bytes = rolidium_doc::file::save_to_bytes(&d, None, "test").unwrap();
        let mut back = Document::from_loaded(rolidium_doc::file::load_from_bytes(&bytes).unwrap());
        let sk = &back.sketch(sketch).unwrap().sketch;
        // the circle is no piece of a curve; the eight arcs are, when they were drawn as one
        assert_eq!(
            sk.smooth_places(),
            if smooth {
                (1..9).collect::<Vec<_>>()
            } else {
                vec![]
            }
        );
        let region = sk.regions().iter().position(|r| r.area() > 1000.0).unwrap();
        back.apply(Command::PullRegion {
            sketch,
            region,
            distance: 10.0,
            mode: PullMode::Auto,
        })
        .unwrap();
        assert_eq!(back.bodies()[0].solid.face_count(), if smooth { 3 } else { 10 });
    }
}

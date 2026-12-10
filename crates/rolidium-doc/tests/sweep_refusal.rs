// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A sweep whose path lies in the plane of the profile (a chord of the profile itself, for one) is refused before anything is calculated, with a message that says why;
//! a path that leaves the plane is not.
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::*;
use rolidium_kernel::DVec3;

fn xy() -> PlaneDef {
    PlaneDef {
        origin: DVec3::ZERO,
        normal: DVec3::Z,
        x_dir: DVec3::X,
    }
}

/// An arc closed by its chord in the plane XY; the profile is the region between them.
fn arc_and_chord() -> (Document, SketchId, Vec<u32>) {
    let mut d = Document::new();
    let arc = Entity::arc_through(
        DVec2::new(0.0, 0.0),
        DVec2::new(20.0, 10.0),
        DVec2::new(40.0, 0.0),
    )
    .unwrap();
    let c = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: xy(),
                body: None,
            },
            entity: arc,
        })
        .unwrap();
    let sk = c.created_sketch.unwrap();
    d.apply(Command::AddEntity {
        target: SketchTarget::Existing(sk),
        entity: Entity::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(40.0, 0.0),
        },
    })
    .unwrap();
    let ids = d
        .sketch(sk)
        .unwrap()
        .sketch
        .entities()
        .iter()
        .map(|e| e.0)
        .collect();
    (d, sk, ids)
}

#[test]
fn a_path_in_the_plane_of_the_profile_is_refused_with_a_reason() {
    let (mut d, sk, ids) = arc_and_chord();
    assert_eq!(d.sketch(sk).unwrap().sketch.regions().len(), 1);
    let profile = LoftRef::Region {
        sketch: sk,
        region: 0,
    };
    // the chord is a part of the outline of the profile and lies in its plane
    let chord = SweepPath::Sketch {
        sketch: sk,
        entities: vec![ids[1]],
    };
    let e = d
        .sweep_path_problem(&profile, &chord)
        .expect("the chord is refused");
    assert!(matches!(e, DocError::PathInProfilePlane), "{e:?}");
    assert!(e.to_string().contains("plane of the profile"), "{e}");
    // the same through the link: nothing is made
    let before = d.bodies().len();
    let kind = d.sweep_link(&profile, &chord, false, SweepMode::Auto);
    assert!(matches!(kind, Err(DocError::PathInProfilePlane)), "{kind:?}");
    assert_eq!(d.bodies().len(), before);
    // the whole outline (arc and chord) as a path is in the plane as well
    let both = SweepPath::Sketch {
        sketch: sk,
        entities: ids.clone(),
    };
    assert!(d.sweep_path_problem(&profile, &both).is_some());
    // a path that leaves the plane is fine
    let up = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef {
                    origin: DVec3::ZERO,
                    normal: DVec3::Y,
                    x_dir: DVec3::X,
                },
                body: None,
            },
            entity: Entity::Line {
                a: DVec2::new(20.0, 0.0),
                b: DVec2::new(20.0, 30.0),
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let eid = d.sketch(up).unwrap().sketch.entities()[0].0;
    let leave = SweepPath::Sketch {
        sketch: up,
        entities: vec![eid],
    };
    assert!(d.sweep_path_problem(&profile, &leave).is_none());
}

/// Trim in a document, the steps of a user: a rectangle with its top right corner at the centre of a circle and a line across; the part of the top side inside the circle goes,
/// then the inner arc of the circle (between the end of the top side and the crossing of the right side): the circle becomes one arc of 270 degrees, not nothing.
#[test]
fn trim_divides_a_circle_at_the_end_of_a_side_and_at_the_crossing_of_another() {
    let mut d = Document::new();
    let c = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: xy(),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::new(40.0, 30.0),
                radius: 10.0,
            },
        })
        .unwrap();
    let sk = c.created_sketch.unwrap();
    for e in [
        Entity::Rect {
            a: DVec2::new(10.0, 10.0),
            b: DVec2::new(40.0, 30.0),
        },
        Entity::Line {
            a: DVec2::new(5.0, 20.0),
            b: DVec2::new(45.0, 20.0),
        },
    ] {
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: e,
        })
        .unwrap();
    }
    let ids = |d: &Document| -> Vec<(u32, Entity)> {
        d.sketch(sk)
            .unwrap()
            .sketch
            .entities()
            .iter()
            .map(|(i, e)| (*i, *e))
            .collect()
    };
    let rect = ids(&d)
        .into_iter()
        .find(|(_, e)| matches!(e, Entity::Rect { .. }))
        .unwrap()
        .0;
    d.apply(Command::TrimEntity {
        sketch: sk,
        entity: rect,
        at: DVec2::new(35.0, 30.0),
        cutters: Vec::new(),
    })
    .unwrap();
    let circle = ids(&d)
        .into_iter()
        .find(|(_, e)| matches!(e, Entity::Circle { .. }))
        .unwrap()
        .0;
    let before = ids(&d).len();
    // the arc of the circle inside the rectangle, between the end of the top side (30, 30) and the crossing of the line y = 20 (the side x = 40 crosses at (40, 20) as well)
    d.apply(Command::TrimEntity {
        sketch: sk,
        entity: circle,
        at: DVec2::new(
            40.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2,
            30.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2,
        ),
        cutters: Vec::new(),
    })
    .unwrap();
    let now = ids(&d);
    assert!(
        !now.iter().any(|(_, e)| matches!(e, Entity::Circle { .. })),
        "the circle was divided"
    );
    let arcs: Vec<f64> = now
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Arc { sweep, .. } => Some(sweep.abs()),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1, "{now:?}");
    assert!(
        arcs[0] < std::f64::consts::TAU - 0.1,
        "only the clicked piece went: {arcs:?} (before {before} shapes)"
    );
}

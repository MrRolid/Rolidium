// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! One sketch per plane (D171): sketches lying in one plane are joined into one (each shape as it was, at the same place in space, in one step of Undo); a trim
//! cuts against curves given from outside (the outline of a body) and keeps the ones that cut as pieces of the outline, which the file keeps.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{trim, DVec2, Entity, PlaneDef, ShapeCopy};
use rolidium_doc::{file, Command, Document, SketchTarget};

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

fn add(d: &mut Document, target: SketchTarget, shapes: Vec<ShapeCopy>) -> Option<u64> {
    d.apply(Command::AddShapes { target, shapes })
        .unwrap()
        .created_sketch
}

/// Every point of every piece of the sketches, in space, rounded.
fn points(d: &Document) -> Vec<[i64; 3]> {
    let mut v: Vec<[i64; 3]> = d
        .sketches()
        .iter()
        .flat_map(|s| {
            s.sketch
                .entities()
                .iter()
                .flat_map(|(_, e)| e.end_points())
                .map(|q| s.plane.to_3d(q))
                .map(|p| {
                    [
                        (p.x * 1e6).round() as i64,
                        (p.y * 1e6).round() as i64,
                        (p.z * 1e6).round() as i64,
                    ]
                })
                .collect::<Vec<_>>()
        })
        .collect();
    v.sort();
    v
}

#[test]
fn sketches_of_one_plane_are_joined_in_one_step() {
    let mut d = Document::new();
    let top = PlaneDef {
        origin: DVec3::new(0.0, 0.0, 46.0),
        normal: DVec3::Z,
        x_dir: DVec3::X,
    };
    // the same plane seen from below, its frame turned
    let below = PlaneDef {
        origin: DVec3::new(0.0, 0.0, 46.0),
        normal: -DVec3::Z,
        x_dir: DVec3::new(0.6, 0.8, 0.0),
    };
    let a = add(
        &mut d,
        SketchTarget::New {
            plane: top,
            body: None,
        },
        vec![star(5, 20.0, 8.0)],
    )
    .unwrap();
    let ring = ShapeCopy {
        pieces: vec![
            Entity::Arc {
                center: DVec2::new(30.0, 0.0),
                radius: 6.0,
                start: 0.0,
                sweep: 3.0,
            },
            Entity::Arc {
                center: DVec2::new(30.0, 0.0),
                radius: 6.0,
                start: 3.0,
                sweep: std::f64::consts::TAU - 3.0,
            },
        ],
        smooth: vec![true, true],
    };
    let b = add(
        &mut d,
        SketchTarget::New {
            plane: below,
            body: None,
        },
        vec![ring, star(3, 5.0, 2.0)],
    )
    .unwrap();
    let before = points(&d);
    let depth = d.undo_depth();
    d.apply(Command::JoinSketches {
        into: a,
        from: vec![b],
    })
    .unwrap();
    assert_eq!(d.undo_depth(), depth + 1, "one step of Undo");
    assert_eq!(d.sketches().len(), 1);
    assert_eq!(points(&d), before, "the shapes stay where they were in space");
    let s = &d.sketch(a).unwrap().sketch;
    // three shapes: the star, the smooth ring and the small star; the ring keeps its smooth pieces
    let mut shapes = 0;
    let mut seen = Vec::new();
    for (id, _) in s.entities() {
        if !seen.contains(id) {
            seen.extend(s.shape_of(*id));
            shapes += 1;
        }
    }
    assert_eq!(shapes, 3);
    assert_eq!(s.entities().iter().filter(|(i, _)| s.is_smooth(*i)).count(), 2);
    assert!(d.undo());
    assert_eq!(d.sketches().len(), 2);
    assert_eq!(points(&d), before);

    // a sketch of another plane is refused
    let other = PlaneDef {
        origin: DVec3::new(0.0, 0.0, 10.0),
        normal: DVec3::Z,
        x_dir: DVec3::X,
    };
    let c = add(
        &mut d,
        SketchTarget::New {
            plane: other,
            body: None,
        },
        vec![star(4, 3.0, 1.0)],
    )
    .unwrap();
    assert!(d
        .apply(Command::JoinSketches {
            into: a,
            from: vec![c]
        })
        .is_err());
}

#[test]
fn a_trim_against_an_outline_keeps_it_and_the_file_too() {
    let mut d = Document::new();
    let plane = PlaneDef::base();
    let id = add(
        &mut d,
        SketchTarget::New { plane, body: None },
        vec![star(6, 20.0, 6.0)],
    )
    .unwrap();
    // the outer outline of a tube of radius 12 at the origin
    let outline = Entity::Circle {
        center: DVec2::ZERO,
        radius: 12.0,
    };
    // the pieces of each tip inside the circle go: two per tip
    for _ in 0..12 {
        let s = &d.sketch(id).unwrap().sketch;
        let hit = s.entities().iter().find_map(|(eid, e)| {
            let Entity::Line { a, b } = *e else { return None };
            // a line from the inner corner (radius 6) to a tip (radius 20): a point at radius 9 lies on it inside the circle
            let (lo, hi) = if a.length() < b.length() { (a, b) } else { (b, a) };
            (lo.length() < 7.0 && hi.length() > 19.0).then(|| (*eid, lo + (hi - lo).normalize() * 3.0))
        });
        let Some((eid, at)) = hit else { break };
        assert!(trim::trim_at_with(s, eid, at, &[outline]).is_some());
        d.apply(Command::TrimEntity {
            sketch: id,
            entity: eid,
            at,
            cutters: vec![outline],
        })
        .unwrap();
    }
    let s = &d.sketch(id).unwrap().sketch;
    let regions = s.regions();
    assert_eq!(regions.len(), 6, "one region per tip: {}", regions.len());
    let n_boundary = s.entities().iter().filter(|(i, _)| s.is_boundary(*i)).count();
    assert_eq!(n_boundary, 1, "the outline is kept once");
    // saved and read again: the same regions, the outline still a piece of the outline
    let bytes = file::save_to_bytes(&d, None, "t").unwrap();
    let e = Document::from_loaded(file::load_from_bytes(&bytes).unwrap());
    let s2 = &e.sketches()[0].sketch;
    assert_eq!(s2.regions().len(), 6);
    assert_eq!(
        s2.entities().iter().filter(|(i, _)| s2.is_boundary(*i)).count(),
        1
    );
}

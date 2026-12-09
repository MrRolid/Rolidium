// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A shape of several pieces is one shape of the sketch (D168): an ellipse, a wing profile, a spline or an offset outline is selected, moved, copied, deleted
//! and counted as a whole; a file of a version before is read with the same geometry and its smooth curves become whole shapes; moving and turning shapes
//! finds the regions again and leaves the bodies already made from the sketch as they are.

use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef, ShapeCopy, Sketch};
use rolidium_doc::{Command, Document, PullMode, SketchTarget};
use std::f64::consts::{FRAC_PI_4, PI};

/// A circle of radius `r` round `c` as eight arcs (as the tools of shapes draw a smooth curve).
fn ring(c: DVec2, r: f64) -> Vec<Entity> {
    (0..8)
        .map(|k| Entity::Arc {
            center: c,
            radius: r,
            start: k as f64 * FRAC_PI_4,
            sweep: FRAC_PI_4,
        })
        .collect()
}

fn new_sketch(d: &mut Document, plane: PlaneDef) -> u64 {
    let c = d
        .apply(Command::AddEntity {
            target: SketchTarget::New { plane, body: None },
            entity: Entity::Rect {
                a: DVec2::new(0.0, 0.0),
                b: DVec2::new(100.0, 60.0),
            },
        })
        .unwrap();
    c.created_sketch.unwrap()
}

fn sk(d: &Document, id: u64) -> &Sketch {
    &d.sketch(id).unwrap().sketch
}

fn areas(s: &Sketch) -> Vec<f64> {
    let mut a: Vec<f64> = s
        .regions()
        .iter()
        .map(|r| (r.area() * 1e6).round() / 1e6)
        .collect();
    a.sort_by(f64::total_cmp);
    a
}

#[test]
fn a_smooth_curve_is_one_shape_that_is_deleted_as_a_whole() {
    let mut d = Document::new();
    let id = new_sketch(&mut d, PlaneDef::base());
    let c = d
        .apply(Command::AddSmooth {
            target: SketchTarget::Existing(id),
            entities: ring(DVec2::new(50.0, 30.0), 10.0),
        })
        .unwrap();
    assert_eq!(c.created_entities.len(), 8);
    assert_eq!(sk(&d, id).entities().len(), 9, "nine pieces inside");
    assert_eq!(sk(&d, id).shape_count(), 2, "a rectangle and ONE ring");
    assert_eq!(sk(&d, id).shape_of(c.created_entities[3]), c.created_entities);
    // a piece deleted: the whole ring goes, in one step
    d.apply(Command::DeleteEntity {
        sketch: id,
        entity: c.created_entities[5],
    })
    .unwrap();
    assert_eq!(sk(&d, id).entities().len(), 1);
    assert_eq!(sk(&d, id).shape_count(), 1);
    d.undo();
    assert_eq!(sk(&d, id).shape_count(), 2);
    assert_eq!(sk(&d, id).entities().len(), 9);
}

#[test]
fn moving_and_turning_shapes_finds_the_regions_again_and_leaves_the_bodies() {
    let mut d = Document::new();
    let id = new_sketch(&mut d, PlaneDef::base());
    let ring_ids = d
        .apply(Command::AddSmooth {
            target: SketchTarget::Existing(id),
            entities: ring(DVec2::new(50.0, 30.0), 10.0),
        })
        .unwrap()
        .created_entities;
    // a body pulled from the ring first
    d.apply(Command::PullRegion {
        sketch: id,
        region: areas(sk(&d, id)).len() - 1,
        distance: 5.0,
        mode: PullMode::New,
    })
    .unwrap();
    let bodies: Vec<(u64, f64)> = d
        .bodies()
        .iter()
        .map(|b| (b.id, b.solid.volume().unwrap()))
        .collect();
    assert!(!bodies.is_empty());
    let before = areas(sk(&d, id));
    let disc = PI * 100.0;
    assert!(before.iter().any(|a| (a - disc).abs() < 1e-6), "{before:?}");
    // the ring moved by (30, -5): every piece moves, the regions are found again (the disc is still inside the rectangle)
    let c = d
        .apply(Command::TransformEntities {
            sketch: id,
            entities: vec![ring_ids[2]],
            delta: DVec2::new(30.0, -5.0),
            angle: 0.0,
            pivot: DVec2::ZERO,
        })
        .unwrap();
    assert_eq!(
        c.created_entities, ring_ids,
        "the whole ring moved and keeps its pieces"
    );
    for (id_, e) in sk(&d, id).entities() {
        if let Entity::Arc { center, .. } = e {
            assert!(ring_ids.contains(id_));
            assert!(center.distance(DVec2::new(80.0, 25.0)) < 1e-12, "{center}");
        }
    }
    assert_eq!(areas(sk(&d, id)), before, "the same regions, in another place");
    // the bodies stay as they were made
    let now: Vec<(u64, f64)> = d
        .bodies()
        .iter()
        .map(|b| (b.id, b.solid.volume().unwrap()))
        .collect();
    assert_eq!(now, bodies);
    // one Undo takes the move back
    d.undo();
    match sk(&d, id).entity(ring_ids[0]) {
        Some(Entity::Arc { center, .. }) => assert!(center.distance(DVec2::new(50.0, 30.0)) < 1e-12),
        e => panic!("{e:?}"),
    }
    // a rectangle turned by 30 degrees about its corner: four sides, one shape, the same area
    let rect = sk(&d, id).entities()[0].0;
    let c = d
        .apply(Command::TransformEntities {
            sketch: id,
            entities: vec![rect],
            delta: DVec2::new(200.0, 0.0),
            angle: PI / 6.0,
            pivot: DVec2::ZERO,
        })
        .unwrap();
    assert_eq!(c.created_entities.len(), 4);
    let s = sk(&d, id);
    assert_eq!(s.shape_count(), 2, "the four sides are one shape");
    assert!(s
        .entities()
        .iter()
        .all(|(_, e)| !matches!(e, Entity::Rect { .. })));
    let a = areas(s);
    assert!(a.iter().any(|x| (x - 6000.0).abs() < 1e-6), "{a:?}");
    assert!(a.iter().any(|x| (x - disc).abs() < 1e-6), "{a:?}");
    // a turn by 90 degrees keeps a rectangle a rectangle
    d.undo();
    d.apply(Command::TransformEntities {
        sketch: id,
        entities: vec![rect],
        delta: DVec2::ZERO,
        angle: PI / 2.0,
        pivot: DVec2::new(50.0, 30.0),
    })
    .unwrap();
    match sk(&d, id).entity(rect) {
        Some(Entity::Rect { a, b }) => {
            let (lo, hi) = (a.min(*b), a.max(*b));
            assert!(
                lo.distance(DVec2::new(20.0, -20.0)) < 1e-9 && hi.distance(DVec2::new(80.0, 80.0)) < 1e-9,
                "{a} {b}"
            );
        }
        e => panic!("{e:?}"),
    }
}

#[test]
fn copies_keep_their_shapes_and_go_on_any_plane() {
    let mut d = Document::new();
    let id = new_sketch(&mut d, PlaneDef::base());
    let ring_ids = d
        .apply(Command::AddSmooth {
            target: SketchTarget::Existing(id),
            entities: ring(DVec2::new(50.0, 30.0), 10.0),
        })
        .unwrap()
        .created_entities;
    let copies = sk(&d, id).copy_shapes(&[ring_ids[0]]);
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].pieces.len(), 8);
    // a duplicate in the same sketch: a new shape, selected (its pieces are given back)
    let c = d
        .apply(Command::AddShapes {
            target: SketchTarget::Existing(id),
            shapes: copies.clone(),
        })
        .unwrap();
    assert_eq!(c.created_entities.len(), 8);
    assert_eq!(sk(&d, id).shape_count(), 3);
    assert!(
        c.created_entities.iter().all(|e| sk(&d, id).is_smooth(*e)),
        "the copy is a smooth curve too"
    );
    d.undo();
    assert_eq!(sk(&d, id).shape_count(), 2, "one Undo takes the paste back");
    // the whole sketch onto another plane: a new sketch with the same shapes
    let all: Vec<_> = sk(&d, id).entities().iter().map(|(i, _)| *i).collect();
    let whole: Vec<ShapeCopy> = sk(&d, id).copy_shapes(&all);
    assert_eq!(whole.len(), 2);
    let side = PlaneDef {
        origin: rolidium_kernel::DVec3::new(0.0, 0.0, 40.0),
        normal: rolidium_kernel::DVec3::X,
        x_dir: rolidium_kernel::DVec3::Y,
    };
    let c = d
        .apply(Command::AddShapes {
            target: SketchTarget::New {
                plane: side,
                body: None,
            },
            shapes: whole,
        })
        .unwrap();
    let other = c.created_sketch.unwrap();
    assert_ne!(other, id);
    assert_eq!(sk(&d, other).shape_count(), 2);
    assert_eq!(areas(sk(&d, other)), areas(sk(&d, id)));
    assert_eq!(d.sketch(other).unwrap().plane.normal, rolidium_kernel::DVec3::X);
}

#[test]
fn a_trimmed_piece_leaves_the_rest_one_shape() {
    let mut s = Sketch::new();
    let ids: Vec<_> = ring(DVec2::ZERO, 10.0)
        .into_iter()
        .map(|e| s.add_smooth(e).unwrap())
        .collect();
    s.group(&ids);
    let line = s
        .add(Entity::Line {
            a: DVec2::new(-20.0, 0.0),
            b: DVec2::new(20.0, 0.0),
        })
        .unwrap();
    assert_eq!(s.shape_count(), 2);
    // a piece replaced by two (a trim keeps the rest): still one shape with the new pieces
    let half = |st: f64| Entity::Arc {
        center: DVec2::ZERO,
        radius: 10.0,
        start: st,
        sweep: FRAC_PI_4 / 2.0,
    };
    let new = s
        .replace_with(ids[1], vec![half(FRAC_PI_4), half(FRAC_PI_4 * 1.5)])
        .unwrap();
    assert_eq!(s.shape_count(), 2);
    assert_eq!(s.shape_of(new[0]).len(), 9);
    assert_eq!(s.shape_of(line), vec![line]);
    // a group of two that loses a piece is no group
    let mut t = Sketch::new();
    let a = t.add(ring(DVec2::ZERO, 5.0)[0]).unwrap();
    let b = t.add(ring(DVec2::ZERO, 5.0)[1]).unwrap();
    t.group(&[a, b]);
    assert_eq!(t.shape_count(), 1);
    t.remove(&[a]);
    assert_eq!(t.shape_count(), 1);
    assert!(!t.is_grouped(b));
}

#[test]
fn a_file_without_groups_opens_with_the_same_geometry_and_its_curves_as_whole_shapes() {
    let mut d = Document::new();
    let id = new_sketch(&mut d, PlaneDef::base());
    d.apply(Command::AddSmooth {
        target: SketchTarget::Existing(id),
        entities: ring(DVec2::new(30.0, 30.0), 10.0),
    })
    .unwrap();
    // an open smooth curve right after a closed one, and plain arcs (not smooth): the arcs stay single shapes
    d.apply(Command::AddSmooth {
        target: SketchTarget::Existing(id),
        entities: ring(DVec2::new(70.0, 30.0), 8.0)[..3].to_vec(),
    })
    .unwrap();
    d.apply(Command::AddEntities {
        target: SketchTarget::Existing(id),
        entities: ring(DVec2::new(150.0, 30.0), 5.0),
    })
    .unwrap();
    assert_eq!(sk(&d, id).shape_count(), 1 + 1 + 1 + 8);
    let bytes = rolidium_doc::file::save_to_bytes(&d, None, "test").unwrap();
    // the same file as a version before the groups wrote it: no "groups"
    let old = strip_groups(&bytes);
    let a = Document::from_loaded(rolidium_doc::file::load_from_bytes(&old).unwrap());
    let b = Document::from_loaded(rolidium_doc::file::load_from_bytes(&bytes).unwrap());
    let (sa, sb) = (&a.sketches()[0].sketch, &b.sketches()[0].sketch);
    assert_eq!(
        sa.entities().iter().map(|(_, e)| *e).collect::<Vec<_>>(),
        sk(&d, id).entities().iter().map(|(_, e)| *e).collect::<Vec<_>>()
    );
    assert_eq!(sa.smooth_places(), sk(&d, id).smooth_places());
    assert_eq!(areas(sa), areas(sk(&d, id)));
    assert_eq!(
        sa.shape_count(),
        11,
        "the closed ring and the open curve are whole shapes, the plain arcs single ones"
    );
    assert_eq!(sb.shape_count(), 11);
    assert_eq!(sa.group_places(), sb.group_places());
}

/// The file with the key "groups" taken out of every sketch.
fn strip_groups(bytes: &[u8]) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut zout = zip::ZipWriter::new(&mut out);
        for i in 0..zin.len() {
            let mut f = zin.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            if name.starts_with("sketches/") {
                let mut j: serde_json::Value = serde_json::from_slice(&data).unwrap();
                assert!(j.as_object_mut().unwrap().remove("groups").is_some());
                data = serde_json::to_vec(&j).unwrap();
            }
            zout.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zout.write_all(&data).unwrap();
        }
        zout.finish().unwrap();
    }
    out.into_inner()
}

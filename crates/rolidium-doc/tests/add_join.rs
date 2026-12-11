// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Add joins a new volume to the body it shares a face with or overlaps (D172): a rib on a tube (a shared round face), a box on a box (a shared flat face), a partial
//! overlap, three ribs at once, two tubes joined by a loft between their ends. When the join really cannot be made, the notice says truthfully what the bodies share.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef, ShapeCopy};
use rolidium_doc::{
    Command, Document, LinkKind, LoftMode, LoftRef, PatternMode, PullItem, PullMode, SketchTarget,
};
use rolidium_kernel::{BooleanOp, Contact, FaceKind, Joined, Solid};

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

/// A tube along z from `z0` to `z0 + len`, outer and inner diameter.
fn tube(outer: f64, inner: f64, len: f64, z0: f64) -> Solid {
    let o = Solid::cylinder(outer / 2.0, len, DVec3::new(0.0, 0.0, z0), DVec3::Z).unwrap();
    let i = Solid::cylinder(inner / 2.0, len + 2.0, DVec3::new(0.0, 0.0, z0 - 1.0), DVec3::Z).unwrap();
    o.boolean(&i, BooleanOp::Cut).unwrap().solid
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * b.abs().max(1e-9)
}

fn total(d: &Document) -> f64 {
    d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum()
}

fn z_range(d: &Document, i: usize) -> (f64, f64) {
    let (lo, hi) = d.bodies()[i].solid.bounding_box().unwrap();
    ((lo.z * 1e6).round() / 1e6, (hi.z * 1e6).round() / 1e6)
}

/// The tube 34/30 x 100 and a star of 6 tips (diameters 50 and 28) drawn on its end (a sketch on the body), trimmed against the outline of the end face (both circles)
/// as the window does: the six tips outside the tube are six regions. Returns the document, the sketch and the volume of the tube.
fn ribs_setup() -> (Document, u64, f64) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![tube(34.0, 30.0, 100.0, 0.0)],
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
    let cutters = vec![
        Entity::Circle {
            center: DVec2::ZERO,
            radius: 17.0,
        },
        Entity::Circle {
            center: DVec2::ZERO,
            radius: 15.0,
        },
    ];
    // every piece of a side inside the outer outline goes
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

/// The index of the region of the tip at `angle_deg`.
fn tip_region(d: &Document, sk: u64, angle_deg: f64) -> usize {
    let s = &d.sketch(sk).unwrap().sketch;
    let a = angle_deg.to_radians();
    let want = DVec2::new(21.0 * a.cos(), 21.0 * a.sin());
    s.regions()
        .iter()
        .position(|r| r.outer.contains(want))
        .expect("a region at the tip")
}

fn tip_area(d: &Document, sk: u64) -> f64 {
    let s = &d.sketch(sk).unwrap().sketch;
    s.regions()[tip_region(d, sk, 0.0)].area()
}

#[test]
fn the_face_of_a_rib_is_the_round_face_of_the_tube() {
    // the outline of the end of the tube stays two exact circles in the sketch
    let (d, sk, _) = ribs_setup();
    let s = &d.sketch(sk).unwrap().sketch;
    let mut radii: Vec<f64> = s
        .entities()
        .iter()
        .filter(|(i, _)| s.is_boundary(*i))
        .map(|(_, e)| match e {
            Entity::Circle { center, radius } => {
                assert!(center.length() < 1e-12);
                *radius
            }
            o => panic!("a piece of the outline that is not a circle: {o:?}"),
        })
        .collect();
    radii.sort_by(f64::total_cmp);
    assert_eq!(radii, vec![15.0, 17.0]);
    // pulled down along the tube with Add: one body, the round faces are cylinders of the radii of the tube
    let (mut d, sk, v0) = ribs_setup();
    let area = tip_area(&d, sk);
    let r = tip_region(&d, sk, 0.0);
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: r,
            distance: -100.0,
            mode: PullMode::Add,
        })
        .unwrap();
    assert!(c.notice.is_none(), "{:?}", c.notice);
    assert_eq!(d.bodies().len(), 1, "the rib is one body with the tube");
    assert!(
        close(total(&d), v0 + area * 100.0),
        "{} against {}",
        total(&d),
        v0 + area * 100.0
    );
    assert_eq!(z_range(&d, 0), (0.0, 100.0), "the rib runs down along the tube");
    let s = &d.bodies()[0].solid;
    let cyl: Vec<f64> = s
        .faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder)
        .map(|i| i.radius)
        .collect();
    assert!(
        cyl.iter()
            .all(|r| (r - 17.0).abs() < 1e-9 || (r - 15.0).abs() < 1e-9),
        "{cyl:?}"
    );
    // one Undo takes it back
    assert!(d.undo());
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), v0));
}

#[test]
fn auto_pulls_a_tip_down_along_the_tube_into_a_rib_too() {
    // D174: Auto removes only where the volume reaches into the body; the tip beside the tube does not, so it is a rib
    let (mut d, sk, v0) = ribs_setup();
    let area = tip_area(&d, sk);
    let r = tip_region(&d, sk, 0.0);
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: r,
            distance: -100.0,
            mode: PullMode::Auto,
        })
        .unwrap();
    assert!(c.notice.is_none(), "{:?}", c.notice);
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), v0 + area * 100.0));
    assert_eq!(z_range(&d, 0), (0.0, 100.0));
}

#[test]
fn a_rib_pulled_out_of_the_end_touches_only_along_an_edge_and_says_so() {
    // Add with a positive distance goes out of the end of the tube: the tip stands on the end only along the arc of its outer circle, which the notice says
    let (mut d, sk, v0) = ribs_setup();
    let area = tip_area(&d, sk);
    let r = tip_region(&d, sk, 0.0);
    let c = d
        .apply(Command::PullRegion {
            sketch: sk,
            region: r,
            distance: 30.0,
            mode: PullMode::Add,
        })
        .unwrap();
    assert_eq!(d.bodies().len(), 2);
    assert_eq!(z_range(&d, 1), (100.0, 130.0));
    let n = c.notice.unwrap_or_default();
    assert!(n.contains("only along an edge"), "{n}");
    assert!(close(total(&d), v0 + area * 30.0));
}

#[test]
fn new_body_goes_the_way_it_is_pulled_too() {
    let (mut d, sk, v0) = ribs_setup();
    let area = tip_area(&d, sk);
    let r = tip_region(&d, sk, 0.0);
    d.apply(Command::PullRegion {
        sketch: sk,
        region: r,
        distance: -37.0,
        mode: PullMode::New,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 2, "a body of its own");
    assert_eq!(z_range(&d, 1), (63.0, 100.0), "down along the tube");
    assert!(close(total(&d), v0 + area * 37.0));
}

#[test]
fn a_region_on_the_face_pulled_in_with_add_still_grows_out() {
    // a circle inside the end face of a box: Add with a negative distance is a boss out of the face, as before
    let mut d = Document::new();
    d.apply(Command::AddBox {
        name: "Box".into(),
        min: DVec3::ZERO,
        max: DVec3::new(40.0, 30.0, 20.0),
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 20.0), DVec3::Z),
                body: Some(id),
            },
            entity: Entity::Circle {
                center: DVec2::new(20.0, 15.0),
                radius: 5.0,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -8.0,
        mode: PullMode::Add,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert_eq!(z_range(&d, 0), (0.0, 28.0));
    assert!(close(total(&d), 24000.0 + std::f64::consts::PI * 25.0 * 8.0));
}

#[test]
fn three_ribs_pulled_together_are_one_body_with_the_tube() {
    let (mut d, sk, v0) = ribs_setup();
    let area = tip_area(&d, sk);
    let items: Vec<PullItem> = [0.0, 120.0, 240.0]
        .iter()
        .map(|a| PullItem::Region {
            sketch: sk,
            region: tip_region(&d, sk, *a),
        })
        .collect();
    let c = d
        .apply(Command::PullMany {
            items,
            distance: -100.0,
            mode: PullMode::Add,
        })
        .unwrap();
    assert!(c.notice.is_none(), "{:?}", c.notice);
    assert_eq!(d.bodies().len(), 1, "the three ribs and the tube are one body");
    assert!(
        close(total(&d), v0 + 3.0 * area * 100.0),
        "{} against {}",
        total(&d),
        v0 + 3.0 * area * 100.0
    );
    assert_eq!(z_range(&d, 0), (0.0, 100.0));
    assert!(d.undo(), "one Undo");
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), v0));
    assert_eq!(d.sketch(sk).unwrap().sketch.regions().len(), 6);
}

/// A sketch on the plane z = `z` (on no body) with a rectangle.
fn rect_on_plane(d: &mut Document, z: f64, a: DVec2, b: DVec2) -> u64 {
    d.apply(Command::AddEntity {
        target: SketchTarget::New {
            plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z),
            body: None,
        },
        entity: Entity::Rect { a, b },
    })
    .unwrap()
    .created_sketch
    .unwrap()
}

fn doc_box() -> Document {
    let mut d = Document::new();
    d.apply(Command::AddBox {
        name: "Box".into(),
        min: DVec3::ZERO,
        max: DVec3::new(40.0, 30.0, 20.0),
    })
    .unwrap();
    d
}

#[test]
fn a_box_on_a_box_shares_a_flat_face_and_joins() {
    // a block standing on the top, reaching over its edge (it shares a part of the top face)
    let mut d = doc_box();
    let sk = rect_on_plane(&mut d, 20.0, DVec2::new(30.0, 10.0), DVec2::new(55.0, 20.0));
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: 10.0,
        mode: PullMode::Add,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert!(close(total(&d), 24000.0 + 25.0 * 10.0 * 10.0));
    // the same in the kernel: the one join, exact
    let a = Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap();
    let b = Solid::cuboid(DVec3::new(30.0, 10.0, 20.0), DVec3::new(55.0, 20.0, 30.0)).unwrap();
    assert_eq!(a.contact_with(&b).unwrap(), Contact::Face { gap: 0.0 });
    match a.join(&b).unwrap() {
        Joined::One { result, tolerance } => {
            assert!(tolerance.is_none());
            assert!(close(result.solid.volume().unwrap(), 26500.0));
        }
        Joined::Separate(c) => panic!("{c:?}"),
    }
}

#[test]
fn a_partial_overlap_joins_with_the_volume_of_both_less_the_common_part() {
    // a block from z = 10 to 30 over the corner: 10 x 10 x 10 of it lies in the box
    let mut d = doc_box();
    let sk = rect_on_plane(&mut d, 10.0, DVec2::new(30.0, 20.0), DVec2::new(50.0, 40.0));
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: 20.0,
        mode: PullMode::Add,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    assert!(
        close(total(&d), 24000.0 + 20.0 * 20.0 * 20.0 - 10.0 * 10.0 * 10.0),
        "{}",
        total(&d)
    );
}

#[test]
fn what_two_bodies_share_is_measured_and_a_hair_gap_is_closed_only_below_a_thousandth() {
    let a = Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0)).unwrap();
    let at = |x: f64, y: f64, z: f64| {
        Solid::cuboid(DVec3::new(x, y, z), DVec3::new(x + 10.0, y + 10.0, z + 10.0)).unwrap()
    };
    // along an edge
    let e = at(10.0, 10.0, 0.0);
    assert_eq!(a.contact_with(&e).unwrap(), Contact::Edge);
    assert!(matches!(a.join(&e).unwrap(), Joined::Separate(Contact::Edge)));
    // at a corner
    let p = at(10.0, 10.0, 10.0);
    assert_eq!(a.contact_with(&p).unwrap(), Contact::Point);
    assert!(matches!(a.join(&p).unwrap(), Joined::Separate(Contact::Point)));
    // apart
    let f = at(10.5, 0.0, 0.0);
    assert!(matches!(a.contact_with(&f).unwrap(), Contact::Apart { gap } if (gap - 0.5).abs() < 1e-9));
    // a face 0.0005 mm from a face: measured, closed with a tolerance just above it, the volume the sum to 0.01 %
    let h = at(10.0005, 2.0, 1.0);
    match a.contact_with(&h).unwrap() {
        Contact::Face { gap } => assert!((gap - 0.0005).abs() < 1e-7, "{gap}"),
        o => panic!("{o:?}"),
    }
    match a.join(&h).unwrap() {
        Joined::One { result, tolerance } => {
            let t = tolerance.expect("a tolerance");
            assert!(t > 0.0005 && t < 1e-3, "{t}");
            assert!(close(result.solid.volume().unwrap(), 2000.0));
        }
        Joined::Separate(c) => panic!("{c:?}"),
    }
    // 0.002 mm apart: not closed, and said as it is
    let g = at(10.002, 2.0, 1.0);
    match a.join(&g).unwrap() {
        Joined::Separate(Contact::Apart { gap }) => assert!((gap - 0.002).abs() < 1e-9, "{gap}"),
        Joined::Separate(c) => panic!("{c:?}"),
        Joined::One { .. } => panic!("closed a gap of 0.002 mm"),
    }
}

/// Two tubes 60/40 along z: the first from 0 to 50, the second from 50 + gap to 100 + gap. Returns the document, the two bodies and the faces of the ends that face each other.
fn two_tubes(gap: f64) -> (Document, [u64; 2], [rolidium_kernel::FaceId; 2]) {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![tube(60.0, 40.0, 50.0, 0.0), tube(60.0, 40.0, 50.0, 50.0 + gap)],
    })
    .unwrap();
    let ids = [d.bodies()[0].id, d.bodies()[1].id];
    let end = |s: &Solid, z: f64, n: f64| {
        s.faces()
            .find(|f| {
                let i = s.face_info(*f).unwrap();
                i.kind == FaceKind::Plane && (i.origin.z - z).abs() < 1e-6 && i.normal.z * n > 0.5
            })
            .unwrap()
    };
    let fa = end(&d.bodies()[0].solid, 50.0, 1.0);
    let fb = end(&d.bodies()[1].solid, 50.0 + gap, -1.0);
    (d, ids, [fa, fb])
}

fn ring(len: f64) -> f64 {
    std::f64::consts::PI / 4.0 * (60.0 * 60.0 - 40.0 * 40.0) * len
}

#[test]
fn a_loft_between_the_ends_of_two_tubes_joins_them_into_one() {
    for gap in [2.0, 5.0, 20.0] {
        // as a link (the Loft tool of the window)
        for add in [false, true] {
            let (mut d, ids, f) = two_tubes(gap);
            d.apply(Command::AddLink {
                kind: LinkKind::Loft {
                    profiles: vec![
                        LoftRef::Face {
                            body: ids[0],
                            face: f[0],
                        },
                        LoftRef::Face {
                            body: ids[1],
                            face: f[1],
                        },
                    ],
                    ruled: true,
                    mode: if add {
                        PatternMode::Add(ids[0])
                    } else {
                        PatternMode::New
                    },
                    join: Default::default(),
                },
                sources: Vec::new(),
                name: String::new(),
            })
            .unwrap_or_else(|e| panic!("gap {gap} add {add}: {e}"));
            if add {
                assert_eq!(d.bodies().len(), 1, "gap {gap}: one tube");
                assert!(
                    close(total(&d), ring(100.0 + gap)),
                    "gap {gap}: {} against {}",
                    total(&d),
                    ring(100.0 + gap)
                );
                assert_eq!(z_range(&d, 0), (0.0, 100.0 + gap));
                assert!(d.undo(), "one Undo");
                assert_eq!(d.bodies().len(), 2);
                assert!(close(total(&d), ring(100.0)));
            } else {
                assert_eq!(d.bodies().len(), 3, "gap {gap}");
                assert!(close(d.bodies()[2].solid.volume().unwrap(), ring(gap)));
            }
        }
        // as a command (what the MCP does)
        for mode in [LoftMode::NewBody, LoftMode::Add] {
            let (mut d, ids, f) = two_tubes(gap);
            d.apply(Command::Loft {
                profiles: vec![
                    LoftRef::Face {
                        body: ids[0],
                        face: f[0],
                    },
                    LoftRef::Face {
                        body: ids[1],
                        face: f[1],
                    },
                ],
                ruled: true,
                mode,
                join: Default::default(),
            })
            .unwrap_or_else(|e| panic!("gap {gap} {mode:?}: {e}"));
            if mode == LoftMode::Add {
                assert_eq!(d.bodies().len(), 1, "gap {gap}");
                assert!(close(total(&d), ring(100.0 + gap)));
            } else {
                assert_eq!(d.bodies().len(), 3, "gap {gap}");
            }
        }
    }
}

/// A join that needed a tolerance says it to two significant digits (D175): 0.0004 mm, not 0.00040 or 0.00000.
#[test]
fn the_tolerance_of_a_join_is_said_to_significant_digits() {
    use rolidium_doc::join::{significant, tolerance_text};
    assert_eq!(significant(0.0004), "0.0004");
    assert_eq!(significant(0.00042), "0.00042");
    assert_eq!(significant(0.000001), "0.000001");
    assert_eq!(significant(0.015), "0.015");
    assert!(tolerance_text(0.0004).starts_with("Joined with a tolerance of 0.0004 mm:"));
}

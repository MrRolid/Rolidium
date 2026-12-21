// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Regions whose border lies on the round wall of a body turned off the main axes (R3-6, the rest of the round of R3-5): a ring D 50/42 or a disc D 50 on the
//! end of a tube D 50/40 turned about two axes was refused as a body turned inside out. The cause was not the turn: the side of the prism of a sketch circle was
//! a cylinder of a left-handed frame, and the kernel merged it with the right-handed wall of a turned body wrongly. A matrix of turns about one and two axes,
//! of two sizes, of regions bounded by circles and by arcs and lines, added and removed, a pin with a collar of its diameter and Combine; each volume against
//! its formula.

use glam::{DQuat, DVec3};
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{BodyId, CombineOp, Command, Document, PullMode, SketchTarget};
use rolidium_kernel::{BooleanOp, Solid};
use std::f64::consts::PI;

fn turns() -> Vec<(&'static str, Vec<(DVec3, f64)>)> {
    vec![
        ("not turned", vec![]),
        ("X 20, Z 30", vec![(DVec3::X, 20.0), (DVec3::Z, 30.0)]),
        ("Y 45", vec![(DVec3::Y, 45.0)]),
        ("X 90", vec![(DVec3::X, 90.0)]),
        ("X 33, Y 71", vec![(DVec3::X, 33.0), (DVec3::Y, 71.0)]),
        ("X -50, Z 140", vec![(DVec3::X, -50.0), (DVec3::Z, 140.0)]),
    ]
}

/// A body of the outer radius `ro` and the bore `ri` (0: a pin), 60 long, turned by the document and moved by (35, -20, 25); the centre and the normal of
/// its upper end.
fn body(ro: f64, ri: f64, turn: &[(DVec3, f64)]) -> (Document, DVec3, DVec3) {
    let mut s = Solid::cylinder(ro, 60.0, DVec3::ZERO, DVec3::Z).unwrap();
    if ri > 0.0 {
        s = s
            .boolean(
                &Solid::cylinder(ri, 70.0, DVec3::new(0.0, 0.0, -5.0), DVec3::Z).unwrap(),
                BooleanOp::Cut,
            )
            .unwrap()
            .solid;
    }
    let mut d = Document::new();
    d.apply(Command::AddSolids { solids: vec![s] }).unwrap();
    let id = d.bodies()[0].id;
    let (mut c, mut n) = (DVec3::new(0.0, 0.0, 60.0), DVec3::Z);
    for (axis, deg) in turn {
        d.apply(Command::Move {
            bodies: vec![id],
            translation: DVec3::ZERO,
            pivot: DVec3::ZERO,
            axis: *axis,
            angle: deg.to_radians(),
            copy: false,
        })
        .unwrap();
        let q = DQuat::from_axis_angle(*axis, deg.to_radians());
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
    (d, c + by, n)
}

/// A sketch on the end of the body with circles of the radii `r` round its centre and, with `split`, a line through the centre across them (the regions are
/// then bounded by arcs and lines); the region of the area `area`.
fn region(d: &mut Document, c: DVec3, n: DVec3, r: &[f64], split: bool, area: f64) -> (u64, usize) {
    let id = d.bodies()[0].id;
    let plane = PlaneDef::from_face(c, n);
    let centre: DVec2 = plane.to_2d(c);
    let mut entities: Vec<Entity> = r
        .iter()
        .map(|radius| Entity::Circle {
            center: centre,
            radius: *radius,
        })
        .collect();
    if split {
        let w = DVec2::new(r[0] + 5.0, 0.0);
        entities.push(Entity::Line {
            a: centre - w,
            b: centre + w,
        });
    }
    let mut sk = None;
    for entity in entities {
        let target = match sk {
            None => SketchTarget::New {
                plane,
                body: Some(id),
            },
            Some(s) => SketchTarget::Existing(s),
        };
        let made = d.apply(Command::AddEntity { target, entity }).unwrap();
        sk = sk.or(made.created_sketch);
    }
    let sk = sk.unwrap();
    let regions = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
    let i = (0..regions.len())
        .find(|i| (regions[*i].area() - area).abs() < 1e-4 * area)
        .unwrap_or_else(|| {
            panic!(
                "no region of {area}: {:?}",
                regions.iter().map(|r| r.area()).collect::<Vec<_>>()
            )
        });
    (sk, i)
}

/// A disc D 50 on the end of the body with a hole D 4 whose centre lies 22.5 mm off the axis (inside the wall of a tube D 50/40).
fn region_with_hole(d: &mut Document, c: DVec3, n: DVec3, area: f64) -> (u64, usize) {
    let id = d.bodies()[0].id;
    let plane = PlaneDef::from_face(c, n);
    let centre: DVec2 = plane.to_2d(c);
    let mut sk = None;
    for (at, radius) in [(centre, 25.0), (centre + DVec2::new(22.5, 0.0), 2.0)] {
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
                entity: Entity::Circle { center: at, radius },
            })
            .unwrap();
        sk = sk.or(made.created_sketch);
    }
    let sk = sk.unwrap();
    let regions = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
    let i = (0..regions.len())
        .find(|i| (regions[*i].area() - area).abs() < 1e-4 * area)
        .unwrap_or_else(|| panic!("no region of {area}"));
    (sk, i)
}

fn total(d: &Document) -> f64 {
    d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum()
}

/// Every case of the matrix passes with the volume of its formula: rings and discs (circles) and half rings and half discs (arcs and a line) with their outer
/// border on the outer wall, added 10 mm and removed 10 mm, on tubes D 50/40 and D 30/24 turned six ways, and a collar of the diameter of a pin added on its end
/// and removed from it.
#[test]
fn regions_on_the_round_wall_of_a_turned_body() {
    let mut failed = Vec::new();
    let mut cases = 0;
    for (tl, turn) in turns() {
        for (ro, ri) in [(25.0f64, 20.0f64), (15.0, 12.0), (25.0, 0.0)] {
            let rr = if ri > 0.0 { ro - 4.0 * ro / 25.0 } else { 0.0 }; // the inner circle of a ring: D 42 on D 50, D 25.2 on D 30
            let mut shapes: Vec<(&str, Vec<f64>, bool, f64)> = vec![("disc", vec![ro], false, PI * ro * ro)];
            if ri > 0.0 {
                shapes.push(("ring", vec![ro, rr], false, PI * (ro * ro - rr * rr)));
                shapes.push(("half disc", vec![ro], true, PI * ro * ro / 2.0));
                shapes.push(("half ring", vec![ro, rr], true, PI * (ro * ro - rr * rr) / 2.0));
            }
            for (sl, r, split, area) in &shapes {
                for (ml, mode, dist) in [
                    ("Add", PullMode::Add, 10.0),
                    ("Remove", PullMode::Cut, -10.0),
                    ("Auto", PullMode::Auto, 10.0),
                ] {
                    cases += 1;
                    let label = format!("{tl}, D {}/{}, {sl}, {ml}", 2.0 * ro, 2.0 * ri);
                    let (mut d, c, n) = body(ro, ri, &turn);
                    let before = total(&d);
                    let (sk, reg) = region(&mut d, c, n, r, *split, *area);
                    let res = d.apply(Command::PullRegion {
                        sketch: sk,
                        region: reg,
                        distance: dist,
                        mode,
                    });
                    // what the region takes out of the body: the part of it over the material (the bore is empty)
                    let inner = r.get(1).copied().unwrap_or(0.0).max(ri);
                    let over_material = if *split {
                        PI * (ro * ro - inner * inner) / 2.0
                    } else {
                        PI * (ro * ro - inner * inner)
                    };
                    let want = if dist > 0.0 {
                        before + area * 10.0
                    } else {
                        before - over_material * 10.0
                    };
                    match res {
                        Err(e) => failed.push(format!("{label}: {e}")),
                        Ok(_) => {
                            let after = total(&d);
                            let valid = d.bodies().iter().all(|b| b.solid.is_valid());
                            if !valid || (after - want).abs() > 1e-6 * before || d.bodies().len() != 1 {
                                failed.push(format!(
                                    "{label}: {after} instead of {want}, valid {valid}, {} bodies",
                                    d.bodies().len()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {cases} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// Two bodies of a document that share a round wall: a turned tube and a ring of its outer diameter made as a body of its own on its end (by the pull of a
/// sketch on a free plane, New), merged, and a turned pin with a collar of its diameter cut away by Combine.
#[test]
fn combine_bodies_that_share_a_round_wall() {
    let mut failed = Vec::new();
    let mut cases = 0;
    for (tl, turn) in turns() {
        for (ro, ri, inner, op) in [
            (25.0f64, 20.0f64, 21.0f64, CombineOp::Merge),
            (25.0, 0.0, 0.0, CombineOp::Merge),
            (25.0, 20.0, 21.0, CombineOp::Cut),
            (25.0, 0.0, 0.0, CombineOp::Cut),
        ] {
            cases += 1;
            let label = format!("{tl}, D {}/{}, {op:?}", 2.0 * ro, 2.0 * ri);
            let (mut d, c, n) = body(ro, ri, &turn);
            let target: BodyId = d.bodies()[0].id;
            let before = total(&d);
            // the second body: on the end (merge) or 10 mm into it (cut), on a free plane
            let at = if op == CombineOp::Merge { c } else { c - n * 10.0 };
            let plane = PlaneDef::from_face(at, n);
            let centre = plane.to_2d(at);
            let mut sk = None;
            for radius in [ro, inner].into_iter().filter(|r| *r > 0.0) {
                let target = match sk {
                    None => SketchTarget::New { plane, body: None },
                    Some(s) => SketchTarget::Existing(s),
                };
                let made = d
                    .apply(Command::AddEntity {
                        target,
                        entity: Entity::Circle {
                            center: centre,
                            radius,
                        },
                    })
                    .unwrap();
                sk = sk.or(made.created_sketch);
            }
            let sk = sk.unwrap();
            let area = PI * (ro * ro - inner * inner);
            let regions = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
            let reg = (0..regions.len())
                .find(|i| (regions[*i].area() - area).abs() < 1e-4 * area)
                .unwrap();
            d.apply(Command::PullRegion {
                sketch: sk,
                region: reg,
                distance: 10.0,
                mode: PullMode::New,
            })
            .unwrap_or_else(|e| panic!("{label}: the second body: {e}"));
            assert_eq!(d.bodies().len(), 2, "{label}");
            let tool = d.bodies().iter().find(|b| b.id != target).unwrap().id;
            if let Err(e) = d.apply(Command::Combine {
                target,
                tools: vec![tool],
                op,
                keep_tools: false,
                source_colors: false,
                tolerance: 0.0,
            }) {
                failed.push(format!("{label}: {e}"));
                continue;
            }
            let over_material = PI * (ro * ro - inner.max(ri).powi(2)) * 10.0;
            let want = if op == CombineOp::Merge {
                before + area * 10.0
            } else {
                before - over_material
            };
            let v = total(&d);
            let valid = d.bodies().iter().all(|b| b.solid.is_valid());
            if d.bodies().len() != 1 || !valid || (v - want).abs() > 1e-6 * want {
                failed.push(format!(
                    "{label}: {v} instead of {want}, valid {valid}, {} bodies",
                    d.bodies().len()
                ));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {cases} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// Whether such a merge passed depended also on where the seam of the tool lay against the seam of the wall (a window under 90 degrees failed, its place
/// depending on the turn of the body): the tube spun about its own axis by every 30 degrees before it is turned moves its seam all the way round. A ring
/// D 50/42, a disc D 50 and a disc D 50 with a hole off its centre (not a body of revolution) added 10 on its end, and a ring made as a body of its own merged
/// by Combine; each volume against its formula.
#[test]
fn the_seam_of_the_wall_anywhere_against_the_seam_of_the_tool() {
    let mut failed = Vec::new();
    let mut cases = 0;
    for (tl, turn) in turns() {
        for spin in (0..12).map(|k| k as f64 * 30.0) {
            let mut turned = vec![(DVec3::Z, spin)];
            turned.extend(turn.iter().copied());
            for (sl, r) in [
                ("ring", vec![25.0, 21.0]),
                ("disc", vec![25.0]),
                ("disc with a hole off the centre", vec![25.0]),
            ] {
                cases += 1;
                let label = format!("{tl}, spun {spin}, {sl}");
                let (mut d, c, n) = body(25.0, 20.0, &turned);
                let before = total(&d);
                let inner = r.get(1).copied().unwrap_or(0.0);
                let holed = sl.contains("hole");
                // the hole D 4 lies inside the wall of the tube, 22.5 mm off the axis: not a body of revolution
                let area = PI * (625.0 - inner * inner) - if holed { PI * 4.0 } else { 0.0 };
                let (sk, reg) = if holed {
                    region_with_hole(&mut d, c, n, area)
                } else {
                    region(&mut d, c, n, &r, false, area)
                };
                match d.apply(Command::PullRegion {
                    sketch: sk,
                    region: reg,
                    distance: 10.0,
                    mode: PullMode::Add,
                }) {
                    Err(e) => failed.push(format!("{label}: {e}")),
                    Ok(_) => {
                        let (v, want) = (total(&d), before + area * 10.0);
                        let valid = d.bodies().iter().all(|b| b.solid.is_valid());
                        if d.bodies().len() != 1 || !valid || (v - want).abs() > 1e-6 * want {
                            failed.push(format!("{label}: {v} instead of {want}, valid {valid}"));
                        }
                    }
                }
            }
            // the ring as a body of its own, merged by Combine
            cases += 1;
            let label = format!("{tl}, spun {spin}, Combine");
            let (mut d, c, n) = body(25.0, 20.0, &turned);
            let target: BodyId = d.bodies()[0].id;
            let before = total(&d);
            let plane = PlaneDef::from_face(c, n);
            let centre = plane.to_2d(c);
            let mut sk = None;
            for radius in [25.0, 21.0] {
                let target = match sk {
                    None => SketchTarget::New { plane, body: None },
                    Some(s) => SketchTarget::Existing(s),
                };
                let made = d
                    .apply(Command::AddEntity {
                        target,
                        entity: Entity::Circle {
                            center: centre,
                            radius,
                        },
                    })
                    .unwrap();
                sk = sk.or(made.created_sketch);
            }
            let sk = sk.unwrap();
            let area = PI * (625.0 - 441.0);
            let regions = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
            let reg = (0..regions.len())
                .find(|i| (regions[*i].area() - area).abs() < 1e-4 * area)
                .unwrap();
            d.apply(Command::PullRegion {
                sketch: sk,
                region: reg,
                distance: 10.0,
                mode: PullMode::New,
            })
            .unwrap_or_else(|e| panic!("{label}: the second body: {e}"));
            let tool = d.bodies().iter().find(|b| b.id != target).unwrap().id;
            match d.apply(Command::Combine {
                target,
                tools: vec![tool],
                op: CombineOp::Merge,
                keep_tools: false,
                source_colors: false,
                tolerance: 0.0,
            }) {
                Err(e) => failed.push(format!("{label}: {e}")),
                Ok(_) => {
                    let (v, want) = (total(&d), before + area * 10.0);
                    let valid = d.bodies().iter().all(|b| b.solid.is_valid());
                    if d.bodies().len() != 1 || !valid || (v - want).abs() > 1e-6 * want {
                        failed.push(format!("{label}: {v} instead of {want}, valid {valid}"));
                    }
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {cases} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

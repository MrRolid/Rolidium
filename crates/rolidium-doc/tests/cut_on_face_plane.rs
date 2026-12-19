// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A cut whose sketch lies in the plane of a face of the body (R3-2): a circle on the plane of the top face pulled down, to a length, "up to" the bottom face
//! and through, on a cylinder, a block, a tube and a block with a blind and a stepped hole (circles smaller than the body, of the radius of its wall or of a
//! hole, and larger than the body), with the sketch on a free plane and on the body, by Remove and by Auto. Every cut gives the same as the same cut started
//! 1 mm above the face (the start of the tool on the face is no fault), and the volumes are the ones of the geometry.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, Document, PullItem, PullMode, SketchTarget};
use rolidium_kernel::{BooleanOp, Solid};
use std::f64::consts::PI;

const H: f64 = 60.0;

fn body(kind: &str) -> Solid {
    let cyl = |r: f64, z0: f64, h: f64| Solid::cylinder(r, h, DVec3::new(0.0, 0.0, z0), DVec3::Z).unwrap();
    let cut = |a: Solid, b: Solid| a.boolean(&b, BooleanOp::Cut).unwrap().solid;
    let block = || Solid::cuboid(DVec3::new(-30.0, -30.0, 0.0), DVec3::new(30.0, 30.0, H)).unwrap();
    match kind {
        "cylinder" => cyl(20.0, 0.0, H),
        "block" => block(),
        "tube" => cut(cyl(30.0, 0.0, H), cyl(16.0, -1.0, H + 2.0)),
        // a hole of radius 10 from the top, 25 deep
        "blind hole" => cut(block(), cyl(10.0, H - 25.0, 26.0)),
        // the same hole, and one of radius 5 on through the rest
        "stepped hole" => cut(cut(block(), cyl(10.0, H - 25.0, 26.0)), cyl(5.0, -1.0, H)),
        _ => unreachable!(),
    }
}

/// The bodies of a document with the body and a circle of radius `r` on the plane z = `z` (on the body or on a free plane) pulled by `distance` (`up_to`: as
/// "Up to" pulls, PullEach): the number of bodies and their volume, or the message.
fn cut(
    kind: &str,
    on_body: bool,
    r: f64,
    z: f64,
    distance: f64,
    up_to: bool,
    mode: PullMode,
) -> Result<(usize, f64), String> {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![body(kind)],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let plane = PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z);
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane,
                body: on_body.then_some(id),
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: r,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let r = if up_to {
        d.apply(Command::PullEach {
            items: vec![(
                PullItem::Region {
                    sketch: sk,
                    region: 0,
                },
                distance,
            )],
            mode,
        })
    } else {
        d.apply(Command::PullRegion {
            sketch: sk,
            region: 0,
            distance,
            mode,
        })
    };
    r.map(|_| {
        (
            d.bodies().len(),
            d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum(),
        )
    })
    .map_err(|e| e.to_string())
}

#[test]
fn a_cut_from_the_plane_of_the_top_face_is_the_same_as_one_started_above_it() {
    let mut cases = 0;
    for kind in ["cylinder", "block", "tube", "blind hole", "stepped hole"] {
        for on_body in [false, true] {
            for r in [5.0, 10.0, 16.0, 20.0, 40.0] {
                for (distance, up_to) in [(-20.0, false), (-H, true), (-90.0, false)] {
                    for mode in [PullMode::Cut, PullMode::Auto] {
                        let on = cut(kind, on_body, r, H, distance, up_to, mode);
                        let above = cut(kind, on_body, r, H + 1.0, distance - 1.0, up_to, mode);
                        let what = format!(
                            "{kind}, on the body {on_body}, r {r}, {distance} (up to {up_to}), {mode:?}"
                        );
                        match (&on, &above) {
                            // Auto where the region lies in a hole and takes nothing: a body of its own of the pulled length (1 mm longer above)
                            (Ok((_, v1)), Ok(_))
                                if mode == PullMode::Auto && *v1 > body(kind).volume().unwrap() => {}
                            (Ok((n1, v1)), Ok((n2, v2))) => {
                                assert_eq!(n1, n2, "{what}: {on:?} / {above:?}");
                                assert!(
                                    (v1 - v2).abs() <= 1e-6 * v1.max(1.0),
                                    "{what}: {on:?} / {above:?}"
                                );
                            }
                            // the refusals (nothing to remove, nothing would be left) are the same; the plane of a sketch 1 mm above the face is no
                            // longer on the body, so the words about it may differ
                            (Err(a), Err(b)) => {
                                let same = |t: &str| a.contains(t) == b.contains(t);
                                assert!(
                                    same("Nothing would be left")
                                        && !a.contains("inside out")
                                        && !a.contains("invalid"),
                                    "{what}: {a} / {b}"
                                );
                            }
                            _ if on_body && r <= 10.0 => {
                                // a region inside a hole on the body: nothing to remove in Remove, a body of its own in Auto; the sketch 1 mm above is no
                                // longer on the body (the volume of Auto is then a body of its own or a pocket), so only "no failure" is checked
                                if let Err(e) = &on {
                                    assert!(
                                        e.contains("nothing to remove") || e.contains("Nothing"),
                                        "{what}: {e}"
                                    );
                                }
                            }
                            _ => panic!("{what}: {on:?} / {above:?}"),
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 300);
}

#[test]
fn the_volumes_of_cuts_from_the_top_face() {
    let ring = |a: f64, b: f64, h: f64| PI * (a * a - b * b) * h;
    // a cylinder r 20: a pocket of r 10, 20 deep; a cut of its whole wall to 20 mm leaves 40 mm
    let (n, v) = cut("cylinder", true, 10.0, H, -20.0, false, PullMode::Cut).unwrap();
    assert_eq!(n, 1);
    assert!((v - (PI * 400.0 * H - PI * 100.0 * 20.0)).abs() < 1e-6 * v);
    let (_, v) = cut("cylinder", false, 20.0, H, -20.0, false, PullMode::Cut).unwrap();
    assert!((v - PI * 400.0 * (H - 20.0)).abs() < 1e-6 * v);
    // the tube r 30/16: a circle of the radius of the bore takes nothing (it lies in the bore); r 20 through takes the ring 16..20
    let e = cut("tube", true, 16.0, H, -90.0, false, PullMode::Cut).unwrap_err();
    assert!(e.contains("nothing to remove"), "{e}");
    let (n, v) = cut("tube", false, 20.0, H, -90.0, false, PullMode::Cut).unwrap();
    assert_eq!(n, 1);
    assert!((v - ring(30.0, 20.0, H)).abs() < 1e-6 * v, "{v}");
    // the blind hole r 10 is 25 deep: the same circle to 40 mm deepens it by 15
    let (_, v) = cut("blind hole", true, 10.0, H, -40.0, false, PullMode::Cut).unwrap();
    assert!(
        (v - (60.0 * 60.0 * H - PI * 100.0 * 40.0)).abs() < 1e-6 * v,
        "{v}"
    );
    // the stepped hole: r 10 "up to" the bottom makes the whole hole r 10
    let (_, v) = cut("stepped hole", false, 10.0, H, -H, true, PullMode::Cut).unwrap();
    assert!((v - (60.0 * 60.0 * H - PI * 100.0 * H)).abs() < 1e-6 * v, "{v}");
}

#[test]
fn a_circle_larger_than_a_cylinder_at_half_its_height_takes_a_slice_and_divides_it() {
    // the sketch at half the height, the circle larger than the cylinder, 20 mm down: the slice from 10 to 30 goes, two bodies stay
    for (on_body, up_to) in [(false, false), (true, false), (false, true)] {
        let (n, v) = cut("cylinder", on_body, 40.0, H / 2.0, -20.0, up_to, PullMode::Cut).unwrap();
        assert_eq!(n, 2, "the top and the bottom are two bodies");
        assert!((v - PI * 400.0 * (H - 20.0)).abs() < 1e-6 * v, "{v}");
    }
}

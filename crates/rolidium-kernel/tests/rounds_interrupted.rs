// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Rounds and chamfers of an edge that a cut interrupts (R4-2): a hole, a slot, a pocket and a slanted peephole; one part of the edge, all parts, another radius and back to zero. A round
//! and a cut of a box can be made in any order, so the round before the cut gives the right result.

use rolidium_kernel::{BooleanOp, DVec3, EdgeId, EdgeKind, FaceId, OpResult, Result, Solid};

const TOL: f64 = 5e-3;

fn plate() -> Solid {
    Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 20.0)).unwrap()
}

/// The parts of the edge along x at y = 0, z = 20.
fn parts(s: &Solid) -> Vec<EdgeId> {
    let on = |p: DVec3| p.y.abs() < 1e-6 && (p.z - 20.0).abs() < 1e-6;
    let mut out: Vec<(f64, EdgeId)> = s
        .edges()
        .filter_map(|e| s.edge_info(e).ok().map(|i| (e, i)))
        .filter(|(_, i)| i.kind == EdgeKind::Line && on(i.start) && on(i.end))
        .map(|(e, i)| (i.start.x.min(i.end.x), e))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|x| x.1).collect()
}

/// The cuts: the name, the tool, how deep the edge is cut (a deeper round runs across the cut).
fn cuts() -> Vec<(&'static str, Solid, f64)> {
    let block = |x: f64, y: f64, z: f64, a: f64, b: f64, c: f64| {
        Solid::cuboid(DVec3::new(x, y, z), DVec3::new(x + a, y + b, z + c)).unwrap()
    };
    let slanted = DVec3::new(0.0, -1.0, 1.0).normalize();
    vec![
        (
            "hole",
            Solid::cylinder(5.0, 40.0, DVec3::new(30.0, 0.0, -10.0), DVec3::Z).unwrap(),
            5.0,
        ),
        ("slot", block(26.0, -10.0, 14.0, 8.0, 60.0, 10.0), 6.0),
        ("shallow slot", block(26.0, -10.0, 18.5, 8.0, 60.0, 10.0), 1.5),
        (
            "peephole",
            Solid::cylinder(4.0, 40.0, DVec3::new(30.0, 0.0, 20.0) - slanted * 20.0, slanted).unwrap(),
            6.0,
        ),
        (
            "low peephole",
            Solid::cylinder(4.0, 40.0, DVec3::new(30.0, 0.0, 18.0) - slanted * 20.0, slanted).unwrap(),
            2.5,
        ),
    ]
}

fn blend(s: &Solid, edges: &[EdgeId], size: f64, chamfer: bool) -> Result<OpResult> {
    if chamfer {
        s.chamfer(edges, size)
    } else {
        s.fillet(edges, size)
    }
}

/// The faces of the rounds or chamfers in the body.
fn faces_of(s: &Solid) -> Vec<Vec<FaceId>> {
    s.blend_map()
        .components
        .iter()
        .flat_map(|c| &c.roundings)
        .map(|r| r.faces.clone())
        .collect()
}

#[test]
fn all_parts_are_rounded_as_before_the_cut() {
    for (name, tool, depth) in cuts() {
        let cut = plate().boolean(&tool, BooleanOp::Cut).unwrap().solid;
        let sharp = cut.volume().unwrap();
        for size in [1.0, 3.0, 4.9, 7.0] {
            for chamfer in [false, true] {
                let what = format!("{name}, size {size}, chamfer {chamfer}");
                let before = blend(&plate(), &parts(&plate()), size, chamfer).unwrap().solid;
                let want = before
                    .boolean(&tool, BooleanOp::Cut)
                    .unwrap()
                    .solid
                    .volume()
                    .unwrap();
                let edges = parts(&cut);
                assert_eq!(edges.len(), 2, "{what}");
                let made = blend(&cut, &edges, size, chamfer)
                    .unwrap_or_else(|e| panic!("{what}: {e}"))
                    .solid;
                assert!(made.is_valid(), "{what}");
                let got = made.volume().unwrap();
                assert!((got - want).abs() < TOL, "{what}: {got} is not {want}");
                // (a chamfer this wide on this plate is not told from a wall)
                if chamfer && size > 5.0 {
                    continue;
                }
                // another size and back to zero, of every round in turn
                for other in [1.2, 0.0] {
                    let mut s = made.clone();
                    let mut left = faces_of(&s).len();
                    assert!(left > 0, "{what}: the round is recognized");
                    for k in 0..left {
                        let rounds = faces_of(&s);
                        let face = rounds[if other == 0.0 { 0 } else { k }][0];
                        s = s
                            .resize_blend(face, other, false, None)
                            .unwrap_or_else(|e| panic!("{what}, to {other}: {e}"))
                            .solid;
                    }
                    left = faces_of(&s).len();
                    let want = if other == 0.0 {
                        assert_eq!(left, 0, "{what}");
                        sharp
                    } else {
                        let b = blend(&plate(), &parts(&plate()), other, chamfer).unwrap().solid;
                        b.boolean(&tool, BooleanOp::Cut).unwrap().solid.volume().unwrap()
                    };
                    let got = s.volume().unwrap();
                    assert!(
                        (got - want).abs() < TOL,
                        "{what}, to {other}: {got} is not {want}"
                    );
                }
            }
        }
        // one part: a round that is not as deep as the cut stays on its side
        let one = parts(&cut)[0];
        for chamfer in [false, true] {
            let made = blend(&cut, &[one], 1.0, chamfer).unwrap().solid;
            assert_eq!(parts(&made).len(), 1, "{name}: the other part stays sharp");
            assert!(depth > 1.0);
            let two = blend(&made, &parts(&made), 1.0, chamfer).unwrap().solid;
            let all = blend(&cut, &parts(&cut), 1.0, chamfer).unwrap().solid;
            assert!(
                (two.volume().unwrap() - all.volume().unwrap()).abs() < TOL,
                "{name}: one after the other is the same as both together"
            );
        }
    }
}

/// Taking out a round that runs across a pocket had closed the pocket as well: 360 mm3 more than before, a valid body, no message.
#[test]
fn a_round_taken_out_does_not_close_the_pocket_under_it() {
    let pocket = Solid::cuboid(DVec3::new(24.0, -2.0, 15.0), DVec3::new(36.0, 6.0, 25.0)).unwrap();
    let cut = plate().boolean(&pocket, BooleanOp::Cut).unwrap().solid;
    let made = cut.fillet(&parts(&cut), 7.0).unwrap().solid;
    let face = faces_of(&made)[0][0];
    match made.resize_blend(face, 0.0, true, None) {
        Ok(r) => assert!((r.solid.volume().unwrap() - cut.volume().unwrap()).abs() < TOL),
        Err(e) => assert!(e.to_string().contains("could not be removed cleanly"), "{e}"),
    }
}

/// A wedge would undercut a wall that rises from the face, or hang over a hole: such a case keeps the answer of the kernel, whatever it is, and the result is never wrong.
#[test]
fn a_wall_beside_the_edge_is_not_undercut() {
    let wall = Solid::cuboid(DVec3::new(20.0, 2.0, 20.0), DVec3::new(40.0, 10.0, 30.0)).unwrap();
    let body = plate().boolean(&wall, BooleanOp::Fuse).unwrap().solid;
    let before = body.volume().unwrap();
    for size in [1.0, 5.0] {
        if let Ok(r) = body.fillet(&parts(&body), size) {
            let taken =
                (before - r.solid.volume().unwrap()) / (size * size * (1.0 - std::f64::consts::FRAC_PI_4));
            assert!(taken > 0.0 && taken < 60.0 + 1e-6, "{size}: {taken}");
            assert!(r.solid.is_valid());
        }
    }
}

#[test]
fn the_nearest_edge_is_the_one_that_passes_closest() {
    let p = plate();
    // near the end of the long edge the middle of the short one is closer than the middle of the long one
    let e = p.nearest_edge(DVec3::new(3.0, 0.0, 20.0)).unwrap().unwrap();
    assert_eq!(vec![e], parts(&p));
    // at a corner the shortest of the three
    let e = p.nearest_edge(DVec3::new(0.0, 0.0, 20.0)).unwrap().unwrap();
    let i = p.edge_info(e).unwrap();
    assert!((i.length - 20.0).abs() < 1e-9);
}

/// The rim of a disc and of a ring, cut by a shallow slot and by four holes: rounds deeper than the cut, all parts together.
#[test]
fn an_interrupted_rim_is_rounded_as_before_the_cut() {
    let disc = |ring: bool| {
        let d = Solid::cylinder(25.0, 20.0, DVec3::ZERO, DVec3::Z).unwrap();
        if ring {
            let bore = Solid::cylinder(12.0, 40.0, DVec3::new(0.0, 0.0, -10.0), DVec3::Z).unwrap();
            d.boolean(&bore, BooleanOp::Cut).unwrap().solid
        } else {
            d
        }
    };
    let slot = Solid::cuboid(DVec3::new(0.0, -4.0, 18.5), DVec3::new(60.0, 4.0, 28.5)).unwrap();
    let hole = |x: f64, y: f64| Solid::cylinder(3.0, 40.0, DVec3::new(x, y, -10.0), DVec3::Z).unwrap();
    let four = [
        hole(25.0, 0.0),
        hole(-25.0, 0.0),
        hole(0.0, 25.0),
        hole(0.0, -25.0),
    ];
    let rim = |s: &Solid, r: f64| -> Vec<EdgeId> {
        s.edges()
            .filter(|e| {
                let i = s.edge_info(*e).unwrap();
                i.kind == EdgeKind::Circle
                    && (i.radius - r).abs() < 1e-6
                    && (i.start.z - 20.0).abs() < 1e-6
                    && (i.end.z - 20.0).abs() < 1e-6
            })
            .collect()
    };
    for ring in [false, true] {
        for (name, tools) in [("slot", vec![slot.clone()]), ("four holes", four.to_vec())] {
            let cut = |s: Solid| {
                tools
                    .iter()
                    .fold(s, |s, t| s.boolean(t, BooleanOp::Cut).unwrap().solid)
            };
            let body = cut(disc(ring));
            for size in [1.0, 3.5, 5.5] {
                for chamfer in [false, true] {
                    let what = format!("{name}, ring {ring}, size {size}, chamfer {chamfer}");
                    let edges = rim(&body, 25.0);
                    assert_eq!(edges.len(), tools.len(), "{what}");
                    let made = blend(&body, &edges, size, chamfer)
                        .unwrap_or_else(|e| panic!("{what}: {e}"))
                        .solid;
                    assert!(made.is_valid(), "{what}");
                    let whole = disc(ring);
                    let want = cut(blend(&whole, &rim(&whole, 25.0), size, chamfer).unwrap().solid);
                    let (got, want, all) = (
                        made.volume().unwrap(),
                        want.volume().unwrap(),
                        body.volume().unwrap(),
                    );
                    assert!(
                        (got - want).abs() < 2e-3 * (all - want),
                        "{what}: {got} is not {want}"
                    );
                }
            }
        }
    }
}

/// A tab that stands out of the wall and is flush with the top interrupts the edge as well, and it is no cut: a wedge across it would saw a groove through the tab.
#[test]
fn a_tab_across_the_edge_is_not_sawn_through() {
    let tab = Solid::cuboid(DVec3::new(26.0, -10.0, 10.0), DVec3::new(34.0, 5.0, 20.0)).unwrap();
    let body = plate().boolean(&tab, BooleanOp::Fuse).unwrap().solid;
    let edges = parts(&body);
    assert_eq!(edges.len(), 2);
    let before = body.volume().unwrap();
    for size in [1.0, 3.0] {
        for chamfer in [false, true] {
            if let Ok(r) = blend(&body, &edges, size, chamfer) {
                let area = size
                    * size
                    * if chamfer {
                        0.5
                    } else {
                        1.0 - std::f64::consts::FRAC_PI_4
                    };
                let taken = (before - r.solid.volume().unwrap()) / area;
                // (the rounds go over into the walls of the tab in some way of the kernel)
                assert!(taken > 40.0 && taken < 53.0, "{size} {chamfer}: {taken}");
                assert!(r.solid.is_valid());
            }
        }
    }
}

/// The same with a disc: a flange under the rim, a tab flush with the top.
#[test]
fn a_flange_under_an_interrupted_rim_is_not_undercut() {
    let disc = Solid::cylinder(25.0, 20.0, DVec3::ZERO, DVec3::Z).unwrap();
    let flange = Solid::cylinder(35.0, 18.0, DVec3::ZERO, DVec3::Z).unwrap();
    let slot = Solid::cuboid(DVec3::new(0.0, -4.0, 19.0), DVec3::new(60.0, 4.0, 28.5)).unwrap();
    let body = disc.boolean(&flange, BooleanOp::Fuse).unwrap().solid;
    let body = body.boolean(&slot, BooleanOp::Cut).unwrap().solid;
    let edges: Vec<EdgeId> = body
        .edges()
        .filter(|e| {
            let i = body.edge_info(*e).unwrap();
            i.kind == EdgeKind::Circle && (i.radius - 25.0).abs() < 1e-6 && (i.start.z - 20.0).abs() < 1e-6
        })
        .collect();
    assert_eq!(edges.len(), 1);
    // 2 mm of the wall stand out of the flange: a round of 4 mm has no room, whichever way it is made
    assert!(body.fillet(&edges, 4.0).is_err());
    assert!(body.chamfer(&edges, 4.0).is_err());
}

/// The wedge is for edges that a cut interrupts: where the kernel refuses a round because it would open the hollow of the body, the answer stays a refusal.
#[test]
fn a_round_never_opens_the_hollow_of_a_thin_box() {
    let hollow = plate()
        .boolean(
            &Solid::cuboid(DVec3::new(2.0, 2.0, 2.0), DVec3::new(58.0, 38.0, 30.0)).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let slotted = hollow
        .boolean(
            &Solid::cuboid(DVec3::new(-5.0, -5.0, 9.0), DVec3::new(9.0, 9.0, 12.0)).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    for (name, body) in [("whole", hollow), ("slotted", slotted)] {
        let upright: Vec<EdgeId> = body
            .edges()
            .filter(|e| {
                body.edge_info(*e).is_ok_and(|i| {
                    [i.start, i.end]
                        .iter()
                        .all(|p| p.x.abs() < 1e-6 && p.y.abs() < 1e-6)
                })
            })
            .collect();
        assert!(!upright.is_empty());
        for chamfer in [false, true] {
            // the middle of the round comes 2.34 mm deep, the chamfer 2.1 mm: the walls are 2 mm thick, but their inner corner is 2.83 mm from the outer one
            let deep = if chamfer { 4.5 } else { 10.0 };
            assert!(
                blend(&body, &upright, deep, chamfer).is_err(),
                "{name}: {deep} opens the hollow"
            );
            let r = blend(&body, &upright, 1.5, chamfer).unwrap();
            assert!(r.solid.is_valid(), "{name}");
        }
    }
}

/// The end of the body leans over both faces of the edge: the sharp edge is longer than its round, and taking the round out changes more than the length of the round says.
#[test]
fn a_round_that_ends_in_a_tip_is_changed_and_taken_out() {
    let n = DVec3::new(1.0, 1.0, -1.0).normalize();
    // the end x = 20 + z - y, with the edge along x at y = 0, z = 20
    let tip = Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 15.0, 20.0)).unwrap();
    let x = n.any_orthonormal_vector();
    let tip = tip
        .boolean(
            &Solid::extrude_profile(
                &rolidium_kernel::Profile::rectangle(200.0, 200.0),
                DVec3::new(40.0, 0.0, 20.0) - (x + n.cross(x)) * 100.0,
                n,
                x,
                60.0,
            )
            .unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let volume = tip.volume().unwrap();
    for chamfer in [false, true] {
        let r = blend(&tip, &parts(&tip), 2.0, chamfer).unwrap().solid;
        assert!(r.volume().unwrap() < volume - 10.0);
        let face = r
            .faces()
            .find(|f| r.blend_map().component_of(*f).is_some())
            .expect("the round is known");
        let back = r.resize_blend(face, 0.0, true, None).unwrap().solid;
        assert!((back.volume().unwrap() - volume).abs() < TOL, "chamfer {chamfer}");
        let more = r.resize_blend(face, 3.0, true, None).unwrap().solid;
        let direct = blend(&tip, &parts(&tip), 3.0, chamfer).unwrap().solid;
        assert!((more.volume().unwrap() - direct.volume().unwrap()).abs() < TOL);
    }
}

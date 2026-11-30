// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A box with four pairs of close through holes made hollow: the pipes round the holes of a pair meet when the wall is thick enough. The model is built here
//! (14 faces: the six of the box and eight holes); a stress test (ignored) changes the thickness and the radii of the rounds at random, in and out.
use rolidium_doc::{Command, Document, FaceAnchor, LinkKind, ShellParams, ShellSide};
use rolidium_kernel::{DVec3, FaceKind, Solid};

/// 60 x 40 x 30 with eight holes of diameter 5; the holes of a pair are 9.5 mm apart (a wall of 2.25 mm round each makes the pipes just meet).
pub fn holes_box() -> Solid {
    let mut s = Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 30.0)).unwrap();
    for (cx, cy) in [(12.0, 10.0), (12.0, 30.0), (48.0, 10.0), (48.0, 30.0)] {
        for dx in [-4.75, 4.75] {
            let hole = Solid::cylinder(2.5, 30.0, DVec3::new(cx + dx, cy, 0.0), DVec3::Z).unwrap();
            s = s.boolean(&hole, rolidium_kernel::BooleanOp::Cut).unwrap().solid;
        }
    }
    s
}

pub fn doc_with(s: Solid) -> (Document, u64) {
    let mut d = Document::new();
    d.apply(Command::AddNamedSolids {
        solids: vec![(s, "box".into())],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    (d, id)
}

fn top_anchor(s: &Solid) -> FaceAnchor {
    let f = s
        .faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && i.normal.dot(DVec3::Z) > 0.999
        })
        .unwrap();
    FaceAnchor::of(s, f).unwrap()
}

#[test]
fn the_model_has_fourteen_faces() {
    assert_eq!(holes_box().face_count(), 14);
}

/// `ROLIDIUM_JOURNAL=<file>` writes the journal; run with `--ignored --nocapture`. A crash of the process leaves the last operation in the journal.
#[test]
#[ignore]
fn shell_stress_with_random_thicknesses_and_rounds() {
    if let Some(p) = std::env::var_os("ROLIDIUM_JOURNAL") {
        rolidium_kernel::journal::set_file(std::path::Path::new(&p));
    }
    let base = holes_box();
    let (d0, id) = doc_with(base.clone());
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut ok, mut failed, mut slow) = (0, 0, 0);
    let mut worst = 0.0f64;
    for i in 0..400 {
        let mut p = ShellParams::new(
            id,
            1.0 + (rnd() * 20.0).round() / 10.0 + 0.05 * (rnd() * 10.0).round(),
        );
        p.side = if rnd() < 0.5 {
            ShellSide::Inwards
        } else {
            ShellSide::Outwards
        };
        if rnd() < 0.7 {
            p.open = vec![top_anchor(&base)];
        }
        p.round_corners = rnd() < 0.3;
        if rnd() < 0.5 {
            p.inner_round = ((rnd() * 20.0).round() + 1.0) / 10.0;
        }
        if rnd() < 0.5 {
            p.outer_round = ((rnd() * 20.0).round() + 1.0) / 10.0;
        }
        let t = std::time::Instant::now();
        let mut d = d0.clone();
        let line = format!(
            "thickness {:.2} {:?} open {} corners {} inner {} outer {}",
            p.thickness,
            p.side,
            p.open.len(),
            p.round_corners,
            p.inner_round,
            p.outer_round
        );
        let r = d.apply(Command::AddLink {
            kind: LinkKind::Shell(p),
            sources: vec![],
            name: String::new(),
        });
        let secs = t.elapsed().as_secs_f64();
        worst = worst.max(secs);
        if secs > 5.0 {
            slow += 1;
        }
        match r {
            Ok(_) => {
                let warns = d
                    .state()
                    .links
                    .first()
                    .map(|l| l.warnings.clone())
                    .unwrap_or_default();
                ok += 1;
                println!("{i:3} ok   {secs:5.2}s {line} {warns:?}");
            }
            Err(e) => {
                failed += 1;
                println!("{i:3} FAIL {secs:5.2}s {line}: {e}");
            }
        }
    }
    println!(
        "ok {ok}, refused {failed}, slower than 5 s {slow}, the slowest {worst:.1} s, faults caught {}",
        rolidium_kernel::journal::crashes_caught()
    );
}

/// The fault that the stress test found: a round of 12 edges of the shell of the model (wall 1 mm, top open, outer round 1 mm: as much as the wall) made OCCT write through
/// a bad pointer; such a radius is not tried now (and a fault that does happen ends only the call: tests of rolidium-kernel).
#[test]
fn a_round_as_big_as_the_wall_is_not_tried_because_open_cascade_faults_on_it() {
    let base = holes_box();
    let (d0, id) = doc_with(base.clone());
    let mut p = ShellParams::new(id, 1.0);
    p.side = ShellSide::Inwards;
    p.open = vec![top_anchor(&base)];
    p.inner_round = 1.6;
    p.outer_round = 1.0;
    for outer in [0.3, 0.5, 0.8, 0.9, 1.0, 1.2] {
        for inner in [0.0, 0.3, 1.6] {
            let mut p = p.clone();
            p.outer_round = outer;
            p.inner_round = inner;
            let before = rolidium_kernel::journal::crashes_caught();
            let mut d = d0.clone();
            let r = d.apply(Command::AddLink {
                kind: LinkKind::Shell(p),
                sources: vec![],
                name: String::new(),
            });
            let w = d
                .state()
                .links
                .first()
                .map(|l| l.warnings.clone())
                .unwrap_or_default();
            assert!(r.is_ok(), "outer {outer} inner {inner}: {r:?}");
            assert_eq!(
                rolidium_kernel::journal::crashes_caught(),
                before,
                "outer {outer} inner {inner}: Open CASCADE faulted: {w:?}"
            );
            if (outer - 1.0f64).abs() < 1e-9 {
                assert!(w.iter().any(|m| m.contains("equal to the wall")), "{w:?}");
            }
        }
    }
}

#[test]
fn pipes_round_close_holes_meet_into_one_wall_when_the_wall_is_thick_enough() {
    let base = holes_box();
    for (thickness, open) in [(2.0, true), (2.3, true), (2.5, true), (2.3, false)] {
        let (d0, id) = doc_with(base.clone());
        let mut p = ShellParams::new(id, thickness);
        p.side = ShellSide::Inwards;
        if open {
            p.open = vec![top_anchor(&base)];
        }
        let mut d = d0.clone();
        d.apply(Command::AddLink {
            kind: LinkKind::Shell(p),
            sources: vec![],
            name: String::new(),
        })
        .unwrap();
        let s = &d.body(id).unwrap().solid;
        let w = d
            .state()
            .links
            .first()
            .map(|l| l.warnings.clone())
            .unwrap_or_default();
        assert!(s.is_valid(), "wall {thickness}: valid solid");
        // the old way (the holes only cut through the walls of the plain box) leaves out the pipes: the new solid has the volume of them as well
        let plain = Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 30.0)).unwrap();
        let top = plain
            .faces()
            .find(|f| plain.face_info(*f).unwrap().normal.z > 0.9)
            .unwrap();
        let opened: Vec<_> = if open { vec![top] } else { vec![] };
        let mut old = plain.shell(&opened, thickness, true, false).unwrap().solid;
        for (cx, cy) in [(12.0, 10.0), (12.0, 30.0), (48.0, 10.0), (48.0, 30.0)] {
            for dx in [-4.75, 4.75] {
                let hole = Solid::cylinder(2.5, 30.0, DVec3::new(cx + dx, cy, 0.0), DVec3::Z).unwrap();
                old = old.boolean(&hole, rolidium_kernel::BooleanOp::Cut).unwrap().solid;
            }
        }
        let (vn, vo) = (s.volume().unwrap(), old.volume().unwrap());
        if thickness > 2.25 {
            // (that the walls are pipes goes to the log, not to the person: the volume says it)
            assert!(
                vn > vo + 3000.0,
                "wall {thickness}: the pipes round the holes are there: {vn} against {vo}; {w:?}"
            );
        }
    }
}

#[test]
fn a_wall_that_does_not_fit_says_the_largest_one_that_does() {
    let (mut d, b) = doc_with(Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap());
    let r = d.apply(Command::AddLink {
        kind: LinkKind::Shell(ShellParams::new(b, 15.0)),
        sources: vec![],
        name: String::new(),
    });
    let e = r
        .map(|_| ())
        .expect_err("15 mm walls do not fit a body 20 mm high")
        .to_string();
    assert!(
        e.contains("leaves no cavity") && e.contains("largest wall that does is about"),
        "{e}"
    );
    let n: f64 = e
        .split("about ")
        .nth(1)
        .unwrap()
        .split(" mm")
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!((n - 9.9).abs() < 1.2, "a little under half of 20 mm: {n}");
}

#[test]
fn a_round_that_does_not_fit_says_the_largest_and_with_fit_uses_it() {
    let base = holes_box();
    let (d0, id) = doc_with(base.clone());
    for (side, thickness, inner, outer) in [
        (ShellSide::Inwards, 2.0, 1.0, 0.0),
        (ShellSide::Outwards, 2.5, 0.0, 1.0),
    ] {
        for fit in [false, true] {
            let mut p = ShellParams::new(id, thickness);
            p.side = side;
            p.open = vec![top_anchor(&base)];
            p.inner_round = inner;
            p.outer_round = outer;
            p.round_fit = fit;
            let mut d = d0.clone();
            d.apply(Command::AddLink {
                kind: LinkKind::Shell(p),
                sources: vec![],
                name: String::new(),
            })
            .unwrap();
            let w = d
                .state()
                .links
                .first()
                .map(|l| l.warnings.clone())
                .unwrap_or_default();
            assert!(d.body(id).unwrap().solid.is_valid());
            let text = w.join(" | ");
            println!("{side:?} fit {fit}: {text}");
            if side == ShellSide::Inwards {
                if fit {
                    assert!(text.contains("instead of"), "{text}");
                } else {
                    assert!(text.contains("largest radius that works"), "{text}");
                }
            } else {
                // the wall that grows outwards is rounded all the way (it used to say: invalid solid)
                assert!(!text.contains("could not be rounded"), "{text}");
                let vol_unrounded = {
                    let mut q = ShellParams::new(id, thickness);
                    q.side = side;
                    q.open = vec![top_anchor(&base)];
                    let mut d2 = d0.clone();
                    d2.apply(Command::AddLink {
                        kind: LinkKind::Shell(q),
                        sources: vec![],
                        name: String::new(),
                    })
                    .unwrap();
                    d2.body(id).unwrap().solid.volume().unwrap()
                };
                assert!(
                    d.body(id).unwrap().solid.volume().unwrap() < vol_unrounded - 20.0,
                    "the outer edges are rounded: less material"
                );
            }
        }
    }
}

/// The top wall that was clicked is gone from the result: no flat face of the top at the height of the box is left but the ends of the pipes, and the inside is open from above.
#[test]
fn an_open_shell_has_an_opening_where_the_wall_was() {
    let base = holes_box();
    for thickness in [1.5, 2.3, 3.0] {
        let (mut d, id) = doc_with(base.clone());
        let mut p = ShellParams::new(id, thickness);
        p.side = ShellSide::Inwards;
        p.open = vec![top_anchor(&base)];
        d.apply(Command::AddLink {
            kind: LinkKind::Shell(p),
            sources: vec![],
            name: String::new(),
        })
        .unwrap();
        let s = &d.body(id).unwrap().solid;
        assert!(s.is_valid());
        // the preview (the trial of the link on the state before it) is the result: the same faces and the same volume
        let kind = d.state().links[0].kind.clone();
        let (trial, _) =
            rolidium_doc::trial_link(&doc_with(base.clone()).0.state().clone(), kind, None).unwrap();
        assert_eq!(
            trial.face_count(),
            s.face_count(),
            "wall {thickness}: the preview has the faces of the result"
        );
        assert!(
            (trial.volume().unwrap() - s.volume().unwrap()).abs() < 1e-6,
            "wall {thickness}: the preview has the volume of the result"
        );
        // a point in the middle of the opening just under the old top: empty; a point of the wall at the side: material
        assert!(
            !s.contains_point(DVec3::new(30.0, 20.0, 29.0)).unwrap(),
            "wall {thickness}: the opening is empty"
        );
        assert!(
            !s.contains_point(DVec3::new(30.0, 20.0, 15.0)).unwrap(),
            "wall {thickness}: the inside is empty"
        );
        assert!(
            s.contains_point(DVec3::new(30.0, 20.0, 0.5)).unwrap(),
            "wall {thickness}: the floor is there"
        );
        assert!(
            s.contains_point(DVec3::new(0.5, 20.0, 15.0)).unwrap(),
            "wall {thickness}: the side wall is there"
        );
        let mut tops = 0;
        for f in s.faces() {
            let i = s.face_info(f).unwrap();
            if i.kind == FaceKind::Plane && i.normal.dot(DVec3::Z) > 0.999 && i.origin.z > 29.9 {
                tops += 1;
                println!(
                    "wall {thickness}: top face area {:.1} centre {:?}",
                    i.area, i.origin
                );
            }
        }
        println!("wall {thickness}: {} faces, {tops} top faces", s.face_count());
    }
}

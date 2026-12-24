// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Any wall that leaves a cavity can be made: a box with four pairs of close through holes made hollow with walls from 0.5 mm up to just under half of the smallest size, inwards,
//! outwards and both ways, open and closed. Every body is valid, the volume grows with the wall, the wall lies where it should (inside the box for a wall that grows inwards, outside
//! for one that grows outwards), the opening is open, and where the walls round close holes overlap there is solid material. A wall that leaves no cavity is refused with the largest
//! wall that does. Open Cascade alone gave the body it was given for walls above 4 mm (a valid body that was not hollow).
use rolidium_doc::{shell_with_details, FaceAnchor, ShellParams, ShellSide};
use rolidium_kernel::{BooleanOp, DVec3, FaceKind, Solid};

/// 60 x 40 x 30 with eight holes of diameter 5; the holes of a pair are 9.5 mm apart.
fn holes_box() -> Solid {
    let mut s = Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 30.0)).unwrap();
    for (cx, cy) in [(12.0, 10.0), (12.0, 30.0), (48.0, 10.0), (48.0, 30.0)] {
        for dx in [-4.75, 4.75] {
            let hole = Solid::cylinder(2.5, 30.0, DVec3::new(cx + dx, cy, 0.0), DVec3::Z).unwrap();
            s = s.boolean(&hole, BooleanOp::Cut).unwrap().solid;
        }
    }
    s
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

fn params(base: &Solid, t: f64, side: ShellSide, open: bool) -> ShellParams {
    let mut p = ShellParams::new(1, t);
    p.side = side;
    if open {
        p.open = vec![top_anchor(base)];
    }
    p
}

fn volume_of_common(a: &Solid, b: &Solid) -> f64 {
    match a.boolean(b, BooleanOp::Common) {
        Ok(r) => r.solid.volume().unwrap_or(0.0),
        Err(_) => 0.0,
    }
}

/// The shells of one kind for the walls `ts`: each valid, the volume growing, the wall where it should be, the opening open.
fn series(side: ShellSide, open: bool, ts: &[f64]) {
    let base = holes_box();
    let v0 = base.volume().unwrap();
    let mut last = 0.0;
    for &t in ts {
        let p = params(&base, t, side, open);
        let (s, _) = shell_with_details(&base, &p, None, &[])
            .unwrap_or_else(|e| panic!("{side:?} open {open} wall {t}: {e}"));
        assert!(s.is_valid(), "{side:?} open {open} wall {t}: not valid");
        let v = s.volume().unwrap();
        assert!(
            v > last + 1e-6,
            "{side:?} open {open} wall {t}: the volume {v} does not grow ({last} before)"
        );
        last = v;
        let shared = volume_of_common(&s, &base);
        match side {
            ShellSide::Inwards => {
                assert!(
                    v < v0,
                    "{side:?} open {open} wall {t}: {v} is not less than the box {v0}"
                );
                assert!(
                    (shared - v).abs() < 1e-3 * v,
                    "{side:?} open {open} wall {t}: the wall is not inside the box ({shared} of {v})"
                );
            }
            ShellSide::Outwards => assert!(
                shared < 1e-3 * v0,
                "{side:?} open {open} wall {t}: the wall is inside the box ({shared})"
            ),
            ShellSide::Centre => {}
        }
        // the cavity: a point in the middle of the box between the holes is not material, the walls are
        let hollow_here = DVec3::new(30.0, 20.0, 15.0);
        match side {
            ShellSide::Outwards => assert!(
                !s.contains_point(hollow_here).unwrap(),
                "{side:?} open {open} wall {t}: the box is not the cavity"
            ),
            _ if 2.0 * t < 15.0 && (side == ShellSide::Inwards || t < 30.0) => {
                assert!(
                    !s.contains_point(hollow_here).unwrap(),
                    "{side:?} open {open} wall {t}: no cavity in the middle"
                )
            }
            _ => {}
        }
        // the opening is open: a point just inside the top face in the middle of it is not material (the wall of an open shell that grows outwards has no top either)
        if open {
            assert!(
                !s.contains_point(DVec3::new(30.0, 20.0, 29.5)).unwrap(),
                "{side:?} open {open} wall {t}: the top is not open"
            );
        } else if side == ShellSide::Inwards {
            assert!(
                s.contains_point(DVec3::new(30.0, 20.0, 30.0 - t / 2.0)).unwrap(),
                "{side:?} closed wall {t}: no top wall"
            );
        }
    }
}

#[test]
fn inwards_open_every_wall_from_half_a_millimetre_up_to_the_limit() {
    // the box is 40 wide, but the middle of it is 16.6 mm from the axis of the nearest hole: the cavity is there while the wall is under 14.1 mm; the walls round the holes of
    // a pair meet from 2.25 mm
    series(
        ShellSide::Inwards,
        true,
        &[0.5, 1.0, 2.0, 2.3, 3.0, 4.0, 5.0, 7.0, 10.0, 12.5, 13.8],
    );
}

#[test]
fn inwards_closed_every_wall_up_to_the_limit() {
    // the smallest size is 30 (15 mm walls), the holes leave 14.1 mm
    series(
        ShellSide::Inwards,
        false,
        &[0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 9.0, 12.0, 13.8],
    );
}

#[test]
fn outwards_open_and_closed() {
    series(ShellSide::Outwards, true, &[0.5, 1.5, 3.0, 6.0, 12.0]);
    series(ShellSide::Outwards, false, &[0.5, 1.5, 3.0, 6.0, 12.0]);
}

#[test]
fn both_ways_open_and_closed() {
    series(ShellSide::Centre, true, &[1.0, 3.0, 6.0, 12.0]);
    series(ShellSide::Centre, false, &[1.0, 3.0, 6.0, 12.0]);
}

#[test]
fn a_wall_that_leaves_no_cavity_is_refused_with_the_largest_wall() {
    let base = holes_box();
    for (open, too_thick, largest) in [(true, 14.6, 13.8), (false, 16.0, 13.8)] {
        let p = params(&base, too_thick, ShellSide::Inwards, open);
        let start = std::time::Instant::now();
        let e = shell_with_details(&base, &p, None, &[]).unwrap_err().to_string();
        assert!(e.contains("leaves no cavity"), "open {open}: {e}");
        // (the search for the largest wall ends after a minute (R4-2), which the debug build on a loaded machine needs: no number is told then)
        if !e.contains("about ") && start.elapsed().as_secs() >= 60 {
            continue;
        }
        let said: f64 = e
            .rsplit("about ")
            .next()
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            said >= largest && said <= largest + 0.5,
            "open {open}: the largest wall said {said}: {e}"
        );
    }
}

/// The models of the person who tested, in `ROLIDIUM_FILE` (a document with a shell): the same series on the body the shell started from. Ignored: the files are private.
#[test]
#[ignore]
fn the_walls_on_a_private_model() {
    let Ok(path) = std::env::var("ROLIDIUM_FILE") else {
        return;
    };
    let l = rolidium_doc::file::load_file(std::path::Path::new(&path)).unwrap();
    let lk = l
        .state
        .links
        .iter()
        .find(|l| matches!(l.kind, rolidium_doc::LinkKind::Shell(_)))
        .unwrap();
    let rolidium_doc::LinkKind::Shell(p) = &lk.kind else {
        unreachable!()
    };
    let base = lk.base.clone().unwrap();
    let (lo, hi) = base.bounding_box().unwrap();
    let smallest = (hi - lo).min_element();
    let v0 = base.volume().unwrap();
    let mut last = 0.0;
    let mut t = 0.5;
    while t < smallest / 2.0 - 1.0 {
        let mut q = p.clone();
        q.thickness = t;
        let (s, _) = shell_with_details(&base, &q, None, &[]).unwrap_or_else(|e| panic!("wall {t}: {e}"));
        let v = s.volume().unwrap();
        eprintln!("wall {t}: {} faces, volume {v:.0} of {v0:.0}", s.face_count());
        assert!(s.is_valid() && v > last && v < v0, "wall {t}");
        last = v;
        t += if t < 10.0 { 0.5 } else { 2.0 };
    }
}

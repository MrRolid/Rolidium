// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The exact thread (R4-2, variant b) of docs/design/thread-cuts.md): its faces, its volume against the exact one, and the cuts that fail on the approximate thread because the tool lies on
//! the radius of its crests or roots. `cargo test --release -p rolidium-kernel --test exact_thread -- --ignored --nocapture` prints the comparison with the thread of today.

use rolidium_kernel::{
    BooleanOp, DVec3, FaceKind, HelixDef, LoftInput, Path, PathSource, Profile, ProfileSegment, Solid,
    SweepOptions,
};

fn helix(pitch: f64, turns: f64, right: bool) -> HelixDef {
    HelixDef {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        x_dir: DVec3::X,
        radius: 1.0,
        pitch,
        turns,
        right,
        start_deg: 0.0,
        cone_deg: 0.0,
    }
}

/// A trapezoid tooth from the radius `root` to `crest`, `foot` wide at the root and `top` at the crest, its middle at the height 0.
fn tooth(root: f64, crest: f64, foot: f64, top: f64) -> Vec<[f64; 2]> {
    vec![
        [root, -foot / 2.0],
        [crest, -top / 2.0],
        [crest, top / 2.0],
        [root, foot / 2.0],
    ]
}

/// The volume of a polygon carried round the axis (Guldin: the turn times the integral of r over the area).
fn exact_volume(p: &[[f64; 2]], turns: f64) -> f64 {
    let mut moment = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let c = a[0] * b[1] - b[0] * a[1];
        moment += c * (a[0] + b[0]) / 6.0;
    }
    moment.abs() * turns * std::f64::consts::TAU
}

fn faces(s: &Solid, kind: FaceKind) -> usize {
    s.faces()
        .filter(|f| s.face_info(*f).unwrap().kind == kind)
        .count()
}

#[test]
fn the_tooth_has_real_cylinders_and_the_exact_volume() {
    for right in [true, false] {
        for turns in [0.4, 1.0, 5.0, 7.3] {
            let p = tooth(8.0, 9.5, 2.4, 0.4);
            let s = Solid::exact_thread(&helix(3.0, turns, right), &p).unwrap();
            let chunks = (turns * 2.0_f64).ceil() as usize;
            assert_eq!(s.face_count(), 4 * chunks + 2, "right {right}, turns {turns}");
            assert_eq!(faces(&s, FaceKind::Cylinder), 2 * chunks);
            assert_eq!(faces(&s, FaceKind::Plane), 2);
            let (v, want) = (s.volume().unwrap(), exact_volume(&p, turns));
            assert!(
                (v - want).abs() < 1e-6 * want,
                "right {right}, turns {turns}: {v} against {want}"
            );
            assert_eq!(s.mesh_gaps().unwrap(), 0);
        }
    }
    // turns that touch are refused
    assert!(Solid::exact_thread(&helix(3.0, 4.0, true), &tooth(8.0, 9.5, 3.0, 0.4)).is_err());
}

/// The rod of the core with the tooth, and the tooth alone.
fn threaded_rod(turns: f64, right: bool) -> (Solid, f64) {
    let p = tooth(8.0, 9.5, 2.4, 0.4);
    let core = Solid::cylinder(8.0, 3.0 * turns + 8.0, DVec3::new(0.0, 0.0, -4.0), DVec3::Z).unwrap();
    let t = Solid::exact_thread(&helix(3.0, turns, right), &p).unwrap();
    let v = core.volume().unwrap() + exact_volume(&p, turns);
    (core.boolean(&t, BooleanOp::Fuse).unwrap().solid, v)
}

#[test]
fn a_tooth_flush_with_the_core_joins_it() {
    for right in [true, false] {
        let (rod, want) = threaded_rod(5.0, right);
        let v = rod.volume().unwrap();
        assert!(
            (v - want).abs() < 1e-5 * want,
            "right {right}: {v} against {want}"
        );
    }
}

/// The cuts of the study that fail on the approximate thread: the tool lies on the radius of the crests or of the roots.
#[test]
fn a_tube_on_the_crests_and_on_the_roots_cuts_the_thread() {
    let (rod, v) = threaded_rod(5.0, true);
    let long = 3.0 * 5.0 + 8.0;
    let pi = std::f64::consts::PI;
    let tube = |r: f64, z0: f64, h: f64| {
        let at = |z: f64| DVec3::new(0.0, 0.0, z);
        Solid::cylinder(14.0, h, at(z0), DVec3::Z)
            .unwrap()
            .boolean(
                &Solid::cylinder(r, h + 2.0, at(z0 - 1.0), DVec3::Z).unwrap(),
                BooleanOp::Cut,
            )
            .unwrap()
            .solid
    };
    // the whole thread taken off on its roots leaves the core
    let core = rod
        .boolean(&tube(8.0, -5.0, long + 2.0), BooleanOp::Cut)
        .unwrap()
        .solid;
    let want = pi * 64.0 * long;
    assert!(
        (core.volume().unwrap() - want).abs() < 1e-5 * want,
        "{} against {want}",
        core.volume().unwrap()
    );
    // a drill of the size of the crests through the upper half, and one of the size of the roots
    let above = |r: f64| Solid::cylinder(r, 20.0, DVec3::new(0.0, 0.0, 7.5), DVec3::Z).unwrap();
    for r in [9.5, 8.0] {
        let cut = rod.boolean(&above(r), BooleanOp::Cut).unwrap().solid;
        let common = rod.boolean(&above(r), BooleanOp::Common).unwrap().solid;
        let (a, b) = (cut.volume().unwrap(), common.volume().unwrap());
        assert!((a + b - v).abs() < 1e-5 * v, "radius {r}: {a} and {b} of {v}");
        if r == 8.0 {
            let want = pi * 64.0 * (long - 11.5);
            assert!((b - want).abs() < 1e-5 * want, "radius {r}: {b} against {want}");
        }
    }
}

/// A thread inside a tube: the tooth stands on the bore, or its groove is cut into the bore; both with their base exactly on it.
#[test]
fn a_thread_inside_a_tube_is_added_to_the_bore_or_cut_into_it() {
    let long = 20.0;
    let at = |z: f64| DVec3::new(0.0, 0.0, z);
    let tube = Solid::cylinder(14.0, long, at(0.0), DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(10.0, long + 2.0, at(-1.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    let v = tube.volume().unwrap();
    for right in [true, false] {
        let h = HelixDef {
            origin: at(4.0),
            start_deg: 30.0,
            ..helix(2.5, 4.5, right)
        };
        for (crest, op, sign) in [(8.8, BooleanOp::Fuse, 1.0), (11.2, BooleanOp::Cut, -1.0)] {
            let p = tooth(10.0, crest, 2.0, 0.4);
            let t = Solid::exact_thread(&h, &p).unwrap();
            let made = tube.boolean(&t, op).unwrap().solid;
            let want = v + sign * exact_volume(&p, 4.5);
            assert!(
                (made.volume().unwrap() - want).abs() < 1e-5 * want,
                "right {right}, crest {crest}: {} against {want}",
                made.volume().unwrap()
            );
            // a drill of the size of the bore takes the teeth and nothing else, and does nothing to a groove
            let drill = Solid::cylinder(10.0, long + 2.0, at(-1.0), DVec3::Z).unwrap();
            if sign > 0.0 {
                let bored = made.boolean(&drill, BooleanOp::Cut).unwrap().solid;
                assert!(
                    (bored.volume().unwrap() - v).abs() < 1e-5 * v,
                    "right {right}: {} against {v}",
                    bored.volume().unwrap()
                );
            }
        }
    }
}

/// On a cone the crests and the roots lie on real cones, and the tooth joins a core with the same cone.
#[test]
fn a_thread_on_a_cone_lies_on_real_cones() {
    for (right, cone) in [(true, 1.79), (false, -1.79), (true, 10.0)] {
        let k = f64::to_radians(cone).tan();
        let (root, high, half) = (12.0, 1.0, 0.9);
        // the sides on the crest and on the root run along the cone
        let p = vec![
            [root - k * half, -half],
            [root + high - k * 0.2, -0.2],
            [root + high + k * 0.2, 0.2],
            [root + k * half, half],
        ];
        let turns = 5.0;
        let h = HelixDef {
            cone_deg: cone,
            ..helix(2.0, turns, right)
        };
        let t = Solid::exact_thread(&h, &p).unwrap();
        assert_eq!(faces(&t, FaceKind::Cone), 20, "cone {cone}");
        // the tooth moves away from the axis as it rises: on average by half of what the cone opens
        let area = high * (2.0 * half + 0.4) / 2.0;
        let want = exact_volume(&p, turns) + area * turns * std::f64::consts::TAU * k * 2.0 * turns / 2.0;
        let v = t.volume().unwrap();
        assert!((v - want).abs() < 1e-6 * want, "cone {cone}: {v} against {want}");
        let (z0, long) = (-2.0, 2.0 * turns + 4.0);
        let core = Solid::from_cone(
            root + k * z0,
            root + k * (z0 + long),
            long,
            DVec3::new(0.0, 0.0, z0),
            DVec3::Z,
        )
        .unwrap();
        let rod = core.boolean(&t, BooleanOp::Fuse).unwrap().solid;
        let whole = core.volume().unwrap() + want;
        assert!(
            (rod.volume().unwrap() - whole).abs() < 1e-5 * whole,
            "cone {cone}: {} against {whole}",
            rod.volume().unwrap()
        );
    }
}

/// A thread that runs out over the ends of the rod and is cut off flat there.
#[test]
fn a_thread_cut_off_at_the_ends_of_the_rod() {
    let p = tooth(8.0, 9.5, 2.4, 0.4);
    for right in [true, false] {
        let t = Solid::exact_thread(
            &HelixDef {
                origin: DVec3::new(0.0, 0.0, -4.0),
                ..helix(3.0, 8.0, right)
            },
            &p,
        )
        .unwrap();
        // (the part between the two ends of the rod: the volume of a whole number of turns of 3 mm)
        let slab = Solid::cylinder(20.0, 15.0, DVec3::ZERO, DVec3::Z).unwrap();
        let inside = t.boolean(&slab, BooleanOp::Common).unwrap().solid;
        let core = Solid::cylinder(8.0, 15.0, DVec3::ZERO, DVec3::Z).unwrap();
        let rod = core.boolean(&inside, BooleanOp::Fuse).unwrap().solid;
        let want = core.volume().unwrap() + exact_volume(&p, 5.0);
        assert!(
            (rod.volume().unwrap() - want).abs() < 1e-5 * want,
            "right {right}: {} against {want}",
            rod.volume().unwrap()
        );
        assert_eq!(rod.mesh_gaps().unwrap(), 0);
    }
}

/// The thread of today: the same tooth swept along a helix as a pipe, its base `into` mm in the core.
fn approximate(turns: f64, into: f64) -> Option<Solid> {
    let mut p = tooth(8.0, 9.5, 2.4, 0.4);
    p[0][0] -= into;
    p[3][0] -= into;
    let seg = (0..4)
        .map(|i| ProfileSegment::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    let path = Path::build(PathSource::Helix(HelixDef {
        radius: 8.0,
        ..helix(3.0, turns, true)
    }))
    .ok()?;
    let profile = Profile { loops: vec![seg] };
    let t = Solid::sweep(
        &LoftInput::Profile {
            profile: &profile,
            origin: DVec3::ZERO,
            normal: DVec3::NEG_Y,
            x_dir: DVec3::X,
        },
        &path,
        &SweepOptions::default(),
    )
    .ok()?
    .solid;
    let core = Solid::cylinder(8.0, 3.0 * turns + 8.0, DVec3::new(0.0, 0.0, -4.0), DVec3::Z).unwrap();
    core.boolean(&t, BooleanOp::Fuse).ok().map(|r| r.solid)
}

/// Prints for both threads the time to make them and what cuts and merges with rings and rods of many radii do: `ok` when the cut and the common part make the whole.
#[test]
#[ignore = "a comparison that prints"]
fn the_exact_thread_against_the_thread_of_today() {
    for turns in [2.0, 5.0, 12.0] {
        let t = std::time::Instant::now();
        let (exact, _) = threaded_rod(turns, true);
        let te = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let today = approximate(turns, 0.05);
        let tt = t.elapsed().as_secs_f64();
        println!(
            "{turns} turns: exact {} faces in {te:.2} s, today {:?} faces in {tt:.2} s",
            exact.face_count(),
            today.as_ref().map(|s| s.face_count())
        );
        let mut sums = [[0usize; 2]; 2];
        for (which, body) in [Some(&exact), today.as_ref()].into_iter().enumerate() {
            let Some(body) = body else { continue };
            let v = body.volume().unwrap();
            for r in [6.0, 7.999, 8.0, 8.001, 8.7, 9.499, 9.5, 9.501, 11.0] {
                for (name, z0, h) in [
                    ("through", -5.0, 3.0 * turns + 10.0),
                    ("from the middle", 1.5 * turns, 60.0),
                    ("between the ends", 2.0, 3.0 * turns - 4.0),
                ] {
                    let tool = Solid::cylinder(r, h, DVec3::new(0.0, 0.0, z0), DVec3::Z).unwrap();
                    let t = std::time::Instant::now();
                    let common = body
                        .boolean(&tool, BooleanOp::Common)
                        .map(|x| x.solid.volume().unwrap());
                    let cut = body
                        .boolean_pieces(&tool, BooleanOp::Cut)
                        .map(|x| x.iter().map(|s| s.volume().unwrap()).sum::<f64>());
                    // (a tool that holds the whole body leaves nothing: right as well)
                    let whole = r > 9.4999 && name == "through";
                    let good = match (&common, &cut) {
                        (Ok(a), Ok(b)) => (a + b - v).abs() < 1e-4 * v,
                        (Ok(a), Err(_)) if whole => (a - v).abs() < 1e-4 * v,
                        _ => false,
                    };
                    sums[which][usize::from(good)] += 1;
                    if !good || t.elapsed().as_secs_f64() > 5.0 {
                        println!(
                            "  {} r {r} {name}: {} common {common:?} cut {cut:?} of {v:.3}, {:.1} s",
                            ["exact", "today"][which],
                            if good { "ok" } else { "FAIL" },
                            t.elapsed().as_secs_f64()
                        );
                    }
                }
            }
        }
        println!(
            "  exact: {} ok, {} fail; today: {} ok, {} fail",
            sums[0][1], sums[0][0], sums[1][1], sums[1][0]
        );
    }
}

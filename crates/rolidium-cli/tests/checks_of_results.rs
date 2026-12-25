// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The checks of shells, rounds and cuts of R4-2 let the right results through, and what they are there for stays refused (the cases the review of R4-2 found).

use rolidium_cli::Runner;

fn run(lines: &str) -> Result<Runner, String> {
    let mut r = Runner::new();
    for l in lines.lines().map(str::trim).filter(|l| !l.is_empty()) {
        r.run_line(l).map_err(|e| format!("{l}: {e}"))?;
    }
    Ok(r)
}

fn volume(r: &Runner) -> f64 {
    r.doc.bodies().iter().map(|b| b.solid.volume().unwrap()).sum()
}

#[track_caller]
fn makes(lines: &str, want: f64) -> Runner {
    let r = run(lines).unwrap();
    let v = volume(&r);
    assert!((v - want).abs() < 1e-3, "{v} against {want}");
    r
}

/// The wall behind a slanted face of the cavity runs into the plane of the opening: there is no wall beyond it.
#[test]
fn a_shell_open_beside_a_chamfer_keeps_its_wall() {
    let two = |c: f64| {
        format!("box 40 40 20\nchamfer {c} near 20 0 20\nchamfer {c} near 20 40 20\nshell 2 open z+")
    };
    makes(&two(2.5), 8820.823);
    makes(&two(1.5), 8777.177);
}

/// A small round in an inner corner is no detail that the cavity may leave out: it adds to the outside of the body.
#[test]
fn a_shell_never_takes_a_round_off_the_outside() {
    let body = "box 40 40 40\nbox 40 40 40\nmove 20 0 20 body 2\ncombine cut 1 2\nround 1.5 near 20 20 20\nround 1.5 near 40 20 20\nround 1.5 near 20 20 40\nround 1.5 near 0 20 40";
    let before = run(body).unwrap();
    // the material in the inner corner, where the round is
    let corner = rolidium_kernel::DVec3::new(20.2, 20.0, 20.2);
    assert!(before.doc.bodies()[0].solid.contains_point(corner).unwrap());
    if let Ok(after) = run(&format!("{body}\nshell 2 open z-")) {
        assert!(
            after.doc.bodies()[0].solid.contains_point(corner).unwrap(),
            "the round is gone from the outside"
        );
    }
}

/// The same with rounds much smaller than the wall: the material that they add is a sliver, and it was lost without a word (a shell that is refused is right too).
#[test]
fn a_shell_keeps_the_smallest_round_of_an_inner_corner() {
    for (a, r, t, open) in [
        (100.0, 1.0, 8.0, ""),
        (40.0, 0.25, 2.0, ""),
        (40.0, 0.35, 2.0, " open z-"),
        (100.0, 1.0, 5.0, " open z-"),
    ] {
        let h = a / 2.0;
        let body = format!("box {a} {a} {a}\nbox {a} {a} {a}\nmove {h} 0 {h} body 2\ncombine cut 1 2\nround {r} near {h} {h} {h}\nround {r} near {a} {h} {h}");
        let corner = rolidium_kernel::DVec3::new(h + 0.1 * r, h, h + 0.1 * r);
        assert!(run(&body).unwrap().doc.bodies()[0]
            .solid
            .contains_point(corner)
            .unwrap());
        if let Ok(after) = run(&format!("{body}\nshell {t}{open}")) {
            assert!(
                after.doc.bodies()[0].solid.contains_point(corner).unwrap(),
                "{a} {r} {t}{open}: the round is gone from the outside"
            );
        }
    }
    // the outer edge alone: the shell is made, and its outside is that of the body
    let r = run("box 40 40 20\nround 1 near 40 0 10\nround 1 near 0 0 10\nshell 2 open z+").unwrap();
    let outside = 40.0 * 40.0 - 2.0 * (1.0 - std::f64::consts::FRAC_PI_4);
    assert!(
        (volume(&r) - (outside * 20.0 - 36.0 * 36.0 * 18.0)).abs() < 1e-2,
        "{}",
        volume(&r)
    );
}

/// Half a wall each way of a body that is hollow already: the inner half has no room.
#[test]
fn a_shell_both_ways_without_a_wall_is_refused() {
    let r = run("box 26 25.5 8\nshell 2 open x-\nshell 2 both");
    assert!(r.is_err(), "a body of {} mm3 was made", volume(&r.unwrap()));
    makes(
        "box 30 30 20\nshell 2 both",
        32.0 * 32.0 * 22.0 - 28.0 * 28.0 * 18.0,
    );
}

/// A hole beside the middle of a part of an interrupted edge is no hollow that the round opens; a cavity behind the end of the part is one.
#[test]
fn a_round_beside_a_hole_is_made_and_one_that_opens_a_cavity_is_not() {
    let slot = "box 80 40 20\nbox 10 60 4\nmove 35 -1 17 body 2\ncombine cut 1 2";
    for x in ["5", "17.5", "28.5"] {
        let r = run(&format!(
            "{slot}\ncylinder 2 30 at {x} 4 -5 axis z\ncombine cut 1 2\nround 5 near 5 0 20 near 75 0 20"
        ))
        .unwrap();
        // the same round made before the cuts
        let first = run(&format!("box 80 40 20\nround 5 near 5 0 20\nbox 10 60 4\nmove 35 -1 17 body 2\ncombine cut 1 2\ncylinder 2 30 at {x} 4 -5 axis z\ncombine cut 1 2")).unwrap();
        assert!(
            (volume(&r) - volume(&first)).abs() < 1e-3,
            "hole at {x}: {} against {}",
            volume(&r),
            volume(&first)
        );
    }
    let cavity = "box 80 40 20\nbox 6 6 6\nmove 3 1.2 12.8 body 2\ncombine cut 1 2\nbox 10 60 4\nmove 35 -1 17 body 2\ncombine cut 1 2";
    assert!(
        run(&format!("{cavity}\nround 7 near 15 0 20 near 75 0 20")).is_err(),
        "the round opened the cavity"
    );
    assert!(run(&format!("{cavity}\nround 3 near 15 0 20 near 75 0 20")).is_ok());
}

/// A pocket behind a piece of the edge only, or a cavity with a vent: the round would make a window in the wall. A row of holes along the edge is no such thing.
#[test]
fn a_round_makes_no_window_and_is_not_stopped_by_a_row_of_holes() {
    let slot = "box 10 60 4\nmove 35 -1 17 body 2\ncombine cut 1 2";
    let pocket = format!("box 80 40 20\nbox 8 6 18.8\nmove 2 1.2 0 body 2\ncombine cut 1 2\n{slot}\nround 7 near 15 0 20 near 75 0 20");
    assert!(run(&pocket).is_err(), "a window to the pocket");
    let vent = format!("box 80 40 20\nbox 6 6 6\nmove 3 1.2 12.8 body 2\ncombine cut 1 2\ncylinder 0.5 20 at 6 5 -5 axis z\ncombine cut 1 2\n{slot}\nround 7 near 15 0 20 near 75 0 20");
    assert!(run(&vent).is_err(), "a window to the cavity with a vent");
    let holes: String = [3.5, 17.5, 31.5]
        .map(|x| format!("\ncylinder 2 30 at {x} 4 -5 axis z\ncombine cut 1 2"))
        .concat();
    let r = run(&format!(
        "box 80 40 20\n{slot}{holes}\nround 5 near 1 0 20 near 75 0 20"
    ))
    .unwrap();
    assert!((volume(&r) - 61675.477).abs() < 1e-2, "{}", volume(&r));
}

/// A pull that leaves the body as it was is no success: the kernel gave the body back for a side of a prism pulled past the hole in it.
#[test]
fn a_pull_that_changes_nothing_is_no_success() {
    let mut r = run("cylinder 14 25 at 9 -1.5 12.5 axis x\n\
         hole points 9.41 0.76 19.14 face #2 through diameter 7.736 body 1\n\
         chamfer 6.5 edges 2 body 1\n\
         cylinder 8 17 at 0 1 7 axis y\n\
         pull #2 9.5 auto body 2\n\
         pull #1 -2 auto body 2\n\
         sketch #2 body 1\n\
         polygon sides 3 radius 4 center 10.5 -5\n\
         pull-region 0 19 auto\n\
         sketch #1 body 3\n\
         rounded-rect width 4.477 height 7 radius 1 center 1 5.5\n\
         pull-region 0 10.204 auto\n\
         hole points 50.52 13.09 -4.67 face #1 through diameter 1.5 body 3\n\
         chamfer 1.5 edges 10 body 3\n\
         pull #2 -2 auto body 1")
    .unwrap();
    let before = r.doc.bodies()[2].solid.volume().unwrap();
    let made = r.run_line("pull #2 -3 auto body 3");
    let after = r.doc.bodies()[2].solid.volume().unwrap();
    assert_eq!(
        made.is_ok(),
        (after - before).abs() > 1.0,
        "{before} -> {after}: {made:?}"
    );
}

/// The command line says that Combine divided the body.
#[test]
fn a_cut_by_combine_that_divides_a_body_is_told() {
    let mut r = run("box 60 20 20\nbox 5 40 40\nmove 10 -5 -5 body 2").unwrap();
    let said = r.log.len();
    r.run_line("combine cut 1 2").unwrap();
    let told = r.log[said..].join("\n");
    assert!(told.contains("divided Box into 2"), "{told}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A thin part after a cut in a script and for the MCP (R3-3): the generic column of R3-2 (its lower wall 0.01 mm off the axis) cut by a circle of the radius
//! of the wall on the axis. Without `repair` the cut is made and the answer says that it left a part 0.01 mm thin and how to make it without; with `repair`
//! the faces are repaired and the cut made again in its place, one step of Undo.

use std::f64::consts::PI;

const COLUMN: &str = "cylinder 20 30 at 0.01 0 0\ncylinder 17 7 at 0 0 29\ncylinder 20 25 at 0 0 35\ncombine merge 1 2 3\ncylinder 8 70 at 0 0 -5\ncombine cut 1 2\n";

#[test]
fn a_thin_part_is_said_and_repair_makes_the_cut_without_it() {
    let want = PI * (400.0 - 64.0) * 20.0;

    let mut r = rolidium_cli::Runner::new();
    r.quiet = true;
    r.run_script(COLUMN).unwrap();
    r.run_script("sketch xy 60\ncircle 0 0 40\npull-region 0 -40 cut\n")
        .unwrap();
    let log = r.log.join("\n");
    assert!(
        log.contains("The operation left a part 0.0100 mm thin in")
            && log.contains("give `repair` to repair the faces and make the step again"),
        "{log}"
    );
    let v = r.doc.bodies()[0].solid.volume().unwrap();
    assert!(v - want > 1.0, "the sliver stays: {v}");

    let mut r = rolidium_cli::Runner::new();
    r.quiet = true;
    r.run_script(COLUMN).unwrap();
    r.run_script("sketch xy 60\ncircle 0 0 40\n").unwrap();
    let depth = r.doc.undo_depth();
    r.run_script("pull-region 0 -40 cut repair\n").unwrap();
    assert_eq!(r.doc.undo_depth(), depth + 1, "one step of Undo");
    let v: Vec<f64> = r.doc.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert!(
        v.len() == 1 && (v[0] - want).abs() < 1e-6 * want,
        "{v:?} vs {want}"
    );
    assert!(r.log.join("\n").contains("were repaired"), "{:?}", r.log);
}

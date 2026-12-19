// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `repair_faces` of the MCP and of scripts, and the word `repair` of a pull (R3-2), on a generic column whose lower wall is a cylinder 0.01 mm off the axis of
//! the upper wall and of the bore. The failure of the cut that offers the repair is made by the test switch `ROLIDIUM_TEST_NEAR_FACES_FAIL` (the generic column
//! makes the kernel leave a sliver rather than fail); the repair and the cut after it are the real ones.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::time::Duration;

/// The column; `bore` is the number of the bore body (the server keeps the numbers of bodies, a script numbers them by their place).
fn column(bore: u32) -> String {
    format!("cylinder 20 30 at 0.01 0 0\ncylinder 17 7 at 0 0 29\ncylinder 20 25 at 0 0 35\ncombine merge 1 2 3\ncylinder 8 70 at 0 0 -5\ncombine cut 1 {bore}\n")
}

fn call(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    match s.call_tool(tool, &args) {
        Ok(r) => (r.is_error, r.text),
        Err(e) => (true, e),
    }
}

#[test]
fn repair_faces_by_the_mcp_and_the_word_repair_of_a_pull() {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    s.runner.run_script(&column(4)).unwrap();
    let v0 = s.runner.doc.bodies()[0].solid.volume().unwrap();
    // a tolerance smaller than the faces are apart: nothing to repair
    let (e, t) = call(&mut s, "repair_faces", json!({"tolerance": 0.005}));
    assert!(
        e && t.contains("Nothing to repair") && t.contains("within 0.005 mm"),
        "{t}"
    );
    let (e, t) = call(&mut s, "repair_faces", json!({"body": 1}));
    assert!(
        !e && t.contains("were repaired: 1 put on the surface") && t.contains("0.0100 mm"),
        "{t}"
    );
    let v1 = s.runner.doc.bodies()[0].solid.volume().unwrap();
    assert!((v1 - v0).abs() <= 2.0 * PI * 20.0 * 30.0 * 0.01, "{v0} -> {v1}");
    let (e, t) = call(&mut s, "repair_faces", json!({}));
    assert!(e && t.contains("Nothing to repair"), "{t}");

    // a cut that fails on the faces: refused with the advice of `repair`; with it the faces are repaired and the cut is made, in one step
    std::env::set_var("ROLIDIUM_TEST_NEAR_FACES_FAIL", "1");
    let mut r = rolidium_cli::Runner::new();
    r.quiet = true;
    r.run_script(&column(2)).unwrap();
    r.run_script("sketch xy 60\ncircle 0 0 40\n").unwrap();
    let e = r.run_script("pull-region 0 -40 cut").unwrap_err().to_string();
    assert!(
        e.contains("nearly coincide") && e.contains("give `repair`"),
        "{e}"
    );
    let depth = r.doc.undo_depth();
    r.run_script("pull-region 0 -40 cut repair").unwrap();
    assert_eq!(r.doc.undo_depth(), depth + 1, "one step of Undo");
    let v: Vec<f64> = r.doc.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    let want = PI * (400.0 - 64.0) * 20.0;
    assert!(
        v.len() == 1 && (v[0] - want).abs() < 1e-6 * want,
        "{v:?} vs {want}"
    );
    std::env::remove_var("ROLIDIUM_TEST_NEAR_FACES_FAIL");
}

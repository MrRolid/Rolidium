// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The advice after a calculation that failed on a body with faces made along a helix (D176): a thread cut by the same thread (every face lies on a face of the other)
//! cannot be calculated reliably; the message says why and advises to make the thread as the last operation or to change a size a little. A refusal of what was asked
//! (bodies that only touch) and a failure between plain bodies get no such advice, although a thread is in the document.
use rolidium_cli::Runner;

/// Two threads made along the same helix: bodies 1 and 2, the same shape in the same place.
const TWO_THREADS: &str = "helix radius 10 pitch 3 height 21 at 0 0 4
sketch xz 0
line 9.5 3.2 11.2 4
line 11.2 4 9.5 4.8
line 9.5 4.8 9.5 3.2
sweep 0 curve 1 new
sketch xz 0
line 9.5 3.2 11.2 4
line 11.2 4 9.5 4.8
line 9.5 4.8 9.5 3.2
sweep 0 curve 1 new";

/// The two tests one after another: the cancel that ends the other ways of a calculation when their time is up is one for the whole process, so on a busy machine one test would cancel the other.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn runner() -> Runner {
    let mut r = Runner::new();
    r.quiet = true;
    r.run_script(TWO_THREADS).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.doc.bodies().len(), 2);
    r
}

#[test]
fn a_calculation_that_fails_on_a_thread_says_so_and_gives_the_advice() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = runner();
    let before: Vec<f64> = r.doc.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    let e = r.run_line("combine cut 1 2").unwrap_err();
    assert!(e.contains("faces made along a helix"), "{e}");
    assert!(e.contains("make the thread as the last operation"), "{e}");
    // the reason of the calculation comes first, the advice after it
    assert!(
        e.find("faces made along a helix") > e.find("so nothing was changed"),
        "{e}"
    );
    let after: Vec<f64> = r.doc.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
    assert_eq!(before, after, "nothing changed");
}

#[test]
fn a_refusal_of_what_was_asked_gets_no_advice_of_a_helix() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = runner();
    // two cylinders end to end beside the threads
    r.run_line("cylinder 5 10 at 30 0 0").unwrap();
    r.run_line("cylinder 5 10 at 30 0 10").unwrap();
    let e = r.run_line("combine cut 3 4").unwrap_err();
    assert!(e.contains("only touch"), "{e}");
    assert!(!e.contains("helix"), "{e}");
    // two plain bodies whose calculation cannot be trusted (one box on another of the same size) get no advice of a helix either: the threads are not in it
    r.run_line("box 10 10 10").unwrap();
    r.run_line("box 10 10 10").unwrap();
    let e = r.run_line("combine cut 5 6").unwrap_err();
    assert!(!e.contains("helix"), "{e}");
}

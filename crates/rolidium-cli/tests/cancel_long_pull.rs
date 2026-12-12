// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A pull of a face that the kernel cannot finish in reasonable time is cancelled within two seconds and leaves the document as it was (D177).
//! A tube with a thread inside and a round on its outer top edge: pulling the top face down 12 mm moves the round with it, and the removal of the round
//! (the defeaturing of the kernel) runs for minutes on the faces of the thread without looking at the cancel flag. Before, Cancel took effect only when
//! that calculation ended; now it runs on a copy of the body on its own thread, and the cancel answers at once.
use rolidium_cli::Runner;
use std::time::{Duration, Instant};

const THREADED_TUBE: &str = "cylinder 20 30
cylinder 8 30 at 0 0 0
combine cut 1 2
helix radius 8 pitch 2.5 height 33 at 0 0 0
sketch xz 0
line 8.6 0.3 7.2 1.0
line 7.2 1.0 8.6 1.7
line 8.6 1.7 8.6 0.3
sweep 0 curve 1 new
combine merge 1 2
round 1 near 20 0 30";

#[test]
fn a_long_pull_of_a_face_is_cancelled_within_two_seconds_and_the_document_is_unchanged() {
    let mut r = Runner::new();
    r.quiet = true;
    r.run_script(THREADED_TUBE).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.doc.bodies().len(), 1);
    let volume = r.doc.bodies()[0].solid.volume().unwrap();
    let faces = r.doc.bodies()[0].solid.face_count();
    let undo = r.doc.undo_depth();

    rolidium_kernel::reset_cancel();
    rolidium_kernel::job_begin();
    let started = Instant::now();
    let job = std::thread::spawn(move || {
        let res = r.run_line("pull top -12");
        (r, res, Instant::now())
    });
    // the pull is well into the removal of the round (it takes minutes without a cancel)
    std::thread::sleep(Duration::from_secs(4));
    assert!(
        !job.is_finished(),
        "the pull should still be running after 4 s (it takes minutes)"
    );
    let asked = Instant::now();
    rolidium_kernel::request_cancel();
    let (mut r, res, ended) = job.join().unwrap();
    let took = ended.duration_since(asked);
    eprintln!(
        "cancelled {:.2} s after the cancel, {:.1} s after the start",
        took.as_secs_f64(),
        ended.duration_since(started).as_secs_f64()
    );
    let e = res.expect_err("a cancelled pull is an error");
    assert!(e.to_lowercase().contains("cancel"), "{e}");
    assert!(took < Duration::from_secs(2), "the cancel took {took:?}");

    // the document is as it was, and the kernel takes the next job at once
    rolidium_kernel::reset_cancel();
    assert_eq!(r.doc.bodies().len(), 1);
    assert_eq!(r.doc.undo_depth(), undo);
    assert_eq!(r.doc.bodies()[0].solid.face_count(), faces);
    assert!((r.doc.bodies()[0].solid.volume().unwrap() - volume).abs() < 1e-9 * volume);
    let t = Instant::now();
    r.run_line("cylinder 5 5 at 60 0 0").unwrap();
    assert_eq!(r.doc.bodies().len(), 2);
    assert!(
        t.elapsed() < Duration::from_secs(10),
        "the next job waited {:?}",
        t.elapsed()
    );
}

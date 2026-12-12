// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A job that was given up (D177): after `abandon_running`, the thread that ran it fails at its next call of the kernel until it begins a new job; a thread that
//! begins a job after the give-up, and a thread that never began one (the window), work normally,
//! A test binary of its own: the give-up is global.
use rolidium_kernel::{abandon_running, job_begin, reset_cancel, BooleanOp, DVec3, Solid};

fn work() -> Result<f64, String> {
    let a = Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 10.0, 10.0)).map_err(|e| e.to_string())?;
    let b = Solid::cylinder(3.0, 20.0, DVec3::new(5.0, 5.0, -5.0), DVec3::Z).map_err(|e| e.to_string())?;
    let c = a.boolean(&b, BooleanOp::Cut).map_err(|e| e.to_string())?;
    c.solid.volume().map_err(|e| e.to_string())
}

#[test]
fn after_a_give_up_only_the_given_up_job_fails_and_a_new_job_works() {
    reset_cancel();
    let hole = 1000.0 - std::f64::consts::PI * 9.0 * 10.0;
    // a thread that began a job before the give-up
    let (to_old, from_main) = std::sync::mpsc::channel::<()>();
    let old = std::thread::spawn(move || {
        job_begin();
        assert!((work().unwrap() - hole).abs() < 1e-6);
        from_main.recv().unwrap();
        let given_up = work();
        job_begin();
        (given_up, work())
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    abandon_running();
    to_old.send(()).unwrap();
    let (given_up, again) = old.join().unwrap();
    assert!(
        given_up.is_err_and(|e| e.to_lowercase().contains("cancel")),
        "the job that was given up does not go on"
    );
    assert!(
        (again.unwrap() - hole).abs() < 1e-6,
        "a new job of the same thread works"
    );
    // this thread never began a job (as the window): it works
    assert!((work().unwrap() - hole).abs() < 1e-6);
    // a thread that begins after the give-up
    let t = std::thread::spawn(|| {
        job_begin();
        work()
    });
    assert!((t.join().unwrap().unwrap() - hole).abs() < 1e-6);
}

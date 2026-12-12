// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A long round on a body with many faces is cancelled and given up (D178). The thread of the given-up job runs on to the end of its round and then asks the
//! kernel what the window asks of a new body (whether a point is inside or outside, the pin or hole of a round face, the validity, the tolerance, the mesh): every
//! answer is an error or a plain value, never the end of the program (an exception of the native side that left a function without a `Result` called
//! `std::terminate`: "point_in_solid: cancelled", SIGABRT). The next job works. A test binary of its own: the give-up is global.
use rolidium_kernel::{
    abandon_running, job_begin, request_cancel, reset_cancel, BooleanOp, DVec3, EdgeId, FaceKind, Solid,
};
use std::time::{Duration, Instant};

/// A plate 160 x 160 x 12 with 15 x 15 round holes: about 230 faces, as the body of the log the round was on.
fn plate_with_holes() -> Solid {
    let mut plate = Solid::cuboid(DVec3::ZERO, DVec3::new(160.0, 160.0, 12.0)).unwrap();
    for i in 0..15 {
        for j in 0..15 {
            let c = DVec3::new(10.0 + 10.0 * i as f64, 10.0 + 10.0 * j as f64, -1.0);
            let hole = Solid::cylinder(2.5, 14.0, c, DVec3::Z).unwrap();
            plate = plate.boolean(&hole, BooleanOp::Cut).unwrap().solid;
        }
    }
    plate
}

#[test]
fn a_given_up_round_ends_in_the_background_and_the_program_goes_on() {
    reset_cancel();
    let body = plate_with_holes();
    println!("faces of the body: {}", body.face_count());
    assert!(body.face_count() > 200, "a body with many faces");
    // the round of every edge of the top face: the outline and the 225 rims of the holes
    let top = body
        .faces()
        .find(|f| {
            body.face_info(*f)
                .is_ok_and(|i| i.kind == FaceKind::Plane && i.normal.z > 0.9 && i.origin.z > 11.9)
        })
        .expect("the top face");
    let edges: Vec<EdgeId> = body.face_edges(top).unwrap();
    println!("edges rounded: {}", edges.len());

    let (to_old, from_main) = std::sync::mpsc::channel::<()>();
    let started = Instant::now();
    let old = std::thread::spawn(move || {
        job_begin();
        let round = body.fillet(&edges, 1.0);
        let ended = started.elapsed();
        // wait until the job is surely given up, then ask what the window asks of a body after a round
        from_main.recv().unwrap();
        let after = round
            .as_ref()
            .map(|r| r.solid.clone())
            .unwrap_or_else(|_| body.clone());
        let p = DVec3::new(80.0, 80.0, 6.0);
        let inside = after.contains_point(p);
        let outside = after.point_is_outside(p);
        let valid = after.is_valid();
        let tolerance = after.max_tolerance();
        let rounds: Vec<_> = after
            .faces()
            .take(400)
            .map(|f| after.cylinder_info(f).is_ok())
            .collect();
        let mesh = after.display_mesh().is_ok();
        let volume = after.volume();
        println!(
            "round: {} after {:.2} s; then inside {:?}, outside {outside}, valid {valid}, tolerance {tolerance}, {} round faces asked, mesh {mesh}, volume {:?}",
            if round.is_ok() { "made" } else { "failed" },
            ended.as_secs_f64(),
            inside.as_ref().map_err(|e| e.to_string()),
            rounds.len(),
            volume.as_ref().map_err(|e| e.to_string()),
        );
        (
            round.err().map(|e| e.to_string()),
            inside.is_err(),
            volume.is_err(),
        )
    });

    // the window: a cancel, and a second later the job is given up (as `busy.rs`)
    std::thread::sleep(Duration::from_millis(500));
    request_cancel();
    std::thread::sleep(Duration::from_millis(1000));
    abandon_running();
    to_old.send(()).unwrap();
    // wait for the given-up job to end by itself
    let (round_err, inside_failed, volume_failed) =
        old.join().expect("the given-up thread ends without a panic");
    println!("the given-up round: {round_err:?}");
    assert!(
        inside_failed,
        "a call of the kernel of the given-up job is refused as cancelled"
    );
    assert!(volume_failed, "also one with a Result from before");

    // the program goes on: a new job works
    let fresh = std::thread::spawn(|| {
        job_begin();
        let b = Solid::cuboid(DVec3::ZERO, DVec3::new(20.0, 20.0, 20.0)).unwrap();
        let top = b
            .faces()
            .find(|f| b.face_info(*f).is_ok_and(|i| i.normal.z > 0.9))
            .unwrap();
        let e = b.face_edges(top).unwrap();
        let r = b.fillet(&e[..1], 2.0).map_err(|e| e.to_string())?;
        let inside = r
            .solid
            .contains_point(DVec3::splat(10.0))
            .map_err(|e| e.to_string())?;
        Ok::<_, String>((r.solid.volume().map_err(|e| e.to_string())?, inside))
    });
    let (v, inside) = fresh.join().unwrap().expect("the next round works");
    let expected = 8000.0 - (4.0 - std::f64::consts::PI) * 20.0;
    assert!(
        (v - expected).abs() < 1e-3,
        "the volume of the next round: {v} (expected {expected})"
    );
    assert!(inside);
}

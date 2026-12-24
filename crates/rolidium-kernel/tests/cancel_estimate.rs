// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A cancel while the result of a slow boolean is checked (R4-1): the operation ends as cancelled and soon. It ended with "invalid solid", because the check took the cancel for a failed
//! calculation. A test program of its own with one test: the cancel flag and the environment belong to the process.

use rolidium_kernel::{
    cancel_requested, request_cancel, reset_cancel, BooleanOp, DVec3, HelixDef, KernelError, LoftInput, Path,
    PathSource, Profile, ProfileSegment, Solid, SweepOptions,
};
use std::time::{Duration, Instant};

fn cylinder_and_coil(turns: f64) -> (Solid, Solid) {
    let path = Path::build(PathSource::Helix(HelixDef {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        x_dir: DVec3::X,
        radius: 10.0,
        pitch: 3.0,
        turns,
        right: true,
        start_deg: 0.0,
        cone_deg: 0.0,
    }))
    .unwrap();
    let profile = Profile {
        loops: vec![vec![ProfileSegment::Circle {
            center: [10.1, 0.0],
            radius: 0.5,
        }]],
    };
    let input = LoftInput::Profile {
        profile: &profile,
        origin: DVec3::ZERO,
        normal: DVec3::new(0.0, -1.0, 0.0),
        x_dir: DVec3::X,
    };
    let coil = Solid::sweep(&input, &path, &SweepOptions::default())
        .unwrap()
        .solid;
    let height = 3.0 * turns + 6.0;
    let cylinder = Solid::cylinder(10.0, height, DVec3::new(0.0, 0.0, -3.0), DVec3::Z).unwrap();
    (cylinder, coil)
}

#[test]
fn a_cancel_during_the_check_is_a_cancel_and_ends_soon() {
    // every operation is a slow one, and the points of the estimate are counted slowly
    std::env::set_var("ROLIDIUM_SLOW_BOOLEAN_MS", "0");
    std::env::set_var("ROLIDIUM_TEST_SLOW_ESTIMATE_MS", "250");
    let (cylinder, coil) = cylinder_and_coil(12.0);
    let (vc, vs) = (cylinder.volume().unwrap(), coil.volume().unwrap());
    for op in [BooleanOp::Cut, BooleanOp::Fuse, BooleanOp::Common] {
        reset_cancel();
        let t = Instant::now();
        cylinder.boolean(&coil, op).unwrap();
        let plain = t.elapsed();
        // at several moments from the end of the first calculation on
        for part in [1.0, 1.3, 1.8] {
            reset_cancel();
            let at = plain.mul_f64(part) + Duration::from_millis(50);
            let canceller = std::thread::spawn(move || {
                std::thread::sleep(at);
                let t = Instant::now();
                request_cancel();
                t
            });
            let r = cylinder.boolean_checked(&coil, op);
            let end = Instant::now();
            let asked = canceller.join().unwrap();
            let late = end.saturating_duration_since(asked);
            println!(
                "{op:?} cancelled after {at:?}: {:?}, {late:?} after the cancel",
                r.as_ref().map(|_| ()).map_err(|e| e.to_string())
            );
            // (an operation that had ended before the cancel came is as good as it was)
            if !late.is_zero() {
                assert!(
                    matches!(r, Err(KernelError::Cancelled)),
                    "{op:?}: {:?}",
                    r.map(|_| ())
                );
                assert!(
                    late < Duration::from_secs(1),
                    "{op:?} ended {late:?} after the cancel"
                );
            }
            assert!(cancel_requested(), "the cancel of the person is not taken back");
        }
    }
    reset_cancel();
    std::env::remove_var("ROLIDIUM_TEST_SLOW_ESTIMATE_MS");
    // the bodies are as they were, and the same operation works after it
    assert_eq!((vc, vs), (cylinder.volume().unwrap(), coil.volume().unwrap()));
    assert!(cylinder.is_valid() && coil.is_valid());
    let cut = cylinder.boolean_checked(&coil, BooleanOp::Cut).unwrap().solid;
    let taken = vc - cut.volume().unwrap();
    assert!((taken - 217.5).abs() < 1.0, "{taken}");

    // the time of the other ways is up: that is no cancel, and it is not taken for a wrong result either (R4-1)
    std::env::set_var("ROLIDIUM_SLOW_BOOLEAN_MS", "600000");
    std::env::set_var("ROLIDIUM_ALTERNATIVES_SECS", "0");
    // (and nothing else in the program sees that time: a mesh for the view made meanwhile was refused as cancelled, R4-2)
    let ended = std::sync::atomic::AtomicBool::new(false);
    let (cut, seen, stopped, meshes) = std::thread::scope(|s| {
        let w = s.spawn(|| {
            let (mut seen, mut stopped, mut n, mut size) = (0, 0, 0, 1.0);
            while !ended.load(std::sync::atomic::Ordering::SeqCst) {
                seen += usize::from(cancel_requested());
                // a new body each time, so that no mesh is taken from a memory
                size += 0.001;
                let mesh = Solid::cylinder(size, 5.0, DVec3::ZERO, DVec3::Z).and_then(|b| b.mesh(0.02, 0.2));
                stopped += usize::from(matches!(mesh, Err(KernelError::Cancelled)));
                n += 1;
            }
            (seen, stopped, n)
        });
        let cut = cylinder.boolean_checked(&coil, BooleanOp::Cut);
        ended.store(true, std::sync::atomic::Ordering::SeqCst);
        let (seen, stopped, n) = w.join().unwrap();
        (cut, seen, stopped, n)
    });
    println!("beside the operation: {meshes} meshes, {stopped} stopped, the flag seen {seen} times");
    assert!(
        meshes > 0 && stopped == 0 && seen == 0,
        "{meshes} {stopped} {seen}"
    );
    let taken = vc
        - cut
            .expect("a right cut on a busy machine")
            .solid
            .volume()
            .unwrap();
    assert!((taken - 217.5).abs() < 1.0, "{taken}");
    assert!(!cancel_requested());
    // a cancel of the person at that moment is one
    let c = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(30));
        request_cancel();
    });
    let r = cylinder.boolean_checked(&coil, BooleanOp::Cut);
    c.join().unwrap();
    assert!(matches!(r, Err(KernelError::Cancelled)), "{:?}", r.map(|_| ()));
    reset_cancel();
}

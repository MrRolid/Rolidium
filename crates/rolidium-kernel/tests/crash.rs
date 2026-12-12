// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A fault inside the kernel (Linux) ends only the call: it becomes an error, the next call works, the fault is counted and the journal names the operation.
use rolidium_kernel::{journal, DVec3, Solid};

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(target_os = "linux")]
#[test]
fn a_fault_inside_a_call_becomes_an_error_and_the_kernel_goes_on() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("rolidium-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("journal.log");
    journal::set_file(&log);
    let before = journal::crashes_caught();
    for kind in 0..4 {
        journal::note("test-operation", || format!("fault kind {kind}"));
        let r = journal::provoke_fault(kind);
        let e = r
            .map(|_| ())
            .expect_err(&format!("the fault of kind {kind} must become an error"))
            .to_string();
        assert!(e.contains("crashed"), "kind {kind}: {e}");
        // the kernel still works after it
        let b = Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 20.0, 30.0)).unwrap();
        assert!((b.volume().unwrap() - 6000.0).abs() < 1e-6);
    }
    assert_eq!(journal::crashes_caught(), before + 4);
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("KERNEL CRASH caught in provoke_fault"), "{text}");
    assert!(
        text.contains("fault kind 1"),
        "the context of the operation is in the line: {text}"
    );
}

#[test]
fn the_journal_is_written_before_a_heavy_operation() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("rolidium-journal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("journal.log");
    journal::set_file(&log);
    let b = Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap();
    let top = b
        .faces()
        .find(|f| b.face_info(*f).unwrap().normal.z > 0.9)
        .unwrap();
    b.shell(&[top], 3.0, true, false).unwrap();
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(
        text.contains("kernel shell") && text.contains("thickness 3") && text.contains("planes 6"),
        "{text}"
    );
}

/// D178: an exception that leaves the native side outside a guard (an error of Open CASCADE, an exception of no known kind, no memory) is caught at the
/// border of the bridge and becomes an error of the call; the program goes on.
#[test]
fn an_exception_outside_a_guard_becomes_an_error_at_the_border() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, says) in [
        (10, "a test failure outside a guard"),
        (11, "unknown native error"),
        (12, "not enough memory"),
    ] {
        let e = journal::provoke_fault(kind)
            .map(|_| ())
            .expect_err(&format!("the exception of kind {kind} must become an error"))
            .to_string();
        assert!(e.contains(says), "kind {kind}: {e}");
        let b = Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 20.0, 30.0)).unwrap();
        assert!((b.volume().unwrap() - 6000.0).abs() < 1e-6);
    }
}

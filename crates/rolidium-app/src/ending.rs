// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The end of the program (R3-6b). It never waits for a calculation: the helper processes of the kernel are ended, and a thread sees to it that the process is gone a few seconds
//! after the window was closed whatever still runs. A signal that closes the program (the end of the desktop session, `kill`) first writes the unsaved work for the next start;
//! that is done by a thread of its own from a copy of the document, so it works also while the window waits for something.

use rolidium_doc::Document;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;

/// The process is gone at most this long after the window was closed.
const CLOSE_LIMIT: Duration = Duration::from_millis(2500);
/// The most the unsaved work may take to be written when a signal closes the program.
#[cfg(unix)]
const SAVE_LIMIT: Duration = Duration::from_millis(3500);

/// The document with changes that are in no file yet, and the file it came from.
static UNSAVED: Mutex<Option<(Document, Option<PathBuf>)>> = Mutex::new(None);

/// Keeps a copy of the document for a signal (cheap: a snapshot); `None`: nothing is unsaved.
pub fn keep(unsaved: Option<(Document, Option<PathBuf>)>) {
    *UNSAVED.lock().unwrap_or_else(|e| e.into_inner()) = unsaved;
}

/// Ends the process now, without the destructors of the libraries (a calculation may still use them).
#[allow(unsafe_code)]
pub fn now(code: i32) -> ! {
    rolidium_kernel::remote::shutdown();
    rolidium_netgen::end_workers();
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    extern "C" {
        fn _exit(code: std::os::raw::c_int) -> !;
    }
    // SAFETY: ends the process at once
    unsafe { _exit(code) }
}

/// The window is closing: from now on the process has `CLOSE_LIMIT` to end by itself.
pub fn begin() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("the end".into()).spawn(|| {
        rolidium_kernel::remote::shutdown();
        std::thread::sleep(CLOSE_LIMIT);
        crate::logging::log_sync("closing: something still runs, the program ends without waiting for it");
        crate::startup::finish();
        now(0);
    });
}

/// Writes the unsaved work as an autosave (offered at the next start).
#[cfg(unix)]
fn save_unsaved() {
    let Some((doc, original)) = UNSAVED.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    match rolidium_doc::file::save_to_bytes(&doc, None, env!("CARGO_PKG_VERSION")) {
        Ok(bytes) => match crate::app::write_autosave(&bytes, original.as_deref()) {
            Ok(()) => crate::logging::log_sync("closing: the unsaved work was written for the next start"),
            Err(e) => {
                crate::logging::log_sync(&format!("closing: the unsaved work could not be written: {e}"))
            }
        },
        Err(e) => crate::logging::log_sync(&format!("closing: the unsaved work could not be written: {e}")),
    }
}

/// Starts the thread that ends the program when a signal asks for it (`crashlog::signal_waits`).
#[cfg(unix)]
pub fn watch_signals() {
    let started = std::thread::Builder::new()
        .name("signals".into())
        .stack_size(16 << 20)
        .spawn(|| loop {
            std::thread::sleep(Duration::from_millis(50));
            let Some(sig) = crate::crashlog::signal_waits() else {
                continue;
            };
            rolidium_kernel::remote::shutdown();
            let (tx, rx) = std::sync::mpsc::channel();
            let saver = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
                save_unsaved();
                let _ = tx.send(());
            });
            if saver.is_ok() {
                let _ = rx.recv_timeout(SAVE_LIMIT);
            }
            crate::crashlog::end_by_signal(sig);
        });
    crate::crashlog::defer_signals(started.is_ok());
}

#[cfg(not(unix))]
pub fn watch_signals() {}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What the log says when the program is ended by a fault (Linux and other Unix systems; Windows has its own filter in `winconsole`): a line `CRASH: signal ...` written by the handler of the fault signals,
//! and everything the program and its libraries write to the standard error (the message of an `abort`, of a failed assertion, of the allocator), copied into the log as `stderr: ...` lines while it still
//! reaches the terminal. The handler uses only what may be used inside a signal handler: `write` on a file that was opened before, and numbers turned to text by hand.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicI32, Ordering};

/// The log, opened for appending, for the handler (-1: none).
static LOG_FD: AtomicI32 = AtomicI32::new(-1);
/// The reading end of the pipe that the standard error goes through (-1: none): the handler empties it into the log before the program dies.
static PIPE_FD: AtomicI32 = AtomicI32::new(-1);

const SIGNALS: [(i32, &[u8]); 5] = [
    (libc::SIGABRT, b"SIGABRT (a library aborted)"),
    (
        libc::SIGSEGV,
        b"SIGSEGV (a bad memory access or a stack overflow)",
    ),
    (libc::SIGBUS, b"SIGBUS (a bad memory access)"),
    (libc::SIGFPE, b"SIGFPE (an arithmetic fault)"),
    (libc::SIGILL, b"SIGILL (an illegal instruction)"),
];

fn write_all(fd: i32, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `write` on an open descriptor with a valid buffer; allowed inside a signal handler
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n <= 0 {
            return;
        }
        bytes = &bytes[n as usize..];
    }
}

/// A number as decimal digits without the allocator.
fn digits(mut n: u64, buf: &mut [u8; 20]) -> &[u8] {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    &buf[i..]
}

/// What is still in the pipe of the standard error goes to the log (the message that a library wrote just before it aborted).
fn drain_pipe(log: i32) {
    let pipe = PIPE_FD.load(Ordering::Relaxed);
    if pipe < 0 {
        return;
    }
    let mut buf = [0u8; 2048];
    for _ in 0..16 {
        // SAFETY: a read that does not wait (the descriptor is non-blocking) into a buffer on the stack
        let n = unsafe { libc::read(pipe, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break;
        }
        write_all(log, b"stderr: ");
        write_all(log, &buf[..n as usize]);
        if buf[n as usize - 1] != b'\n' {
            write_all(log, b"\n");
        }
    }
}

/// The path of the marker of the session (`session.running` next to the log), for the handler of the signals that close the program.
static MARKER: std::sync::atomic::AtomicPtr<libc::c_char> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The system or the person closes the program with a signal (the end of the desktop session, `kill`, Ctrl+C in the terminal): that is a proper end, not a crash. The log says so and the marker of the
/// session is removed; then the signal does what it does by default.
///
/// R3-6b: when the thread of `ending::watch_signals` runs, the first signal is left to it (it writes the unsaved work, which a handler may not do, and ends the program within a few
/// seconds); a second signal ends the program at once.
extern "C" fn on_close(sig: i32) {
    if DEFER.load(Ordering::SeqCst)
        && WAITS
            .compare_exchange(0, sig, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        return;
    }
    end_by_signal(sig);
}

static DEFER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAITS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// A thread takes care of the signals that close the program from now on.
pub fn defer_signals(on: bool) {
    DEFER.store(on, Ordering::SeqCst);
}

/// The signal that asked the program to close, when one did.
pub fn signal_waits() -> Option<i32> {
    match WAITS.load(Ordering::SeqCst) {
        0 => None,
        s => Some(s),
    }
}

/// The end of the program by the signal `sig`: the log says so, the marker of the session is removed and the signal does what it does by default.
pub fn end_by_signal(sig: i32) {
    let log = LOG_FD.load(Ordering::Relaxed);
    if log >= 0 {
        let mut buf = [0u8; 20];
        // SAFETY: `time` with a null pointer only returns the time
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        write_all(log, b"[");
        write_all(log, digits(now.max(0) as u64, &mut buf));
        write_all(log, b"] session: ended normally (closed by the signal ");
        write_all(log, digits(sig.max(0) as u64, &mut buf));
        write_all(log, b")\n");
    }
    let marker = MARKER.load(Ordering::Relaxed);
    // SAFETY: `unlink` of a path that lives as long as the program, then the default action of the signal; both are allowed inside a signal handler
    unsafe {
        if !marker.is_null() {
            libc::unlink(marker);
        }
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

extern "C" fn on_fault(sig: i32) {
    let log = LOG_FD.load(Ordering::Relaxed);
    if log >= 0 {
        // the thread that copies the standard error may hold the last message of the library (read from the pipe, not yet written): it gets a moment to write it, then what is left in the pipe is written here
        let pause = libc::timespec {
            tv_sec: 0,
            tv_nsec: 120_000_000,
        };
        // SAFETY: `nanosleep` is allowed inside a signal handler
        unsafe { libc::nanosleep(&pause, std::ptr::null_mut()) };
        drain_pipe(log);
        let mut buf = [0u8; 20];
        // SAFETY: `time` with a null pointer only returns the time
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        write_all(log, b"[");
        write_all(log, digits(now.max(0) as u64, &mut buf));
        write_all(log, b"] CRASH: signal ");
        write_all(log, digits(sig.max(0) as u64, &mut buf));
        write_all(log, b" ");
        let name = SIGNALS
            .iter()
            .find(|s| s.0 == sig)
            .map_or(&b"a fault"[..], |s| s.1);
        write_all(log, name);
        write_all(log, b": the program ends here, it did not end normally\n");
        // SAFETY: forces the line to the disk; allowed inside a signal handler
        unsafe { libc::fsync(log) };
    }
    // the default end of the program for this signal (the core file, the exit code 128 + signal)
    // SAFETY: restores the default action and sends the signal again
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// Installs the handler of the fault signals that writes the line into `log`, and copies the standard error into `log`. Call it once, before the kernel is used (the guard of the kernel hands a fault that is
/// not inside one of its calls to the handler that was there before it, which is this one).
pub fn install(log: &std::path::Path) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(log.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: opens the log for appending; the descriptor lives as long as the program
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT | libc::O_CLOEXEC,
            0o644,
        )
    };
    if fd < 0 {
        return;
    }
    LOG_FD.store(fd, Ordering::Relaxed);
    for (sig, _) in SIGNALS {
        // SAFETY: a handler that only calls functions allowed in a signal handler; an alternative stack is used when the thread has one (a stack overflow)
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_fault as extern "C" fn(i32) as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            sa.sa_flags = libc::SA_ONSTACK;
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(sig, std::ptr::null(), &mut old);
            // the report of a stack overflow of the Rust runtime (SIGSEGV, SIGBUS) is kept: it ends with an abort, which is logged here
            if old.sa_sigaction == libc::SIG_DFL || sig == libc::SIGABRT {
                libc::sigaction(sig, &sa, std::ptr::null_mut());
            }
        }
    }
    // the signals that close the program on purpose
    if let Some(marker) = log
        .parent()
        .and_then(|d| std::ffi::CString::new(d.join("session.running").as_os_str().as_bytes()).ok())
    {
        MARKER.store(marker.into_raw(), Ordering::Relaxed);
    }
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: as above; a signal that is ignored (a program started with nohup) stays ignored
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(sig, std::ptr::null(), &mut old);
            if old.sa_sigaction == libc::SIG_DFL {
                let mut sa: libc::sigaction = std::mem::zeroed();
                sa.sa_sigaction = on_close as extern "C" fn(i32) as usize;
                libc::sigemptyset(&mut sa.sa_mask);
                libc::sigaction(sig, &sa, std::ptr::null_mut());
            }
        }
    }
    copy_stderr(fd);
}

/// The standard error goes through a pipe: a thread writes what comes both to the terminal (where it went before) and into the log.
fn copy_stderr(log: i32) {
    let mut ends = [0i32; 2];
    // SAFETY: plain descriptor calls; on any failure the standard error is left as it was
    unsafe {
        if libc::pipe(ends.as_mut_ptr()) != 0 {
            return;
        }
        let terminal = libc::dup(2);
        if terminal < 0 || libc::dup2(ends[1], 2) < 0 {
            libc::close(ends[0]);
            libc::close(ends[1]);
            return;
        }
        libc::close(ends[1]);
        for fd in [ends[0], terminal] {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        libc::fcntl(ends[0], libc::F_SETFL, libc::O_NONBLOCK);
        PIPE_FD.store(ends[0], Ordering::Relaxed);
        let (pipe, terminal) = (ends[0], terminal);
        let _ = std::thread::Builder::new()
            .name("stderr-log".into())
            .spawn(move || {
                let mut buf = [0u8; 4096];
                let mut at_line_start = true;
                loop {
                    let mut p = libc::pollfd {
                        fd: pipe,
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    if libc::poll(&mut p, 1, -1) < 0 {
                        continue;
                    }
                    let n = libc::read(pipe, buf.as_mut_ptr().cast(), buf.len());
                    if n == 0 {
                        return;
                    }
                    if n < 0 {
                        continue;
                    }
                    let bytes = &buf[..n as usize];
                    write_all(terminal, bytes);
                    for line in bytes.split_inclusive(|b| *b == b'\n') {
                        if at_line_start {
                            write_all(log, b"stderr: ");
                        }
                        write_all(log, line);
                        at_line_start = line.ends_with(b"\n");
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_written_without_the_allocator() {
        let mut b = [0u8; 20];
        assert_eq!(digits(0, &mut b), b"0");
        assert_eq!(digits(1_765_000_123, &mut b), b"1765000123");
        assert_eq!(digits(u64::MAX, &mut b), b"18446744073709551615");
    }
}

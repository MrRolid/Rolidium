// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The journal of the kernel: before a heavy operation a line with its name and parameters is appended to the log file of the program (it is written at once, so it
//! survives a crash of the process), and the same line is kept as the context that a crash inside the operation reports. After a fault inside Open CASCADE
//! (Linux) the call ends with an error and the number of such faults can be asked for.
use crate::occt::ffi;

/// The file the lines are appended to (the log of the program). Without it nothing is written.
pub fn set_file(path: &std::path::Path) {
    let _ = ffi::journal_path(&path.to_string_lossy());
}

/// One line before an operation: `kernel <op> <detail>`.
pub fn note(op: &str, detail: impl FnOnce() -> String) {
    let d = detail();
    let id = std::thread::current();
    let line = format!("kernel {op} [{:?}] {d}", id.id());
    // a line that could not be written (a full disk) does not stop the operation
    let _ = ffi::journal_line(&line, true);
}

/// How many times a fault inside the kernel was caught and turned into an error since the start.
pub fn crashes_caught() -> u32 {
    ffi::crash_count().max(0) as u32
}

/// Only for the tests: makes the kernel fault on purpose inside a guarded call (0 a write through a null pointer, 1 an endless recursion, 2 a division by zero, 3 an abort).
pub fn provoke_fault(kind: i32) -> Result<(), crate::KernelError> {
    ffi::provoke_fault(kind).map_err(|e| crate::KernelError::Native(e.to_string()))
}

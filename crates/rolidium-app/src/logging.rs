// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal file logger in the user's state directory, plus a panic hook that writes there.

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn state_dir() -> Option<PathBuf> {
    crate::dirs::state_base().map(|b| b.join("rolidium"))
}

pub fn init() {
    let Some(dir) = state_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("rolidium.log");
    // Keep the log from growing without bound.
    if std::fs::metadata(&path)
        .map(|m| m.len() > 4_000_000)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, dir.join("rolidium.log.old"));
    }
    // the kernel writes the name and the parameters of its heavy operations to the same file before it runs them
    rolidium_kernel::journal::set_file(&path);
    let _ = LOG_PATH.set(path);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&format!("PANIC: {info}"));
        default_hook(info);
    }));
}

/// The text of the log for the diagnostics: the end of the current file; when that is short (the file was just started over), the end of the one before it too.
/// The journal lines of the kernel are many, so only the last 400 kB are given.
pub fn read_log() -> String {
    const KEEP: usize = 400_000;
    let tail = |p: &std::path::Path| -> String {
        let t = std::fs::read(p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        if t.len() > KEEP {
            let mut i = t.len() - KEEP;
            while !t.is_char_boundary(i) {
                i += 1;
            }
            t[i..].to_string()
        } else {
            t
        }
    };
    let Some(path) = LOG_PATH.get() else {
        return String::new();
    };
    let mut text = tail(path);
    if text.len() < KEEP / 2 {
        let old = path.with_file_name("rolidium.log.old");
        let before = tail(&old);
        if !before.is_empty() {
            text = format!("{before}{text}");
        }
    }
    text
}

pub fn log(msg: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}

/// Like `log`, but the line is forced to the disk before the function returns. Used for the steps of the graphics start-up,
/// so that after a crash inside a driver the last step is in the file.
pub fn log_sync(msg: &str) {
    let Some(path) = LOG_PATH.get() else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {msg}");
        let _ = f.sync_all();
    }
}

/// The path of the log file (for messages to the user).
pub fn log_path() -> Option<PathBuf> {
    LOG_PATH.get().cloned()
}

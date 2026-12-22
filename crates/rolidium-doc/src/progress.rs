// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What a long operation is doing now, for the window of the progress: a sentence (an English key that the window translates) and how far it is (0 to 1).
//! One operation runs at a time, so one slot is enough.

use std::sync::Mutex;

static NOW: Mutex<Option<(String, f32)>> = Mutex::new(None);
/// Which try of a search runs now and how many there can be (R3-6b).
static TRY: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// Says that a search is at its try number `n` of at most `most` (a search for the largest size that fits: every try is a whole operation of the kernel).
pub fn set_try(stage: &str, n: usize, most: usize) {
    set(stage, (n.saturating_sub(1)) as f32 / most.max(1) as f32);
    if let Ok(mut g) = TRY.lock() {
        *g = Some((n, most));
    }
    // for the window tests: every try takes at least this long (it still looks at the cancel flag)
    if let Some(ms) = std::env::var("ROLIDIUM_TEST_TRY_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < u128::from(ms) && !rolidium_kernel::cancel_requested() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

/// The try of the search that runs now and the most tries it makes.
pub fn tries() -> Option<(usize, usize)> {
    TRY.lock().ok().and_then(|g| *g)
}

/// Says what the running operation is doing.
pub fn set(stage: &str, fraction: f32) {
    if let Ok(mut g) = NOW.lock() {
        *g = Some((stage.to_string(), fraction.clamp(0.0, 1.0)));
    }
    if let Ok(mut g) = TRY.lock() {
        *g = None;
    }
}

/// The sentence and the fraction of the running operation; `None` when it said nothing.
pub fn get() -> Option<(String, f32)> {
    NOW.lock().ok().and_then(|g| g.clone())
}

/// The operation is over.
pub fn clear() {
    if let Ok(mut g) = NOW.lock() {
        *g = None;
    }
    if let Ok(mut g) = TRY.lock() {
        *g = None;
    }
}

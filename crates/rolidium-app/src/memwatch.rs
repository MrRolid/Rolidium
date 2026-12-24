// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A guard of the memory of the calculations: a thread that looks at the memory while something is computed and ends the calculation as the Cancel button does, so the operating
//! system does not have to end the program.
//!
//! * An operation of the kernel (an operation, a mesh, an export) ends when it uses more than its limit (60 % of the memory of the computer, or `ROLIDIUM_MEMORY_LIMIT_MB`) or
//!   when almost nothing is free. The model stays as it was.
//! * A strength analysis (R3-7) has no share of the memory: whether it may start was decided by its estimate (D181). It ends when the free memory runs out, looked at more often and
//!   with the speed at which it goes; the meshes that are done stay as its result. When both run, the analysis ends first: it is what fills the memory. Its memory is in this process
//!   and is never counted to an operation that runs beside it.
//!
//! "Free" is what the computer has and what the limit of the group of processes leaves (cgroup), whichever is less. On Linux (`/proc`) and on Windows (`GlobalMemoryStatusEx` and the
//! working set of the process); elsewhere there is no guard (the other limits of the sizes still apply).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static WATCH: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);
static LIMIT_MB: AtomicU64 = AtomicU64::new(0);

/// Why an operation was stopped: 1 its limit, 2 the free memory; and the free memory then (MB).
static WHY: AtomicU64 = AtomicU64::new(0);
static FREE_MB: AtomicU64 = AtomicU64::new(0);

/// The program is computing (true) or idle (false).
pub fn set_computing(on: bool) {
    WATCH.store(on, Relaxed);
}

/// Why the guard stopped an operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// It used more than its limit (MB).
    Limit(u64),
    /// The computer had almost nothing free (what was left, MB).
    Free(u64),
}

/// Why the guard stopped a calculation of the kernel, once (the mark is cleared).
pub fn take_stopped() -> Option<Stop> {
    STOPPED.swap(false, Relaxed).then(|| match WHY.load(Relaxed) {
        2 => Stop::Free(FREE_MB.load(Relaxed)),
        _ => Stop::Limit(LIMIT_MB.load(Relaxed)),
    })
}

/// The memory in use and free (MB).
#[derive(Clone, Copy, Debug)]
pub struct Usage {
    /// The resident memory of this process.
    pub own: u64,
    /// That of the helper processes of the kernel, which compute for this program (R3-6b).
    pub helpers: u64,
    /// What a calculation can still get.
    pub free: u64,
}

/// For the tests: the free memory is what the file named in this variable says, when it is there.
fn told_free() -> Option<u64> {
    let f = std::env::var_os("ROLIDIUM_TEST_LOW_MEMORY")?;
    std::fs::read_to_string(f).ok()?.trim().parse().ok()
}

/// The memory in use and free, when they are known.
#[cfg(target_os = "linux")]
pub fn usage_mb() -> Option<Usage> {
    let pages = |pid: &str| -> Option<u64> {
        std::fs::read_to_string(format!("/proc/{pid}/statm"))
            .ok()?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let mb = |pages: u64| pages * 4096 / (1024 * 1024);
    let helpers: u64 = rolidium_kernel::remote::pids()
        .iter()
        .filter_map(|p| pages(&p.to_string()))
        .sum();
    Some(Usage {
        own: mb(pages("self")?),
        helpers: mb(helpers),
        free: told_free().or_else(|| rolidium_fea::machine::available_memory_mb().map(|v| v as u64))?,
    })
}
#[cfg(windows)]
pub fn usage_mb() -> Option<Usage> {
    // (the working set of this process and of its helpers, the physical memory that is free)
    crate::winsys::memory_use_mb().map(|(_, avail, used)| Usage {
        own: used,
        helpers: rolidium_kernel::remote::pids()
            .iter()
            .filter_map(|p| crate::winsys::memory_of_mb(*p))
            .sum(),
        free: told_free().unwrap_or(avail),
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn usage_mb() -> Option<Usage> {
    None
}

#[cfg(target_os = "linux")]
fn default_limit_mb() -> u64 {
    let total = rolidium_fea::machine::total_memory_mb().unwrap_or(0.0) as u64;
    (total * 6 / 10).max(1024)
}

#[cfg(windows)]
fn default_limit_mb() -> u64 {
    crate::winsys::memory_use_mb().map_or(0, |(total, _, _)| (total * 6 / 10).max(1024))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn default_limit_mb() -> u64 {
    0
}

/// With less than this free (MB) a calculation is stopped.
const LEAST_FREE_MB: u64 = 300;
/// The limit in use for an analysis: `LEAST_FREE_MB`, or more for the test of the computer.
static LEAST_FREE: AtomicU64 = AtomicU64::new(LEAST_FREE_MB);

/// For the test of the computer (R4-2): the guard acts while there is still `mb` of memory free. It can only be raised, so the test never fills the memory of the computer.
pub fn raise_least_free(mb: u64) {
    LEAST_FREE.fetch_max(mb, Relaxed);
}

/// Whether an operation that uses `used` MB with `free` MB left has to be stopped, and why.
pub fn over_limit(used: u64, free: u64, limit: u64) -> Option<Stop> {
    if limit > 0 && used > limit {
        Some(Stop::Limit(limit))
    } else if free < LEAST_FREE_MB {
        Some(Stop::Free(free))
    } else {
        None
    }
}

/// What the guard knows from one look to the next.
#[derive(Default)]
pub struct Guard {
    /// The free memory of the last looks, the newest last (the seconds since the start of the guard, MB).
    free: std::collections::VecDeque<(f64, u64)>,
    /// The memory of this process that is not of the operation that runs now (MB): set while an analysis runs beside it, and when an analysis ran before it.
    not_its: u64,
    analysis_ran: bool,
    computing: bool,
    /// An analysis was ended for the memory at this time: it takes a moment to give the memory back.
    ended_at: Option<f64>,
}

/// What the guard has to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Nothing,
    StopAnalysis(u64),
    StopOperation(Stop),
}

impl Guard {
    /// One look at the memory at the time `t` (s).
    pub fn look(&mut self, t: f64, u: Usage, computing: bool, analysis: bool, limit: u64) -> Act {
        if analysis {
            self.analysis_ran = true;
        }
        // an operation is charged with what this process grew by since its start; before any analysis ran with all of it, as ever; beside an analysis only with its helper
        if computing && !self.computing && self.analysis_ran {
            self.not_its = u.own;
        }
        if analysis || !self.analysis_ran {
            self.not_its = if analysis { u.own } else { 0 };
        }
        self.computing = computing;
        self.free.push_back((t, u.free));
        while self.free.front().is_some_and(|f| t - f.0 > 1.0) {
            self.free.pop_front();
        }
        if analysis {
            // how fast the free memory went in the last second (MB/s): the analysis is told while there is still what goes until it stops (its threads look at the flag at every
            // column of the matrix)
            let speed = self
                .free
                .front()
                .filter(|f| t - f.0 > 0.02 && f.1 > u.free)
                .map_or(0.0, |f| (f.1 - u.free) as f64 / (t - f.0));
            if (u.free as f64) < LEAST_FREE.load(Relaxed) as f64 + (speed * 0.5).min(2000.0) {
                self.ended_at = Some(t);
                return Act::StopAnalysis(u.free);
            }
        }
        if !computing {
            return Act::Nothing;
        }
        let used = u.own.saturating_sub(self.not_its) + u.helpers;
        match over_limit(used, u.free, limit) {
            // the memory went to the analysis that was just ended: it comes back in a moment
            Some(Stop::Free(_)) if analysis || self.ended_at.is_some_and(|e| t - e < 5.0) => Act::Nothing,
            Some(why) => Act::StopOperation(why),
            None => Act::Nothing,
        }
    }
}

/// Starts the thread of the guard (once).
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let limit = std::env::var("ROLIDIUM_MEMORY_LIMIT_MB")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or_else(default_limit_mb);
        LIMIT_MB.store(limit, Relaxed);
        if usage_mb().is_none() {
            return;
        }
        let _ = std::thread::Builder::new().name("memory guard".into()).spawn(move || {
            let t0 = std::time::Instant::now();
            let mut guard = Guard::default();
            loop {
                let analysis = rolidium_fea::machine::analyses_running() > 0;
                std::thread::sleep(std::time::Duration::from_millis(if analysis { 40 } else { 150 }));
                let computing = WATCH.load(Relaxed);
                let analysis = rolidium_fea::machine::analyses_running() > 0;
                if !computing && !analysis {
                    guard.computing = false;
                    guard.free.clear();
                    continue;
                }
                let Some(u) = usage_mb() else { continue };
                match guard.look(t0.elapsed().as_secs_f64(), u, computing, analysis, limit) {
                    Act::Nothing => {}
                    Act::StopAnalysis(free) => {
                        if rolidium_fea::machine::stop_analyses(free) {
                            crate::logging::log_sync(&format!(
                                "memory guard: only {free} MB of memory free ({} MB used by the program): the strength analysis is stopped",
                                u.own
                            ));
                        }
                    }
                    Act::StopOperation(why) => {
                        if !STOPPED.load(Relaxed) {
                            crate::logging::log(&format!(
                                "memory guard: {} MB used, {} MB by the helper processes (limit {limit} MB), {} MB available: the calculation is cancelled ({why:?})",
                                u.own, u.helpers, u.free
                            ));
                            WHY.store(if matches!(why, Stop::Free(_)) { 2 } else { 1 }, Relaxed);
                            FREE_MB.store(u.free, Relaxed);
                            STOPPED.store(true, Relaxed);
                            rolidium_kernel::request_cancel();
                        }
                    }
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024;

    fn at(own: u64, helpers: u64, free: u64) -> Usage {
        Usage { own, helpers, free }
    }

    #[test]
    fn the_limit_and_the_free_memory_decide() {
        assert_eq!(over_limit(500, 8000, 4000), None);
        assert_eq!(over_limit(4500, 8000, 4000), Some(Stop::Limit(4000)));
        assert_eq!(
            over_limit(500, 200, 4000),
            Some(Stop::Free(200)),
            "the computer has almost no memory left"
        );
        assert_eq!(over_limit(5000, 8000, 0), None, "no limit");
    }

    #[test]
    fn the_memory_of_an_analysis_is_not_that_of_an_operation() {
        let limit = 18 * GB;
        let mut g = Guard::default();
        // an operation alone: all of the program counts, as ever
        assert_eq!(
            g.look(0.0, at(19 * GB, 0, 9 * GB), true, false, limit),
            Act::StopOperation(Stop::Limit(limit))
        );
        // an analysis of 20 GB alone, and an operation beside it: neither is stopped while there is memory
        let mut g = Guard::default();
        assert_eq!(
            g.look(0.0, at(20 * GB, 0, 9 * GB), false, true, limit),
            Act::Nothing
        );
        assert_eq!(
            g.look(0.1, at(20 * GB, 2 * GB, 7 * GB), true, true, limit),
            Act::Nothing
        );
        // the helper of the operation is its own memory
        assert_eq!(
            g.look(0.2, at(2 * GB, 19 * GB, 7 * GB), true, true, limit),
            Act::StopOperation(Stop::Limit(limit))
        );
        // the analysis is over and its memory is still held: the operation that goes on, and the next one, have what they need themselves
        let mut g = Guard::default();
        g.look(0.0, at(20 * GB, 0, 9 * GB), true, true, limit);
        assert_eq!(
            g.look(0.1, at(20 * GB, 0, 9 * GB), true, false, limit),
            Act::Nothing
        );
        g.look(1.0, at(20 * GB, 0, 9 * GB), false, false, limit);
        assert_eq!(
            g.look(2.0, at(20 * GB, 0, 9 * GB), true, false, limit),
            Act::Nothing
        );
        assert_eq!(
            g.look(2.1, at(39 * GB, 0, 9 * GB), true, false, limit),
            Act::StopOperation(Stop::Limit(limit))
        );
    }

    #[test]
    fn the_analysis_ends_first_when_the_memory_runs_out() {
        let mut g = Guard::default();
        assert_eq!(g.look(0.0, at(9 * GB, 0, 900), true, true, 0), Act::Nothing);
        // 900 MB went in 0.2 s ago to 700 MB: at that speed nothing is left when it stops
        assert_eq!(
            g.look(0.2, at(9 * GB, 0, 700), true, true, 0),
            Act::StopAnalysis(700)
        );
        // the operation is left alone for the moment that the memory needs to come back, and is stopped when it does not
        assert_eq!(g.look(0.4, at(9 * GB, 0, 200), true, false, 0), Act::Nothing);
        assert_eq!(
            g.look(6.0, at(9 * GB, 0, 200), true, false, 0),
            Act::StopOperation(Stop::Free(200))
        );
        // slowly: only at the end
        let mut g = Guard::default();
        for i in 0..20 {
            assert_eq!(
                g.look(f64::from(i), at(GB, 0, 1000 - 30 * i as u64), false, true, 0),
                Act::Nothing
            );
        }
        assert_eq!(
            g.look(20.0, at(GB, 0, 290), false, true, 0),
            Act::StopAnalysis(290)
        );
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn the_memory_of_this_process_is_known() {
        let u = usage_mb().expect("the system tells");
        assert!(u.own > 0 && u.free > 0);
    }
}

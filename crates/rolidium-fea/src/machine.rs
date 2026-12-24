// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What the machine has (the cores, the memory, the load) and what a calculation is expected to cost (D134): the program tells before a calculation how many elements, how long and how much memory, and it
//! does not start one that would not fit in the memory (the machine would swap, or the program would be killed).

/// The cores that are real (without the logical ones of the simultaneous multithreading), the logical cores.
pub fn cores() -> (usize, usize) {
    let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
    let physical = num_cpus::get_physical().clamp(1, logical.max(1));
    (physical, logical)
}

/// The memory that is free for a new calculation (MB): what the system says it can give without swapping (D181: on Linux `MemAvailable`, which counts the free memory and the
/// caches that the system can drop; on Windows the available physical memory; the swap and the page file are not counted), and on Linux no more than the limit of the memory
/// of the group of processes the program runs in leaves (a container, a limited service: the limit ends the program, not the size of the machine). None when the system does not say.
pub fn available_memory_mb() -> Option<f64> {
    // for the tests of the refusals (D179): the free memory the calculation is told
    if let Some(mb) = std::env::var("ROLIDIUM_TEST_FREE_MB")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        return Some(mb);
    }
    system_free_memory_mb()
}

/// The free memory as the system says it, whatever the tests tell the calculations (the test of the computer watches it while it runs).
pub fn system_free_memory_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = t.lines().find(|l| l.starts_with("MemAvailable:"))?;
        let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        let system = kb / 1024.0;
        // the system and the group: whichever leaves less
        Some(match group_left_mb() {
            Some(g) => system.min(g),
            None => system,
        })
    }
    #[cfg(windows)]
    {
        windows_memory().map(|(_, available)| available)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// The physical memory of the machine (MB), on Linux no more than the limit of the memory of the group of processes the program runs in; None when the system does not say.
/// The swap is not counted (D181): a calculation that lives in the swap takes hours.
pub fn total_memory_mb() -> Option<f64> {
    if let Some(mb) = std::env::var("ROLIDIUM_TEST_TOTAL_MB")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        return Some(mb);
    }
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = t.lines().find(|l| l.starts_with("MemTotal:"))?;
        let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        let system = kb / 1024.0;
        Some(match group_limit_mb() {
            Some(g) => system.min(g),
            None => system,
        })
    }
    #[cfg(windows)]
    {
        windows_memory().map(|(total, _)| total)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// The swap of the machine (the page file on Windows, without the physical memory): all of it and what is free, in MB; None when the system does not say.
pub fn swap_mb() -> Option<(f64, f64)> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb = |name: &str| -> Option<f64> {
            t.lines()
                .find_map(|l| l.strip_prefix(name))?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        };
        Some((kb("SwapTotal:")? / 1024.0, kb("SwapFree:")? / 1024.0))
    }
    #[cfg(windows)]
    {
        windows_status().map(|s| {
            (
                (s.total_page.saturating_sub(s.total_phys)) as f64 / (1024.0 * 1024.0),
                (s.avail_page.saturating_sub(s.avail_phys)) as f64 / (1024.0 * 1024.0),
            )
        })
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// The limit of the memory of the group of processes this program runs in (cgroup), in MB; None without a limit (always on Windows).
pub fn group_memory_limit_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        group_limit_mb()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The load of the machine (the processes that want a core now, the mean of the last minute); None when the system does not say.
pub fn load() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/loadavg").ok()?;
        t.split_whitespace().next()?.parse().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// MEMORYSTATUSEX.
#[cfg(windows)]
#[repr(C)]
struct MemoryStatus {
    length: u32,
    load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page: u64,
    avail_page: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended: u64,
}

#[cfg(windows)]
fn windows_status() -> Option<MemoryStatus> {
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatus) -> i32;
    }
    let mut m = MemoryStatus {
        length: std::mem::size_of::<MemoryStatus>() as u32,
        load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page: 0,
        avail_page: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended: 0,
    };
    // SAFETY: the structure has the layout that the function documents and its length is set
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m)
}

/// The physical memory of the machine and the part of it that is available (MB), from the system (Windows: the available physical memory, without the page file).
#[cfg(windows)]
fn windows_memory() -> Option<(f64, f64)> {
    let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
    windows_status().map(|m| (mb(m.total_phys), mb(m.avail_phys)))
}

/// The smallest limit of the memory of the group of processes and of the groups above it (cgroup v2), in MB; None without a limit.
#[cfg(target_os = "linux")]
fn group_limit_mb() -> Option<f64> {
    let own = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = own
        .lines()
        .find_map(|l| l.strip_prefix("0::"))?
        .trim()
        .to_string();
    let mut dir = std::path::PathBuf::from("/sys/fs/cgroup").join(path.trim_start_matches('/'));
    let mut limit: Option<f64> = None;
    loop {
        if let Some(max) = std::fs::read_to_string(dir.join("memory.max"))
            .ok()
            .and_then(|t| t.trim().parse::<f64>().ok())
        {
            let l = max / (1024.0 * 1024.0);
            limit = Some(limit.map_or(l, |x: f64| x.min(l)));
        }
        if dir == std::path::Path::new("/sys/fs/cgroup") || !dir.pop() {
            break;
        }
    }
    limit
}

/// What the limit of the memory of the group of processes (cgroup v2) leaves to its processes, in MB: the limits of the group and of the groups above it, less what the group
/// holds and cannot give back (the pages of files that the system drops when somebody needs the memory are counted by the group and are no use of memory, R3-7). None without a
/// limit.
#[cfg(target_os = "linux")]
fn group_left_mb() -> Option<f64> {
    let own = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = own
        .lines()
        .find_map(|l| l.strip_prefix("0::"))?
        .trim()
        .to_string();
    let mut dir = std::path::PathBuf::from("/sys/fs/cgroup").join(path.trim_start_matches('/'));
    let mut left: Option<f64> = None;
    loop {
        let read = |name: &str| -> Option<f64> {
            std::fs::read_to_string(dir.join(name))
                .ok()?
                .trim()
                .parse::<f64>()
                .ok()
        };
        if let (Some(max), Some(used)) = (read("memory.max"), read("memory.current")) {
            let files: f64 = std::fs::read_to_string(dir.join("memory.stat"))
                .map(|t| {
                    t.lines()
                        .filter_map(|l| {
                            l.strip_prefix("inactive_file ")
                                .or(l.strip_prefix("active_file "))
                        })
                        .filter_map(|v| v.trim().parse::<f64>().ok())
                        .sum()
                })
                .unwrap_or(0.0);
            let l = ((max - (used - files).max(0.0)) / (1024.0 * 1024.0)).max(0.0);
            left = Some(left.map_or(l, |x: f64| x.min(l)));
        }
        if dir == std::path::Path::new("/sys/fs/cgroup") || !dir.pop() {
            break;
        }
    }
    left
}

/// The memory that this process holds now (MB), None when the system does not say (only Linux says it here; elsewhere the check after the estimate from the nodes counts the factor alone).
pub fn resident_memory_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = t.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb / 1024.0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The peak memory of this process so far (MB), None when the system does not say.
pub fn peak_memory_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = t.lines().find(|l| l.starts_with("VmHWM:"))?;
        let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb / 1024.0)
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Counters {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            quota_peak_paged: usize,
            quota_paged: usize,
            quota_peak_nonpaged: usize,
            quota_nonpaged: usize,
            pagefile: usize,
            peak_pagefile: usize,
        }
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters {
            cb: std::mem::size_of::<Counters>() as u32,
            page_faults: 0,
            peak_working_set: 0,
            working_set: 0,
            quota_peak_paged: 0,
            quota_paged: 0,
            quota_peak_nonpaged: 0,
            quota_nonpaged: 0,
            pagefile: 0,
            peak_pagefile: 0,
        };
        // SAFETY: the structure has the layout that the function documents and its size is given
        if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0 {
            return Some(c.peak_working_set as f64 / (1024.0 * 1024.0));
        }
        None
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// Gives the memory that the process has freed back to the system (the allocator keeps it otherwise, and a window that did a few calculations holds gigabytes that nobody uses).
pub fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: `malloc_trim` only returns free memory of the allocator to the system
    unsafe {
        libc::malloc_trim(0);
    }
}

// ---- the analyses that run now (R3-7): the guard of the memory of the window ends them when the computer runs out of memory ----

type Stopped = std::sync::Arc<std::sync::atomic::AtomicU64>;
static RUNNING: std::sync::Mutex<Vec<Stopped>> = std::sync::Mutex::new(Vec::new());

fn running() -> std::sync::MutexGuard<'static, Vec<Stopped>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// An analysis that runs, from its start to its end; it asks [`Running::stopped_with`] whether it has to end.
pub struct Running(Stopped);

impl Running {
    pub fn new() -> Running {
        let r: Stopped = Default::default();
        running().push(r.clone());
        Running(r)
    }

    /// The memory that was free (MB) when the guard of the memory ended this analysis; None: it may go on.
    pub fn stopped_with(&self) -> Option<u32> {
        match self.0.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            v => Some((v - 1) as u32),
        }
    }
}

impl Default for Running {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        running().retain(|r| !std::sync::Arc::ptr_eq(r, &self.0));
        // the pages of the matrix go back to the system also after a cancel, not only between the meshes
        release_memory();
    }
}

/// How many analyses run in this process.
pub fn analyses_running() -> usize {
    running().len()
}

/// Ends every analysis that runs, because only `free_mb` of memory is left; false when none had to be told.
pub fn stop_analyses(free_mb: u64) -> bool {
    let mut told = false;
    for r in running().iter() {
        told |= r
            .compare_exchange(
                0,
                free_mb + 1,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_ok();
    }
    told
}

/// What a calculation is expected to cost, the whole of it: the first mesh and the finer ones of the check of the settling.
#[derive(Debug, Clone, Copy)]
pub struct Estimate {
    /// The elements of the first mesh.
    pub elements: usize,
    /// The elements of the finest mesh that the check can make.
    pub elements_max: usize,
    /// The time of all the meshes.
    pub seconds: f64,
    /// The memory at the finest mesh, in MB.
    pub memory_mb: f64,
    /// The memory of the first mesh alone, in MB.
    pub memory_first_mb: f64,
}

/// How many times more elements the rounds of the check have than the first mesh (the bracket: 1, 1.18, 1.45, 2.9 times; the tunnel model: 1, 1.09, 1.46): the rounds that the check makes at most.
pub const ROUND_GROWTH: [f64; 4] = [1.0, 1.2, 1.5, 2.0];

/// The margin on the estimate of the memory (D181): the estimate from the nodes was within 10 % of the measured peaks (`memory_for_nodes_mb`; a body with a thread measured
/// 10 % above it), so 15 % covers that error and the pieces of the program that the estimate does not count (the mesh of the view, the surface, the buffers of the mesher).
pub const MEMORY_MARGIN: f64 = 1.15;
/// The memory that stays free for the system and the rest of the program, MB (D181): a calculation that leaves less than a gigabyte makes the window and the other
/// programs swap. It is a fixed amount and not a share of the free memory: half of the free memory (the rule of D179) refused calculations that fitted with gigabytes to spare.
pub const MEMORY_RESERVE_MB: f64 = 1024.0;

/// Whether a calculation whose estimate is `need_mb` may start with `free_mb` free (D181): the estimate times `MEMORY_MARGIN` and `MEMORY_RESERVE_MB` must fit in the free memory.
pub fn fits_in_memory(need_mb: f64, free_mb: f64) -> bool {
    need_mb * MEMORY_MARGIN + MEMORY_RESERVE_MB <= free_mb
}

/// The largest estimate that fits in `free_mb` by `fits_in_memory` (0 when even the reserve does not fit).
pub fn usable_memory_mb(free_mb: f64) -> f64 {
    ((free_mb - MEMORY_RESERVE_MB) / MEMORY_MARGIN).max(0.0)
}

/// What is decided about the memory of a calculation before it starts (D181).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryCall {
    /// It fits by `fits_in_memory`: it starts.
    Fits,
    /// It does not fit, but the estimate is below the physical memory of the machine: it is not started, and the person may start it anyway (the machine may slow down
    /// much as other programs are swapped out, or the system may end the program).
    Anyway,
    /// The estimate is larger than the physical memory of the machine (or than the limit of its group of processes): it cannot be calculated here.
    Never,
}

/// The decision about a calculation whose estimate is `need_mb`, with `free_mb` free and `total_mb` of physical memory (None: not known, then "anyway" is offered).
pub fn memory_call(need_mb: f64, free_mb: f64, total_mb: Option<f64>) -> MemoryCall {
    if fits_in_memory(need_mb, free_mb) {
        MemoryCall::Fits
    } else if total_mb.is_none_or(|t| need_mb < t) {
        MemoryCall::Anyway
    } else {
        MemoryCall::Never
    }
}

thread_local! {
    static ANYWAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with the checks of the memory of the calculations on this thread relaxed to the physical memory of the machine (D181: "Calculate anyway" of the panel and of the
/// MCP): a mesh whose estimate is below the physical memory is calculated even when it does not fit in the free memory.
pub fn with_memory_anyway<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let before = ANYWAY.with(|a| a.replace(on));
    let r = f();
    ANYWAY.with(|a| a.set(before));
    r
}

/// Whether the calculation on this thread was started with "Calculate anyway" (`with_memory_anyway`).
pub fn memory_anyway() -> bool {
    ANYWAY.with(|a| a.get())
}

/// The nodes of a mesh of ten-node elements per element (the mesher: 1.51 to 1.61 measured on the bracket and on a body with a thread).
pub const NODES_PER_ELEMENT: f64 = 1.56;

/// The memory of a calculation of a mesh of `nodes` nodes, in MB (D179): 150 MB, 5.5 KB per node (the mesh, the matrix, the stress) and the factor of the matrix, eight bytes
/// for each of its numbers, of which there are about 5.5 n^1.5 (the factor grows faster than the mesh: the bracket of the examples, measured: 28 000 nodes 29 million numbers
/// and 0.5 GB at the peak, 59 000 nodes 73 million and 1.07 GB, 218 000 nodes 559 million and 5.65 GB, 379 000 nodes 1 193 million).
pub fn memory_for_nodes_mb(nodes: usize) -> f64 {
    let n = nodes as f64;
    150.0 + 0.0055 * n + 8.0 * 5.5 * n.powf(1.5) / 1.0e6
}

/// The most nodes whose calculation fits in `memory_mb` (the inverse of `memory_for_nodes_mb`).
pub fn nodes_for_memory(memory_mb: f64) -> usize {
    let (mut lo, mut hi) = (0usize, 1usize << 34);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if memory_for_nodes_mb(mid) <= memory_mb {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The memory of a calculation with `elements` elements, in MB (`memory_for_nodes_mb` of the nodes of such a mesh).
pub fn memory_mb(elements: usize) -> f64 {
    memory_for_nodes_mb((elements as f64 * NODES_PER_ELEMENT) as usize)
}

/// The time of one mesh with `elements` elements on `threads` threads of the factorisation, in seconds: the mesher (one thread), the matrix and the stress, and the factorisation that grows with the elements to the power
/// of 1.65. Fitted to the measured runs of the bracket and of the tunnel model (docs/SIMULATION.md); the machine in the measuring was loaded, so it is an estimate within a factor of two.
pub fn round_seconds(elements: usize, threads: usize) -> f64 {
    let n = elements as f64;
    let factor = 4.2 * (n / 24_000.0).powf(1.65);
    let speed = 1.0 + 0.55 * (threads.max(1) as f64 - 1.0).min(7.0);
    0.22e-3 * n + factor / speed
}

/// The cost of a calculation whose first mesh has `elements` elements: the first mesh and the rounds of the check (`ROUND_GROWTH`) on `threads` threads of the factorisation.
pub fn estimate(elements: usize, threads: usize) -> Estimate {
    let max = (elements as f64 * ROUND_GROWTH[3]) as usize;
    let seconds = ROUND_GROWTH
        .iter()
        .map(|g| round_seconds((elements as f64 * g) as usize, threads))
        .sum();
    Estimate {
        elements,
        elements_max: max,
        seconds,
        memory_mb: memory_mb(max),
        memory_first_mb: memory_mb(elements),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_follows_the_measured_peaks() {
        // the bracket of the examples (D179): nodes and the peak of the memory in MB
        for (nodes, peak) in [(28_123, 495.0), (59_244, 1072.0), (217_732, 5648.0)] {
            let m = memory_for_nodes_mb(nodes);
            assert!(
                (m / peak - 1.0).abs() < 0.1,
                "{nodes} nodes: {m:.0} MB against {peak} MB"
            );
        }
        let n = nodes_for_memory(4000.0);
        assert!(memory_for_nodes_mb(n) <= 4000.0 && memory_for_nodes_mb(n + 1) > 4000.0);
    }

    #[test]
    fn the_rule_of_the_memory_starts_what_fits_and_offers_the_rest() {
        let gb = 1024.0;
        // calculations that the rule of D179 (half of the free memory) refused and that fit: 5.8 GB with 10.4 GB free, 7.5 GB with 13.8 GB free
        assert_eq!(
            memory_call(5.8 * gb, 10.4 * gb, Some(33.6 * gb)),
            MemoryCall::Fits
        );
        assert_eq!(
            memory_call(7.5 * gb, 13.8 * gb, Some(33.6 * gb)),
            MemoryCall::Fits
        );
        // 10 GB with 10.6 GB free does not fit, but it is below the physical memory: "Calculate anyway"
        assert_eq!(
            memory_call(10.0 * gb, 10.6 * gb, Some(33.6 * gb)),
            MemoryCall::Anyway
        );
        // 40 GB on a machine of 33.6 GB: never
        assert_eq!(
            memory_call(40.0 * gb, 30.0 * gb, Some(33.6 * gb)),
            MemoryCall::Never
        );
        // the physical memory not known: anyway is offered
        assert_eq!(memory_call(40.0 * gb, 30.0 * gb, None), MemoryCall::Anyway);
        // the border: the estimate times the margin and the reserve
        let free = 9.0 * gb;
        let at = usable_memory_mb(free);
        assert!(fits_in_memory(at, free) && !fits_in_memory(at + 1.0, free));
        assert_eq!(usable_memory_mb(500.0), 0.0);
        // anyway is kept to its thread and ends with it
        assert!(!memory_anyway());
        assert!(with_memory_anyway(true, memory_anyway));
        assert!(!memory_anyway());
    }

    #[test]
    fn the_estimate_grows_with_the_elements() {
        let a = estimate(24_000, 1);
        let b = estimate(100_000, 1);
        assert!(b.seconds > 4.0 * a.seconds && b.memory_mb > 3.0 * a.memory_mb);
        assert!(a.elements_max > a.elements && a.memory_mb > a.memory_first_mb);
        let (p, l) = cores();
        assert!(p >= 1 && l >= p);
    }
}

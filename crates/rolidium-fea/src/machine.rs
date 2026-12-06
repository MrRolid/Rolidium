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

/// The memory that is free for a new calculation (MB): what the system says it can give without swapping. None when the system does not say.
pub fn available_memory_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = t.lines().find(|l| l.starts_with("MemAvailable:"))?;
        let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb / 1024.0)
    }
    #[cfg(windows)]
    {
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
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
            return Some(m.avail_phys as f64 / (1024.0 * 1024.0));
        }
        None
    }
    #[cfg(not(any(target_os = "linux", windows)))]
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

/// The memory of a calculation with `elements` elements, in MB (28 to 40 KB per element, measured: 31 000 elements 1.2 GB, 112 000 4.4 GB, 139 000 5.7 GB).
pub fn memory_mb(elements: usize) -> f64 {
    150.0 + 0.040 * elements as f64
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
    fn the_estimate_grows_with_the_elements() {
        let a = estimate(24_000, 1);
        let b = estimate(100_000, 1);
        assert!(b.seconds > 4.0 * a.seconds && b.memory_mb > 3.0 * a.memory_mb);
        assert!(a.elements_max > a.elements && a.memory_mb > a.memory_first_mb);
        let (p, l) = cores();
        assert!(p >= 1 && l >= p);
    }
}

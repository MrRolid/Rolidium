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

/// What a calculation is expected to cost.
#[derive(Debug, Clone, Copy)]
pub struct Estimate {
    pub elements: usize,
    pub seconds: f64,
    pub memory_mb: f64,
}

/// The number of elements that a body of `volume` mm3 gets with the size `size`. Measured on the bracket (volume 18 520 mm3): 10 757 elements at 3 mm, 16 565 at 2, 24 282 at 1.5, 34 067 at 1.2, 84 756 at 0.95, 139 556 at 0.8, 230 668
/// at 0.65 mm: for fine meshes 3.9 to 4.3 times the volume over the cube of the size (Netgen's tetrahedra are larger than the regular ones of that edge), and a floor of a few thousand where the holes and rounds make the
/// elements smaller than the size. Thin walls make more (the hose adapter, the tunnel model): the estimate is for a body that is not thin.
pub fn estimate_elements(volume: f64, size: f64) -> usize {
    (4.5 * volume.abs() / size.powi(3) + 5000.0) as usize
}

/// The time and the memory of a calculation with `elements` elements on `threads` threads of the factorisation. Fitted to the measured runs of the bracket (24 000 elements 4.2 s of the factorisation on one thread,
/// 140 000 elements 77 s; the mesh 0.2 ms per element; 28 to 34 KB of memory per element), so it is an estimate within a factor of two.
pub fn estimate(elements: usize, threads: usize) -> Estimate {
    let n = elements as f64;
    let factor = 4.2 * (n / 24_000.0).powf(1.65);
    let speed = 1.0 + 0.55 * (threads.max(1) as f64 - 1.0).min(7.0);
    let seconds = 0.2e-3 * n + 0.08e-3 * n + 0.2e-3 * n + factor / speed;
    Estimate {
        elements,
        seconds,
        memory_mb: 120.0 + 0.034 * n,
    }
}

/// The size of elements for which the calculation fits in `memory_mb`.
pub fn size_for_memory(volume: f64, memory_mb: f64) -> f64 {
    let n = ((memory_mb - 120.0) / 0.034 - 5000.0).max(1000.0);
    (4.5 * volume.abs() / n).cbrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_estimate_grows_with_the_elements_and_the_size_for_a_memory_fits() {
        let a = estimate(24_000, 1);
        let b = estimate(100_000, 1);
        assert!(b.seconds > 4.0 * a.seconds && b.memory_mb > 3.0 * a.memory_mb);
        let v = 18_520.0;
        let h = size_for_memory(v, 500.0);
        assert!(estimate(estimate_elements(v, h), 1).memory_mb <= 520.0, "{h}");
        // the bracket: 84 756 elements at 0.95 mm
        let n = estimate_elements(v, 0.95) as f64;
        assert!(n > 0.6 * 84_756.0 && n < 1.6 * 84_756.0, "{n}");
        let (p, l) = cores();
        assert!(p >= 1 && l >= p);
    }
}

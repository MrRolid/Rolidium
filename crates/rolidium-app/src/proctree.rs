// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A child process with everything it starts (for the test of the computer, `computer.rs`): which of them live, how much memory they hold together, and the end of all of them at once.
//! On Linux the child leads a process group of its own; on Windows it is put in a job object, which ends its processes also when this program is ended itself.
#![allow(unsafe_code)]

use std::process::{Child, Command};

pub struct Tree {
    pub child: Child,
    #[cfg(windows)]
    job: win::Job,
}

/// Starts `command` as the root of a tree of its own.
pub fn spawn(command: &mut Command) -> std::io::Result<Tree> {
    #[cfg(unix)]
    {
        std::os::unix::process::CommandExt::process_group(command, 0);
        Ok(Tree {
            child: command.spawn()?,
        })
    }
    #[cfg(windows)]
    {
        let job = win::Job::new()?;
        let mut child = command.spawn()?;
        if let Err(e) = job.take(&child) {
            let _ = child.kill();
            return Err(e);
        }
        Ok(Tree { child, job })
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok(Tree {
            child: command.spawn()?,
        })
    }
}

impl Tree {
    /// The processes of the tree that live now (a child that ended and was waited for is not among them).
    pub fn pids(&self) -> Vec<u32> {
        #[cfg(target_os = "linux")]
        {
            group_members(self.child.id())
        }
        #[cfg(windows)]
        {
            self.job.pids()
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            Vec::new()
        }
    }

    /// The memory that the tree holds (MB).
    pub fn memory_mb(&self) -> u64 {
        self.pids().into_iter().filter_map(memory_of_mb).sum()
    }

    /// Ends every process of the tree and waits for the root.
    pub fn kill(&mut self) {
        #[cfg(unix)]
        if let Ok(g) = i32::try_from(self.child.id()) {
            // SAFETY: a signal to the process group that this program made for the child
            unsafe {
                libc::kill(-g, libc::SIGKILL);
            }
        }
        #[cfg(windows)]
        self.job.end();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(target_os = "linux")]
fn group_members(group: u32) -> Vec<u32> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| {
            // "pid (name) state ppid pgrp ...": the name may hold spaces and brackets
            let Ok(t) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
                return false;
            };
            let Some((_, rest)) = t.rsplit_once(')') else {
                return false;
            };
            let f: Vec<&str> = rest.split_whitespace().collect();
            matches!(f[..], [state, _, pgrp, ..] if state != "Z" && state != "X" && pgrp.parse() == Ok(group))
        })
        .collect()
}

/// The resident memory of a process (MB).
pub fn memory_of_mb(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let t = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
        let pages: u64 = t.split_whitespace().nth(1)?.parse().ok()?;
        Some(pages * 4096 / (1024 * 1024))
    }
    #[cfg(windows)]
    {
        crate::winsys::memory_of_mb(pid)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = pid;
        None
    }
}

/// Ends this process when the program that started it is gone (Linux; on Windows the job object does it): a test that is interrupted must leave no window behind.
pub fn end_with_the_parent() {
    #[cfg(unix)]
    {
        let parent = std::os::unix::process::parent_id();
        let _ = std::thread::Builder::new()
            .name("parent".into())
            .spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                if std::os::unix::process::parent_id() != parent {
                    crate::ending::now(3);
                }
            });
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    type Handle = isize;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    #[repr(C)]
    struct PidList {
        assigned: u32,
        listed: u32,
        ids: [usize; 256],
    }

    extern "system" {
        fn CreateJobObjectW(security: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
        fn QueryInformationJobObject(
            job: Handle,
            class: i32,
            info: *mut c_void,
            len: u32,
            got: *mut u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, code: u32) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }

    const PID_LIST: i32 = 3;
    const EXTENDED_LIMITS: i32 = 9;
    const KILL_ON_CLOSE: u32 = 0x2000;

    pub struct Job(Handle);

    impl Job {
        pub fn new() -> std::io::Result<Job> {
            // SAFETY: no security, no name; the answer is checked
            let h = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
            if h == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let job = Job(h);
            let mut l = ExtendedLimits::default();
            l.basic.flags = KILL_ON_CLOSE;
            // SAFETY: a structure of the size that is given, for the class that takes it
            let ok = unsafe {
                SetInformationJobObject(
                    job.0,
                    EXTENDED_LIMITS,
                    std::ptr::from_ref(&l).cast(),
                    std::mem::size_of::<ExtendedLimits>() as u32,
                )
            };
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }

        pub fn take(&self, child: &std::process::Child) -> std::io::Result<()> {
            // SAFETY: both handles are valid as long as their owners live
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as Handle) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn pids(&self) -> Vec<u32> {
            let mut l = PidList {
                assigned: 0,
                listed: 0,
                ids: [0; 256],
            };
            // SAFETY: a structure of the size that is given, for the class that fills it
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0,
                    PID_LIST,
                    std::ptr::from_mut(&mut l).cast(),
                    std::mem::size_of::<PidList>() as u32,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Vec::new();
            }
            l.ids[..(l.listed as usize).min(256)]
                .iter()
                .map(|p| *p as u32)
                .collect()
        }

        pub fn end(&self) {
            // SAFETY: the job of this object
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is closed once
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn a_tree_ends_with_the_processes_its_root_started() {
        let mut t = super::spawn(std::process::Command::new("sh").args(["-c", "sleep 60 & sleep 60 & wait"]))
            .unwrap();
        let start = std::time::Instant::now();
        while t.pids().len() < 3 && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(t.pids().len(), 3, "the shell and its two children");
        t.kill();
        let start = std::time::Instant::now();
        while !t.pids().is_empty() && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(t.pids().is_empty(), "nothing is left: {:?}", t.pids());
    }
}

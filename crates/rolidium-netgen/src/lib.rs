// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The mesh generator Netgen (the library nglib, LGPL-2.1, linked statically like Open CASCADE; D121). One call: a closed surface of triangles (turned outwards) and the sizes wanted in, the tetrahedra (four
//! corners each) out. Netgen makes its own surface mesh from the triangles (it keeps the sharp edges and puts the triangles into good shape) and fills the body; the nodes of the surface lie on the triangles given.

use std::os::raw::{c_char, c_int};

#[repr(C)]
struct RnMesh {
    np: c_int,
    ne: c_int,
    points: *mut f64,
    tets: *mut c_int,
    err: [c_char; 256],
}

extern "C" {
    fn rn_mesh(
        tris: *const f64,
        ntri: c_int,
        maxh: f64,
        grading: f64,
        local: *const f64,
        nlocal: c_int,
        optsteps: c_int,
        out: *mut RnMesh,
    ) -> c_int;
    fn rn_free(m: *mut RnMesh);
    fn rn_report_stages(on: c_int);
}

#[derive(Debug, thiserror::Error)]
pub enum NetgenError {
    #[error("{0}")]
    Failed(String),
    /// The library ended the process that meshed (it calls `abort` on some surfaces): what it was doing and how the process ended.
    #[error("The mesh generator ended unexpectedly while {stage} ({how})")]
    Crashed { stage: String, how: String },
    #[error("cancelled")]
    Cancelled,
    /// The process of its own could not be started (the program file is gone): the caller meshes in its own process.
    #[error("The mesh generator could not be started: {0}")]
    NotStarted(String),
}

/// The tetrahedra that Netgen made.
#[derive(Debug, Clone, Default)]
pub struct Tets {
    pub points: Vec<[f64; 3]>,
    /// Four corners of every tetrahedron (indices of `points`).
    pub tets: Vec<[u32; 4]>,
}

/// The meshes that run on threads of this process now (a cancelled one runs on: the library cannot be stopped).
static RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The code that the program ends with, when it ended by [`exit`] (else `i32::MIN`: not known).
static EXIT_CODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MIN);
static GUARD: std::sync::Once = std::sync::Once::new();

extern "C" {
    fn atexit(f: extern "C" fn()) -> c_int;
    fn _exit(code: c_int) -> !;
}

/// The end of the process while a mesh runs on a thread (D179). The library keeps its memory in global objects that are destroyed at the end of the process; a mesh that
/// was cancelled runs on and used that memory after it was freed (SIGSEGV at the end, about one run in ten of a test of the server). This runs before those destructors
/// (it is registered after them, at the first mesh): it waits for the meshes, a few seconds when the program said its code (`exit`), else until they end (a test whose
/// code is not known waits rather than lie about it), and then ends the process without the destructors if a mesh still runs.
extern "C" fn wait_for_meshes() {
    use std::sync::atomic::Ordering;
    let code = EXIT_CODE.load(Ordering::SeqCst);
    let limit = if code == i32::MIN {
        std::time::Duration::from_secs(600)
    } else {
        std::time::Duration::from_secs(3)
    };
    let start = std::time::Instant::now();
    while RUNNING.load(Ordering::SeqCst) > 0 && start.elapsed() < limit {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if RUNNING.load(Ordering::SeqCst) > 0 {
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        // SAFETY: ends the process at once, without the destructors of the library that the running mesh still uses
        unsafe { _exit(if code == i32::MIN { 1 } else { code }) };
    }
}

/// The processes of the mesh generator (`mesh_surface_isolated`) that run now, and the flag that tells them to end (the program ends).
static WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static END_WORKERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WORKER_GUARD: std::sync::Once = std::sync::Once::new();

/// Ends the processes of the mesh generator that still run and waits (at most two seconds) until each of them is ended and its end collected (R3-1). Called at the end of the program
/// (`exit`, and at the end of the process by itself): a mesh of a cancelled or given-up calculation is not left running without its program.
pub fn end_workers() {
    use std::sync::atomic::Ordering;
    END_WORKERS.store(true, Ordering::SeqCst);
    let start = std::time::Instant::now();
    while WORKERS.load(Ordering::SeqCst) > 0 && start.elapsed() < std::time::Duration::from_secs(2) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

extern "C" fn end_workers_at_exit() {
    end_workers();
}

/// The processes of the mesh generator that run now.
pub fn workers() -> usize {
    WORKERS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The meshes that run on threads of this process now.
pub fn running() -> usize {
    RUNNING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Ends the program with `code` (as `std::process::exit`), so that the end can be made without the destructors of the library when a cancelled mesh still runs (`wait_for_meshes`).
pub fn exit(code: i32) -> ! {
    EXIT_CODE.store(code, std::sync::atomic::Ordering::SeqCst);
    end_workers();
    std::process::exit(code)
}

struct Running;

impl Running {
    fn begin() -> Running {
        GUARD.call_once(|| {
            // SAFETY: registers a plain function without arguments
            unsafe {
                atexit(wait_for_meshes);
            }
        });
        RUNNING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Fills the body whose surface is `triangles` (three corners each, outward, counter-clockwise) with tetrahedra of about `maxh`; `local` are places where the elements must be smaller: (x, y, z, size).
/// `grading` (0.1 to 1) says how quickly the size may grow away from them. Only one mesh is made at a time in the process.
pub fn mesh_surface(
    triangles: &[[[f64; 3]; 3]],
    maxh: f64,
    grading: f64,
    local: &[[f64; 4]],
) -> Result<Tets, NetgenError> {
    if triangles.is_empty() {
        return Err(NetgenError::Failed("The surface has no triangles".into()));
    }
    let _running = Running::begin();
    let flat: Vec<f64> = triangles.iter().flatten().flatten().copied().collect();
    let loc: Vec<f64> = local.iter().flatten().copied().collect();
    let mut out = RnMesh {
        np: 0,
        ne: 0,
        points: std::ptr::null_mut(),
        tets: std::ptr::null_mut(),
        err: [0; 256],
    };
    // SAFETY: the arrays live for the call, `out` is filled by the call and freed by `rn_free`.
    let rc = unsafe {
        rn_mesh(
            flat.as_ptr(),
            triangles.len() as c_int,
            maxh,
            grading,
            loc.as_ptr(),
            local.len() as c_int,
            std::env::var("ROLIDIUM_NG_OPT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3),
            &mut out,
        )
    };
    if rc != 0 {
        let msg: String = out
            .err
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8 as char)
            .collect();
        unsafe { rn_free(&mut out) };
        return Err(NetgenError::Failed(if msg.is_empty() {
            "Netgen failed".into()
        } else {
            msg
        }));
    }
    let np = out.np.max(0) as usize;
    let ne = out.ne.max(0) as usize;
    // SAFETY: the call made `np` points and `ne` tetrahedra.
    let (pts, tets) = unsafe {
        (
            std::slice::from_raw_parts(out.points, 3 * np),
            std::slice::from_raw_parts(out.tets, 4 * ne),
        )
    };
    let result = Tets {
        points: pts.as_chunks::<3>().0.to_vec(),
        tets: tets
            .as_chunks::<4>()
            .0
            .iter()
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32, t[3] as u32])
            .collect(),
    };
    unsafe { rn_free(&mut out) };
    Ok(result)
}

/// The first argument of the program that makes it a process that only meshes (see `worker_main`).
pub const WORKER_ARG: &str = "--mesh-worker";

const REQUEST: &[u8; 6] = b"RNGI1\n";
const ANSWER: &[u8; 6] = b"RNGO1\n";

fn f64s(v: &[f64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if b.len() < n {
        return None;
    }
    let (a, rest) = b.split_at(n);
    *b = rest;
    Some(a)
}

fn take_u64(b: &mut &[u8]) -> Option<u64> {
    take(b, 8).map(|x| u64::from_le_bytes(x.try_into().unwrap()))
}

fn take_f64s(b: &mut &[u8], n: usize) -> Option<Vec<f64>> {
    take(b, n.checked_mul(8)?).map(|x| {
        x.as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_le_bytes(*c))
            .collect()
    })
}

/// The body of the process that only meshes: `program --mesh-worker <request file> <answer file>`. It reads the surface and the sizes, meshes, and writes the tetrahedra or the message of the library. When the
/// library ends the process (it does on some surfaces), no answer is written and the process that waits sees how it ended. Returns the exit code.
pub fn worker_main(request: &std::path::Path, answer: &std::path::Path) -> i32 {
    let Ok(bytes) = std::fs::read(request) else {
        return 3;
    };
    // for the tests of the program: the file named here holds a number; while it is above zero, it is lowered by one and the process ends the way the library ends it on some surfaces
    if let Some(file) = std::env::var_os("ROLIDIUM_TEST_MESH_FAULT") {
        let left: u32 = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0);
        if left > 0 {
            let _ = std::fs::write(&file, (left - 1).to_string());
            eprintln!("stage: meshing the surface");
            std::process::abort();
        }
    }
    let mut b = &bytes[..];
    let parsed = (|| {
        if take(&mut b, REQUEST.len())? != REQUEST {
            return None;
        }
        let head = take_f64s(&mut b, 2)?;
        let ntri = take_u64(&mut b)? as usize;
        let nlocal = take_u64(&mut b)? as usize;
        let tris = take_f64s(&mut b, ntri.checked_mul(9)?)?;
        let local = take_f64s(&mut b, nlocal.checked_mul(4)?)?;
        Some((head, tris, local))
    })();
    let Some((head, tris, local)) = parsed else {
        return 3;
    };
    let triangles: Vec<[[f64; 3]; 3]> = tris
        .as_chunks::<9>()
        .0
        .iter()
        .map(|t| [[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]])
        .collect();
    let local: Vec<[f64; 4]> = local.as_chunks::<4>().0.to_vec();
    // SAFETY: a flag of the interface, set before the only call
    unsafe { rn_report_stages(1) };
    // the library needs a deep stack on big surfaces
    let made = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || mesh_surface(&triangles, head[0], head[1], &local))
        .ok()
        .and_then(|h| h.join().ok());
    let mut out: Vec<u8> = ANSWER.to_vec();
    match made {
        Some(Ok(m)) => {
            out.push(0);
            out.extend((m.points.len() as u64).to_le_bytes());
            out.extend((m.tets.len() as u64).to_le_bytes());
            for p in &m.points {
                out.extend(f64s(p));
            }
            for t in &m.tets {
                for i in t {
                    out.extend(i.to_le_bytes());
                }
            }
        }
        Some(Err(e)) => {
            out.push(1);
            out.extend(e.to_string().as_bytes());
        }
        None => {
            out.push(1);
            out.extend(b"The mesh generator stopped without an answer");
        }
    }
    if std::fs::write(answer, out).is_err() {
        return 4;
    }
    0
}

fn read_answer(bytes: &[u8]) -> Option<Result<Tets, NetgenError>> {
    let mut b = bytes;
    if take(&mut b, ANSWER.len())? != ANSWER {
        return None;
    }
    if take(&mut b, 1)?[0] != 0 {
        return Some(Err(NetgenError::Failed(String::from_utf8_lossy(b).into_owned())));
    }
    let np = take_u64(&mut b)? as usize;
    let ne = take_u64(&mut b)? as usize;
    let points = take_f64s(&mut b, np.checked_mul(3)?)?;
    let tets = take(&mut b, ne.checked_mul(16)?)?;
    Some(Ok(Tets {
        points: points.as_chunks::<3>().0.to_vec(),
        tets: tets
            .as_chunks::<16>()
            .0
            .iter()
            .map(|t| {
                let i = |k: usize| u32::from_le_bytes(t[4 * k..4 * k + 4].try_into().unwrap());
                [i(0), i(1), i(2), i(3)]
            })
            .collect(),
    }))
}

fn how_it_ended(status: std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = status.signal() {
            let name = match s {
                6 => " (abort)",
                11 => " (a wrong address)",
                8 => " (a division)",
                9 => " (killed)",
                _ => "",
            };
            return format!("signal {s}{name}");
        }
    }
    match status.code() {
        Some(c) => format!("exit code {c}"),
        None => "no exit code".into(),
    }
}

/// `mesh_surface` in a process of its own (`worker` is a program that calls `worker_main` when its first argument is `WORKER_ARG`): when the library ends the process, the caller gets `Crashed` and goes on, and
/// `stop` ends the meshing at once (the process is killed), which the library cannot do by itself.
pub fn mesh_surface_isolated(
    worker: &std::path::Path,
    triangles: &[[[f64; 3]; 3]],
    maxh: f64,
    grading: f64,
    local: &[[f64; 4]],
    stop: &dyn Fn() -> bool,
) -> Result<Tets, NetgenError> {
    use std::io::Read;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if triangles.is_empty() {
        return Err(NetgenError::Failed("The surface has no triangles".into()));
    }
    let stem = std::env::temp_dir().join(format!(
        "rolidium-mesh-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let (request, answer) = (stem.with_extension("in"), stem.with_extension("out"));
    struct Tidy(std::path::PathBuf, std::path::PathBuf);
    impl Drop for Tidy {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_file(&self.1);
        }
    }
    let _tidy = Tidy(request.clone(), answer.clone());
    let mut bytes: Vec<u8> = REQUEST.to_vec();
    bytes.extend(f64s(&[maxh, grading]));
    bytes.extend((triangles.len() as u64).to_le_bytes());
    bytes.extend((local.len() as u64).to_le_bytes());
    for t in triangles {
        for p in t {
            bytes.extend(f64s(p));
        }
    }
    for l in local {
        bytes.extend(f64s(l));
    }
    std::fs::write(&request, bytes).map_err(|e| {
        NetgenError::Failed(format!(
            "The surface could not be handed to the mesh generator: {e}"
        ))
    })?;
    let mut child = std::process::Command::new(worker)
        .arg(WORKER_ARG)
        .arg(&request)
        .arg(&answer)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| NetgenError::NotStarted(e.to_string()))?;
    // R3-1: the process is counted while it runs, and its end is always collected (`wait`) before this returns, also when it is cancelled, when it cannot be watched and when
    // the program ends (`end_workers`); an end that is never collected stays in the table of the system as "<defunct>" for as long as the program runs
    WORKER_GUARD.call_once(|| {
        // SAFETY: registers a plain function without arguments
        unsafe {
            atexit(end_workers_at_exit);
        }
    });
    struct Counted;
    impl Drop for Counted {
        fn drop(&mut self) {
            WORKERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    WORKERS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let _counted = Counted;
    // what the process says on stderr (the names of the steps): read on a thread so that the pipe never fills
    let said = child.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = e.read_to_string(&mut text);
            text
        })
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if stop() || END_WORKERS.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(NetgenError::Cancelled);
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(NetgenError::Failed(format!(
                    "The mesh generator could not be watched: {e}"
                )));
            }
        }
    };
    let said = said.and_then(|h| h.join().ok()).unwrap_or_default();
    if status.success() {
        if let Some(r) = std::fs::read(&answer).ok().and_then(|b| read_answer(&b)) {
            return r;
        }
        return Err(NetgenError::Failed("The mesh generator gave no answer".into()));
    }
    let stage = said
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("stage: "))
        .unwrap_or("starting")
        .to_string();
    Err(NetgenError::Crashed {
        stage,
        how: how_it_ended(status),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box 10 x 8 x 6 as twelve triangles.
    fn box_triangles() -> Vec<[[f64; 3]; 3]> {
        let p = |x: f64, y: f64, z: f64| [x * 10.0, y * 8.0, z * 6.0];
        let q = [
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 1.0),
            p(1.0, 1.0, 1.0),
            p(0.0, 1.0, 1.0),
        ];
        let t = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        t.iter().map(|i| [q[i[0]], q[i[1]], q[i[2]]]).collect()
    }

    #[test]
    fn a_box_is_filled_and_the_volume_is_right() {
        let m = mesh_surface(&box_triangles(), 2.0, 0.3, &[]).unwrap();
        assert!(m.tets.len() > 50, "{} tetrahedra", m.tets.len());
        let mut vol = 0.0;
        for t in &m.tets {
            let p: Vec<[f64; 3]> = t.iter().map(|i| m.points[*i as usize]).collect();
            let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let c = [p[3][0] - p[0][0], p[3][1] - p[0][1], p[3][2] - p[0][2]];
            let v = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
            vol += v.abs();
        }
        assert!((vol - 480.0).abs() < 1e-6, "{vol}");
    }

    #[test]
    fn a_surface_that_is_not_closed_is_refused() {
        let mut t = box_triangles();
        t.truncate(10);
        assert!(mesh_surface(&t, 2.0, 0.3, &[]).is_err());
    }
}

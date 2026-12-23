// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The solution of the system of the analysis (D123): the sparse Cholesky factorisation of the library `faer` with an ordering of the unknowns of our own, and the work on a thread that the person can leave.
//!
//! **The ordering.** The cost of a sparse factorisation depends on the order of the unknowns (the fill: George, "Nested dissection of a regular finite element mesh", SIAM J. Numer. Anal. 10, 1973; the
//! textbooks of sparse direct methods, e.g. Davis, "Direct Methods for Sparse Linear Systems", 2006). The nodes of the mesh are put in the order of a nested dissection by coordinates: the nodes are cut by a plane
//! through the middle of the longest side of their box, the nodes of one half that touch the other half are the separator, the halves are ordered the same way, and the separator comes last. The unknowns of one
//! node stay together. The default ordering of the library (approximate minimum degree) is the other candidate; `ROLIDIUM_FEA_ORDER=amd` takes it.
//!
//! **The thread.** The factorisation runs on a thread of its own and the caller waits for it in small steps, asking whether to stop; a calculation that is stopped is told so and let go: the thread ends at its
//! next look at the flag (between the stages and at every supernode) and gives its memory back (R3-7), and the window does not wait for it.

use crate::mesh::TetMesh;
use faer::sparse::linalg::cholesky::{factorize_symbolic_cholesky, SymmetricOrdering};
use faer::sparse::SparseColMat;
use faer::Side;
use std::sync::atomic::{AtomicBool, Ordering};

/// The nodes of the mesh in the order of a nested dissection by coordinates (a node of the list is a node of the mesh).
pub fn nested_dissection(mesh: &TetMesh) -> Vec<u32> {
    let n = mesh.nodes.len();
    // the neighbours of every node: the nodes that share an element
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in &mesh.tets {
        for &a in t {
            for &b in t {
                if a != b {
                    adj[a as usize].push(b);
                }
            }
        }
    }
    for l in &mut adj {
        l.sort_unstable();
        l.dedup();
    }
    let mut order: Vec<u32> = Vec::with_capacity(n);
    // which part a node is in during one cut: 0 not in the set, 1 first half, 2 second half
    let mut side = vec![0u8; n];
    let all: Vec<u32> = (0..n as u32).collect();
    // an explicit stack: (nodes, ordered after the others) so that a separator is written after the halves
    enum Job {
        Cut(Vec<u32>),
        Emit(Vec<u32>),
    }
    let mut stack = vec![Job::Cut(all)];
    while let Some(job) = stack.pop() {
        match job {
            Job::Emit(v) => order.extend(v),
            Job::Cut(set) => {
                if set.len() <= 48 {
                    order.extend(set);
                    continue;
                }
                let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
                for &v in &set {
                    let p = mesh.nodes[v as usize];
                    for c in 0..3 {
                        lo[c] = lo[c].min(p[c]);
                        hi[c] = hi[c].max(p[c]);
                    }
                }
                let axis = (0..3)
                    .max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b])))
                    .unwrap_or(0);
                let mut sorted = set;
                sorted.sort_unstable_by(|a, b| {
                    mesh.nodes[*a as usize][axis]
                        .total_cmp(&mesh.nodes[*b as usize][axis])
                        .then(a.cmp(b))
                });
                let half = sorted.len() / 2;
                for (i, &v) in sorted.iter().enumerate() {
                    side[v as usize] = if i < half { 1 } else { 2 };
                }
                // the separator: the nodes of the first half that touch the second
                let (mut first, mut separator, mut second) = (Vec::new(), Vec::new(), Vec::new());
                for &v in &sorted[..half] {
                    if adj[v as usize].iter().any(|w| side[*w as usize] == 2) {
                        separator.push(v);
                    } else {
                        first.push(v);
                    }
                }
                for &v in &sorted[half..] {
                    second.push(v);
                }
                for &v in &sorted {
                    side[v as usize] = 0;
                }
                // popped in the reverse order: the first half, the second half, then the separator
                stack.push(Job::Emit(separator));
                stack.push(Job::Cut(second));
                stack.push(Job::Cut(first));
            }
        }
    }
    debug_assert_eq!(order.len(), n);
    order
}

/// The nodes of the mesh in the order of the nested dissection of METIS (Karypis and Kumar, "A fast and high quality multilevel scheme for partitioning irregular graphs", SIAM J. Sci. Comput. 20, 1998; the
/// library is Apache-2.0, built from its C source by the crate `metis-sys`): the order that makes the fill of the factor small on the graph of the nodes of the mesh. None when the library fails.
pub fn metis_order(mesh: &TetMesh) -> Option<Vec<u32>> {
    let n = mesh.nodes.len();
    let mut adj: Vec<Vec<i32>> = vec![Vec::new(); n];
    for t in &mesh.tets {
        for &a in t {
            for &b in t {
                if a != b {
                    adj[a as usize].push(b as i32);
                }
            }
        }
    }
    let mut xadj: Vec<i32> = Vec::with_capacity(n + 1);
    let mut adjncy: Vec<i32> = Vec::new();
    xadj.push(0);
    for l in &mut adj {
        l.sort_unstable();
        l.dedup();
        adjncy.extend_from_slice(l);
        xadj.push(adjncy.len() as i32);
    }
    let mut perm = vec![0i32; n];
    let mut iperm = vec![0i32; n];
    let mut nvtxs = n as i32;
    // SAFETY: the arrays have the sizes that METIS_NodeND documents (n + 1 and 2 m entries for the graph, n for the two permutations) and live over the call; the options are the defaults
    let status = unsafe {
        let mut options = [0i32; 40];
        metis_sys::METIS_SetDefaultOptions(options.as_mut_ptr());
        metis_sys::METIS_NodeND(
            &mut nvtxs,
            xadj.as_mut_ptr(),
            adjncy.as_mut_ptr(),
            std::ptr::null_mut(),
            options.as_mut_ptr(),
            perm.as_mut_ptr(),
            iperm.as_mut_ptr(),
        )
    };
    if status != 1 {
        return None;
    }
    // iperm[v] is the place of the node v in the order
    let mut order = vec![0u32; n];
    for (v, &p) in iperm.iter().enumerate() {
        order[p as usize] = v as u32;
    }
    Some(order)
}

/// How many threads the factorisation gets (D134). `ROLIDIUM_FEA_THREADS` says (and sets the threads of the other stages as well), then the setting "Calculation threads" of the program, else the real cores of the machine for
/// a system that is big enough. The factorisation is our own layer over the dense kernels of `faer` (`parfactor`): the independent subtrees of the elimination tree go to the threads, the big supernodes near the root are
/// split among them. (The library alone, which splits only the dense blocks, was slower with every thread added: 3.9 s on one thread, 7.9 s on two, 30 s on eight, measured on 125 000 unknowns.)
pub fn threads_for_factorisation(unknowns: usize) -> usize {
    if let Some(n) = std::env::var("ROLIDIUM_FEA_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return n.max(1);
    }
    automatic_threads(
        THREAD_SETTING.load(std::sync::atomic::Ordering::Relaxed),
        unknowns,
    )
}

/// The threads of the factorisation when the setting says `setting` (0: automatic) for a system of `unknowns`: the real cores of the machine (not the logical ones of the simultaneous multithreading: the dense kernels
/// have nothing to gain from them), at most eight, and one for a small system, where the threads cost more than they save.
pub fn automatic_threads(setting: usize, unknowns: usize) -> usize {
    if setting > 0 {
        return setting.min(64);
    }
    if unknowns < 30_000 {
        return 1;
    }
    crate::machine::cores().0.clamp(1, 8)
}

static THREAD_SETTING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The setting "Calculation threads" of the program (0: automatic): the threads of the stages of the analysis that scale (the matrix, the stress) follow it.
pub fn set_thread_setting(n: usize) {
    THREAD_SETTING.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// How many threads put the matrix together and recover the stress: `ROLIDIUM_FEA_THREADS` when that is set, else the setting "Calculation threads" of the program when it is not automatic, else the cores that the machine
/// has (at most eight); one for a small mesh.
pub fn threads_for_assembly(elements: usize) -> usize {
    if let Some(n) = std::env::var("ROLIDIUM_FEA_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return n.max(1);
    }
    let setting = THREAD_SETTING.load(std::sync::atomic::Ordering::Relaxed);
    if setting > 0 {
        return setting.min(64);
    }
    if elements < 2000 {
        return 1;
    }
    crate::machine::cores().0.clamp(1, 8)
}

/// The matrix in the column form from the entries (the entries that fall on one place are added). One part of the entries: see `csc_from_parts`.
pub fn csc_from_triplets(
    triplets: &[faer::sparse::Triplet<usize, usize, f64>],
    n: usize,
    threads: usize,
) -> SparseColMat<usize, f64> {
    csc_from_parts(&[triplets], n, threads)
}

/// The matrix in the column form from the entries of several parts (the parts are in the order of the elements; the entries that fall on one place are added in the order that they come in, so the sum does not
/// depend on the number of the threads). Every thread takes a run of the columns and reads all the parts straight through twice (counting, then putting the entries into its own columns), then sorts and adds
/// the entries of each of its columns: no step runs on one thread over the whole matrix, and the parts need not be joined first (the join was a copy of the whole on one thread; with the scatter by column it took
/// seconds for a big mesh: 1.5 s of 2.2 s of the matrix at 78 000 elements).
pub fn csc_from_parts(
    parts: &[&[faer::sparse::Triplet<usize, usize, f64>]],
    n: usize,
    threads: usize,
) -> SparseColMat<usize, f64> {
    let total: usize = parts.iter().map(|p| p.len()).sum();
    let workers = if total < 200_000 { 1 } else { threads.clamp(1, 16) };
    // the runs of the columns have about the same number of entries (the lower triangle has many more in the first columns than in the last: equal runs of columns would leave most of the work to the first thread)
    let mut bounds = vec![0usize; workers + 1];
    // the number of the entries of every column (known when the work is shared among threads: the threads need not count again)
    let mut col_counts: Vec<u32> = Vec::new();
    if workers > 1 {
        let per_part: Vec<Vec<u32>> = std::thread::scope(|sc| {
            let handles: Vec<_> = parts
                .iter()
                .map(|part| {
                    sc.spawn(move || {
                        let mut c = vec![0u32; n];
                        for t in part.iter() {
                            c[t.col] += 1;
                        }
                        c
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a thread of the matrix failed"))
                .collect()
        });
        col_counts = (0..n)
            .map(|c| per_part.iter().map(|p| p[c]).sum::<u32>())
            .collect();
        drop(per_part);
        let mut acc = 0usize;
        let mut w = 1usize;
        for c in 0..n {
            acc += col_counts[c] as usize;
            while w < workers && acc * workers >= total * w {
                bounds[w] = c + 1;
                w += 1;
            }
        }
        while w <= workers {
            bounds[w] = n;
            w += 1;
        }
    } else {
        bounds[1] = n;
    }
    // the result of a thread: the number of the entries left in each column of its run, and the rows and the values of them
    type Run = (Vec<usize>, Vec<u32>, Vec<f64>);
    let make = |c0: usize, c1: usize| -> Run {
        let width = c1 - c0;
        let mut start = vec![0usize; width + 1];
        if col_counts.is_empty() {
            for part in parts {
                for t in part.iter() {
                    if t.col >= c0 && t.col < c1 {
                        start[t.col - c0 + 1] += 1;
                    }
                }
            }
        } else {
            for c in 0..width {
                start[c + 1] = col_counts[c0 + c] as usize;
            }
        }
        for c in 0..width {
            start[c + 1] += start[c];
        }
        let mut fill = start.clone();
        let mut entries: Vec<(u32, f64)> = vec![(0, 0.0); start[width]];
        for part in parts {
            for t in part.iter() {
                if t.col >= c0 && t.col < c1 {
                    let c = t.col - c0;
                    entries[fill[c]] = (t.row as u32, t.val);
                    fill[c] += 1;
                }
            }
        }
        drop(fill);
        let mut lens = vec![0usize; width];
        let mut rows: Vec<u32> = Vec::with_capacity(entries.len());
        let mut vals: Vec<f64> = Vec::with_capacity(entries.len());
        for c in 0..width {
            let col = &mut entries[start[c]..start[c + 1]];
            // a stable sort: the entries of one place are added in the order of the elements
            col.sort_by_key(|e| e.0);
            let mut w = 0usize;
            for r in 0..col.len() {
                if w > 0 && col[w - 1].0 == col[r].0 {
                    col[w - 1].1 += col[r].1;
                } else {
                    col[w] = col[r];
                    w += 1;
                }
            }
            lens[c] = w;
            for e in &col[..w] {
                rows.push(e.0);
                vals.push(e.1);
            }
        }
        (lens, rows, vals)
    };
    let t_log = std::time::Instant::now();
    let runs: Vec<Run> = if workers == 1 {
        vec![make(0, n)]
    } else {
        std::thread::scope(|sc| {
            let handles: Vec<_> = (0..workers)
                .map(|w| {
                    let (c0, c1) = (bounds[w], bounds[w + 1]);
                    let make = &make;
                    sc.spawn(move || {
                        let t = std::time::Instant::now();
                        let r = make(c0, c1);
                        if std::env::var_os("ROLIDIUM_ASSEMBLY_LOG").is_some() {
                            eprintln!(
                                "  run {w}: columns {c0}..{c1}, {} left, {:.3} s",
                                r.1.len(),
                                t.elapsed().as_secs_f64()
                            );
                        }
                        r
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a thread of the matrix failed"))
                .collect()
        })
    };
    let t_runs = t_log.elapsed().as_secs_f64();
    let nnz: usize = runs.iter().map(|r| r.1.len()).sum();
    let mut col_ptr = Vec::with_capacity(n + 1);
    col_ptr.push(0usize);
    let mut row_idx: Vec<usize> = Vec::with_capacity(nnz);
    let mut values: Vec<f64> = Vec::with_capacity(nnz);
    for (lens, rows, vals) in &runs {
        for l in lens {
            col_ptr.push(col_ptr.last().copied().unwrap_or(0) + l);
        }
        row_idx.extend(rows.iter().map(|r| *r as usize));
        values.extend_from_slice(vals);
    }
    if std::env::var_os("ROLIDIUM_ASSEMBLY_LOG").is_some() {
        eprintln!("matrix: {workers} threads, the runs {t_runs:.3} s, the join {:.3} s, {total} entries, {nnz} left", t_log.elapsed().as_secs_f64() - t_runs);
    }
    let symbolic = faer::sparse::SymbolicSparseColMat::new_checked(n, n, col_ptr, None, row_idx);
    SparseColMat::new(symbolic, values)
}

/// The time of the stages of one solution (seconds) and the threads that the library was allowed.
#[derive(Debug, Clone, Copy, Default)]
pub struct SolveTimes {
    /// The matrix made from its entries.
    pub build_s: f64,
    /// The order of the unknowns (METIS), made on the thread of the solution so that Cancel does not wait for it.
    pub order_s: f64,
    /// The analysis of the structure of the matrix with the order of the unknowns.
    pub symbolic_s: f64,
    /// The numeric factorisation (the part that costs the most).
    pub factor_s: f64,
    /// The substitution forwards and backwards.
    pub back_s: f64,
    pub threads: usize,
}

/// Why a solution did not come.
#[derive(Debug)]
pub enum SolveError {
    Stopped,
    /// The matrix is not positive definite (`NOT_POSITIVE`), or the thread of the factorisation ended without a result.
    Failed(String),
    /// The factor of the matrix (`numbers` of them) with what the process holds needs `need_mb`, more than the limit (D179).
    Memory {
        numbers: usize,
        need_mb: f64,
    },
}

/// What `SolveError::Failed` says when the factorisation found the matrix not positive definite.
pub const NOT_POSITIVE: &str = "not positive definite";

/// Solves `mat x = rhs` (the lower triangle of a symmetric positive definite matrix) by the Cholesky factorisation with the order of the unknowns `order` (the unknown that comes `i`-th; None: the default of the
/// library). The work is done on a thread; `stop` is asked every 50 ms and a `true` lets the thread go and returns `Stopped`.
/// The order of the unknowns, made on the thread of the solution (None: the default of the library).
pub type OrderJob = Box<dyn FnOnce() -> Option<Vec<usize>> + Send>;

pub fn solve_spd(
    triplets: Vec<Vec<faer::sparse::Triplet<usize, usize, f64>>>,
    n: usize,
    rhs: Vec<f64>,
    order: OrderJob,
    limit_mb: Option<f64>,
    stop: &dyn Fn() -> bool,
) -> Result<(Vec<f64>, SolveTimes), SolveError> {
    let (tx, rx) = std::sync::mpsc::channel();
    let left = std::sync::Arc::new(AtomicBool::new(false));
    let left_there = left.clone();
    std::thread::Builder::new()
        .name("rolidium-factorisation".into())
        .stack_size(64 << 20)
        .spawn(move || {
            let r = factor_and_solve(triplets, n, rhs, order, limit_mb, &left_there);
            let let_go = left_there.load(Ordering::Relaxed);
            let _ = tx.send(r);
            if let_go {
                // nobody waits any more: what the factorisation held goes back to the system
                crate::machine::release_memory();
            }
        })
        .map_err(|e| SolveError::Failed(e.to_string()))?;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(r) => return r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if stop() {
                    // the thread ends at its next look (R3-7: it was let go without a word before, computed to the end at full load and its memory went on growing)
                    left.store(true, Ordering::Relaxed);
                    return Err(SolveError::Stopped);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(SolveError::Failed(
                    "the thread of the factorisation stopped".into(),
                ))
            }
        }
    }
}

fn factor_and_solve(
    triplets: Vec<Vec<faer::sparse::Triplet<usize, usize, f64>>>,
    n: usize,
    rhs: Vec<f64>,
    order: OrderJob,
    limit_mb: Option<f64>,
    cancel: &AtomicBool,
) -> Result<(Vec<f64>, SolveTimes), SolveError> {
    let go_on = || match cancel.load(Ordering::Relaxed) {
        true => Err(SolveError::Stopped),
        false => Ok(()),
    };
    // the matrix is made from its entries here, on the thread that can be left (it takes seconds for a big mesh)
    let t_build = std::time::Instant::now();
    let build_threads = threads_for_assembly(n / 3);
    let mat = csc_from_parts(
        &triplets.iter().map(|p| p.as_slice()).collect::<Vec<_>>(),
        n,
        build_threads,
    );
    let t_drop = std::time::Instant::now();
    drop(triplets);
    if std::env::var_os("ROLIDIUM_ASSEMBLY_LOG").is_some() {
        eprintln!(
            "matrix: the entries dropped in {:.3} s",
            t_drop.elapsed().as_secs_f64()
        );
    }
    let build_s = t_build.elapsed().as_secs_f64();
    let mat = &mat;
    let par = faer::get_global_parallelism();
    go_on()?;
    let t_order = std::time::Instant::now();
    let order = order();
    let order_s = t_order.elapsed().as_secs_f64();
    go_on()?;
    let t0 = std::time::Instant::now();
    let mut inverse: Vec<usize>;
    let ordering = match &order {
        Some(fwd) if fwd.len() == n => {
            inverse = vec![0usize; n];
            for (i, &o) in fwd.iter().enumerate() {
                inverse[o] = i;
            }
            if std::env::var_os("ROLIDIUM_FEA_SWAP").is_some() {
                SymmetricOrdering::Custom(faer::perm::PermRef::new_checked(&inverse, fwd, n))
            } else {
                SymmetricOrdering::Custom(faer::perm::PermRef::new_checked(fwd, &inverse, n))
            }
        }
        _ => SymmetricOrdering::Amd,
    };
    let symbolic = factorize_symbolic_cholesky(mat.symbolic(), Side::Lower, ordering, Default::default())
        .map_err(|e| SolveError::Failed(format!("{e:?}")))?;
    let symbolic_s = t0.elapsed().as_secs_f64();
    go_on()?;
    // the size of the factor is known now, before it is made: with what the process holds it must stay within the limit (the estimate from the nodes was checked before; this is exact)
    if let Some(limit) = limit_mb {
        let held = crate::machine::resident_memory_mb().unwrap_or(0.0);
        let need = held + symbolic.len_val() as f64 * 8.0 / 1.0e6;
        if need > limit {
            return Err(SolveError::Memory {
                numbers: symbolic.len_val(),
                need_mb: need,
            });
        }
    }
    let t1 = std::time::Instant::now();
    let mut values = vec![0.0f64; symbolic.len_val()];
    let threads_wanted = threads_for_factorisation(n);
    let mut par_info = None;
    let mut done = false;
    {
        if let (faer::sparse::linalg::cholesky::SymbolicCholeskyRaw::Supernodal(sn), Some(perm)) =
            (symbolic.raw(), symbolic.perm())
        {
            // the matrix in the order of the symbolic structure (the new index of an old one is `inverse`), the lower triangle
            let (_, inv) = perm.arrays();
            let mut permuted: Vec<faer::sparse::Triplet<usize, usize, f64>> =
                Vec::with_capacity(mat.compute_nnz());
            for j in 0..n {
                for (i, v) in mat.row_idx_of_col(j).zip(mat.val_of_col(j)) {
                    let (a, b) = (inv[i], inv[j]);
                    permuted.push(faer::sparse::Triplet {
                        row: a.max(b),
                        col: a.min(b),
                        val: *v,
                    });
                }
            }
            let pm = csc_from_triplets(&permuted, n, build_threads);
            drop(permuted);
            match crate::parfactor::factorize_llt(sn, pm.as_ref(), &mut values, threads_wanted, cancel) {
                Ok(info) => {
                    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
                        eprintln!("parfactor: {info:?}");
                    }
                    par_info = Some(info);
                    done = true;
                }
                Err(None) => return Err(SolveError::Stopped),
                Err(Some(_)) => return Err(SolveError::Failed(NOT_POSITIVE.into())),
            }
        }
    }
    // the scratch of the factorisation of the library only when the library factorises (it was made also when our own layer had done it: memory for nothing)
    let mut buffer = dyn_stack::MemBuffer::new(if done {
        dyn_stack::StackReq::EMPTY
    } else {
        symbolic.factorize_numeric_llt_scratch::<f64>(par, Default::default())
    });
    let llt = if done {
        faer::sparse::linalg::cholesky::LltRef::new(&symbolic, &values)
    } else {
        symbolic
            .factorize_numeric_llt::<f64>(
                &mut values,
                mat.as_ref(),
                Side::Lower,
                Default::default(),
                par,
                dyn_stack::MemStack::new(&mut buffer),
                Default::default(),
            )
            .map_err(|_| SolveError::Failed(NOT_POSITIVE.into()))?
    };
    let factor_s = t1.elapsed().as_secs_f64();
    let t2 = std::time::Instant::now();
    let mut x = faer::Mat::<f64>::from_fn(n, 1, |i, _| rhs[i]);
    let mut buffer = dyn_stack::MemBuffer::new(symbolic.solve_in_place_scratch::<f64>(1, par));
    llt.solve_in_place_with_conj(
        faer::Conj::No,
        x.as_mut(),
        par,
        dyn_stack::MemStack::new(&mut buffer),
    );
    let threads = match par_info {
        Some(i) => i.threads,
        None => match par {
            faer::Par::Seq => 1,
            faer::Par::Rayon(k) => k.get(),
        },
    };
    Ok((
        (0..n).map(|i| x[(i, 0)]).collect(),
        SolveTimes {
            build_s,
            order_s,
            symbolic_s,
            factor_s,
            back_s: t2.elapsed().as_secs_f64(),
            threads,
        },
    ))
}

// (what these tests read, the threads and the memory of the process, is told in /proc)
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// The matrix of a grid of `m` x `m` x `m` points (every point 6 and its neighbours -1), the lower triangle.
    fn grid(m: usize) -> (Vec<faer::sparse::Triplet<usize, usize, f64>>, usize) {
        let mut t = Vec::new();
        for i in 0..m * m * m {
            t.push(faer::sparse::Triplet {
                row: i,
                col: i,
                val: 6.1,
            });
            for (step, there) in [(1, i % m), (m, i / m % m), (m * m, i / m / m)] {
                if there + 1 < m {
                    t.push(faer::sparse::Triplet {
                        row: i + step,
                        col: i,
                        val: -1.0,
                    });
                }
            }
        }
        (t, m * m * m)
    }

    /// A solution that is stopped stops (R3-7): its thread ends soon and its memory goes back. It used to compute to the end with nobody waiting for it.
    #[test]
    fn a_stopped_factorisation_ends_and_gives_its_memory_back() {
        let works = || {
            std::fs::read_dir("/proc/self/task")
                .unwrap()
                .flatten()
                .filter(|t| {
                    std::fs::read_to_string(t.path().join("comm"))
                        .is_ok_and(|n| n.starts_with("rolidium-factor"))
                })
                .count()
        };
        let order = || -> OrderJob { Box::new(|| None) };
        // (the threads of the pool of the library are made by the first solution, take its name and stay)
        let (t, n) = grid(12);
        solve_spd(vec![t], n, vec![1.0; n], order(), None, &|| false).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let pool = works();
        let (t, n) = grid(56);
        let before = crate::machine::resident_memory_mb().unwrap();
        // it is stopped when the factor is being filled: the memory grew by 300 MB
        let t0 = std::time::Instant::now();
        let grown = std::cell::Cell::new(0.0);
        let r = solve_spd(vec![t], n, vec![1.0; n], order(), None, &|| {
            grown.set(crate::machine::resident_memory_mb().unwrap() - before);
            grown.get() > 300.0
        });
        assert!(
            matches!(r, Err(SolveError::Stopped)),
            "it was stopped in the middle ({:?} s)",
            t0.elapsed()
        );
        assert!(works() > pool, "it computes on threads of its own");
        let t0 = std::time::Instant::now();
        while works() > pool && t0.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let took = t0.elapsed().as_secs_f64();
        let after = crate::machine::resident_memory_mb().unwrap() - before;
        println!(
            "grown by {:.0} MB, the thread ended after {took:.2} s, {after:.0} MB are left",
            grown.get()
        );
        assert!(took < 5.0, "the thread went on for {took:.1} s");
        assert!(after < 100.0, "{after:.0} MB stay");
    }
}

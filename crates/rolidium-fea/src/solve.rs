// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The solution of the system of the analysis (D123): the sparse Cholesky factorisation of the library `faer` with an ordering of the unknowns of our own, and the work on a thread that the person can leave.
//!
//! **The ordering.** The cost of a sparse factorisation depends on the order of the unknowns (the fill: George, "Nested dissection of a regular finite element mesh", SIAM J. Numer. Anal. 10, 1973; the
//! textbooks of sparse direct methods, e.g. Davis, "Direct Methods for Sparse Linear Systems", 2006). The nodes of the mesh are put in the order of a nested dissection by coordinates: the nodes are cut by a plane
//! through the middle of the longest side of their box, the nodes of one half that touch the other half are the separator, the halves are ordered the same way, and the separator comes last. The unknowns of one
//! node stay together. The default ordering of the library (approximate minimum degree) is the other candidate; `ROLIDIUM_FEA_ORDER=amd` takes it.
//!
//! **The thread.** The factorisation cannot be interrupted from inside, so it runs on a thread of its own and the caller waits for it in small steps, asking whether to stop; a calculation that is stopped is let
//! go (the thread finishes and frees its memory by itself), and the window does not wait for it.

use crate::mesh::TetMesh;
use faer::sparse::linalg::cholesky::{factorize_symbolic_cholesky, SymmetricOrdering};
use faer::sparse::SparseColMat;
use faer::Side;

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

/// The matrix in the column form from the entries (the entries that fall on one place are added): counted and scattered by column, then the rows of every column sorted and added on `threads` threads. The
/// builder of the library does the same on one thread and takes seconds for a big mesh.
pub fn csc_from_triplets(
    triplets: &[faer::sparse::Triplet<usize, usize, f64>],
    n: usize,
    threads: usize,
) -> SparseColMat<usize, f64> {
    let mut start = vec![0usize; n + 1];
    for t in triplets {
        start[t.col + 1] += 1;
    }
    for c in 0..n {
        start[c + 1] += start[c];
    }
    let mut fill = start.clone();
    let mut entries: Vec<(u32, f64)> = vec![(0, 0.0); triplets.len()];
    for t in triplets {
        entries[fill[t.col]] = (t.row as u32, t.val);
        fill[t.col] += 1;
    }
    drop(fill);
    // sort and add the entries of every column; `lens[c]` is the number left in the column
    let mut lens = vec![0usize; n];
    let workers = threads.clamp(1, 16);
    let chunk = n.div_ceil(workers).max(1);
    {
        let start = &start;
        let mut rest: &mut [(u32, f64)] = &mut entries;
        let mut lens_rest: &mut [usize] = &mut lens;
        std::thread::scope(|sc| {
            let mut c0 = 0;
            while c0 < n {
                let c1 = (c0 + chunk).min(n);
                let len = start[c1] - start[c0];
                let (mine, others) = rest.split_at_mut(len);
                rest = others;
                let (my_lens, other_lens) = lens_rest.split_at_mut(c1 - c0);
                lens_rest = other_lens;
                sc.spawn(move || {
                    let base = start[c0];
                    for c in c0..c1 {
                        let col = &mut mine[start[c] - base..start[c + 1] - base];
                        col.sort_unstable_by_key(|e| e.0);
                        let mut w = 0usize;
                        for r in 0..col.len() {
                            if w > 0 && col[w - 1].0 == col[r].0 {
                                col[w - 1].1 += col[r].1;
                            } else {
                                col[w] = col[r];
                                w += 1;
                            }
                        }
                        my_lens[c - c0] = w;
                    }
                });
                c0 = c1;
            }
        });
    }
    let mut col_ptr = Vec::with_capacity(n + 1);
    col_ptr.push(0usize);
    let total: usize = lens.iter().sum();
    let mut row_idx: Vec<usize> = Vec::with_capacity(total);
    let mut values: Vec<f64> = Vec::with_capacity(total);
    for c in 0..n {
        for e in &entries[start[c]..start[c] + lens[c]] {
            row_idx.push(e.0 as usize);
            values.push(e.1);
        }
        col_ptr.push(row_idx.len());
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
    /// The matrix is not positive definite (the body can move as a whole) or the memory is out.
    Failed(String),
}

/// Solves `mat x = rhs` (the lower triangle of a symmetric positive definite matrix) by the Cholesky factorisation with the order of the unknowns `order` (the unknown that comes `i`-th; None: the default of the
/// library). The work is done on a thread; `stop` is asked every 50 ms and a `true` lets the thread go and returns `Stopped`.
/// The order of the unknowns, made on the thread of the solution (None: the default of the library).
pub type OrderJob = Box<dyn FnOnce() -> Option<Vec<usize>> + Send>;

pub fn solve_spd(
    triplets: Vec<faer::sparse::Triplet<usize, usize, f64>>,
    n: usize,
    rhs: Vec<f64>,
    order: OrderJob,
    stop: &dyn Fn() -> bool,
) -> Result<(Vec<f64>, SolveTimes), SolveError> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("rolidium-factorisation".into())
        .stack_size(64 << 20)
        .spawn(move || {
            let _ = tx.send(factor_and_solve(triplets, n, rhs, order));
        })
        .map_err(|e| SolveError::Failed(e.to_string()))?;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(r) => return r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if stop() {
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
    triplets: Vec<faer::sparse::Triplet<usize, usize, f64>>,
    n: usize,
    rhs: Vec<f64>,
    order: OrderJob,
) -> Result<(Vec<f64>, SolveTimes), SolveError> {
    // the matrix is made from its entries here, on the thread that can be left (it takes seconds for a big mesh)
    let t_build = std::time::Instant::now();
    let build_threads = threads_for_assembly(n / 3);
    let mat = csc_from_triplets(&triplets, n, build_threads);
    drop(triplets);
    let build_s = t_build.elapsed().as_secs_f64();
    let mat = &mat;
    let par = faer::get_global_parallelism();
    let t_order = std::time::Instant::now();
    let order = order();
    let order_s = t_order.elapsed().as_secs_f64();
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
            let cancel = std::sync::atomic::AtomicBool::new(false);
            match crate::parfactor::factorize_llt(sn, pm.as_ref(), &mut values, threads_wanted, &cancel) {
                Ok(info) => {
                    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
                        eprintln!("parfactor: {info:?}");
                    }
                    par_info = Some(info);
                    done = true;
                }
                Err(_) => return Err(SolveError::Failed("not positive definite".into())),
            }
        }
    }
    let mut buffer =
        dyn_stack::MemBuffer::new(symbolic.factorize_numeric_llt_scratch::<f64>(par, Default::default()));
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
            .map_err(|_| SolveError::Failed("not positive definite".into()))?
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

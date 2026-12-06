// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The numeric Cholesky factorisation with the threads on the independent subtrees of the elimination tree (D134).
//!
//! The library `faer` factorises the supernodes one after the other and splits among threads only the dense blocks inside one supernode; for the blocks of the size of a mesh of the analysis the threads
//! wait for each other more than they work (measured: sixteen threads were slower than one). The unknowns of a nested dissection, however, form a tree: the two halves of a cut are independent of each other
//! (Liu, "The multifrontal method for sparse matrix solution: theory and practice", SIAM Review 34, 1992; Duff and Reid 1983; the textbook of Davis, "Direct Methods for Sparse Linear Systems", 2006).
//! Here the supernodes of the symbolic structure of `faer` are factorised by the same left-looking scheme that `faer` uses (so the numbers are the same, bit for bit when the dense blocks are not split among
//! threads), but the subtrees that do not depend on each other go to the threads at once, and only the big supernodes near the root (the separators of the first cuts) use the threads inside the dense
//! operations. The factor is written in the layout of `faer`, so its own substitution reads it.

use faer::linalg::cholesky::llt::factor::{cholesky_in_place, cholesky_in_place_scratch, LltRegularization};
use faer::mat::{MatMut, MatRef};
use faer::reborrow::{Reborrow, ReborrowMut};
use faer::sparse::linalg::cholesky::supernodal::SymbolicSupernodalCholesky;
use faer::sparse::SparseColMatRef;
use faer::{Accum, Par};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A raw pointer to the values of the factor that the threads share: every supernode writes only its own block and reads only the blocks of the supernodes of its own subtree, which are finished.
#[derive(Clone, Copy)]
struct Shared(*mut f64);
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}
impl Shared {
    fn p(&self) -> *mut f64 {
        self.0
    }
}

/// What the factorisation did (for the log).
#[derive(Debug, Clone, Copy, Default)]
pub struct ParInfo {
    /// The threads that worked on the subtrees.
    pub threads: usize,
    /// The subtrees that were given to the threads.
    pub subtrees: usize,
    /// The part of the work that is in the top of the tree (done one supernode after the other, the big ones with threads inside), 0 to 1.
    pub top_share: f64,
    /// The seconds of the subtrees and of the top.
    pub subtrees_s: f64,
    pub top_s: f64,
}

struct Plan {
    begin: Vec<usize>,
    /// The supernode that the row belongs to, for the rows of the patterns.
    pattern: Vec<(usize, usize)>,
    val: Vec<usize>,
    updaters: Vec<Vec<usize>>,
    cost: Vec<f64>,
    parent: Vec<usize>,
}

const NONE: usize = usize::MAX;

fn plan(sym: &SymbolicSupernodalCholesky<usize>) -> Plan {
    let ns = sym.n_supernodes();
    let n = sym.nrows();
    let mut begin: Vec<usize> = sym.supernode_begin().to_vec();
    if begin.len() == ns {
        begin.push(n);
    }
    let rp = sym.col_ptr_for_row_idx();
    let val: Vec<usize> = sym.col_ptr_for_val().to_vec();
    debug_assert!(val.len() > ns);
    let rows = sym.row_idx();
    let nnz = sym.nnz_per_super();
    let pattern: Vec<(usize, usize)> = (0..ns).map(|s| (rp[s], nnz[s])).collect();
    let mut owner = vec![0usize; n];
    for s in 0..ns {
        for c in begin[s]..begin[s + 1] {
            owner[c] = s;
        }
    }
    let mut updaters: Vec<Vec<usize>> = vec![Vec::new(); ns];
    let mut parent = vec![NONE; ns];
    let mut cost = vec![0.0f64; ns];
    for d in 0..ns {
        let (p0, len) = pattern[d];
        let pat = &rows[p0..p0 + len];
        let kd = (begin[d + 1] - begin[d]) as f64;
        if let Some(&first) = pat.first() {
            parent[d] = owner[first];
        }
        // the supernodes that the rows of the pattern fall in, each once; the flops of the update of every one
        let mut i = 0;
        while i < pat.len() {
            let s = owner[pat[i]];
            let mut j = i;
            while j < pat.len() && owner[pat[j]] == s {
                j += 1;
            }
            let q = (j - i) as f64;
            let m = (pat.len() - i) as f64;
            updaters[s].push(d);
            cost[s] += 2.0 * m * q * kd;
            i = j;
        }
        // the dense factorisation of the supernode and the solution of its lower part
        let k = kd;
        let l = pat.len() as f64;
        cost[d] += k * k * k / 3.0 + l * k * k;
    }
    Plan {
        begin,
        pattern,
        val,
        updaters,
        cost,
        parent,
    }
}

/// The updates of the columns `c0..c1` of the supernode `s` from the supernodes that update it (left-looking): `W = L_d(rows below) * L_d(rows of these columns)^T` and the subtraction of it at the places of the supernode.
/// Several threads may work on different column ranges of one supernode: they write different columns.
#[allow(clippy::too_many_arguments)]
fn apply_updates(
    sym: &SymbolicSupernodalCholesky<usize>,
    pl: &Plan,
    values: Shared,
    ls: Shared,
    s: usize,
    c0: usize,
    c1: usize,
    ids: &[usize],
    work: &mut Vec<f64>,
) {
    let rows = sym.row_idx();
    let (s_start, s_end) = (pl.begin[s], pl.begin[s + 1]);
    let s_nrows = (s_end - s_start) + pl.pattern[s].1;
    for &d in &pl.updaters[s] {
        let (d_start, d_end) = (pl.begin[d], pl.begin[d + 1]);
        let d_pattern = &rows[pl.pattern[d].0..pl.pattern[d].0 + pl.pattern[d].1];
        let d_ncols = d_end - d_start;
        let d_nrows = d_pattern.len() + d_ncols;
        // SAFETY: the block of a finished supernode is only read
        let ld_slice = unsafe {
            std::slice::from_raw_parts(values.0.add(pl.val[d]) as *const f64, pl.val[d + 1] - pl.val[d])
        };
        let ld = MatRef::from_column_major_slice(ld_slice, d_nrows, d_ncols);
        let start = d_pattern.partition_point(|&r| r < s_start);
        let mid = d_pattern[start..].partition_point(|&r| r < s_end);
        let m = d_pattern.len() - start;
        let j0 = d_pattern[start..start + mid].partition_point(|&r| r - s_start < c0);
        let j1 = d_pattern[start..start + mid].partition_point(|&r| r - s_start < c1);
        if j0 >= j1 {
            continue;
        }
        let (_, ld_mid_bot) = ld.split_at_row(d_ncols);
        let (_, ld_mid_bot) = ld_mid_bot.split_at_row(start);
        let rows_n = m - j0;
        let cols_n = j1 - j0;
        let (_, lower) = ld_mid_bot.split_at_row(j0);
        let (_, own) = ld_mid_bot.split_at_row(j0);
        let (own, _) = own.split_at_row(cols_n);
        if work.len() < rows_n * cols_n {
            work.resize(rows_n * cols_n, 0.0);
        }
        let mut w = MatMut::from_column_major_slice_mut(&mut work[..rows_n * cols_n], rows_n, cols_n);
        faer::linalg::matmul::matmul(w.rb_mut(), Accum::Replace, lower, own.transpose(), 1.0, Par::Seq);
        for jj in 0..cols_n {
            let c = d_pattern[start + j0 + jj] - s_start;
            for ii in jj..rows_n {
                let g = j0 + ii;
                let r = if g < mid {
                    d_pattern[start + g] - s_start
                } else {
                    ids[d_pattern[start + g]]
                };
                // SAFETY: the column `c` belongs to this call alone (the column ranges of the threads do not overlap) and `r` is inside the block of the supernode
                unsafe {
                    *ls.0.add(r + c * s_nrows) -= w[(ii, jj)];
                }
            }
        }
    }
}

/// A view of the block of the supernode that starts at (`r0`, `c0`), `nr` x `nc`, with the column stride `ld`.
///
/// SAFETY: the caller keeps the views that are used at the same time (one of them mutable) off each other's elements, and inside the block.
unsafe fn view_mut<'a>(
    base: *mut f64,
    ld: usize,
    r0: usize,
    c0: usize,
    nr: usize,
    nc: usize,
) -> MatMut<'a, f64> {
    let len = if nc == 0 || nr == 0 { 0 } else { (nc - 1) * ld + nr };
    MatMut::from_column_major_slice_with_stride_mut(
        std::slice::from_raw_parts_mut(base.add(r0 + c0 * ld), len),
        nr,
        nc,
        ld,
    )
}

unsafe fn view<'a>(
    base: *const f64,
    ld: usize,
    r0: usize,
    c0: usize,
    nr: usize,
    nc: usize,
) -> MatRef<'a, f64> {
    let len = if nc == 0 || nr == 0 { 0 } else { (nc - 1) * ld + nr };
    MatRef::from_column_major_slice_with_stride(
        std::slice::from_raw_parts(base.add(r0 + c0 * ld), len),
        nr,
        nc,
        ld,
    )
}

/// The dense Cholesky factorisation of the `nrows` x `ncols` block of a supernode (the top `ncols` x `ncols` triangle is factorised, the rows below it are solved), by blocks of columns: the diagonal block on one
/// thread, the panel below it and the update of the columns behind it shared among `workers` threads (the textbook right-looking blocked algorithm, Golub and Van Loan, "Matrix Computations", 4th ed., 4.2.5).
fn dense_llt(
    base: Shared,
    ld: usize,
    nrows: usize,
    ncols: usize,
    workers: usize,
    first_column: usize,
) -> Result<(), usize> {
    const BS: usize = 128;
    let mut k = 0;
    while k < ncols {
        let kb = BS.min(ncols - k);
        // SAFETY: the views of this step are disjoint, see the comments
        unsafe {
            let diag = view_mut(base.0, ld, k, k, kb, kb);
            let mut buffer =
                dyn_stack::MemBuffer::new(cholesky_in_place_scratch::<f64>(kb, Par::Seq, Default::default()));
            cholesky_in_place(
                diag,
                LltRegularization::default(),
                Par::Seq,
                dyn_stack::MemStack::new(&mut buffer),
                Default::default(),
            )
            .map_err(|_| first_column + k)?;
        }
        let below = nrows - (k + kb);
        if below > 0 {
            let l11 = Shared(base.0);
            // the panel: rows `k + kb..nrows` of the columns `k..k + kb`, split by rows
            let chunk = below.div_ceil(workers.max(1)).max(32);
            std::thread::scope(|sc| {
                let mut r = k + kb;
                while r < nrows {
                    let h = chunk.min(nrows - r);
                    let r0 = r;
                    sc.spawn(move || {
                        // SAFETY: the diagonal block is only read, the rows `r0..r0 + h` are written by this thread only
                        unsafe {
                            let l = view(l11.p(), ld, k, k, kb, kb);
                            let mut a = view_mut(l11.p(), ld, r0, k, h, kb);
                            faer::linalg::triangular_solve::solve_lower_triangular_in_place(
                                l,
                                a.rb_mut().transpose_mut(),
                                Par::Seq,
                            );
                        }
                    });
                    r += h;
                }
            });
            // the columns behind: A[j.., j] -= L21[j.., :] L21[j, :]^T for the columns j of `k + kb..ncols`, split by columns so that every part has about the same work
            let from = k + kb;
            if from < ncols {
                let total: f64 = (from..ncols).map(|c| (nrows - c) as f64).sum();
                let mut cuts = vec![from];
                let mut acc = 0.0;
                for c in from..ncols {
                    acc += (nrows - c) as f64;
                    if acc >= total * cuts.len() as f64 / workers as f64 && cuts.len() < workers {
                        cuts.push(c + 1);
                    }
                }
                cuts.push(ncols);
                std::thread::scope(|sc| {
                    for w in 0..cuts.len() - 1 {
                        let (c0, c1) = (cuts[w], cuts[w + 1]);
                        if c0 >= c1 {
                            continue;
                        }
                        let b = base;
                        sc.spawn(move || {
                            // SAFETY: this thread writes the columns `c0..c1` below their diagonal block and reads the columns `k..k + kb`, which nobody writes now
                            unsafe {
                                let dst = view_mut(b.p(), ld, c0, c0, nrows - c0, c1 - c0);
                                let lhs = view(b.p(), ld, c0, k, nrows - c0, kb);
                                let rhs = view(b.p(), ld, c0, k, c1 - c0, kb);
                                faer::linalg::matmul::matmul(
                                    dst,
                                    Accum::Add,
                                    lhs,
                                    rhs.transpose(),
                                    -1.0,
                                    Par::Seq,
                                );
                            }
                        });
                    }
                });
            }
        }
        k += kb;
    }
    Ok(())
}

/// Works out the factor of the supernodes `[from, to)` of one subtree (or one supernode of the top) on the thread that calls. `par` is for the dense operations.
#[allow(clippy::too_many_arguments)]
fn factor_range(
    sym: &SymbolicSupernodalCholesky<usize>,
    pl: &Plan,
    a: SparseColMatRef<'_, usize, f64>,
    values: Shared,
    ids: &mut [usize],
    work: &mut Vec<f64>,
    nodes: impl Iterator<Item = usize>,
    big: f64,
    workers: usize,
    cancel: &AtomicBool,
) -> Result<(), usize> {
    let rows = sym.row_idx();
    for s in nodes {
        if cancel.load(Ordering::Relaxed) {
            return Err(NONE);
        }
        let (s_start, s_end) = (pl.begin[s], pl.begin[s + 1]);
        let s_pattern = &rows[pl.pattern[s].0..pl.pattern[s].0 + pl.pattern[s].1];
        let s_ncols = s_end - s_start;
        let s_nrows = s_pattern.len() + s_ncols;
        for (i, &row) in s_pattern.iter().enumerate() {
            ids[row] = i + s_ncols;
        }
        // SAFETY: the block of this supernode is written by this call only (every supernode has its own range of `values`), the blocks that are read below belong to the supernodes of the subtree, which are done
        let ls_slice =
            unsafe { std::slice::from_raw_parts_mut(values.0.add(pl.val[s]), pl.val[s + 1] - pl.val[s]) };
        let ls_slice_ptr = ls_slice.as_mut_ptr();
        let mut ls = MatMut::from_column_major_slice_mut(ls_slice, s_nrows, s_ncols);
        for j in s_start..s_end {
            let jj = j - s_start;
            for (i, v) in a.row_idx_of_col(j).zip(a.val_of_col(j)) {
                if i < j {
                    continue;
                }
                let ix = if i >= s_end { ids[i] } else { i - s_start };
                ls[(ix, jj)] += *v;
            }
        }
        let t_sn = std::time::Instant::now();
        let is_big = pl.cost[s] >= big;
        let ls_ptr = Shared(ls_slice_ptr);
        if is_big && workers > 1 {
            // a big supernode: the columns of it are shared among the threads, every thread works out the updates of its own columns from all the supernodes that update it
            let weights: Vec<f64> = (0..s_ncols).map(|c| (s_nrows - c) as f64).collect();
            let sum: f64 = weights.iter().sum();
            let mut cuts = vec![0usize];
            let mut acc = 0.0;
            for (c, w) in weights.iter().enumerate() {
                acc += w;
                if acc >= sum * cuts.len() as f64 / workers as f64 && cuts.len() < workers {
                    cuts.push(c + 1);
                }
            }
            cuts.push(s_ncols);
            let ids_ref: &[usize] = ids;
            std::thread::scope(|sc| {
                for w in 0..cuts.len() - 1 {
                    let (c0, c1) = (cuts[w], cuts[w + 1]);
                    if c0 >= c1 {
                        continue;
                    }
                    sc.spawn(move || {
                        let mut local: Vec<f64> = Vec::new();
                        apply_updates(sym, pl, values, ls_ptr, s, c0, c1, ids_ref, &mut local);
                    });
                }
            });
        } else {
            apply_updates(sym, pl, values, ls_ptr, s, 0, s_ncols, ids, work);
        }
        let t_upd = t_sn.elapsed().as_secs_f64();
        if is_big && workers > 1 {
            dense_llt(ls_ptr, s_nrows, s_nrows, s_ncols, workers, s_start)?;
        } else {
            let (mut top, mut bot) = ls.rb_mut().split_at_row_mut(s_ncols);
            let mut buffer = dyn_stack::MemBuffer::new(cholesky_in_place_scratch::<f64>(
                s_ncols,
                Par::Seq,
                Default::default(),
            ));
            cholesky_in_place(
                top.rb_mut(),
                LltRegularization::default(),
                Par::Seq,
                dyn_stack::MemStack::new(&mut buffer),
                Default::default(),
            )
            .map_err(|_| s_start)?;
            faer::linalg::triangular_solve::solve_lower_triangular_in_place(
                top.rb(),
                bot.rb_mut().transpose_mut(),
                Par::Seq,
            );
        }
        if pl.cost[s] >= 5.0e8 && std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
            eprintln!(
                "  supernode {s}: {s_ncols} x {s_nrows}, {:.1} Gflop, updates {t_upd:.2} s, factor {:.2} s",
                pl.cost[s] / 1e9,
                t_sn.elapsed().as_secs_f64() - t_upd
            );
        }
        for &row in s_pattern {
            ids[row] = NONE;
        }
    }
    Ok(())
}

/// The numeric factorisation of `a_lower` (the lower triangle of the matrix in the order of the symbolic structure) into `values` (zeros, of the length `sym.len_val()`). `threads` of 1 is the same work on one thread.
/// `Err(Some(column))`: the matrix is not positive definite at the column; `Err(None)`: stopped.
pub fn factorize_llt(
    sym: &SymbolicSupernodalCholesky<usize>,
    a_lower: SparseColMatRef<'_, usize, f64>,
    values: &mut [f64],
    threads: usize,
    cancel: &AtomicBool,
) -> Result<ParInfo, Option<usize>> {
    let ns = sym.n_supernodes();
    let n = sym.nrows();
    let pl = plan(sym);
    let total: f64 = pl.cost.iter().sum::<f64>().max(1.0);
    let shared = Shared(values.as_mut_ptr());
    let threads = threads.max(1);
    // the subtrees: a supernode has a larger number than all its descendants, so the supernodes of a subtree in ascending order are in the order that the factorisation needs
    let mut sub = pl.cost.clone();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); ns];
    for s in 0..ns {
        let p = pl.parent[s];
        if p != NONE {
            if p <= s {
                return factorize_one_thread(sym, &pl, a_lower, shared, n, total, cancel);
            }
            children[p].push(s);
        }
    }
    for s in 0..ns {
        let p = pl.parent[s];
        if p != NONE {
            sub[p] += sub[s];
        }
    }
    // cut the tree: the largest subtree is split into its children (the supernode itself goes to the top) until the subtrees are small enough to be shared among the threads evenly
    let mut tasks: Vec<usize> = (0..ns).filter(|&s| pl.parent[s] == NONE).collect();
    let mut top: Vec<usize> = Vec::new();
    if threads > 1 {
        let limit = total / (4.0 * threads as f64);
        loop {
            let (k, big) = tasks
                .iter()
                .copied()
                .enumerate()
                .max_by(|a, b| sub[a.1].total_cmp(&sub[b.1]))
                .unwrap_or((0, NONE));
            if big == NONE || sub[big] <= limit || children[big].is_empty() {
                break;
            }
            tasks.swap_remove(k);
            top.push(big);
            tasks.extend(children[big].iter().copied());
        }
    } else {
        // one thread: everything is one pass in the order of the supernodes
        top = (0..ns).collect();
        tasks.clear();
    }
    let top_cost: f64 = top.iter().map(|&s| pl.cost[s]).sum();
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        let mut big: Vec<usize> = top.clone();
        big.sort_by(|a, b| pl.cost[*b].total_cmp(&pl.cost[*a]));
        for &s in big.iter().take(8) {
            eprintln!(
                "  top supernode {s}: {} columns, {} rows, {:.2} Gflop",
                pl.begin[s + 1] - pl.begin[s],
                pl.begin[s + 1] - pl.begin[s] + pl.pattern[s].1,
                pl.cost[s] / 1e9
            );
        }
        eprintln!(
            "  total {:.1} Gflop, top {:.1} Gflop, {} tasks",
            total / 1e9,
            top_cost / 1e9,
            tasks.len()
        );
    }
    // the supernodes of the top, in the order that the factorisation needs (ascending)
    top.sort_unstable();
    tasks.sort_by(|a, b| sub[*b].total_cmp(&sub[*a]));
    let t_sub = std::time::Instant::now();
    let failed = AtomicUsize::new(NONE);
    let stopped = AtomicBool::new(false);
    let next = AtomicUsize::new(0);
    let max_ncols = (0..ns).map(|s| pl.begin[s + 1] - pl.begin[s]).max().unwrap_or(0);
    let _ = max_ncols;
    if !tasks.is_empty() {
        let workers = threads.min(tasks.len());
        std::thread::scope(|sc| {
            for _ in 0..workers {
                sc.spawn(|| {
                    let mut ids = vec![NONE; n];
                    let mut work: Vec<f64> = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= tasks.len() || failed.load(Ordering::Relaxed) != NONE {
                            break;
                        }
                        let root = tasks[k];
                        let mut members: Vec<usize> = Vec::new();
                        let mut stack = vec![root];
                        while let Some(v) = stack.pop() {
                            members.push(v);
                            stack.extend(children[v].iter().copied());
                        }
                        members.sort_unstable();
                        let it = members.into_iter();
                        match factor_range(
                            sym,
                            &pl,
                            a_lower,
                            shared,
                            &mut ids,
                            &mut work,
                            it,
                            f64::INFINITY,
                            1,
                            cancel,
                        ) {
                            Ok(()) => {}
                            Err(NONE) => {
                                stopped.store(true, Ordering::Relaxed);
                                break;
                            }
                            Err(c) => {
                                failed.store(c, Ordering::Relaxed);
                                break;
                            }
                        }
                    }
                });
            }
        });
    }
    if stopped.load(Ordering::Relaxed) {
        return Err(None);
    }
    let f = failed.load(Ordering::Relaxed);
    if f != NONE {
        return Err(Some(f));
    }
    let subtrees_s = t_sub.elapsed().as_secs_f64();
    let t_top = std::time::Instant::now();
    // the top: the big supernodes use the threads inside the dense operations
    let mut ids = vec![NONE; n];
    let mut work: Vec<f64> = Vec::new();
    // the work of a supernode that is worth the threads: about a tenth of a second of one core
    let big = if threads > 1 { 2.0e8 } else { f64::INFINITY };
    let it = top.iter().copied();
    match factor_range(
        sym, &pl, a_lower, shared, &mut ids, &mut work, it, big, threads, cancel,
    ) {
        Ok(()) => {}
        Err(NONE) => return Err(None),
        Err(c) => return Err(Some(c)),
    }
    Ok(ParInfo {
        threads,
        subtrees: tasks.len(),
        top_share: top_cost / total,
        subtrees_s,
        top_s: t_top.elapsed().as_secs_f64(),
    })
}

fn factorize_one_thread(
    sym: &SymbolicSupernodalCholesky<usize>,
    pl: &Plan,
    a: SparseColMatRef<'_, usize, f64>,
    shared: Shared,
    n: usize,
    total: f64,
    cancel: &AtomicBool,
) -> Result<ParInfo, Option<usize>> {
    let mut ids = vec![NONE; n];
    let mut work: Vec<f64> = Vec::new();
    let it = 0..sym.n_supernodes();
    let _ = total;
    match factor_range(
        sym,
        pl,
        a,
        shared,
        &mut ids,
        &mut work,
        it,
        f64::INFINITY,
        1,
        cancel,
    ) {
        Ok(()) => Ok(ParInfo {
            threads: 1,
            subtrees: 0,
            top_share: 1.0,
            subtrees_s: 0.0,
            top_s: 0.0,
        }),
        Err(NONE) => Err(None),
        Err(c) => Err(Some(c)),
    }
}

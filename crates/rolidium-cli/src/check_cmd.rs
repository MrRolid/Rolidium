// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The commands that look at the model and change nothing: the check of collisions between bodies, the topology of a body (closed, parts, cavities, holes through it) and the
//! projected area (the shadow) of bodies in a direction.

use super::Runner;
use glam::{DVec3, Vec3};
use rolidium_doc::BodyId;
use rolidium_kernel::Solid;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

/// A word or three numbers for a direction: `x`, `+y`, `-z` or `dx dy dz`.
fn direction_of(w: &[&str]) -> Result<DVec3, String> {
    let first = *w
        .first()
        .ok_or("a direction is missing: x, y, z (also +x, -x ...) or three numbers")?;
    if let Ok(x) = first.replace(',', ".").parse::<f64>() {
        let n = |i: usize| -> Result<f64, String> {
            w.get(i)
                .ok_or("a direction needs three numbers")?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "a direction needs three numbers".to_string())
        };
        let v = DVec3::new(x, n(1)?, n(2)?);
        if v.length() < 1e-9 {
            return Err("the direction must not be zero".into());
        }
        return Ok(v.normalize());
    }
    crate::describe::direction(first)
}

/// How two bodies meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionKind {
    /// They share volume.
    Overlap,
    /// They meet with faces or edges and share no volume.
    Touch,
    /// They do not meet but are closer than the clearance.
    Near,
    /// Only the boxes of the two bodies meet (the fast mode `boxes`: nothing was measured).
    Boxes,
}

/// How the pairs are measured: by the meshes of the bodies with a tree of boxes (the exact kernel only for the volume that two bodies share), exactly by the kernel (slow on lofted
/// bodies), or only by the boxes of the bodies (nothing is measured: the pairs whose boxes meet are listed).
pub const MODE_MESH: u8 = 0;
pub const MODE_EXACT: u8 = 1;
pub const MODE_BOXES: u8 = 2;

#[derive(Debug, Clone, Copy)]
pub struct CollisionPair {
    pub a: BodyId,
    pub b: BodyId,
    pub kind: CollisionKind,
    /// The volume shared (mm3) for an overlap, the distance (mm) for `Near`, 0 for a touch.
    pub value: f64,
}

#[derive(Debug, Clone, Default)]
pub struct CollisionReport {
    pub pairs: Vec<CollisionPair>,
    /// The pairs whose boxes meet (the only ones measured exactly).
    pub candidates: usize,
    pub millis: u64,
    /// The exact measuring stopped at the time limit: the pairs that were not measured (the cheapest pairs are measured first).
    pub unchecked: usize,
    /// The person (or the client) cancelled the check: what was found so far is in `pairs`.
    pub cancelled: bool,
    /// The pairs measured in this check, and the pairs taken over from the last check (their two bodies did not change).
    pub measured: usize,
    pub reused: usize,
    /// How many threads measured.
    pub threads: usize,
}

impl CollisionReport {
    pub fn count(&self, kind: CollisionKind) -> usize {
        self.pairs.iter().filter(|p| p.kind == kind).count()
    }
}

/// What a check of collisions tells while it runs, and how it is stopped: the window shows the progress and the pairs found so far, and `cancel` ends the check (what was found stays).
#[derive(Default)]
pub struct CollisionJob {
    pub cancel: AtomicBool,
    /// The pairs to measure exactly (the pairs whose boxes meet and that are not known from the last check), and how many are done.
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    /// The pairs that overlap, touch or are near, as they are found.
    pub found: Mutex<Vec<CollisionPair>>,
    /// MODE_MESH (default), MODE_EXACT or MODE_BOXES.
    pub mode: std::sync::atomic::AtomicU8,
}

/// The results of the last check, so that a check repeated after a change measures only the pairs of the bodies that changed (a body is the same when its solid is the same one).
#[derive(Default)]
pub struct CollisionCache {
    pairs: HashMap<(BodyId, BodyId), CachedPair>,
    /// The mode of the check that made the pairs (another mode measures again).
    mode: u8,
    /// The trees over the meshes of the bodies, by the identity of the shape: a body that did not change is not meshed again.
    trees: HashMap<usize, std::sync::Arc<(rolidium_kernel::meshdist::MeshTree, f64)>>,
}

struct CachedPair {
    a: Solid,
    b: Solid,
    /// The distance and, when they meet, the shared volume.
    distance: f64,
    shared: f64,
}

impl CollisionCache {
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

/// How a pair lies, from its distance and shared volume: `None` when it is apart by more than the clearance.
fn classify(distance: f64, shared: f64, scale: f64, clearance: f64) -> Option<(CollisionKind, f64)> {
    if distance > clearance.max(1e-6) {
        return None;
    }
    if distance > 1e-6 {
        return Some((CollisionKind::Near, distance));
    }
    // (not a number: the bodies share volume, a point lies inside both, but the kernel could not measure how much)
    if shared.is_nan() || shared > 1e-7 * scale {
        Some((CollisionKind::Overlap, shared))
    } else {
        Some((CollisionKind::Touch, 0.0))
    }
}

type Tree = (rolidium_kernel::meshdist::MeshTree, f64);

/// Whether the kernel finds a point that lies strictly inside both bodies (then they share volume, whatever the calculation of the common part says). The points are taken next to the
/// surface of one body where it is in contact with the other: 0.002 mm inside from the corners of the triangles of its mesh (the corners are points of the surface itself), from the
/// corners moved a little towards the middle of the triangle (a corner on a sharp edge), and from the middle of the triangle (deeper by the deviation of the mesh). Two faces that lie
/// exactly on each other give no such point: the points are inside one body and outside the other.
fn common_point(a: &Solid, b: &Solid, ta: &Tree, tb: &Tree) -> bool {
    const IN: f64 = 0.002;
    let within = ta.1 + tb.1;
    let probe = |x: &Solid, y: &Solid, tx: &Tree, ty: &Tree| -> bool {
        for t in tx.0.contact_triangles(&ty.0, within, 6) {
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            if n == DVec3::ZERO {
                continue;
            }
            let c = (t[0] + t[1] + t[2]) / 3.0;
            let mut points = vec![c - n * (tx.1 + IN)];
            for v in &t {
                points.push(*v - n * IN);
                points.push(*v + (c - *v).normalize_or_zero() * IN - n * IN);
            }
            for p in points {
                if y.contains_point(p).unwrap_or(false) && x.contains_point(p).unwrap_or(false) {
                    return true;
                }
            }
        }
        false
    };
    probe(a, b, ta, tb) || probe(b, a, tb, ta)
}

/// The volume that two bodies in contact share: 0 when they only touch, not a number when they share volume and the kernel cannot measure it. `plain` is what the quick calculation
/// of the common part gave when it was asked already (`Some(None)`: it failed); `inside`: the meshes say that one body reaches well into the other.
///
/// The quick calculation (on private copies, many pairs at once) is believed when it finds a common part. When it finds none or fails, a point that lies strictly inside both bodies
/// is looked for; with such a point, or after a failure, the careful calculation of the merge is asked (0.5.0-rc.1 took a failure of the quick one for "nothing shared", and bodies
/// with spline faces that cut into each other were told to touch).
fn shared_checked(
    a: &Solid,
    b: &Solid,
    trees: Option<(&Tree, &Tree)>,
    plain: Option<Option<f64>>,
    inside: bool,
) -> Result<f64, rolidium_kernel::KernelError> {
    let scale = a.volume().unwrap_or(0.0).min(b.volume().unwrap_or(0.0)).max(1e-9);
    let enough = 1e-7 * scale;
    let plain = match plain {
        Some(p) => p,
        None => a.shared_volume(b)?,
    };
    if let Some(v) = plain {
        if v > enough {
            return Ok(v);
        }
    }
    let inside = inside || trees.is_some_and(|(ta, tb)| common_point(a, b, ta, tb));
    if plain.is_some() && !inside {
        return Ok(0.0);
    }
    match a.boolean_pieces(b, rolidium_kernel::BooleanOp::Common) {
        Ok(pieces) => {
            let v: f64 = pieces.iter().filter_map(|s| s.volume().ok()).sum();
            if v > enough {
                return Ok(v);
            }
        }
        Err(rolidium_kernel::KernelError::Cancelled) => return Err(rolidium_kernel::KernelError::Cancelled),
        Err(_) => {}
    }
    Ok(if inside { f64::NAN } else { 0.0 })
}

/// The collisions among the bodies `ids` of a document, without changing anything (no cache, no progress): see [`find_collisions_job`].
pub fn find_collisions(
    doc: &rolidium_doc::Document,
    ids: &[BodyId],
    clearance: f64,
    budget: std::time::Duration,
) -> Result<CollisionReport, String> {
    find_collisions_job(doc, ids, clearance, budget, None, &CollisionJob::default())
}

/// The collisions among the bodies `ids`: a quick test with the boxes first (sorted along X, so a few hundred bodies take a moment), then the exact distance for the pairs whose boxes
/// meet, and for those that touch or overlap the volume they share. `clearance` also reports the pairs that are closer than this (mm). The pairs are measured on all the threads of the
/// program, each on private copies of the two bodies (the kernel takes no lock for that); with a `cache` the pairs of bodies that did not change since the last check are not measured
/// again. `job` shows the progress and takes the cancel.
pub fn find_collisions_job(
    doc: &rolidium_doc::Document,
    ids: &[BodyId],
    clearance: f64,
    budget: std::time::Duration,
    cache: Option<&Mutex<CollisionCache>>,
    job: &CollisionJob,
) -> Result<CollisionReport, String> {
    let t0 = std::time::Instant::now();
    let clearance = clearance.max(0.0);
    let mut boxes: Vec<(BodyId, DVec3, DVec3)> = Vec::new();
    for id in ids {
        let b = doc.body(*id).ok_or("a body is gone")?;
        let (lo, hi) = b.solid.bounding_box().map_err(|e| e.to_string())?;
        boxes.push((*id, lo, hi));
    }
    boxes.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let gap = clearance + 1e-6;
    let mut candidates: Vec<(usize, usize)> = Vec::new();
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            if boxes[j].1.x > boxes[i].2.x + gap {
                break;
            }
            if (1..3).all(|k| boxes[i].1[k] <= boxes[j].2[k] + gap && boxes[j].1[k] <= boxes[i].2[k] + gap) {
                candidates.push((i, j));
            }
        }
    }
    let mut report = CollisionReport {
        candidates: candidates.len(),
        ..Default::default()
    };
    let key = |i: usize, j: usize| {
        let (a, b) = (boxes[i].0, boxes[j].0);
        (a.min(b), a.max(b))
    };
    let mode = job.mode.load(Ordering::Relaxed);
    // the fast mode: the pairs whose boxes meet, nothing measured
    if mode == MODE_BOXES {
        job.total.store(0, Ordering::Relaxed);
        job.done.store(0, Ordering::Relaxed);
        let mut found = job.found.lock().map_err(|_| "the check is damaged".to_string())?;
        found.clear();
        for (i, j) in &candidates {
            let (Some(a), Some(b)) = (doc.body(boxes[*i].0), doc.body(boxes[*j].0)) else {
                continue;
            };
            found.push(CollisionPair {
                a: a.id,
                b: b.id,
                kind: CollisionKind::Boxes,
                value: 0.0,
            });
        }
        report.pairs = found.clone();
        report.millis = t0.elapsed().as_millis() as u64;
        return Ok(report);
    }
    // what is known from the last check
    let mut results: Vec<Option<(f64, f64)>> = vec![None; candidates.len()];
    if let Some(c) = cache {
        let mut c = c.lock().map_err(|_| "the cache is damaged".to_string())?;
        if c.mode != mode {
            c.pairs.clear();
            c.mode = mode;
        }
        for (n, (i, j)) in candidates.iter().enumerate() {
            let (Some(a), Some(b)) = (doc.body(boxes[*i].0), doc.body(boxes[*j].0)) else {
                continue;
            };
            if let Some(h) = c.pairs.get(&key(*i, *j)) {
                let same = (h.a.is_same_solid(&a.solid) && h.b.is_same_solid(&b.solid))
                    || (h.a.is_same_solid(&b.solid) && h.b.is_same_solid(&a.solid));
                if same {
                    results[n] = Some((h.distance, h.shared));
                }
            }
        }
    }
    let faces = |k: usize| doc.body(boxes[k].0).map_or(0, |b| b.solid.face_count());
    // the pairs still to measure: the dearest first (they decide how soon the last thread is done)
    let mut todo: Vec<usize> = (0..candidates.len()).filter(|n| results[*n].is_none()).collect();
    todo.sort_by_key(|n| std::cmp::Reverse(faces(candidates[*n].0) + faces(candidates[*n].1)));
    job.total.store(todo.len(), Ordering::Relaxed);
    job.done.store(0, Ordering::Relaxed);
    if let Ok(mut f) = job.found.lock() {
        f.clear();
    }
    let push_found = |n: usize, d: f64, sh: f64| {
        let (i, j) = candidates[n];
        let (Some(a), Some(b)) = (doc.body(boxes[i].0), doc.body(boxes[j].0)) else {
            return;
        };
        let scale = if d <= 1e-6 {
            a.solid
                .volume()
                .unwrap_or(0.0)
                .min(b.solid.volume().unwrap_or(0.0))
                .max(1e-9)
        } else {
            1.0
        };
        if let Some((kind, value)) = classify(d, sh, scale, clearance) {
            if let Ok(mut f) = job.found.lock() {
                f.push(CollisionPair {
                    a: a.id,
                    b: b.id,
                    kind,
                    value,
                });
            }
        }
    };
    // the pairs known from the last check are reported at once
    for (n, known) in results.iter().enumerate() {
        if let Some((d, sh)) = *known {
            push_found(n, d, sh);
        }
    }
    // the meshes of the bodies that are in the pairs to measure, with a tree of boxes over each (made once, kept for the next check while the body is the same)
    // (the exact mode uses them too: for the points that tell an overlap from a touch when the kernel finds no common part)
    let mut trees: HashMap<usize, std::sync::Arc<(rolidium_kernel::meshdist::MeshTree, f64)>> =
        HashMap::new();
    {
        let mut wanted: Vec<usize> = todo
            .iter()
            .flat_map(|n| [candidates[*n].0, candidates[*n].1])
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        // the bodies that have no tree yet (a body that did not change keeps the one of the last check)
        let mut to_mesh: Vec<(usize, usize, Solid, f64)> = Vec::new();
        for k in wanted {
            let Some(b) = doc.body(boxes[k].0) else { continue };
            let key = b.solid.shape_id();
            let cached = cache
                .and_then(|c| c.lock().ok())
                .and_then(|c| c.trees.get(&key).cloned());
            match cached {
                Some(t) => {
                    trees.insert(k, t);
                }
                None => {
                    // the deviation of the mesh follows the size of the body: a screw is meshed finely, an aircraft not so finely
                    let diag = (boxes[k].2 - boxes[k].1).length();
                    to_mesh.push((k, key, b.solid.clone(), (diag * 0.001).clamp(0.01, 0.1)));
                }
            }
        }
        // the meshes are made on all the threads (bodies that share a part of the kernel shape one after the other)
        if !job.cancel.load(Ordering::Relaxed) && !rolidium_kernel::cancel_requested() {
            let made = rolidium_kernel::par::map_groups(
                &to_mesh,
                |t| &t.2,
                |t| match t.2.mesh_private(t.3, 0.5) {
                    Ok(m) if !m.indices.is_empty() => Some(std::sync::Arc::new((
                        rolidium_kernel::meshdist::MeshTree::new(&m),
                        t.3,
                    ))),
                    _ => None,
                },
            );
            for (t, tree) in to_mesh.iter().zip(made) {
                if let Some(tree) = tree {
                    if let Some(mut c) = cache.and_then(|c| c.lock().ok()) {
                        c.trees.insert(t.1, tree.clone());
                    }
                    trees.insert(t.0, tree);
                }
            }
        }
        // the trees of the bodies that are gone are forgotten
        if let Some(mut c) = cache.and_then(|c| c.lock().ok()) {
            let alive: std::collections::HashSet<usize> = ids
                .iter()
                .filter_map(|id| doc.body(*id))
                .map(|b| b.solid.shape_id())
                .collect();
            c.trees.retain(|k, _| alive.contains(k));
        }
    }
    if std::env::var_os("ROLIDIUM_COLLISION_LOG").is_some() {
        eprintln!(
            "collisions: {} trees ready at {:.2} s",
            trees.len(),
            t0.elapsed().as_secs_f64()
        );
    }
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failure: Mutex<Option<String>> = Mutex::new(None);
    let measured: Mutex<Vec<(usize, f64, f64)>> = Mutex::new(Vec::new());
    let threads = rolidium_kernel::par::threads().min(todo.len()).max(1);
    let slow_log = std::env::var_os("ROLIDIUM_COLLISION_LOG").is_some();
    // for the scripted window tests: every pair takes this long more (to see the progress and to cancel)
    let pause = std::env::var("ROLIDIUM_COLLISION_PAUSE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(std::time::Duration::from_millis);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let work = || loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if job.cancel.load(Ordering::Relaxed)
                    || rolidium_kernel::cancel_requested()
                    || t0.elapsed() > budget
                {
                    stop.store(true, Ordering::Relaxed);
                    return;
                }
                let t = next.fetch_add(1, Ordering::Relaxed);
                let Some(&n) = todo.get(t) else { return };
                let (i, j) = candidates[n];
                let (Some(a), Some(b)) = (doc.body(boxes[i].0), doc.body(boxes[j].0)) else {
                    *failure.lock().unwrap() = Some("a body is gone".into());
                    stop.store(true, Ordering::Relaxed);
                    return;
                };
                let t1 = std::time::Instant::now();
                if let Some(p) = pause {
                    std::thread::sleep(p);
                }
                let measured_pair: Result<(f64, f64), rolidium_kernel::KernelError> = match (
                    mode,
                    trees.get(&i),
                    trees.get(&j),
                ) {
                    (MODE_MESH, Some(ta), Some(tb)) => {
                        // the meshes decide touch and nearness; the kernel is asked only for the volume that two bodies share
                        let tol = ta.1 + tb.1;
                        let cutoff = clearance + tol + 1e-3;
                        let m = ta.0.pair(&tb.0, cutoff, 0.0);
                        let (bi, bj) = (&boxes[i], &boxes[j]);
                        let inside = |inner: &(DVec3, DVec3), outer: &(DVec3, DVec3)| {
                            (0..3).all(|k| inner.0[k] >= outer.0[k] - tol && inner.1[k] <= outer.1[k] + tol)
                        };
                        let nested = |x: &(DVec3, DVec3),
                                      tree_x: &(rolidium_kernel::meshdist::MeshTree, f64),
                                      other: &Solid,
                                      y: &(DVec3, DVec3)| {
                            inside(x, y)
                                && tree_x
                                    .0
                                    .sample_point()
                                    .is_some_and(|p| other.contains_point(p).unwrap_or(false))
                        };
                        let lies_in = m.distance > tol
                            && (nested(&(bi.1, bi.2), ta, &b.solid, &(bj.1, bj.2))
                                || nested(&(bj.1, bj.2), tb, &a.solid, &(bi.1, bi.2)));
                        if slow_log {
                            eprintln!("mesh pair {} | {}: distance {:.4}, crossing {}, depth {:.4}, tol {:.4}, lies_in {}", a.name, b.name, m.distance, m.crossing, m.depth, tol, lies_in);
                        }
                        // surfaces that touch or cross may be the surfaces of two bodies that only touch (the meshes of two coincident faces cut each other a little) or of two that share volume (two aligned
                        // boxes whose faces coincide have no crossing at all): a point a little inside the surface of one, where it is in contact with the other, that lies in the other says that they
                        // share volume; only then the kernel measures it
                        let near_contact = !lies_in && (m.crossing || m.distance <= tol);
                        let in_each_other = near_contact && {
                            let inward = 2.0 * tol + 0.01;
                            let a_in_b =
                                ta.0.contact_samples(&tb.0, tol, 12)
                                    .into_iter()
                                    .any(|(c, n)| tb.0.contains(c - n * inward));
                            a_in_b
                                || tb
                                    .0
                                    .contact_samples(&ta.0, tol, 12)
                                    .into_iter()
                                    .any(|(c, n)| ta.0.contains(c - n * inward))
                        };
                        if lies_in || in_each_other {
                            shared_checked(&a.solid, &b.solid, Some((&**ta, &**tb)), None, true)
                                .map(|sh| (0.0, sh))
                        } else if near_contact {
                            // The surfaces are in contact and no point well inside one is in the other: they touch, or one cuts into the other by less than the meshes can tell
                            // (a spar that sits 0.1 mm in a skin). Meshes that cross are measured by the kernel; meshes that only lie on each other (flat faces) are asked for a
                            // point inside both first, so that hundreds of parts that sit on each other are not all measured.
                            if m.crossing {
                                shared_checked(&a.solid, &b.solid, Some((&**ta, &**tb)), None, false)
                                    .map(|sh| (0.0, sh))
                            } else if common_point(&a.solid, &b.solid, ta, tb) {
                                shared_checked(&a.solid, &b.solid, None, None, true).map(|sh| (0.0, sh))
                            } else {
                                Ok((0.0, 0.0))
                            }
                        } else {
                            Ok((m.distance, 0.0))
                        }
                    }
                    // exactly: the kernel measures the distance first and the shared volume only when they meet
                    (_, ta, tb) => a.solid.relation(&b.solid, true).and_then(|(d, plain)| {
                        if d > 0.0 {
                            Ok((d, 0.0))
                        } else {
                            let both = match (ta, tb) {
                                (Some(ta), Some(tb)) => Some((&**ta, &**tb)),
                                _ => None,
                            };
                            shared_checked(&a.solid, &b.solid, both, Some(plain), false).map(|sh| (0.0, sh))
                        }
                    }),
                };
                match measured_pair {
                    Ok((d, sh)) => {
                        if slow_log {
                            eprintln!(
                                "pair {} | {} ({} + {} faces): {:.0} ms, distance {d:.3}, shared {sh:.2}",
                                a.name,
                                b.name,
                                a.solid.face_count(),
                                b.solid.face_count(),
                                t1.elapsed().as_secs_f64() * 1000.0
                            );
                        }
                        measured.lock().unwrap().push((n, d, sh));
                        push_found(n, d, sh);
                        job.done.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        if !matches!(e, rolidium_kernel::KernelError::Cancelled) {
                            *failure.lock().unwrap() = Some(e.to_string());
                        }
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            };
            let _ = std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(scope, work);
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let measured = measured.into_inner().unwrap();
    report.unchecked = todo.len() - measured.len();
    report.measured = measured.len();
    report.reused = candidates.len() - todo.len();
    report.threads = threads;
    report.cancelled = job.cancel.load(Ordering::Relaxed);
    for (n, d, sh) in &measured {
        results[*n] = Some((*d, *sh));
    }
    if let Some(c) = cache {
        let mut c = c.lock().map_err(|_| "the cache is damaged".to_string())?;
        c.pairs.clear();
        for (n, (i, j)) in candidates.iter().enumerate() {
            if let (Some((d, sh)), Some(a), Some(b)) =
                (results[n], doc.body(boxes[*i].0), doc.body(boxes[*j].0))
            {
                c.pairs.insert(
                    key(*i, *j),
                    CachedPair {
                        a: a.solid.clone(),
                        b: b.solid.clone(),
                        distance: d,
                        shared: sh,
                    },
                );
            }
        }
    }
    report.pairs = job.found.lock().map(|f| f.clone()).unwrap_or_default();
    report.pairs.sort_by_key(|p| (p.a.min(p.b), p.a.max(p.b)));
    report.millis = t0.elapsed().as_millis() as u64;
    Ok(report)
}

impl Runner {
    /// Runs the commands of this module. `Ok(false)`: the word is not one of them.
    pub(crate) fn run_check_command(&mut self, w: &[&str]) -> Result<bool, String> {
        match w[0] {
            "collisions" => {
                let after = |word: &str| -> Result<Option<f64>, String> {
                    match w.iter().position(|t| *t == word) {
                        Some(i) => Ok(Some(
                            w.get(i + 1)
                                .ok_or_else(|| format!("'{word}' needs a number"))?
                                .replace(',', ".")
                                .parse::<f64>()
                                .map_err(|_| format!("'{word}' needs a number"))?,
                        )),
                        None => Ok(None),
                    }
                };
                let clearance = after("clearance")?.unwrap_or(0.0).max(0.0);
                let limit = after("limit")?.unwrap_or(100.0).clamp(1.0, 5000.0) as usize;
                self.sync_numbers();
                let ids: Vec<BodyId> = if self.target_bodies.is_empty() && self.target_body.is_none() {
                    self.doc.bodies().iter().map(|b| b.id).collect()
                } else {
                    self.scope_bodies()?
                };
                let limit_s = after("time_limit")?.unwrap_or(60.0).clamp(1.0, 3600.0);
                let job = CollisionJob::default();
                if let Some(i) = w.iter().position(|t| *t == "mode") {
                    let m = match w.get(i + 1).copied() {
                        Some("mesh") => MODE_MESH,
                        Some("exact") => MODE_EXACT,
                        Some("boxes") => MODE_BOXES,
                        _ => return Err("mode must be mesh, exact or boxes".into()),
                    };
                    job.mode.store(m, Ordering::Relaxed);
                }
                // the pairs of bodies that did not change since the last call are not measured again
                let r = find_collisions_job(
                    &self.doc,
                    &ids,
                    clearance,
                    std::time::Duration::from_secs_f64(limit_s),
                    Some(&self.collision_cache),
                    &job,
                )?;
                let mut pairs: Vec<Value> = Vec::new();
                for p in &r.pairs {
                    let (na, nb) = (self.body_label(p.a), self.body_label(p.b));
                    let (na, nb) = (na.min(nb), na.max(nb));
                    pairs.push(match p.kind {
                        CollisionKind::Overlap if p.value.is_nan() => {
                            json!({"a": na, "b": nb, "kind": "overlap", "overlap_mm3": null, "volume": "not measured: a point lies inside both bodies, but the kernel could not work out their common part"})
                        }
                        CollisionKind::Overlap => {
                            json!({"a": na, "b": nb, "kind": "overlap", "overlap_mm3": round(p.value)})
                        }
                        CollisionKind::Touch => json!({"a": na, "b": nb, "kind": "touch", "distance_mm": 0}),
                        CollisionKind::Near => {
                            json!({"a": na, "b": nb, "kind": "near", "distance_mm": round(p.value)})
                        }
                        CollisionKind::Boxes => json!({"a": na, "b": nb, "kind": "boxes_meet"}),
                    });
                }
                pairs.sort_by(|x, y| {
                    let key = |v: &Value| {
                        (
                            v["kind"].as_str().map(|k| {
                                if k == "overlap" {
                                    0
                                } else if k == "touch" {
                                    1
                                } else if k == "near" {
                                    2
                                } else {
                                    3
                                }
                            }),
                            v["a"].as_u64(),
                            v["b"].as_u64(),
                        )
                    };
                    key(x).cmp(&key(y))
                });
                let truncated = pairs.len() > limit;
                pairs.truncate(limit);
                let v = json!({
                    "bodies": ids.len(),
                    "candidate_pairs": r.candidates,
                    "overlapping": r.count(CollisionKind::Overlap),
                    "touching": r.count(CollisionKind::Touch),
                    "near": r.count(CollisionKind::Near),
                    "pairs": pairs,
                    "truncated": truncated,
                    "complete": r.unchecked == 0,
                    "unchecked_pairs": r.unchecked,
                    "time_ms": r.millis,
                    "measured_pairs": r.measured,
                    "reused_pairs": r.reused,
                    "threads": r.threads,
                    "note": "kind overlap: they share volume (overlap_mm3); touch: they meet with faces or edges and share none; near (only when clearance > 0): the gap is distance_mm. Pairs whose boxes are apart are not listed. When complete is false the time limit (time_limit) ended the exact measuring: unchecked_pairs pairs whose boxes meet were not measured (the dearest pairs are measured first); call again with bodies=[...] for the rest, or with a longer time_limit.",
                });
                self.say(v.to_string());
                Ok(true)
            }
            "topology" => {
                self.sync_numbers();
                let ids = self.scope_bodies()?;
                let mut rows = Vec::new();
                for id in ids {
                    let b = self.doc.body(id).ok_or("the body is gone")?;
                    let (lo, hi) = b.solid.bounding_box().map_err(|e| e.to_string())?;
                    // a mesh fine enough to keep the holes (the size of the body divided by a hundred)
                    let dev = ((hi - lo).length() * 0.005).max(0.01);
                    let m = b.solid.mesh_private(dev, 0.5).map_err(|e| e.to_string())?;
                    let t = m.topology();
                    rows.push(json!({
                        "number": self.body_label(id),
                        "name": b.name,
                        "valid_solid": b.solid.is_valid(),
                        "closed": t.closed,
                        "open_edges": t.open_edges,
                        "parts": t.parts,
                        "cavities": t.cavities,
                        "through_holes": t.through_holes,
                        "faces": b.solid.face_count(),
                    }));
                }
                self.say(json!({"bodies": rows, "note": "through_holes counts the holes that go right through (the genus of the surface); a blind hole is not counted. cavities are empty spaces closed inside the body."}).to_string());
                Ok(true)
            }
            "projected-area" => {
                self.sync_numbers();
                let dir = direction_of(&w[1..])?;
                let ids: Vec<BodyId> = if self.target_bodies.is_empty() && self.target_body.is_none() {
                    self.doc
                        .bodies()
                        .iter()
                        .filter(|b| b.visible)
                        .map(|b| b.id)
                        .collect()
                } else {
                    self.scope_bodies()?
                };
                if ids.is_empty() {
                    return Err("there is no body to project".into());
                }
                let mut all = rolidium_kernel::Mesh::default();
                let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
                for id in &ids {
                    let b = self.doc.body(*id).ok_or("the body is gone")?;
                    let (l, h) = b.solid.bounding_box().map_err(|e| e.to_string())?;
                    lo = lo.min(l);
                    hi = hi.max(h);
                }
                let dev = ((hi - lo).length() * 0.001).max(0.005);
                for id in &ids {
                    let m = self
                        .doc
                        .body(*id)
                        .ok_or("the body is gone")?
                        .solid
                        .mesh_private(dev, 0.3)
                        .map_err(|e| e.to_string())?;
                    all.append(&m);
                }
                let rows = w
                    .iter()
                    .position(|t| *t == "rows")
                    .and_then(|i| w.get(i + 1))
                    .and_then(|t| t.parse::<usize>().ok())
                    .unwrap_or(4000);
                let (area, size) =
                    all.projected_area(Vec3::new(dir.x as f32, dir.y as f32, dir.z as f32), rows);
                let v = json!({
                    "direction": [round(dir.x), round(dir.y), round(dir.z)],
                    "bodies": ids.iter().map(|i| self.body_label(*i)).collect::<Vec<_>>(),
                    "projected_area_mm2": round(area),
                    "shadow_size_mm": [round(size[0]), round(size[1])],
                    "note": "the area of the shadow of the bodies on a plane square to the direction (looking along it); a hole that you can see through is not counted. For the front area use the direction x, y or z; for the plan area z.",
                });
                self.say(v.to_string());
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

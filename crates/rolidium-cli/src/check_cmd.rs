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
}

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
}

/// The results of the last check, so that a check repeated after a change measures only the pairs of the bodies that changed (a body is the same when its solid is the same one).
#[derive(Default)]
pub struct CollisionCache {
    pairs: HashMap<(BodyId, BodyId), CachedPair>,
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
    if shared > 1e-7 * scale {
        Some((CollisionKind::Overlap, shared))
    } else {
        Some((CollisionKind::Touch, 0.0))
    }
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
    // what is known from the last check
    let mut results: Vec<Option<(f64, f64)>> = vec![None; candidates.len()];
    if let Some(c) = cache {
        let c = c.lock().map_err(|_| "the cache is damaged".to_string())?;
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
                // the kernel measures the distance first and the shared volume only when they meet
                match a.solid.relation(&b.solid, true) {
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
                // the pairs of bodies that did not change since the last call are not measured again
                let r = find_collisions_job(
                    &self.doc,
                    &ids,
                    clearance,
                    std::time::Duration::from_secs_f64(limit_s),
                    Some(&self.collision_cache),
                    &CollisionJob::default(),
                )?;
                let mut pairs: Vec<Value> = Vec::new();
                for p in &r.pairs {
                    let (na, nb) = (self.body_label(p.a), self.body_label(p.b));
                    let (na, nb) = (na.min(nb), na.max(nb));
                    pairs.push(match p.kind {
                        CollisionKind::Overlap => {
                            json!({"a": na, "b": nb, "kind": "overlap", "overlap_mm3": round(p.value)})
                        }
                        CollisionKind::Touch => json!({"a": na, "b": nb, "kind": "touch", "distance_mm": 0}),
                        CollisionKind::Near => {
                            json!({"a": na, "b": nb, "kind": "near", "distance_mm": round(p.value)})
                        }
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
                                } else {
                                    2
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
                    let m = b.solid.mesh(dev, 0.5).map_err(|e| e.to_string())?;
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
                        .mesh(dev, 0.3)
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

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The commands that look at the model and change nothing: the check of collisions between bodies, the topology of a body (closed, parts, cavities, holes through it) and the
//! projected area (the shadow) of bodies in a direction.

use super::Runner;
use glam::{DVec3, Vec3};
use rolidium_doc::BodyId;
use rolidium_kernel::BooleanOp;
use serde_json::{json, Value};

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
}

impl CollisionReport {
    pub fn count(&self, kind: CollisionKind) -> usize {
        self.pairs.iter().filter(|p| p.kind == kind).count()
    }
}

/// The collisions among the bodies `ids` of a document, without changing anything: a quick test with the boxes first (sorted along X, so a few hundred bodies take a moment), then the exact
/// distance for the pairs whose boxes meet, and for those that touch or overlap the volume they share. `clearance` also reports the pairs that are closer than this (mm).
pub fn find_collisions(
    doc: &rolidium_doc::Document,
    ids: &[BodyId],
    clearance: f64,
    budget: std::time::Duration,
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
    // the pairs of simple bodies first (the exact distance of two bodies of many faces takes the longest): within the time limit as many pairs as possible are measured
    candidates.sort_by_key(|(i, j)| {
        let faces = |k: usize| doc.body(boxes[k].0).map_or(0, |b| b.solid.face_count());
        faces(*i) + faces(*j)
    });
    for (done, (i, j)) in candidates.iter().enumerate() {
        if t0.elapsed() > budget {
            report.unchecked = candidates.len() - done;
            break;
        }
        let (a, b) = (
            doc.body(boxes[*i].0).ok_or("a body is gone")?,
            doc.body(boxes[*j].0).ok_or("a body is gone")?,
        );
        if rolidium_kernel::cancel_requested() {
            return Err("cancelled".into());
        }
        let d = a.solid.distance_to(&b.solid).map_err(|e| e.to_string())?;
        if d > clearance.max(1e-6) {
            continue;
        }
        if d > 1e-6 {
            report.pairs.push(CollisionPair {
                a: a.id,
                b: b.id,
                kind: CollisionKind::Near,
                value: d,
            });
            continue;
        }
        let scale = a
            .solid
            .volume()
            .unwrap_or(0.0)
            .min(b.solid.volume().unwrap_or(0.0))
            .max(1e-9);
        let shared = a
            .solid
            .boolean(&b.solid, BooleanOp::Common)
            .ok()
            .and_then(|r| r.solid.volume().ok())
            .unwrap_or(0.0);
        if shared > 1e-7 * scale {
            report.pairs.push(CollisionPair {
                a: a.id,
                b: b.id,
                kind: CollisionKind::Overlap,
                value: shared,
            });
        } else {
            report.pairs.push(CollisionPair {
                a: a.id,
                b: b.id,
                kind: CollisionKind::Touch,
                value: 0.0,
            });
        }
    }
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
                let r = find_collisions(
                    &self.doc,
                    &ids,
                    clearance,
                    std::time::Duration::from_secs_f64(limit_s),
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
                    "note": "kind overlap: they share volume (overlap_mm3); touch: they meet with faces or edges and share none; near (only when clearance > 0): the gap is distance_mm. Pairs whose boxes are apart are not listed. When complete is false the time limit (time_limit) ended the exact measuring: unchecked_pairs pairs whose boxes meet were not measured (the pairs of the simplest bodies are measured first); call again with bodies=[...] for the rest, or with a longer time_limit.",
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

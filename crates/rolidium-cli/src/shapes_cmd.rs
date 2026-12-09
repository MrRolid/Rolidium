// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Shapes of a sketch moved, turned and copied (D168): `move-shapes` (the tool `move_shapes`) moves and turns shapes of a sketch, with `copy` it puts in
//! turned and moved copies; `copy-sketch` (the tool `copy_sketch`) copies a whole sketch onto its own plane or onto the plane chosen by the last `sketch`.
//! A shape of several pieces (an ellipse, a wing profile, a spline, an offset outline) is one shape: its number is its place in `shapes` of describe_model.

use super::Runner;
use rolidium_doc::rolidium_sketch::{DVec2, EntityId, Sketch};
use rolidium_doc::{Command, SketchId, SketchTarget};

/// The words after `word`: `count` numbers.
fn numbers_after(w: &[&str], word: &str, count: usize) -> Result<Option<Vec<f64>>, String> {
    let Some(i) = w.iter().position(|t| *t == word) else {
        return Ok(None);
    };
    let mut v = Vec::new();
    for k in 0..count {
        v.push(
            w.get(i + 1 + k)
                .and_then(|t| t.replace(',', ".").parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .ok_or_else(|| format!("'{word}' needs {count} number(s)"))?,
        );
    }
    Ok(Some(v))
}

/// All the numbers after `word` up to the next word that is not a number.
fn list_after(w: &[&str], word: &str) -> Option<Vec<f64>> {
    let i = w.iter().position(|t| *t == word)?;
    Some(
        w[i + 1..]
            .iter()
            .map_while(|t| t.replace(',', ".").parse::<f64>().ok())
            .collect(),
    )
}

/// The middle of the box round the pieces `ids`.
pub fn middle_of(sketch: &Sketch, ids: &[EntityId]) -> DVec2 {
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for id in ids {
        if let Some(e) = sketch.entity(*id) {
            for p in e.polylines().into_iter().flatten() {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    if lo.is_finite() && hi.is_finite() {
        (lo + hi) * 0.5
    } else {
        DVec2::ZERO
    }
}

impl Runner {
    /// The sketch given by `sketch N` (its number in describe_model), or the current one.
    fn sketch_given(&self, w: &[&str]) -> Result<SketchId, String> {
        match numbers_after(w, "sketch", 1)? {
            Some(n) => {
                let k = n[0] as usize;
                self.doc
                    .sketches()
                    .get(k.wrapping_sub(1))
                    .map(|s| s.id)
                    .ok_or_else(|| {
                        format!(
                            "there is no sketch {k} (the document has {})",
                            self.doc.sketches().len()
                        )
                    })
            }
            None => self
                .sketch
                .filter(|id| self.doc.sketch(*id).is_some())
                .ok_or_else(|| {
                    "there is no current sketch: give `sketch` (its number in describe_model)".to_string()
                }),
        }
    }

    /// Runs `move-shapes` and `copy-sketch`. `Ok(false)`: the word is none of them.
    pub(crate) fn run_shapes_command(&mut self, w: &[&str]) -> Result<bool, String> {
        let delta = DVec2::new(
            numbers_after(w, "dx", 1)?.map_or(0.0, |v| v[0]),
            numbers_after(w, "dy", 1)?.map_or(0.0, |v| v[0]),
        );
        let angle = numbers_after(w, "angle", 1)?.map_or(0.0, |v| v[0]).to_radians();
        match w[0] {
            "move-shapes" => {
                let id = self.sketch_given(w)?;
                let sk = &self.doc.sketch(id).ok_or("no such sketch")?.sketch;
                let shapes = sk.shapes();
                let chosen: Vec<EntityId> = match list_after(w, "shapes") {
                    Some(list) if !list.is_empty() => {
                        let mut v = Vec::new();
                        for n in list {
                            let k = n as usize;
                            let s = shapes.get(k.wrapping_sub(1)).ok_or_else(|| {
                                format!(
                                    "there is no shape {k} in the sketch (it has {} shapes)",
                                    shapes.len()
                                )
                            })?;
                            v.extend(s);
                        }
                        v
                    }
                    _ => shapes.iter().flatten().copied().collect(),
                };
                if chosen.is_empty() {
                    return Err("the sketch has no shapes".into());
                }
                let pivot = match numbers_after(w, "pivot", 2)? {
                    Some(v) => DVec2::new(v[0], v[1]),
                    None => middle_of(sk, &chosen),
                };
                let copy = w.contains(&"copy");
                let n_shapes = sk.copy_shapes(&chosen).len();
                let moved = if copy {
                    // the copies are put in where the shapes are, then moved: one step of Undo would need one command, so the copy is moved before it is put in
                    let mut copies = sk.copy_shapes(&chosen);
                    let mut tmp = Sketch::new();
                    let ids = tmp.paste_shapes(&copies).map_err(|e| e.to_string())?;
                    tmp.transform(&ids, delta, angle, pivot)
                        .map_err(|e| e.to_string())?;
                    copies = tmp.copy_shapes(&tmp.entities().iter().map(|(i, _)| *i).collect::<Vec<_>>());
                    self.doc
                        .apply(Command::AddShapes {
                            target: SketchTarget::Existing(id),
                            shapes: copies,
                        })
                        .map_err(|e| e.to_string())?
                        .created_entities
                } else {
                    self.doc
                        .apply(Command::TransformEntities {
                            sketch: id,
                            entities: chosen,
                            delta,
                            angle,
                            pivot,
                        })
                        .map_err(|e| e.to_string())?
                        .created_entities
                };
                self.sketch = Some(id);
                let sk = &self.doc.sketch(id).ok_or("no such sketch")?.sketch;
                let c = middle_of(sk, &moved);
                self.say(format!(
                    "move-shapes: {n_shapes} shape(s) {} by ({:.3}, {:.3}) mm{}; they are now round ({:.3}, {:.3}); the sketch has {} shape(s) and {} region(s)",
                    if copy { "copied and moved" } else { "moved" },
                    delta.x,
                    delta.y,
                    if angle != 0.0 {
                        format!(
                            " and turned by {:.3} degrees about ({:.3}, {:.3})",
                            angle.to_degrees(),
                            pivot.x,
                            pivot.y
                        )
                    } else {
                        String::new()
                    },
                    c.x,
                    c.y,
                    sk.shape_count(),
                    sk.regions().len()
                ));
            }
            "copy-sketch" => {
                let id = self.sketch_given(w)?;
                let src = self.doc.sketch(id).ok_or("no such sketch")?;
                let all: Vec<EntityId> = src.sketch.entities().iter().map(|(i, _)| *i).collect();
                let mut copies = src.sketch.copy_shapes(&all);
                if delta != DVec2::ZERO || angle != 0.0 {
                    let pivot = match numbers_after(w, "pivot", 2)? {
                        Some(v) => DVec2::new(v[0], v[1]),
                        None => middle_of(&src.sketch, &all),
                    };
                    let mut tmp = Sketch::new();
                    let ids = tmp.paste_shapes(&copies).map_err(|e| e.to_string())?;
                    tmp.transform(&ids, delta, angle, pivot)
                        .map_err(|e| e.to_string())?;
                    copies = tmp.copy_shapes(&tmp.entities().iter().map(|(i, _)| *i).collect::<Vec<_>>());
                }
                // onto the plane of the last `sketch` (with `here`), or a new sketch on its own plane
                let (plane, body) = if w.contains(&"here") {
                    self.plane
                        .ok_or("choose the plane first with start_sketch (`sketch xy`, `sketch top`)")?
                } else {
                    (src.plane, src.target)
                };
                let name = src.name.clone();
                let c = self
                    .doc
                    .apply(Command::AddShapes {
                        target: SketchTarget::New { plane, body },
                        shapes: copies,
                    })
                    .map_err(|e| e.to_string())?;
                let new = c.created_sketch.ok_or("the copy made no sketch")?;
                self.sketch = Some(new);
                self.plane = Some((plane, body));
                let number = self
                    .doc
                    .sketches()
                    .iter()
                    .position(|s| s.id == new)
                    .map_or(0, |k| k + 1);
                let sk = &self.doc.sketch(new).ok_or("no such sketch")?.sketch;
                self.say(format!(
                    "copy-sketch: '{name}' copied as sketch {number} ({} shape(s), {} region(s)); it is the current sketch",
                    sk.shape_count(),
                    sk.regions().len()
                ));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

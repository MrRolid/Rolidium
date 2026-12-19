// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Three tools on a whole body (0.5.0, D161): the offset (the body larger or smaller by the same distance all round), the split by a plane into two bodies, and the section of
//! a body with a plane as a sketch, also at a row of places (the ribs of a wing, the frames of a fuselage: each section is a sketch whose regions can be pulled).

use super::Runner;
use crate::spline_cmd::spline_entities;
use glam::{DVec2, DVec3};
use rolidium_doc::rolidium_sketch::{Entity, PlaneDef};
use rolidium_doc::{Command, SketchTarget};
use rolidium_kernel::SectionCurve;

/// The plane square to an axis at a place along it, with the axes of the sketch as the planes of the program have them.
pub fn axis_plane(axis: &str, position: f64) -> Result<PlaneDef, String> {
    let mut plane = match axis {
        "x" => PlaneDef::yz(),
        "y" => PlaneDef::xz(),
        "z" => PlaneDef::base(),
        other => return Err(format!("the axis must be x, y or z (not '{other}')")),
    };
    let unit = match axis {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        _ => DVec3::Z,
    };
    plane.origin = unit * position;
    Ok(plane)
}

/// The arc through three points as an entity of a sketch (a line when they lie on one).
fn arc_through(a: DVec2, m: DVec2, b: DVec2) -> Entity {
    let d = 2.0 * (a.x * (m.y - b.y) + m.x * (b.y - a.y) + b.x * (a.y - m.y));
    if d.abs() < 1e-12 {
        return Entity::Line { a, b };
    }
    let (a2, m2, b2) = (a.length_squared(), m.length_squared(), b.length_squared());
    let c = DVec2::new(
        (a2 * (m.y - b.y) + m2 * (b.y - a.y) + b2 * (a.y - m.y)) / d,
        (a2 * (b.x - m.x) + m2 * (a.x - b.x) + b2 * (m.x - a.x)) / d,
    );
    let tau = std::f64::consts::TAU;
    let (s, mid, e) = ((a - c).to_angle(), (m - c).to_angle(), (b - c).to_angle());
    // counter-clockwise when the middle is met on the way from the start to the end that way
    let ccw = (mid - s).rem_euclid(tau) < (e - s).rem_euclid(tau);
    Entity::Arc {
        center: c,
        radius: a.distance(c),
        start: s,
        sweep: if ccw {
            (e - s).rem_euclid(tau)
        } else {
            -((s - e).rem_euclid(tau))
        },
    }
}

/// The curves of a section as entities of a sketch on `plane`: the plain ones (lines, arcs, circles) and the smooth ones (a run of many short lines, which is how the kernel
/// gives a freeform curve, becomes one smooth curve through their ends).
pub fn section_entities(curves: &[SectionCurve], plane: &PlaneDef) -> (Vec<Entity>, Vec<Vec<Entity>>) {
    let mut plain = Vec::new();
    let mut lines: Vec<(DVec2, DVec2)> = Vec::new();
    for c in curves {
        match *c {
            SectionCurve::Line { a, b } => lines.push((plane.to_2d(a), plane.to_2d(b))),
            SectionCurve::Arc { a, mid, b } => {
                plain.push(arc_through(plane.to_2d(a), plane.to_2d(mid), plane.to_2d(b)))
            }
            SectionCurve::Circle { center, radius, .. } => plain.push(Entity::Circle {
                center: plane.to_2d(center),
                radius,
            }),
        }
    }
    // chains of lines that follow each other
    let mut smooth = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        let mut end = k + 1;
        while end < lines.len() && lines[end].0.distance(lines[end - 1].1) < 1e-6 {
            end += 1;
        }
        let chain = &lines[k..end];
        // many short pieces that turn a little at a time: a freeform curve
        let gentle = chain.windows(2).all(|w| {
            let (d0, d1) = (
                (w[0].1 - w[0].0).normalize_or_zero(),
                (w[1].1 - w[1].0).normalize_or_zero(),
            );
            d0.dot(d1) > 0.8
        });
        if chain.len() >= 6 && gentle {
            let mut pts: Vec<DVec2> = chain.iter().map(|l| l.0).collect();
            let closed = chain[chain.len() - 1].1.distance(chain[0].0) < 1e-6;
            if !closed {
                pts.push(chain[chain.len() - 1].1);
            }
            match spline_entities(&pts, closed, None, None) {
                Ok((es, _)) => smooth.push(es),
                Err(_) => plain.extend(chain.iter().map(|l| Entity::Line { a: l.0, b: l.1 })),
            }
        } else {
            plain.extend(
                chain
                    .iter()
                    .filter(|l| l.0.distance(l.1) > 1e-6)
                    .map(|l| Entity::Line { a: l.0, b: l.1 }),
            );
        }
        k = end;
    }
    (plain, smooth)
}

impl Runner {
    /// Runs `offset-body`, `split-body` and `section-sketch`. `Ok(false)`: the word is none of them.
    pub(crate) fn run_bodytools_command(&mut self, w: &[&str]) -> Result<bool, String> {
        let numbers = |word: &str| -> Option<Vec<f64>> {
            let i = w.iter().position(|t| *t == word)?;
            Some(
                w[i + 1..]
                    .iter()
                    .map_while(|t| t.replace(',', ".").parse::<f64>().ok())
                    .collect(),
            )
        };
        let one = |word: &str| -> Result<Option<f64>, String> {
            match numbers(word) {
                None => Ok(None),
                Some(v) if v.len() == 1 => Ok(Some(v[0])),
                Some(_) => Err(format!("'{word}' needs one number")),
            }
        };
        let word_after = |word: &str| {
            w.iter()
                .position(|t| *t == word)
                .and_then(|i| w.get(i + 1))
                .copied()
        };
        // the plane of a split or of a section: an axis and a place, or a point and a normal
        let plane_of = |position: f64| -> Result<(DVec3, DVec3), String> {
            if let Some(n) = numbers("normal") {
                if n.len() != 3 {
                    return Err("'normal' needs x y z".into());
                }
                let p = numbers("point")
                    .filter(|p| p.len() == 3)
                    .ok_or("with `normal` give the `point` x y z that the plane goes through")?;
                return Ok((DVec3::new(p[0], p[1], p[2]), DVec3::new(n[0], n[1], n[2])));
            }
            let axis = word_after("axis")
                .ok_or("give the plane: `axis` x, y or z and `position`, or `point` and `normal`")?;
            let pl = axis_plane(axis, position)?;
            Ok((
                pl.origin,
                match axis {
                    "x" => DVec3::X,
                    "y" => DVec3::Y,
                    _ => DVec3::Z,
                },
            ))
        };
        match w[0] {
            "repair-faces" => {
                let tolerance = one("tolerance")?.unwrap_or(rolidium_doc::REPAIR_TOLERANCE);
                let bodies = self.scope_bodies()?;
                let c = self
                    .doc
                    .apply(Command::RepairFaces {
                        bodies,
                        tolerance,
                        then: None,
                    })
                    .map_err(|e| e.to_string())?;
                self.say(format!("repair-faces: {}", c.notice.unwrap_or_default()));
            }
            "offset-body" => {
                let d = one("distance")?.ok_or(
                    "'distance' is missing (mm; positive makes the body larger all round, negative smaller)",
                )?;
                let id = self.first_body()?;
                let body = self.doc.body(id).ok_or("that body is gone")?;
                let (solid, name) = (body.solid.clone(), body.name.clone());
                let out = solid
                    .offset(d, !w.contains(&"sharp"))
                    .map_err(|e| e.to_string())?;
                let (v0, v1) = (
                    solid.volume().map_err(|e| e.to_string())?,
                    out.volume().map_err(|e| e.to_string())?,
                );
                let depth0 = self.doc.undo_depth();
                self.doc
                    .apply(Command::AddNamedSolids {
                        solids: vec![(out, format!("{name} offset"))],
                    })
                    .map_err(|e| e.to_string())?;
                if w.contains(&"replace") {
                    self.doc
                        .apply(Command::DeleteBody { body: id })
                        .map_err(|e| e.to_string())?;
                    let grown = self.doc.undo_depth().saturating_sub(depth0);
                    if grown >= 2 {
                        self.doc.merge_undo_steps(grown);
                    }
                }
                self.say(format!(
                    "offset-body: '{name}' by {d} mm all round: volume {v0:.3} -> {v1:.3} mm3; {}",
                    if w.contains(&"replace") {
                        "the body is replaced by its offset"
                    } else {
                        "the offset is a new body, the body itself stays"
                    }
                ));
            }
            "split-body" => {
                let (point, normal) = plane_of(one("position")?.unwrap_or(0.0))?;
                let id = self.first_body()?;
                let body = self.doc.body(id).ok_or("that body is gone")?;
                let (solid, name) = (body.solid.clone(), body.name.clone());
                let (front, back) = solid.split_by_plane(point, normal).map_err(|e| e.to_string())?;
                if front.is_empty() || back.is_empty() {
                    return Err(format!("the plane does not go through the body '{name}': all of it lies on one side, nothing is split"));
                }
                let whole = solid.volume().map_err(|e| e.to_string())?;
                let vol =
                    |v: &[rolidium_kernel::Solid]| -> f64 { v.iter().filter_map(|s| s.volume().ok()).sum() };
                let (va, vb) = (vol(&front), vol(&back));
                if (va + vb - whole).abs() > 1e-4 * whole.max(1e-6) {
                    return Err(format!("the split did not come out right (the parts have {:.3} mm3 together, the body {whole:.3}): the model is unchanged", va + vb));
                }
                let mut solids = Vec::new();
                for (k, s) in front.into_iter().enumerate() {
                    solids.push((
                        s,
                        if k == 0 {
                            format!("{name} A")
                        } else {
                            format!("{name} A{}", k + 1)
                        },
                    ));
                }
                for (k, s) in back.into_iter().enumerate() {
                    solids.push((
                        s,
                        if k == 0 {
                            format!("{name} B")
                        } else {
                            format!("{name} B{}", k + 1)
                        },
                    ));
                }
                let count = solids.len();
                let depth0 = self.doc.undo_depth();
                self.doc
                    .apply(Command::AddNamedSolids { solids })
                    .map_err(|e| e.to_string())?;
                self.doc
                    .apply(Command::DeleteBody { body: id })
                    .map_err(|e| e.to_string())?;
                let grown = self.doc.undo_depth().saturating_sub(depth0);
                if grown >= 2 {
                    self.doc.merge_undo_steps(grown);
                }
                self.say(format!(
                    "split-body: '{name}' is now {count} bodies: '{name} A' on the side of the normal ({va:.3} mm3) and '{name} B' on the other ({vb:.3} mm3)"
                ));
            }
            "section-sketch" => {
                let axis = word_after("axis")
                    .ok_or("'axis' is missing: x, y or z (the sections are square to it)")?;
                let mut places: Vec<f64> = numbers("positions").unwrap_or_default();
                if places.is_empty() {
                    let first = one("position")?.ok_or(
                        "give `position` (and `count` and `step` for a row of sections) or `positions`",
                    )?;
                    let count = one("count")?.map_or(1, |v| v as usize);
                    let step = one("step")?.unwrap_or(0.0);
                    if count > 1 && step == 0.0 {
                        return Err(
                            "a row of sections needs `step` (the distance from one to the next)".into(),
                        );
                    }
                    places = (0..count.max(1)).map(|k| first + step * k as f64).collect();
                }
                if places.len() > 200 {
                    return Err("at most 200 sections in one call".into());
                }
                let id = self.first_body()?;
                let body = self.doc.body(id).ok_or("that body is gone")?;
                let (solid, name) = (body.solid.clone(), body.name.clone());
                let depth0 = self.doc.undo_depth();
                let mut rows = Vec::new();
                let mut made = 0;
                let result = (|| -> Result<(), String> {
                    for at in &places {
                        let plane = axis_plane(axis, *at)?;
                        let curves = solid
                            .section(plane.origin, plane.normal, 0.01)
                            .map_err(|e| e.to_string())?;
                        if curves.is_empty() {
                            rows.push(format!(
                                "{axis} = {at}: the plane does not meet the body, no sketch"
                            ));
                            continue;
                        }
                        let (plain, smooth) = section_entities(&curves, &plane);
                        let mut target = SketchTarget::New { plane, body: None };
                        let mut sketch = None;
                        let mut groups: Vec<(bool, Vec<Entity>)> = Vec::new();
                        if !plain.is_empty() {
                            groups.push((false, plain));
                        }
                        groups.extend(smooth.into_iter().map(|es| (true, es)));
                        for (is_smooth, entities) in groups {
                            let cmd = if is_smooth {
                                Command::AddSmooth {
                                    target: target.clone(),
                                    entities,
                                }
                            } else {
                                Command::AddEntities {
                                    target: target.clone(),
                                    entities,
                                }
                            };
                            let c = self.doc.apply(cmd).map_err(|e| e.to_string())?;
                            if let Some(s) = c.created_sketch {
                                sketch = Some(s);
                                target = SketchTarget::Existing(s);
                            }
                        }
                        let Some(s) = sketch else { continue };
                        made += 1;
                        self.sketch = Some(s);
                        let sk = self.doc.sketch(s).ok_or("the sketch of the section is gone")?;
                        let regions = sk.sketch.regions();
                        let area: f64 = regions.iter().map(|r| r.area()).sum();
                        rows.push(format!(
                            "{axis} = {at}: sketch '{}', {} region(s), area {:.3} mm2",
                            sk.name,
                            regions.len(),
                            area
                        ));
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    while self.doc.undo_depth() > depth0 {
                        if !self.doc.undo() {
                            break;
                        }
                    }
                    return Err(e);
                }
                let grown = self.doc.undo_depth().saturating_sub(depth0);
                if grown >= 2 {
                    self.doc.merge_undo_steps(grown);
                }
                self.say(format!(
                    "section-sketch: {made} section(s) of '{name}' as sketches (the last one is the current sketch; its regions can be pulled)\n{}",
                    rows.join("\n")
                ));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

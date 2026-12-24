// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Random sequences of operations (R4-2). Every sequence comes from a number (the seed), so it can be made again, and it is a list of lines of the command line, so a fault can be read and
//! replayed. After every line the document is compared with what the line has to do, worked out in another way: points in space are asked whether they lie in the bodies before and after.
//!
//! * `cargo test -p rolidium-cli --test random_sequences` runs a few seeds and the shortest cases of the faults that were found.
//! * `ROLIDIUM_RANDOM=1000..3000 ROLIDIUM_RANDOM_OUT=<folder> cargo test --release ... -- --ignored thousands` runs many (`ROLIDIUM_RANDOM_JOBS`, `ROLIDIUM_RANDOM_STEPS`); every fault is a file of lines.
//! * `ROLIDIUM_RANDOM_FILE=<file> ... -- --ignored child --nocapture` replays one, `... -- --ignored shorten --nocapture` makes it as short as it goes.

use rolidium_cli::Runner;
use rolidium_doc::{region_profile, State};
use rolidium_kernel::{DVec3, FaceKind, Solid};
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The longest a line may take.
const LINE_LIMIT: f64 = 60.0;
/// The same for a shell, which the kernel is stopped at after a minute (Open CASCADE can compare the edges of a face with each other without end).
const SHELL_LIMIT: f64 = 140.0;
const POINTS: usize = 160;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Mostly whole and half millimetres (faces fall together then, as on real parts), sometimes any number.
    fn size(&mut self, from: f64, to: f64) -> f64 {
        let to = to.max(from);
        let v = from + (to - from) * self.unit();
        let v = if self.below(8) == 0 {
            (v * 1000.0).round() / 1000.0
        } else {
            (v * 2.0).round() / 2.0
        };
        v.clamp(from, to)
    }
    fn of<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

// ---- what a line has to do ----

/// How a line ended.
enum Said {
    Done,
    Refused(String),
}

struct Session {
    r: Runner,
    /// The states that Undo goes through, and where the document is among them (`None`: a state inside a line that made more steps).
    states: Vec<Option<Arc<State>>>,
    at: usize,
}

fn same_state(a: &State, b: &State) -> Result<(), String> {
    if a.bodies.len() != b.bodies.len() {
        return Err(format!("{} bodies and {}", a.bodies.len(), b.bodies.len()));
    }
    for (x, y) in a.bodies.iter().zip(&b.bodies) {
        if x.id != y.id || x.name != y.name || x.color != y.color || x.visible != y.visible {
            return Err(format!("the body {} is not the same as {}", x.name, y.name));
        }
        if !x.solid.is_same_solid(&y.solid) {
            return Err(format!("the shape of {} is another one", x.name));
        }
        if format!("{:?}", x.features) != format!("{:?}", y.features) {
            return Err(format!("the features of {} are others", x.name));
        }
    }
    for (what, x, y) in [
        (
            "sketches",
            format!("{:?}", a.sketches),
            format!("{:?}", b.sketches),
        ),
        ("links", format!("{:?}", a.links), format!("{:?}", b.links)),
        ("groups", format!("{:?}", a.groups), format!("{:?}", b.groups)),
    ] {
        if x != y {
            return Err(format!("the {what} are not the same"));
        }
    }
    Ok(())
}

fn volume(s: &Solid) -> f64 {
    s.volume().unwrap_or(f64::NAN)
}

fn holds(s: &Solid, p: DVec3) -> bool {
    s.contains_point(p).unwrap_or(false)
}

fn seed_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Compares `is` with `should` at random points of the box; a point nearer than 0.03 mm to a border of what should be is left out.
fn compare(
    line: &str,
    around: &[&Solid],
    should: &dyn Fn(DVec3) -> bool,
    is: &dyn Fn(DVec3) -> bool,
) -> Result<(), String> {
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for s in around {
        let p = s.props().map_err(|e| e.to_string())?;
        lo = lo.min(p.min);
        hi = hi.max(p.max);
    }
    let grow = (hi - lo) * 0.03 + DVec3::splat(0.1);
    let (lo, hi) = (lo - grow, hi + grow);
    let mut rng = Rng(seed_of(line));
    let mut wrong = Vec::new();
    for _ in 0..POINTS {
        let p = lo + (hi - lo) * DVec3::new(rng.unit(), rng.unit(), rng.unit());
        let want = should(p);
        if want == is(p) {
            continue;
        }
        let near = [DVec3::X, DVec3::Y, DVec3::Z]
            .iter()
            .flat_map(|d| [*d * 0.03, *d * -0.03])
            .any(|d| should(p + d) != want);
        if !near {
            wrong.push((p, want));
        }
    }
    match wrong.first() {
        None => Ok(()),
        Some((p, want)) => Err(format!(
            "{} of {POINTS} points are wrong, the first ({:.3} {:.3} {:.3}) should be {}",
            wrong.len(),
            p.x,
            p.y,
            p.z,
            if *want { "inside" } else { "outside" }
        )),
    }
}

fn close(what: &str, is: f64, should: f64, scale: f64) -> Result<(), String> {
    if (is - should).abs() <= 1e-4 * scale.abs() + 1e-3 {
        Ok(())
    } else {
        Err(format!("{what} is {is:.4}, it should be {should:.4}"))
    }
}

fn num(w: &[String], i: usize) -> f64 {
    w.get(i).and_then(|s| s.parse().ok()).unwrap_or(f64::NAN)
}

/// The number after a word of the line.
fn after(w: &[String], word: &str) -> Option<usize> {
    let i = w.iter().position(|x| x == word)?;
    w.get(i + 1)?.parse().ok()
}

fn axis(name: &str) -> DVec3 {
    match name {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        _ => DVec3::Z,
    }
}

impl Session {
    fn new() -> Session {
        let mut r = Runner::new();
        r.quiet = true;
        let first = r.doc.state().clone();
        Session {
            r,
            states: vec![Some(first)],
            at: 0,
        }
    }

    /// Runs one line and checks what it did. `Err`: a fault.
    fn step(&mut self, line: &str) -> Result<Said, String> {
        let before = self.r.doc.state().clone();
        let depth = self.r.doc.undo_depth();
        let tool = self.region_tools(line);
        let t = Instant::now();
        let said = if line == "reopen" {
            self.reopen()?
        } else {
            self.r.run_line(line)
        };
        let took = t.elapsed().as_secs_f64();
        let now = self.r.doc.state().clone();
        let limit = if line.starts_with("shell") || line.starts_with("round") || line.starts_with("chamfer") {
            SHELL_LIMIT
        } else {
            LINE_LIMIT
        };
        if took > limit {
            return Err(format!("SLOW: the line took {took:.0} s"));
        }
        if let Err(e) = said {
            same_state(&before, &now).map_err(|x| format!("CHANGED: the line was refused ({e}) and {x}"))?;
            if self.r.doc.undo_depth() != depth {
                return Err(format!(
                    "CHANGED: the line was refused ({e}) and Undo has another step"
                ));
            }
            if e.contains(rolidium_kernel::remote::HELPER_LOST) {
                return Err("CRASH: the helper process ended".into());
            }
            return Ok(Said::Refused(e));
        }
        match line {
            "undo" | "redo" => {
                self.at = if line == "undo" {
                    self.at.wrapping_sub(1)
                } else {
                    self.at + 1
                };
                match self.states.get(self.at) {
                    Some(Some(s)) => same_state(s, &now).map_err(|e| format!("UNDO: after {line} {e}"))?,
                    Some(None) => self.states[self.at] = Some(now.clone()),
                    None => return Err(format!("UNDO: {line} went where no step is")),
                }
                return Ok(Said::Done);
            }
            "reopen" => {
                self.states = vec![Some(now)];
                self.at = 0;
                return Ok(Said::Done);
            }
            _ => {}
        }
        let made = self.r.doc.undo_depth().saturating_sub(depth);
        self.states.truncate(self.at + 1);
        for k in 0..made {
            self.states.push((k + 1 == made).then(|| now.clone()));
        }
        self.at += made;
        for b in &now.bodies {
            if before.bodies.iter().any(|o| o.solid.is_same_solid(&b.solid)) {
                continue;
            }
            if !b.solid.is_valid() {
                return Err(format!("INVALID: {} is no valid solid", b.name));
            }
            let v = volume(&b.solid);
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("INVALID: {} has the volume {v}", b.name));
            }
        }
        self.look(line, &before, &now, &tool)
            .map_err(|e| format!("WRONG: {e}"))?;
        Ok(Said::Done)
    }

    /// The document written to a file and read again is the same, and goes on.
    fn reopen(&mut self) -> Result<Result<(), String>, String> {
        let path = std::env::temp_dir().join(format!(
            "random-{}-{:?}.rolidium",
            std::process::id(),
            std::thread::current().id()
        ));
        self.r
            .run_line(&format!("save \"{}\"", path.display()))
            .map_err(|e| format!("FILE: it cannot be saved: {e}"))?;
        let mut r = Runner::new();
        r.quiet = true;
        let opened = r.open_file(&path);
        let _ = std::fs::remove_file(&path);
        opened.map_err(|e| format!("FILE: it cannot be opened: {e}"))?;
        let (a, b) = (self.r.doc.state().clone(), r.doc.state().clone());
        if a.bodies.len() != b.bodies.len() || a.sketches.len() != b.sketches.len() {
            return Err("FILE: the opened file has another number of bodies or sketches".into());
        }
        for (x, y) in a.bodies.iter().zip(&b.bodies) {
            let (v, u) = (volume(&x.solid), volume(&y.solid));
            if x.name != y.name || x.visible != y.visible || x.color != y.color {
                return Err(format!("FILE: {} came back as {}", x.name, y.name));
            }
            if x.solid.face_count() != y.solid.face_count() || (v - u).abs() > 1e-7 * v.abs() + 1e-9 {
                return Err(format!(
                    "FILE: {} had the volume {v} and came back with {u}",
                    x.name
                ));
            }
            if x.features.len() != y.features.len() {
                return Err(format!(
                    "FILE: {} had {} rounds and came back with {}",
                    x.name,
                    x.features.len(),
                    y.features.len()
                ));
            }
        }
        for (x, y) in a.sketches.iter().zip(&b.sketches) {
            if x.name != y.name || format!("{:?}", x.sketch) != format!("{:?}", y.sketch) {
                return Err(format!("FILE: the sketch {} is another one", x.name));
            }
        }
        self.r = r;
        Ok(Ok(()))
    }

    /// For a pull of a region: the prism that it stands for, to both sides of the plane.
    fn region_tools(&self, line: &str) -> Vec<Solid> {
        let w: Vec<String> = line.split_whitespace().map(String::from).collect();
        if w.first().map(String::as_str) != Some("pull-region") {
            return Vec::new();
        }
        let Some(sd) = self.r.doc.sketches().last() else {
            return Vec::new();
        };
        let regions = sd.sketch.regions();
        let Some(reg) = regions.get(num(&w, 1) as usize) else {
            return Vec::new();
        };
        let d = num(&w, 2);
        let p = region_profile(reg);
        [d, -d]
            .iter()
            .filter_map(|d| {
                Solid::extrude_profile(&p, sd.plane.origin, sd.plane.normal, sd.plane.x_dir, *d).ok()
            })
            .collect()
    }

    fn look(&self, line: &str, before: &State, now: &State, tools: &[Solid]) -> Result<(), String> {
        // the copies that a link made follow their source: they are no business of the line
        let made: Vec<u64> = now
            .links
            .iter()
            .chain(&before.links)
            // (a shell has no source: its result is the body itself)
            .filter(|l| !l.sources.is_empty())
            .flat_map(|l| l.results.iter().filter(|r| !l.sources.contains(r)).copied())
            .collect();
        let w: Vec<String> = line.split_whitespace().map(String::from).collect();
        let n = after(&w, "body").or_else(|| after(&w, "from")).unwrap_or(1);
        let was = before.bodies.get(n - 1);
        // the same body afterwards
        let is = was.and_then(|b| now.bodies.iter().find(|x| x.id == b.id));
        let untouched = |but: &[u64]| -> Result<(), String> {
            for b in before
                .bodies
                .iter()
                .filter(|b| !but.contains(&b.id) && !made.contains(&b.id))
            {
                match now.bodies.iter().find(|x| x.id == b.id) {
                    Some(x) if x.solid.is_same_solid(&b.solid) => {}
                    Some(_) => {
                        return Err(format!(
                            "{} was changed and has nothing to do with the line",
                            b.name
                        ))
                    }
                    None => return Err(format!("{} is gone and has nothing to do with the line", b.name)),
                }
            }
            Ok(())
        };
        let new: Vec<_> = now
            .bodies
            .iter()
            .filter(|b| !before.bodies.iter().any(|o| o.id == b.id))
            .collect();
        let any = |s: &State, p: DVec3| {
            s.bodies
                .iter()
                .any(|b| !made.contains(&b.id) && holds(&b.solid, p))
        };
        let all: Vec<&Solid> = before
            .bodies
            .iter()
            .chain(&now.bodies)
            .map(|b| &b.solid)
            .collect();
        let pi = std::f64::consts::PI;
        match w[0].as_str() {
            "box" | "cylinder" | "cone" => {
                untouched(&[])?;
                let v = match w[0].as_str() {
                    "box" => num(&w, 1) * num(&w, 2) * num(&w, 3),
                    "cylinder" => pi * num(&w, 1).powi(2) * num(&w, 2),
                    _ => {
                        let (a, b) = (num(&w, 1), num(&w, 2));
                        pi / 3.0 * num(&w, 3) * (a * a + a * b + b * b)
                    }
                };
                let [b] = new[..] else {
                    return Err(format!("{} new bodies", new.len()));
                };
                close("the volume", volume(&b.solid), v, v)
            }
            "move" | "rotate" | "mirror" => {
                let (Some(a), v) = (was, was.map_or(0.0, |b| volume(&b.solid))) else {
                    return Ok(());
                };
                let kept = w.iter().any(|x| x == "keep" || x == "copy");
                untouched(if kept { &[] } else { std::slice::from_ref(&a.id) })?;
                let b = if kept { new.first().copied() } else { is };
                let Some(b) = b else {
                    return Err("the body is not there".into());
                };
                close("the volume", volume(&b.solid), v, v)?;
                let back = |p: DVec3| -> DVec3 {
                    match w[0].as_str() {
                        "move" => p - DVec3::new(num(&w, 1), num(&w, 2), num(&w, 3)),
                        "mirror" => {
                            let (n, c) = (axis(&w[1]), num(&w, 3));
                            p + n * (2.0 * (c - p.dot(n)))
                        }
                        _ => {
                            let c = DVec3::new(num(&w, 4), num(&w, 5), num(&w, 6));
                            c + glam::DQuat::from_axis_angle(axis(&w[1]), -num(&w, 2).to_radians()) * (p - c)
                        }
                    }
                };
                compare(line, &[&a.solid, &b.solid], &|p| holds(&a.solid, back(p)), &|p| {
                    holds(&b.solid, p)
                })
            }
            "linear-pattern" => {
                untouched(&[])?;
                let Some(a) = was else { return Ok(()) };
                let count = num(&w, 1) as usize;
                if new.len() + 1 != count {
                    return Err(format!("{} new bodies of {count} pieces", new.len()));
                }
                let step = DVec3::new(num(&w, 3), num(&w, 4), num(&w, 5)).normalize() * num(&w, 2);
                for (k, b) in new.iter().enumerate() {
                    let d = step * (k + 1) as f64;
                    compare(line, &[&b.solid], &|p| holds(&a.solid, p - d), &|p| {
                        holds(&b.solid, p)
                    })?;
                }
                Ok(())
            }
            "combine" => {
                let of = |i: usize| before.bodies.get(num(&w, i) as usize - 1);
                let (Some(a), Some(b)) = (of(2), of(3)) else {
                    return Ok(());
                };
                untouched(&[a.id, b.id])?;
                let Some(r) = now.bodies.iter().find(|x| x.id == a.id) else {
                    return Err("the target is gone".into());
                };
                let should = |p: DVec3| {
                    let (x, y) = (holds(&a.solid, p), holds(&b.solid, p));
                    match w[1].as_str() {
                        "merge" => x || y,
                        "cut" => x && !y,
                        _ => x && y,
                    }
                };
                compare(line, &[&a.solid, &b.solid], &should, &|p| {
                    // (a cut can divide the body)
                    holds(&r.solid, p) || new.iter().any(|b| holds(&b.solid, p))
                })
            }
            "pull-region" => {
                let mode = w[3].as_str();
                if tools.is_empty() {
                    return Ok(());
                }
                if mode == "new" {
                    untouched(&[])?;
                    let [b] = new[..] else {
                        return Err(format!("{} new bodies", new.len()));
                    };
                    // (a negative distance would lead into the body the sketch lies on: the program pulls it out of it then, and says so)
                    let one =
                        |t: &Solid| compare(line, &[t, &b.solid], &|p| holds(t, p), &|p| holds(&b.solid, p));
                    return one(&tools[0]).or_else(|e| tools.get(1).map_or(Err(e), one));
                }
                // which way the pull goes, and what the automatic mode does, is a choice of the program; the shape has to be right for one of them
                let mut said = String::new();
                for t in tools {
                    for cut in [false, true] {
                        if (cut && mode == "add") || (!cut && mode == "cut") {
                            continue;
                        }
                        let should = |p: DVec3| {
                            let x = any(before, p);
                            if cut {
                                // (a body that lies wholly in the tool is left as it is)
                                x && (!holds(t, p)
                                    || before.bodies.iter().any(|b| {
                                        holds(&b.solid, p)
                                            && now
                                                .bodies
                                                .iter()
                                                .any(|y| y.id == b.id && y.solid.is_same_solid(&b.solid))
                                    }))
                            } else {
                                x || holds(t, p)
                            }
                        };
                        let mut around = all.clone();
                        around.push(t);
                        match compare(line, &around, &should, &|p| any(now, p)) {
                            Ok(()) => return Ok(()),
                            Err(e) => said = format!("{said} / {e}"),
                        }
                    }
                }
                Err(said)
            }
            "pull" => {
                let (Some(a), Some(b)) = (was, is) else {
                    return Ok(());
                };
                let id = w[1].trim_start_matches('#').parse::<u32>().unwrap_or(0);
                let d = num(&w, 2);
                let f = a
                    .solid
                    .face_info(rolidium_kernel::FaceId(id))
                    .map_err(|e| e.to_string())?;
                let change = volume(&b.solid) - volume(&a.solid);
                if f.kind != FaceKind::Plane {
                    return Ok(());
                }
                // (rounds that cannot be kept are taken out, and that is said)
                let told = self.r.log.last().is_some_and(|l| l.contains("ound"));
                if change * d <= 0.0 && !told {
                    return Err(format!("a pull by {d} changed the volume by {change:.4}"));
                }
                // the pulled body and the others, without the copies that follow
                let here = |s: &State, p: DVec3, with: bool| {
                    s.bodies.iter().any(|o| {
                        (if o.id == a.id { with } else { !made.contains(&o.id) }) && holds(&o.solid, p)
                    })
                };
                let deep = 0.03
                    + a.solid
                        .blend_map()
                        .components
                        .iter()
                        .flat_map(|c| &c.roundings)
                        .map(|r| 2.0 * r.size)
                        .fold(0.0, f64::max);
                if told {
                    // the shape next to the face is another one: only that the body is not lost
                    let most = 3.0 * f.area * d.abs()
                        + a.solid
                            .blend_map()
                            .components
                            .iter()
                            .flat_map(|c| &c.faces)
                            .filter_map(|x| a.solid.face_info(*x).ok())
                            .map(|i| i.area * deep)
                            .sum::<f64>();
                    return if change.abs() <= most {
                        Ok(())
                    } else {
                        Err(format!("a pull by {d} changed the volume by {change:.4}"))
                    };
                }
                let height = |p: DVec3| (p - f.origin).dot(f.normal);
                let should = |p: DVec3| {
                    let (x, y, h) = (holds(&a.solid, p), here(now, p, true), height(p));
                    // (rounds next to the face move with it)
                    let slab = h > d.min(0.0) - deep && h < d.max(0.0) + deep;
                    if slab && y == (d > 0.0) {
                        y
                    } else {
                        x || here(before, p, false)
                    }
                };
                compare(line, &all, &should, &|p| here(now, p, true))
            }
            "round" | "chamfer" => {
                let (Some(a), Some(b)) = (was, is) else {
                    return Ok(());
                };
                untouched(&[a.id])?;
                let edges = w
                    .iter()
                    .skip(3)
                    .take_while(|x| x.as_str() != "body")
                    .filter_map(|x| x.parse::<u32>().ok())
                    .count();
                if edges == 1 {
                    // one edge is an outer or an inner one: material goes away or comes, never both
                    let more = volume(&b.solid) > volume(&a.solid);
                    let should = |p: DVec3| {
                        let (x, y) = (holds(&a.solid, p), holds(&b.solid, p));
                        if more {
                            x || y
                        } else {
                            x && y
                        }
                    };
                    compare(line, &[&a.solid, &b.solid], &should, &|p| holds(&b.solid, p))?;
                }
                Ok(())
            }
            "hole" => {
                let (Some(a), Some(b)) = (was, is) else {
                    return Ok(());
                };
                let r = 0.5 * num(&w, w.iter().position(|x| x == "diameter").unwrap_or(0) + 1);
                let p = a.solid.props().map_err(|e| e.to_string())?;
                let deep = after(&w, "depth").map_or((p.max - p.min).length(), |d| d as f64);
                let parts: f64 = new.iter().map(|b| volume(&b.solid)).sum();
                let lost = volume(&a.solid) - volume(&b.solid) - parts;
                if new
                    .iter()
                    .any(|x| volume(&x.solid) > volume(&b.solid) * (1.0 + 1e-9))
                {
                    return Err("the body kept the smaller part".into());
                }
                if !(lost > 0.0 && lost <= pi * r * r * deep * 1.001 + 1e-3) {
                    return Err(format!("the hole took {lost:.4} mm3"));
                }
                let left = |p: DVec3| holds(&b.solid, p) || new.iter().any(|x| holds(&x.solid, p));
                compare(line, &[&a.solid], &|p| holds(&a.solid, p) && left(p), &left)
            }
            "shell" => {
                let (Some(a), Some(b)) = (was, is) else {
                    return Ok(());
                };
                untouched(&[a.id])?;
                let t = num(&w, 1);
                if volume(&b.solid) >= volume(&a.solid) {
                    return Err("the hollow body is not smaller".into());
                }
                // what was taken out lies a wall deep in the body, looked at from every side but the open one
                let open: Vec<DVec3> = w
                    .iter()
                    .filter_map(|x| {
                        let s = match x.chars().nth(1)? {
                            '+' => 1.0,
                            '-' => -1.0,
                            _ => return None,
                        };
                        (x.len() == 2).then(|| axis(&x[..1]) * s)
                    })
                    .collect();
                let dirs: Vec<DVec3> = [DVec3::X, DVec3::Y, DVec3::Z]
                    .iter()
                    .flat_map(|d| [*d, -*d])
                    .filter(|d| !open.contains(d))
                    .collect();
                let should = |p: DVec3| {
                    let (x, y) = (holds(&a.solid, p), holds(&b.solid, p));
                    x && (y || dirs.iter().any(|d| !holds(&a.solid, p + *d * (t * 0.97))))
                };
                compare(line, &[&a.solid], &should, &|p| holds(&b.solid, p))
            }
            "split-body" => {
                let Some(a) = was else { return Ok(()) };
                untouched(&[a.id])?;
                let sum: f64 = is.iter().chain(&new).map(|b| volume(&b.solid)).sum();
                close("the sum of the parts", sum, volume(&a.solid), volume(&a.solid))
            }
            "edit-feature" | "sketch" | "circle" | "rect" | "polygon" | "slot" | "rounded-rect"
            | "delete" => {
                if w[0] != "edit-feature" && w[0] != "delete" {
                    untouched(&[])?;
                }
                if w[0] == "delete" && now.bodies.len() + 1 != before.bodies.len() {
                    return Err("not one body was deleted".into());
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The next lines (a sketch and its pull are a few of them).
    fn think(&self, g: &mut Rng) -> Vec<String> {
        let bodies = self.r.doc.bodies();
        let place = |g: &mut Rng| {
            format!(
                "{} {} {}",
                g.size(-30.0, 30.0),
                g.size(-30.0, 30.0),
                g.size(-15.0, 15.0)
            )
        };
        if bodies.is_empty() || (bodies.len() < 4 && g.below(5) == 0) {
            let n = bodies.len() + 1;
            return match g.below(4) {
                0 | 1 => vec![
                    format!(
                        "box {} {} {}",
                        g.size(8.0, 60.0),
                        g.size(8.0, 50.0),
                        g.size(4.0, 30.0)
                    ),
                    format!("move {} body {n}", place(g)),
                ],
                2 => vec![format!(
                    "cylinder {} {} at {} axis {}",
                    g.size(3.0, 20.0),
                    g.size(5.0, 50.0),
                    place(g),
                    g.of(&["x", "y", "z"])
                )],
                _ => vec![format!(
                    "cone {} {} {} at {} axis {}",
                    g.size(6.0, 20.0),
                    g.size(1.0, 5.5),
                    g.size(5.0, 40.0),
                    place(g),
                    g.of(&["x", "y", "z"])
                )],
            };
        }
        let n = 1 + g.below(bodies.len());
        let s = &bodies[n - 1].solid;
        let Ok(p) = s.props() else {
            return vec!["undo".into()];
        };
        let planes: Vec<(u32, f64)> = s
            .faces()
            .filter_map(|f| s.face_info(f).ok().map(|i| (f.0, i)))
            .filter(|(_, i)| i.kind == FaceKind::Plane && i.area > 2.0)
            .map(|(f, i)| (f, i.area))
            .collect();
        let least = (p.max - p.min).min_element();
        match g.below(26) {
            0..=4 => {
                // a sketch on a face or on a plane, one shape, and its pull
                let on_face = !planes.is_empty() && g.below(4) != 0;
                let (first, u, v, z) = if on_face {
                    let (f, area) = planes[g.below(planes.len())];
                    let r = 0.5 * area.sqrt();
                    let c = self.middle_on_plane(n, f);
                    let z = g.size(-r, r);
                    (format!("sketch #{f} body {n}"), c.0 + z, c.1 + g.size(-r, r), r)
                } else {
                    let plane = g.of(&["xy", "xz", "yz"]);
                    (
                        format!("sketch {plane} {}", g.size(-20.0, 20.0)),
                        g.size(-20.0, 20.0),
                        g.size(-20.0, 20.0),
                        15.0,
                    )
                };
                let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
                let (u, v) = (r3(u), r3(v));
                let most = (z * 0.9).clamp(1.5, 25.0);
                let shape = match g.below(5) {
                    0 | 1 => format!("circle {u} {v} {}", g.size(1.0, most)),
                    2 => format!(
                        "rect {u} {v} {} {}",
                        r3(u + g.size(1.0, most)),
                        r3(v + g.size(1.0, most))
                    ),
                    3 => format!(
                        "polygon sides {} radius {} center {u} {v}",
                        3 + g.below(6),
                        g.size(1.0, most * 0.6)
                    ),
                    _ => format!(
                        "rounded-rect width {} height {} radius 1 center {u} {v}",
                        g.size(3.0, most + 3.0),
                        g.size(3.0, most + 3.0)
                    ),
                };
                let mode = g.of(&["auto", "auto", "add", "cut", "cut", "new"]);
                let mut d = g.size(1.0, 40.0);
                if g.below(2) == 0 {
                    d = -d;
                }
                vec![first, shape, format!("pull-region 0 {d} {mode}")]
            }
            5..=8 => {
                let Some((f, _)) = planes.get(g.below(planes.len().max(1))) else {
                    return vec!["undo".into()];
                };
                let mut d = g.size(0.5, least.max(1.0) * 0.8);
                if g.below(2) == 0 {
                    d = -d;
                }
                vec![format!("pull #{f} {d} auto body {n}")]
            }
            9..=13 => {
                let count = 1 + g.below(3);
                let mut e: Vec<String> = (0..count).map(|_| g.below(s.edge_count()).to_string()).collect();
                e.sort();
                e.dedup();
                let what = g.of(&["round", "round", "chamfer"]);
                vec![format!(
                    "{what} {} edges {} body {n}",
                    g.size(0.5, (least * 0.4).max(0.6)),
                    e.join(" ")
                )]
            }
            14 | 15 if !bodies[n - 1].features.is_empty() => {
                let i = g.below(bodies[n - 1].features.len());
                let size = if g.below(3) == 0 { 0.0 } else { g.size(0.5, 4.0) };
                vec![format!("edit-feature {i} {size} body {n}")]
            }
            14..=17 if bodies.len() > 1 => {
                let mut m = 1 + g.below(bodies.len());
                if m == n {
                    m = 1 + n % bodies.len();
                }
                vec![format!(
                    "combine {} {n} {m}",
                    g.of(&["merge", "cut", "cut", "intersect"])
                )]
            }
            18 => vec![format!(
                "shell {} {} from {n}",
                g.size(0.5, (least * 0.3).max(0.6)),
                g.of(&["", "open z+", "open x-", "open y+"])
            )
            .replace("  ", " ")],
            19 if !planes.is_empty() => {
                let (f, _) = planes[g.below(planes.len())];
                let at = p.min + (p.max - p.min) * DVec3::new(g.unit(), g.unit(), g.unit());
                let deep = if g.below(2) == 0 {
                    "through".to_string()
                } else {
                    format!("depth {}", 1 + g.below(15))
                };
                vec![format!(
                    "hole points {:.2} {:.2} {:.2} face #{f} {deep} diameter {} body {n}",
                    at.x,
                    at.y,
                    at.z,
                    g.size(1.0, 8.0)
                )]
            }
            20 => vec![format!(
                "linear-pattern {} {} {} from {n}",
                2 + g.below(3),
                g.size(5.0, 40.0),
                g.of(&["1 0 0", "0 1 0", "0 0 1", "1 1 0"])
            )],
            21 => vec![format!(
                "mirror {} at {} from {n}{}",
                g.of(&["x", "y", "z"]),
                g.size(-25.0, 25.0),
                g.of(&["", " keep"])
            )],
            22 => {
                if g.below(2) == 0 {
                    vec![format!("move {} body {n}", place(g))]
                } else {
                    let angle = [15.0, 30.0, 45.0, 90.0, 180.0, 37.3][g.below(6)];
                    vec![format!(
                        "rotate {} {angle} pivot {} body {n}",
                        g.of(&["x", "y", "z"]),
                        place(g)
                    )]
                }
            }
            23 => {
                let a = g.below(3);
                let (lo, hi) = (p.min[a], p.max[a]);
                vec![format!(
                    "split-body axis {} position {:.2} body {n}",
                    ["x", "y", "z"][a],
                    lo + (hi - lo) * (0.1 + 0.8 * g.unit())
                )]
            }
            24 => vec!["reopen".into()],
            _ if bodies.len() > 5 => vec![format!("delete body {n}")],
            _ => {
                let steps = 1 + g.below(3);
                let mut v = vec!["undo".to_string(); steps];
                v.extend(vec!["redo".to_string(); g.below(steps + 1)]);
                v
            }
        }
    }

    /// Where the middle of a face lies in the coordinates of a sketch on it (the sketch of a copy of the document).
    fn middle_on_plane(&self, body: usize, face: u32) -> (f64, f64) {
        let b = &self.r.doc.bodies()[body - 1];
        let mut sum = DVec3::ZERO;
        let mut n = 0.0;
        for e in b
            .solid
            .face_edges(rolidium_kernel::FaceId(face))
            .unwrap_or_default()
        {
            if let Ok(i) = b.solid.edge_info(e) {
                sum += i.start + i.end;
                n += 2.0;
            }
        }
        let mut r = Runner::new();
        r.quiet = true;
        r.doc = self.r.doc.clone();
        if n == 0.0 || r.run_line(&format!("sketch #{face} body {body}")).is_err() {
            return (0.0, 0.0);
        }
        match r.doc.sketches().last() {
            Some(s) => {
                let p = sum / n - s.plane.origin;
                (p.dot(s.plane.x_dir), p.dot(s.plane.normal.cross(s.plane.x_dir)))
            }
            None => (0.0, 0.0),
        }
    }
}

/// Runs lines one after the other: the lines so far, and the fault that the last one has.
fn replay(lines: &[String], talk: bool) -> Option<String> {
    let mut s = Session::new();
    for l in lines {
        if talk {
            println!("\n> {l}");
        }
        match s.step(l) {
            Ok(Said::Done) => {}
            Ok(Said::Refused(e)) => {
                if talk {
                    println!("  refused: {e}");
                }
            }
            Err(e) => return Some(e),
        }
    }
    None
}

fn steps() -> usize {
    std::env::var("ROLIDIUM_RANDOM_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(14)
}

/// One sequence in this process; every line is printed before it runs, so that a crash or an endless line is known.
#[test]
#[ignore = "a process of the tests below"]
fn child() {
    // the kernel in a process of its own, as in the program: what never returns is stopped there
    rolidium_kernel::remote::enable(
        env!("CARGO_BIN_EXE_rolidium-cli").into(),
        &rolidium_cli::entry::version(),
    );
    rolidium_kernel::remote::wait_ready();
    if let Ok(f) = std::env::var("ROLIDIUM_RANDOM_FILE") {
        let lines = lines_of(&f);
        match replay(&lines, true) {
            Some(e) => println!("\nFAULT {e}"),
            None => println!("\nEND"),
        }
        return;
    }
    let seed: u64 = std::env::var("ROLIDIUM_RANDOM_SEED").unwrap().parse().unwrap();
    let mut g = Rng(seed.wrapping_mul(0x5851_F42D_4C95_7F2D));
    let mut s = Session::new();
    for _ in 0..steps() {
        for l in s.think(&mut g) {
            // (the harness leaves the name of the test on the line)
            println!("\n> {l}");
            match s.step(&l) {
                Ok(Said::Done) => {}
                Ok(Said::Refused(e)) => {
                    println!("  refused: {e}");
                    break;
                }
                Err(e) => {
                    println!("FAULT {e}");
                    return;
                }
            }
        }
    }
    println!("END");
}

fn lines_of(file: &str) -> Vec<String> {
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .map(|l| l.strip_prefix("> ").unwrap_or(l).trim().to_string())
        .filter(|l| {
            !l.is_empty() && !l.starts_with('#') && !l.starts_with("refused") && !l.starts_with("FAULT")
        })
        .collect()
}

struct Outcome {
    lines: Vec<String>,
    refused: Vec<String>,
    fault: Option<String>,
}

/// One sequence (a seed or a file) in a process of its own, with a limit.
fn apart(key: &str, value: &str, limit: Duration) -> Outcome {
    let out = std::env::temp_dir().join(format!("random-out-{}-{}", std::process::id(), seed_of(value)));
    let f = std::fs::File::create(&out).unwrap();
    let mut c = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "child",
            "--ignored",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(key, value)
        .stdin(Stdio::null())
        .stdout(Stdio::from(f.try_clone().unwrap()))
        .stderr(Stdio::from(f))
        .spawn()
        .unwrap();
    let t = Instant::now();
    let end = loop {
        if let Some(s) = c.try_wait().unwrap() {
            break Some(s);
        }
        if t.elapsed() > limit {
            let _ = c.kill();
            let _ = c.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap_or_default()).into_owned();
    let _ = std::fs::remove_file(&out);
    let of = |mark: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.strip_prefix(mark))
            .map(String::from)
            .collect()
    };
    let fault = of("FAULT ").pop().or_else(|| match end {
        None => Some(format!("STUCK: not finished in {} s", limit.as_secs())),
        Some(_) if text.lines().any(|l| l == "END") => None,
        Some(s) => Some(format!(
            "CRASH: {s}: {}",
            text.lines().find(|l| l.contains("panicked")).unwrap_or("")
        )),
    });
    Outcome {
        lines: of("> "),
        refused: of("  refused: "),
        fault,
    }
}

fn many(seeds: std::ops::Range<u64>, jobs: usize, limit: Duration, out: Option<&str>) -> Vec<(u64, Outcome)> {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if seed >= seeds.end {
                    break;
                }
                let o = apart("ROLIDIUM_RANDOM_SEED", &seed.to_string(), limit);
                if let (Some(folder), Some(e)) = (out, &o.fault) {
                    let text = format!("{}\nFAULT {e}\n", o.lines.join("\n"));
                    let _ = std::fs::write(format!("{folder}/{seed}.txt"), text);
                }
                found.lock().unwrap().push((seed, o));
            });
        }
    });
    let mut v = found.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    v
}

/// The shortest cases of the faults the random sequences found; the first word of a comment says what was wrong.
const FOUND: [&str; 16] = [
    // a pull of the end of a rounded disc with a hole left the plug of the hole
    "cylinder 12.5 14.161 at -19.5 -13 -14.5 axis x\n\
     round 3.5 edges 0 2 body 1\n\
     hole points -9.20 -17.04 -10.78 face #3 through diameter 1.5 body 1\n\
     pull #4 11.328800000000001 auto body 1",
    // the same with a hole through the round
    "cylinder 8 40 at -24 -24 12 axis x\n\
     hole points -13.71 -29.61 8.18 face #1 through diameter 2.298 body 1\n\
     round 2.5 edges 0 body 1\n\
     pull #2 6 auto body 1",
    // the same on a body made by a pull
    "box 9.5 49 21\n\
     linear-pattern 2 36.5 0 1 0 from 1\n\
     cylinder 18.168 15.53 at -0.5 24 -13 axis z\n\
     combine cut 3 1\n\
     sketch #2 body 2\n\
     circle -2.5 -13.5 11\n\
     pull-region 0 33 add\n\
     round 3 edges 1 body 3\n\
     hole points -7.13 -14.00 30.91 face #3 through diameter 3.5 body 3\n\
     pull #1 -2 auto body 3",
    // a hole at the corner of a body left the chip with the name of the body
    "box 16.5 20.5 25\n\
     box 31.5 19 8\n\
     move 10 -22.5 12 body 2\n\
     hole points 20.92 -20.74 14.39 face #0 through diameter 5 body 2",
    // a hole that divides a thin plate
    "box 46.5 12 23.432\n\
     move -20.5 -19.5 -5 body 1\n\
     undo\n\
     split-body axis y position 11.47 body 1\n\
     hole points 26.64 11.57 17.14 face #0 through diameter 2 body 1",
    // a second shell of a hollow body had a negative volume
    "cylinder 16.5 18 at -12 -19.5 -15 axis z\n\
     split-body axis z position -4.66 body 1\n\
     shell 2.5 open z+ from 2\n\
     shell 2 open z+ from 2",
    // a second shell added faces and nothing else
    "cone 6.5 2.633 23 at 16 -9 13 axis y\n\
     cylinder 3 33.198 at 18.5 20.5 -1 axis y\n\
     box 26 25.5 8\n\
     shell 2 open x- from 3\n\
     shell 2 from 3",
    // a second shell counted its cavity twice
    "cone 19.5 1 29 at 7.5 -4.5 -14.945 axis x\n\
     box 49.5 20.5 6.228\n\
     shell 1.5 open y+ from 2\n\
     shell 1.5 open x- from 2",
    // a shell of a disc with rounds smaller than the wall
    "box 53.238 16 25.5\n\
     cylinder 15 14 at 15 -4 -7.5 axis y\n\
     round 2.198 edges 0 2 body 2\n\
     shell 2.5 from 2",
    // the same with a thin wall
    "cone 9 3 17.5 at 15.5 -23 14.5 axis y\n\
     sketch #1 body 1\n\
     circle -4.5 18 1.5\n\
     pull-region 0 3.811 new\n\
     round 0.5 edges 1 body 2\n\
     shell 0.592 open y+ from 2",
    // a shell of a disc with a wide chamfer
    "cylinder 8.5 41.5 at 20 -10.5 -10 axis z\n\
     chamfer 6 edges 2 body 1\n\
     pull #3 -1 auto body 1\n\
     mirror z at 3.5 from 1 keep\n\
     shell 2 from 2",
    // a shell of a rounded cone
    "box 20 25 22\n\
     cone 17.5 3 16.5 at -28.945 -26 14 axis x\n\
     round 6 edges 1 2 body 2\n\
     shell 3.5 from 2",
    // a shell after a cut
    "cone 11.5 3.5 36 at 23 -13.5 -14.789 axis y\n\
     shell 4.5 from 1\n\
     cone 15.5 1 22.5 at 22 17 -4.189 axis x\n\
     combine cut 1 2\n\
     shell 2.5 open y+ from 1",
    // the last bit of a number in a sketch changed in the file
    "cylinder 10.5 47.5 at -4 -21 7 axis x\n\
     sketch #1 body 1\n\
     polygon sides 5 radius 1 center -2 -21\n\
     reopen",
    // the same with rounded corners
    "sketch xz 14\n\
     rounded-rect width 9.261 height 10.5 radius 1 center -10.87 -19\n\
     reopen",
    // a round that could not be kept was not mentioned
    "cone 16 2.5 28 at 3 30 10.5 axis x\n\
     round 8.5 edges 1 2 body 1\n\
     cylinder 18 44.121 at 14.5 17 -11 axis z\n\
     combine intersect 2 1\n\
     pull #1 -4.311 auto body 1",
];

#[test]
fn the_faults_that_were_found_do_not_come_back() {
    let bad: Vec<String> = FOUND
        .iter()
        .filter_map(|c| {
            let lines: Vec<String> = c.lines().map(|l| l.trim().to_string()).collect();
            replay(&lines, false).map(|e| format!("{c}\n{e}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

#[test]
fn a_few_random_sequences_hold() {
    let all = many(1..25, 4, Duration::from_secs(240), None);
    let bad: Vec<String> = all
        .iter()
        .filter_map(|(seed, o)| {
            o.fault
                .as_ref()
                .map(|e| format!("seed {seed}: {e}\n{}", o.lines.join("\n")))
        })
        .collect();
    let lines: usize = all.iter().map(|x| x.1.lines.len()).sum();
    let refused: usize = all.iter().map(|x| x.1.refused.len()).sum();
    println!("{} sequences, {lines} lines, {refused} refused", all.len());
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
    assert!(
        lines > 300 && refused * 2 < lines,
        "{lines} lines, {refused} refused"
    );
}

#[test]
#[ignore = "thousands of sequences"]
fn thousands() {
    let range = std::env::var("ROLIDIUM_RANDOM").unwrap_or_else(|_| "1000..2000".into());
    let (a, b) = range.split_once("..").expect("from..to");
    let out = std::env::var("ROLIDIUM_RANDOM_OUT").expect("the folder for the faults");
    std::fs::create_dir_all(&out).unwrap();
    let jobs = std::env::var("ROLIDIUM_RANDOM_JOBS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let all = many(
        a.parse().unwrap()..b.parse().unwrap(),
        jobs,
        Duration::from_secs(900),
        Some(&out),
    );
    let mut kinds: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut messages: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines = 0;
    for (seed, o) in &all {
        lines += o.lines.len();
        for m in &o.refused {
            // (the names of the bodies and the numbers do not matter)
            let m: String = m
                .split('\'')
                .step_by(2)
                .collect::<Vec<_>>()
                .join("'")
                .chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c })
                .collect();
            *messages.entry(m).or_default() += 1;
        }
        if let Some(e) = &o.fault {
            let last = o.lines.last().map_or("", |l| l.split(' ').next().unwrap_or(""));
            let kind = format!("{} {last}", e.split(':').next().unwrap_or(""));
            kinds.entry(kind).or_default().push(*seed);
        }
    }
    println!("SEQUENCES {}, lines {lines}", all.len());
    for (k, v) in &kinds {
        println!("FAULTS {k}: {} {:?}", v.len(), &v[..v.len().min(12)]);
    }
    let mut m: Vec<_> = messages.into_iter().collect();
    m.sort_by_key(|x| std::cmp::Reverse(x.1));
    for (t, n) in m {
        println!("REFUSED {n}x {t}");
    }
}

/// Leaves out every line that the fault does not need.
#[test]
#[ignore = "a tool: ROLIDIUM_RANDOM_FILE"]
fn shorten() {
    let file = std::env::var("ROLIDIUM_RANDOM_FILE").unwrap();
    let limit = Duration::from_secs(150);
    let run = |l: &[String]| -> Option<String> {
        let f = format!("{file}.try");
        std::fs::write(&f, l.join("\n")).unwrap();
        let o = apart("ROLIDIUM_RANDOM_FILE", &f, limit);
        let _ = std::fs::remove_file(&f);
        // (the fault may come at an earlier line than before)
        o.fault
    };
    let mut lines = lines_of(&file);
    let Some(first) = run(&lines) else {
        println!("NO FAULT {file}");
        return;
    };
    let class = |e: &str| e.split(':').next().unwrap_or("").to_string();
    let mut said = first;
    loop {
        let n = lines.len();
        let mut i = lines.len();
        while i > 0 {
            i -= 1;
            let mut less = lines.clone();
            less.remove(i);
            if let Some(e) = run(&less).filter(|e| class(e) == class(&said)) {
                lines = less;
                said = e;
            }
        }
        if lines.len() == n {
            break;
        }
    }
    std::fs::write(
        format!("{file}.short"),
        format!("{}\nFAULT {said}\n", lines.join("\n")),
    )
    .unwrap();
    println!(
        "SHORT {file}: {} lines\n{}\nFAULT {said}",
        lines.len(),
        lines.join("\n")
    );
}

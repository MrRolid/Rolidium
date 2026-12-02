// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The commands for patterns, mirrors, links and groups (the same words are the tools of the MCP server, see `spec.rs`).
//!
//! ```text
//! linear-pattern <count> <spacing> <dx> <dy> <dz> [total] [from <n>...] [second <count> <spacing> <dx> <dy> <dz> [total]] [add <n> | cut <n>] [name "Text"]
//! circular-pattern <count> <angle | full> <ax> <ay> <az> [through <x> <y> <z>] [from <n>...] [add <n> | cut <n>] [name "Text"]
//! mirror <x | y | z | normal <nx> <ny> <nz>> [at <offset> | through <x> <y> <z>] [from <n>...] [live | keep | merge] [name "Text"]
//! links | edit-link <n> [count <k>] [spacing <s>] [angle <a> | full] [total] | unlink <n> | delete-link <n>
//! group <body n>... [name "Text"] | groups | move-to-group <group n | none> <body n>... | ungroup <n>
//! sketch-pattern linear <count> <spacing> <dx> <dy> [second <count> <spacing> <dx> <dy>] | sketch-pattern circular <count> <angle | full> <cx> <cy>
//! sketch-mirror <ax> <ay> <bx> <by> [keep]
//! ```
//! Bodies, links and groups are numbered from 1 in the order of `info` / `links` / `groups`.

use super::*;
use rolidium_doc::{
    Axis, CircularParams, Direction2, FaceAnchor, LinearParams, LinkKind, MirrorParams, PatternMode,
    ShellParams, ShellSide, SketchPattern, TextAlign, TextParams,
};

fn number(s: &str) -> Result<f64, String> {
    s.replace(',', ".")
        .parse::<f64>()
        .map_err(|_| format!("'{s}' is not a number"))
}

/// The numbers after position `i` up to the next word that is not a number.
fn numbers_from<'a>(w: &[&'a str], i: usize) -> Vec<&'a str> {
    w.iter()
        .skip(i)
        .take_while(|t| t.replace(',', ".").parse::<f64>().is_ok())
        .copied()
        .collect()
}

struct Cursor<'a, 'b> {
    w: &'b [&'a str],
    i: usize,
}

impl<'a, 'b> Cursor<'a, 'b> {
    fn num(&mut self, what: &str) -> Result<f64, String> {
        let t = self
            .w
            .get(self.i)
            .ok_or_else(|| format!("{} is missing: {what}", self.w[0]))?;
        self.i += 1;
        number(t)
    }
    fn vec3(&mut self, what: &str) -> Result<DVec3, String> {
        Ok(DVec3::new(self.num(what)?, self.num(what)?, self.num(what)?))
    }
    fn peek(&self) -> Option<&'a str> {
        self.w.get(self.i).copied()
    }
    fn eat(&mut self, word: &str) -> bool {
        if self.peek() == Some(word) {
            self.i += 1;
            true
        } else {
            false
        }
    }
}

impl Runner {
    fn body_number(&self, n: f64) -> Result<BodyId, String> {
        self.body_by_number(n as usize)
    }

    fn link_number(&self, n: f64) -> Result<rolidium_doc::LinkId, String> {
        self.link_by_number(n as usize)
    }

    fn group_number(&self, n: f64) -> Result<rolidium_doc::GroupId, String> {
        self.doc
            .state()
            .groups
            .get((n as usize).wrapping_sub(1))
            .map(|g| g.id)
            .ok_or_else(|| {
                format!(
                    "there is no group {n}; the document has {} group(s)",
                    self.doc.state().groups.len()
                )
            })
    }

    /// The sources named after `from` (all the numbers that follow), else the first body (or `body N`).
    fn sources_of(&self, w: &[&str]) -> Result<Vec<BodyId>, String> {
        match w.iter().position(|t| *t == "from") {
            Some(i) => {
                let ns = numbers_from(w, i + 1);
                if ns.is_empty() {
                    return Err("'from' needs the numbers of the bodies".into());
                }
                ns.iter().map(|n| self.body_number(number(n)?)).collect()
            }
            None => Ok(vec![self.first_body()?]),
        }
    }

    /// Where the pieces go: `add N` or `cut N M ...` (one link for each target body), else new bodies.
    fn modes_of(&self, w: &[&str]) -> Result<Vec<PatternMode>, String> {
        for (word, add) in [("add", true), ("cut", false)] {
            if let Some(i) = w.iter().position(|t| *t == word) {
                let ns = numbers_from(w, i + 1);
                if ns.is_empty() {
                    return Err(format!("'{word}' needs the number of a body"));
                }
                let mut out = Vec::new();
                for n in ns {
                    let id = self.body_number(number(n)?)?;
                    if !out.iter().any(|m: &PatternMode| m.target() == Some(id)) {
                        out.push(if add {
                            PatternMode::Add(id)
                        } else {
                            PatternMode::Cut(id)
                        });
                    }
                }
                return Ok(out);
            }
        }
        Ok(vec![PatternMode::New])
    }

    /// Makes the link of a pattern, one for each target body; with `free` the links are taken away again and the tool bodies deleted, so that only the result stays.
    fn add_pattern(
        &mut self,
        kind: LinkKind,
        sources: Vec<BodyId>,
        w: &[&str],
        what: &str,
    ) -> Result<(), String> {
        let err = |e: rolidium_doc::DocError| e.to_string();
        let modes = self.modes_of(w)?;
        let free = w.contains(&"free");
        if free && modes == [PatternMode::New] {
            return Err("'free' goes with add or cut: it takes the pieces into a body without a link".into());
        }
        let name = Self::name_of(w);
        let before_links = self.doc.state().links.len();
        for m in &modes {
            self.doc
                .apply(Command::AddLink {
                    kind: kind.with_mode(*m),
                    sources: sources.clone(),
                    name: name.clone(),
                })
                .map_err(err)?;
            if free {
                if let Some(id) = self.doc.state().links.last().map(|l| l.id) {
                    self.doc.apply(Command::Unlink { link: id }).map_err(err)?;
                }
            }
        }
        if free {
            for id in &sources {
                if self.doc.body(*id).is_some() {
                    self.doc.apply(Command::DeleteBody { body: *id }).map_err(err)?;
                }
            }
            self.say(format!(
                "{what}: pieces of {} body(ies) {} {} body(ies); no link kept, the tool body is deleted",
                sources.len(),
                if matches!(modes[0], PatternMode::Cut(_)) {
                    "cut out of"
                } else {
                    "added to"
                },
                modes.len()
            ));
        } else if modes.len() > 1 {
            self.sync_numbers();
            let n = self.doc.state().links.len() - before_links;
            self.say(format!(
                "{what}: {n} links made, one for each of the {} target bodies",
                modes.len()
            ));
        } else {
            self.report_link(what);
        }
        Ok(())
    }

    fn name_of(w: &[&str]) -> String {
        w.iter()
            .position(|t| *t == "name")
            .and_then(|i| w.get(i + 1))
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    fn report_link(&mut self, what: &str) {
        self.sync_numbers();
        let st = self.doc.state().clone();
        if let Some(l) = st.links.last() {
            let link_no = self.link_label(l.id);
            let bodies = l.results.len();
            self.say(format!(
                "{what}: link {} '{}' ({} body(ies) made, {} in the document){}",
                link_no,
                l.name,
                bodies,
                st.bodies.len(),
                if l.warnings.is_empty() {
                    String::new()
                } else {
                    format!("; {}", l.warnings.join("; "))
                }
            ));
        }
    }

    /// Runs the commands of this module. `Ok(false)`: the word is not one of them.
    /// `plane-of S N`, `axis-of S N` and `direction-of S N` (the line or the auxiliary axis N of the sketch S) become the numbers a command takes.
    pub(crate) fn expand_sketch_lines(&self, w: &[&str]) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        let mut i = 0;
        let f = |v: f64| format!("{v}");
        while i < w.len() {
            let what = w[i];
            if !matches!(what, "plane-of" | "axis-of" | "direction-of") {
                out.push(w[i].to_string());
                i += 1;
                continue;
            }
            let (s, n) = (
                number(
                    w.get(i + 1)
                        .ok_or(format!("{what} needs the sketch and the shape"))?,
                )?,
                number(
                    w.get(i + 2)
                        .ok_or(format!("{what} needs the sketch and the shape"))?,
                )?,
            );
            let sk = self
                .doc
                .sketches()
                .get((s as usize).wrapping_sub(1))
                .ok_or_else(|| format!("there is no sketch {s}"))?;
            let e = sk
                .sketch
                .entities()
                .get((n as usize).wrapping_sub(1))
                .map(|(_, e)| *e)
                .ok_or_else(|| format!("sketch {s} has no shape {n}"))?;
            let bad = || format!("shape {n} of sketch {s} is not a line or an auxiliary axis");
            match what {
                "plane-of" => {
                    let p = rolidium_doc::sketch_mirror_plane(&sk.plane, &e).ok_or_else(bad)?;
                    out.extend(["normal".into(), f(p.dir.x), f(p.dir.y), f(p.dir.z)]);
                    out.extend(["through".into(), f(p.origin.x), f(p.origin.y), f(p.origin.z)]);
                }
                "axis-of" => {
                    let a = rolidium_doc::sketch_line_in_space(&sk.plane, &e).ok_or_else(bad)?;
                    out.extend([f(a.dir.x), f(a.dir.y), f(a.dir.z)]);
                    out.extend(["through".into(), f(a.origin.x), f(a.origin.y), f(a.origin.z)]);
                }
                _ => {
                    let a = rolidium_doc::sketch_line_in_space(&sk.plane, &e).ok_or_else(bad)?;
                    out.extend([f(a.dir.x), f(a.dir.y), f(a.dir.z)]);
                }
            }
            i += 3;
        }
        Ok(out)
    }

    pub(crate) fn run_links_command(&mut self, w: &[&str]) -> Result<bool, String> {
        let err = |e: rolidium_doc::DocError| e.to_string();
        let expanded = if w
            .iter()
            .any(|t| matches!(*t, "plane-of" | "axis-of" | "direction-of"))
        {
            Some(self.expand_sketch_lines(w)?)
        } else {
            None
        };
        let refs: Vec<&str> = expanded.iter().flatten().map(String::as_str).collect();
        let w: &[&str] = if expanded.is_some() { &refs } else { w };
        match w[0] {
            "linear-pattern" => {
                let mut c = Cursor { w, i: 1 };
                let count = c.num("the number of pieces")? as u32;
                let spacing = c.num("the spacing")?;
                let dir = c.vec3("the direction")?;
                let by_total = c.eat("total");
                let second = match w.iter().position(|t| *t == "second") {
                    Some(i) => {
                        let mut c2 = Cursor { w, i: i + 1 };
                        let (n, s) = (c2.num("the second count")? as u32, c2.num("the second spacing")?);
                        let d = c2.vec3("the second direction")?;
                        Some(Direction2 {
                            axis: Axis {
                                origin: DVec3::ZERO,
                                dir: d,
                            },
                            count: n,
                            spacing: s,
                            by_total: c2.eat("total"),
                        })
                    }
                    None => None,
                };
                let sources = self.sources_of(w)?;
                // `to x y z`: the second piece lies at this point; the direction and the spacing are read from it
                let (dir, spacing, by_total) = match w.iter().position(|t| *t == "to") {
                    Some(i) => {
                        let to = Cursor { w, i: i + 1 }.vec3("the point of the second piece")?;
                        let b = self.doc.body(sources[0]).ok_or("the source body is missing")?;
                        let (lo, hi) = b.solid.bounding_box().map_err(|e| e.to_string())?;
                        let p = rolidium_doc::linear_through((lo + hi) * 0.5, to, count).map_err(err)?;
                        (p.axis.dir, p.spacing, false)
                    }
                    None => (dir, spacing, by_total),
                };
                let kind = LinkKind::Linear(
                    LinearParams {
                        axis: Axis {
                            origin: DVec3::ZERO,
                            dir,
                        },
                        count,
                        spacing,
                        by_total,
                        second,
                    },
                    PatternMode::New,
                );
                self.add_pattern(kind, sources, w, "linear-pattern")?;
            }
            "circular-pattern" => {
                let mut c = Cursor { w, i: 1 };
                let count = c.num("the number of pieces")? as u32;
                let (angle_deg, full) = if c.eat("full") {
                    (0.0, true)
                } else {
                    (c.num("the angle")?, false)
                };
                let dir = c.vec3("the axis")?;
                let origin = match w.iter().position(|t| *t == "through") {
                    Some(i) => Cursor { w, i: i + 1 }.vec3("the point of the axis")?,
                    None => DVec3::ZERO,
                };
                let kind = LinkKind::Circular(
                    CircularParams {
                        axis: Axis { origin, dir },
                        count,
                        angle_deg,
                        full,
                        keep_orientation: w.contains(&"keep"),
                    },
                    PatternMode::New,
                );
                let sources = self.sources_of(w)?;
                self.add_pattern(kind, sources, w, "circular-pattern")?;
            }
            "repeat-feature" => {
                // repeat-feature <face> linear|circular|mirror|corners|grid ...: a hole or a pin of the body, repeated in the same body
                let sel = w.get(1).ok_or(
                    "repeat-feature needs the face of the hole or the pin (#N) and how to repeat it",
                )?;
                let how = *w
                    .get(2)
                    .ok_or("repeat-feature needs: linear, circular, mirror, corners or grid")?;
                let id = self.first_body()?;
                let solid = self.doc.body(id).ok_or("the body is missing")?.solid.clone();
                let face = crate::select_face(&solid, sel)?;
                let rest: Vec<&str> = w[3..].to_vec();
                let mut c = Cursor { w: &rest, i: 0 };
                let mut rect = None;
                let kind = match how {
                    "linear" => {
                        let (count, spacing) = (c.num("the number of pieces")? as u32, c.num("the spacing")?);
                        let dir = c.vec3("the direction")?;
                        let by_total = c.eat("total");
                        let second = if c.eat("second") {
                            let (n, sp) = (c.num("the second count")? as u32, c.num("the second spacing")?);
                            let d = c.vec3("the second direction")?;
                            Some(Direction2 {
                                axis: Axis {
                                    origin: DVec3::ZERO,
                                    dir: d,
                                },
                                count: n,
                                spacing: sp,
                                by_total: c.eat("total"),
                            })
                        } else {
                            None
                        };
                        let (dir, spacing, by_total) = if c.eat("to") {
                            let to = c.vec3("the point of the second piece")?;
                            let at = solid
                                .cylinder_info(face)
                                .map_err(|e| e.to_string())?
                                .ok_or("click the cylindrical face of a hole or a pin")?
                                .base;
                            let p = rolidium_doc::linear_through(at, to, count).map_err(err)?;
                            (p.axis.dir, p.spacing, false)
                        } else {
                            (dir, spacing, by_total)
                        };
                        LinkKind::Linear(
                            LinearParams {
                                axis: Axis {
                                    origin: DVec3::ZERO,
                                    dir,
                                },
                                count,
                                spacing,
                                by_total,
                                second,
                            },
                            PatternMode::New,
                        )
                    }
                    "circular" => {
                        let count = c.num("the number of pieces")? as u32;
                        let (angle_deg, full) = if c.eat("full") {
                            (0.0, true)
                        } else {
                            (c.num("the angle")?, false)
                        };
                        let dir = c.vec3("the axis")?;
                        let origin = if c.eat("through") {
                            c.vec3("the point of the axis")?
                        } else {
                            DVec3::ZERO
                        };
                        LinkKind::Circular(
                            CircularParams {
                                axis: Axis { origin, dir },
                                count,
                                angle_deg,
                                full,
                                keep_orientation: rest.contains(&"keep"),
                            },
                            PatternMode::New,
                        )
                    }
                    "mirror" => {
                        let normal = match c.peek() {
                            Some("x") => DVec3::X,
                            Some("y") => DVec3::Y,
                            Some("z") => DVec3::Z,
                            Some("normal") => {
                                c.i += 1;
                                c.vec3("the normal")?
                            }
                            _ => {
                                return Err("mirror needs the plane: x, y, z or normal <nx> <ny> <nz>".into())
                            }
                        };
                        if matches!(c.peek(), Some("x" | "y" | "z")) {
                            c.i += 1;
                        }
                        let origin = if c.eat("at") {
                            normal.normalize() * c.num("the offset")?
                        } else if c.eat("through") {
                            c.vec3("the point of the plane")?
                        } else {
                            DVec3::ZERO
                        };
                        LinkKind::Mirror(MirrorParams {
                            origin,
                            normal,
                            into: PatternMode::New,
                        })
                    }
                    "corners" | "grid" => {
                        let fill = if how == "corners" {
                            rolidium_doc::RectFill::Corners
                        } else {
                            rolidium_doc::RectFill::Grid {
                                columns: c.num("the number of columns")? as u32,
                                rows: c.num("the number of rows")? as u32,
                                margin: c.num("the margin from the edges")?,
                            }
                        };
                        let plate = crate::select_face(
                            &solid,
                            c.peek()
                                .ok_or("name the flat rectangular face of the body (top, #N)")?,
                        )?;
                        rect = Some((rolidium_doc::RectTarget::Face(plate), fill));
                        LinkKind::Linear(
                            LinearParams {
                                axis: Axis {
                                    origin: DVec3::ZERO,
                                    dir: DVec3::X,
                                },
                                count: 1,
                                spacing: 0.0,
                                by_total: false,
                                second: None,
                            },
                            PatternMode::New,
                        )
                    }
                    other => {
                        return Err(format!(
                            "repeat-feature: unknown way '{other}' (linear, circular, mirror, corners, grid)"
                        ))
                    }
                };
                self.doc
                    .apply(Command::AddFeatureLink {
                        body: id,
                        face,
                        kind,
                        name: Self::name_of(w),
                        rect,
                    })
                    .map_err(err)?;
                self.report_link("repeat-feature");
            }
            "move-feature" => {
                let sel = w
                    .get(1)
                    .ok_or("move-feature needs the face of the hole or the pin (#N) and the shift")?;
                let id = self.first_body()?;
                let solid = self.doc.body(id).ok_or("the body is missing")?.solid.clone();
                let face = crate::select_face(&solid, sel)?;
                let mut c = Cursor { w, i: 2 };
                let delta = if c.eat("edges") {
                    let (d1, d2) = (c.num("the first distance")?, c.num("the second distance")?);
                    let rim = solid
                        .feature_rim(face)
                        .map_err(|e| e.to_string())?
                        .ok_or("the hole does not open in a flat face")?;
                    let at = rim.centre;
                    let plane = rolidium_doc::rolidium_sketch::PlaneDef::from_face(rim.origin, rim.normal);
                    let edges: Vec<_> = rim
                        .edges
                        .iter()
                        .map(|(a, b)| (plane.to_2d(*a), plane.to_2d(*b)))
                        .collect();
                    let dims =
                        rolidium_doc::rolidium_sketch::edgedims::nearest_edges(plane.to_2d(at), &edges)
                            .ok_or("the hole has no straight edge near it")?;
                    let p = dims.place(Some(d1), Some(d2));
                    plane.to_3d(p) - at
                } else {
                    c.vec3("the shift")?
                };
                self.doc
                    .apply(Command::MoveFeature {
                        body: id,
                        face,
                        delta,
                    })
                    .map_err(err)?;
                self.say(format!(
                    "moved the hole or the pin by ({:.3}, {:.3}, {:.3})",
                    delta.x, delta.y, delta.z
                ));
            }
            "mirror" => {
                let mut c = Cursor { w, i: 1 };
                let normal = match c.peek() {
                    Some("x") => DVec3::X,
                    Some("y") => DVec3::Y,
                    Some("z") => DVec3::Z,
                    Some("normal") => {
                        c.i += 1;
                        c.vec3("the normal")?
                    }
                    _ => return Err("mirror needs the plane: x, y, z or normal <nx> <ny> <nz>".into()),
                };
                let origin = if let Some(i) = w.iter().position(|t| *t == "through") {
                    Cursor { w, i: i + 1 }.vec3("the point of the plane")?
                } else if let Some(i) = w.iter().position(|t| *t == "at") {
                    normal.normalize() * number(w.get(i + 1).ok_or("'at' needs an offset")?)?
                } else {
                    DVec3::ZERO
                };
                let sources = self.sources_of(w)?;
                let (live, keep, merge) = (w.contains(&"live"), w.contains(&"keep"), w.contains(&"merge"));
                if live {
                    let kind = LinkKind::Mirror(MirrorParams {
                        origin,
                        normal,
                        into: PatternMode::New,
                    });
                    let before: Vec<BodyId> = self.doc.bodies().iter().map(|b| b.id).collect();
                    self.doc
                        .apply(Command::AddLink {
                            kind,
                            sources,
                            name: Self::name_of(w),
                        })
                        .map_err(err)?;
                    // `name` is the name of the link and of the mirror image
                    let given = Self::name_of(w);
                    if !given.is_empty() {
                        let made: Vec<BodyId> = self
                            .doc
                            .bodies()
                            .iter()
                            .map(|b| b.id)
                            .filter(|id| !before.contains(id))
                            .collect();
                        for (k, id) in made.iter().enumerate() {
                            let name = if made.len() > 1 {
                                format!("{given} {}", k + 1)
                            } else {
                                given.clone()
                            };
                            self.doc
                                .apply(Command::Rename {
                                    target: rolidium_doc::ItemId::Body(*id),
                                    name,
                                })
                                .map_err(err)?;
                        }
                    }
                    self.report_link("mirror");
                } else {
                    let before: Vec<BodyId> = self.doc.bodies().iter().map(|b| b.id).collect();
                    self.doc
                        .apply(Command::Mirror {
                            bodies: sources,
                            origin,
                            normal,
                            keep: keep || merge,
                            merge,
                        })
                        .map_err(err)?;
                    // `name`: the mirror images are new bodies and get the name that was asked for (the rest of the line is not a link name here)
                    let given = Self::name_of(w);
                    let made: Vec<BodyId> = self
                        .doc
                        .bodies()
                        .iter()
                        .map(|b| b.id)
                        .filter(|id| !before.contains(id))
                        .collect();
                    if !given.is_empty() {
                        for (k, id) in made.iter().enumerate() {
                            let name = if made.len() > 1 {
                                format!("{given} {}", k + 1)
                            } else {
                                given.clone()
                            };
                            self.doc
                                .apply(Command::Rename {
                                    target: rolidium_doc::ItemId::Body(*id),
                                    name,
                                })
                                .map_err(err)?;
                        }
                    }
                    self.sync_numbers();
                    let rows: Vec<String> = made
                        .iter()
                        .filter_map(|id| {
                            self.doc
                                .body(*id)
                                .map(|b| format!("body {} '{}'", self.body_label(*id), b.name))
                        })
                        .collect();
                    self.say(format!(
                        "mirror: {} body(ies){}",
                        self.doc.bodies().len(),
                        if rows.is_empty() {
                            String::new()
                        } else {
                            format!("; new: {}", rows.join(", "))
                        }
                    ));
                }
            }
            "shell" => {
                let mut c = Cursor { w, i: 1 };
                let thickness = c.num("the wall thickness")?;
                let body = self.sources_of(w)?[0];
                let solid = self.doc.body(body).ok_or("there is no such body")?.solid.clone();
                let mut p = ShellParams::new(body, thickness);
                if let Some(i) = w.iter().position(|t| *t == "open") {
                    for t in w.iter().skip(i + 1) {
                        let n = match *t {
                            "x+" => DVec3::X,
                            "x-" => -DVec3::X,
                            "y+" => DVec3::Y,
                            "y-" => -DVec3::Y,
                            "z+" => DVec3::Z,
                            "z-" => -DVec3::Z,
                            _ => break,
                        };
                        let f = solid
                            .faces()
                            .filter(|f| {
                                solid.face_info(*f).is_ok_and(|i| {
                                    i.kind == rolidium_kernel::FaceKind::Plane && i.normal.dot(n) > 0.999
                                })
                            })
                            .max_by(|a, b| {
                                let ar = |f: &rolidium_kernel::FaceId| {
                                    solid.face_info(*f).map(|i| i.area).unwrap_or(0.0)
                                };
                                ar(a).total_cmp(&ar(b))
                            })
                            .ok_or_else(|| format!("the body has no flat face facing {t}"))?;
                        p.open.push(FaceAnchor::of(&solid, f).map_err(err)?);
                    }
                }
                if w.contains(&"outwards") {
                    p.side = ShellSide::Outwards;
                } else if w.contains(&"both") {
                    p.side = ShellSide::Centre;
                }
                p.round_corners = w.contains(&"round");
                self.doc
                    .apply(Command::AddLink {
                        kind: LinkKind::Shell(p),
                        sources: Vec::new(),
                        name: Self::name_of(w),
                    })
                    .map_err(err)?;
                self.report_link("shell");
            }
            "text" => {
                let text = w.get(1).ok_or("text needs the words in quotes")?.to_string();
                let body = self.sources_of(w)?[0];
                let find = |word: &str| w.iter().position(|t| *t == word);
                let num_after = |word: &str, default: f64| -> Result<f64, String> {
                    match find(word) {
                        Some(i) => number(w.get(i + 1).ok_or_else(|| format!("'{word}' needs a number"))?),
                        None => Ok(default),
                    }
                };
                let origin = match find("at") {
                    Some(i) => Cursor { w, i: i + 1 }.vec3("the place of the text")?,
                    None => return Err("text needs 'at x y z' (where the text starts)".into()),
                };
                let normal = match find("normal") {
                    Some(i) => Cursor { w, i: i + 1 }.vec3("the normal of the face")?,
                    None => DVec3::Z,
                };
                let n = normal.normalize_or_zero();
                let x_dir = if n.z.abs() > 0.9 {
                    DVec3::X
                } else {
                    DVec3::Z.cross(n).normalize_or_zero()
                };
                let word_after = |word: &str| find(word).and_then(|i| w.get(i + 1)).copied();
                let p = TextParams {
                    target: body,
                    text,
                    font: word_after("font").unwrap_or("sans").to_string(),
                    bold: w.contains(&"bold"),
                    italic: w.contains(&"italic"),
                    height: num_after("height", 5.0)?,
                    align: match word_after("align") {
                        Some("centre") | Some("center") => TextAlign::Centre,
                        Some("right") => TextAlign::Right,
                        _ => TextAlign::Left,
                    },
                    rotation: num_after("turn", 0.0)?,
                    spacing: num_after("spacing", 0.0)?,
                    depth: num_after("depth", 1.0)?,
                    engrave: w.contains(&"engrave"),
                    origin,
                    normal: n,
                    x_dir,
                };
                self.doc
                    .apply(Command::AddLink {
                        kind: LinkKind::Text(p),
                        sources: Vec::new(),
                        name: Self::name_of(w),
                    })
                    .map_err(err)?;
                self.report_link("text");
            }
            "links" => {
                let st = self.doc.state().clone();
                if st.links.is_empty() {
                    self.say("no links");
                }
                for l in st.links.iter() {
                    let nums = |ids: &[BodyId]| -> String {
                        ids.iter()
                            .filter(|id| st.bodies.iter().any(|b| b.id == **id))
                            .map(|id| self.body_label(*id).to_string())
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    let what = match &l.kind {
                        LinkKind::Linear(p, _) => format!(
                            "linear, {} pieces, spacing {}{}{}",
                            p.count,
                            p.spacing,
                            if p.by_total { " (total)" } else { "" },
                            if p.second.is_some() { ", grid" } else { "" }
                        ),
                        LinkKind::Circular(p, _) => format!(
                            "circular, {} pieces, {}",
                            p.count,
                            if p.full {
                                "full circle".to_string()
                            } else {
                                format!("{} degrees apart", p.angle_deg)
                            }
                        ),
                        LinkKind::Path(p, _) => format!(
                            "along a curve, {} pieces{}",
                            rolidium_doc::path_places(p).map_or(p.count as usize, |v| v.len()),
                            if p.pitch > 0.0 {
                                format!(", every {} mm", p.pitch)
                            } else {
                                String::new()
                            }
                        ),
                        LinkKind::Mirror(_) => "mirror".to_string(),
                        LinkKind::Loft { profiles, .. } => {
                            format!("loft through {} profiles", profiles.len())
                        }
                        LinkKind::Sweep { .. } => "sweep along a path".to_string(),
                        LinkKind::Shell(p) => format!(
                            "shell, walls {} mm ({}), {} opening(s)",
                            p.thickness,
                            match p.side {
                                ShellSide::Inwards => "inwards",
                                ShellSide::Outwards => "outwards",
                                ShellSide::Centre => "both ways",
                            },
                            p.open.len()
                        ),
                        LinkKind::Text(p) => format!(
                            "text '{}', {} mm high, {} {} mm",
                            p.text,
                            p.height,
                            if p.engrave { "engraved" } else { "raised" },
                            p.depth
                        ),
                    };
                    self.say(format!(
                        "link {}: '{}' {what}; from body {}; made body {}{}{}",
                        self.link_label(l.id),
                        l.name,
                        nums(&l.sources),
                        nums(&l.results),
                        match l.kind.mode() {
                            PatternMode::New => String::new(),
                            PatternMode::Add(_) => " (added to it)".to_string(),
                            PatternMode::Cut(_) => " (cut from it)".to_string(),
                        },
                        l.error
                            .as_ref()
                            .map(|e| format!("; ERROR: {e}"))
                            .unwrap_or_default()
                    ));
                }
            }
            "edit-link" => {
                let mut c = Cursor { w, i: 1 };
                let n = c.num("the number of the link")?;
                let id = self.link_number(n)?;
                let l = self
                    .doc
                    .state()
                    .links
                    .iter()
                    .find(|l| l.id == id)
                    .unwrap()
                    .clone();
                let val = |word: &str| -> Result<Option<f64>, String> {
                    match w.iter().position(|t| *t == word) {
                        Some(i) => Ok(Some(number(
                            w.get(i + 1).ok_or_else(|| format!("'{word}' needs a number"))?,
                        )?)),
                        None => Ok(None),
                    }
                };
                let name = w
                    .iter()
                    .position(|t| *t == "name")
                    .and_then(|i| w.get(i + 1))
                    .map(|s| s.to_string());
                let kind = match &l.kind {
                    LinkKind::Linear(p, m) => {
                        let mut p = p.clone();
                        if let Some(k) = val("count")? {
                            p.count = k as u32;
                        }
                        if let Some(s) = val("spacing")? {
                            p.spacing = s;
                        }
                        if w.contains(&"total") {
                            p.by_total = true;
                        }
                        // the second direction of a grid
                        let (sc, ss) = (val("second_count")?, val("second_spacing")?);
                        if sc.is_some() || ss.is_some() {
                            let Some(d2) = p.second.as_mut() else {
                                return Err("this pattern has only one direction (it is not a grid): second_count and second_spacing change the second direction of a grid".into());
                            };
                            if let Some(k) = sc {
                                d2.count = k as u32;
                            }
                            if let Some(x) = ss {
                                d2.spacing = x;
                            }
                        }
                        Some(LinkKind::Linear(p, *m))
                    }
                    LinkKind::Circular(p, m) => {
                        let mut p = p.clone();
                        if let Some(k) = val("count")? {
                            p.count = k as u32;
                        }
                        if w.contains(&"full") {
                            p.full = true;
                        } else if let Some(a) = val("angle")? {
                            p.angle_deg = a;
                            p.full = false;
                        }
                        Some(LinkKind::Circular(p, *m))
                    }
                    LinkKind::Path(p, m) => {
                        let mut p = p.clone();
                        if let Some(k) = val("count")? {
                            p.count = k as u32;
                        }
                        if let Some(s) = val("spacing")? {
                            p.pitch = s;
                        }
                        Some(LinkKind::Path(p, *m))
                    }
                    LinkKind::Mirror(m) => {
                        let mut m = m.clone();
                        if let Some(i) = w.iter().position(|t| *t == "through") {
                            m.origin = Cursor { w, i: i + 1 }.vec3("the point of the plane")?;
                        }
                        Some(LinkKind::Mirror(m))
                    }
                    // the profiles and the path are changed where they are (the sketch, the curve), not here
                    LinkKind::Loft { .. } | LinkKind::Sweep { .. } => None,
                    LinkKind::Shell(p) => {
                        let mut p = p.clone();
                        if let Some(t) = val("thickness")? {
                            p.thickness = t;
                        }
                        Some(LinkKind::Shell(p))
                    }
                    LinkKind::Text(p) => {
                        let mut p = p.clone();
                        if let Some(i) = w.iter().position(|t| *t == "text") {
                            p.text = w.get(i + 1).ok_or("'text' needs the words")?.to_string();
                        }
                        if let Some(t) = val("height")? {
                            p.height = t;
                        }
                        if let Some(t) = val("depth")? {
                            p.depth = t;
                        }
                        Some(LinkKind::Text(p))
                    }
                };
                self.doc
                    .apply(Command::EditLink { link: id, kind, name })
                    .map_err(err)?;
                let l = self
                    .doc
                    .state()
                    .links
                    .iter()
                    .find(|l| l.id == id)
                    .unwrap()
                    .clone();
                self.say(format!(
                    "edit-link: '{}' now has {} body(ies); {} in the document{}",
                    l.name,
                    l.results.len(),
                    self.doc.bodies().len(),
                    if l.warnings.is_empty() {
                        String::new()
                    } else {
                        format!("; {}", l.warnings.join("; "))
                    }
                ));
            }
            "unlink" | "delete-link" => {
                let id = self.link_number(number(
                    w.get(1)
                        .ok_or_else(|| format!("{} needs the number of a link", w[0]))?,
                )?)?;
                let cmd = if w[0] == "unlink" {
                    Command::Unlink { link: id }
                } else {
                    Command::DeleteLink { link: id }
                };
                self.doc.apply(cmd).map_err(err)?;
                self.say(format!(
                    "{}: {} body(ies), {} link(s)",
                    w[0],
                    self.doc.bodies().len(),
                    self.doc.state().links.len()
                ));
            }
            "group" => {
                let ns = numbers_from(w, 1);
                if ns.is_empty() {
                    return Err("group needs the numbers of the bodies".into());
                }
                let bodies: Vec<BodyId> = ns
                    .iter()
                    .map(|n| self.body_number(number(n)?))
                    .collect::<Result<_, _>>()?;
                let parent = match w.iter().position(|t| *t == "in") {
                    Some(i) => Some(
                        self.group_number(number(w.get(i + 1).ok_or("'in' needs the number of a group")?)?)?,
                    ),
                    None => None,
                };
                self.doc
                    .apply(Command::CreateGroup {
                        bodies,
                        name: Self::name_of(w),
                        parent,
                    })
                    .map_err(err)?;
                let g = self.doc.state().groups.last().unwrap().clone();
                self.say(format!(
                    "group {}: '{}' with {} body(ies)",
                    self.doc.state().groups.len(),
                    g.name,
                    g.bodies.len()
                ));
            }
            "groups" => {
                let st = self.doc.state().clone();
                if st.groups.is_empty() {
                    self.say("no groups");
                }
                for (i, g) in st.groups.iter().enumerate() {
                    let nums: Vec<String> = g
                        .bodies
                        .iter()
                        .filter(|id| st.bodies.iter().any(|b| b.id == **id))
                        .map(|id| self.body_label(*id).to_string())
                        .collect();
                    let parent = g
                        .parent
                        .and_then(|p| st.groups.iter().position(|x| x.id == p))
                        .map(|p| format!(", in group {}", p + 1))
                        .unwrap_or_default();
                    self.say(format!(
                        "group {}: '{}'{parent}, bodies {}{}",
                        i + 1,
                        g.name,
                        nums.join(" "),
                        if g.visible { "" } else { " (hidden)" }
                    ));
                }
            }
            "move-to-group" => {
                let target = match w.get(1) {
                    Some(&"none") => None,
                    Some(n) => Some(self.group_number(number(n)?)?),
                    None => {
                        return Err("move-to-group needs a group number (or none) and body numbers".into())
                    }
                };
                let ns = numbers_from(w, 2);
                if ns.is_empty() {
                    return Err("move-to-group needs the numbers of the bodies".into());
                }
                let bodies: Vec<BodyId> = ns
                    .iter()
                    .map(|n| self.body_number(number(n)?))
                    .collect::<Result<_, _>>()?;
                self.doc
                    .apply(Command::MoveToGroup {
                        bodies,
                        group: target,
                    })
                    .map_err(err)?;
                self.say(format!("move-to-group: {} body(ies) moved", ns.len()));
            }
            "ungroup" => {
                let id =
                    self.group_number(number(w.get(1).ok_or("ungroup needs the number of a group")?)?)?;
                self.doc.apply(Command::Ungroup { group: id }).map_err(err)?;
                self.say(format!(
                    "ungroup: {} group(s) left",
                    self.doc.state().groups.len()
                ));
            }
            "sketch-pattern" => {
                let sketch = self.sketch.ok_or("there is no current sketch")?;
                let mut c = Cursor { w, i: 1 };
                let kind = c.peek().ok_or("sketch-pattern needs linear or circular")?;
                c.i += 1;
                let pattern = match kind {
                    "linear" => {
                        let (count, spacing) = (c.num("the number of pieces")? as u32, c.num("the spacing")?);
                        let dir = rolidium_doc::rolidium_sketch::DVec2::new(c.num("dx")?, c.num("dy")?);
                        let by_total = c.eat("total");
                        let second = match w.iter().position(|t| *t == "second") {
                            Some(i) => {
                                let mut c2 = Cursor { w, i: i + 1 };
                                let (n, s) =
                                    (c2.num("the second count")? as u32, c2.num("the second spacing")?);
                                let d =
                                    rolidium_doc::rolidium_sketch::DVec2::new(c2.num("dx")?, c2.num("dy")?);
                                Some((d, n, s, c2.eat("total")))
                            }
                            None => None,
                        };
                        SketchPattern::Linear {
                            dir,
                            count,
                            spacing,
                            by_total,
                            second,
                        }
                    }
                    "circular" => {
                        let count = c.num("the number of pieces")? as u32;
                        let (angle_deg, full) = if c.eat("full") {
                            (0.0, true)
                        } else {
                            (c.num("the angle")?, false)
                        };
                        let center = rolidium_doc::rolidium_sketch::DVec2::new(c.num("cx")?, c.num("cy")?);
                        SketchPattern::Circular {
                            center,
                            count,
                            angle_deg,
                            full,
                        }
                    }
                    o => return Err(format!("unknown pattern '{o}' (linear or circular)")),
                };
                self.doc
                    .apply(Command::SketchPattern {
                        sketch,
                        entities: vec![],
                        pattern,
                    })
                    .map_err(err)?;
                let n = self
                    .doc
                    .sketch(sketch)
                    .map(|s| s.sketch.entities().len())
                    .unwrap_or(0);
                self.say(format!(
                    "sketch-pattern: the sketch has {n} shape(s), {} region(s)",
                    self.doc
                        .sketch(sketch)
                        .map(|s| s.sketch.regions().len())
                        .unwrap_or(0)
                ));
            }
            "sketch-mirror" => {
                let sketch = self.sketch.ok_or("there is no current sketch")?;
                let mut c = Cursor { w, i: 1 };
                let a = rolidium_doc::rolidium_sketch::DVec2::new(c.num("ax")?, c.num("ay")?);
                let b = rolidium_doc::rolidium_sketch::DVec2::new(c.num("bx")?, c.num("by")?);
                self.doc
                    .apply(Command::SketchMirror {
                        sketch,
                        entities: vec![],
                        a,
                        b,
                        keep: c.eat("keep"),
                    })
                    .map_err(err)?;
                self.say(format!(
                    "sketch-mirror: the sketch has {} shape(s)",
                    self.doc
                        .sketch(sketch)
                        .map(|s| s.sketch.entities().len())
                        .unwrap_or(0)
                ));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

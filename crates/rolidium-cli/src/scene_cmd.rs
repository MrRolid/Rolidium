// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The commands that build and dress up a scene: the round primitives, the colours of bodies and faces, hiding and showing bodies, and the commands of the live
//! window (camera, caption, pace, X-ray, snapshot). The first group changes the document; the second group is carried out by the window when `rolidium mcp --live` is
//! connected to it, and does nothing but say so otherwise (so a script written for the live window also runs without one).

use super::{select_face, Runner};
use glam::DVec3;
use rolidium_doc::{Command, ItemId};
use rolidium_kernel::Solid;

/// A colour as three numbers 0 to 1: a name (`red`, `steel`, `rubber`...), `#rrggbb`, or three numbers (0 to 1, or 0 to 255 when one of them is over 1).
pub fn parse_color(words: &[&str]) -> Result<[f32; 3], String> {
    // `200,30,30` is one word
    let split: Vec<&str>;
    let words: &[&str] = if words.len() == 1 && words[0].contains(',') && !words[0].starts_with('#') {
        split = words[0].split(',').collect();
        &split
    } else {
        words
    };
    let first = words.first().ok_or("a colour is missing: a name (red, green, blue, yellow, orange, grey, steel, black, white, rubber ...), #rrggbb or three numbers")?;
    if words.len() >= 3 {
        let mut v = [0f32; 3];
        for (i, w) in words.iter().take(3).enumerate() {
            v[i] = w.replace(',', ".").parse::<f32>().map_err(|_| {
                format!("'{w}' is not a number (a colour is three numbers 0 to 1 or 0 to 255)")
            })?;
        }
        if v.iter().any(|x| *x < 0.0 || *x > 255.0) {
            return Err("the numbers of a colour must be between 0 and 255 (or 0 and 1)".into());
        }
        if v.iter().any(|x| *x > 1.0) {
            v = [v[0] / 255.0, v[1] / 255.0, v[2] / 255.0];
        }
        return Ok(v);
    }
    if let Some(hex) = first.strip_prefix('#') {
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let n = u32::from_str_radix(hex, 16).unwrap_or(0);
            return Ok([
                ((n >> 16) & 255) as f32 / 255.0,
                ((n >> 8) & 255) as f32 / 255.0,
                (n & 255) as f32 / 255.0,
            ]);
        }
        return Err(format!("'{first}' is not a colour of the form #rrggbb"));
    }
    let c = match first.to_ascii_lowercase().as_str() {
        "red" => [0.80, 0.12, 0.12],
        "green" => [0.15, 0.62, 0.25],
        "blue" => [0.15, 0.35, 0.80],
        "yellow" => [0.95, 0.80, 0.15],
        "orange" => [0.95, 0.50, 0.10],
        "grey" | "gray" => [0.55, 0.57, 0.60],
        "lightgrey" | "lightgray" | "silver" => [0.78, 0.80, 0.83],
        "steel" | "metal" => [0.62, 0.66, 0.72],
        "darksteel" => [0.36, 0.39, 0.44],
        "aluminium" | "aluminum" => [0.80, 0.82, 0.85],
        "brass" => [0.80, 0.65, 0.25],
        "copper" => [0.78, 0.45, 0.25],
        "black" => [0.06, 0.06, 0.07],
        "rubber" | "tyre" | "tire" | "darkgrey" | "darkgray" => [0.12, 0.12, 0.13],
        "white" => [0.95, 0.95, 0.95],
        "purple" => [0.50, 0.25, 0.70],
        "brown" => [0.45, 0.28, 0.15],
        "pink" => [0.95, 0.55, 0.70],
        "cyan" => [0.15, 0.70, 0.80],
        other => return Err(format!("unknown colour '{other}': use red, green, blue, yellow, orange, grey, steel, aluminium, brass, copper, black, rubber, white, purple, brown, pink, cyan, #rrggbb, or three numbers")),
    };
    Ok(c)
}

fn axis_of(w: &str) -> Result<DVec3, String> {
    match w {
        "x" | "X" => Ok(DVec3::X),
        "y" | "Y" => Ok(DVec3::Y),
        "z" | "Z" => Ok(DVec3::Z),
        _ => Err(format!("the axis must be x, y or z, not '{w}'")),
    }
}

impl Runner {
    /// The commands of this file. `Ok(true)`: it was one of them.
    pub(crate) fn run_scene_command(&mut self, w: &[&str]) -> Result<bool, String> {
        let err = |e: rolidium_doc::DocError| e.to_string();
        let num = |i: usize| -> Result<f64, String> {
            w.get(i)
                .ok_or_else(|| format!("'{}' is missing argument {i}", w[0]))?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| format!("'{}' is not a number", w[i]))
        };
        match w[0] {
            "cylinder" | "cone" => {
                // cylinder R H [at x y z] [axis x|y|z]      cone R1 R2 H [at x y z] [axis x|y|z]
                let cone = w[0] == "cone";
                let (r1, r2, h, next) = if cone {
                    (num(1)?, num(2)?, num(3)?, 4)
                } else {
                    (num(1)?, num(1)?, num(2)?, 3)
                };
                let (mut at, mut axis) = (DVec3::ZERO, DVec3::Z);
                let mut i = next;
                while i < w.len() {
                    match w[i] {
                        "at" => {
                            at = DVec3::new(num(i + 1)?, num(i + 2)?, num(i + 3)?);
                            i += 4;
                        }
                        "axis" => {
                            axis = axis_of(w.get(i + 1).ok_or("'axis' needs x, y or z")?)?;
                            i += 2;
                        }
                        other => {
                            return Err(format!(
                                "unexpected '{other}' (after the sizes: at X Y Z, axis x|y|z)"
                            ))
                        }
                    }
                }
                let solid = if cone {
                    if r1 < 0.0 || r2 < 0.0 || r1 + r2 <= 0.0 {
                        return Err("a cone needs two radii that are not negative and not both zero".into());
                    }
                    Solid::from_cone(r1, r2, h, at, axis).map_err(|e| e.to_string())?
                } else {
                    if r1 <= 0.0 {
                        return Err("the radius must be positive".into());
                    }
                    Solid::cylinder(r1, h, at, axis).map_err(|e| e.to_string())?
                };
                self.doc
                    .apply(Command::AddNamedSolids {
                        solids: vec![(solid, String::new())],
                    })
                    .map_err(err)?;
                if cone {
                    self.say(format!(
                        "cone radii {r1} and {r2}, height {h} along {}",
                        w.iter()
                            .position(|t| *t == "axis")
                            .and_then(|k| w.get(k + 1))
                            .unwrap_or(&"z")
                    ));
                } else {
                    self.say(format!(
                        "cylinder radius {r1}, height {h} along {}",
                        w.iter()
                            .position(|t| *t == "axis")
                            .and_then(|k| w.get(k + 1))
                            .unwrap_or(&"z")
                    ));
                }
                Ok(true)
            }
            "color" => {
                let ids = self.scope_bodies()?;
                let c = parse_color(&w[1..])?;
                for id in &ids {
                    self.doc
                        .apply(Command::SetBodyColor { body: *id, color: c })
                        .map_err(err)?;
                }
                self.say(format!(
                    "colour of {} body(ies) {:.2} {:.2} {:.2}",
                    ids.len(),
                    c[0],
                    c[1],
                    c[2]
                ));
                Ok(true)
            }
            "face-color" => {
                // face-color <#N|top|...> <colour...>|none      or      face-color faces N M K ... <colour...>|none   (ids of faces of the body)
                let id = self.first_body()?;
                let solid = self.doc.body(id).ok_or("the body is gone")?.solid.clone();
                let (faces, rest): (Vec<rolidium_kernel::FaceId>, &[&str]) = if let Some(fp) =
                    w.iter().position(|t| *t == "faces")
                {
                    let mut i = fp + 1;
                    let mut v = Vec::new();
                    while let Some(n) = w.get(i).and_then(|t| t.parse::<u32>().ok()) {
                        let f = rolidium_kernel::FaceId(n);
                        if !solid.faces().any(|x| x == f) {
                            return Err(format!(
                                "the body has no face {n}; its faces are 0 to {}",
                                solid.face_count().saturating_sub(1)
                            ));
                        }
                        v.push(f);
                        i += 1;
                    }
                    if v.is_empty() {
                        return Err("'faces' needs the ids of the faces".into());
                    }
                    (v, &w[1..fp])
                } else {
                    let sel = *w.get(1).ok_or("face-color needs a face (#N or top, bottom, front, back, left, right) and a colour (or none)")?;
                    (vec![select_face(&solid, sel)?], &w[2..])
                };
                let color = if rest.first().copied() == Some("none") {
                    None
                } else {
                    Some(parse_color(rest)?)
                };
                for face in &faces {
                    self.doc
                        .apply(Command::SetFaceColor {
                            body: id,
                            face: *face,
                            color,
                        })
                        .map_err(err)?;
                }
                let ids = faces
                    .iter()
                    .map(|f| f.0.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                match color {
                    Some(c) => self.say(format!(
                        "colour of face(s) {ids} {:.2} {:.2} {:.2}",
                        c[0], c[1], c[2]
                    )),
                    None => self.say(format!("colour of face(s) {ids} taken away")),
                }
                Ok(true)
            }
            "visible" => {
                let ids = self.scope_bodies()?;
                let show = match w.get(1).copied() {
                    Some("show") | Some("on") | Some("true") => true,
                    Some("hide") | Some("off") | Some("false") => false,
                    _ => return Err("visible needs show or hide".into()),
                };
                for id in &ids {
                    self.doc
                        .apply(Command::SetVisible {
                            target: ItemId::Body(*id),
                            visible: show,
                        })
                        .map_err(err)?;
                }
                self.say(format!(
                    "{} body(ies) {}",
                    ids.len(),
                    if show { "shown" } else { "hidden" }
                ));
                Ok(true)
            }
            "camera" | "caption" | "pace" | "xray" | "section" | "snapshot" | "camera-mode" => {
                // the window does these; without it they only say so (a script written for the live window runs anywhere)
                self.say(format!(
                    "'{}' acts on the live window; there is none connected, so nothing was done",
                    w[0]
                ));
                self.view_log
                    .push(w.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" "));
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

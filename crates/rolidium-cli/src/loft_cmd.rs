// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `loft-sections` (0.4.2): a loft through sections given as rows of points, in one call. Every section is a sketch on a plane square to the axis, with one smooth curve (the spline of
//! `sketch_spline`) through its points; the sketches are then lofted. What the agent did in three calls for each section (a plane, a curve, a closing line) is one call for the whole body.

use super::Runner;
use rolidium_doc::rolidium_sketch::PlaneDef;

/// One section as it comes from the script words.
struct Section {
    at: f64,
    mode: String,
    points: Vec<f64>,
}

fn parse(w: &[&str]) -> Result<(String, Vec<Section>), String> {
    let axis = w
        .get(1)
        .copied()
        .ok_or("loft-sections needs the axis x, y or z")?
        .to_string();
    if !matches!(axis.as_str(), "x" | "y" | "z") {
        return Err(format!("the axis must be x, y or z (not '{axis}')"));
    }
    let mut out = Vec::new();
    let mut i = 2;
    while i < w.len() {
        if w[i] != "section" {
            i += 1;
            continue;
        }
        let at: f64 = w
            .get(i + 1)
            .and_then(|t| t.replace(',', ".").parse().ok())
            .ok_or("a section needs its place `at`")?;
        let mode = w
            .get(i + 2)
            .ok_or("a section needs closed, chord or open")?
            .to_string();
        let n: usize = w
            .get(i + 3)
            .and_then(|t| t.parse().ok())
            .ok_or("a section needs the count of its numbers")?;
        let mut points = Vec::with_capacity(n);
        for k in 0..n {
            points.push(
                w.get(i + 4 + k)
                    .and_then(|t| t.replace(',', ".").parse::<f64>().ok())
                    .ok_or("a section has fewer numbers than it says")?,
            );
        }
        out.push(Section { at, mode, points });
        i += 4 + n;
    }
    if out.len() < 2 {
        return Err("a loft needs at least two sections".into());
    }
    Ok((axis, out))
}

impl Runner {
    /// Runs `loft-sections`. `Ok(false)`: the word is not this command.
    pub(crate) fn run_loft_sections(&mut self, w: &[&str]) -> Result<bool, String> {
        if w[0] != "loft-sections" {
            return Ok(false);
        }
        let (axis, sections) = parse(w)?;
        let kind = w
            .iter()
            .position(|t| *t == "kind")
            .and_then(|i| w.get(i + 1))
            .copied()
            .unwrap_or("smooth");
        let mode = w
            .iter()
            .position(|t| *t == "mode")
            .and_then(|i| w.get(i + 1))
            .copied()
            .unwrap_or("new");
        let name = w
            .iter()
            .position(|t| *t == "name")
            .and_then(|i| w.get(i + 1))
            .map(|s| s.to_string());
        if let Some(bad) = sections.iter().position(|s| s.mode == "open") {
            return Err(format!("section {} is an open curve: a loft needs closed shapes. Use closed (the default) or close_to_axis for a half section", bad + 1));
        }
        // guide curves, round ends or a wall: the skin through rows of points (D161)
        if ["guide1", "guide2", "guide3", "guide4", "nose", "tail", "wall"]
            .iter()
            .any(|k| w.contains(k))
        {
            return self.run_skin(w, &axis, &sections, kind, mode, name);
        }
        let counts: Vec<usize> = sections.iter().map(|s| s.points.len() / 2).collect();
        if counts.iter().any(|c| *c != counts[0]) {
            self.say(format!(
                "note: the sections have different numbers of points ({}); a loft is cleanest when every section has the same number, with the first point at the same place of the outline",
                counts.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ")
            ));
        }
        let before_sketches = self.doc.sketches().len();
        let depth0 = self.doc.undo_depth();
        let plane = match axis.as_str() {
            "x" => "yz",
            "y" => "xz",
            _ => "xy",
        };
        // the offset of a plane is along its normal: the sign tells where the plane lies
        let normal = match plane {
            "xz" => PlaneDef::xz().normal,
            "yz" => PlaneDef::yz().normal,
            _ => PlaneDef::base().normal,
        };
        let along = normal.x + normal.y + normal.z;
        let sign = if along < 0.0 { -1.0 } else { 1.0 };
        let result = (|| -> Result<(), String> {
            for (k, s) in sections.iter().enumerate() {
                let tag = |e: String| format!("section {}: {e}", k + 1);
                self.run_line_tokens(vec!["sketch".into(), plane.into(), format!("{}", s.at * sign)])
                    .map_err(tag)?;
                let mut line = vec!["spline".to_string(), "points".to_string()];
                line.extend(s.points.iter().map(|f| format!("{f}")));
                line.push(
                    if s.mode == "chord" {
                        "close_to_axis"
                    } else {
                        "closed"
                    }
                    .to_string(),
                );
                self.run_line_tokens(line)
                    .map_err(|e| format!("section {}: {e}", k + 1))?;
            }
            let mut loft = vec![
                "loft".to_string(),
                kind.to_string(),
                mode.to_string(),
                "sketches".to_string(),
            ];
            loft.extend((0..sections.len()).map(|k| (before_sketches + k + 1).to_string()));
            if let Some(n) = &name {
                loft.push("name".into());
                loft.push(n.clone());
            }
            self.run_line_tokens(loft)
        })();
        if let Err(e) = result {
            // the sections that were drawn are taken back: a failed call leaves the model as it was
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
            "loft-sections: {} sections lofted ({kind})",
            sections.len()
        ));
        Ok(true)
    }

    /// `loft-sections` with guide curves, round ends or a wall.
    fn run_skin(
        &mut self,
        w: &[&str],
        axis: &str,
        sections: &[Section],
        kind: &str,
        mode: &str,
        name: Option<String>,
    ) -> Result<bool, String> {
        use crate::skin_cmd::{skin, SkinInput};
        if kind != "smooth" {
            return Err("guide curves, round ends and a wall are for a smooth loft (kind smooth)".into());
        }
        if mode != "new" {
            return Err("a loft with guide curves, round ends or a wall makes a new body (mode new); join it to another body with combine_bodies".into());
        }
        if let Some(bad) = sections.iter().position(|s| s.mode != "closed") {
            return Err(format!(
                "section {} is not a closed curve: with guide curves, round ends or a wall every section is a whole closed outline (draw the whole section, not a half with close_to_axis)",
                bad + 1
            ));
        }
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
                Some(_) => Err(format!("'{word}' needs one number (mm)")),
            }
        };
        let mut guides = Vec::new();
        for g in ["guide1", "guide2", "guide3", "guide4"] {
            if let Some(v) = numbers(g) {
                if v.len() < 6 || v.len() % 3 != 0 {
                    return Err(format!(
                        "'{g}' needs x y z for at least two points of the guide curve"
                    ));
                }
                guides.push(v.chunks(3).map(|c| glam::DVec3::new(c[0], c[1], c[2])).collect());
            }
        }
        let input = SkinInput {
            axis: match axis {
                "x" => 0,
                "y" => 1,
                _ => 2,
            },
            sections: sections
                .iter()
                .map(|s| {
                    (
                        s.at,
                        s.points.chunks(2).map(|c| glam::DVec2::new(c[0], c[1])).collect(),
                    )
                })
                .collect(),
            guides,
            nose: one("nose")?,
            tail: one("tail")?,
            wall: one("wall")?,
        };
        let made = skin(&input)?;
        let (faces, volume) = (
            made.solid.face_count(),
            made.solid.volume().map_err(|e| e.to_string())?,
        );
        self.doc
            .apply(rolidium_doc::Command::AddNamedSolids {
                solids: vec![(made.solid, name.unwrap_or_default())],
            })
            .map_err(|e| e.to_string())?;
        let mut text = format!(
            "loft-sections: a body through {} given sections ({} with the ones worked out between them and in the round ends), {faces} faces, volume {volume:.3} mm3",
            sections.len(),
            made.stations
        );
        if let Some(t) = input.wall {
            text.push_str(&format!(
                "; a skin with a wall of {} mm {} the sections",
                t.abs(),
                if t > 0.0 { "inside" } else { "outside" }
            ));
        }
        for (k, (index, off, dev)) in made.guides.iter().enumerate() {
            text.push_str(&format!(
                "\nguide {}: leads point {index} of the sections; the given sections were up to {off:.3} mm from it; the surface is within {dev:.3} mm of it",
                k + 1
            ));
        }
        self.say(text);
        Ok(true)
    }
}

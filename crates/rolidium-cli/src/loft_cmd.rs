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
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The summary of a result of the strength analysis: everything that matters in one block and always in the same order (the panel of the window, the text of `analyze`, the answers of
//! the MCP and the report that is exported use it, so they say the same):
//!
//! 1. the verdict on the part,
//! 2. the safety against yield,
//! 3. the largest stress that is believed and where it is,
//! 4. the largest movement,
//! 5. the accuracy of the calculation with the estimate of its error (how much the last two meshes differ),
//! 6. the load at which the part yields and breaks,
//! 7. the material with its values,
//!
//! then a short list of notes (the places that are left out, another material than the body has, a thin wall) and the warning about the experimental feature, once.
//! The texts are English patterns with `{}` for the values; the window translates the patterns.

use crate::verdict::{self, PartState};
use rolidium_fea::{Analysis, Setup};

/// Makes a text of a pattern and its values (English: `verdict::fill`; the window: its translation).
pub type Say<'a> = &'a dyn Fn(&str, &[String]) -> String;

/// The English text of a pattern.
pub fn english(pattern: &str, args: &[String]) -> String {
    verdict::fill(pattern, args)
}

type Translator = Box<dyn Fn(&str, &[String]) -> String + Send + Sync>;
static TRANSLATOR: std::sync::OnceLock<Translator> = std::sync::OnceLock::new();

/// The translation of the program (the main program gives it at its start; without one the texts are English).
pub fn set_translator(f: impl Fn(&str, &[String]) -> String + Send + Sync + 'static) {
    let _ = TRANSLATOR.set(Box::new(f));
}

/// A text in the language of the program: for what is written to a file for a person (the report), not for the answers of the tools, which stay English.
pub fn program_language(pattern: &str, args: &[String]) -> String {
    match TRANSLATOR.get() {
        Some(f) => f(pattern, args),
        None => english(pattern, args),
    }
}

/// A text of the summary: the English pattern and its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub pattern: String,
    pub args: Vec<String>,
}

impl Line {
    pub fn new(pattern: &str, args: &[String]) -> Line {
        Line {
            pattern: pattern.to_string(),
            args: args.to_vec(),
        }
    }

    pub fn plain(pattern: &str) -> Line {
        Line::new(pattern, &[])
    }

    pub fn say(&self, say: Say) -> String {
        say(&self.pattern, &self.args)
    }
}

/// How a line is to be read: good news, a caution, bad news, or just a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Plain,
}

/// A row of the summary: what it is and its value.
#[derive(Debug, Clone)]
pub struct Row {
    /// A name that does not change with the language (`safety`, `stress`, `movement`, `accuracy`, `load`, `material`, `safety_across`).
    pub key: &'static str,
    pub label: Line,
    pub value: Line,
    pub tone: Tone,
    /// The row as one sentence, when "label: value" does not read well (the load at yield and at break).
    pub sentence: Option<Line>,
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub state: PartState,
    /// The verdict in a few words, for the large line.
    pub headline: Line,
    /// The verdict in full.
    pub state_line: Line,
    pub tone: Tone,
    pub rows: Vec<Row>,
    pub notes: Vec<Line>,
}

pub const HEAD_ELASTIC: &str = "The part holds";
pub const HEAD_YIELD: &str = "The part is deformed for good";
pub const HEAD_BREAK: &str = "The part probably breaks";

pub const LABEL_SAFETY: &str = "Safety against yield";
pub const LABEL_SAFETY_ACROSS: &str = "Safety across the layers of printing";
pub const LABEL_STRESS: &str = "Largest stress that is believed";
pub const LABEL_MOVEMENT: &str = "Largest movement";
pub const LABEL_ACCURACY: &str = "Accuracy of the calculation";
pub const LABEL_LOAD: &str = "Load at yield and at break";
pub const LABEL_WALL: &str = "Elements through the thinnest wall";
pub const VALUE_WALL: &str = "{} (the wall is {} mm thick there)";
pub const VALUE_WALL_FEW: &str =
    "{} (the wall is {} mm thick there): fewer than two, the stress there is not to be trusted";
pub const LABEL_MATERIAL: &str = "Material";
pub const VALUE_TWO_SAFETIES: &str =
    "{} without the places that are left out, {} with them: the stress rises towards those places, the verdict follows the lower one";

pub const VALUE_AT: &str = "{} MPa at ({}, {}, {}) mm";
pub const VALUE_MOVED_AT: &str = "{} mm at ({}, {}, {}) mm";
pub const ACC_SETTLED: &str = "settled";
pub const ACC_SETTLED_BY: &str =
    "settled (the last two meshes differ by {} % in the stress and {} % in the movement)";
pub const ACC_NOT_SETTLED: &str = "not settled (the number still changes as the mesh gets finer)";
pub const ACC_NOT_SETTLED_BY: &str =
    "not settled (the number still changes as the mesh gets finer): the last two meshes differ by {} % in the stress and {} % in the movement";
pub const ACC_NOT_CHECKED: &str = "not checked (no finer mesh was made to compare)";
pub const VALUE_LOAD: &str = "{} times the load given ({}) and {} times ({})";
pub const VALUE_LOAD_NO_FORCE: &str = "{} times the load given and {} times";
/// The same when the strength across the layers of printing decides (D181).
pub const VALUE_LOAD_ACROSS: &str =
    "{} times the load given ({}) and {} times ({}), across the layers of printing";
pub const VALUE_LOAD_ACROSS_NO_FORCE: &str =
    "{} times the load given and {} times, across the layers of printing";
pub const VALUE_MATERIAL: &str = "{}: E {} MPa, yield strength {} MPa, ultimate strength {} MPa";

pub const NOTE_LEFT_OUT: &str = "Places left out of the stress that is believed: {} (the end of a support, a sharp inner edge, a force with no width). The real part may be stressed more there; with them the calculation gives {} MPa";
pub const NOTE_LEFT_OUT_BELOW: &str = "Places left out of the stress that is believed: {} (the end of a support, a sharp inner edge, a force with no width). The real part may be stressed more there";
pub const NOTE_OTHER_MATERIAL: &str =
    "The body is {}, this result was calculated with {}: the safety is that of {}";
pub const NOTE_THIN_WALL: &str = "Thin wall: under two elements across at about {} % of the surface. The stress there is not to be trusted; ask for smaller elements";
pub const NOTE_SLOPE: &str = "The stress that is believed is read next to a place that is left out, where the stress of the part itself rises towards it: read it as a guide";
pub const NOTE_NO_WIDTH: &str = "A force on an edge or at a point has no width that the elements can show: its place is left out. Give the force the width of the real contact";
pub const NOTE_ACROSS: &str = "The safety across the layers is the strength of the joints between the layers ({} % of the yield strength: {}) over the stress across them, not over the von Mises stress: the stress on the plane of a layer (square to the direction of printing {}), its tension square to the layer and its shear along it together, sqrt((tension / S)^2 + (shear / (0.577 S))^2). Without the places left out and with them, by the same rule as the safety";
pub const NOTE_PRINTED: &str =
    "A printed part is weaker than the solid material: the numbers are an estimate, test a print";

pub const HEAD_RESULT: &str = "RESULT";
pub const HEAD_NOTES: &str = "NOTES";

/// A coordinate or a small number with one decimal.
fn one(x: f64) -> String {
    // (no "-0.0")
    let x = if x.abs() < 0.05 { 0.0 } else { x };
    format!("{x:.1}")
}

/// A stress in MPa: two decimals below 100, one above.
pub fn stress_text(v: f64) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// A movement in mm: four decimals, or the power of ten for a very small one (a unit load on a stiff bar).
pub fn movement_text(v: f64) -> String {
    if v.abs() >= 0.01 || v == 0.0 {
        format!("{v:.4}")
    } else {
        format!("{v:.4e}")
    }
}

/// How much the last mesh differs from the one it is compared with (the last one with at least 1.3 times fewer elements), in per cent: the stress that is followed and the largest
/// movement. `None` with one mesh, or when no mesh is coarse enough to compare.
pub fn last_change(levels: &[(f64, Analysis, Setup)]) -> Option<(f64, f64)> {
    let n = levels.len();
    if n < 2 {
        return None;
    }
    let cur = levels[n - 1].1.stats.elements as f64;
    let base = (0..n - 1)
        .rev()
        .find(|i| levels[*i].1.stats.elements as f64 * 1.3 <= cur)?;
    let (p1, p2) = (levels[base].1.settle_stress, levels[n - 1].1.settle_stress);
    let (m1, m2) = (levels[base].1.max_displacement, levels[n - 1].1.max_displacement);
    Some((
        (p2 - p1).abs() / p2.max(1e-12) * 100.0,
        (m2 - m1).abs() / m2.max(1e-12) * 100.0,
    ))
}

/// The summary of the result `a` of `setup`. `settled`: what the check of the settling found (`None`: not checked); `change`: see `last_change`; `body_material`: the material that
/// the body has in the document, when it is known (a note says when the result was calculated with another one).
pub fn summary(
    a: &Analysis,
    setup: &Setup,
    settled: Option<bool>,
    change: Option<(f64, f64)>,
    body_material: Option<&str>,
) -> Summary {
    let v = verdict::verdict(a, setup, settled);
    let (headline, tone) = match v.state {
        PartState::Elastic => (HEAD_ELASTIC, Tone::Good),
        PartState::Yields => (HEAD_YIELD, Tone::Warn),
        PartState::Breaks => (HEAD_BREAK, Tone::Bad),
    };
    let m = &setup.material;
    let at = if a.peak_is_singular {
        a.max_von_mises_away_at
    } else {
        a.max_von_mises_at
    };
    let place = |p: [f64; 3]| [one(p[0]), one(p[1]), one(p[2])];
    let mut rows = Vec::new();
    let safety_tone = |s: f64| {
        if s < 1.0 {
            Tone::Bad
        } else if s < 1.5 {
            Tone::Warn
        } else {
            Tone::Good
        }
    };
    rows.push(Row {
        key: "safety",
        label: Line::plain(LABEL_SAFETY),
        value: match verdict::both_safeties(a) {
            Some((without, with)) => Line::new(
                VALUE_TWO_SAFETIES,
                &[format!("{without:.2}"), format!("{with:.2}")],
            ),
            None => Line::new("{}", &[format!("{:.2}", a.safety)]),
        },
        tone: safety_tone(verdict::verdict_safety(a)),
        sentence: None,
    });
    if let Some(across) = a.safety_across_layers {
        rows.push(Row {
            key: "safety_across",
            label: Line::plain(LABEL_SAFETY_ACROSS),
            value: match verdict::both_across(a) {
                Some((without, with)) => Line::new(
                    VALUE_TWO_SAFETIES,
                    &[format!("{without:.2}"), format!("{with:.2}")],
                ),
                None => Line::new("{}", &[format!("{across:.2}")]),
            },
            tone: safety_tone(verdict::across_safety(a).unwrap_or(across)),
            sentence: None,
        });
    }
    let p = place(at);
    rows.push(Row {
        key: "stress",
        label: Line::plain(LABEL_STRESS),
        value: Line::new(
            VALUE_AT,
            &[
                stress_text(crate::analyze::believed_stress(a)),
                p[0].clone(),
                p[1].clone(),
                p[2].clone(),
            ],
        ),
        tone: Tone::Plain,
        sentence: None,
    });
    let p = place(a.max_displacement_at);
    rows.push(Row {
        key: "movement",
        label: Line::plain(LABEL_MOVEMENT),
        value: Line::new(
            VALUE_MOVED_AT,
            &[
                movement_text(a.max_displacement),
                p[0].clone(),
                p[1].clone(),
                p[2].clone(),
            ],
        ),
        tone: Tone::Plain,
        sentence: None,
    });
    let by = |c: (f64, f64)| [format!("{:.1}", c.0), format!("{:.1}", c.1)];
    let (accuracy, acc_tone) = match (settled, change) {
        (Some(true), Some(c)) => (Line::new(ACC_SETTLED_BY, &by(c)), Tone::Good),
        (Some(true), None) => (Line::plain(ACC_SETTLED), Tone::Good),
        (Some(false), Some(c)) => (Line::new(ACC_NOT_SETTLED_BY, &by(c)), Tone::Warn),
        (Some(false), None) => (Line::plain(ACC_NOT_SETTLED), Tone::Warn),
        (None, _) => (Line::plain(ACC_NOT_CHECKED), Tone::Warn),
    };
    rows.push(Row {
        key: "accuracy",
        label: Line::plain(LABEL_ACCURACY),
        value: accuracy,
        tone: acc_tone,
        sentence: None,
    });
    let (pattern, args) = v.multiples();
    rows.push(Row {
        key: "load",
        label: Line::plain(LABEL_LOAD),
        value: match (args.len() == 4, v.decides == verdict::Decides::Across) {
            (true, false) => Line::new(VALUE_LOAD, &args),
            (false, false) => Line::new(VALUE_LOAD_NO_FORCE, &args),
            (true, true) => Line::new(VALUE_LOAD_ACROSS, &args),
            (false, true) => Line::new(VALUE_LOAD_ACROSS_NO_FORCE, &args),
        },
        tone: Tone::Plain,
        sentence: Some(Line::new(pattern, &args)),
    });
    rows.push(Row {
        key: "material",
        label: Line::plain(LABEL_MATERIAL),
        value: Line::new(
            VALUE_MATERIAL,
            &[
                m.name.to_string(),
                format!("{:.0}", m.e),
                format!("{:.0}", m.yield_strength),
                format!("{:.0}", m.ultimate),
            ],
        ),
        tone: Tone::Plain,
        sentence: None,
    });
    // (after the rows that every result has had: their order is what people and tests know)
    if a.wall_fewest > 0.0 {
        // a wall that is as thick as the whole body is no wall: the number is told up to ten
        let few = a.wall_fewest < 2.0;
        rows.push(Row {
            key: "wall",
            label: Line::plain(LABEL_WALL),
            value: Line::new(
                if few { VALUE_WALL_FEW } else { VALUE_WALL },
                &[
                    if a.wall_fewest >= 10.0 {
                        "10+".to_string()
                    } else {
                        format!("{:.1}", a.wall_fewest)
                    },
                    format!("{:.2}", a.wall_thinnest),
                ],
            ),
            tone: if few { Tone::Warn } else { Tone::Plain },
            sentence: None,
        });
    }

    let mut notes = Vec::new();
    if !a.singular.is_empty() {
        notes.push(if a.peak_is_singular {
            Line::new(
                NOTE_LEFT_OUT,
                &[a.singular.len().to_string(), stress_text(a.max_von_mises)],
            )
        } else {
            Line::new(NOTE_LEFT_OUT_BELOW, &[a.singular.len().to_string()])
        });
    }
    if let Some(have) = body_material {
        // the same material under another name (the preset "steel" is "steel S235" of the table) is not a difference
        let canon =
            |n: &str| rolidium_materials::by_any_name(n).map_or(n.to_string(), |m| m.name.to_string());
        let (have, used) = (canon(have), canon(&m.name));
        if have != used {
            notes.push(Line::new(NOTE_OTHER_MATERIAL, &[have, used.clone(), used]));
        }
    }
    for w in &a.warnings {
        if w.contains("thinner than two elements") {
            // "... at about 50 % of the surface ..."
            let percent = w
                .split("at about ")
                .nth(1)
                .and_then(|r| r.split(' ').next())
                .unwrap_or("?")
                .to_string();
            notes.push(Line::new(NOTE_THIN_WALL, &[percent]));
        } else if w.contains("have no width") {
            notes.push(Line::plain(NOTE_NO_WIDTH));
        }
    }
    if a.believed_at_zone_edge {
        notes.push(Line::plain(NOTE_SLOPE));
    }
    if v.linear_note() {
        notes.push(Line::plain(verdict::LINEAR_NOTE));
    }
    if m.printed {
        notes.push(Line::plain(NOTE_PRINTED));
    }
    if let (Some(p), Some(_)) = (&setup.print, a.safety_across_layers) {
        let l = (p.axis[0].powi(2) + p.axis[1].powi(2) + p.axis[2].powi(2))
            .sqrt()
            .max(1e-12);
        let axis = format!(
            "({:.2}, {:.2}, {:.2})",
            p.axis[0] / l,
            p.axis[1] / l,
            p.axis[2] / l
        );
        notes.push(Line::new(
            NOTE_ACROSS,
            &[
                format!("{:.0}", p.factor * 100.0),
                stress_text(p.factor * m.yield_strength),
                axis,
            ],
        ));
    }
    Summary {
        state: v.state,
        headline: Line::plain(headline),
        state_line: Line::plain(v.state_line()),
        tone,
        rows,
        notes,
    }
}

impl Summary {
    /// The row with the key.
    pub fn row(&self, key: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.key == key)
    }

    /// The lines of the summary as a text, in the order of the block (the text of `analyze`, the answer of the MCP, the clipboard).
    pub fn lines(&self, say: Say) -> Vec<String> {
        let mut out = vec![format!(
            "{}: {}. {}",
            say(HEAD_RESULT, &[]),
            self.headline.say(say),
            self.state_line.say(say)
        )];
        for r in &self.rows {
            out.push(match &r.sentence {
                Some(s) => s.say(say),
                None => format!("{}: {}", r.label.say(say), r.value.say(say)),
            });
        }
        if !self.notes.is_empty() {
            out.push(format!("{}:", say(HEAD_NOTES, &[])));
            for n in &self.notes {
                out.push(format!("- {}", n.say(say)));
            }
        }
        out.push(say(verdict::DISCLAIMER, &[]));
        out
    }

    pub fn text(&self, say: Say) -> String {
        let mut t = self.lines(say).join("\n");
        t.push('\n');
        t
    }
}

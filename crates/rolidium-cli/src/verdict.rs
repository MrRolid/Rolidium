// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! What a result of the strength analysis says, in words that a person who is not an engineer reads right (D142): how accurate the calculation is (the mesh settled or not) apart from what happens to the part
//! (it returns to its shape, it is deformed for good, it breaks), at what multiple of the load and at what force it yields and breaks, and the warning that goes with every result. The window, the text of
//! `analyze` and the answers of the MCP use these lines, so they say the same. The patterns are English with `{}` for the values; the window translates the patterns.

use rolidium_fea::{Analysis, Setup};

/// The warning that goes with every result of the analysis (the panel, the text, the answers of the MCP, the pictures, the documents).
pub const DISCLAIMER: &str = "Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property.";

pub const ACCURACY_SETTLED: &str = "Accuracy of the calculation: settled";
pub const ACCURACY_NOT_SETTLED: &str =
    "Accuracy of the calculation: not settled (the number still changes as the mesh gets finer)";
pub const ACCURACY_NOT_CHECKED: &str =
    "Accuracy of the calculation: not checked (no finer mesh was made to compare)";

pub const STATE_ELASTIC: &str =
    "Elastic range: the part returns to its original shape after the load is taken off";
pub const STATE_YIELD: &str = "Yield strength exceeded: the part is permanently deformed";
pub const STATE_BREAK: &str = "Ultimate strength exceeded: the part probably breaks";

pub const MULTIPLES: &str = "Yield at {} times the load given ({}), break at {} times ({})";
pub const MULTIPLES_NO_FORCE: &str = "Yield at {} times the load given, break at {} times";
/// The same when the strength across the layers of printing decides (D181): the joints between the layers yield and break first.
pub const MULTIPLES_ACROSS: &str =
    "Across the layers of printing: the joints yield at {} times the load given ({}) and break at {} times ({})";
pub const MULTIPLES_ACROSS_NO_FORCE: &str =
    "Across the layers of printing: the joints yield at {} times the load given and break at {} times";
pub const LINEAR_NOTE: &str = "Above the yield strength the calculation is linear (the material is taken as elastic): the numbers are only a guide";

/// What happens to the part by the stress that can be believed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartState {
    Elastic,
    Yields,
    Breaks,
}

/// The verdict of one result.
#[derive(Debug, Clone)]
pub struct Verdict {
    /// The state of the part by the stress that can be believed.
    pub state: PartState,
    /// The stress that can be believed, MPa.
    pub stress: f64,
    /// The multiple of the load given at which the part yields, and at which it breaks (linear: the stress is proportional to the load).
    pub yield_at: f64,
    pub break_at: f64,
    /// The force given (the size of the sum of the forces that act), N; 0 when the loads cancel or there is no force.
    pub load_n: f64,
    /// The accuracy line (one of `ACCURACY_*`).
    pub accuracy: &'static str,
    /// Which strength decides the multiples and the state (D181).
    pub decides: Decides,
}

/// Which strength of a printed part decides (D181): the material along the layers, or the joints between the layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decides {
    Along,
    Across,
}

/// The safety that decides a result (D181), the lower of the safety along the layers (the material, von Mises) and the safety across the layers of printing (the joints),
/// each by the same rule of the places left out as before: `safety` without the places left out (the mark in the view, the static test), `verdict` with them when they
/// lower it (the multiples of the load and the state of the part).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deciding {
    /// Which strength decides `safety` (the mark, the static test).
    pub decides: Decides,
    pub safety: f64,
    /// The stress at it, MPa: the von Mises stress that is believed, or across the layers the strength of the joints over the safety.
    pub stress: f64,
    /// Where it is.
    pub at: [f64; 3],
    /// Which strength decides `verdict`.
    pub verdict_decides: Decides,
    pub verdict: f64,
    /// The reserve factor at the ultimate load: the safety times the ultimate over the yield strength, over the factor of the ultimate load.
    pub reserve: f64,
}

/// The safety that decides `a` (see [`Deciding`]).
pub fn deciding(a: &Analysis) -> Deciding {
    let along_at = if a.peak_is_singular {
        a.max_von_mises_away_at
    } else {
        a.max_von_mises_at
    };
    let mut d = Deciding {
        decides: Decides::Along,
        safety: a.safety,
        stress: crate::analyze::believed_stress(a),
        at: along_at,
        verdict_decides: Decides::Along,
        verdict: verdict_safety(a),
        reserve: a.safety_ultimate,
    };
    if let Some(across) = a.safety_across_layers {
        if across < d.safety {
            d.decides = Decides::Across;
            d.safety = across;
            d.stress = a.layer_strength / across.max(1e-12);
            d.at = a.safety_across_at;
            d.reserve = across * a.ultimate_over_yield / a.ultimate_factor.max(1e-12);
        }
        let with = across_safety(a).unwrap_or(across);
        if with < d.verdict {
            d.verdict_decides = Decides::Across;
            d.verdict = with;
        }
    }
    d
}

/// The mark of the smallest safety in the view and in the pictures: the pattern and its values (D181: the safety that decides, and across the layers it says so).
pub const MARK_SAFETY: &str = crate::report::MARK_SAFETY;
pub const MARK_SAFETY_ACROSS: &str = crate::report::MARK_SAFETY_ACROSS;

/// The pattern and the values of the mark of the smallest safety.
pub fn mark(a: &Analysis) -> (&'static str, Vec<String>) {
    let d = deciding(a);
    (
        match d.decides {
            Decides::Along => MARK_SAFETY,
            Decides::Across => MARK_SAFETY_ACROSS,
        },
        vec![format!("{:.2}", d.safety), format!("{:.1}", d.stress)],
    )
}

/// A force in the unit that reads well: N below a thousand, kN below a million, MN above (three significant digits).
pub fn force_text(n: f64) -> String {
    let (v, unit) = if n.abs() < 1000.0 {
        (n, "N")
    } else if n.abs() < 1.0e6 {
        (n / 1000.0, "kN")
    } else {
        (n / 1.0e6, "MN")
    };
    let digits = if v.abs() >= 100.0 {
        0
    } else if v.abs() >= 10.0 {
        1
    } else {
        2
    };
    format!("{v:.digits$} {unit}")
}

/// The number of times, three significant digits (below ten two decimals).
pub fn times_text(x: f64) -> String {
    if x >= 100.0 {
        format!("{x:.0}")
    } else if x >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

/// The verdict of a result. `settled` is what the check of the settling found (`Some(true)` settled, `Some(false)` not settled, `None` not checked).
/// The two safeties, (without the places that are left out, with them), whenever the places that are left out give a lower safety (D179: every material, every
/// mesh; it was told only when the stress that is believed was read next to such a place, so the same body showed two safeties in steel and one in a plastic). The
/// verdict and the multiples of the load follow the lower one. `None` when the largest stress is not in a place that is left out.
pub fn both_safeties(a: &Analysis) -> Option<(f64, f64)> {
    (a.peak_is_singular && a.safety_with_singular < a.safety).then_some((a.safety, a.safety_with_singular))
}

/// The two safeties across the layers of printing (without the places that are left out, with them), by the same rule as [`both_safeties`].
pub fn both_across(a: &Analysis) -> Option<(f64, f64)> {
    match (a.safety_across_layers, a.safety_across_with_singular) {
        (Some(without), Some(with)) if with < without => Some((without, with)),
        _ => None,
    }
}

/// The safety across the layers that counts: the lower one of [`both_across`], or the one there is.
pub fn across_safety(a: &Analysis) -> Option<f64> {
    both_across(a).map(|(_, with)| with).or(a.safety_across_layers)
}

/// The safety the verdict follows: the lower one of [`both_safeties`], or the safety.
pub fn verdict_safety(a: &Analysis) -> f64 {
    both_safeties(a).map_or(a.safety, |(_, with)| with)
}

pub fn verdict(a: &Analysis, setup: &Setup, settled: Option<bool>) -> Verdict {
    // the stress the verdict is made on: the one that is believed, or with the places left out where the stress rises towards them
    let stress = if both_safeties(a).is_some() {
        a.max_von_mises
    } else {
        crate::analyze::believed_stress(a)
    }
    .max(1e-12);
    let m = &setup.material;
    // the multiples follow the safety that decides (D181): along the layers the yield strength over the stress, across them the strength of the joints over the stress across them;
    // the break across the layers by the strength of the joints at break (the same share of the ultimate strength)
    let d = deciding(a);
    let (yield_at, break_at) = match d.verdict_decides {
        Decides::Along => (m.yield_strength / stress, m.ultimate / stress),
        Decides::Across => (d.verdict, d.verdict * a.ultimate_over_yield),
    };
    let state = if break_at < 1.0 {
        PartState::Breaks
    } else if yield_at < 1.0 {
        PartState::Yields
    } else {
        PartState::Elastic
    };
    let applied = (a.applied[0].powi(2) + a.applied[1].powi(2) + a.applied[2].powi(2)).sqrt();
    let accuracy = match settled {
        Some(true) => ACCURACY_SETTLED,
        Some(false) => ACCURACY_NOT_SETTLED,
        None => ACCURACY_NOT_CHECKED,
    };
    Verdict {
        state,
        stress,
        yield_at,
        break_at,
        load_n: applied,
        accuracy,
        decides: d.verdict_decides,
    }
}

impl Verdict {
    /// The line about the part.
    pub fn state_line(&self) -> &'static str {
        match self.state {
            PartState::Elastic => STATE_ELASTIC,
            PartState::Yields => STATE_YIELD,
            PartState::Breaks => STATE_BREAK,
        }
    }

    /// The values of `MULTIPLES` (or of `MULTIPLES_NO_FORCE` when the load has no size to say).
    pub fn multiples(&self) -> (&'static str, Vec<String>) {
        let across = self.decides == Decides::Across;
        if self.load_n > 1e-9 {
            (
                if across { MULTIPLES_ACROSS } else { MULTIPLES },
                vec![
                    times_text(self.yield_at),
                    force_text(self.yield_at * self.load_n),
                    times_text(self.break_at),
                    force_text(self.break_at * self.load_n),
                ],
            )
        } else {
            (
                if across {
                    MULTIPLES_ACROSS_NO_FORCE
                } else {
                    MULTIPLES_NO_FORCE
                },
                vec![times_text(self.yield_at), times_text(self.break_at)],
            )
        }
    }

    /// Whether the note about the linear calculation goes with the verdict (the stress is over the yield strength).
    pub fn linear_note(&self) -> bool {
        self.state != PartState::Elastic
    }

    /// The lines of the verdict for a text (English): the warning, the accuracy, the state of the part, the multiples of the load, the note.
    pub fn text(&self) -> String {
        let (pattern, args) = self.multiples();
        let mut t = String::new();
        t.push_str(DISCLAIMER);
        t.push('\n');
        t.push_str(self.accuracy);
        t.push('\n');
        t.push_str(self.state_line());
        t.push('\n');
        t.push_str(&fill(pattern, &args));
        t.push('\n');
        if self.linear_note() {
            t.push_str(LINEAR_NOTE);
            t.push('\n');
        }
        t
    }
}

/// `pattern` with the `{}` replaced by `args` in turn.
pub fn fill(pattern: &str, args: &[String]) -> String {
    let mut out = String::new();
    for (i, piece) in pattern.split("{}").enumerate() {
        if i > 0 {
            out.push_str(args.get(i - 1).map_or("", |s| s.as_str()));
        }
        out.push_str(piece);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forces_and_multiples_read_well() {
        assert_eq!(force_text(270.0), "270 N");
        assert_eq!(force_text(12_000.0), "12.0 kN");
        assert_eq!(force_text(2_500_000.0), "2.50 MN");
        assert_eq!(times_text(1.234), "1.23");
        assert_eq!(times_text(34.56), "34.6");
        assert_eq!(fill("a {} b {}", &["1".into(), "2".into()]), "a 1 b 2");
    }
}

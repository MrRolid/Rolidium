// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The one field for a number of the panels (R3-7): it can be dragged with the mouse or typed into. The field of the library (`egui::DragValue`) reads only a decimal point and throws
//! away what it cannot read without a word, so in a language that writes a comma a typed `12,5` was lost. This one reads the comma and the point in every language, shows the numbers
//! with the mark of the language of the program, and what cannot be read is said in the status line ([`take_report`]). No panel uses the field of the library itself (a test below
//! looks at the source).

use eframe::egui;
use egui::emath::Numeric;
use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;

thread_local! {
    /// The text that the parser of the field being drawn could not read, or an empty one when it read what it was given.
    static READ: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The number of the field being drawn, as it is shown.
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
    /// The value of the field being drawn, and what it was before it was typed into.
    static VALUE: Cell<f64> = const { Cell::new(0.0) };
    static BEFORE: Cell<Option<f64>> = const { Cell::new(None) };
    /// The fields drawn in this frame, for the window tests (only when they ask, `ROLIDIUM_PROBE`).
    static DRAWN: RefCell<Vec<Drawn>> = const { RefCell::new(Vec::new()) };
    /// What the status line has to say.
    static REPORT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A number typed by a person: a decimal comma or point, spaces between the digits, a typographic minus.
pub fn parse(text: &str) -> Option<f64> {
    let t: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    crate::i18n::parse_num(&t)
}

/// A number with the decimal mark of the language of the program.
fn shown(v: f64, decimals: RangeInclusive<usize>) -> String {
    let t = egui::emath::format_with_decimals_in_range(v, decimals);
    // (the library writes a typographic minus and may put a thin space between the thousands: `parse` reads both)
    crate::i18n::local_number(&t)
}

/// What a field could not read, once: the sentence for the status line.
pub fn take_report() -> Option<String> {
    REPORT.with(|r| r.borrow_mut().take())
}

/// Notes what the parser made of a text; a text that cannot be read gives back the number that was there before the typing (the text is read at every key, so `1.2.3` would leave 1.2).
fn reading(text: &str, value: Option<f64>) -> Option<f64> {
    READ.with(|r| {
        *r.borrow_mut() = Some(if value.is_some() {
            String::new()
        } else {
            text.to_string()
        })
    });
    value.or(BEFORE.with(|b| b.get()))
}

/// A field that was drawn: where it is made in the source, its place, what it shows, whether it can be used.
pub struct Drawn {
    pub made_at: String,
    pub rect: egui::Rect,
    pub text: String,
    pub enabled: bool,
}

/// The fields drawn since the last call.
pub fn take_drawn() -> Vec<Drawn> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

fn probed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ROLIDIUM_PROBE").is_some())
}

/// A field for a number.
#[must_use = "add it to a panel: ui.add(...)"]
pub struct Num<'a>(egui::DragValue<'a>, &'static std::panic::Location<'static>);

/// A field for the number `value`.
#[track_caller]
pub fn drag<'a, N: Numeric>(value: &'a mut N) -> Num<'a> {
    Num(egui::DragValue::new(value), std::panic::Location::caller()).text(|v, d| shown(v, d), parse)
}

/// A slider with the number beside it.
pub fn slider<'a, N: Numeric>(value: &'a mut N, range: RangeInclusive<N>) -> egui::Slider<'a> {
    egui::Slider::new(value, range)
        .custom_formatter(|v, d| shown(v, d))
        .custom_parser(parse)
}

impl<'a> Num<'a> {
    /// The words of this field: how a number is shown and read (a size with its unit).
    pub fn text(
        self,
        show: impl 'a + Fn(f64, RangeInclusive<usize>) -> String,
        read: impl 'a + Fn(&str) -> Option<f64>,
    ) -> Self {
        Num(
            self.0
                .custom_formatter(move |v, d| {
                    let t = show(v, d);
                    VALUE.with(|x| x.set(v));
                    SHOWN.with(|s| t.clone_into(&mut s.borrow_mut()));
                    t
                })
                .custom_parser(move |t| reading(t, read(t))),
            self.1,
        )
    }

    pub fn speed(self, v: impl Into<f64>) -> Self {
        Num(self.0.speed(v), self.1)
    }

    pub fn range<N: Numeric>(self, r: RangeInclusive<N>) -> Self {
        Num(self.0.range(r), self.1)
    }

    pub fn suffix(self, s: &'a str) -> Self {
        Num(self.0.suffix(s), self.1)
    }

    pub fn max_decimals(self, n: usize) -> Self {
        Num(self.0.max_decimals(n), self.1)
    }

    pub fn update_while_editing(self, on: bool) -> Self {
        Num(self.0.update_while_editing(on), self.1)
    }
}

impl egui::Widget for Num<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        READ.with(|r| *r.borrow_mut() = None);
        let id = ui.next_auto_id().with("before");
        BEFORE.with(|b| b.set(ui.data(|d| d.get_temp::<f64>(id))));
        let r = ui.add(self.0);
        BEFORE.with(|b| b.set(None));
        if probed() && ui.is_rect_visible(r.rect) {
            let file = std::path::Path::new(self.1.file());
            DRAWN.with(|d| {
                d.borrow_mut().push(Drawn {
                    made_at: format!(
                        "{}:{}",
                        file.file_name().unwrap_or_default().to_string_lossy(),
                        self.1.line()
                    ),
                    rect: r.rect,
                    text: SHOWN.with(|s| s.borrow().clone()),
                    enabled: r.enabled(),
                })
            });
        }
        // the text is read at every key; it is complete when the field is left (a minus alone or a mark without the digits after it is on its way until then)
        let key = r.id.with("cannot be read");
        if let Some(t) = READ.with(|r| r.borrow_mut().take()) {
            ui.data_mut(|d| d.insert_temp(key, t));
        }
        if r.gained_focus() {
            ui.data_mut(|d| {
                d.remove::<String>(key);
                d.insert_temp(id, VALUE.with(|v| v.get()));
            });
        } else if r.lost_focus() {
            let text = ui.data_mut(|d| d.remove_temp::<String>(key)).unwrap_or_default();
            ui.data_mut(|d| d.remove::<f64>(id));
            let given_up = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if !text.trim().is_empty() && !given_up {
                let stays = SHOWN.with(|s| s.borrow().clone());
                REPORT.with(|r| {
                    *r.borrow_mut() = Some(crate::i18n::trf(
                        "“{}” cannot be read as a number: {} stays",
                        &[text, stays],
                    ))
                });
                ui.ctx().request_repaint();
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comma_and_a_point_are_read_and_nonsense_is_not() {
        for (t, v) in [
            ("12,5", 12.5),
            ("12.5", 12.5),
            (" 1 234,5 ", 1234.5),
            ("1\u{202f}234.5", 1234.5),
            ("−0,25", -0.25),
            (",5", 0.5),
            ("5,", 5.0),
            ("1e3", 1000.0),
        ] {
            assert_eq!(parse(t), Some(v), "{t}");
        }
        for t in ["", "-", "abc", "12,5 mm", "1.234,5", "1,2,3", "inf", "NaN"] {
            assert_eq!(parse(t), None, "{t}");
        }
    }

    /// What a field shows is what it starts from when it is typed into, so it must read it again, with either mark.
    #[test]
    fn what_is_shown_is_read() {
        for v in [0.0, 12.5, -0.25, 1234.5, 100_000.0, 0.0001] {
            for mark in [',', '.'] {
                let t = egui::emath::format_with_decimals_in_range(v, 0..=4).replace('.', &mark.to_string());
                assert!(parse(&t).is_some_and(|w| (w - v).abs() < 1e-9), "{v}: {t}");
            }
        }
    }

    /// Every number field of the program is the one of this module: the field and the slider of the library read no comma.
    #[test]
    fn no_panel_uses_the_field_of_the_library() {
        fn look(dir: &std::path::Path, found: &mut Vec<String>, seen: &mut usize) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    look(&p, found, seen);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && p.file_name() != Some("numfield.rs".as_ref())
                {
                    *seen += 1;
                    for (i, l) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
                        let code = l.split("//").next().unwrap_or("");
                        if code.contains("DragValue")
                            || code.contains("Slider::new")
                            || code.contains("SliderBuilder")
                        {
                            found.push(format!("{}:{}: {}", p.display(), i + 1, l.trim()));
                        }
                    }
                }
            }
        }
        let (mut found, mut seen) = (Vec::new(), 0);
        look(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
            &mut seen,
        );
        assert!(seen > 50, "{seen} files were looked at");
        assert!(
            found.is_empty(),
            "use crate::numfield::drag or slider (a typed comma is lost otherwise):\n{}",
            found.join("\n")
        );
    }
}

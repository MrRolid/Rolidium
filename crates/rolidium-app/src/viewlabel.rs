// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Texts drawn into the view next to the cursor (hints, names of snaps, distances): on a dark box with a thin border, like the fields with the dimensions, so that they
//! can be read on a light face of a body as well as on the dark background.
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

/// The dark background of a label.
pub const BACKGROUND: Color32 = Color32::from_black_alpha(215);
/// The border of a label.
pub const BORDER: Color32 = Color32::from_gray(90);

thread_local! {
    /// What is drawn in the view in this frame: the rows of the fields that are typed into (reserved), and the labels. A label that would lie on another one goes below it.
    static TAKEN: std::cell::RefCell<Taken> = const { std::cell::RefCell::new(Taken { fields: Vec::new(), labels: Vec::new(), words: Vec::new(), last: (Vec::new(), Vec::new()) }) };
}

struct Taken {
    fields: Vec<Rect>,
    labels: Vec<Rect>,
    /// The words of the labels (the same words twice in one place are said once).
    words: Vec<String>,
    /// The fields and the labels of the frame before (what the probe and the tests read).
    last: (Vec<Rect>, Vec<Rect>),
}

/// A new frame starts: what was drawn in the one before is forgotten (and kept for the tests).
pub fn begin_frame() {
    TAKEN.with(|t| {
        let mut t = t.borrow_mut();
        let (f, l) = (std::mem::take(&mut t.fields), std::mem::take(&mut t.labels));
        t.words.clear();
        t.last = (f, l);
    });
}

fn text_of(galley: &egui::Galley) -> String {
    galley.text().to_string()
}

/// A place that labels must keep free (a field drawn by hand): the labels drawn after it avoid it.
pub fn reserve(r: Rect) {
    TAKEN.with(|t| t.borrow_mut().fields.push(r));
}

/// The fields and the labels of the last whole frame, for the probe.
pub fn last_frame() -> (Vec<Rect>, Vec<Rect>) {
    TAKEN.with(|t| t.borrow().last.clone())
}

/// Where a box of this size goes when it should stand at `r` but must not lie on any of `taken`: below the ones it would cover, one under the other.
pub fn clear_of(mut r: Rect, taken: &[Rect]) -> Rect {
    for _ in 0..12 {
        let Some(over) = taken
            .iter()
            .filter(|t| t.intersects(r))
            .map(|t| t.max.y)
            .reduce(f32::max)
        else {
            break;
        };
        r = r.translate(Vec2::new(0.0, over + 2.0 - r.min.y));
    }
    r
}

/// The same as `Painter::text`, on a dark box with a border; gives the rectangle of the box. Labels do not lie on each other (nor on a reserved field): one that would is
/// drawn below.
pub fn text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: impl ToString,
    font: FontId,
    color: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let text_rect = align.anchor_size(pos, galley.size());
    let wanted = text_rect.expand2(Vec2::new(5.0, 2.0));
    let words = text_of(&galley);
    let r = TAKEN.with(|t| {
        let mut t = t.borrow_mut();
        // the same words twice near each other (two places of the program that both name the snap) are said once
        if let Some(i) = t
            .words
            .iter()
            .zip(&t.labels)
            .position(|(w, r)| *w == words && r.expand(40.0).intersects(wanted))
        {
            return Err(t.labels[i]);
        }
        let all: Vec<Rect> = t.fields.iter().chain(t.labels.iter()).copied().collect();
        let r = clear_of(wanted, &all);
        t.labels.push(r);
        t.words.push(words.clone());
        Ok(r)
    });
    let r = match r {
        Ok(r) => r,
        Err(said) => return said,
    };
    let text_rect = text_rect.translate(r.min - wanted.min);
    painter.rect_filled(r, 3.0, BACKGROUND);
    painter.rect_stroke(r, 3.0, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    painter.galley(text_rect.min, galley, color);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_that_would_lie_on_another_goes_below_it() {
        let taken = [Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(100.0, 20.0))];
        let r = Rect::from_min_size(Pos2::new(20.0, 15.0), Vec2::new(60.0, 16.0));
        let c = clear_of(r, &taken);
        assert!(
            !c.intersects(taken[0]) && c.min.y >= 32.0 - 1e-3 && c.min.x == r.min.x,
            "{c:?}"
        );
        // a box far away stays where it is
        let far = Rect::from_min_size(Pos2::new(300.0, 15.0), Vec2::new(60.0, 16.0));
        assert_eq!(clear_of(far, &taken), far);
        // several boxes are stacked, each under the one before
        let mut all = vec![taken[0]];
        for _ in 0..3 {
            let b = clear_of(r, &all);
            assert!(all.iter().all(|t| !t.intersects(b)), "{b:?}");
            all.push(b);
        }
    }
}

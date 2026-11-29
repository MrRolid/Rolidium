// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Texts drawn into the view next to the cursor (hints, names of snaps, distances): on a dark box with a thin border, like the fields with the dimensions, so that they
//! can be read on a light face of a body as well as on the dark background.
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

/// The dark background of a label.
pub const BACKGROUND: Color32 = Color32::from_black_alpha(215);
/// The border of a label.
pub const BORDER: Color32 = Color32::from_gray(90);

/// The same as `Painter::text`, on a dark box with a border; gives the rectangle of the box.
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
    let r = text_rect.expand2(Vec2::new(5.0, 2.0));
    painter.rect_filled(r, 3.0, BACKGROUND);
    painter.rect_stroke(r, 3.0, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    painter.galley(text_rect.min, galley, color);
    r
}

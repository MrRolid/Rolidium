// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Text and marks drawn into the pixels of a picture (D125): the picture that `snapshot_view` and `render_view` give has the colour scale of the stress, its numbers and the marks of the smallest safety and of the
//! singular places in it, as the window shows them. The letters are a plain 5 x 7 bitmap font (no font file, the same on every computer), drawn larger by a whole number.

/// The rows of the glyphs, seven rows of five columns ('#' is ink).
const GLYPHS: &[(char, [&str; 7])] = &[
    (
        ' ',
        [".....", ".....", ".....", ".....", ".....", ".....", "....."],
    ),
    (
        '0',
        [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."],
    ),
    (
        '1',
        ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
    ),
    (
        '2',
        [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
    ),
    (
        '3',
        ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
    ),
    (
        '4',
        ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
    ),
    (
        '5',
        ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
    ),
    (
        '6',
        ["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
    ),
    (
        '7',
        ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
    ),
    (
        '8',
        [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
    ),
    (
        '9',
        [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
    ),
    (
        '.',
        [".....", ".....", ".....", ".....", ".....", ".##..", ".##.."],
    ),
    (
        ',',
        [".....", ".....", ".....", ".....", ".##..", "..#..", ".#..."],
    ),
    (
        ':',
        [".....", ".##..", ".##..", ".....", ".##..", ".##..", "....."],
    ),
    (
        '+',
        [".....", "..#..", "..#..", "#####", "..#..", "..#..", "....."],
    ),
    (
        '-',
        [".....", ".....", ".....", "#####", ".....", ".....", "....."],
    ),
    (
        '%',
        ["##..#", "##..#", "...#.", "..#..", ".#...", "#..##", "#..##"],
    ),
    (
        '!',
        ["..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#.."],
    ),
    (
        '(',
        ["...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#."],
    ),
    (
        ')',
        [".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#..."],
    ),
    (
        '/',
        ["....#", "....#", "...#.", "..#..", ".#...", "#....", "#...."],
    ),
    (
        'A',
        [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
    ),
    (
        'B',
        ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
    ),
    (
        'C',
        [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
    ),
    (
        'D',
        ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
    ),
    (
        'E',
        ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
    ),
    (
        'F',
        ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
    ),
    (
        'G',
        [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###."],
    ),
    (
        'H',
        ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
    ),
    (
        'I',
        [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
    ),
    (
        'J',
        ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
    ),
    (
        'K',
        ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
    ),
    (
        'L',
        ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
    ),
    (
        'M',
        ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
    ),
    (
        'N',
        ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
    ),
    (
        'O',
        [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
    ),
    (
        'P',
        ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
    ),
    (
        'Q',
        [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
    ),
    (
        'R',
        ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
    ),
    (
        'S',
        [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
    ),
    (
        'T',
        ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
    ),
    (
        'U',
        ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
    ),
    (
        'V',
        ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
    ),
    (
        'W',
        ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#"],
    ),
    (
        'X',
        ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
    ),
    (
        'Y',
        ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
    ),
    (
        'Z',
        ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
    ),
    (
        'a',
        [".....", ".....", ".###.", "....#", ".####", "#...#", ".####"],
    ),
    (
        'b',
        ["#....", "#....", "#.##.", "##..#", "#...#", "#...#", "####."],
    ),
    (
        'c',
        [".....", ".....", ".###.", "#....", "#....", "#...#", ".###."],
    ),
    (
        'd',
        ["....#", "....#", ".##.#", "#..##", "#...#", "#...#", ".####"],
    ),
    (
        'e',
        [".....", ".....", ".###.", "#...#", "#####", "#....", ".###."],
    ),
    (
        'f',
        ["..##.", ".#..#", ".#...", "###..", ".#...", ".#...", ".#..."],
    ),
    (
        'g',
        [".....", ".####", "#...#", "#...#", ".####", "....#", ".###."],
    ),
    (
        'h',
        ["#....", "#....", "#.##.", "##..#", "#...#", "#...#", "#...#"],
    ),
    (
        'i',
        ["..#..", ".....", ".##..", "..#..", "..#..", "..#..", ".###."],
    ),
    (
        'j',
        ["...#.", ".....", "..##.", "...#.", "...#.", "#..#.", ".##.."],
    ),
    (
        'k',
        ["#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#."],
    ),
    (
        'l',
        [".##..", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
    ),
    (
        'm',
        [".....", ".....", "##.#.", "#.#.#", "#.#.#", "#...#", "#...#"],
    ),
    (
        'n',
        [".....", ".....", "#.##.", "##..#", "#...#", "#...#", "#...#"],
    ),
    (
        'o',
        [".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###."],
    ),
    (
        'p',
        [".....", "####.", "#...#", "#...#", "####.", "#....", "#...."],
    ),
    (
        'q',
        [".....", ".####", "#...#", "#...#", ".####", "....#", "....#"],
    ),
    (
        'r',
        [".....", ".....", "#.##.", "##..#", "#....", "#....", "#...."],
    ),
    (
        's',
        [".....", ".....", ".####", "#....", ".###.", "....#", "####."],
    ),
    (
        't',
        [".#...", ".#...", "###..", ".#...", ".#...", ".#..#", "..##."],
    ),
    (
        'u',
        [".....", ".....", "#...#", "#...#", "#...#", "#..##", ".##.#"],
    ),
    (
        'v',
        [".....", ".....", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
    ),
    (
        'w',
        [".....", ".....", "#...#", "#...#", "#.#.#", "#.#.#", ".#.#."],
    ),
    (
        'x',
        [".....", ".....", "#...#", ".#.#.", "..#..", ".#.#.", "#...#"],
    ),
    (
        'y',
        [".....", "#...#", "#...#", "#...#", ".####", "....#", ".###."],
    ),
    (
        'z',
        [".....", ".....", "#####", "...#.", "..#..", ".#...", "#####"],
    ),
];

fn glyph(c: char) -> Option<&'static [&'static str; 7]> {
    GLYPHS.iter().find(|(k, _)| *k == c).map(|(_, g)| g)
}

/// The width in pixels of `text` at the size `scale`.
pub fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * 6 * scale
}

/// A picture as bytes: RGBA, `w` x `h`.
pub struct Picture<'a> {
    pub rgba: &'a mut [u8],
    pub w: i32,
    pub h: i32,
}

impl Picture<'_> {
    fn put(&mut self, x: i32, y: i32, c: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) as usize * 4;
        for (px, ink) in self.rgba[i..i + 3].iter_mut().zip(c) {
            *px = (f32::from(*px) * (1.0 - alpha) + f32::from(ink) * alpha) as u8;
        }
    }

    pub fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3], alpha: f32) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, c, alpha);
            }
        }
    }

    /// Text with a dark outline (so that it is read over any colour); `x`, `y` is its top left corner.
    pub fn text(&mut self, x: i32, y: i32, text: &str, scale: i32, color: [u8; 3]) {
        for (pass, (dx, dy)) in [(-1, -1), (1, -1), (-1, 1), (1, 1), (0, 0)].iter().enumerate() {
            let ink = if pass == 4 { color } else { [10, 10, 10] };
            for (i, ch) in text.chars().enumerate() {
                let Some(g) = glyph(ch) else { continue };
                for (row, line) in g.iter().enumerate() {
                    for (col, b) in line.bytes().enumerate() {
                        if b == b'#' {
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    self.put(
                                        x + (i as i32 * 6 + col as i32) * scale
                                            + sx
                                            + dx * (scale.max(1) / 2).max(1),
                                        y + row as i32 * scale + sy + dy * (scale.max(1) / 2).max(1),
                                        ink,
                                        1.0,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// A ring of the width `width` round (`cx`, `cy`) with the radius `r`.
    pub fn ring(&mut self, cx: i32, cy: i32, r: f32, width: f32, c: [u8; 3]) {
        let reach = (r + width + 1.0).ceil() as i32;
        for y in -reach..=reach {
            for x in -reach..=reach {
                let d = ((x * x + y * y) as f32).sqrt();
                if (d - r).abs() <= width / 2.0 {
                    self.put(cx + x, cy + y, c, 1.0);
                }
            }
        }
    }

    /// A filled triangle (the yellow mark of a singular place) with an outline.
    pub fn warning_mark(&mut self, cx: i32, cy: i32, size: i32) {
        let top = cy - size;
        let bottom = cy + size * 2 / 3;
        for y in top..=bottom {
            let t = (y - top) as f32 / (bottom - top).max(1) as f32;
            let half = (t * size as f32 * 0.95) as i32;
            for x in -half..=half {
                let edge = x.abs() >= half - 1 || y >= bottom - 1 || y <= top + 1;
                self.put(cx + x, y, if edge { [40, 30, 0] } else { [255, 214, 40] }, 1.0);
            }
        }
        self.text(cx - 2, cy - size / 2 + 1, "!", (size / 8).max(1), [40, 30, 0]);
    }
}

/// A mark in a picture: the place on the picture (pixels) and what it says.
pub enum Note {
    /// The smallest safety: a white ring with the text.
    MinSafety { x: i32, y: i32, text: String },
    /// A singular place: the yellow mark with the text (written for the first of them only).
    Singular { x: i32, y: i32, text: Option<String> },
}

/// The scale of the colours with its numbers at the right edge, and the marks, over a picture of the result of the analysis. `colors` are the colours of the scale from the top to the bottom (the value 1 down to 0),
/// `top` the value at the top (MPa), `plus` writes a "+" after it (the peak is in a singular place and goes above).
/// The warning that goes with a result, along the bottom of the picture: a dark band with the text wrapped to the width of the picture (the letters of the plain font have no accents, so the text of a picture is English).
pub fn draw_disclaimer(rgba: &mut [u8], w: i32, h: i32, text: &str) {
    let mut pic = Picture { rgba, w, h };
    let scale = if w >= 1500 { 2 } else { 1 };
    let per_line = ((w - 12 * scale) / (6 * scale)).max(10) as usize;
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > per_line {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    let lh = 10 * scale;
    let top = h - lines.len() as i32 * lh - 6 * scale;
    pic.rect(0, top, w, h, [10, 10, 10], 0.75);
    for (i, l) in lines.iter().enumerate() {
        pic.text(
            6 * scale,
            top + 3 * scale + i as i32 * lh,
            l,
            scale,
            [255, 214, 120],
        );
    }
}

pub fn draw_result_notes(
    rgba: &mut [u8],
    w: i32,
    h: i32,
    colors: &[[f32; 3]],
    top: f64,
    plus: bool,
    notes: &[Note],
) {
    let mut pic = Picture { rgba, w, h };
    let scale = if w >= 800 { 2 } else { 1 };
    let bar_w = 14 * scale;
    let bar_h = (h as f32 * 0.44) as i32;
    let x0 = w - 70 * scale - bar_w;
    let y0 = h / 2 - bar_h / 2;
    for y in 0..bar_h {
        let t = (y as f32 / bar_h as f32 * colors.len() as f32) as usize;
        let c = colors[t.min(colors.len() - 1)];
        pic.rect(
            x0,
            y0 + y,
            x0 + bar_w,
            y0 + y + 1,
            [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8],
            1.0,
        );
    }
    pic.rect(x0 - 1, y0 - 1, x0 + bar_w + 1, y0, [20, 20, 20], 1.0);
    pic.rect(
        x0 - 1,
        y0 + bar_h,
        x0 + bar_w + 1,
        y0 + bar_h + 1,
        [20, 20, 20],
        1.0,
    );
    let tx = x0 + bar_w + 4 * scale;
    let ink = [240, 240, 240];
    pic.text(
        tx,
        y0 - 3 * scale,
        &format!("{top:.1}{}", if plus { "+" } else { "" }),
        scale,
        ink,
    );
    pic.text(
        tx,
        y0 + bar_h / 2 - 3 * scale,
        &format!("{:.1}", top * 0.5),
        scale,
        ink,
    );
    pic.text(tx, y0 + bar_h - 4 * scale, "0", scale, ink);
    pic.text(x0 - 10 * scale, y0 - 14 * scale, "von Mises, MPa", scale, ink);
    // the places that a text must not cover: the marks and the texts written before it
    let mut taken: Vec<(i32, i32, i32, i32)> =
        vec![(x0 - 10 * scale, y0 - 16 * scale, w, y0 + bar_h + 12 * scale)];
    for n in notes {
        let (x, y) = match n {
            Note::MinSafety { x, y, .. } | Note::Singular { x, y, .. } => (*x, *y),
        };
        let r = 14 * scale;
        taken.push((x - r, y - r, x + r, y + r));
    }
    let th = 9 * scale;
    let place = |taken: &mut Vec<(i32, i32, i32, i32)>, x: i32, y: i32, tw: i32| -> (i32, i32) {
        let r = 14 * scale;
        let cands = [
            (x + r, y - r - th),
            (x + r, y + r),
            (x - r - tw, y - r - th),
            (x - r - tw, y + r),
            (x - tw / 2, y - 2 * r - th),
            (x - tw / 2, y + 2 * r),
            (x + r, y - 2 * r - th),
            (x + r, y + 2 * r),
        ];
        let mut pick = cands[0];
        // none is free: the first that is inside the picture, though it touches something
        if let Some(c) = cands
            .iter()
            .find(|c| c.0 >= 0 && c.1 >= 0 && c.0 + tw <= w && c.1 + th <= h)
        {
            pick = *c;
        }
        for c in cands {
            let rect = (c.0, c.1, c.0 + tw, c.1 + th);
            let inside = rect.0 >= 0 && rect.1 >= 0 && rect.2 <= w && rect.3 <= h;
            let free = !taken
                .iter()
                .any(|t| rect.0 < t.2 && rect.2 > t.0 && rect.1 < t.3 && rect.3 > t.1);
            if inside && free {
                pick = c;
                break;
            }
        }
        taken.push((pick.0, pick.1, pick.0 + tw, pick.1 + th));
        pick
    };
    for n in notes {
        match n {
            Note::MinSafety { x, y, text } => {
                pic.ring(*x, *y, 8.0 * scale as f32, 2.5, [255, 255, 255]);
                pic.ring(*x, *y, 10.5 * scale as f32, 1.5, [20, 20, 20]);
                let (tx, ty) = place(&mut taken, *x, *y, text_width(text, scale));
                pic.text(tx, ty, text, scale, [255, 255, 255]);
            }
            Note::Singular { x, y, text } => {
                pic.warning_mark(*x, *y, 9 * scale);
                if let Some(t) = text {
                    let (tx, ty) = place(&mut taken, *x, *y, text_width(t, scale));
                    pic.text(tx, ty, t, scale, [255, 224, 120]);
                }
            }
        }
    }
}

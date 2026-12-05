// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The picture of a result without a window (D125): the colour scale with its numbers and the marks are in it. The pixels of the scale are checked (red at the top, blue at the bottom) and the picture is saved
//! in `target/tmp/` to be looked at.

use rolidium_cli::analyze::{run_setup, stress_image_with};
use rolidium_cli::Runner;
use std::path::PathBuf;

#[test]
fn the_picture_of_the_stress_has_the_scale_and_the_marks() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut runner = Runner::new();
    let text = "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize 3\nfix face 1\nforce face 8 100 0 0\n";
    let (_, a) = run_setup(text, None, &base, &mut runner).unwrap();
    let (w, h) = (960usize, 540usize);
    let rgba = stress_image_with(&a, "iso", w as u32, h as u32, 1.0);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&out).unwrap();
    let png = rolidium_render::encode_png(&rgba, w as u32, h as u32).unwrap();
    std::fs::write(out.join("analysis-picture-no-window.png"), png).unwrap();
    // the scale: a bar of 28 pixels near the right edge, from y = h/2 - 0.22h; the top is red, the bottom blue
    let px = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        (rgba[i], rgba[i + 1], rgba[i + 2])
    };
    let bar_x = w - 70 * 2 - 14 * 2 + 14;
    let top_y = h / 2 - (h as f32 * 0.22) as usize + 6;
    let bottom_y = h / 2 + (h as f32 * 0.22) as usize - 6;
    let (r, g, b) = px(bar_x, top_y);
    println!("top of the scale: {r} {g} {b}");
    assert!(r > 200 && g < 90 && b < 90, "{r} {g} {b}");
    let (r, g, b) = px(bar_x, bottom_y);
    println!("bottom of the scale: {r} {g} {b}");
    assert!(b > 180 && r < 60, "{r} {g} {b}");
    // some white pixels of the numbers beside the bar
    let ink = (0..60)
        .flat_map(|dx| (top_y - 20..top_y + 20).map(move |y| (bar_x + 20 + dx, y)))
        .filter(|(x, y)| {
            let (r, g, b) = px(*x, *y);
            r > 220 && g > 220 && b > 220
        });
    assert!(ink.count() > 10, "no numbers by the scale");
}

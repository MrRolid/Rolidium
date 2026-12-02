// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The gradient and the shadow of the recording mode on a picture that was drawn on the side (snapshots, the sequence of pictures): only the pixels that have the colour of the
//! background change, a body is never touched, and with the effects off nothing changes.
use rolidium_render::{apply_background_effects, set_blit_params};

fn picture(bg: [u8; 3], body: [u8; 3]) -> Vec<u8> {
    // 8 x 8: the left half is background, the right half is a body
    let mut v = Vec::new();
    for _y in 0..8 {
        for x in 0..8 {
            let c = if x < 4 { bg } else { body };
            v.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    v
}

#[test]
fn the_effects_change_the_background_only_and_are_off_when_they_are_off() {
    let bg = [0.2f32, 0.21, 0.25];
    let bg8 = bg.map(|c| (c * 255.0).round() as u8);
    let body = [200u8, 120, 30];
    // off: nothing changes
    set_blit_params([0.0; 16]);
    let mut img = picture(bg8, body);
    let before = img.clone();
    apply_background_effects(&mut img, 8, 8);
    assert_eq!(img, before, "with the effects off the picture is as it was");
    // on: a lighter top, a darker bottom, a shadow in the middle
    set_blit_params([
        1.0, bg[0], bg[1], bg[2], 0.6, 0.6, 0.6, 0.5, 0.1, 0.1, 0.1, 0.0, 0.25, 0.5, 0.3, 0.3,
    ]);
    apply_background_effects(&mut img, 8, 8);
    let px = |img: &[u8], x: usize, y: usize| {
        [
            img[(y * 8 + x) * 4],
            img[(y * 8 + x) * 4 + 1],
            img[(y * 8 + x) * 4 + 2],
        ]
    };
    assert_eq!(px(&img, 6, 3), body, "a body is never touched");
    let (top, bottom) = (px(&img, 0, 0), px(&img, 0, 7));
    assert!(
        top[0] > bottom[0] + 20,
        "the gradient goes from the top colour to the bottom colour: {top:?} {bottom:?}"
    );
    assert_ne!(
        px(&img, 0, 3),
        before[(3 * 8) * 4..(3 * 8) * 4 + 3],
        "the background changed"
    );
    // the shadow: darker near its centre than the plain gradient at the same height
    let near = px(&img, 1, 4)[0] as i32;
    let far = px(&img, 3, 4)[0] as i32;
    assert!(
        near < far,
        "the shadow is darker near its centre than away from it: {near} {far}"
    );
    set_blit_params([0.0; 16]);
}

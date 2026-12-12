// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! When the graphics card has no memory for the render targets (D177), the renderer lowers the smoothing, then the resolution, and the picture is still
//! drawn. Before, a maximised window on a card with full memory got a target that was not there and every frame failed: the window stayed black.
//! The failures are simulated (`simulate_target_failures`): the creation of the targets fails as with "Out of Memory".
use rolidium_kernel::{DVec3, Solid};
use rolidium_render::{headless_device, BodyDraw, Camera, Frame, Renderer, StandardView};

fn frame(size: [u32; 2]) -> Frame {
    let mut cam = Camera::default();
    cam.set_view(StandardView::Isometric);
    cam.fit(glam::Vec3::ZERO, glam::Vec3::new(40.0, 30.0, 20.0));
    Frame {
        camera: cam,
        hover: 0,
        selected: vec![],
        body_marks: Vec::new(),
        size,
        grid: None,
        render_ids: true,
        grid_levels: None,
        scene_radius: 0.0,
        xray: false,
        xray_bodies: Vec::new(),
        xray_alpha: 0.0,
        hidden_bodies: Vec::new(),
        clip: None,
    }
}

fn setup() -> (
    rolidium_render::wgpu::Device,
    rolidium_render::wgpu::Queue,
    Renderer,
    rolidium_kernel::Mesh,
) {
    let (device, queue, info) = headless_device().expect("no graphics adapter, not even a software one");
    eprintln!("adapter: {} ({:?})", info.name, info.device_type);
    let mut r = Renderer::new(&device, rolidium_render::wgpu::TextureFormat::Rgba8Unorm);
    let mesh = Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0))
        .unwrap()
        .display_mesh()
        .unwrap();
    r.set_bodies(
        &device,
        &[BodyDraw {
            id: 1,
            mesh: &mesh,
            color: [0.7, 0.7, 0.7],
            stamp: 0,
            face_colors: &[],
        }],
    );
    (device, queue, r, mesh)
}

/// The number of different colours of a picture: a smoothed picture has the mixed colours of the edges, one without smoothing only those of the faces and
/// of the background.
/// Whether the device may smooth with 2 samples (only 1 and 4 are promised): then going down takes one step more.
fn has_two(device: &rolidium_render::wgpu::Device) -> bool {
    device
        .features()
        .contains(rolidium_render::wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
}

fn colours(rgba: &[u8]) -> usize {
    let mut all: Vec<[u8; 4]> = rgba.as_chunks::<4>().0.to_vec();
    all.sort_unstable();
    all.dedup();
    all.len()
}

/// Pixels that are not the colour of the corner (the background): the body is drawn.
fn body_pixels(rgba: &[u8]) -> usize {
    let px = rgba.as_chunks::<4>().0;
    px.iter().filter(|c| **c != px[0]).count()
}

#[test]
fn without_memory_for_the_smoothing_the_picture_is_drawn_without_it() {
    let (device, queue, mut r, _mesh) = setup();
    let size = [240, 180];
    let smooth = r.render_to_rgba(&device, &queue, &frame(size)).unwrap();
    assert_eq!(r.quality(), (4, 1.0, false));
    assert!(r.take_notices().is_empty());

    // the next target (another size, as when the window is maximised) does not fit with smoothing: 4x (and 2x where the card has it) fail, the
    // picture is drawn without smoothing
    let two = has_two(&device);
    let mut r2 = r;
    r2.simulate_target_failures = if two { 2 } else { 1 };
    let size2 = [241, 180];
    let plain = r2.render_to_rgba(&device, &queue, &frame(size2)).unwrap();
    assert_eq!(r2.quality(), (1, 1.0, true), "no smoothing, full resolution");
    let n = r2.take_notices();
    if two {
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!((n[0].from, n[0].to), ((4, 1.0), Some((2, 1.0))));
        assert_eq!((n[1].from, n[1].to), ((2, 1.0), Some((1, 1.0))));
    } else {
        assert_eq!(n.len(), 1, "{n:?}");
        assert_eq!((n[0].from, n[0].to), ((4, 1.0), Some((1, 1.0))));
    }
    assert!(n[0].error.contains("Out of Memory"));
    assert_eq!(plain.len(), (size2[0] * size2[1] * 4) as usize);
    let (a, b) = (body_pixels(&smooth), body_pixels(&plain));
    assert!(
        b > 1000 && (a as f64 - b as f64).abs() < 0.05 * a as f64,
        "the body is drawn: {a} and {b} pixels"
    );
    assert!(
        colours(&plain) < colours(&smooth),
        "without smoothing the edges have no mixed colours: {} against {}",
        colours(&plain),
        colours(&smooth)
    );
    // the same frame again: no new target, no new notice
    r2.render_to_rgba(&device, &queue, &frame(size2)).unwrap();
    assert!(r2.take_notices().is_empty());

    // Settings ask for the full quality again: it is tried again and fits now
    r2.set_quality(4, 1.0);
    let again = r2.render_to_rgba(&device, &queue, &frame(size2)).unwrap();
    assert_eq!(r2.quality(), (4, 1.0, false));
    assert!(colours(&again) > colours(&plain));
}

#[test]
fn when_nothing_fits_the_view_stays_empty_without_an_error_in_every_frame_and_the_next_size_is_tried() {
    let (device, queue, mut r, _mesh) = setup();
    // 4x, 2x (where the card has it), none at 100 %, at 75 % and at 50 %: all fail
    let steps = if has_two(&device) { 5 } else { 4 };
    r.simulate_target_failures = steps;
    assert!(r.render_to_rgba(&device, &queue, &frame([200, 150])).is_err());
    let n = r.take_notices();
    assert_eq!(n.len(), steps as usize);
    assert_eq!(n.last().unwrap().to, None, "nothing smaller fits");
    // the same size is not tried in every frame
    assert!(r.render_to_rgba(&device, &queue, &frame([200, 150])).is_err());
    assert!(r.take_notices().is_empty());
    // another size: the lowest quality fits, the picture is half the resolution of the view and is still drawn
    let rgba = r.render_to_rgba(&device, &queue, &frame([210, 150])).unwrap();
    assert_eq!(r.quality(), (1, 0.5, true));
    assert_eq!(
        rgba.len(),
        (105 * 75 * 4) as usize,
        "the picture of half the resolution"
    );
    assert!(body_pixels(&rgba) > 300);
}

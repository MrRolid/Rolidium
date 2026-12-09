// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Where a wing profile lies: NACA 2412 at the angle 0 has its nose at the place it is put, the chord along +X of the sketch and the camber toward +Y of the sketch; on the planes XY,
//! XZ and YZ that is world X/Y, X/Z and Y/Z. With the angle 90 the chord runs along +Y. A picture of the pulled profile on each plane, seen from the side that shows the sketch as it
//! is drawn (from +z, -y and +x), is saved for a look (ROLIDIUM_NACA_SHOTS, or target/naca-shots).

use glam::{DVec2, DVec3};
use rolidium_cli::curves_cmd::{naca_entities, Naca4};
use rolidium_cli::Runner;
use rolidium_doc::rolidium_sketch::{Entity, PlaneDef};
use rolidium_render::StandardView;

/// The points of the outline (the ends and middles of its arcs and lines).
fn points(es: &[Entity]) -> Vec<DVec2> {
    let mut out = Vec::new();
    for e in es {
        match *e {
            Entity::Line { a, b } => out.extend([a, b]),
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                for k in 0..=8 {
                    out.push(center + DVec2::from_angle(start + sweep * k as f64 / 8.0) * radius);
                }
            }
            _ => {}
        }
    }
    out
}

/// The nose, the trailing edge and the middle of the outline between its upper and lower side at `x` (the chord along +X).
fn read(pts: &[DVec2], x: f64) -> (DVec2, DVec2, f64, f64) {
    let nose = *pts.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let tail = *pts.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let near: Vec<f64> = pts
        .iter()
        .filter(|p| (p.x - x).abs() < 2.0)
        .map(|p| p.y)
        .collect();
    let (lo, hi) = (
        near.iter().cloned().fold(f64::MAX, f64::min),
        near.iter().cloned().fold(f64::MIN, f64::max),
    );
    (nose, tail, lo, hi)
}

#[test]
fn naca_2412_at_angle_0_has_its_nose_at_the_place_the_chord_along_x_and_the_camber_up() {
    let n = Naca4::from_code("2412").unwrap();
    let at = DVec2::new(10.0, 5.0);
    let es = naca_entities(&n, 100.0, 40, at, 0.0).unwrap();
    let pts = points(&es);
    let (nose, tail, lo, hi) = read(&pts, at.x + 40.0);
    // the nose of a profile with a camber reaches a hair in front of the start of the chord (the thickness stands on the sloped mean line)
    assert!(nose.distance(at) < 0.3, "the nose at {nose}, not at {at}");
    assert!(
        (tail.x - (at.x + 100.0)).abs() < 0.05 && (tail.y - at.y).abs() < 0.05,
        "the trailing edge at {tail}"
    );
    // at 40 % of the chord the mean line is 2 % of the chord above the chord, the thickness there is about 11.6 %
    let mid = 0.5 * (lo + hi) - at.y;
    assert!(
        (mid - 2.0).abs() < 0.1,
        "the camber at 40 %: {mid} (lower {lo}, upper {hi})"
    );
    assert!(hi - at.y > 7.0 && lo - at.y < -3.8, "upper {hi}, lower {lo}");
    // the angle 90: the chord along +Y, the camber toward -X (to the left of the chord, as +Y is to the left of +X)
    let es = naca_entities(&n, 100.0, 40, DVec2::ZERO, 90.0).unwrap();
    let pts: Vec<DVec2> = points(&es).iter().map(|p| DVec2::new(p.y, -p.x)).collect();
    let (nose, tail, lo, hi) = read(&pts, 40.0);
    assert!(
        nose.length() < 0.3 && (tail - DVec2::new(100.0, 0.0)).length() < 0.05,
        "turned: nose {nose}, tail {tail}"
    );
    assert!(
        (0.5 * (lo + hi) - 2.0).abs() < 0.1,
        "turned: the camber {lo} {hi}"
    );
}

#[test]
fn naca_2412_on_the_planes_xy_xz_and_yz() {
    let dir = std::env::var_os("ROLIDIUM_NACA_SHOTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/naca-shots")
        });
    std::fs::create_dir_all(&dir).unwrap();
    // the plane, its world axes of the chord and of the camber, the view that shows it as drawn
    let planes = [
        ("xy", PlaneDef::base(), DVec3::X, DVec3::Y, StandardView::Top),
        ("xz", PlaneDef::xz(), DVec3::X, DVec3::Z, StandardView::Front),
        ("yz", PlaneDef::yz(), DVec3::Y, DVec3::Z, StandardView::Right),
    ];
    for (name, plane, chord, up, view) in planes {
        assert!(
            (plane.x_dir - chord).length() < 1e-12 && (plane.y_dir() - up).length() < 1e-12,
            "{name}: the axes of the sketch"
        );
        let mut r = Runner::new();
        r.run_script(&format!(
            "sketch {name} 0\nnaca code 2412 chord 100\npull-region 0 8"
        ))
        .unwrap();
        let b = r.doc.bodies().last().unwrap().solid.bounding_box().unwrap();
        let (lo, hi) = (b.0, b.1);
        // the nose at the origin, the trailing edge at +100 along the chord, the profile mostly on the side of the camber
        assert!(
            lo.dot(chord).abs() < 0.3 && (hi.dot(chord) - 100.0).abs() < 0.05,
            "{name}: along the chord {lo} {hi}"
        );
        assert!(
            hi.dot(up) > 1.5 * -lo.dot(up) && hi.dot(up) > 7.5,
            "{name}: the camber is toward {up}: {lo} {hi}"
        );
        r.render_png(&dir.join(format!("naca-2412-{name}.png")), 800, 500, view)
            .unwrap();
    }
}

/// A profile sketched on each side face of a block (as the window starts a sketch on a face): seen from outside with Z up, as the view shows the sketch when it faces it, the nose is on the
/// left, the chord runs to the right and the camber is up (+Z). Up to 0.5.0-rc.2 a sketch on a face looking toward +Y or -X had the world X or Y as its x axis and stood on its head.
#[test]
fn naca_2412_on_every_side_face_reads_as_drawn() {
    // the face, its outward normal, the world direction that is to the right of it seen from outside with Z up
    let faces = [
        ("-y", DVec3::NEG_Y, DVec3::X),
        ("+x", DVec3::X, DVec3::Y),
        ("+y", DVec3::Y, DVec3::NEG_X),
        ("-x", DVec3::NEG_X, DVec3::NEG_Y),
    ];
    for (sel, n, right) in faces {
        let mut r = Runner::new();
        r.run_script(&format!(
            "box 300 300 300\nsketch {sel}\nnaca code 2412 chord 100"
        ))
        .unwrap();
        let sk = r.doc.sketches().last().unwrap();
        let plane = sk.plane;
        assert!(
            (plane.normal - n).length() < 1e-9,
            "{sel}: normal {}",
            plane.normal
        );
        assert!(
            (plane.x_dir - right).length() < 1e-9 && (plane.y_dir() - DVec3::Z).length() < 1e-9,
            "{sel}: axes {plane:?}"
        );
        let es: Vec<Entity> = sk.sketch.entities().iter().map(|(_, e)| *e).collect();
        let world: Vec<DVec3> = points(&es).iter().map(|p| plane.to_3d(*p)).collect();
        let along = |p: &DVec3| (*p - plane.origin).dot(right);
        let nose = world
            .iter()
            .cloned()
            .min_by(|a, b| along(a).total_cmp(&along(b)))
            .unwrap();
        let tail = world
            .iter()
            .cloned()
            .max_by(|a, b| along(a).total_cmp(&along(b)))
            .unwrap();
        let (lo, hi) = world
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)));
        assert!(
            (along(&tail) - along(&nose) - 100.0).abs() < 0.3,
            "{sel}: chord {nose} {tail}"
        );
        assert!(
            (nose - plane.origin).length() < 0.3,
            "{sel}: the nose at {nose}, the sketch origin {}",
            plane.origin
        );
        assert!(
            hi - plane.origin.z > 7.5 && lo - plane.origin.z > -4.5,
            "{sel}: the camber is up: {lo} .. {hi}"
        );
    }
}

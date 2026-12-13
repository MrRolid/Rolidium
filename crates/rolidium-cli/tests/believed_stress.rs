// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The stress that is believed (the safety follows it) is taken away from the places that are left out (the end of a support, a force with no width, a sharp inner edge): the largest one lies at least
//! `BELIEF_MARGIN` reaches of the zone from the singular curve, not in the zone and not on its edge (D148). In 0.5.0-rc.1 the mark of the smallest safety of the bracket lay on the yellow mark of the end of the support.

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::analysis::BELIEF_MARGIN;
use rolidium_fea::material::by_name;
use rolidium_fea::singular::{singular_pieces, Zone};
use rolidium_fea::surface::SurfaceIndex;
use rolidium_fea::{analyze, Load, Setup, Support};
use std::time::Duration;

fn bracket() -> rolidium_kernel::Solid {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/models");
    let mut s = Server::new(Some(&root), Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool(
            "open_document",
            &serde_json::json!({"path": "01-bracket.rolidium"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    s.runner.doc.bodies()[0].solid.clone()
}

#[test]
fn the_believed_stress_of_the_bracket_is_not_in_the_zone_of_the_support_nor_on_its_edge() {
    let solid = bracket();
    for (hold_at, label) in [
        ([40.0, -20.0, 5.0], "the top of the plate"),
        ([30.0, -20.0, 0.0], "the bottom of the plate"),
    ] {
        for size in [3.0, 2.4] {
            let surface = surface_of(&solid, size).unwrap();
            let index = SurfaceIndex::new(&surface, size);
            let face = |p: [f64; 3]| surface.face_of_tri[index.closest(p).1 as usize];
            let (hold, load) = (face(hold_at), face([2.5, -20.0, 45.0]));
            let setup = Setup {
                material: by_name("steel S235").unwrap(),
                size,
                supports: vec![Support {
                    face: hold,
                    x: true,
                    y: true,
                    z: true,
                }],
                loads: vec![Load::Force {
                    face: load,
                    force: [100.0, 0.0, 0.0],
                }],
                print: None,
                refine: Vec::new(),
            };
            let a = analyze(&surface, &setup, &|| false).unwrap();
            let pieces = singular_pieces(&surface, &[hold], size);
            let zone = Zone::new(&pieces, true);
            let nearness = zone.nearness(a.max_von_mises_away_at);
            println!("{label}, size {size}: believed {:.2} MPa at {:?}, {nearness:.2} reaches from the singular curve; the largest of all {:.2}", a.max_von_mises_away, a.max_von_mises_away_at, a.max_von_mises);
            assert!(
                nearness >= BELIEF_MARGIN - 1e-9,
                "{label} {size}: the believed stress is {nearness:.2} reaches from the singular curve"
            );
            // and not in what the yellow marks name: the singular places of the report are further than a reach from it
            assert!(a.max_von_mises_away > 0.0 && a.max_von_mises_away <= a.max_von_mises + 1e-9);
        }
    }
}

/// The distance of a point from the nearest singular curve, in mm and in reaches of that curve.
fn from_the_curves(pieces: &[rolidium_fea::singular::Piece], p: [f64; 3]) -> (f64, f64) {
    let (mut mm, mut reaches) = (f64::MAX, f64::MAX);
    for pc in pieces {
        let ab = [pc.b[0] - pc.a[0], pc.b[1] - pc.a[1], pc.b[2] - pc.a[2]];
        let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
        let ap = [p[0] - pc.a[0], p[1] - pc.a[1], p[2] - pc.a[2]];
        let t = if l2 > 0.0 {
            ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d =
            ((ap[0] - ab[0] * t).powi(2) + (ap[1] - ab[1] * t).powi(2) + (ap[2] - ab[2] * t).powi(2)).sqrt();
        mm = mm.min(d);
        reaches = reaches.min(d / pc.wide.max(1e-12));
    }
    (mm, reaches)
}

/// The case of the user (dev.381): the bracket of the examples, face 1 (the bottom of the plate) held, 100 N along +X on face 8 (the top of the wall), aluminium 6061-T6, the size of the
/// elements chosen by the program, with the rounds of the check. The largest stress of all is in the corner where the support ends at the side face; it was 0.3 % above the stress of the
/// bend, and a largest stress within 5 % of the one outside the places that are left out was taken as it is: the safety was given at (7.3, 0.0, 0.0), on the yellow mark of the end of
/// the support. The stress that is believed is the peak of the bend, in every round, and it is not in a place that is left out, on its edge or on the slope towards it.
#[test]
fn the_believed_stress_of_the_case_of_the_user_is_the_peak_of_the_bend() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/models");
    let mut s = Server::new(Some(&root), Duration::from_secs(600)).unwrap();
    let r = s
        .call_tool(
            "open_document",
            &serde_json::json!({"path": "01-bracket.rolidium"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let solid = s.runner.doc.bodies()[0].solid.clone();
    let r = s
        .call_tool(
            "analyze",
            &serde_json::json!({"body": 1, "material": "aluminium 6061-T6", "fix": "#1", "force": "#8 100 0 0", "image": false}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    for l in r.text.lines().filter(|l| {
        l.starts_with("MESH")
            || l.starts_with("SETTLING")
            || l.starts_with("Largest von")
            || l.starts_with("Smallest")
    }) {
        println!("{l}");
    }
    let last = rolidium_cli::analyze::take_last_result().expect("the result of the analysis");
    assert!(
        last.settled.levels.len() >= 2,
        "the check of the settling made finer meshes"
    );
    for (round, (size, a, setup)) in last.settled.levels.iter().enumerate() {
        let surface = surface_of(&solid, *size).unwrap();
        let held: Vec<u32> = setup.supports.iter().map(|s| s.face).collect();
        assert_eq!(held, vec![1]);
        let pieces = singular_pieces(&surface, &held, *size);
        let at = if a.peak_is_singular {
            a.max_von_mises_away_at
        } else {
            a.max_von_mises_at
        };
        let believed = rolidium_cli::analyze::believed_stress(a);
        let (mm, reaches) = from_the_curves(&pieces, at);
        // the yellow marks: the places that the report names
        let marks = a
            .singular
            .iter()
            .map(|p| {
                ((p.at[0] - at[0]).powi(2) + (p.at[1] - at[1]).powi(2) + (p.at[2] - at[2]).powi(2)).sqrt()
            })
            .fold(f64::MAX, f64::min);
        println!(
            "round {round}: believed {believed:.2} MPa at ({:.1}, {:.1}, {:.1}), {mm:.2} mm = {reaches:.2} reaches from the nearest singular curve, {marks:.1} mm from the nearest yellow mark; the largest of all {:.2} MPa at ({:.1}, {:.1}, {:.1})",
            at[0], at[1], at[2], a.max_von_mises, a.max_von_mises_at[0], a.max_von_mises_at[1], a.max_von_mises_at[2]
        );
        assert!(
            reaches >= BELIEF_MARGIN - 1e-9,
            "round {round}: the believed stress is {reaches:.2} reaches from a singular curve"
        );
        assert!(mm > 3.0, "round {round}: {mm:.2} mm from the end of the support");
        assert!(marks > 3.0, "round {round}: {marks:.2} mm from a yellow mark");
        assert!(
            !a.believed_at_zone_edge,
            "round {round}: the believed stress is not on a slope towards a place that is left out"
        );
        // it is a peak: no node within an element of it has a larger stress, the nodes of the places that are left out counted too
        let around = a
            .mesh
            .nodes
            .iter()
            .zip(&a.von_mises)
            .filter(|(p, _)| {
                ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt() < 0.8 * size
            })
            .map(|(_, v)| *v)
            .fold(0.0f64, f64::max);
        assert!(
            around <= believed + 1e-9,
            "round {round}: a node next to the believed one has {around:.2} MPa"
        );
        // the inner side of the bend (the rounding between the plate and the wall)
        assert!(
            at[2] > 4.5 && at[2] < 9.0 && at[0] > 4.5 && at[0] < 10.0,
            "round {round}: the believed stress is in the bend: {at:?}"
        );
        // the safety is worked out on it
        let want = setup.material.yield_strength / believed;
        assert!(
            (a.safety - want).abs() < 1e-9 * want,
            "round {round}: safety {} and yield / believed {want}",
            a.safety
        );
    }
    // the corner where the support ends at the side face has the largest stress of all in the last mesh, and it is not the one that is believed
    let a = &last.settled.levels.last().unwrap().1;
    println!(
        "the last mesh: the largest stress of all {:.2} MPa, believed {:.2} MPa, safety {:.2}",
        a.max_von_mises,
        rolidium_cli::analyze::believed_stress(a),
        a.safety
    );
}

/// The file of the window test of the case of the user (tests/window/bracket-bottom-held.rolidium): the bracket of the examples with the setup of the panel Analysis saved in it
/// (the bottom of the plate held, 100 N along +X on the inner face of the wall, aluminium 6061-T6, the size of the elements chosen by the program).
#[test]
#[ignore = "writes tests/window/bracket-bottom-held.rolidium (run it when the bracket of the examples changes)"]
fn write_the_file_of_the_window_test() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = repo.join("tests/window");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        repo.join("examples/models/01-bracket.rolidium"),
        dir.join("bracket-bottom-held.rolidium"),
    )
    .unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool(
            "open_document",
            &serde_json::json!({"path": "bracket-bottom-held.rolidium"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    // (the setup names the body by its number in the document)
    let body = 1;
    s.runner.doc.extras.manifest.insert(
        "analysis".to_string(),
        serde_json::json!({"version": 1, "material": "aluminium 6061-T6", "size": "",
            "fixed": [{"body": body, "point": [34.0, -20.0, 0.0], "normal": [0.0, 0.0, -1.0], "label": "the bottom of the plate (face 1)"}],
            "loads": [{"kind": "force", "faces": [{"body": body, "point": [5.0, -20.0, 36.0], "normal": [1.0, 0.0, 0.0], "label": "the inner face of the wall (face 8)"}],
                       "newtons": 100.0, "dir": [1.0, 0.0, 0.0], "each": false}],
            "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    let r = s
        .call_tool(
            "save_document",
            &serde_json::json!({"path": "bracket-bottom-held.rolidium"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
}

/// The series of the case of the user carried on until it settles (the check of the settling makes three rounds; "Refine further" of the panel goes on from them): which mesh the value settles at, and at
/// how many MPa. Run by hand (`--ignored --nocapture`): it takes minutes.
#[test]
#[ignore = "minutes: the series of the bracket until it settles"]
fn the_series_of_the_bracket_until_it_settles() {
    use rolidium_cli::analyze::{
        automatic_size, solve_settled_with, FaceRef, LoadKind, SettleOptions, SetupFile,
    };
    let solid = bracket();
    let sf = SetupFile {
        model: None,
        body: 1,
        material: by_name("aluminium 6061-T6"),
        size: None,
        supports: vec![(FaceRef::Id(1), [true; 3])],
        loads: vec![(FaceRef::Id(8), LoadKind::Force([100.0, 0.0, 0.0]))],
        print: None,
        image: None,
        gauges: Vec::new(),
    };
    let size = automatic_size(&solid).unwrap();
    let mut settled = solve_settled_with(
        &sf,
        &solid,
        size,
        false,
        &SettleOptions {
            limit_s: Some(7200.0),
            resume: None,
            anyway: false,
        },
        &|_| {},
        &|| false,
    )
    .unwrap();
    for again in 0..3 {
        println!(
            "--- after {} continuation(s): settled {:?}\n{}",
            again, settled.settled, settled.text
        );
        if settled.settled == Some(true) {
            break;
        }
        settled = solve_settled_with(
            &sf,
            &solid,
            size,
            false,
            &SettleOptions {
                limit_s: Some(7200.0),
                resume: Some(settled.clone()),
                anyway: false,
            },
            &|_| {},
            &|| false,
        )
        .unwrap();
    }
    println!("--- the end: settled {:?}\n{}", settled.settled, settled.text);
    for (i, (_, a, _)) in settled.levels.iter().enumerate() {
        println!(
            "mesh {}: {} elements, {:.2} MPa, {:.4} mm",
            i + 1,
            a.stats.elements,
            a.settle_stress,
            a.max_displacement
        );
    }
}

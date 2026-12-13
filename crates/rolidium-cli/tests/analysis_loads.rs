// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The loads of the strength analysis against solutions that can be worked out by hand: a cantilever under an even pressure (the deflection q L^4 / 8 E I), a cantilever with a force on the edge of its
//! end (F L^3 / 3 E I, the force spread over a width that the mesh can show, and a force with no width that is left out of the stress that is believed), and the safety of a printed part across the layers
//! (a bar pulled along the axis of printing: the strength across the layers over the stress; a bar pulled along the layers: the joints between them do not carry it).

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::material::by_name;
use rolidium_fea::surface::SurfaceIndex;
use rolidium_fea::{analyze, Analysis, Load, PrintSetup, Setup, Support};
use serde_json::json;
use std::time::Duration;

fn bar(l: f64, w: f64, h: f64) -> rolidium_kernel::Solid {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool("add_box", &json!({"x": l, "y": w, "z": h, "name": "Bar"}))
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    s.runner.doc.bodies()[0].solid.clone()
}

fn face_near(surface: &rolidium_fea::SurfaceMesh, index: &SurfaceIndex, p: [f64; 3]) -> u32 {
    surface.face_of_tri[index.closest(p).1 as usize]
}

/// The face that is nearest to a point, and the loads that are made of the faces.
type FaceAt<'a> = &'a dyn Fn([f64; 3]) -> u32;
type MakeLoads<'a> = &'a dyn Fn(FaceAt) -> Vec<Load>;

/// The bar 100 x 10 x 10 mm of steel held at x = 0, with the loads that `make` gives (it knows the faces).
fn cantilever(size: f64, make: MakeLoads, print: Option<PrintSetup>) -> Analysis {
    let solid = bar(100.0, 10.0, 10.0);
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let at = |p: [f64; 3]| face_near(&surface, &index, p);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: at([0.0, 5.0, 5.0]),
            x: true,
            y: true,
            z: true,
        }],
        loads: make(&at),
        print,
        refine: Vec::new(),
    };
    analyze(&surface, &setup, &|| false).unwrap()
}

// E = 210000 MPa, I = 10 * 10^3 / 12
const EI: f64 = 210_000.0 * 10.0 * 1000.0 / 12.0;

#[test]
fn the_cantilever_under_an_even_pressure_bends_as_q_l4_over_8ei() {
    // 1 MPa on the top (10 mm wide): q = 10 N/mm; the shear adds q L^2 / (2 k G A), about 1 %
    let q = 10.0;
    let beam = q * 100f64.powi(4) / (8.0 * EI);
    let shear = q * 100.0 * 100.0 / (2.0 * (5.0 / 6.0) * (210_000.0 / 2.6) * 100.0);
    let want = beam + shear;
    for size in [4.0, 2.5] {
        let a = cantilever(
            size,
            &|at| {
                vec![Load::Pressure {
                    face: at([50.0, 5.0, 10.0]),
                    pressure: 1.0,
                }]
            },
            None,
        );
        let err = (a.max_displacement - want) / want * 100.0;
        println!(
            "pressure on the top, elements {size} mm: {:.4} mm, by hand {want:.4} mm, {err:+.2} %",
            a.max_displacement
        );
        if size == 2.5 {
            assert!(err.abs() < 3.0, "{err} %");
        }
    }
}

#[test]
fn a_force_on_the_edge_of_the_end_with_a_width_bends_as_f_l3_over_3ei() {
    let want = 100.0 * 100f64.powi(3) / (3.0 * EI);
    let edge = vec![[100.0, 0.0, 10.0], [100.0, 10.0, 10.0]];
    let a = cantilever(
        2.5,
        &|_| {
            vec![Load::ForceNear {
                curve: edge.clone(),
                force: [0.0, 0.0, -100.0],
                width: 5.0,
            }]
        },
        None,
    );
    let err = (a.max_displacement - want) / want * 100.0;
    println!(
        "force on the edge, width 5 mm: {:.4} mm, by hand {want:.4} mm, {err:+.2} %; forces {:?} {:?}",
        a.max_displacement, a.applied, a.reaction
    );
    assert!(err.abs() < 4.0, "{err} %");
    assert!((a.applied[2] + 100.0).abs() < 1e-6);
    // a width that the mesh can show: the place is not left out, and no warning about it
    assert!(a
        .singular
        .iter()
        .all(|p| p.kind != rolidium_fea::singular::Kind::ConcentratedForce));
}

#[test]
fn a_force_at_a_point_with_no_width_is_left_out_of_the_stress_that_is_believed_and_says_so() {
    let a = cantilever(
        2.5,
        &|_| {
            vec![Load::ForceNear {
                curve: vec![[100.0, 5.0, 10.0]],
                force: [0.0, 0.0, -100.0],
                width: 0.0,
            }]
        },
        None,
    );
    println!(
        "force at a point: peak {:.1} MPa, believed {:.1} MPa, singular {:?}",
        a.max_von_mises,
        a.max_von_mises_away,
        a.singular.iter().map(|p| (p.kind, p.stress)).collect::<Vec<_>>()
    );
    assert!(a
        .singular
        .iter()
        .any(|p| p.kind == rolidium_fea::singular::Kind::ConcentratedForce));
    assert!(
        a.warnings.iter().any(|w| w.contains("no width")),
        "{:?}",
        a.warnings
    );
    // the stress that is believed is that of the beam, not the peak under the force
    assert!(a.max_von_mises_away <= a.max_von_mises);
    // the deflection is still that of the beam
    let want = 100.0 * 100f64.powi(3) / (3.0 * EI);
    assert!(
        (a.max_displacement - want).abs() / want < 0.06,
        "{}",
        a.max_displacement
    );
}

/// A bar 10 x 10 x 40 mm pulled along z with 10 MPa (1000 N on the top), held at the bottom.
fn pulled(print_axis: [f64; 3]) -> Analysis {
    let solid = bar(10.0, 10.0, 40.0);
    let size = 3.0;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let at = |p: [f64; 3]| face_near(&surface, &index, p);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: at([5.0, 5.0, 0.0]),
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![Load::Force {
            face: at([5.0, 5.0, 40.0]),
            force: [0.0, 0.0, 1000.0],
        }],
        print: Some(PrintSetup {
            axis: print_axis,
            factor: 0.5,
        }),
        refine: Vec::new(),
    };
    analyze(&surface, &setup, &|| false).unwrap()
}

#[test]
fn a_printed_bar_pulled_across_its_layers_is_as_safe_as_half_of_the_strength_over_the_stress() {
    let a = pulled([0.0, 0.0, 1.0]);
    let across = a
        .safety_across_layers
        .expect("the bar is pulled across the layers");
    let along = a.safety;
    println!("printed upwards in z, pulled along z: along {along:.2}, across {across:.2}");
    // the stress is 10 MPa: the strength across the layers is half of the yield, the safety across is half of the safety along
    assert!(
        (across / along - 0.5).abs() < 0.03,
        "across {across}, along {along}"
    );
}

#[test]
fn a_printed_bar_pulled_along_its_layers_is_not_pulled_across_them() {
    let a = pulled([1.0, 0.0, 0.0]);
    println!(
        "printed upwards in x, pulled along z: along {:.2}, across {:?}",
        a.safety, a.safety_across_layers
    );
    // nothing pulls across the layers (the joints see the stress of the Poisson contraction held back by the support at most: the strength along the layers decides)
    assert!(
        a.safety_across_layers.is_none_or(|s| s > a.safety),
        "{:?}",
        a.safety_across_layers
    );
}

/// A body lofted through three round sections (50 mm long, round, smooth): the sides are one curved face of the kind that the kernel calls other (D125).
fn lofted() -> rolidium_kernel::Solid {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool(
            "loft_sections",
            &json!({"axis":"x","sections":[
                {"at":0,"points":[0,5,5,0,0,-5,-5,0]},
                {"at":50,"points":[0,10,10,0,0,-10,-10,0]},
                {"at":100,"points":[0,4,4,0,0,-4,-4,0]}]}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    s.runner.doc.bodies()[0].solid.clone()
}

fn lofted_analysis(held: [f64; 3], loaded: [f64; 3], pressure: bool) -> Analysis {
    let solid = lofted();
    let size = 3.0;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let at = |p: [f64; 3]| face_near(&surface, &index, p);
    let (fh, fl) = (at(held), at(loaded));
    println!("held face {fh}, loaded face {fl}");
    assert_ne!(fh, fl);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: fh,
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![if pressure {
            Load::Pressure {
                face: fl,
                pressure: 1.0,
            }
        } else {
            Load::Force {
                face: fl,
                force: [0.0, 0.0, -100.0],
            }
        }],
        print: None,
        refine: Vec::new(),
    };
    analyze(&surface, &setup, &|| false).unwrap()
}

#[test]
fn a_support_on_a_curved_face_of_a_loft_holds_the_body_and_a_force_on_a_curved_face_is_carried() {
    // the sides held, the end pressed
    let a = lofted_analysis([75.0, 0.0, 6.5], [100.0, 0.0, 0.0], true);
    println!(
        "sides held, end pressed: reaction {:?} applied {:?}, movement {:.5} mm",
        a.reaction, a.applied, a.max_displacement
    );
    assert!((a.reaction[0] + a.applied[0]).abs() < 1e-3 * a.applied[0].abs().max(1.0));
    assert!(a.applied[0].abs() > 10.0);
    // the end held, the force on the curved side
    let b = lofted_analysis([0.0, 0.0, 0.0], [75.0, 0.0, 6.5], false);
    println!(
        "end held, force on the side: reaction {:?} applied {:?}, movement {:.5} mm",
        b.reaction, b.applied, b.max_displacement
    );
    assert!((b.applied[2] + 100.0).abs() < 1e-6);
    assert!((b.reaction[2] - 100.0).abs() < 0.1);
}

/// A plate 200 x 30 x 6 mm with 30 through holes of 3 mm in a row (D125): the walls of the holes are 30 faces (or more: the kernel may split a wall in two) of the same kind, axis and radius.
fn plate_with_holes() -> rolidium_kernel::Solid {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool(
            "add_box",
            &json!({"x": 200.0, "y": 30.0, "z": 6.0, "name": "Plate"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let points: Vec<f64> = (0..30).flat_map(|i| [10.0 + 6.0 * i as f64, 15.0, 6.0]).collect();
    let r = s
        .call_tool(
            "add_hole",
            &json!({"points": points, "diameter": 3.0, "through": true}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    s.runner.doc.bodies()[0].solid.clone()
}

#[test]
fn one_force_on_thirty_faces_is_one_force_shared_by_their_areas_and_the_reactions_equal_it() {
    use rolidium_cli::analyze::{parse_setup, solve_settled};
    let solid = plate_with_holes();
    let size = 4.0;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    // a point on the wall of the first hole (radius 1.5 mm, the centre at x = 10, y = 15)
    let wall = face_near(&surface, &index, [11.5, 15.0, 3.0]);
    let like = rolidium_cli::analyze::faces_like(&solid, surface.face_ids(), wall);
    println!(
        "the wall of the first hole is the face {wall}; {} faces are like it",
        like.len()
    );
    assert!(like.len() >= 30, "{}", like.len());
    let run = |text: &str| {
        let sf = parse_setup(text).unwrap();
        let r = solve_settled(&sf, &solid, size, true, &|_| {}, &|| false).unwrap();
        r.levels.into_iter().last().unwrap().1
    };
    let head = "material steel S235\nsize 4\nfix face near 0 15 3\n";
    // 300 N in all: the reaction is 300 N, not 30 times as much
    let total = run(&format!("{head}force faces like face {wall} 0 0 -300\n"));
    println!(
        "one force of 300 N on {} faces: applied {:?}, reaction {:?}",
        like.len(),
        total.applied,
        total.reaction
    );
    assert!((total.applied[2] + 300.0).abs() < 1e-6, "{:?}", total.applied);
    assert!((total.reaction[2] - 300.0).abs() < 0.5, "{:?}", total.reaction);
    // `each`: 300 N on every face
    let each = run(&format!("{head}force faces like face {wall} 0 0 -300 each\n"));
    println!(
        "300 N on each of the faces: applied {:?}, reaction {:?}",
        each.applied, each.reaction
    );
    assert!(
        (each.applied[2] + 300.0 * like.len() as f64).abs() < 1e-3,
        "{:?}",
        each.applied
    );
    assert!((each.reaction[2] - 300.0 * like.len() as f64).abs() < 1.0);
}

/// The cantilever 100 x 10 x 10 of steel with the total force `f` (down) along the span on the top: the tip deflection that Euler and Bernoulli give for the distribution `w(x)` (the point load P at s gives
/// P s^2 (3 L - s) / 6 E I at the tip, summed over the distribution), and the strain of a gauge near the root.
fn span_cantilever(shape: rolidium_fea::SpanShape) -> (Analysis, Setup) {
    let solid = bar(100.0, 10.0, 10.0);
    let size = 2.5;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let at = |p: [f64; 3]| face_near(&surface, &index, p);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: at([0.0, 5.0, 5.0]),
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![Load::Span {
            faces: vec![at([50.0, 5.0, 10.0])],
            axis: 0,
            shape,
            force: [0.0, 0.0, -1000.0],
        }],
        print: None,
        refine: Vec::new(),
    };
    (analyze(&surface, &setup, &|| false).unwrap(), setup)
}

/// The tip deflection of the cantilever under the load `1000 N * w(s) / integral of w`, by the integral of the deflections of the point loads.
fn beam_tip(w: &dyn Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let ds = 100.0 / n as f64;
    let total: f64 = (0..n).map(|i| w((i as f64 + 0.5) * ds) * ds).sum();
    (0..n)
        .map(|i| {
            let s = (i as f64 + 0.5) * ds;
            1000.0 * w(s) * ds / total * s * s * (3.0 * 100.0 - s) / (6.0 * EI)
        })
        .sum()
}

#[test]
fn a_load_along_the_span_bends_the_cantilever_as_the_beam_theory_says() {
    use rolidium_fea::SpanShape;
    type Case<'a> = (&'a str, SpanShape, Box<dyn Fn(f64) -> f64>);
    let cases: Vec<Case> = vec![
        ("uniform", SpanShape::Uniform, Box::new(|_| 1.0)),
        (
            "linear to zero at the tip",
            SpanShape::Linear { tip: 0.0 },
            Box::new(|s| 1.0 - s / 100.0),
        ),
        (
            "elliptic",
            SpanShape::Elliptic,
            Box::new(|s| (1.0 - (s / 100.0).powi(2)).max(0.0).sqrt()),
        ),
        (
            "a table",
            SpanShape::Table(vec![(0.0, 1.0), (50.0, 0.8), (100.0, 0.1)]),
            Box::new(|s| {
                if s < 50.0 {
                    1.0 - 0.2 * s / 50.0
                } else {
                    0.8 - 0.7 * (s - 50.0) / 50.0
                }
            }),
        ),
    ];
    for (name, shape, w) in cases {
        let (a, _) = span_cantilever(shape);
        let want = beam_tip(&*w);
        let err = (a.max_displacement - want) / want * 100.0;
        println!(
            "{name}: tip {:.4} mm, beam theory {want:.4} mm, {err:+.2} %; applied {:?}",
            a.max_displacement, a.applied
        );
        assert!(
            (a.applied[2] + 1000.0).abs() < 1e-6,
            "the total of the load is the total asked for: {:?}",
            a.applied
        );
        assert!(err.abs() < 4.0, "{name}: {err} %");
    }
}

#[test]
fn a_virtual_gauge_reads_the_strain_of_the_beam_and_the_ultimate_reserve_is_counted() {
    use rolidium_fea::{gauge_results, Gauge, SpanShape};
    let (a, setup) = span_cantilever(SpanShape::Uniform);
    // q = 10 N/mm; at x = 20 the moment is q (L - x)^2 / 2; the top fibre is 5 mm from the axis: strain = M c / E I
    let q: f64 = 10.0;
    let x: f64 = 20.0;
    let m = q * (100.0 - x).powi(2) / 2.0;
    let want_strain = m * 5.0 / EI * 1e6;
    let r = gauge_results(
        &a,
        &setup,
        &[Gauge {
            at: [x, 5.0, 10.0],
            dir: Some([1.0, 0.0, 0.0]),
        }],
    );
    let g = &r[0];
    println!(
        "gauge: {:.0} microstrain, beam theory {want_strain:.0}, stress {:.1} MPa, movement {:?}",
        g.microstrain.unwrap(),
        g.stress_along.unwrap(),
        g.displacement
    );
    assert!(
        (g.microstrain.unwrap() - want_strain).abs() / want_strain < 0.08,
        "{} against {want_strain}",
        g.microstrain.unwrap()
    );
    assert!(
        (g.stress_along.unwrap() - want_strain * 1e-6 * 210_000.0).abs() / (want_strain * 1e-6 * 210_000.0)
            < 0.12
    );
    // the ultimate reserve: the ultimate strength over 1.5 times the stress that is believed
    let believed = if a.peak_is_singular {
        a.max_von_mises_away
    } else {
        a.max_von_mises
    };
    let want = setup.material.ultimate / (1.5 * believed);
    assert!(
        (a.safety_ultimate - want).abs() < 1e-9,
        "{} against {want}",
        a.safety_ultimate
    );
    assert!(
        a.safety_ultimate < a.safety * setup.material.ultimate / setup.material.yield_strength,
        "1.5 times the load costs"
    );
}

/// A wing made of 40 strips (a cambered skin on a box): the skin is one click with "connected", a force square to it is one force in the mean direction, a direction by two angles is the vector that it says.
fn wing() -> rolidium_kernel::Solid {
    let mut runner = rolidium_cli::Runner::new();
    runner.run_script("sketch xz\nline 0 0.0 2 0.4708\nline 2 0.4708 4 0.9386\nline 4 0.9386 6 1.4007\nline 6 1.4007 8 1.8541\nline 8 1.8541 10 2.2961\nline 10 2.2961 12 2.7239\nline 12 2.7239 14 3.135\nline 14 3.135 16 3.5267\nline 16 3.5267 18 3.8967\nline 18 3.8967 20 4.2426\nline 20 4.2426 22 4.5624\nline 22 4.5624 24 4.8541\nline 24 4.8541 26 5.1158\nline 26 5.1158 28 5.346\nline 28 5.346 30 5.5433\nline 30 5.5433 32 5.7063\nline 32 5.7063 34 5.8342\nline 34 5.8342 36 5.9261\nline 36 5.9261 38 5.9815\nline 38 5.9815 40 6.0\nline 40 6.0 42 5.9815\nline 42 5.9815 44 5.9261\nline 44 5.9261 46 5.8342\nline 46 5.8342 48 5.7063\nline 48 5.7063 50 5.5433\nline 50 5.5433 52 5.346\nline 52 5.346 54 5.1158\nline 54 5.1158 56 4.8541\nline 56 4.8541 58 4.5624\nline 58 4.5624 60 4.2426\nline 60 4.2426 62 3.8967\nline 62 3.8967 64 3.5267\nline 64 3.5267 66 3.135\nline 66 3.135 68 2.7239\nline 68 2.7239 70 2.2961\nline 70 2.2961 72 1.8541\nline 72 1.8541 74 1.4007\nline 74 1.4007 76 0.9386\nline 76 0.9386 78 0.4708\nline 78 0.4708 80 0.0\nline 80 0.0 80 -8\nline 80 -8 0 -8\nline 0 -8 0 0.0\npull-region 0 30\n").unwrap();
    runner.doc.bodies()[0].solid.clone()
}

#[test]
fn the_connected_faces_of_a_skin_and_the_directions_square_to_them_and_by_two_angles() {
    use rolidium_cli::analyze::{faces_connected, parse_setup, solve_settled};
    let solid = wing();
    let size = 4.0;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let strip = face_near(&surface, &index, [39.0, -15.0, 6.0]);
    let skin = faces_connected(&surface, strip, true);
    println!(
        "the strip {strip}: {} connected faces of {}",
        skin.len(),
        surface.face_ids().len()
    );
    assert_eq!(skin.len(), 40, "the 40 strips of the skin and no other face (the ends, the sides and the bottom are across sharp edges)");
    let bottom = face_near(&surface, &index, [40.0, -15.0, -8.0]);
    assert_eq!(
        faces_connected(&surface, bottom, true),
        vec![bottom],
        "a flat face between sharp edges is alone"
    );
    let run = |text: &str| {
        let sf = parse_setup(text).unwrap();
        let r = solve_settled(&sf, &solid, size, true, &|_| {}, &|| false).unwrap();
        r.levels.into_iter().last().unwrap().1
    };
    let head = format!("material steel S235\nsize 4\nfix face {bottom}\n");
    // 1000 N square to the skin, out of the part: the mean normal weighted by the areas is +Z for a symmetric skin
    let out = run(&format!(
        "{head}force faces connected face {strip} normal out 1000\n"
    ));
    println!(
        "normal out: applied {:?}, reaction {:?}",
        out.applied, out.reaction
    );
    assert!(
        out.applied[2] > 999.0 && out.applied[0].abs() < 1.0 && out.applied[1].abs() < 1e-6,
        "{:?}",
        out.applied
    );
    assert!(
        (out.reaction[2] + out.applied[2]).abs() < 0.01 * out.applied[2],
        "the reactions equal the force: {:?}",
        out.reaction
    );
    // in: the other way
    let inward = run(&format!(
        "{head}force faces connected face {strip} normal in 1000\n"
    ));
    assert!(inward.applied[2] < -999.0, "{:?}", inward.applied);
    // two angles: 30 degrees from +X in the plane XY, 60 degrees up from it
    let ang = run(&format!(
        "{head}force faces connected face {strip} angles 30 60 800\n"
    ));
    let (az, el) = (30f64.to_radians(), 60f64.to_radians());
    let want = [
        800.0 * el.cos() * az.cos(),
        800.0 * el.cos() * az.sin(),
        800.0 * el.sin(),
    ];
    println!("angles: applied {:?}, wanted {:?}", ang.applied, want);
    for k in 0..3 {
        assert!(
            (ang.applied[k] - want[k]).abs() < 0.5,
            "{k}: {:?} against {:?}",
            ang.applied,
            want
        );
    }
}

#[test]
fn a_face_that_the_change_of_the_body_took_away_is_named_and_not_turned_to_another() {
    use rolidium_cli::analyze::setup_from_saved;
    let solid = wing();
    let size = 4.0;
    // the setup as the window saves it: a point on the bottom and the way it faces
    let saved = |point: [f64; 3], normal: [f64; 3]| {
        json!({
            "material": "steel S235", "size": "4",
            "fixed": [{"body": 1, "point": [40.0, -15.0, -8.0], "normal": [0.0, 0.0, -1.0], "label": "Wing #bottom"}],
            "loads": [{"kind": "force", "faces": [{"body": 1, "point": point, "normal": normal, "label": "Wing #skin"}], "newtons": 100.0, "dir": [0.0, 0.0, 1.0], "each": true}]
        })
    };
    let sf = setup_from_saved(&saved([39.0, -15.0, 5.9954], [0.0, 0.0, 1.0])).unwrap();
    let ok = rolidium_cli::analyze::solve_settled(&sf, &solid, size, true, &|_| {}, &|| false);
    assert!(ok.is_ok(), "the face is where it was: {:?}", ok.err());
    // a point that is not on the surface any more (a rib that stands over the place now): refused with the name, not moved to a face that is near
    let sf = setup_from_saved(&saved([39.0, -15.0, 12.0], [0.0, 0.0, 1.0])).unwrap();
    let e = rolidium_cli::analyze::solve_settled(&sf, &solid, size, true, &|_| {}, &|| false)
        .err()
        .unwrap();
    println!("{e}");
    assert!(
        e.contains("no longer on the body") && e.contains("Wing #skin"),
        "{e}"
    );
    // a face that faces the other way at the point: the same
    let sf = setup_from_saved(&saved([39.0, -15.0, 5.9954], [0.0, 0.0, -1.0])).unwrap();
    let e = rolidium_cli::analyze::solve_settled(&sf, &solid, size, true, &|_| {}, &|| false)
        .err()
        .unwrap();
    assert!(e.contains("no longer on the body"), "{e}");
}

/// A prism with a profile of 36 sides (a round body of 36 strips: every edge turns by 10 degrees, so every strip joins the next smoothly).
fn round_of_strips() -> rolidium_kernel::Solid {
    let mut script = String::from("sketch xz\n");
    let p = |k: usize| {
        let a = (k % 36) as f64 * 10.0f64.to_radians();
        (20.0 * a.cos(), 20.0 * a.sin())
    };
    for k in 0..36 {
        let (a, b) = (p(k), p(k + 1));
        script.push_str(&format!("line {:.4} {:.4} {:.4} {:.4}\n", a.0, a.1, b.0, b.1));
    }
    script.push_str("pull-region 0 30\n");
    let mut runner = rolidium_cli::Runner::new();
    runner.run_script(&script).unwrap();
    runner.doc.bodies()[0].solid.clone()
}

#[test]
fn connected_faces_on_the_same_side_stop_where_the_surface_turns_away() {
    use rolidium_cli::analyze::faces_connected;
    let solid = round_of_strips();
    let surface = surface_of(&solid, 4.0).unwrap();
    let index = SurfaceIndex::new(&surface, 4.0);
    let top = face_near(&surface, &index, [0.0, -15.0, 19.9]);
    let both = faces_connected(&surface, top, false);
    let same = faces_connected(&surface, top, true);
    println!(
        "{} strips on both sides, {} on the same side",
        both.len(),
        same.len()
    );
    assert_eq!(both.len(), 36, "all the strips are smooth neighbours");
    assert!(
        (16..=19).contains(&same.len()),
        "{}: the strips whose normal is within 90 degrees of the top one",
        same.len()
    );
    assert!(same.contains(&top));
    let bottom = face_near(&surface, &index, [0.0, -15.0, -19.9]);
    assert!(!same.contains(&bottom), "the opposite side is not taken");
}

/// A bar of PLA printed upwards and pulled along the axis of printing (D181): the joints between the layers are weaker than the material, so their safety decides the mark,
/// the loads at yield and at break, the static test and the verdict, and every place says that it is the safety across the layers.
#[test]
fn the_safety_across_the_layers_decides_the_mark_the_loads_and_the_static_test() {
    let solid = bar(10.0, 10.0, 40.0);
    let size = 3.0;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let at = |p: [f64; 3]| face_near(&surface, &index, p);
    let pla = by_name("PLA").unwrap();
    let setup = Setup {
        material: pla.clone(),
        size,
        supports: vec![Support {
            face: at([5.0, 5.0, 0.0]),
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![Load::Force {
            face: at([5.0, 5.0, 40.0]),
            force: [0.0, 0.0, 100.0],
        }],
        print: Some(PrintSetup {
            axis: [0.0, 0.0, 1.0],
            factor: 0.5,
        }),
        refine: Vec::new(),
    };
    let a = analyze(&surface, &setup, &|| false).unwrap();
    let across = a.safety_across_layers.unwrap();
    assert!(across < 0.6 * a.safety, "across {across}, along {}", a.safety);
    let d = rolidium_cli::verdict::deciding(&a);
    assert_eq!(d.decides, rolidium_cli::verdict::Decides::Across);
    assert_eq!(d.verdict_decides, rolidium_cli::verdict::Decides::Across);
    assert_eq!(d.safety, across);
    // the stress across the layers is the strength of the joints over the safety: 1 MPa on the section of 100 mm2
    assert!((a.layer_strength - 0.5 * pla.yield_strength).abs() < 1e-9);
    assert!((d.stress - 1.0).abs() < 0.1, "{}", d.stress);
    // the mark says the safety that decides and that it is across the layers
    let (pattern, values) = rolidium_cli::verdict::mark(&a);
    assert_eq!(pattern, rolidium_cli::verdict::MARK_SAFETY_ACROSS);
    assert_eq!(values[0], format!("{across:.2}"));
    // the loads at yield and at break: the joints yield at the safety across the layers and break at it times the ultimate over the yield strength
    let v = rolidium_cli::verdict::verdict(&a, &setup, Some(true));
    let with = rolidium_cli::verdict::across_safety(&a).unwrap();
    assert!((v.yield_at - with).abs() < 1e-9, "{} {with}", v.yield_at);
    assert!(
        (v.break_at - with * pla.ultimate / pla.yield_strength).abs() < 1e-9,
        "{}",
        v.break_at
    );
    let (pattern, args) = v.multiples();
    assert_eq!(pattern, rolidium_cli::verdict::MULTIPLES_ACROSS);
    assert_eq!(args[1], rolidium_cli::verdict::force_text(with * 100.0));
    // the reserve factor at the ultimate load across the layers
    assert!((d.reserve - across * pla.ultimate / pla.yield_strength / a.ultimate_factor).abs() < 1e-9);
    // the summary: the row of the loads says it is across the layers
    let s = rolidium_cli::summary::summary(&a, &setup, Some(true), None, None);
    let load = s.rows.iter().find(|r| r.key == "load").unwrap();
    assert_eq!(load.value.pattern, rolidium_cli::summary::VALUE_LOAD_ACROSS);
    // the text of the command line and of the MCP
    let t = rolidium_cli::analyze::report_with(&a, &setup, "Bar", size, Some(true));
    assert!(t.contains("Smallest safety factor that decides"), "{t}");
    assert!(t.contains("across the layers of printing, which decide"), "{t}");
    assert!(t.contains(&format!("reserve factor {:.2}", d.reserve)), "{t}");
}

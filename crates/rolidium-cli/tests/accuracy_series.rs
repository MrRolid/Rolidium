// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The bracket of the examples on uniform meshes of several sizes: the number that is believed (D125: the largest stress outside the zones of the singularities), where it lies, how far from the singular curve,
//! and the stress at fixed places of the bend (a measuring aid for the accuracy in the rounding; `--ignored --nocapture`).

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::material::by_name;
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
#[ignore = "a measuring aid"]
fn the_stress_of_the_bracket_on_uniform_meshes() {
    let sizes: Vec<f64> = std::env::var("SERIES")
        .unwrap_or("3,2.4,2,1.6,1.3".into())
        .split(',')
        .map(|s| s.parse().unwrap())
        .collect();
    let solid = bracket();
    for size in sizes {
        let surface = surface_of(&solid, size).unwrap();
        let index = SurfaceIndex::new(&surface, size);
        let face = |p: [f64; 3]| surface.face_of_tri[index.closest(p).1 as usize];
        let hold = face([40.0, -20.0, 5.0]);
        let load = face([2.5, -20.0, 45.0]);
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
        // the stress at the outer surface of the bend (the middle of the outer arc, y = -20) and at the inner surface, from the nodes within one size
        let probe = |p: [f64; 3]| {
            let mut best = (f64::MAX, 0.0);
            for (i, n) in a.mesh.nodes.iter().enumerate() {
                let d = ((n[0] - p[0]).powi(2) + (n[1] - p[1]).powi(2) + (n[2] - p[2]).powi(2)).sqrt();
                if d < best.0 {
                    best = (d, a.von_mises[i]);
                }
            }
            best
        };
        let outer = probe([
            8.0 - 8.0 * std::f64::consts::FRAC_1_SQRT_2,
            -20.0,
            8.0 - 8.0 * std::f64::consts::FRAC_1_SQRT_2,
        ]);
        let inner = probe([
            9.0 - 4.0 * std::f64::consts::FRAC_1_SQRT_2,
            -20.0,
            9.0 - 4.0 * std::f64::consts::FRAC_1_SQRT_2,
        ]);
        println!(
            "size {size}: {} elements; max {:.2} at {:?}; believed (away) {:.2} at ({:.1}, {:.1}, {:.1}); settle {:.2}; at the zone edge: {}; outer bend {:.2} (d {:.2}), inner bend {:.2} (d {:.2}); singular {}",
            a.stats.elements, a.max_von_mises, a.max_von_mises_at.map(|v| (v * 10.0).round() / 10.0), a.max_von_mises_away,
            a.max_von_mises_away_at[0], a.max_von_mises_away_at[1], a.max_von_mises_away_at[2], a.settle_stress, a.believed_at_zone_edge, outer.1, outer.0, inner.1, inner.0, a.singular.len()
        );
    }
}

/// Peterson: a flat bar with a shoulder fillet in tension, the stress concentration on the nominal stress of the narrow part (Peterson's Stress Concentration Factors, the chart of the stepped flat bar in
/// tension; the polynomial fit for 0.1 <= h/r <= 2: `D` the wide width, `d` the narrow one, `h = (D - d) / 2`, `r` the radius of the fillet).
fn peterson_stepped_bar_tension(wide: f64, narrow: f64, r: f64) -> f64 {
    let h = (wide - narrow) / 2.0;
    let q = h / r;
    let (s, x) = (q.sqrt(), 2.0 * h / wide);
    let c1 = 1.006 + 1.008 * s - 0.044 * q;
    let c2 = -0.115 - 0.584 * s + 0.315 * q;
    let c3 = 0.245 - 1.006 * s - 0.257 * q;
    let c4 = -0.135 + 0.582 * s - 0.017 * q;
    c1 + c2 * x + c3 * x * x + c4 * x * x * x
}

#[test]
#[ignore = "a measuring aid"]
fn the_shoulder_fillet_of_a_flat_bar_on_uniform_meshes() {
    // a quarter of the bar (the planes y = 0 and z = 0 are planes of symmetry): the wide part x in [-50, 0] (half width 20), the narrow part x in [0, 50] (half width 10), the half thickness 2, the fillet r = 5
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    let c = |s: &mut Server, tool: &str, args: serde_json::Value| {
        let r = s.call_tool(tool, &args).unwrap();
        assert!(!r.is_error, "{tool}: {}", r.text);
    };
    c(
        &mut s,
        "add_box",
        serde_json::json!({"x": 50.0, "y": 20.0, "z": 2.0, "name": "Wide"}),
    );
    c(
        &mut s,
        "move_body",
        serde_json::json!({"body": 1, "dx": -50.0, "dy": 0.0, "dz": 0.0}),
    );
    c(
        &mut s,
        "add_box",
        serde_json::json!({"x": 50.0, "y": 10.0, "z": 2.0, "name": "Narrow"}),
    );
    c(
        &mut s,
        "combine_bodies",
        serde_json::json!({"op": "merge", "target": 1, "tools": [2]}),
    );
    c(
        &mut s,
        "round_edges",
        serde_json::json!({"size": 5.0, "near": [0.0, 10.0, 1.0], "body": 1}),
    );
    let solid = s.runner.doc.bodies()[0].solid.clone();
    let kt = peterson_stepped_bar_tension(40.0, 20.0, 5.0);
    let sigma_nom = 100.0;
    println!(
        "Peterson: Kt = {kt:.4}, the maximum stress {:.2} MPa on the nominal {sigma_nom} MPa",
        kt * sigma_nom
    );
    let sizes: Vec<f64> = std::env::var("SERIES")
        .unwrap_or("2,1.5,1.2,1,0.8".into())
        .split(',')
        .map(|s| s.parse().unwrap())
        .collect();
    for size in sizes {
        let surface = surface_of(&solid, size).unwrap();
        let index = SurfaceIndex::new(&surface, size);
        let face = |p: [f64; 3]| surface.face_of_tri[index.closest(p).1 as usize];
        let (f_hold, f_load, f_y0, f_z0) = (
            face([-50.0, 10.0, 1.0]),
            face([50.0, 5.0, 1.0]),
            face([-25.0, 0.0, 1.0]),
            face([-25.0, 10.0, 0.0]),
        );
        let setup = Setup {
            material: by_name("steel S235").unwrap(),
            size,
            supports: vec![
                Support {
                    face: f_hold,
                    x: true,
                    y: false,
                    z: false,
                },
                Support {
                    face: f_y0,
                    x: false,
                    y: true,
                    z: false,
                },
                Support {
                    face: f_z0,
                    x: false,
                    y: false,
                    z: true,
                },
            ],
            // a quarter of the force: sigma_nom * (narrow half width 10) * (half thickness 2)
            loads: vec![Load::Force {
                face: f_load,
                force: [sigma_nom * 10.0 * 2.0, 0.0, 0.0],
            }],
            print: None,
            refine: Vec::new(),
        };
        let a = analyze(&surface, &setup, &|| false).unwrap();
        // the largest sigma_xx and von Mises in the region of the fillet (x in [-1, 6], y in [9, 12])
        let (mut sx, mut vm, mut at) = (0.0f64, 0.0f64, [0.0; 3]);
        for (i, n) in a.mesh.nodes.iter().enumerate() {
            if n[0] > -1.0 && n[0] < 6.0 && n[1] > 9.0 && n[1] < 12.0 {
                sx = sx.max(a.stress[i][0]);
                if a.von_mises[i] > vm {
                    vm = a.von_mises[i];
                    at = *n;
                }
            }
        }
        println!("size {size}: {} elements; sigma_xx max {:.2} ({:+.2} % of Peterson), von Mises max {:.2} at ({:.1}, {:.1}, {:.1}) ({:+.2} %)", a.stats.elements, sx, (sx / (kt * sigma_nom) - 1.0) * 100.0, vm, at[0], at[1], at[2], (vm / (kt * sigma_nom) - 1.0) * 100.0);
    }
}

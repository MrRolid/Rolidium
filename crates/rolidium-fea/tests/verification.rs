// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The checks of the analysis against solutions that can be worked out by hand. The cantilever beam is meshed here from a box (a surface of 12 triangles, no kernel is needed); the plate
//! with a hole and the thick pipe, which need round surfaces from the kernel, are in `rolidium-cli/tests/analysis_verification.rs`.

use rolidium_fea::gen::box_surface;
use rolidium_fea::material::by_name;
use rolidium_fea::{analyze, Load, Setup, Support};

/// A cantilever beam of the length L, the cross section b x h, held at the end x = 0 and loaded by a force P across the other end (face 3, spread evenly), in steel.
/// Returns (the deflection of the free end found, the stress sigma_xx found at the top fibre in the middle of the beam, nodes, seconds).
fn cantilever(l: f64, b: f64, h: f64, p: f64, size: f64) -> (f64, f64, usize, f64) {
    let s = box_surface(l, b, h);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: 5,
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![Load::Force {
            face: 3,
            force: [0.0, 0.0, -p],
        }],
        print: None,
        refine: Vec::new(),
    };
    let a = analyze(&s, &setup, &|| false).unwrap();
    // the equilibrium: the supports carry the load
    assert!(
        (a.reaction[2] - p).abs() < 1e-6 * p.max(1.0),
        "reaction {:?}",
        a.reaction
    );
    assert!(
        (a.applied[2] + p).abs() < 1e-9 * p.max(1.0),
        "applied {:?}",
        a.applied
    );
    // the deflection of the free end: the mean of the nodes of the face x = l
    let mut sum = 0.0;
    let mut cnt = 0.0;
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        if (n[0] - l).abs() < 1e-9 {
            sum += a.displacement[3 * i + 2];
            cnt += 1.0;
        }
    }
    let tip = -sum / cnt;
    // the stress in the middle of the beam, top fibre (z = h): the largest of the nodes there
    let mut top: f64 = 0.0;
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        if (n[0] - l / 2.0).abs() < 1e-6 && (n[2] - h).abs() < 1e-6 {
            top = top.max(-a.stress[i][0]);
        }
    }
    // the load pushes down: the top fibre is pulled where the beam is held, so the stress in the middle at z = h is a tension; its sign is that of the bending
    let mut top_t: f64 = 0.0;
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        if (n[0] - l / 2.0).abs() < 1e-6 && (n[2] - h).abs() < 1e-6 {
            top_t = top_t.max(a.stress[i][0]);
        }
    }
    let _ = top;
    (
        tip,
        top_t,
        a.stats.nodes,
        a.stats.mesh_s + a.stats.assemble_s + a.stats.solve_s + a.stats.recover_s,
    )
}

#[test]
fn the_cantilever_beam_goes_towards_the_solution_of_the_theory_when_the_mesh_is_finer() {
    let (l, b, h, p) = (100.0, 10.0, 10.0, 100.0);
    let e = 210_000.0;
    let nu = 0.3;
    let i = b * h * h * h / 12.0;
    let g = e / (2.0 * (1.0 + nu));
    // the deflection with the shear of the cross section (Timoshenko, the shear coefficient 5/6 of a rectangle)
    let delta = p * l * l * l / (3.0 * e * i) + p * l / (5.0 / 6.0 * g * b * h);
    let sigma = p * (l - l / 2.0) * (h / 2.0) / i;
    println!("cantilever {l} x {b} x {h} mm, P = {p} N: deflection {delta:.5} mm, stress at the middle {sigma:.3} MPa");
    let mut errors = Vec::new();
    for size in [5.0, 2.5, 2.0] {
        let (tip, top, nodes, t) = cantilever(l, b, h, p, size);
        let e_d = (tip - delta) / delta * 100.0;
        let e_s = (top - sigma) / sigma * 100.0;
        println!("  size {size}: {nodes} nodes, deflection {tip:.5} ({e_d:+.2} %), stress {top:.3} ({e_s:+.2} %), {t:.2} s");
        errors.push((size, e_d, e_s));
    }
    // the finest is close to the theory; the error does not grow as the mesh gets finer
    assert!(errors[2].1.abs() < 3.0, "{errors:?}");
    assert!(errors[2].2.abs() < 6.0, "{errors:?}");
    assert!(errors[2].1.abs() <= errors[0].1.abs() + 0.5, "{errors:?}");
}

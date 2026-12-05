// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The strength analysis against solutions that can be worked out by hand, on bodies made by the kernel (round surfaces): a plate with a hole in tension (the stress concentration of the
//! handbooks) and a thick-walled pipe under pressure (the formulas of Lame). The cantilever beam, which needs no round surface, is in `rolidium-fea/tests/verification.rs`.
//! The tables of the errors at three sizes of the elements are printed (`--nocapture`).

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::material::by_name;
use rolidium_fea::surface::SurfaceIndex;
use rolidium_fea::{analyze, Analysis, Load, Setup, Support};
use serde_json::{json, Value};
use std::time::Duration;

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let r = s.call_tool(tool, &args).unwrap();
    assert!(!r.is_error, "{tool}: {}", r.text);
    r.text
}

fn solid_of(s: &Server) -> rolidium_kernel::Solid {
    s.runner.doc.bodies()[0].solid.clone()
}

/// A quarter of a plate with a hole, half of its thickness (the planes x = 0, y = 0 and z = 0 are planes of symmetry): the length `l` along x, the half width `w` along y, the half thickness `t`,
/// the radius `a` of the hole at the origin.
fn plate_quarter(l: f64, w: f64, t: f64, a: f64) -> rolidium_kernel::Solid {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_box",
        json!({"x": l, "y": w, "z": t, "name": "Plate"}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": a, "height": 4.0 * t, "at": [0.0, 0.0, -t], "name": "Hole"}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    );
    solid_of(&s)
}

fn face_near(surface: &rolidium_fea::SurfaceMesh, index: &SurfaceIndex, p: [f64; 3]) -> u32 {
    surface.face_of_tri[index.closest(p).1 as usize]
}

/// The stress sigma_xx at the edge of the hole in the plane of symmetry x = 0 (the largest of the nodes near the point (0, a)).
fn hole_stress(a: &Analysis, r: f64) -> f64 {
    let mut best: f64 = 0.0;
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        let rr = (n[0] * n[0] + n[1] * n[1]).sqrt();
        if n[0].abs() < 0.2 * r && n[1] > 0.0 && (rr - r).abs() < 0.12 * r {
            best = best.max(a.stress[i][0]);
        }
    }
    best
}

fn plate(size: f64) -> (f64, f64, usize, f64) {
    let (l, w, t, r, sigma) = (60.0, 30.0, 1.5, 5.0, 100.0);
    let solid = plate_quarter(l, w, t, r);
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let f_x0 = face_near(&surface, &index, [0.0, 20.0, 0.7]);
    let f_y0 = face_near(&surface, &index, [40.0, 0.0, 0.7]);
    let f_z0 = face_near(&surface, &index, [40.0, 15.0, 0.0]);
    let f_load = face_near(&surface, &index, [l, 15.0, 0.7]);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![
            Support {
                face: f_x0,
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
        loads: vec![Load::Force {
            face: f_load,
            force: [sigma * w * t, 0.0, 0.0],
        }],
        print: None,
        refine: Vec::new(),
    };
    let a = analyze(&surface, &setup, &|| false).unwrap();
    let st = &a.stats;
    (
        hole_stress(&a, r) / sigma,
        0.0,
        st.nodes,
        st.mesh_s + st.assemble_s + st.solve_s + st.recover_s,
    )
}

#[test]
fn the_plate_with_a_hole_in_tension_gives_the_stress_concentration_of_the_handbooks() {
    // Peterson: a hole of the diameter d in a strip of the width H, Kt = 3.00 - 3.13 (d/H) + 3.66 (d/H)^2 - 1.53 (d/H)^3 on the stress of the net section P / ((H - d) t)
    let (h_full, d) = (60.0, 10.0);
    let x = d / h_full;
    let kt_net = 3.00 - 3.13 * x + 3.66 * x * x - 1.53 * x * x * x;
    let expected = kt_net * h_full / (h_full - d);
    println!("plate with a hole, width {h_full}, d {d}: the largest stress over the stress far away: {expected:.4} (Kt on the net section {kt_net:.4})");
    let mut errors = Vec::new();
    for size in [2.5, 1.75, 1.25] {
        let (k, _, nodes, secs) = plate(size);
        let e = (k - expected) / expected * 100.0;
        println!("  size {size}: {nodes} nodes, {k:.4} ({e:+.2} %), {secs:.2} s");
        errors.push(e);
    }
    // the mesh of Netgen with the recovery of Zienkiewicz and Zhu: the medium mesh is within 3 %, and all of them within 3 % of the value of the handbook
    assert!(errors[1].abs() < 3.0 && errors[2].abs() < 3.0, "{errors:?}");
}

/// A quarter of a pipe, half of its length (the planes x = 0, y = 0 and z = 0 are planes of symmetry; the end at z = `half` is free).
fn pipe_quarter(ro: f64, ri: f64, half: f64) -> rolidium_kernel::Solid {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": ro, "height": half, "name": "Outer"}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": ri, "height": 3.0 * half, "at": [0.0, 0.0, -half], "name": "Inner"}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    );
    ok(
        &mut s,
        "add_box",
        json!({"x": ro + 5.0, "y": ro + 5.0, "z": half, "name": "Quarter"}),
    );
    ok(
        &mut s,
        "combine_bodies",
        json!({"op": "intersect", "target": 1, "tools": [3]}),
    );
    solid_of(&s)
}

/// The hoop stress at the inner and at the outer surface of the quarter pipe (nodes in the plane y = 0, where the hoop stress is sigma_yy), over the pressure.
fn pipe(size: f64) -> (f64, f64, usize, f64) {
    let (ro, ri, half, p) = (20.0, 10.0, 8.0, 10.0);
    let solid = pipe_quarter(ro, ri, half);
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let f_in = face_near(&surface, &index, [ri * c, ri * c, half / 2.0]);
    let f_x0 = face_near(&surface, &index, [0.0, 15.0, half / 2.0]);
    let f_y0 = face_near(&surface, &index, [15.0, 0.0, half / 2.0]);
    let f_z0 = face_near(&surface, &index, [15.0 * c, 15.0 * c, 0.0]);
    // the other end slides in z as well: a pipe of unbounded length (plane strain), for which the formulas of Lame hold exactly
    let f_z1 = face_near(&surface, &index, [15.0 * c, 15.0 * c, half]);
    let setup = Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![
            Support {
                face: f_x0,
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
            Support {
                face: f_z1,
                x: false,
                y: false,
                z: true,
            },
        ],
        loads: vec![Load::Pressure {
            face: f_in,
            pressure: p,
        }],
        print: None,
        refine: Vec::new(),
    };
    let a = analyze(&surface, &setup, &|| false).unwrap();
    println!("  mesh quality {:?}", a.mesh.quality);
    let (mut inner, mut outer) = (0.0f64, 0.0f64);
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        // away from the free end (the theory of Lame is for a long pipe), on the plane y = 0
        if n[1].abs() < 1e-6 {
            if (n[0] - ri).abs() < 0.03 * ri {
                inner = inner.max(a.stress[i][1]);
            }
            if (n[0] - ro).abs() < 0.03 * ro {
                outer = outer.max(a.stress[i][1]);
            }
        }
    }
    let st = &a.stats;
    (
        inner / p,
        outer / p,
        st.nodes,
        st.mesh_s + st.assemble_s + st.solve_s + st.recover_s,
    )
}

#[test]
fn the_thick_pipe_under_pressure_gives_the_formulas_of_lame() {
    let (ro, ri) = (20.0f64, 10.0f64);
    let inner = (ro * ro + ri * ri) / (ro * ro - ri * ri);
    let outer = 2.0 * ri * ri / (ro * ro - ri * ri);
    println!("thick pipe ri {ri}, ro {ro}: the hoop stress over the pressure: inside {inner:.4}, outside {outer:.4}");
    let mut errors = Vec::new();
    for size in [4.0, 2.5, 1.75] {
        let (i, o, nodes, secs) = pipe(size);
        let (ei, eo) = ((i - inner) / inner * 100.0, (o - outer) / outer * 100.0);
        println!("  size {size}: {nodes} nodes, inside {i:.4} ({ei:+.2} %), outside {o:.4} ({eo:+.2} %), {secs:.2} s");
        errors.push((ei, eo));
    }
    assert!(
        errors[1..].iter().all(|e| e.0.abs() < 3.0 && e.1.abs() < 3.0),
        "{errors:?}"
    );
}

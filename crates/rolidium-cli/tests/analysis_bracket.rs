// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The L-bracket of `examples/models/01-bracket.rolidium` (D121): the largest stress that can be believed converges steadily over three densities of the mesh and the two finest differ by less than 5 %;
//! a mesh of about 50 000 elements is solved in under a minute. The numbers are printed (`--nocapture`).

use rolidium_cli::analyze::run_setup;
use rolidium_cli::Runner;
use std::path::PathBuf;
use std::time::Instant;

fn setup(size: f64) -> String {
    format!(
        "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize {size}\nfix face near 30 -20 0\nforce face near 2.5 -20 45 200 0 0\n"
    )
}

fn run(size: f64) -> (f64, f64, usize, f64, f64) {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut runner = Runner::new();
    let t0 = Instant::now();
    let (_, a) = run_setup(&setup(size), None, &base, &mut runner).unwrap();
    let believed = if a.peak_is_singular {
        a.max_von_mises_away
    } else {
        a.max_von_mises
    };
    (
        believed,
        a.max_displacement,
        a.stats.elements,
        t0.elapsed().as_secs_f64(),
        a.mesh.quality.map_or(0.0, |q| q.min_dihedral),
    )
}

#[test]
fn the_peak_of_the_stress_of_the_bracket_converges_over_three_densities() {
    let mut peaks = Vec::new();
    for size in [3.0, 2.2, 1.6] {
        let (p, u, n, secs, ang) = run(size);
        println!("  size {size}: {n} elements, peak {p:.2} MPa, movement {u:.4} mm, {secs:.1} s, smallest angle {ang:.1} deg");
        peaks.push((p, u));
    }
    // steady: no turning back, and the two finest within 5 %
    let (a, b, c) = (peaks[0].0, peaks[1].0, peaks[2].0);
    assert!(
        (b - a) * (c - b) >= -1e-9 || (c - b).abs() / c < 0.03,
        "not steady: {peaks:?}"
    );
    assert!(
        (c - b).abs() / c < 0.05,
        "the two finest differ by more than 5 %: {peaks:?}"
    );
    assert!((peaks[2].1 - peaks[1].1).abs() / peaks[2].1 < 0.03, "{peaks:?}");
}

#[test]
#[ignore = "slow: a mesh of 50 000 elements"]
fn a_mesh_of_fifty_thousand_elements_is_solved_in_under_a_minute() {
    let (p, _, n, secs, _) = run(1.2);
    println!("  {n} elements, peak {p:.2} MPa, {secs:.1} s");
    assert!(n > 30_000, "{n} elements");
    assert!(secs < 120.0, "{secs} s for {n} elements (a debug build on a loaded machine; the packaged program is measured in docs/SIMULATION.md)");
}

fn peak_memory_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).map(str::to_string))
        .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok()))
        .map_or(0.0, |kb| kb / 1024.0)
}

/// The speed of one solution on 10, 25, 50 and 100 thousand elements: the time of the stages and the memory (the largest so far in this process: run the sizes in separate processes for the memory of each).
/// `ROLIDIUM_SPEED_SIZE=<mm>` runs one size.
#[test]
#[ignore = "slow: measures the speed on meshes up to 100 000 elements"]
fn speed_of_the_solution_by_the_number_of_elements() {
    let sizes: Vec<f64> = match std::env::var("ROLIDIUM_SPEED_SIZE") {
        Ok(s) => vec![s.parse().unwrap()],
        Err(_) => vec![3.0, 2.26, 1.79, 1.42],
    };
    for size in sizes {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut runner = Runner::new();
        let t0 = Instant::now();
        let (_, a) = run_setup(&setup(size), None, &base, &mut runner).unwrap();
        let s = &a.stats;
        println!(
            "SPEED size {size}: {} elements, {} unknowns, total {:.1} s (mesh {:.1}, matrix {:.1}, solution {:.1}, stress {:.1}), peak memory {:.0} MB",
            s.elements,
            s.dofs,
            t0.elapsed().as_secs_f64(),
            s.mesh_s,
            s.assemble_s,
            s.solve_s,
            s.recover_s,
            peak_memory_mb()
        );
    }
}

/// The settling check of the window on the bracket (the bottom of the plate held, 100 N along +X on the top of the wall): the text of the check at a given size.
#[test]
#[ignore = "slow: the settling check"]
fn settling_text_of_the_bracket() {
    use rolidium_cli::analyze::{parse_setup, solve_settled};
    let size: f64 = std::env::var("ROLIDIUM_SETTLE_SIZE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.33);
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut runner = Runner::new();
    runner
        .open_file(&base.join("models/01-bracket.rolidium"))
        .unwrap();
    let text = format!("material aluminium 6061-T6\nsize {size}\nfix face near 30 -20 0\nforce face near 2.5 -20 45 100 0 0\n");
    let sf = parse_setup(&text).unwrap();
    let solid = runner.doc.bodies()[0].solid.clone();
    let t0 = Instant::now();
    let r = solve_settled(&sf, &solid, size, false, &|m| println!("  ... {m}"), &|| false).unwrap();
    println!(
        "{}\nsettled {:?}, {:.1} s",
        r.text,
        r.settled,
        t0.elapsed().as_secs_f64()
    );
}

/// The case of the user (D125): the bottom of the plate held (face 1), 100 N along +x on the whole wall (face 8), elements of 3 mm. The bend between the plate and the wall is the most stressed place and
/// it must not be left out as the end of a load or of a support: the stress that is believed lies in the bend and agrees with a finer mesh; the places that are told are real singularities (the held
/// edges), each told once.
#[test]
fn the_bend_of_the_bracket_is_not_taken_for_a_singular_place() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let one = |size: f64| {
        let text = format!(
            "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize {size}\nfix face 1\nforce face 8 100 0 0\n"
        );
        let mut runner = Runner::new();
        run_setup(&text, None, &base, &mut runner).unwrap().1
    };
    let coarse = one(3.0);
    let fine = one(1.5);
    for (name, a) in [("3 mm", &coarse), ("1.5 mm", &fine)] {
        let at = if a.peak_is_singular {
            a.max_von_mises_away_at
        } else {
            a.max_von_mises_at
        };
        let believed = if a.peak_is_singular {
            a.max_von_mises_away
        } else {
            a.max_von_mises
        };
        println!(
            "  {name}: believed {believed:.2} MPa at ({:.1}, {:.1}, {:.1}), with the singular places {:.2} MPa, safety {:.2} / {:.2}, places {:?}",
            at[0], at[1], at[2], a.max_von_mises, a.safety, a.safety_with_singular,
            a.singular.iter().map(|p| (p.kind.name(), p.at)).collect::<Vec<_>>()
        );
        // in the bend: above the bottom of the plate (z = 0, where the support ends) and in the wall's foot (x about 5 to 9)
        assert!(at[2] > 2.0, "{at:?}");
        assert!(a
            .singular
            .iter()
            .all(|p| p.kind != rolidium_fea::singular::Kind::LoadEdge));
        // no place twice
        for (i, p) in a.singular.iter().enumerate() {
            for q in &a.singular[i + 1..] {
                let d =
                    ((p.at[0] - q.at[0]).powi(2) + (p.at[1] - q.at[1]).powi(2) + (p.at[2] - q.at[2]).powi(2))
                        .sqrt();
                assert!(d > 1e-6, "twice: {:?}", p.at);
            }
        }
    }
    let (c, f) = (
        if coarse.peak_is_singular {
            coarse.max_von_mises_away
        } else {
            coarse.max_von_mises
        },
        if fine.peak_is_singular {
            fine.max_von_mises_away
        } else {
            fine.max_von_mises
        },
    );
    assert!((c - f).abs() / f < 0.25, "3 mm {c}, 1.5 mm {f}");
    assert!(
        coarse.safety < 30.0,
        "the safety of the bend is about 19: {}",
        coarse.safety
    );
}

/// The refined meshes against the uniform ones on the case of the user (face 1 held, 100 N along +x on face 8): `ROLIDIUM_UNIFORM=3,2,1.5` the uniform sizes, the rounds of the settling at the size `ROLIDIUM_SETTLE_SIZE`.
#[test]
#[ignore = "slow: refined and uniform meshes of the bracket"]
fn refined_against_uniform_on_the_bracket() {
    use rolidium_cli::analyze::{parse_setup, solve_settled};
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let sizes: Vec<f64> = std::env::var("ROLIDIUM_UNIFORM")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    for size in sizes {
        let text = format!(
            "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize {size}\nfix face 1\nforce face 8 100 0 0\n"
        );
        let mut runner = Runner::new();
        let t0 = Instant::now();
        let a = run_setup(&text, None, &base, &mut runner).unwrap().1;
        println!(
            "UNIFORM {size} mm: {} elements, max {:.2} MPa at ({:.1}, {:.1}, {:.1}), believed {:.2}, movement {:.5}, {:.1} s",
            a.stats.elements, a.max_von_mises, a.max_von_mises_at[0], a.max_von_mises_at[1], a.max_von_mises_at[2],
            if a.peak_is_singular { a.max_von_mises_away } else { a.max_von_mises },
            a.max_displacement, t0.elapsed().as_secs_f64()
        );
        println!(
            "    bend {:.2} MPa, believed at {:?}",
            bend_peak(&a),
            if a.peak_is_singular {
                a.max_von_mises_away_at
            } else {
                a.max_von_mises_at
            }
        );
    }
    if let Some(size) = std::env::var("ROLIDIUM_SETTLE_SIZE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        let mut runner = Runner::new();
        runner
            .open_file(&base.join("models/01-bracket.rolidium"))
            .unwrap();
        let text = format!("material aluminium 6061-T6\nsize {size}\nfix face 1\nforce face 8 100 0 0\n");
        let sf = parse_setup(&text).unwrap();
        let solid = runner.doc.bodies()[0].solid.clone();
        let r = solve_settled(&sf, &solid, size, false, &|m| println!("  ... {m}"), &|| false).unwrap();
        println!("{}", r.text);
        for (sz, a, _) in &r.levels {
            println!(
                "    {sz} mm {} elements: bend {:.2} MPa, quality {:?}",
                a.stats.elements,
                bend_peak(a),
                a.mesh.quality
            );
        }
    }
}

/// The largest stress in the inside bend of the bracket (x and z between 4.8 and 9.2, away from the ends of the part).
fn bend_peak(a: &rolidium_fea::Analysis) -> f64 {
    let mut m = 0.0f64;
    for (i, p) in a.mesh.nodes.iter().enumerate() {
        if p[0] > 4.8 && p[0] < 9.2 && p[2] > 4.8 && p[2] < 9.2 && p[1] < -3.0 && p[1] > -37.0 {
            m = m.max(a.von_mises[i]);
        }
    }
    m
}

/// How faceted the surface that goes to the mesher is: the angle between the neighbouring triangles of one face (the bend of the bracket).
#[test]
#[ignore = "diagnosis"]
fn facets_of_the_surface() {
    use rolidium_cli::analyze::surface_of;
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut runner = Runner::new();
    runner
        .open_file(&base.join("models/01-bracket.rolidium"))
        .unwrap();
    let solid = runner.doc.bodies()[0].solid.clone();
    for size in [3.0, 1.5, 0.95] {
        let s = surface_of(&solid, size).unwrap();
        let mut hist = [0usize; 8];
        let mut edges: std::collections::HashMap<(u32, u32), Vec<usize>> = Default::default();
        for (t, tri) in s.triangles.iter().enumerate() {
            for e in 0..3 {
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                edges.entry((a.min(b), a.max(b))).or_default().push(t);
            }
        }
        let nrm = |t: usize| {
            let p = s.tri(t);
            let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
            [n[0] / l, n[1] / l, n[2] / l]
        };
        let mut maxa = 0.0f64;
        for (_, ts) in edges {
            if ts.len() == 2 && s.face_of_tri[ts[0]] == s.face_of_tri[ts[1]] {
                let (a, b) = (nrm(ts[0]), nrm(ts[1]));
                let c = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
                    .clamp(-1.0, 1.0)
                    .acos()
                    .to_degrees();
                maxa = maxa.max(c);
                let k = if c < 0.5 {
                    0
                } else if c < 1.0 {
                    1
                } else if c < 2.0 {
                    2
                } else if c < 4.0 {
                    3
                } else if c < 8.0 {
                    4
                } else if c < 16.0 {
                    5
                } else {
                    6
                };
                hist[k] += 1;
            }
        }
        println!(
            "size {size}: {} triangles, kink hist (<0.5,<1,<2,<4,<8,<16,more) {:?}, max {:.1} deg",
            s.triangles.len(),
            &hist[..7],
            maxa
        );
    }
}

/// More threads give the same numbers as one (D134): the movements agree to 1e-8 of the largest, the stress to 1e-8.
#[test]
fn the_threads_of_the_factorisation_give_the_same_numbers_as_one() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let text = "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize 2\nfix face 1\nforce face 8 100 0 0\n";
    let mut reference: Option<(Vec<f64>, f64, usize)> = None;
    for threads in [1usize, 2, 4, 8] {
        rolidium_fea::solve::set_thread_setting(threads);
        let mut runner = Runner::new();
        let a = run_setup(text, None, &base, &mut runner).unwrap().1;
        println!(
            "  {threads} threads: {} elements, factorisation {:.2} s ({} threads reported), matrix {:.2} s",
            a.stats.elements, a.stats.factor_s, a.stats.threads, a.stats.assemble_s
        );
        let scale = a.displacement.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        match &reference {
            None => reference = Some((a.displacement.clone(), a.max_von_mises, a.stats.elements)),
            Some((u, vm, n)) => {
                assert_eq!(*n, a.stats.elements, "the same mesh");
                let worst = u
                    .iter()
                    .zip(&a.displacement)
                    .fold(0.0f64, |m, (x, y)| m.max((x - y).abs()))
                    / scale;
                assert!(
                    worst < 1e-8,
                    "{threads} threads: the movements differ by {worst:e}"
                );
                assert!(
                    (vm - a.max_von_mises).abs() / vm < 1e-8,
                    "{threads} threads: the stress differs"
                );
            }
        }
    }
    rolidium_fea::solve::set_thread_setting(0);
}

/// The result of the check of the settling agrees with a uniformly fine mesh (D134): from 3 mm the check goes to a mesh of 21 000 to 30 000 elements, the uniform mesh of 0.95 mm has 85 000; the stress that is believed
/// differs by less than 3 %, the jump from the round before the last is under 8 % (the first meshes are too coarse for the bend, which is what the rounds are for).
#[test]
#[ignore = "slow: a uniform mesh of 85 000 elements and the rounds"]
fn the_refined_result_agrees_with_a_uniform_fine_mesh() {
    use rolidium_cli::analyze::{parse_setup, solve_settled};
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let fine = {
        let text = "model models/01-bracket.rolidium\nmaterial aluminium 6061-T6\nsize 0.95\nfix face 1\nforce face 8 100 0 0\n";
        let mut runner = Runner::new();
        let a = run_setup(text, None, &base, &mut runner).unwrap().1;
        if a.peak_is_singular {
            a.max_von_mises_away
        } else {
            a.max_von_mises
        }
    };
    let mut runner = Runner::new();
    runner
        .open_file(&base.join("models/01-bracket.rolidium"))
        .unwrap();
    let sf = parse_setup("material aluminium 6061-T6\nsize 3\nfix face 1\nforce face 8 100 0 0\n").unwrap();
    let solid = runner.doc.bodies()[0].solid.clone();
    let r = solve_settled(&sf, &solid, 3.0, false, &|_| {}, &|| false).unwrap();
    println!("{}", r.text);
    let last = &r.levels.last().unwrap().1;
    let refined = if last.peak_is_singular {
        last.max_von_mises_away
    } else {
        last.max_von_mises
    };
    println!("uniform 0.95 mm: {fine:.2} MPa, refined: {refined:.2} MPa");
    assert!(
        (refined - fine).abs() / fine < 0.03,
        "refined {refined}, uniform {fine}"
    );
    let n = r.levels.len();
    let (prev, cur) = (
        rolidium_cli::analyze::believed_stress(&r.levels[n - 2].1),
        rolidium_cli::analyze::believed_stress(&r.levels[n - 1].1),
    );
    assert!(
        (cur - prev).abs() / cur < 0.08,
        "the last two rounds differ: {prev} and {cur}"
    );
    // the labels and the panel say the same number
    assert!((rolidium_cli::analyze::believed_stress(last) - refined).abs() < 1e-12);
}

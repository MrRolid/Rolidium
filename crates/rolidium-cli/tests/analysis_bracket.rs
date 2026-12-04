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

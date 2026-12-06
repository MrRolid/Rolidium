// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The forecast that the program gives before a strength analysis (the elements, the time, the memory) against what the calculation really makes: the elements of the first mesh within 1.5 times on the examples of the
//! program (and on the model of the tunnel, a private file whose path is in `ROLIDIUM_TEST_TUNNEL`), the elements of the finest mesh and the time of the whole calculation of the bracket within 1.5 and 2 times.

use rolidium_cli::analyze::{automatic_size, forecast, surface_of};
use std::path::{Path, PathBuf};

fn body_of(path: &Path) -> rolidium_kernel::Solid {
    let doc = rolidium_doc::Document::from_loaded(rolidium_doc::file::load_file(path).unwrap());
    doc.bodies()[0].solid.clone()
}

fn actual_first_mesh(solid: &rolidium_kernel::Solid, size: f64) -> usize {
    let surface = surface_of(solid, size).unwrap();
    let extra = rolidium_fea::netgen_mesh::curvature_sizes(&surface, size);
    rolidium_fea::netgen_mesh::mesh_body_netgen(&surface, size, &extra, &|| false)
        .unwrap()
        .tets
        .len()
}

fn within(what: &str, estimate: f64, actual: f64, factor: f64) {
    let r = estimate / actual;
    eprintln!("{what}: estimate {estimate:.0}, actual {actual:.0} ({r:.2} times)");
    assert!(
        r <= factor && r >= 1.0 / factor,
        "{what}: estimate {estimate:.0}, actual {actual:.0}"
    );
}

#[test]
fn the_elements_of_the_first_mesh_are_forecast_within_one_and_a_half_times() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/models");
    for name in [
        "01-bracket",
        "02-flange",
        "03-funnel",
        "04-turned-part",
        "05-box-with-pocket",
        "06-slotted-plate",
        "07-bent-tube",
    ] {
        let solid = body_of(&root.join(format!("{name}.rolidium")));
        let size = automatic_size(&solid).unwrap();
        let f = forecast(&solid, size).unwrap();
        within(
            name,
            f.estimate.elements as f64,
            actual_first_mesh(&solid, size) as f64,
            1.5,
        );
    }
}

/// The model of the tunnel (thin walls, 328 faces): 95 249 elements at the size that the program chooses.
#[test]
fn the_elements_of_the_tunnel_are_forecast_within_one_and_a_half_times() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_TUNNEL") else {
        eprintln!("ROLIDIUM_TEST_TUNNEL is not set: skipped");
        return;
    };
    let solid = body_of(Path::new(&p));
    let size = automatic_size(&solid).unwrap();
    let f = forecast(&solid, size).unwrap();
    within(
        "tunnel",
        f.estimate.elements as f64,
        actual_first_mesh(&solid, size) as f64,
        1.5,
    );
}

/// The whole calculation of the bracket (the first mesh and the rounds of the check): the elements of the finest mesh within 1.5 times and the time within twice of the forecast. On a machine that is busy the time is
/// longer than on a quiet one, so the forecast is in the middle of what was measured (13 s on a quiet machine, 30 s on one with a load of 17).
#[test]
#[ignore = "runs the whole analysis of the bracket (30 s)"]
fn the_whole_calculation_of_the_bracket_is_forecast_within_one_and_a_half_times_the_elements_and_twice_the_time(
) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/models/01-bracket.rolidium");
    let solid = body_of(&path);
    let size = 3.0;
    let f = forecast(&solid, size).unwrap();
    let setup = rolidium_cli::analyze::parse_setup(&format!(
        "model {}\nmaterial aluminium 6061-T6\nsize 3\nfix face 1\nforce face 8 100 0 0\n",
        path.display()
    ))
    .unwrap();
    let t = std::time::Instant::now();
    let r = rolidium_cli::analyze::solve_settled(&setup, &solid, size, false, &|_| {}, &|| false).unwrap();
    let seconds = t.elapsed().as_secs_f64();
    let finest = r.levels.iter().map(|l| l.1.stats.elements).max().unwrap();
    within(
        "bracket first mesh",
        f.estimate.elements as f64,
        r.levels[0].1.stats.elements as f64,
        1.5,
    );
    within(
        "bracket finest mesh",
        f.estimate.elements_max as f64,
        finest as f64,
        1.5,
    );
    within("bracket time", f.estimate.seconds, seconds, 2.0);
}

/// The whole calculation of the model of the tunnel (a private file: `ROLIDIUM_TEST_TUNNEL`): 95 249 elements in the first mesh, 139 000 in the finest, 5 minutes on a machine with a load of 17 and about 90 s on a quiet one.
#[test]
#[ignore = "runs the whole analysis of the model of the tunnel (minutes)"]
fn the_whole_calculation_of_the_tunnel_is_forecast_within_one_and_a_half_times_the_elements_and_twice_the_time(
) {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_TUNNEL") else {
        eprintln!("ROLIDIUM_TEST_TUNNEL is not set: skipped");
        return;
    };
    let solid = body_of(Path::new(&p));
    let size = automatic_size(&solid).unwrap();
    let f = forecast(&solid, size).unwrap();
    let setup =
        rolidium_cli::analyze::parse_setup("material PLA\nfix face 21\nforce face 61 0 0 -10000\n").unwrap();
    let t = std::time::Instant::now();
    let r = rolidium_cli::analyze::solve_settled(&setup, &solid, size, false, &|_| {}, &|| false).unwrap();
    let seconds = t.elapsed().as_secs_f64();
    let finest = r.levels.iter().map(|l| l.1.stats.elements).max().unwrap();
    within(
        "tunnel first mesh",
        f.estimate.elements as f64,
        r.levels[0].1.stats.elements as f64,
        1.5,
    );
    within(
        "tunnel finest mesh",
        f.estimate.elements_max as f64,
        finest as f64,
        1.5,
    );
    within("tunnel time", f.estimate.seconds, seconds, 2.0);
}

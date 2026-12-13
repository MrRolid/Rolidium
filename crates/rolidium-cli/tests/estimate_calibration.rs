// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The estimate of the elements before the meshing against the real mesh (D181): on a bolt with a thread (narrow faces) and on a plain block the estimate told before the
//! meshing must not be far under the real mesh, or "Use elements of ..." of the forecast leads to a refusal after the meshing.
use rolidium_cli::Runner;

/// A bolt: a core and a thread swept along a helix, joined.
const BOLT: &str = "cylinder 9.6 30 at 0 0 0
helix radius 10 pitch 3 height 21 at 0 0 4
sketch xz 0
line 9.5 3.2 11.2 4
line 11.2 4 9.5 4.8
line 9.5 4.8 9.5 3.2
sweep 0 curve 1 new
combine merge 1 2";

fn measure(script: &str, sizes: &[f64]) -> Vec<(f64, usize, usize, usize)> {
    let mut r = Runner::new();
    r.quiet = true;
    r.run_script(script).unwrap_or_else(|e| panic!("{e}"));
    let solid = r.doc.bodies()[0].solid.clone();
    sizes
        .iter()
        .map(|&s| {
            let f = rolidium_cli::analyze::forecast(&solid, s).unwrap();
            let surface = rolidium_cli::analyze::surface_of(&solid, s).unwrap();
            let m = rolidium_fea::netgen_mesh::mesh_body_netgen(&surface, s, &[], &|| false).unwrap();
            println!(
                "size {s}: estimate {} elements ({} nodes), mesh {} elements, {} nodes: nodes {:.2} of the estimate",
                f.estimate.elements,
                (f.estimate.elements as f64 * rolidium_fea::machine::NODES_PER_ELEMENT) as usize,
                m.tets.len(),
                m.nodes.len(),
                m.nodes.len() as f64 / (f.estimate.elements as f64 * rolidium_fea::machine::NODES_PER_ELEMENT)
            );
            (s, f.estimate.elements, m.tets.len(), m.nodes.len())
        })
        .collect()
}

fn within_the_margin_of_the_offer(script: &str, sizes: &[f64]) {
    for (s, est, _, nodes) in measure(script, sizes) {
        let told = est as f64 * rolidium_fea::machine::NODES_PER_ELEMENT;
        // the real mesh may have more nodes than told, but not more than the room the size offered before the meshing leaves
        assert!(
            nodes as f64 <= rolidium_cli::analyze::OFFER_MARGIN * told,
            "size {s}: {nodes} nodes, the estimate {told:.0}"
        );
        // and the estimate is not far over the mesh either
        assert!(
            nodes as f64 >= 0.3 * told,
            "size {s}: {nodes} nodes, the estimate {told:.0}"
        );
    }
}

#[test]
fn the_estimate_of_a_bolt_with_a_thread_is_within_the_margin() {
    within_the_margin_of_the_offer(BOLT, &[1.6, 1.0]);
}

#[test]
fn the_estimate_of_a_block_is_within_the_margin() {
    within_the_margin_of_the_offer("box 60 40 20", &[3.0, 2.0, 1.82]);
}

/// A size offered before the meshing gives a mesh that fits: the first mesh at the offered size is within the memory the offer was made for (the free memory is told).
#[test]
fn the_size_offered_before_the_meshing_fits_after_it() {
    let mut r = Runner::new();
    r.quiet = true;
    r.run_script("box 60 40 20").unwrap();
    let solid = r.doc.bodies()[0].solid.clone();
    // a free memory in which elements of 0.8 mm do not fit (the reserve and a few hundred MB)
    std::env::set_var("ROLIDIUM_TEST_FREE_MB", "1500");
    std::env::set_var("ROLIDIUM_TEST_TOTAL_MB", "64000");
    let f = rolidium_cli::analyze::forecast(&solid, 0.8).unwrap();
    assert!(f.too_big && f.anyway, "{f:?}");
    let offered = f.suggested_size.unwrap();
    assert!(offered > 0.8, "{offered}");
    let surface = rolidium_cli::analyze::surface_of(&solid, offered).unwrap();
    let m = rolidium_fea::netgen_mesh::mesh_body_netgen(&surface, offered, &[], &|| false).unwrap();
    let need = rolidium_fea::machine::memory_for_nodes_mb(m.nodes.len());
    assert!(
        rolidium_fea::machine::fits_in_memory(need, 1500.0),
        "offered {offered} mm: {} nodes need {need:.0} MB",
        m.nodes.len()
    );
    // the same estimate without the reserve fits: no refusal
    let g = rolidium_cli::analyze::forecast(&solid, offered).unwrap();
    assert!(!g.too_big, "{g:?}");
    std::env::remove_var("ROLIDIUM_TEST_FREE_MB");
    std::env::remove_var("ROLIDIUM_TEST_TOTAL_MB");
}

/// The estimate against the mesh of the first body of a file named by `ROLIDIUM_TEST_CALIBRATE` at the sizes of `ROLIDIUM_TEST_CALIBRATE_SIZES` (a measurement, not a check).
#[test]
#[ignore]
fn measure_a_file() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_CALIBRATE") else {
        eprintln!("ROLIDIUM_TEST_CALIBRATE is not set: skipped");
        return;
    };
    let sizes: Vec<f64> = std::env::var("ROLIDIUM_TEST_CALIBRATE_SIZES")
        .unwrap_or_else(|_| "3 2".into())
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let doc =
        rolidium_doc::Document::from_loaded(rolidium_doc::file::load_file(std::path::Path::new(&p)).unwrap());
    for (i, b) in doc.bodies().iter().enumerate() {
        for &s in &sizes {
            let f = rolidium_cli::analyze::forecast(&b.solid, s).unwrap();
            let surface = rolidium_cli::analyze::surface_of(&b.solid, s).unwrap();
            match rolidium_fea::netgen_mesh::mesh_body_netgen(&surface, s, &[], &|| false) {
                Ok(m) => println!(
                    "body {}: size {s}: estimate {} elements, mesh {} elements, {} nodes: nodes {:.2} of the estimate",
                    i + 1,
                    f.estimate.elements,
                    m.tets.len(),
                    m.nodes.len(),
                    m.nodes.len() as f64 / (f.estimate.elements as f64 * rolidium_fea::machine::NODES_PER_ELEMENT)
                ),
                Err(e) => println!("body {}: size {s}: estimate {} elements, mesh failed: {e}", i + 1, f.estimate.elements),
            }
        }
    }
}

/// The estimate against the mesh of the scripts named by `ROLIDIUM_TEST_CALIBRATE_SCRIPTS` (a measurement, not a check).
#[test]
#[ignore]
fn measure_scripts() {
    let Ok(list) = std::env::var("ROLIDIUM_TEST_CALIBRATE_SCRIPTS") else {
        return;
    };
    let sizes: Vec<f64> = std::env::var("ROLIDIUM_TEST_CALIBRATE_SIZES")
        .unwrap_or_else(|_| "3 2".into())
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    for p in list.split_whitespace() {
        let text: String = std::fs::read_to_string(p)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("save") && !l.starts_with("export"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut r = Runner::new();
        r.quiet = true;
        if let Err(e) = r.run_script(&text) {
            println!("{p}: {e}");
            continue;
        }
        let solid = r.doc.bodies()[0].solid.clone();
        let ext = solid.volume().unwrap().abs().cbrt();
        for &k in &sizes {
            let s = (ext * k / 20.0 * 100.0).round() / 100.0;
            let f = rolidium_cli::analyze::forecast(&solid, s).unwrap();
            let surface = rolidium_cli::analyze::surface_of(&solid, s).unwrap();
            match rolidium_fea::netgen_mesh::mesh_body_netgen(&surface, s, &[], &|| false) {
                Ok(m) => println!(
                    "RESULT {p} size {s}: estimate {} mesh {} nodes {} ratio {:.2}",
                    f.estimate.elements,
                    m.tets.len(),
                    m.nodes.len(),
                    m.tets.len() as f64 / f.estimate.elements as f64
                ),
                Err(e) => println!("{p} size {s}: {e}"),
            }
        }
    }
}

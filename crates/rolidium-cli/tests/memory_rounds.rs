// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The guard of the memory in the rounds of the check of the settling (D181): before every finer round its estimate is judged by the rule of the first mesh, and a round that
//! does not fit ends the rounds with the sentence of the memory; the result of the meshes that are there stays (it is not a refusal). "Calculate anyway" starts a first mesh
//! that does not fit in the free memory. The free memory is told to the program (`ROLIDIUM_TEST_FREE_MB`), so this file holds one test.
use rolidium_cli::analyze::{solve_settled_with, Ended, FaceRef, LoadKind, SettleOptions, SetupFile};
use rolidium_cli::Runner;
use rolidium_fea::material::by_name;

#[test]
fn a_round_that_does_not_fit_ends_the_rounds_and_the_result_stays() {
    let mut r = Runner::new();
    r.quiet = true;
    // a bar held at one end and bent at the other (the stress near the support gives places to refine)
    r.run_script("box 100 10 10").unwrap();
    let solid = r.doc.bodies()[0].solid.clone();
    let sf = SetupFile {
        body: 1,
        material: by_name("steel S235"),
        size: Some(2.5),
        supports: vec![(FaceRef::Near([0.0, 5.0, 5.0]), [true; 3])],
        loads: vec![(
            FaceRef::Near([100.0, 5.0, 5.0]),
            LoadKind::Force([0.0, 0.0, -100.0]),
        )],
        ..Default::default()
    };
    // first without a limit: the nodes of the first mesh
    let quick = solve_settled_with(
        &sf,
        &solid,
        2.5,
        true,
        &SettleOptions::default(),
        &|_| {},
        &|| false,
    )
    .unwrap();
    let nodes = quick.levels[0].1.stats.nodes;
    let need = rolidium_fea::machine::memory_for_nodes_mb(nodes);
    // a free memory where the first mesh just fits and any finer one does not
    let free = need * rolidium_fea::machine::MEMORY_MARGIN + rolidium_fea::machine::MEMORY_RESERVE_MB + 5.0;
    std::env::set_var("ROLIDIUM_TEST_FREE_MB", format!("{free}"));
    std::env::set_var("ROLIDIUM_TEST_TOTAL_MB", "64000");
    // the forecast before the meshing may tell more than the real mesh: "Calculate anyway" starts the first mesh, the rounds keep to the rule
    let options = SettleOptions {
        anyway: true,
        ..Default::default()
    };
    let s = solve_settled_with(&sf, &solid, 2.5, false, &options, &|_| {}, &|| false).unwrap();
    println!("{}", s.text);
    assert_eq!(s.levels.len(), 1, "no finer mesh fits");
    assert!(matches!(s.ended, Ended::Memory { .. }), "{:?}", s.ended);
    assert!(
        s.text
            .contains("a further refinement would not fit in the memory (needs about"),
        "{}",
        s.text
    );
    // nothing was compared: the result is not checked, and it is a result
    assert_eq!(s.settled, None);
    assert!(s.levels[0].1.max_von_mises > 0.0);
    // without "Calculate anyway" a free memory far below the first mesh refuses it before anything is calculated, with the size that fits and the offer to calculate anyway
    std::env::set_var("ROLIDIUM_TEST_FREE_MB", "1100");
    let e = match solve_settled_with(
        &sf,
        &solid,
        1.0,
        false,
        &SettleOptions::default(),
        &|_| {},
        &|| false,
    ) {
        Err(e) => e,
        Ok(_) => panic!("the calculation was started"),
    };
    let refusal = rolidium_fea::refusal::refusal_for(&e).expect("a refusal of the memory");
    assert!(
        refusal.anyway && refusal.memory.is_some() && refusal.suggested_size.is_some_and(|s| s > 1.0),
        "{refusal:?}"
    );
    // a machine whose whole memory is below the need: no "Calculate anyway"
    std::env::set_var("ROLIDIUM_TEST_TOTAL_MB", "200");
    let e = match solve_settled_with(
        &sf,
        &solid,
        1.0,
        false,
        &SettleOptions::default(),
        &|_| {},
        &|| false,
    ) {
        Err(e) => e,
        Ok(_) => panic!("the calculation was started"),
    };
    let refusal = rolidium_fea::refusal::refusal_for(&e).expect("a refusal of the memory");
    assert!(!refusal.anyway, "{refusal:?}");
    std::env::remove_var("ROLIDIUM_TEST_FREE_MB");
    std::env::remove_var("ROLIDIUM_TEST_TOTAL_MB");
}

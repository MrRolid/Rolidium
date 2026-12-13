// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The same body, the same supports and the same load in steel and in a plastic (D179). The stress of a linear calculation does not depend on the stiffness, only a
//! little on the Poisson ratio; the movements go with one over the modulus; the safeties are the strengths over the same stress and follow the same rule (both
//! safeties, or one, in both materials), the loads at yield go with the safeties, and the thinnest wall is the same. Before, the check of a part with a large safety
//! stopped after the first mesh in steel and went on in the plastic: the meshes, the stress, the singular places and the wall differed.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::time::Duration;

struct Run {
    text: String,
    a: rolidium_fea::analysis::Analysis,
    meshes: Vec<usize>,
}

fn run(s: &mut Server, material: &str) -> Run {
    let r = s
        .call_tool(
            "analyze",
            &json!({"body": 1, "material": material, "fix": "-x", "force": "+x 0 0 -60", "image": false}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let last = rolidium_cli::analyze::take_last_result().expect("the result");
    let meshes = last.settled.levels.iter().map(|l| l.1.stats.elements).collect();
    let a = last.settled.levels.last().unwrap().1.clone();
    Run {
        text: r.text,
        a,
        meshes,
    }
}

#[test]
fn steel_and_a_plastic_give_the_same_stress_the_same_meshes_and_the_same_wall() {
    let dir = std::env::temp_dir().join(format!("rolidium-two-materials-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(1200)).unwrap();
    // a plate 100 x 40 x 4 mm: held at one end, pushed down at the other
    let r = s
        .call_tool("add_box", &json!({"x": 100.0, "y": 40.0, "z": 4.0}))
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let steel = run(&mut s, "steel S235");
    let pla = run(&mut s, "PLA");
    let (ms, mp) = (
        rolidium_materials::by_any_name("steel S235").unwrap(),
        rolidium_materials::by_any_name("PLA").unwrap(),
    );
    println!(
        "steel: meshes {:?}, {:.2} MPa ({:.2} believed), {:.4} mm, safety {:.3} / {:.3}, wall {:.3}",
        steel.meshes,
        steel.a.max_von_mises,
        steel.a.max_von_mises_away,
        steel.a.max_displacement,
        steel.a.safety,
        steel.a.safety_with_singular,
        steel.a.wall_thinnest
    );
    println!(
        "PLA: meshes {:?}, {:.2} MPa ({:.2} believed), {:.4} mm, safety {:.3} / {:.3}, wall {:.3}",
        pla.meshes,
        pla.a.max_von_mises,
        pla.a.max_von_mises_away,
        pla.a.max_displacement,
        pla.a.safety,
        pla.a.safety_with_singular,
        pla.a.wall_thinnest
    );
    let near = |x: f64, y: f64, tol: f64| (x - y).abs() <= tol * x.abs().max(y.abs());
    // the same rounds of finer meshes: the first is the same, the finer ones follow the error of the stress, which differs only by the Poisson ratio
    assert_eq!(
        steel.meshes.len(),
        pla.meshes.len(),
        "{:?} {:?}",
        steel.meshes,
        pla.meshes
    );
    assert_eq!(steel.meshes[0], pla.meshes[0]);
    for (a, b) in steel.meshes.iter().zip(&pla.meshes) {
        assert!(
            near(*a as f64, *b as f64, 0.03),
            "{:?} {:?}",
            steel.meshes,
            pla.meshes
        );
    }
    // the stress: only the Poisson ratio differs
    assert!(
        near(steel.a.max_von_mises, pla.a.max_von_mises, 0.03),
        "the largest stress"
    );
    assert!(
        near(steel.a.max_von_mises_away, pla.a.max_von_mises_away, 0.03),
        "the stress that is believed"
    );
    // the movement goes with one over the modulus
    let scaled = steel.a.max_displacement * ms.e / mp.e;
    assert!(
        near(scaled, pla.a.max_displacement, 0.03),
        "{scaled} against {}",
        pla.a.max_displacement
    );
    // the safeties: the strengths over the same stress
    let k = mp.yield_strength / ms.yield_strength;
    assert!(
        near(steel.a.safety * k, pla.a.safety, 0.03),
        "the safety without the places left out"
    );
    assert!(
        near(steel.a.safety_with_singular * k, pla.a.safety_with_singular, 0.03),
        "the safety with them"
    );
    // the same rule: both safeties in both materials, or one in both
    let (bs, bp) = (
        rolidium_cli::verdict::both_safeties(&steel.a),
        rolidium_cli::verdict::both_safeties(&pla.a),
    );
    assert_eq!(bs.is_some(), bp.is_some(), "{bs:?} {bp:?}");
    assert_eq!(steel.a.peak_is_singular, pla.a.peak_is_singular);
    // the load at yield follows the lower safety in both
    for run in [&steel, &pla] {
        let lower = rolidium_cli::verdict::both_safeties(&run.a).map_or(run.a.safety, |(_, with)| with);
        assert!(
            run.text.contains(&format!(
                "{} times the load given",
                rolidium_cli::verdict::times_text(lower)
            )),
            "{}",
            run.text
        );
    }
    // the thinnest wall is the same
    assert!(
        (steel.a.wall_thinnest - pla.a.wall_thinnest).abs() < 1e-9,
        "{} {}",
        steel.a.wall_thinnest,
        pla.a.wall_thinnest
    );
    let _ = std::fs::remove_dir_all(&dir);
}

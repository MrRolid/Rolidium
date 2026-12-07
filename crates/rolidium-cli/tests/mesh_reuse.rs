// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The first mesh of a body is made once: a second calculation of the same surface with the same size of the elements (another load, another support) takes the mesh of the first and gives the same numbers (D148).

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::material::by_name;
use rolidium_fea::surface::SurfaceIndex;
use rolidium_fea::{analyze, Load, Setup, Support};
use std::time::Duration;

#[test]
fn the_second_calculation_of_the_same_body_and_size_does_not_mesh_again() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/models");
    let mut s = Server::new(Some(&root), Duration::from_secs(120)).unwrap();
    assert!(
        !s.call_tool(
            "open_document",
            &serde_json::json!({"path": "01-bracket.rolidium"})
        )
        .unwrap()
        .is_error
    );
    let solid = s.runner.doc.bodies()[0].solid.clone();
    let size = 3.7;
    let surface = surface_of(&solid, size).unwrap();
    let index = SurfaceIndex::new(&surface, size);
    let face = |p: [f64; 3]| surface.face_of_tri[index.closest(p).1 as usize];
    let (hold, top) = (face([40.0, -20.0, 5.0]), face([2.5, -20.0, 45.0]));
    let setup = |f: f64| Setup {
        material: by_name("steel S235").unwrap(),
        size,
        supports: vec![Support {
            face: hold,
            x: true,
            y: true,
            z: true,
        }],
        loads: vec![Load::Force {
            face: top,
            force: [f, 0.0, 0.0],
        }],
        print: None,
        refine: Vec::new(),
    };
    let a = analyze(&surface, &setup(100.0), &|| false).unwrap();
    let b = analyze(&surface, &setup(200.0), &|| false).unwrap();
    assert!(b.stats.mesh_reused, "the second calculation made the mesh again");
    assert!(
        b.stats.mesh_s < 0.2 * a.stats.mesh_s.max(0.01),
        "{} s against {} s",
        b.stats.mesh_s,
        a.stats.mesh_s
    );
    assert_eq!(a.stats.elements, b.stats.elements);
    // the same mesh: twice the load gives exactly twice the stress and the movement (to the rounding of the solution)
    assert!(
        (b.max_von_mises / a.max_von_mises - 2.0).abs() < 1e-9,
        "{} {}",
        a.max_von_mises,
        b.max_von_mises
    );
    // another size is another mesh
    let c = analyze(
        &surface_of(&solid, 3.2).unwrap(),
        &Setup {
            size: 3.2,
            ..setup(100.0)
        },
        &|| false,
    );
    if let Ok(c) = c {
        assert!(!c.stats.mesh_reused);
    }
}

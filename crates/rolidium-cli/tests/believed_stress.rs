// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The stress that is believed (the safety follows it) is taken away from the places that are left out (the end of a support, a force with no width, a sharp inner edge): the largest one lies at least
//! `BELIEF_MARGIN` reaches of the zone from the singular curve, not in the zone and not on its edge (D148). In 0.5.0-rc.1 the mark of the smallest safety of the bracket lay on the yellow mark of the end of the support.

use rolidium_cli::analyze::surface_of;
use rolidium_cli::mcp::Server;
use rolidium_fea::analysis::BELIEF_MARGIN;
use rolidium_fea::material::by_name;
use rolidium_fea::singular::{singular_pieces, Zone};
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
fn the_believed_stress_of_the_bracket_is_not_in_the_zone_of_the_support_nor_on_its_edge() {
    let solid = bracket();
    for (hold_at, label) in [
        ([40.0, -20.0, 5.0], "the top of the plate"),
        ([30.0, -20.0, 0.0], "the bottom of the plate"),
    ] {
        for size in [3.0, 2.4] {
            let surface = surface_of(&solid, size).unwrap();
            let index = SurfaceIndex::new(&surface, size);
            let face = |p: [f64; 3]| surface.face_of_tri[index.closest(p).1 as usize];
            let (hold, load) = (face(hold_at), face([2.5, -20.0, 45.0]));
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
            let pieces = singular_pieces(&surface, &[hold], size);
            let zone = Zone::new(&pieces, true);
            let nearness = zone.nearness(a.max_von_mises_away_at);
            println!("{label}, size {size}: believed {:.2} MPa at {:?}, {nearness:.2} reaches from the singular curve; the largest of all {:.2}", a.max_von_mises_away, a.max_von_mises_away_at, a.max_von_mises);
            assert!(
                nearness >= BELIEF_MARGIN - 1e-9,
                "{label} {size}: the believed stress is {nearness:.2} reaches from the singular curve"
            );
            // and not in what the yellow marks name: the singular places of the report are further than a reach from it
            assert!(a.max_von_mises_away > 0.0 && a.max_von_mises_away <= a.max_von_mises + 1e-9);
        }
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Rules of the conversion of a mesh to a solid: a free-form (organic) model is refused at once with a sentence, parts that touch along an edge are separated and a solid is
//! made of each piece, and a part with details as small as the accuracy still becomes a solid (it is made with a finer accuracy and says so).
use rolidium_doc::{Command, Document, NewMesh};
use rolidium_mesh::check::merge_vertices;
use rolidium_mesh::{gen, TriMesh};
use std::sync::Arc;

fn doc_with(m: TriMesh) -> (Document, u64) {
    let mut d = Document::new();
    d.apply(Command::AddMeshes {
        meshes: vec![NewMesh {
            name: "m".into(),
            mesh: Arc::new(m),
            verified: true,
        }],
    })
    .unwrap();
    let id = d.meshes()[0].id;
    (d, id)
}

fn convert(d: &mut Document, id: u64) -> Result<rolidium_doc::Computed, rolidium_doc::DocError> {
    d.apply(Command::ConvertMesh {
        body: id,
        tolerance: 0.02,
        round: false,
        keep: false,
    })
}

#[test]
fn a_free_shape_is_refused_in_a_moment_with_a_sentence() {
    // a ball with a rough surface: every triangle looks another way
    let mut m = gen::sphere(20.0, 40_000);
    let mut seed = 12345u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5
    };
    for p in &mut m.positions {
        let k = 1.0 + 0.04 * rnd();
        *p = [p[0] * k as f32, p[1] * k as f32, p[2] * k as f32];
    }
    let (mut d, id) = doc_with(m);
    let t = std::time::Instant::now();
    let e = convert(&mut d, id).expect_err("an organic model is refused");
    assert!(e.to_string().contains("Organic model, it stays a mesh"), "{e}");
    assert!(t.elapsed().as_secs_f64() < 15.0, "{:?}", t.elapsed());
    assert_eq!(d.meshes().len(), 1, "the mesh is still there");
}

#[test]
fn two_cubes_that_touch_along_an_edge_become_two_solids() {
    let a = gen::box_mesh(10.0, 10.0, 10.0, 1);
    let mut m = a.clone();
    let base = m.positions.len() as u32;
    m.positions
        .extend(a.positions.iter().map(|p| [p[0] + 10.0, p[1] + 10.0, p[2]]));
    m.triangles.extend(
        a.triangles
            .iter()
            .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
    );
    merge_vertices(&mut m, 1e-6);
    let (mut d, id) = doc_with(m);
    let c = convert(&mut d, id).unwrap();
    assert_eq!(d.bodies().len(), 2);
    for b in d.bodies() {
        assert!((b.solid.volume().unwrap() - 1000.0).abs() < 0.5);
    }
    assert!(
        c.notice.unwrap().contains("separated"),
        "the notice says what was done"
    );
}

/// The accuracy decides whether the round faces of a mesh are recognised: the points of a mesh exported with a coarse tolerance lie a little off the surface they belong to (0.046 mm
/// in the turned part of the person who tested, which came out as 11 773 flat faces at 0.02 mm), so the facets of a cylinder whose points lie 0.03 mm off are flat strips at 0.02 mm and a
/// cylinder at 0.05 mm.
#[test]
fn the_accuracy_larger_than_the_error_of_the_points_gives_the_round_faces_a_smaller_one_does_not() {
    let mut m = rolidium_mesh::gen::cylinder(5.0, 20.0, 24);
    // the points of the side are moved 0.03 mm along the radius, one out and the next in
    for (i, p) in m.positions.iter_mut().enumerate() {
        let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
        if r > 1.0 {
            let k = 1.0 + if i % 2 == 0 { 0.03 } else { -0.03 } / r;
            p[0] *= k;
            p[1] *= k;
        }
    }
    let stop = || false;
    let (_, fine) = rolidium_doc::meshsolid::solid_from_mesh(&m, 0.02, false, &stop).unwrap();
    let (solid, coarse) = rolidium_doc::meshsolid::solid_from_mesh(&m, 0.05, false, &stop).unwrap();
    assert_eq!(
        fine.stats.cylinders, 0,
        "no cylinder at 0.02 mm: {:?}",
        fine.stats
    );
    assert!(
        coarse.stats.cylinders >= 1,
        "the side is a cylinder at 0.05 mm: {:?}",
        coarse.stats
    );
    let v = m.signed_volume();
    assert!((solid.volume().unwrap() - v).abs() < 0.02 * v.abs());
}

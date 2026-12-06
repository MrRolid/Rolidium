// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The reference of the setup to a face (a point on it and the way it faces) must lead back to the same face on every face of every example. The window makes the reference from the mesh that it shows, the
//! analysis looks the face up on its own mesh of the surface, made for another size of elements.

use rolidium_cli::analyze::{face_reference, surface_of};
use rolidium_fea::surface::SurfaceIndex;
use std::path::PathBuf;

fn files() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut v: Vec<PathBuf> = Vec::new();
    for dir in [
        "models",
        "demos/01-electronics-box",
        "demos/02-hose-adapter",
        "demos/03-knurled-knob",
        "demos/04-finger-joint-box",
        "demos/05-bearing-block",
        "demos/06-stepper-motor",
        "demos/07-linear-guide",
        "demos/08-machine-vise",
        "demos/09-spindle-mount",
        "demos/10-cnc-router",
    ] {
        if let Ok(rd) = std::fs::read_dir(root.join(dir)) {
            for e in rd.flatten() {
                if e.path().extension().is_some_and(|x| x == "rolidium") {
                    v.push(e.path());
                }
            }
        }
    }
    v.sort();
    v
}

/// (faces, faces that were not found again, the first few of them)
fn check(path: &std::path::Path, deviation: f64, size: f64) -> (usize, Vec<String>) {
    let loaded = rolidium_doc::file::load_file(path).unwrap();
    let doc = rolidium_doc::Document::from_loaded(loaded);
    let (mut faces, mut bad) = (0, Vec::new());
    for b in doc.bodies() {
        let solid = &b.solid;
        let shown = solid.mesh(deviation, 10f64.to_radians()).unwrap();
        let surface = surface_of(solid, size).unwrap();
        let index = SurfaceIndex::new(&surface, size);
        let mut ids: Vec<u32> = shown.tri_face.clone();
        ids.sort_unstable();
        ids.dedup();
        for f in ids {
            faces += 1;
            let r = if std::env::var("ROLIDIUM_OLDREF").is_ok() {
                first_triangle(&shown, f)
            } else {
                face_reference(&shown.positions, &shown.indices, &shown.tri_face, f)
            };
            let Some((p, n)) = r else {
                bad.push(format!("{} #{f}: no reference", b.name));
                continue;
            };
            match rolidium_cli::analyze::face_found(&surface, &index, p, n, size) {
                Some(g) if g == f => {}
                Some(g) => bad.push(format!("{} #{f}: found as #{g}", b.name)),
                None => {
                    let (g, d, c) = rolidium_cli::analyze::reference_fit(&surface, &index, p, n);
                    bad.push(format!(
                        "{} #{f}: not found (nearest #{g}, {d:.4} mm, cos {c:.2})",
                        b.name
                    ));
                }
            }
        }
    }
    (faces, bad)
}

#[test]
fn every_face_of_every_example_is_found_again_by_its_reference() {
    let mut total = 0;
    let mut all_bad: Vec<String> = Vec::new();
    for f in files() {
        for (dev, size) in [(0.02, 3.0), (0.02, 1.0), (0.05, 3.0)] {
            let (n, bad) = check(&f, dev, size);
            if dev == 0.02 && size == 3.0 {
                total += n;
            }
            for b in bad {
                all_bad.push(format!(
                    "{} (dev {dev}, size {size}): {b}",
                    f.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    eprintln!("{total} faces");
    assert!(
        all_bad.is_empty(),
        "{} lost: {:#?}",
        all_bad.len(),
        &all_bad[..all_bad.len().min(30)]
    );
}

/// The copy of the model of the tunnel (a private file, so the path comes from the environment) has 328 faces and they are all found again.
#[test]
fn every_face_of_the_tunnel_is_found_again() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_TUNNEL") else {
        eprintln!("ROLIDIUM_TEST_TUNNEL is not set: skipped");
        return;
    };
    for (dev, size) in [(0.02, 3.23), (0.02, 1.5), (0.05, 3.23)] {
        let (n, bad) = check(std::path::Path::new(&p), dev, size);
        assert_eq!(n, 328);
        assert!(
            bad.is_empty(),
            "dev {dev} size {size}: {} lost: {:#?}",
            bad.len(),
            &bad[..bad.len().min(30)]
        );
    }
}

/// The reference that the window made before: the middle of the first triangle of the face.
fn first_triangle(m: &rolidium_kernel::Mesh, face: u32) -> Option<([f64; 3], [f64; 3])> {
    let t = (0..m.tri_face.len()).find(|t| m.tri_face[*t] == face)?;
    let p = |k: usize| m.positions[m.indices[3 * t + k] as usize];
    let c = (p(0) + p(1) + p(2)) / 3.0;
    let n = (p(1) - p(0)).cross(p(2) - p(0)).normalize_or_zero();
    Some((
        [f64::from(c.x), f64::from(c.y), f64::from(c.z)],
        [f64::from(n.x), f64::from(n.y), f64::from(n.z)],
    ))
}

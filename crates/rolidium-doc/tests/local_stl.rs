// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The conversion of the private STL files (ignored; nothing of them is in the repository). `ROLIDIUM_STL=<file> cargo test --release -p rolidium-doc --test local_stl -- --ignored --nocapture`
use rolidium_doc::{Command, Document, NewMesh};
use std::sync::Arc;
use std::time::Instant;

#[test]
#[ignore]
fn the_conversion_of_a_private_file() {
    let Ok(path) = std::env::var("ROLIDIUM_STL") else {
        return;
    };
    let bytes = std::fs::read(&path).unwrap();
    let t = Instant::now();
    let mut m = rolidium_mesh::stl::parse(&bytes).unwrap();
    let tol = rolidium_mesh::check::merge_tolerance(&m);
    rolidium_mesh::check::merge_vertices(&mut m, tol);
    let imp = t.elapsed().as_secs_f64();
    let rep = rolidium_mesh::check::check(&m);
    eprintln!("{path}: {} triangles, import {imp:.2} s, open {} non-manifold {} inconsistent {} pieces {} degenerate {} volume {:.1}", m.triangles.len(), rep.open_edges, rep.non_manifold_edges, rep.inconsistent_edges, rep.components, rep.degenerate, m.signed_volume());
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
    let t = Instant::now();
    let r = d.apply(Command::ConvertMesh {
        body: id,
        tolerance: std::env::var("ROLIDIUM_TOL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.02),
        round: false,
        keep: false,
    });
    let secs = t.elapsed().as_secs_f64();
    match r {
        Ok(c) => {
            let b = &d.bodies()[0];
            let rep = rolidium_doc::meshes::conversion_report(b.id).unwrap();
            eprintln!("converted in {secs:.2} s: kinds {:?} single {} ({:.1} %) deviation {:.4} route {} volume {:.1} vs {:.1} {}", rep.kinds, rep.single, rep.single_share * 100.0, rep.max_deviation, rep.route, rep.volume_mesh, rep.volume_solid, c.notice.unwrap_or_default());
        }
        Err(e) => eprintln!("refused after {secs:.2} s: {e}"),
    }
}

/// E1 (a private file): converted, a vertical edge rounded, then the walls of the body pulled one after another (twice, as "Up to" twice does); every refusal is printed.
/// `ROLIDIUM_STL=<file> cargo test --release -p rolidium-doc --test local_stl -- --ignored --nocapture pull_after_a_round`
#[test]
#[ignore]
fn pull_after_a_round_of_a_private_file() {
    use rolidium_doc::PullMode;
    let Ok(path) = std::env::var("ROLIDIUM_STL") else {
        return;
    };
    let bytes = std::fs::read(&path).unwrap();
    let mut m = rolidium_mesh::stl::parse(&bytes).unwrap();
    let tol = rolidium_mesh::check::merge_tolerance(&m);
    rolidium_mesh::check::merge_vertices(&mut m, tol);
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
    d.apply(Command::ConvertMesh {
        body: id,
        tolerance: 0.02,
        round: false,
        keep: false,
    })
    .unwrap();
    let body = d.bodies()[0].id;
    let solid = d.body(body).unwrap().solid.clone();
    println!("converted: {} faces", solid.face_count());
    // vertical straight edges between two flat faces
    let mut verticals = Vec::new();
    for e in solid.edges() {
        let i = solid.edge_info(e).unwrap();
        if i.kind == rolidium_kernel::EdgeKind::Line
            && ((i.end - i.start).normalize().z.abs() > 0.999)
            && i.length > 3.0
        {
            verticals.push((e, i.length));
        }
    }
    println!("vertical edges: {}", verticals.len());
    for (e, len) in verticals.iter().take(12) {
        let e_id = *e;
        let mut dd = d.clone();
        let r = dd.apply(Command::FilletEdges {
            body,
            edges: vec![e.0],
            size: 2.0,
            chamfer: false,
        });
        println!(
            "round of edge {} (length {len:.1}): {:?}",
            e.0,
            r.as_ref().map(|_| "ok").map_err(|e| e.to_string())
        );
        if r.is_err() {
            continue;
        }
        let solid = dd.body(body).unwrap().solid.clone();
        let faces: Vec<_> = solid
            .faces()
            .filter(|f| {
                solid
                    .face_info(*f)
                    .map(|i| i.kind == rolidium_kernel::FaceKind::Plane)
                    .unwrap_or(false)
            })
            .collect();
        for f in faces.iter().take(40) {
            let mut d3 = dd.clone();
            for pass in 0..2 {
                let cur = d3.body(body).unwrap().solid.clone();
                // the same wall again: found by its plane
                let Some(face) = cur.faces().find(|g| {
                    let (a, b) = (cur.face_info(*g), solid.face_info(*f));
                    match (a, b) {
                        (Ok(a), Ok(b)) => {
                            a.kind == b.kind
                                && a.normal.dot(b.normal) > 0.999
                                && ((a.origin - b.origin).dot(b.normal)).abs() < 0.5 + pass as f64 * 3.0
                        }
                        _ => false,
                    }
                }) else {
                    break;
                };
                let dist = [2.0, 6.0, -2.0, 12.0, -6.0][(f.0 as usize + pass) % 5];
                let r = d3.apply(Command::PullFace {
                    body,
                    face,
                    distance: dist,
                    mode: PullMode::Auto,
                });
                if let Err(e) = r {
                    println!(
                        "  round of edge {}: pull of the wall {} by {dist} pass {pass}: {e}",
                        e_id.0, f.0
                    );
                    break;
                }
            }
        }
    }
}

/// The table of the conversion of the private files: the faces, the time of the conversion, the time of a pull of the biggest flat wall, the display mesh of the result.
/// `ROLIDIUM_STL=<file> ROLIDIUM_TOL=0.05 cargo test --release -p rolidium-doc --test local_stl -- --ignored --nocapture table_row`
#[test]
#[ignore]
fn table_row_of_a_private_file() {
    use rolidium_doc::PullMode;
    let Ok(path) = std::env::var("ROLIDIUM_STL") else {
        return;
    };
    let bytes = std::fs::read(&path).unwrap();
    let mut m = rolidium_mesh::stl::parse(&bytes).unwrap();
    let tol = rolidium_mesh::check::merge_tolerance(&m);
    rolidium_mesh::check::merge_vertices(&mut m, tol);
    let tris = m.triangles.len();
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
    let t = Instant::now();
    let r = d.apply(Command::ConvertMesh {
        body: id,
        tolerance: std::env::var("ROLIDIUM_TOL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.02),
        round: false,
        keep: false,
    });
    let secs = t.elapsed().as_secs_f64();
    let name = std::path::Path::new(&path)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    if let Err(e) = r {
        println!(
            "ROW {name}: {tris} triangles, refused after {secs:.1} s: {}",
            e.to_string().chars().take(80).collect::<String>()
        );
        return;
    }
    let rep = rolidium_doc::meshes::conversion_report(d.bodies()[0].id).unwrap();
    let body = d.bodies()[0].id;
    let solid = d.body(body).unwrap().solid.clone();
    let t = Instant::now();
    let mesh = solid.display_mesh().unwrap();
    let mesh_secs = t.elapsed().as_secs_f64();
    // a pull of the biggest, a middle and a small flat wall; one that takes more than ROLIDIUM_PULL_LIMIT seconds (default 60) is given up (the thread is left to run) and said so
    let limit: u64 = std::env::var("ROLIDIUM_PULL_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let mut flats: Vec<(rolidium_kernel::FaceId, f64)> = solid
        .faces()
        .filter_map(|f| solid.face_info(f).ok().map(|i| (f, i)))
        .filter(|(_, i)| i.kind == rolidium_kernel::FaceKind::Plane)
        .map(|(f, i)| (f, i.area))
        .collect();
    flats.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut pulls = Vec::new();
    if !flats.is_empty() {
        for (label, k) in [
            ("biggest", 0),
            ("middle", flats.len() / 2),
            ("small", flats.len() * 9 / 10),
        ] {
            let (face, area) = flats[k.min(flats.len() - 1)];
            let mut dd = d.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let t = Instant::now();
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn(move || {
                    let r = dd.apply(Command::PullFace {
                        body,
                        face,
                        distance: 1.0,
                        mode: PullMode::Auto,
                    });
                    let _ = tx.send(r.is_ok());
                })
                .unwrap();
            let text = match rx.recv_timeout(std::time::Duration::from_secs(limit)) {
                Ok(ok) => format!(
                    "{label} wall ({area:.0} mm2) {:.1} s{}",
                    t.elapsed().as_secs_f64(),
                    if ok { "" } else { " (refused)" }
                ),
                Err(_) => format!("{label} wall ({area:.0} mm2) more than {limit} s"),
            };
            pulls.push(text);
        }
    }
    let pull = pulls.join(", ");
    println!(
        "ROW {name}: {tris} triangles -> faces {} (flat {}, cylinders {}, cones {}, spheres {}, tori {}), route {}, convert {secs:.1} s, display mesh {mesh_secs:.1} s ({} triangles), pull of {pull}",
        solid.face_count(), rep.kinds[0], rep.kinds[1], rep.kinds[2], rep.kinds[3], rep.kinds[4], rep.route, mesh.triangle_count()
    );
}

/// How long a cancelled pull takes to give the window back on the converted private file (`ROLIDIUM_STL=<file>`; the converted document is kept in
/// `ROLIDIUM_CONVERTED=<file.rolidium>` so that the next run does not convert again; `ROLIDIUM_CANCEL_AFTER_MS`, default 1000).
/// `cargo test --release -p rolidium-doc --test local_stl -- --ignored --nocapture cancelled_pull`
#[test]
#[ignore]
fn cancelled_pull_on_a_converted_private_file() {
    use rolidium_doc::PullMode;
    let Ok(path) = std::env::var("ROLIDIUM_STL") else {
        return;
    };
    let kept = std::env::var("ROLIDIUM_CONVERTED")
        .ok()
        .map(std::path::PathBuf::from);
    if let Ok(log) = std::env::var("ROLIDIUM_JOURNAL") {
        rolidium_kernel::journal::set_file(std::path::Path::new(&log));
    }
    let mut d = match kept.as_ref().filter(|p| p.exists()) {
        Some(p) => Document::from_loaded(rolidium_doc::file::load_file(p).unwrap()),
        None => {
            let bytes = std::fs::read(&path).unwrap();
            let mut m = rolidium_mesh::stl::parse(&bytes).unwrap();
            let tol = rolidium_mesh::check::merge_tolerance(&m);
            rolidium_mesh::check::merge_vertices(&mut m, tol);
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
            d.apply(Command::ConvertMesh {
                body: id,
                tolerance: 0.05,
                round: false,
                keep: false,
            })
            .unwrap();
            if let Some(p) = &kept {
                let bytes = rolidium_doc::file::save_to_bytes(&d, None, "test").unwrap();
                rolidium_doc::file::save_atomic(p, &bytes).unwrap();
            }
            d
        }
    };
    let body = d.bodies()[0].id;
    let solid = d.body(body).unwrap().solid.clone();
    let mut flats: Vec<(rolidium_kernel::FaceId, f64)> = solid
        .faces()
        .filter_map(|f| solid.face_info(f).ok().map(|i| (f, i)))
        .filter(|(_, i)| i.kind == rolidium_kernel::FaceKind::Plane)
        .map(|(f, i)| (f, i.area))
        .collect();
    flats.sort_by(|a, b| b.1.total_cmp(&a.1));
    let face = flats[0].0;
    let after: u64 = std::env::var("ROLIDIUM_CANCEL_AFTER_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    rolidium_kernel::reset_cancel();
    let before = d.state().clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let t = Instant::now();
    let h = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let r = d.apply(Command::PullFace {
                body,
                face,
                distance: 1.0,
                mode: PullMode::Auto,
            });
            let _ = tx.send(r.map(|_| ()).map_err(|e| e.to_string()));
            d
        })
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(after));
    rolidium_kernel::request_cancel();
    eprintln!("cancel requested");
    let t_cancel = Instant::now();
    let r = rx.recv_timeout(std::time::Duration::from_secs(180));
    println!(
        "CANCEL: asked after {:.1} s, the pull ended {:.1} s after the request: {:?}",
        t_cancel.duration_since(t).as_secs_f64(),
        t_cancel.elapsed().as_secs_f64(),
        r.as_ref()
            .map(|r| r.as_ref().map_err(|e| e.chars().take(80).collect::<String>()))
    );
    let d = h.join().unwrap();
    rolidium_kernel::reset_cancel();
    assert_eq!(d.state().bodies.len(), before.bodies.len());
}

/// How long a cancelled conversion takes to give the window back (`ROLIDIUM_STL=<file>`, the cancel is asked for after each of the times in `ROLIDIUM_CANCEL_AT_MS`, default `3000,12000,25000`).
/// `cargo test --release -p rolidium-doc --test local_stl -- --ignored --nocapture cancelled_conversion`
#[test]
#[ignore]
fn cancelled_conversion_of_a_private_file() {
    let Ok(path) = std::env::var("ROLIDIUM_STL") else {
        return;
    };
    let times: Vec<u64> = std::env::var("ROLIDIUM_CANCEL_AT_MS")
        .unwrap_or_else(|_| "3000,12000,25000".into())
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    for at in times {
        let bytes = std::fs::read(&path).unwrap();
        let mut m = rolidium_mesh::stl::parse(&bytes).unwrap();
        let tol = rolidium_mesh::check::merge_tolerance(&m);
        rolidium_mesh::check::merge_vertices(&mut m, tol);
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
        rolidium_kernel::reset_cancel();
        let (tx, rx) = std::sync::mpsc::channel();
        let t = Instant::now();
        let h = std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || {
                let r = d.apply(Command::ConvertMesh {
                    body: id,
                    tolerance: 0.05,
                    round: false,
                    keep: false,
                });
                let _ = tx.send(r.map(|_| ()).map_err(|e| e.to_string()));
                d
            })
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(at));
        rolidium_kernel::request_cancel();
        let asked = Instant::now();
        let r = rx.recv_timeout(std::time::Duration::from_secs(120));
        println!(
            "CANCEL CONVERSION: asked after {:.1} s, the conversion ended {:.1} s after the request: {:?}",
            asked.duration_since(t).as_secs_f64(),
            asked.elapsed().as_secs_f64(),
            r.as_ref()
                .map(|r| r.as_ref().map_err(|e| e.chars().take(60).collect::<String>()))
        );
        let d = h.join().unwrap();
        rolidium_kernel::reset_cancel();
        assert!(
            d.bodies().is_empty(),
            "a cancelled conversion leaves the document as it was"
        );
    }
}

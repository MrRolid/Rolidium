// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The import of meshes measured (R4-2, docs/design/mesh-import.md): our own bodies are made into meshes of three finenesses, spoiled (noise, missing and turned triangles, loose joints) and
//! converted back; and the measurement of a mesh (`rolidium_mesh::measure`) against the sizes the bodies were made with.
//! `cargo test --release -p rolidium-doc --test mesh_import_study -- --ignored --nocapture` prints the table (`ROLIDIUM_STUDY=<part>/<parts>` a share of it).

use rolidium_doc::{Command, Document, NewMesh};
use rolidium_kernel::{
    BooleanOp, DVec3, HelixDef, LoftInput, Path, PathSource, Profile, ProfileSegment, Solid, SweepOptions,
};
use rolidium_mesh::measure::{self, Piece, Shape};
use rolidium_mesh::{gen, TriMesh};
use std::sync::Arc;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

const Z: DVec3 = DVec3::Z;

fn with(a: &Solid, b: &Solid, op: BooleanOp) -> Solid {
    a.boolean(b, op).unwrap().solid
}

fn vertical(s: &Solid) -> Vec<rolidium_kernel::EdgeId> {
    s.edges()
        .filter(|e| {
            s.edge_info(*e).is_ok_and(|i| {
                (i.start.x - i.end.x).abs() < 1e-6
                    && (i.start.y - i.end.y).abs() < 1e-6
                    && (i.start.z - i.end.z).abs() > 1e-6
            })
        })
        .collect()
}

/// 60 x 40 x 10, corners rounded by 6, holes 8 and 5 mm, one with a counterbore 12 mm 4 deep and one with a countersink.
fn plate() -> Solid {
    let mut s = Solid::cuboid(v(0.0, 0.0, 0.0), v(60.0, 40.0, 10.0)).unwrap();
    s = s.fillet(&vertical(&s), 6.0).unwrap().solid;
    for (x, y, r) in [(12.0, 20.0, 4.0), (30.0, 20.0, 2.5), (48.0, 20.0, 2.5)] {
        s = with(
            &s,
            &Solid::cylinder(r, 12.0, v(x, y, -1.0), Z).unwrap(),
            BooleanOp::Cut,
        );
    }
    s = with(
        &s,
        &Solid::cylinder(6.0, 5.0, v(30.0, 20.0, 6.0), Z).unwrap(),
        BooleanOp::Cut,
    );
    with(
        &s,
        &Solid::from_cone(2.5, 7.5, 5.0, v(48.0, 20.0, 5.5), Z).unwrap(),
        BooleanOp::Cut,
    )
}

fn rounded_box() -> Solid {
    let b = Solid::cuboid(v(0.0, 0.0, 0.0), v(40.0, 30.0, 20.0)).unwrap();
    let all: Vec<_> = b.edges().collect();
    b.fillet(&all, 3.0).unwrap().solid
}

/// A stepped shaft (30, 20 and 12 mm) with a cone, a chamfer and a cross hole of 5 mm.
fn shaft() -> Solid {
    let mut s = Solid::cylinder(15.0, 12.0, DVec3::ZERO, Z).unwrap();
    s = with(
        &s,
        &Solid::cylinder(10.0, 30.0, v(0.0, 0.0, 12.0), Z).unwrap(),
        BooleanOp::Fuse,
    );
    s = with(
        &s,
        &Solid::from_cone(10.0, 6.0, 8.0, v(0.0, 0.0, 42.0), Z).unwrap(),
        BooleanOp::Fuse,
    );
    s = with(
        &s,
        &Solid::cylinder(6.0, 15.0, v(0.0, 0.0, 50.0), Z).unwrap(),
        BooleanOp::Fuse,
    );
    with(
        &s,
        &Solid::cylinder(2.5, 40.0, v(-20.0, 0.0, 27.0), DVec3::X).unwrap(),
        BooleanOp::Cut,
    )
}

/// Two tubes that meet at a right angle (the curves where they meet are neither circles nor ellipses).
fn pipe_joint() -> Solid {
    let mut s = Solid::cylinder(12.0, 60.0, v(-30.0, 0.0, 0.0), DVec3::X).unwrap();
    s = with(
        &s,
        &Solid::cylinder(8.0, 30.0, DVec3::ZERO, Z).unwrap(),
        BooleanOp::Fuse,
    );
    s = with(
        &s,
        &Solid::cylinder(10.0, 64.0, v(-32.0, 0.0, 0.0), DVec3::X).unwrap(),
        BooleanOp::Cut,
    );
    with(
        &s,
        &Solid::cylinder(6.0, 32.0, DVec3::ZERO, Z).unwrap(),
        BooleanOp::Cut,
    )
}

/// A rod cut by a slanted plane (an ellipse).
fn slanted_rod() -> Solid {
    let s = Solid::cylinder(10.0, 40.0, DVec3::ZERO, Z).unwrap();
    let n = v(0.0, 0.5, 1.0).normalize();
    s.split_by_plane(v(0.0, 0.0, 28.0), n)
        .unwrap()
        .1
        .into_iter()
        .next()
        .unwrap()
}

/// A box with walls of 2 mm, open at the top, with rounded edges inside and outside.
fn case_box() -> Solid {
    let mut s = Solid::cuboid(v(0.0, 0.0, 0.0), v(50.0, 35.0, 20.0)).unwrap();
    s = s.fillet(&vertical(&s), 5.0).unwrap().solid;
    let mut p = Solid::cuboid(v(2.0, 2.0, 2.0), v(48.0, 33.0, 25.0)).unwrap();
    p = p.fillet(&vertical(&p), 3.0).unwrap().solid;
    let low: Vec<_> = p
        .edges()
        .filter(|e| p.edge_info(*e).is_ok_and(|i| i.start.z < 2.01 && i.end.z < 2.01))
        .collect();
    p = p.fillet(&low, 1.0).unwrap().solid;
    with(&s, &p, BooleanOp::Cut)
}

/// A flat outline in the plane XZ turned round the z axis.
fn turned(outline: Vec<ProfileSegment>) -> Solid {
    let profile = Profile { loops: vec![outline] };
    Solid::revolve_profile(
        &profile,
        DVec3::ZERO,
        v(0.0, -1.0, 0.0),
        DVec3::X,
        DVec3::ZERO,
        Z,
        std::f64::consts::TAU,
    )
    .unwrap()
}

fn ball() -> Solid {
    turned(vec![
        ProfileSegment::Line {
            a: [0.0, 15.0],
            b: [0.0, -15.0],
        },
        ProfileSegment::Arc {
            a: [0.0, -15.0],
            mid: [15.0, 0.0],
            b: [0.0, 15.0],
        },
    ])
}

fn ring() -> Solid {
    turned(vec![ProfileSegment::Circle {
        center: [20.0, 0.0],
        radius: 5.0,
    }])
}

fn helix(radius: f64, pitch: f64, turns: f64) -> Path {
    Path::build(PathSource::Helix(HelixDef {
        origin: DVec3::ZERO,
        axis: Z,
        x_dir: DVec3::X,
        radius,
        pitch,
        turns,
        right: true,
        start_deg: 0.0,
        cone_deg: 0.0,
    }))
    .unwrap()
}

fn swept(segments: Vec<ProfileSegment>, path: &Path) -> Solid {
    let profile = Profile {
        loops: vec![segments],
    };
    Solid::sweep(
        &LoftInput::Profile {
            profile: &profile,
            origin: DVec3::ZERO,
            normal: v(0.0, -1.0, 0.0),
            x_dir: DVec3::X,
        },
        path,
        &SweepOptions::default(),
    )
    .unwrap()
    .solid
}

fn spring() -> Solid {
    swept(
        vec![ProfileSegment::Circle {
            center: [10.0, 0.0],
            radius: 1.5,
        }],
        &helix(10.0, 6.0, 3.0),
    )
}

fn thread() -> Solid {
    let pts = [[7.8, -1.2], [10.0, -0.2], [10.0, 0.2], [7.8, 1.2]];
    let tooth = (0..4)
        .map(|i| ProfileSegment::Line {
            a: pts[i],
            b: pts[(i + 1) % 4],
        })
        .collect();
    let t = swept(tooth, &helix(8.0, 3.0, 5.0));
    with(
        &Solid::cylinder(8.0, 22.0, v(0.0, 0.0, -3.0), Z).unwrap(),
        &t,
        BooleanOp::Fuse,
    )
}

/// A smooth lump: a ball whose surface goes in and out.
fn lump(triangles: usize) -> TriMesh {
    let mut m = gen::sphere(20.0, triangles);
    for p in &mut m.positions {
        let q = p.map(|c| c as f64 / 20.0);
        let k = 1.0 + 0.12 * (3.0 * q[0]).sin() * (2.5 * q[1]).cos() + 0.08 * (4.0 * q[2] + q[0]).sin();
        *p = p.map(|c| (c as f64 * k) as f32);
    }
    m
}

fn mesh_of(s: &Solid, linear: f64, angular: f64) -> TriMesh {
    let m = s.mesh(linear, angular).unwrap();
    let mut t = TriMesh {
        positions: m.positions.iter().map(|p| [p.x, p.y, p.z]).collect(),
        triangles: m.indices.as_chunks::<3>().0.to_vec(),
    };
    let tol = rolidium_mesh::check::merge_tolerance(&t);
    rolidium_mesh::check::merge_vertices(&mut t, tol);
    t
}

/// A small random generator (the same numbers in every run).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

const SPOILED: [&str; 9] = [
    "as it is",
    "noise 0.002",
    "noise 0.01",
    "noise 0.05",
    "one triangle missing",
    "a flat piece missing",
    "a round piece missing",
    "a twentieth turned",
    "every triangle by itself",
];

fn spoil(m: &TriMesh, how: &str) -> Option<TriMesh> {
    let mut m = m.clone();
    let mut g = Rng(0x9E37_79B9_7F4A_7C15);
    let n = m.triangles.len();
    let near = rolidium_mesh::regions::neighbours(&m);
    // the triangles round the seed, `count` of them, all flat with it or not
    let piece = |seed: usize, count: usize| {
        let mut out = vec![seed as u32];
        let mut k = 0;
        while k < out.len() && out.len() < count {
            for o in &near[out[k] as usize] {
                if !out.contains(o) && out.len() < count {
                    out.push(*o);
                }
            }
            k += 1;
        }
        out
    };
    let bend = |t: usize| {
        let a = m.normal_area(t).0;
        near[t]
            .iter()
            .map(|o| 1.0 - rolidium_mesh::dot(a, m.normal_area(*o as usize).0))
            .fold(0.0, f64::max)
    };
    match how {
        "as it is" => {}
        "noise 0.002" | "noise 0.01" | "noise 0.05" => {
            let k: f64 = how[6..].parse().unwrap();
            for p in &mut m.positions {
                for c in p {
                    *c += (k * (2.0 * g.next() - 1.0)) as f32;
                }
            }
        }
        "one triangle missing" => {
            m.triangles.remove(n / 2);
        }
        "a flat piece missing" | "a round piece missing" => {
            let flat = how.contains("flat");
            let seed = (0..n)
                .filter(|t| {
                    if flat {
                        bend(*t) < 1e-6
                    } else {
                        bend(*t) > 1e-4 && bend(*t) < 0.1
                    }
                })
                .nth(3)?;
            let mut out = piece(seed, 6);
            out.sort_unstable();
            for t in out.iter().rev() {
                m.triangles.remove(*t as usize);
            }
        }
        "a twentieth turned" => {
            for t in &mut m.triangles {
                if g.next() < 0.05 {
                    t.swap(0, 1);
                }
            }
        }
        "every triangle by itself" => {
            let mut out = TriMesh::default();
            for t in &m.triangles {
                let k = out.positions.len() as u32;
                out.positions.extend(t.map(|i| m.positions[i as usize]));
                out.triangles.push([k, k + 1, k + 2]);
            }
            m = out;
        }
        _ => unreachable!(),
    }
    Some(m)
}

struct Row {
    seconds: f64,
    kind: &'static str,
    detail: String,
}

fn convert(m: &TriMesh, faces: usize, volume: f64, tolerance: f64) -> Row {
    let t = std::time::Instant::now();
    let mut d = Document::new();
    d.apply(Command::AddMeshes {
        meshes: vec![NewMesh {
            name: "part".into(),
            mesh: Arc::new(m.clone()),
            verified: false,
        }],
    })
    .unwrap();
    let id = d.meshes()[0].id;
    let made = d.apply(Command::ConvertMesh {
        body: id,
        tolerance,
        round: true,
        keep: false,
    });
    let seconds = t.elapsed().as_secs_f64();
    if let Err(e) = made {
        return Row {
            seconds,
            kind: "refused",
            detail: e.to_string(),
        };
    }
    let b = &d.bodies()[0];
    let r = rolidium_doc::meshes::conversion_report(b.id).unwrap();
    let got: usize = d.bodies().iter().map(|b| b.solid.face_count()).sum();
    let points: Vec<DVec3> = m
        .positions
        .iter()
        .map(|p| v(p[0] as f64, p[1] as f64, p[2] as f64))
        .step_by(1 + m.positions.len() / 3000)
        .collect();
    let off = b
        .solid
        .surface_distances(&points)
        .map(|d| d.into_iter().fold(0.0, f64::max))
        .unwrap_or(f64::NAN);
    let dv = (r.volume_solid - volume) / volume * 100.0;
    let valid = d.bodies().iter().all(|b| b.solid.is_valid());
    let kind = if !valid || dv.abs() > 5.0 || d.bodies().len() != 1 {
        "WRONG"
    } else if r.route == 0 && r.single == 0 && got <= faces + faces / 4 + 1 {
        "whole"
    } else if r.route == 0 && r.single_share < 0.05 {
        "nearly"
    } else {
        "triangles"
    };
    Row {
        seconds,
        kind,
        detail: format!(
            "{got} faces of {faces} (planes, cylinders, cones, spheres, tori, others {:?}), {} single ({:.1} %), way {}, volume {dv:+.3} %, farthest {off:.4} mm, bodies {}",
            r.kinds,
            r.single,
            100.0 * r.single_share,
            r.route,
            d.bodies().len()
        ),
    }
}

/// Every mesh of the study, printed: `name | fineness | what was done to it | tolerance | triangles | seconds | result | detail`.
#[test]
#[ignore = "a study, about half an hour"]
fn the_import_of_our_own_meshes() {
    let (part, parts) = std::env::var("ROLIDIUM_STUDY")
        .ok()
        .and_then(|s| {
            s.split_once('/')
                .map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()))
        })
        .unwrap_or((0, 1));
    type Make = Box<dyn Fn() -> Solid>;
    let solids: Vec<(&str, Make)> = vec![
        ("plate", Box::new(plate)),
        ("rounded box", Box::new(rounded_box)),
        ("shaft", Box::new(shaft)),
        ("pipe joint", Box::new(pipe_joint)),
        ("slanted rod", Box::new(slanted_rod)),
        ("case", Box::new(case_box)),
        ("ball", Box::new(ball)),
        ("ring", Box::new(ring)),
        ("spring", Box::new(spring)),
        ("thread", Box::new(thread)),
    ];
    let mut k = 0;
    let mut mine = || {
        k += 1;
        (k - 1) % parts == part
    };
    let row = |name: &str, fine: &str, how: &str, tolerance: f64, m: &TriMesh, faces: usize, volume: f64| {
        let r = convert(m, faces, volume, tolerance);
        println!(
            "{name} | {fine} | {how} | {tolerance} | {} | {:.1} | {} | {}",
            m.triangles.len(),
            r.seconds,
            r.kind,
            r.detail
        );
    };
    for (name, make) in &solids {
        let mut solid = None;
        for (fine, linear, angular) in [("coarse", 0.3, 0.5), ("middle", 0.05, 0.2), ("fine", 0.01, 0.1)] {
            for how in SPOILED {
                if fine != "middle" && how != SPOILED[0] {
                    continue;
                }
                let tolerances: &[f64] = match how {
                    "as it is" | "noise 0.01" => &[0.02, 0.1],
                    "noise 0.05" => &[0.02, 0.1, 0.3],
                    _ => &[0.02],
                };
                for &tolerance in tolerances {
                    if !mine() {
                        continue;
                    }
                    let s = solid.get_or_insert_with(make);
                    match spoil(&mesh_of(s, linear, angular), how) {
                        Some(m) => row(
                            name,
                            fine,
                            how,
                            tolerance,
                            &m,
                            s.face_count(),
                            s.volume().unwrap(),
                        ),
                        None => println!("{name} | {fine} | {how} | no such place"),
                    }
                }
            }
        }
    }
    for (fine, n) in [("coarse", 1500), ("middle", 12_000), ("fine", 60_000)] {
        if mine() {
            let m = lump(n);
            row(
                "lump",
                fine,
                SPOILED[0],
                0.02,
                &m,
                m.triangles.len(),
                m.signed_volume(),
            );
        }
    }
}

const NEVER: &dyn Fn() -> bool = &|| false;

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// The sizes the plate was made with are the sizes that are measured, on a coarse mesh as on a fine one and with a noise that the tolerance covers.
#[test]
fn a_mesh_of_a_plate_is_measured_as_it_was_drawn() {
    let s = plate();
    for (linear, angular, noise) in [(0.3, 0.5, false), (0.05, 0.2, false), (0.05, 0.2, true)] {
        let mut m = mesh_of(&s, linear, angular);
        if noise {
            m = spoil(&m, "noise 0.002").unwrap();
        }
        let tol = if noise { 0.01 } else { 2e-3 };
        let r = measure::regions(&m, 0.02, NEVER).unwrap();
        let what = r
            .regions
            .iter()
            .map(|x| format!("{:?} {:.1}", x.shape, x.area))
            .collect::<Vec<_>>()
            .join("\n");
        let holes: Vec<(f64, f64)> = r
            .regions
            .iter()
            .filter_map(|x| match x.shape {
                Shape::Cylinder {
                    radius,
                    length,
                    turn: 1.0,
                    hole: true,
                    ..
                } => Some((radius, length)),
                _ => None,
            })
            .collect();
        for (radius, length) in [(4.0, 10.0), (2.5, 6.0), (6.0, 4.0), (2.5, 5.5)] {
            assert!(
                holes
                    .iter()
                    .any(|h| near(h.0, radius, tol) && near(h.1, length, 0.03)),
                "a hole of radius {radius}, {length} deep ({linear}, noise {noise}):\n{what}"
            );
        }
        let corners = r
            .regions
            .iter()
            .filter(|x| matches!(x.shape, Shape::Cylinder { radius, turn, hole: false, .. } if near(radius, 6.0, 0.02) && near(turn, 0.25, 0.02)))
            .count();
        assert_eq!(corners, 4, "({linear}, noise {noise}) {what}");
        let sink = r.regions.iter().find_map(|x| match x.shape {
            Shape::Cone {
                half_angle,
                radii,
                hole,
                ..
            } => Some((half_angle, radii, hole)),
            _ => None,
        });
        let (angle, radii, hole) = sink.unwrap_or_else(|| panic!("the countersink ({linear}): {what}"));
        assert!(near(angle.abs(), 45.0, 0.2) && hole, "{angle} {what}");
        assert!(
            near(radii.0.max(radii.1), 7.0, 0.02) && near(radii.0.min(radii.1), 2.5, 0.02),
            "{radii:?}"
        );
        // the axes of the two smaller holes are 18 mm apart, the plate is 10 mm thick
        let axis_at = |x: f64| {
            r.regions
                .iter()
                .find(|q| matches!(q.shape, Shape::Cylinder { point, radius, .. } if near(point[0], x, 0.05) && radius < 3.0))
                .unwrap()
                .shape
        };
        let b = measure::between(&axis_at(30.0), &axis_at(48.0)).unwrap();
        assert!(near(b.distance.unwrap(), 18.0, 0.02), "{b:?}");
        let flat = |up: f64| {
            r.regions
                .iter()
                .find(|q| matches!(q.shape, Shape::Plane { normal, .. } if normal[2] * up > 0.99))
                .unwrap()
        };
        let b = measure::between(&flat(1.0).shape, &flat(-1.0).shape).unwrap();
        assert!(near(b.distance.unwrap(), 10.0, 0.01), "{b:?}");
        assert!(r.regions.iter().all(|x| x.largest <= 0.021), "{what}");
    }
}

#[test]
fn a_section_of_a_plate_is_lines_arcs_and_circles_of_the_right_sizes() {
    let m = mesh_of(&plate(), 0.05, 0.2);
    let s = measure::section(&m, [0.0, 0.0, 3.0], [0.0, 0.0, 1.0], 0.02);
    assert_eq!(s.outlines.len(), 4, "{:?}", s.outlines);
    let out = &s.outlines[0].pieces;
    assert_eq!(
        out.iter().filter(|p| matches!(p, Piece::Line { .. })).count(),
        4,
        "{out:?}"
    );
    let arcs: Vec<f64> = out
        .iter()
        .filter_map(|p| {
            if let Piece::Arc { radius, .. } = p {
                Some(*radius)
            } else {
                None
            }
        })
        .collect();
    assert!(
        arcs.len() == 4 && arcs.iter().all(|r| near(*r, 6.0, 0.02)),
        "{out:?}"
    );
    let mut circles: Vec<f64> = s.outlines[1..]
        .iter()
        .map(|o| match o.pieces[..] {
            [Piece::Circle { radius, .. }] => radius,
            _ => panic!("{o:?}"),
        })
        .collect();
    circles.sort_by(f64::total_cmp);
    assert!(
        near(circles[0], 2.5, 2e-3) && near(circles[1], 2.5, 2e-3) && near(circles[2], 4.0, 2e-3),
        "{circles:?}"
    );
}

#[test]
fn round_bodies_are_measured() {
    let r = measure::regions(&mesh_of(&ring(), 0.05, 0.2), 0.02, NEVER).unwrap();
    assert!(
        matches!(r.regions[0].shape, Shape::Torus { big, small, hole: false, .. } if near(big, 20.0, 2e-3) && near(small, 5.0, 2e-3)),
        "{:?}",
        r.regions[0].shape
    );
    let r = measure::regions(&mesh_of(&ball(), 0.05, 0.2), 0.02, NEVER).unwrap();
    assert!(
        matches!(r.regions[0].shape, Shape::Sphere { radius, hole: false, .. } if near(radius, 15.0, 2e-3)),
        "{:?}",
        r.regions[0].shape
    );
    // a free shape is told to be one
    let r = measure::regions(&lump(4000), 0.02, NEVER).unwrap();
    let all: f64 = r.regions.iter().map(|x| x.area).sum();
    let largest = r
        .regions
        .iter()
        .filter(|x| x.shape != Shape::Free)
        .map(|x| x.area)
        .fold(0.0, f64::max);
    // (a few facets of it lie on some round surface by chance, none of them a part of the shape)
    assert!(largest < 0.01 * all, "{largest} of {all}");
}

/// The distance of a mesh from the body it was made of, and from one with a hole that is too large.
#[test]
fn a_mesh_is_as_far_from_its_body_as_it_was_moved() {
    let to = |s: &Solid| {
        let s = s.clone();
        move |p: &[[f64; 3]]| s.surface_distances(&p.iter().map(|q| v(q[0], q[1], q[2])).collect::<Vec<_>>())
    };
    let block = Solid::cuboid(v(0.0, 0.0, 0.0), v(30.0, 30.0, 10.0)).unwrap();
    let hole = |r: f64| {
        with(
            &block,
            &Solid::cylinder(r, 12.0, v(15.0, 15.0, -1.0), Z).unwrap(),
            BooleanOp::Cut,
        )
    };
    let m = mesh_of(&hole(5.0), 0.02, 0.2);
    let d = measure::deviation(&m, 0.01, false, to(&hole(5.0)))
        .unwrap()
        .unwrap();
    assert!(d.largest < 1e-4 && d.within > 0.999, "{d:?}");
    let d = measure::deviation(&m, 0.01, false, to(&hole(5.3)))
        .unwrap()
        .unwrap();
    assert!(
        near(d.largest, 0.3, 1e-3) && d.within > 0.6 && d.within < 0.999,
        "{d:?}"
    );
    let r = (d.at[0] - 15.0).hypot(d.at[1] - 15.0);
    assert!(near(r, 5.0, 1e-3), "the place is on the hole: {d:?}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The tangent join of two tubes through the document, on the set of poses (D164), with a picture of each: the axes meet and the ends are equally far (the exact arc), unequal distances, axes that
//! pass each other half a diameter apart, the axes at 45, 90 and 135 degrees, tubes of two sizes, and the case of the hand test (a tube standing on the base plane, the second one pulled from a sketch
//! on the plane XZ moved by -77 mm, the ring of its sketch as the second profile: it lies on the end of the tube, so the join leaves the tube and does not go into it). For each: a valid body that does
//! not cut through itself, the smallest section along the path at least 99 % of the smaller profile, the walls tangent to the tubes at both ends within 1 degree, and the preview of the window (the
//! outline carried along the path) with the area of the ring all the way. The pictures go to the folder of `ROLIDIUM_ELBOW_SHOTS` (default target/elbow-shots).

use glam::DVec3;
use rolidium_cli::Runner;
use rolidium_doc::{Command, LoftJoin, LoftMode, LoftRef};
use rolidium_kernel::{BooleanOp, FaceId, FaceInfo, FaceKind, Profile, ProfileSegment, Solid};
use std::f64::consts::PI;
use std::path::PathBuf;

fn ring(o: f64, i: f64) -> Profile {
    Profile {
        loops: vec![
            vec![ProfileSegment::Circle {
                center: [0.0, 0.0],
                radius: o / 2.0,
            }],
            vec![ProfileSegment::Circle {
                center: [0.0, 0.0],
                radius: i / 2.0,
            }],
        ],
    }
}

fn square(side: f64) -> Profile {
    let h = side / 2.0;
    let c = [[-h, -h], [h, -h], [h, h], [-h, h]];
    Profile {
        loops: vec![(0..4)
            .map(|i| ProfileSegment::Line {
                a: c[i],
                b: c[(i + 1) % 4],
            })
            .collect()],
    }
}

/// A tube 100 mm long that ends at `at` with the outward normal `out` (it lies behind the end).
fn tube(o: f64, i: f64, at: DVec3, out: DVec3) -> Solid {
    Solid::extrude_profile(&ring(o, i), at, -out, out.any_orthonormal_vector(), 100.0).unwrap()
}

fn end_face(s: &Solid, at: DVec3, out: DVec3) -> FaceId {
    s.faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && (i.origin - at).dot(out).abs() < 1e-6 && i.normal.dot(out) > 0.99
        })
        .expect("the end face")
}

/// The area of the cut of `s` by a slab 0.2 mm thick square to `n` round `at`, bounded to a square round it (the piece at the point where the slab cuts the join twice).
fn section(s: &Solid, at: DVec3, n: DVec3) -> Option<f64> {
    let box_ =
        Solid::extrude_profile(&square(240.0), at - n * 0.1, n, n.any_orthonormal_vector(), 0.2).ok()?;
    let pieces = s.boolean_pieces(&box_, BooleanOp::Common).ok()?;
    pieces
        .iter()
        .filter_map(|p| p.props().ok())
        .min_by(|a, b| (a.centroid - at).length().total_cmp(&(b.centroid - at).length()))
        .map(|p| p.volume / 0.2)
}

/// The largest angle between the walls of the join on the edge of an end and the axis there (the walls of a tube are parallel to it), in degrees.
fn end_angle(j: &Solid, at: DVec3, out: DVec3) -> (f64, usize) {
    let mesh = j.mesh(0.02, 0.1).unwrap();
    let info: Vec<FaceInfo> = j.faces().map(|f| j.face_info(f).unwrap()).collect();
    let (mut worst, mut seen) = (0.0f64, 0);
    for (t, f) in mesh.tri_face.iter().enumerate() {
        let i = &info[*f as usize];
        if i.kind == FaceKind::Plane && i.normal.dot(out).abs() > 0.999 {
            continue;
        }
        for k in 0..3 {
            let v = mesh.indices[3 * t + k] as usize;
            let (q, n) = (mesh.positions[v].as_dvec3(), mesh.normals[v].as_dvec3());
            if (q - at).dot(out).abs() < 1e-4 && n.length() > 0.5 {
                seen += 1;
                worst = worst.max(n.normalize().dot(out).abs().asin().to_degrees());
            }
        }
    }
    (worst, seen)
}

fn polygon_area(r: &[DVec3]) -> f64 {
    let c = r.iter().copied().sum::<DVec3>() / r.len() as f64;
    let mut s = DVec3::ZERO;
    for i in 0..r.len() {
        s += (r[i] - c).cross(r[(i + 1) % r.len()] - c);
    }
    s.length() / 2.0
}

struct Pose {
    name: &'static str,
    a: (f64, f64, DVec3, DVec3),
    b: (f64, f64, DVec3, DVec3),
}

fn poses() -> Vec<Pose> {
    let up = (60.0, 40.0, DVec3::ZERO, DVec3::Z);
    let corner = DVec3::new(0.0, 0.0, 80.0);
    let turned = |o: f64, i: f64, deg: f64, d: f64, c: DVec3| {
        let e = DVec3::new(deg.to_radians().sin(), 0.0, deg.to_radians().cos());
        (o, i, c + e * d, -e)
    };
    vec![
        Pose {
            name: "1-arc-90",
            a: up,
            b: turned(60.0, 40.0, 90.0, 80.0, corner),
        },
        Pose {
            name: "2-unequal-distances",
            a: up,
            b: turned(60.0, 40.0, 90.0, 120.0, corner),
        },
        Pose {
            name: "3-skew-half-diameter",
            a: up,
            b: (60.0, 40.0, DVec3::new(120.0, 30.0, 80.0), -DVec3::X),
        },
        Pose {
            name: "4-angle-45",
            a: up,
            b: turned(60.0, 40.0, 45.0, 110.0, corner),
        },
        Pose {
            name: "5-angle-90",
            a: up,
            b: turned(60.0, 40.0, 90.0, 100.0, DVec3::new(0.0, 0.0, 90.0)),
        },
        Pose {
            name: "6-angle-135",
            a: up,
            b: turned(60.0, 40.0, 135.0, 110.0, DVec3::new(0.0, 0.0, 150.0)),
        },
        Pose {
            name: "7-two-diameters",
            a: up,
            b: turned(50.0, 34.0, 90.0, 120.0, corner),
        },
    ]
}

fn shots() -> PathBuf {
    let d = std::env::var_os("ROLIDIUM_ELBOW_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/elbow-shots"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Checks the join (the last body) against the two ends; the list of what is wrong.
fn check(r: &Runner, profiles: &[LoftRef], ends: [(DVec3, DVec3, f64); 2], name: &str) -> Vec<String> {
    let mut notes = Vec::new();
    let j = &r.doc.bodies().last().unwrap().solid;
    if !j.is_valid() {
        notes.push("not valid".into());
    }
    if j.cuts_itself() {
        notes.push("cuts itself".into());
    }
    let pv = r.doc.loft_preview(profiles, 1.0, 1.0).unwrap();
    let smaller = ends[0].2.min(ends[1].2);
    let n = pv.rings.len();
    let mut least = f64::MAX;
    let mut least_preview = f64::MAX;
    for k in 1..n - 1 {
        let c = pv.rings[k].iter().copied().sum::<DVec3>() / pv.rings[k].len() as f64;
        let c0 = pv.rings[k - 1].iter().copied().sum::<DVec3>() / pv.rings[k - 1].len() as f64;
        let c1 = pv.rings[k + 1].iter().copied().sum::<DVec3>() / pv.rings[k + 1].len() as f64;
        let t = (c1 - c0).normalize();
        match section(j, c, t) {
            Some(a) => least = least.min(a / smaller),
            None => notes.push(format!("no section at {k}")),
        }
        // the outer outline of the preview: never narrower than the outer outline of the smaller tube
        least_preview = least_preview.min(polygon_area(&pv.rings[k]));
    }
    if least < 0.99 {
        notes.push(format!(
            "the smallest section is {:.1} % of the smaller profile",
            least * 100.0
        ));
    }
    let worst = ends
        .iter()
        .map(|(at, out, _)| {
            let (w, seen) = end_angle(j, *at, *out);
            if seen < 8 {
                notes.push(format!("too few points on the edge of the end at {at}"));
            }
            w
        })
        .fold(0.0f64, f64::max);
    if worst > 1.0 {
        notes.push(format!("the walls leave an end at {worst:.2} degrees"));
    }
    println!(
        "{name}: {:?}, smallest section {:.2} %, smallest outline of the preview {:.0} mm2, ends {:.3} deg, tangents {:.1} and {:.1} mm{}",
        pv.made,
        least * 100.0,
        least_preview,
        worst,
        pv.natural[0],
        pv.natural[1],
        if notes.is_empty() { String::new() } else { format!(" FAILED: {}", notes.join("; ")) }
    );
    notes
}

#[test]
fn the_elbow_on_every_pose_with_a_picture() {
    let dir = shots();
    let mut failed = Vec::new();
    for p in poses() {
        let mut r = Runner::new();
        let (ta, tb) = (tube(p.a.0, p.a.1, p.a.2, p.a.3), tube(p.b.0, p.b.1, p.b.2, p.b.3));
        let (fa, fb) = (end_face(&ta, p.a.2, p.a.3), end_face(&tb, p.b.2, p.b.3));
        r.doc
            .apply(Command::AddNamedSolids {
                solids: vec![(ta, "Tube A".into()), (tb, "Tube B".into())],
            })
            .unwrap();
        let ids: Vec<_> = r.doc.bodies().iter().map(|b| b.id).collect();
        let profiles = vec![
            LoftRef::Face {
                body: ids[0],
                face: fa,
            },
            LoftRef::Face {
                body: ids[1],
                face: fb,
            },
        ];
        // as in the hand test: Ruled (a tangent join is smooth whatever it says), Tangent, the strengths 1, a new body
        if let Err(e) = r.doc.apply(Command::Loft {
            profiles: profiles.clone(),
            ruled: true,
            mode: LoftMode::NewBody,
            join: LoftJoin::Tangent { start: 1.0, end: 1.0 },
        }) {
            failed.push(format!("{}: {e}", p.name));
            continue;
        }
        let area = |o: f64, i: f64| PI * (o * o - i * i) / 4.0;
        let notes = check(
            &r,
            &profiles,
            [
                (p.a.2, p.a.3, area(p.a.0, p.a.1)),
                (p.b.2, p.b.3, area(p.b.0, p.b.1)),
            ],
            p.name,
        );
        r.render_png(
            &dir.join(format!("{}.png", p.name)),
            900,
            700,
            rolidium_render::StandardView::Isometric,
        )
        .unwrap();
        if !notes.is_empty() {
            failed.push(format!("{}: {}", p.name, notes.join("; ")));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_hand_test_the_ring_of_a_sketch_on_the_end_of_a_tube() {
    let mut r = Runner::new();
    // the first tube stands on the base plane, 100 mm high
    r.run_script("sketch xy 0\ncircle 0 0 60\ncircle 0 0 40").unwrap();
    let ring_of = |r: &Runner| -> (rolidium_doc::SketchId, usize) {
        let sk = r.doc.sketches().last().unwrap();
        let regions = sk.sketch.regions();
        let i = regions
            .iter()
            .position(|g| (g.area() - PI * 500.0).abs() < 1.0)
            .expect("the ring");
        (sk.id, i)
    };
    let (_, i) = ring_of(&r);
    r.run_line(&format!("pull-region {i} 100 new")).unwrap();
    // the second one: its sketch on XZ moved by -77 mm (the plane y = 77), the axis 180 mm high, pulled away from the first tube
    r.run_script("sketch xz -77\ncircle 0 180 60\ncircle 0 180 40")
        .unwrap();
    let (sketch, i) = ring_of(&r);
    r.run_line(&format!("pull-region {i} -100 new")).unwrap();
    let (a_body, b_body) = (r.doc.bodies()[0].id, r.doc.bodies()[1].id);
    let a_solid = &r.doc.bodies()[0].solid;
    let top = end_face(a_solid, DVec3::new(0.0, 0.0, 100.0), DVec3::Z);
    // the ring drawn again on the end of the second tube (the pull used up the first one): a region of a sketch that lies on the face
    let _ = sketch;
    r.run_script("sketch xz -77\ncircle 0 180 60\ncircle 0 180 40")
        .unwrap();
    let (sketch, ring) = ring_of(&r);
    let ring = Some(ring);
    let b_solid = &r.doc.bodies()[1].solid;
    let b_out = -DVec3::Y;
    let b_at = DVec3::new(0.0, 77.0, 180.0);
    let front = end_face(b_solid, b_at, b_out);
    // the sketch region on the end leaves the tube as its face does: the same path
    let by_face = vec![
        LoftRef::Face {
            body: a_body,
            face: top,
        },
        LoftRef::Face {
            body: b_body,
            face: front,
        },
    ];
    let path_face = r.doc.loft_preview(&by_face, 1.0, 1.0).unwrap();
    let mut failed = Vec::new();
    if let Some(ring) = ring {
        let by_region = vec![
            LoftRef::Face {
                body: a_body,
                face: top,
            },
            LoftRef::Region { sketch, region: ring },
        ];
        let path_region = r.doc.loft_preview(&by_region, 1.0, 1.0).unwrap();
        let mid = |p: &rolidium_kernel::TangentPreview| {
            let k = p.rings.len() / 2;
            p.rings[k].iter().copied().sum::<DVec3>() / p.rings[k].len() as f64
        };
        let (m1, m2) = (mid(&path_face), mid(&path_region));
        println!("the middle of the join half way: by the face {m1}, by the ring of the sketch {m2}");
        if (m1 - m2).length() > 1e-6 {
            failed.push(format!(
                "the ring of the sketch does not leave the tube as its face does: {m1} against {m2}"
            ));
        }
    } else {
        println!("the ring of the sketch was used up by the pull: only the face is tried");
    }
    // the preview (the outline carried along the path) never narrows: the outline of the ring all the way
    let least = path_face
        .rings
        .iter()
        .map(|r| polygon_area(r))
        .fold(f64::MAX, f64::min);
    if least < 0.99 * PI * 900.0 {
        failed.push(format!(
            "the preview narrows to {least:.0} mm2 (the outline of the tube is {:.0})",
            PI * 900.0
        ));
    }
    r.doc
        .apply(Command::Loft {
            profiles: by_face.clone(),
            ruled: true,
            mode: LoftMode::NewBody,
            join: LoftJoin::Tangent { start: 1.0, end: 1.0 },
        })
        .unwrap();
    let notes = check(
        &r,
        &by_face,
        [
            (DVec3::new(0.0, 0.0, 100.0), DVec3::Z, PI * 500.0),
            (b_at, b_out, PI * 500.0),
        ],
        "8-hand-test",
    );
    failed.extend(notes);
    // the preview of the window is the body that Apply makes
    let shown = rolidium_doc::Document::loft_solid(
        r.doc.state(),
        &by_face,
        true,
        LoftJoin::Tangent { start: 1.0, end: 1.0 },
    )
    .unwrap();
    let made = r.doc.bodies().last().unwrap().solid.volume().unwrap();
    if (shown.volume().unwrap() - made).abs() > 1e-6 * made {
        failed.push(format!(
            "the preview has {} mm3, the result {made}",
            shown.volume().unwrap()
        ));
    }
    r.render_png(
        &shots().join("8-hand-test.png"),
        900,
        700,
        rolidium_render::StandardView::Isometric,
    )
    .unwrap();
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn the_ring_of_a_sketch_on_the_far_end_of_a_tube_is_left_outwards() {
    // the second tube is pulled from its sketch towards the first one: the sketch lies on the end that faces away, and the join leaves that end outwards (not through the tube)
    let mut r = Runner::new();
    r.run_script("sketch xy 0\ncircle 0 0 60\ncircle 0 0 40").unwrap();
    let ring_of = |r: &Runner| -> (rolidium_doc::SketchId, usize) {
        let sk = r.doc.sketches().last().unwrap();
        let i = sk
            .sketch
            .regions()
            .iter()
            .position(|g| (g.area() - PI * 500.0).abs() < 1.0)
            .expect("the ring");
        (sk.id, i)
    };
    let (_, i) = ring_of(&r);
    r.run_line(&format!("pull-region {i} 100 new")).unwrap();
    r.run_script("sketch xz -77\ncircle 0 180 60\ncircle 0 180 40")
        .unwrap();
    let (_, i) = ring_of(&r);
    r.run_line(&format!("pull-region {i} 100 new")).unwrap();
    r.run_script("sketch xz -77\ncircle 0 180 60\ncircle 0 180 40")
        .unwrap();
    let (sketch, ring) = ring_of(&r);
    let a = &r.doc.bodies()[0];
    let top = end_face(&a.solid, DVec3::new(0.0, 0.0, 100.0), DVec3::Z);
    let profiles = vec![
        LoftRef::Face {
            body: a.id,
            face: top,
        },
        LoftRef::Region { sketch, region: ring },
    ];
    // the way out of that end is +y, away from the first tube: a path that leaves it so has to come round (here it would turn too sharply, and says so); it never goes through the tube
    match r.doc.loft_preview(&profiles, 1.0, 1.0) {
        Ok(pv) => {
            let k = pv.rings.len() - 2;
            let near = pv.rings[k].iter().copied().sum::<DVec3>() / pv.rings[k].len() as f64;
            println!("the outline next to the ring of the sketch has its middle at {near}");
            assert!(
                near.y > 77.0 + 0.1,
                "the join leaves the end at y = 77 outwards (+y), not into the tube: {near}"
            );
        }
        Err(e) => {
            println!("{e}");
            assert!(e.to_string().contains("turns too sharply"), "{e}");
        }
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The tangent join on a set of poses (D164): the axes meet and the ends are equally far (the exact arc), unequal distances, axes that pass each other half a diameter apart, the axes at 45, 90
//! and 135 degrees, profiles of two sizes. For each pose, with tubes (rings) and with bars of a rectangle (whose sections show a twist): the join is a valid body that does not cut through itself,
//! the smallest section along the path is at least 99 % of the smaller profile (equal profiles: the section stays the same within 1 %), the join leaves and reaches each end along its axis (within
//! 1 degree), and the sections do not turn about the path (the long side of the rectangle follows a frame carried along the path without turning, worked out here on its own, within 1 degree).

use rolidium_kernel::*;
use std::f64::consts::PI;

/// One end: the middle of the face, its outward normal (the join leaves along it, the body lies behind it).
#[derive(Clone, Copy)]
struct End {
    at: DVec3,
    out: DVec3,
}

#[derive(Clone, Copy)]
enum Shape {
    /// outer and inner diameter
    Ring(f64, f64),
    /// width and height
    Rect(f64, f64),
}

fn profile(s: Shape) -> Profile {
    match s {
        Shape::Ring(o, i) => Profile {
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
        },
        Shape::Rect(w, h) => {
            let (x, y) = (w / 2.0, h / 2.0);
            let c = [[-x, -y], [x, -y], [x, y], [-x, y]];
            Profile {
                loops: vec![(0..4)
                    .map(|i| ProfileSegment::Line {
                        a: c[i],
                        b: c[(i + 1) % 4],
                    })
                    .collect()],
            }
        }
    }
}

fn area(s: Shape) -> f64 {
    match s {
        Shape::Ring(o, i) => PI * (o * o - i * i) / 4.0,
        Shape::Rect(w, h) => w * h,
    }
}

/// A bar 100 mm long that ends in `e` (its sketch is the end face, extruded backwards), the long side of a rectangle along `x`.
fn bar(s: Shape, e: End, x: DVec3) -> (Solid, FaceId) {
    let body = Solid::extrude_profile(&profile(s), e.at, -e.out, x, 100.0).unwrap();
    let f = body
        .faces()
        .find(|f| {
            let i = body.face_info(*f).unwrap();
            i.kind == FaceKind::Plane
                && (i.origin - e.at).dot(e.out).abs() < 1e-6
                && i.normal.dot(e.out) > 0.99
        })
        .expect("the end face");
    (body, f)
}

/// A frame carried along a polyline without turning about it: each step turns the frame by the smallest rotation that takes the one tangent to the next (the parallel transport of the frame,
/// worked out here apart from the program).
fn carried(path: &[DVec3], r0: DVec3) -> Vec<(DVec3, DVec3, DVec3)> {
    let n = path.len();
    let tangent = |i: usize| (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize();
    let mut out = Vec::new();
    let mut r = r0;
    let mut prev = tangent(0);
    for (i, &p) in path.iter().enumerate() {
        let t = tangent(i);
        r = glam::DQuat::from_rotation_arc(prev, t) * r;
        r = (r - t * r.dot(t)).normalize();
        out.push((p, t, r));
        prev = t;
    }
    out
}

/// The cut of `s` by a slab `thick` mm thick square to `n` round `at`, bounded to a square of `side` round it: its inertia (area, middle, second moments).
fn cut(s: &Solid, at: DVec3, n: DVec3, side: f64, thick: f64) -> Option<SectionInertia> {
    let x = n.any_orthonormal_vector();
    let box_ = Solid::extrude_profile(
        &profile(Shape::Rect(side, side)),
        at - n * (thick / 2.0),
        n,
        x,
        thick,
    )
    .ok()?;
    // the slab may cut the join twice where it curls back: the piece at the point
    let piece = match s.boolean_pieces(&box_, BooleanOp::Common) {
        Ok(p) => p.into_iter().min_by(|x, y| {
            let d = |q: &Solid| q.props().map_or(f64::MAX, |p| (p.centroid - at).length());
            d(x).total_cmp(&d(y))
        })?,
        Err(e) => {
            println!("  a cut at {at}: {e}");
            return None;
        }
    };
    let v = piece.props().ok()?.volume;
    if v <= 0.0 {
        return None;
    }
    let mut si = match piece.section_inertia(at, n, thick * 0.5) {
        Ok(si) => si,
        Err(e) => {
            println!("  the inertia of a cut at {at}: {e}");
            return None;
        }
    };
    si.area = v / thick;
    si.centroid = piece.props().ok()?.centroid;
    Some(si)
}

/// The angle of the long side of a section in the frame (r, s), in degrees (0 to 180).
fn long_side(si: &SectionInertia, r: DVec3, s: DVec3) -> f64 {
    let m = |a: DVec3, b: DVec3| {
        let mut v = 0.0;
        for i in 0..3 {
            for j in 0..3 {
                v += a[i] * si.m[i][j] * b[j];
            }
        }
        v
    };
    let (rr, ss, rs) = (m(r, r), m(s, s), m(r, s));
    // the integral of x² is largest along the long side
    let a = 0.5 * (2.0 * rs).atan2(rr - ss);
    (a.to_degrees() + 180.0) % 180.0
}

struct Pose {
    name: &'static str,
    a: End,
    b: End,
    sa: Shape,
    sb: Shape,
    want: Option<&'static str>,
}

fn poses(rect: bool) -> Vec<Pose> {
    let (big, small) = if rect {
        (Shape::Rect(60.0, 30.0), Shape::Rect(44.0, 22.0))
    } else {
        (Shape::Ring(60.0, 40.0), Shape::Ring(50.0, 34.0))
    };
    let a = End {
        at: DVec3::ZERO,
        out: DVec3::Z,
    };
    let corner = DVec3::new(0.0, 0.0, 80.0);
    let turned = |deg: f64, d: f64, c: DVec3| {
        let e = DVec3::new(deg.to_radians().sin(), 0.0, deg.to_radians().cos());
        End {
            at: c + e * d,
            out: -e,
        }
    };
    vec![
        Pose {
            name: "arc-90",
            a,
            b: turned(90.0, 80.0, corner),
            sa: big,
            sb: big,
            want: Some("arc"),
        },
        Pose {
            name: "unequal-90",
            a,
            b: turned(90.0, 120.0, corner),
            sa: big,
            sb: big,
            want: None,
        },
        Pose {
            name: "skew-90",
            a,
            b: End {
                at: DVec3::new(120.0, 30.0, 80.0),
                out: -DVec3::X,
            },
            sa: big,
            sb: big,
            want: None,
        },
        Pose {
            name: "angle-45",
            a,
            b: turned(45.0, 110.0, corner),
            sa: big,
            sb: big,
            want: None,
        },
        Pose {
            name: "angle-135",
            a,
            b: turned(135.0, 110.0, DVec3::new(0.0, 0.0, 150.0)),
            sa: big,
            sb: big,
            want: None,
        },
        Pose {
            name: "two-sizes-90",
            a,
            b: turned(90.0, 120.0, corner),
            sa: big,
            sb: small,
            want: None,
        },
    ]
}

fn run(rect: bool) {
    let mut failed = Vec::new();
    for p in poses(rect) {
        // the long side of the rectangle of the first bar along X; the second bar is laid with its long side where a frame carried along the path brings it
        let (ba, fa) = bar(p.sa, p.a, DVec3::X);
        let (b0, f0) = bar(p.sb, p.b, DVec3::Y);
        let path = Solid::loft_tangent_path(
            &LoftInput::Face { solid: &ba, face: fa },
            &LoftInput::Face { solid: &b0, face: f0 },
            1.0,
            1.0,
        )
        .unwrap();
        let fine: Vec<DVec3> = path
            .windows(2)
            .flat_map(|w| (0..20).map(move |k| w[0].lerp(w[1], k as f64 / 20.0)))
            .chain([path[path.len() - 1]])
            .collect();
        let frames = carried(&fine, DVec3::X);
        let mut end_r = frames[frames.len() - 1].2;
        // a frame carried in a plane stays in it: what is left off an axis is the rounding of the steps
        for ax in [DVec3::X, DVec3::Y, DVec3::Z] {
            if end_r.dot(ax).abs() > 0.999 {
                end_r = ax * end_r.dot(ax).signum();
            }
        }
        let (bb, fb) = bar(p.sb, p.b, end_r);
        let (ia, ib) = (
            LoftInput::Face { solid: &ba, face: fa },
            LoftInput::Face { solid: &bb, face: fb },
        );
        let t0 = std::time::Instant::now();
        let (j, made) = match Solid::loft_tangent(&ia, &ib, 1.0, 1.0) {
            Ok(x) => x,
            Err(e) => {
                failed.push(format!("{}: {e}", p.name));
                continue;
            }
        };
        let took = t0.elapsed().as_secs_f64();
        let mut notes = Vec::new();
        if p.want == Some("arc") && !matches!(made, JoinMade::Arc { .. }) {
            notes.push(format!("not the arc: {made:?}"));
        }
        if !j.is_valid() {
            notes.push("not valid".into());
        }
        if j.cuts_itself() {
            notes.push("cuts itself".into());
        }
        let (aa, ab) = (area(p.sa), area(p.sb));
        let side = 4.0 * 60.0;
        // the sections along the path (not at the very ends)
        let mut least = f64::MAX;
        let mut most = 0.0f64;
        let mut twist = 0.0f64;
        // the long side of the first bar is along X, where the frame starts
        let base = if rect { Some(0.0) } else { None };
        let stations = 12;
        for k in 1..stations {
            let i = k * (frames.len() - 1) / stations;
            let (at, t, r) = frames[i];
            let Some(si) = cut(&j, at, t, side, 0.2) else {
                notes.push(format!("no section at {k}"));
                continue;
            };
            let w = k as f64 / stations as f64;
            // equal profiles: the section of the profile; two sizes: between the two
            let rel = si.area / (aa * (1.0 - w) + ab * w);
            least = least.min(si.area / aa.min(ab));
            most = most.max((rel - 1.0).abs());
            if let Some(b0) = base {
                let mut d = long_side(&si, r, t.cross(r)) - b0;
                d = (d + 90.0).rem_euclid(180.0) - 90.0;
                twist = twist.max(d.abs());
            }
        }
        if least < 0.99 {
            notes.push(format!(
                "the smallest section is {:.1} % of the smaller profile",
                least * 100.0
            ));
        }
        if matches!(p.sa, Shape::Ring(60.0, _) | Shape::Rect(60.0, _))
            && area(p.sa) == area(p.sb)
            && most > 0.01
        {
            notes.push(format!(
                "the section of equal profiles changes by {:.2} %",
                most * 100.0
            ));
        }
        if twist > 1.0 {
            notes.push(format!("the sections turn by {twist:.2} degrees"));
        }
        // tangent at both ends: on the edge of each end the walls of the join are square to the end face, as the walls of the bar are (the normals of the exact surface at the points of a fine mesh)
        let mut worst = 0.0f64;
        let mesh = j.mesh(0.02, 0.1).unwrap();
        let info: Vec<FaceInfo> = j.faces().map(|f| j.face_info(f).unwrap()).collect();
        for e in [p.a, p.b] {
            let mut seen = 0;
            for (t, f) in mesh.tri_face.iter().enumerate() {
                // not the end face itself
                let i = &info[*f as usize];
                if i.kind == FaceKind::Plane && i.normal.dot(e.out).abs() > 0.999 {
                    continue;
                }
                for k in 0..3 {
                    let v = mesh.indices[3 * t + k] as usize;
                    let (q, n) = (mesh.positions[v].as_dvec3(), mesh.normals[v].as_dvec3());
                    if (q - e.at).dot(e.out).abs() < 1e-4 && n.length() > 0.5 {
                        seen += 1;
                        worst = worst.max(n.normalize().dot(e.out).abs().asin().to_degrees());
                    }
                }
            }
            if seen < 8 {
                notes.push(format!("too few points on the edge of an end: {seen}"));
            }
        }
        if worst > 1.0 {
            notes.push(format!(
                "the join leaves an end at {worst:.2} degrees to its axis"
            ));
        }
        println!(
            "{:5} {:13} {:?} {:.1} s: smallest section {:.2} %, change {:.2} %, twist {:.2} deg, ends {:.3} deg{}",
            if rect { "rect" } else { "ring" },
            p.name,
            made,
            took,
            least * 100.0,
            most * 100.0,
            twist,
            worst,
            if notes.is_empty() { String::new() } else { format!(" FAILED: {}", notes.join("; ")) }
        );
        if !notes.is_empty() {
            failed.push(format!("{}: {}", p.name, notes.join("; ")));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn tubes_on_every_pose() {
    run(false);
}

#[test]
fn bars_of_a_rectangle_on_every_pose_do_not_twist() {
    run(true);
}

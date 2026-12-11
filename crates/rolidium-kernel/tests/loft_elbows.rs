// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The kinds of join of two profiles (D173): the arc elbow (a straight run, an exact arc and a straight run), the mitre elbow and the smooth join, between tubes 60/40 mm, a
//! round bar of 20 mm and a bar of a rectangle 40 x 24 mm whose axes meet at 45, 90 and 120 degrees, and the smooth join for axes that pass each other, parallel axes and two
//! different tubes. For each: the volume (the arc S (R theta + the straight runs), the mitre S (d1 + d2)) to 0.1 %, the ends on the profiles, the walls square to the profiles at
//! both ends within 0.1 degree, and for the arc the kinds of the faces (cylinders and a torus for a round profile).

use glam::DVec3;
use rolidium_kernel::{FaceId, FaceInfo, FaceKind, JoinKind, LoftInput, Profile, ProfileSegment, Solid};
use std::f64::consts::PI;

fn ring(o: f64, i: f64) -> Profile {
    let c = |r: f64| {
        vec![ProfileSegment::Circle {
            center: [0.0, 0.0],
            radius: r,
        }]
    };
    Profile {
        loops: if i > 0.0 {
            vec![c(o / 2.0), c(i / 2.0)]
        } else {
            vec![c(o / 2.0)]
        },
    }
}

fn rectangle(w: f64, h: f64) -> Profile {
    let (a, b) = (w / 2.0, h / 2.0);
    let c = [[-a, -b], [a, -b], [a, b], [-a, b]];
    Profile {
        loops: vec![(0..4)
            .map(|i| ProfileSegment::Line {
                a: c[i],
                b: c[(i + 1) % 4],
            })
            .collect()],
    }
}

/// A bar of the profile 100 mm long that ends at `at` with the outward normal `out` (it lies behind the end); the x direction of the profile is z (square to the plane of the
/// turns), so a rectangle lies the same way at both ends.
fn bar(p: &Profile, at: DVec3, out: DVec3) -> Solid {
    let x = if out.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
    Solid::extrude_profile(p, at, -out, x, 100.0).unwrap()
}

fn end_face(s: &Solid, at: DVec3, out: DVec3) -> FaceId {
    s.faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && (i.origin - at).dot(out).abs() < 1e-6 && i.normal.dot(out) > 0.99
        })
        .expect("the end face")
}

fn area(p: &Profile) -> f64 {
    let s = bar(p, DVec3::ZERO, DVec3::Z);
    s.volume().unwrap() / 100.0
}

/// The largest angle between the walls of the join on the edge of an end and the axis there, in degrees, and how many points were seen.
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

/// The two bars of a turn by `theta` degrees whose axes meet at the origin, the first profile `d1` before it on the axis x, the second `d2` after it.
struct Turn {
    a: Solid,
    b: Solid,
    ca: DVec3,
    cb: DVec3,
    da: DVec3,
    eb: DVec3,
}

fn turn(p: &Profile, q: &Profile, theta: f64, d1: f64, d2: f64) -> Turn {
    let t = theta.to_radians();
    let da = DVec3::X;
    let eb = DVec3::new(t.cos(), t.sin(), 0.0);
    let (ca, cb) = (-da * d1, eb * d2);
    Turn {
        a: bar(p, ca, da),
        b: bar(q, cb, -eb),
        ca,
        cb,
        da,
        eb,
    }
}

impl Turn {
    fn inputs(&self) -> [LoftInput<'_>; 2] {
        [
            LoftInput::Face {
                solid: &self.a,
                face: end_face(&self.a, self.ca, self.da),
            },
            LoftInput::Face {
                solid: &self.b,
                face: end_face(&self.b, self.cb, -self.eb),
            },
        ]
    }
}

/// The checks of every join: the volume, the end faces on the profiles and the walls square to them.
fn check(j: &Solid, t: &Turn, want: f64, name: &str) {
    let v = j.volume().unwrap();
    assert!(
        (v - want).abs() < 1e-3 * want,
        "{name}: volume {v:.1} against {want:.1}"
    );
    for (at, out) in [(t.ca, -t.da), (t.cb, t.eb)] {
        // the join lies in front of the profile: its end face is on the plane of the profile, facing the bar
        let f = end_face(j, at, out);
        let i = j.face_info(f).unwrap();
        assert!(
            (i.origin - at).dot(out).abs() < 1e-6,
            "{name}: an end off its profile"
        );
        let (worst, seen) = end_angle(j, at, out);
        assert!(seen > 8, "{name}: the edge of an end was not found");
        assert!(
            worst < 0.1,
            "{name}: the walls leave the profile at {worst:.3} degrees"
        );
    }
}

fn kinds(j: &Solid) -> Vec<FaceKind> {
    j.faces().map(|f| j.face_info(f).unwrap().kind).collect()
}

#[test]
fn tubes_square_to_each_other_with_an_arc_of_80_and_50_and_a_mitre() {
    let p = ring(60.0, 40.0);
    let s = PI / 4.0 * (3600.0 - 1600.0);
    let t = turn(&p, &p, 90.0, 80.0, 80.0);
    let [a, b] = t.inputs();
    let adv = Solid::loft_join_advice(&a, &b, [None, None]).unwrap();
    assert_eq!(adv.kind, JoinKind::Arc);
    let m = adv.meet.unwrap();
    assert!(
        (m.largest_radius() - 80.0).abs() < 1e-9 && (m.reach_in - 30.0).abs() < 1e-6,
        "{m:?}"
    );
    // the largest radius: one part of a torus, no straight runs
    let (j, r) = Solid::loft_arc_elbow(&a, &b, None, [None, None]).unwrap();
    assert!((r - 80.0).abs() < 1e-9);
    check(&j, &t, 197_392.0, "arc 80");
    assert!(
        kinds(&j).contains(&FaceKind::Torus) && !kinds(&j).contains(&FaceKind::Other),
        "{:?}",
        kinds(&j)
    );
    // R 50: straight runs of 30 mm at both ends (cylinders) and the torus between them
    let (j, _) = Solid::loft_arc_elbow(&a, &b, Some(50.0), [None, None]).unwrap();
    check(&j, &t, s * (50.0 * PI / 2.0 + 60.0), "arc 50");
    assert!((j.volume().unwrap() - 217_618.0).abs() < 1.0);
    let k = kinds(&j);
    assert!(
        k.contains(&FaceKind::Torus) && k.contains(&FaceKind::Cylinder) && !k.contains(&FaceKind::Other),
        "{k:?}"
    );
    // the mitre
    let j = Solid::loft_mitre_elbow(&a, &b, [None, None]).unwrap();
    check(&j, &t, 251_327.0, "mitre");
    assert!(!kinds(&j).contains(&FaceKind::Other));
}

#[test]
fn turns_of_45_and_120_degrees() {
    let p = ring(60.0, 40.0);
    let s = PI / 4.0 * (3600.0 - 1600.0);
    for (deg, d1, d2) in [(45.0, 80.0, 100.0), (120.0, 80.0, 100.0)] {
        let t = turn(&p, &p, deg, d1, d2);
        let [a, b] = t.inputs();
        let th = f64::to_radians(deg);
        for radius in [None, Some(35.0)] {
            let (j, r) = Solid::loft_arc_elbow(&a, &b, radius, [None, None]).unwrap();
            let tl = r * (th / 2.0).tan();
            if radius.is_none() {
                assert!((r - 80.0 / (th / 2.0).tan()).abs() < 1e-9);
            }
            check(
                &j,
                &t,
                s * (r * th + (d1 - tl) + (d2 - tl)),
                &format!("arc {deg} R {r:.2}"),
            );
            assert!(kinds(&j).contains(&FaceKind::Torus));
        }
        let j = Solid::loft_mitre_elbow(&a, &b, [None, None]).unwrap();
        check(&j, &t, s * (d1 + d2), &format!("mitre {deg}"));
    }
}

#[test]
fn ends_too_near_the_meeting_of_the_axes_say_how_many_mm_are_missing() {
    let p = ring(60.0, 40.0);
    let t = turn(&p, &p, 90.0, 20.0, 20.0);
    let [a, b] = t.inputs();
    let e = Solid::loft_arc_elbow(&a, &b, None, [None, None])
        .unwrap_err()
        .to_string();
    assert!(e.contains("10 mm are missing"), "{e}");
    // a radius too large or too small for the room
    let t = turn(&p, &p, 90.0, 80.0, 80.0);
    let [a, b] = t.inputs();
    let e = Solid::loft_arc_elbow(&a, &b, Some(90.0), [None, None])
        .unwrap_err()
        .to_string();
    assert!(e.contains("at most 80 mm"), "{e}");
    let e = Solid::loft_arc_elbow(&a, &b, Some(25.0), [None, None])
        .unwrap_err()
        .to_string();
    assert!(e.contains("cut through itself"), "{e}");
}

#[test]
fn a_round_bar_and_a_bar_of_a_rectangle_with_an_arc_and_a_mitre() {
    for (name, p) in [
        ("rod 20", ring(20.0, 0.0)),
        ("rectangle 40 x 24", rectangle(40.0, 24.0)),
    ] {
        let s = area(&p);
        for deg in [60.0, 90.0] {
            let t = turn(&p, &p, deg, 60.0, 60.0);
            let [a, b] = t.inputs();
            let th = f64::to_radians(deg);
            let (j, r) = Solid::loft_arc_elbow(&a, &b, Some(30.0), [None, None])
                .unwrap_or_else(|e| panic!("{name} {deg}: {e}"));
            let tl = r * (th / 2.0).tan();
            check(
                &j,
                &t,
                s * (r * th + 2.0 * (60.0 - tl)),
                &format!("{name} arc {deg}"),
            );
            let j =
                Solid::loft_mitre_elbow(&a, &b, [None, None]).unwrap_or_else(|e| panic!("{name} {deg}: {e}"));
            check(&j, &t, s * 120.0, &format!("{name} mitre {deg}"));
        }
    }
}

#[test]
fn axes_that_do_not_meet_and_different_profiles_are_offered_the_smooth_join() {
    let p = ring(60.0, 40.0);
    // axes that pass each other 30 mm apart
    let a = bar(&p, DVec3::new(-80.0, 0.0, 0.0), DVec3::X);
    let b = bar(&p, DVec3::new(0.0, 80.0, 30.0), -DVec3::Y);
    // parallel axes 50 mm apart, the profiles facing each other
    let c = bar(&p, DVec3::new(100.0, 50.0, 0.0), -DVec3::X);
    // two different tubes on square axes
    let q = ring(40.0, 30.0);
    let d = bar(&q, DVec3::new(0.0, 90.0, 0.0), -DVec3::Y);
    let fa = end_face(&a, DVec3::new(-80.0, 0.0, 0.0), DVec3::X);
    for (other, at, out, name) in [
        (&b, DVec3::new(0.0, 80.0, 30.0), -DVec3::Y, "skew"),
        (&c, DVec3::new(100.0, 50.0, 0.0), -DVec3::X, "parallel"),
        (&d, DVec3::new(0.0, 90.0, 0.0), -DVec3::Y, "two sizes"),
    ] {
        let ia = LoftInput::Face { solid: &a, face: fa };
        let ib = LoftInput::Face {
            solid: other,
            face: end_face(other, at, out),
        };
        let adv = Solid::loft_join_advice(&ia, &ib, [None, None]).unwrap();
        assert_eq!(adv.kind, JoinKind::Smooth, "{name}");
        assert!(
            Solid::loft_arc_elbow(&ia, &ib, None, [None, None]).is_err(),
            "{name}: no arc elbow"
        );
        let (j, _) = Solid::loft_tangent(&ia, &ib, 1.0, 1.0).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (w, n) = end_angle(&j, DVec3::new(-80.0, 0.0, 0.0), DVec3::X);
        assert!(n > 8 && w < 0.1, "{name}: {w}");
        let (w, n) = end_angle(&j, at, out);
        assert!(n > 8 && w < 0.1, "{name}: {w}");
        // the ends lie on the profiles
        end_face(&j, DVec3::new(-80.0, 0.0, 0.0), -DVec3::X);
        end_face(&j, at, -out);
        // the volume: the same profile carried square to the path of its centre is S times the length of the path (Pappus and Guldin); a profile that changes lies
        // between the two areas times the length, and the exact volume agrees with that of its fine mesh
        let path = Solid::loft_tangent_path(&ia, &ib, 1.0, 1.0).unwrap();
        let len: f64 = path.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let v = j.volume().unwrap();
        let mesh = j.mesh(0.01, 0.05).unwrap();
        let mv: f64 = mesh
            .indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| mesh.positions[t[k] as usize].as_dvec3());
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        eprintln!("{name}: volume {v:.1}, S L {:.1}, mesh {mv:.1}", area(&p) * len);
        assert!(
            (mv - v).abs() < 1e-3 * v,
            "{name}: the mesh gives {mv:.1} against {v:.1}"
        );
        if name == "two sizes" {
            assert!(
                v > area(&q) * len && v < area(&p) * len,
                "{name}: {v:.1} outside the areas times {len:.2} mm"
            );
        } else {
            let want = area(&p) * len;
            assert!(
                (v - want).abs() < 1e-3 * want,
                "{name}: volume {v:.1} against S L {want:.1}"
            );
        }
    }
    // on one axis: the direct join
    let e = bar(&p, DVec3::new(30.0, 0.0, 0.0), -DVec3::X);
    let ia = LoftInput::Face { solid: &a, face: fa };
    let ie = LoftInput::Face {
        solid: &e,
        face: end_face(&e, DVec3::new(30.0, 0.0, 0.0), -DVec3::X),
    };
    assert_eq!(
        Solid::loft_join_advice(&ia, &ie, [None, None]).unwrap().kind,
        JoinKind::Direct
    );
}

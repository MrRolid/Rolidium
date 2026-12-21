// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Cuts through threads in a script and over the MCP (R3-4): a circle exactly on the radius of the roots of an inside thread is cut with the tool 0.001 mm
//! larger and the answer says so; a ring from the flat crests of an outside thread outwards removes nothing and is refused (the document is unchanged; R3-4
//! dropped the pieces of no volume the calculation left, since R3-6 the calculation leaves one piece and the tool is found to share no volume). The tubes are made as a person makes them (a helix, a profile in a plane through the axis, a sweep), generic sizes.

use glam::DVec3;
use rolidium_cli::mcp::Server;
use rolidium_cli::Runner;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, CurveDef, Document, LoftRef, PullMode, SketchTarget, SweepMode, SweepPath};
use rolidium_kernel::HelixDef;
use serde_json::json;
use std::f64::consts::PI;
use std::time::Duration;

/// The height of the basic metric profile above its root.
fn metric(p: f64) -> f64 {
    0.625 * 0.866_025_403_784_438_6 * p
}

/// The profile of a metric tooth (or groove) from 0.1 of the pitch below `base` out to `base + h`, centred at the height `z0`.
fn tooth(p: f64, base: f64, z0: f64) -> Vec<DVec2> {
    let e = 0.1 * p;
    let below = 3.0 * p / 8.0 + e * 0.577_350_269_189_625_8;
    let h = metric(p);
    vec![
        DVec2::new(base - e, z0 - below),
        DVec2::new(base + h, z0 - p / 16.0),
        DVec2::new(base + h, z0 + p / 16.0),
        DVec2::new(base - e, z0 + below),
    ]
}

fn polygon(d: &mut Document, pts: &[DVec2], body: Option<u64>) -> u64 {
    let mut sk = None;
    for i in 0..pts.len() {
        let target = match sk {
            None => SketchTarget::New {
                plane: PlaneDef::xz(),
                body,
            },
            Some(s) => SketchTarget::Existing(s),
        };
        let c = d
            .apply(Command::AddEntity {
                target,
                entity: Entity::Line {
                    a: pts[i],
                    b: pts[(i + 1) % pts.len()],
                },
            })
            .unwrap();
        sk = sk.or(c.created_sketch);
    }
    sk.unwrap()
}

fn helix(d: &mut Document, z: f64, radius: f64, pitch: f64, turns: f64) -> u64 {
    d.apply(Command::AddCurve {
        def: CurveDef::Helix(HelixDef {
            origin: DVec3::new(0.0, 0.0, z),
            axis: DVec3::Z,
            x_dir: DVec3::X,
            radius,
            pitch,
            turns,
            right: true,
            start_deg: 0.0,
            cone_deg: 0.0,
        }),
    })
    .unwrap()
    .created_curve
    .unwrap()
}

/// A tube of the length `l` with a metric outside thread (diameter, pitch) and a metric inside thread: the outside root and crest, the bore and the inside root.
fn tube(outer: (f64, f64), inner: (f64, f64), l: f64) -> (Document, [f64; 4]) {
    tube_with(outer, inner, l, true)
}

/// [`tube`] with or without its outside thread (without: a plain outside of the radius of the roots).
fn tube_with(outer: (f64, f64), inner: (f64, f64), l: f64, outside_thread: bool) -> (Document, [f64; 4]) {
    let (po, pi) = (outer.1, inner.1);
    let out_root = outer.0 / 2.0 - metric(po);
    let in_crest = inner.0 / 2.0 - metric(pi);
    let mut d = Document::new();
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::base(),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: out_root,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    d.apply(Command::AddEntity {
        target: SketchTarget::Existing(sk),
        entity: Entity::Circle {
            center: DVec2::ZERO,
            radius: in_crest,
        },
    })
    .unwrap();
    let regions = d.sketches()[0].sketch.regions();
    let ring = (0..regions.len())
        .min_by(|a, b| {
            let want = PI * (out_root * out_root - in_crest * in_crest);
            (regions[*a].area() - want)
                .abs()
                .total_cmp(&(regions[*b].area() - want).abs())
        })
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: ring,
        distance: l,
        mode: PullMode::New,
    })
    .unwrap();
    let core = d.bodies()[0].id;
    if outside_thread {
        let c = helix(&mut d, po, out_root, po, (l - 2.0 * po) / po);
        let sk = polygon(&mut d, &tooth(po, out_root, po), Some(core));
        d.apply(Command::Sweep {
            profile: LoftRef::Region {
                sketch: sk,
                region: 0,
            },
            path: SweepPath::Curve(c),
            mode: SweepMode::Add,
            rounded: false,
        })
        .unwrap();
    }
    let c = helix(&mut d, -pi, in_crest, pi, (l + 2.0 * pi) / pi);
    let sk = polygon(&mut d, &tooth(pi, in_crest, -pi), None);
    d.apply(Command::Sweep {
        profile: LoftRef::Region {
            sketch: sk,
            region: 0,
        },
        path: SweepPath::Curve(c),
        mode: SweepMode::Cut,
        rounded: false,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    (
        d,
        [out_root, out_root + metric(po), in_crest, in_crest + metric(pi)],
    )
}

#[test]
fn a_script_cuts_a_circle_on_the_roots_of_a_thread_with_the_tool_moved() {
    let (d, [_, _, _, in_root]) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
    let before = d.bodies()[0].solid.volume().unwrap();
    let mut r = Runner::new();
    r.quiet = true;
    r.doc = d;
    r.run_line("sketch xy 15").unwrap();
    r.run_line(&format!("circle 0 0 {}", 2.0 * in_root)).unwrap();
    r.run_line("pull-region 0 -16 cut")
        .unwrap_or_else(|e| panic!("{e}"));
    let log = r.log.join("\n");
    assert!(
        log.contains("The tool lay on the radius of a crest or a root of the thread of 'Tube'")
            && log.contains("by 0.001 mm"),
        "{log}"
    );
    // the teeth of the inside thread are gone: the tube lost something, at most the whole circle 0.001 mm larger
    let after = r.doc.bodies()[0].solid.volume().unwrap();
    assert_eq!(r.doc.bodies().len(), 1);
    assert!(
        after < before && before - after < PI * (in_root + 0.001).powi(2) * 15.0,
        "{before} {after}"
    );
}

#[test]
fn the_mcp_cuts_a_circle_on_the_roots_and_refuses_a_ring_on_the_crests() {
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    // the circle on the roots of the inside thread, through
    let (d, [_, _, _, in_root]) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
    s.runner.doc = d;
    let call = |s: &mut Server, tool: &str, args: serde_json::Value| s.call_tool(tool, &args).unwrap();
    let r = call(&mut s, "start_sketch", json!({"on": "top"}));
    assert!(!r.is_error, "{}", r.text);
    let r = call(
        &mut s,
        "sketch_circle",
        json!({"cx": 0.0, "cy": 0.0, "diameter": 2.0 * in_root}),
    );
    assert!(!r.is_error, "{}", r.text);
    let r = call(
        &mut s,
        "pull_region",
        json!({"region": 0, "distance": -16.0, "mode": "cut"}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("so it was made larger by 0.001 mm"), "{}", r.text);
    // a ring from the flat crests of the outside thread outwards: nothing to remove, no body of no volume, the tube as it was
    let (d, [_, out_crest, _, _]) = tube((16.0, 2.0), (8.0, 1.25), 20.0);
    let before = d.bodies()[0].solid.volume().unwrap();
    s.runner.doc = d;
    let r = call(&mut s, "start_sketch", json!({"on": "top"}));
    assert!(!r.is_error, "{}", r.text);
    for dia in [2.0 * out_crest, 2.0 * out_crest + 2.0] {
        let r = call(
            &mut s,
            "sketch_circle",
            json!({"cx": 0.0, "cy": 0.0, "diameter": dia}),
        );
        assert!(!r.is_error, "{}", r.text);
    }
    let regions = call(&mut s, "list_regions", json!({}));
    // the ring is the region whose area is that of the ring
    let want = PI * ((out_crest + 1.0).powi(2) - out_crest.powi(2));
    let label = regions
        .text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let label: u32 = l
                .strip_prefix("region ")?
                .split(':')
                .next()?
                .trim()
                .parse()
                .ok()?;
            let area: f64 = l.split("area ").nth(1)?.split(' ').next()?.parse().ok()?;
            Some((label, (area - want).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or_else(|| panic!("{}", regions.text))
        .0;
    let r = call(
        &mut s,
        "pull_region",
        json!({"region": label, "distance": -21.0, "mode": "cut"}),
    );
    assert!(r.is_error, "{}", r.text);
    // R3-6: the side of the prism has the hand of the crests now, so the calculation leaves the tube in one piece with its faces split (it left pieces of no
    // volume before); either way nothing was changed
    assert!(r.text.contains("the shape only touches the body"), "{}", r.text);
    assert_eq!(s.runner.doc.bodies().len(), 1);
    assert_eq!(s.runner.doc.bodies()[0].solid.volume().unwrap(), before);
}

/// A plate 38 x 16 of the thickness `l` with a hole with a metric inside thread on the Z axis, 11 mm off the middle of the plate: the bore and the inside root.
fn plate(inner: (f64, f64), l: f64) -> (Document, [f64; 2]) {
    let pi = inner.1;
    let in_crest = inner.0 / 2.0 - metric(pi);
    let mut d = Document::new();
    let corners = [
        DVec2::new(-8.0, -8.0),
        DVec2::new(30.0, -8.0),
        DVec2::new(30.0, 8.0),
        DVec2::new(-8.0, 8.0),
    ];
    let mut sk = None;
    for i in 0..4 {
        let target = match sk {
            None => SketchTarget::New {
                plane: PlaneDef::base(),
                body: None,
            },
            Some(s) => SketchTarget::Existing(s),
        };
        let c = d
            .apply(Command::AddEntity {
                target,
                entity: Entity::Line {
                    a: corners[i],
                    b: corners[(i + 1) % 4],
                },
            })
            .unwrap();
        sk = sk.or(c.created_sketch);
    }
    let sk = sk.unwrap();
    d.apply(Command::AddEntity {
        target: SketchTarget::Existing(sk),
        entity: Entity::Circle {
            center: DVec2::ZERO,
            radius: in_crest,
        },
    })
    .unwrap();
    let regions = d.sketches()[0].sketch.regions();
    let want = 38.0 * 16.0 - PI * in_crest * in_crest;
    let holed = (0..regions.len())
        .min_by(|a, b| {
            (regions[*a].area() - want)
                .abs()
                .total_cmp(&(regions[*b].area() - want).abs())
        })
        .unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: holed,
        distance: l,
        mode: PullMode::New,
    })
    .unwrap();
    let c = helix(&mut d, -pi, in_crest, pi, (l + 2.0 * pi) / pi);
    let sk = polygon(&mut d, &tooth(pi, in_crest, -pi), None);
    d.apply(Command::Sweep {
        profile: LoftRef::Region {
            sketch: sk,
            region: 0,
        },
        path: SweepPath::Curve(c),
        mode: SweepMode::Cut,
        rounded: false,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    (d, [in_crest, in_crest + metric(pi)])
}

#[test]
fn a_threaded_hole_off_the_middle_of_a_plate_is_found_and_cut_with_the_tool_moved() {
    let (d, [in_crest, in_root]) = plate((12.0, 1.75), 10.0);
    // the thread lies round the axis of its bore, not round the middle of the box of the plate
    let solid = &d.bodies()[0].solid;
    assert!(solid.has_helix_faces());
    let threads = solid.thread_radii();
    assert_eq!(threads.len(), 1, "{threads:?}");
    let t = &threads[0];
    assert_eq!(t.axis, DVec3::Z);
    assert!(t.origin.truncate().length() < 1e-6, "{:?}", t.origin);
    for r in [in_crest, in_root] {
        assert!(t.radii.iter().any(|x| (x - r).abs() < 1e-3), "{r} {:?}", t.radii);
    }
    // a circle on the roots, through: made with the right volume
    let before = solid.volume().unwrap();
    let mut r = Runner::new();
    r.quiet = true;
    r.doc = d;
    r.run_line("sketch xy 10").unwrap();
    r.run_line(&format!("circle 0 0 {}", 2.0 * in_root)).unwrap();
    r.run_line("pull-region 0 -11 cut")
        .unwrap_or_else(|e| panic!("{e}"));
    let after = r.doc.bodies()[0].solid.volume().unwrap();
    let teeth = PI * (in_root * in_root - in_crest * in_crest) * 10.0;
    assert_eq!(r.doc.bodies().len(), 1);
    assert!(
        before - after > 0.4 * teeth && before - after < 0.6 * teeth + PI * 2.0 * in_root * 0.001 * 10.0,
        "{before} {after} {teeth}\n{}",
        r.log.join("\n")
    );
    // the calculation fails on the face of the roots (as on a tube): the thread round the bore is found, so the tool is moved
    let log = r.log.join("\n");
    assert!(log.contains("so it was made larger by 0.001 mm"), "{log}");
}

/// R3-5: a sketch on the top of the tube (z = 15) with a circle of the radius `r` on the axis and the circles `more` (centre x, radius).
fn top_sketch(d: &mut Document, r: f64, more: &[(f64, f64)]) -> u64 {
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, 15.0), DVec3::Z),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: r,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    for (x, rr) in more {
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: Entity::Circle {
                center: DVec2::new(*x, 0.0),
                radius: *rr,
            },
        })
        .unwrap();
    }
    sk
}

/// The regions of the sketch `sk` whose area is within 1 % of one of `areas`, in that order.
fn regions_of_area(d: &Document, sk: u64, areas: &[f64]) -> Vec<usize> {
    let regs = d.sketches().iter().find(|s| s.id == sk).unwrap().sketch.regions();
    areas
        .iter()
        .map(|a| {
            (0..regs.len())
                .find(|i| (regs[*i].area() - a).abs() < 0.01 * a)
                .unwrap_or_else(|| panic!("no region of the area {a}"))
        })
        .collect()
}

const MOVED: &str = "The tool lay on the radius of a crest or a root of the thread of 'Tube'";

#[test]
fn several_regions_pulled_at_once_are_each_cut_with_the_tool_moved_off_the_thread() {
    use rolidium_doc::PullItem;
    // the circle on the roots of the inside thread and a small hole in the wall, cut through together
    let (mut d, [_, _, _, in_root]) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
    let before = d.bodies()[0].solid.volume().unwrap();
    let sk = top_sketch(&mut d, in_root, &[(3.9, 0.4)]);
    let regs = regions_of_area(&d, sk, &[PI * in_root * in_root, PI * 0.16]);
    let c = d
        .apply(Command::PullMany {
            items: regs
                .iter()
                .map(|r| PullItem::Region {
                    sketch: sk,
                    region: *r,
                })
                .collect(),
            distance: -16.0,
            mode: PullMode::Cut,
        })
        .unwrap_or_else(|e| panic!("{e}"));
    let n = c.notice.unwrap_or_default();
    assert!(n.contains(MOVED) && n.contains("made larger by 0.001 mm"), "{n}");
    assert_eq!(d.bodies().len(), 1);
    let b = &d.bodies()[0].solid;
    assert!(b.is_valid());
    // the teeth and the hole are gone: at least the hole, at most both tools 0.001 mm larger
    let lost = before - b.volume().unwrap();
    let small = PI * 0.4f64.powi(2) * 15.0;
    assert!(
        lost > small && lost < PI * (in_root + 0.001).powi(2) * 15.0 + PI * 0.401f64.powi(2) * 15.0,
        "{lost}"
    );
    // a pull of several regions that are not on a thread: no tool is moved
    let (mut d, _) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
    let sk = top_sketch(&mut d, 3.6, &[(4.3, 0.3)]);
    let regs = regions_of_area(&d, sk, &[PI * 0.09]);
    let c = d
        .apply(Command::PullMany {
            items: vec![PullItem::Region {
                sketch: sk,
                region: regs[0],
            }],
            distance: -5.0,
            mode: PullMode::Cut,
        })
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(c.notice.is_none_or(|n| !n.contains(MOVED)));
}

/// The tube with only its inside thread and a plug of the radius of the roots on its top (z 15 to 18), and the top face of the plug.
fn plugged() -> (Document, rolidium_kernel::FaceId, f64) {
    let (mut d, [_, _, _, in_root]) = tube_with((12.0, 1.75), (5.0, 0.8), 15.0, false);
    let sk = top_sketch(&mut d, in_root, &[]);
    let plug = regions_of_area(&d, sk, &[PI * in_root * in_root])[0];
    d.apply(Command::PullRegion {
        sketch: sk,
        region: plug,
        distance: 3.0,
        mode: PullMode::Add,
    })
    .unwrap();
    assert_eq!(d.bodies().len(), 1);
    let s = &d.bodies()[0].solid;
    let top = s
        .faces()
        .find(|f| {
            s.face_info(*f).is_ok_and(|i| {
                i.kind == rolidium_kernel::FaceKind::Plane && i.normal.z > 0.9 && i.origin.z > 17.9
            })
        })
        .unwrap();
    (d, top, in_root)
}

#[test]
fn a_face_whose_border_lies_on_the_roots_of_a_thread_is_pulled_with_the_tool_moved() {
    // the top face of the plug pulled down through the tube: the prism of the face lies on the roots of the inside thread (the kernel gives no closed body)
    for (distance, mode) in [(-19.0, PullMode::Auto), (-10.0, PullMode::Cut)] {
        let (mut d, top, in_root) = plugged();
        let id = d.bodies()[0].id;
        let before = d.bodies()[0].solid.volume().unwrap();
        let c = d
            .apply(Command::PullFace {
                body: id,
                face: top,
                distance,
                mode,
            })
            .unwrap_or_else(|e| panic!("{distance}: {e}"));
        let n = c.notice.unwrap_or_default();
        assert!(n.contains(MOVED) && n.contains("by 0.001 mm"), "{n}");
        assert_eq!(d.bodies().len(), 1);
        let b = &d.bodies()[0].solid;
        assert!(b.is_valid());
        // the plug went (its volume exactly) and the teeth below it up to the depth: at most the prism 0.001 mm larger
        let lost = before - b.volume().unwrap();
        let plug = PI * in_root * in_root * 3.0;
        let most = PI * (in_root + 0.001).powi(2) * -distance;
        assert!(lost > plug && lost < most, "{distance}: {lost} {plug} {most}");
    }
}

#[test]
fn a_cut_by_combine_with_a_tool_on_the_roots_of_a_thread_is_made_with_the_tool_moved() {
    use rolidium_doc::CombineOp;
    for keep_tools in [true, false] {
        let (mut d, [_, _, _, in_root]) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
        let before = d.bodies()[0].solid.volume().unwrap();
        let pin =
            rolidium_kernel::Solid::cylinder(in_root, 17.0, DVec3::new(0.0, 0.0, -1.0), DVec3::Z).unwrap();
        let pin_volume = pin.volume().unwrap();
        d.apply(Command::AddSolids { solids: vec![pin] }).unwrap();
        let (tube_id, pin_id) = (d.bodies()[0].id, d.bodies()[1].id);
        let c = d
            .apply(Command::Combine {
                target: tube_id,
                tools: vec![pin_id],
                op: CombineOp::Cut,
                keep_tools,
                source_colors: false,
                tolerance: 0.0,
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let n = c.notice.unwrap_or_default();
        assert!(n.contains(MOVED) && n.contains("by 0.001 mm"), "{n}");
        let t = d.bodies().iter().find(|b| b.id == tube_id).unwrap();
        assert!(t.solid.is_valid());
        let lost = before - t.solid.volume().unwrap();
        assert!(
            lost > 0.0 && lost < PI * (in_root + 0.001).powi(2) * 15.0,
            "{lost}"
        );
        // the body of the tool in the document is the tool as it was drawn
        match d.bodies().iter().find(|b| b.id == pin_id) {
            Some(p) => {
                assert!(keep_tools);
                assert_eq!(p.solid.volume().unwrap(), pin_volume);
            }
            None => assert!(!keep_tools),
        }
    }
    // a tool off the radii of the thread (a pin in the wall) is cut as drawn
    let (mut d, _) = tube((12.0, 1.75), (5.0, 0.8), 15.0);
    let pin = rolidium_kernel::Solid::cylinder(0.3, 17.0, DVec3::new(4.3, 0.0, -1.0), DVec3::Z).unwrap();
    d.apply(Command::AddSolids { solids: vec![pin] }).unwrap();
    let (tube_id, pin_id) = (d.bodies()[0].id, d.bodies()[1].id);
    let c = d
        .apply(Command::Combine {
            target: tube_id,
            tools: vec![pin_id],
            op: CombineOp::Cut,
            keep_tools: false,
            source_colors: false,
            tolerance: 0.0,
        })
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(c.notice.is_none_or(|n| !n.contains(MOVED)));
}

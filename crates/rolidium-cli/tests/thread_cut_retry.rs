// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Cuts through threads in a script and over the MCP (R3-4): a circle exactly on the radius of the roots of an inside thread is cut with the tool 0.001 mm
//! larger and the answer says so; a ring from the flat crests of an outside thread outwards removes nothing, and the pieces of no volume the calculation left are
//! dropped (the document is unchanged). The tubes are made as a person makes them (a helix, a profile in a plane through the axis, a sweep), generic sizes.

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
    assert!(r.text.contains("pieces of no volume"), "{}", r.text);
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

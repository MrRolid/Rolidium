// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Cuts through threads (R3-3, a study, ignored by default): tubes with an outside and an inside thread made by the tools of the program (a helix, a profile in a
//! plane through the axis, a sweep that adds the teeth of the outside thread to the core and cuts the grooves of the inside thread into the bore), metric and
//! a plain triangle, three sizes, and the same tubes without a thread as the control. Every tube gets the cuts a person makes: circles and rings on the axis
//! through the thread, beyond it and round it, circles off the axis, a rectangle across the thread and a flat on it, a part of the thread taken away on a length
//! and a cross hole. Each cut is made by the document (`PullRegion` with `Cut`: the checks and the other ways of the cut are those of the window), and what it
//! removed is compared with an independent count: points in the tool, tested against the triangles of the body before the cut.
//!
//! `cargo test --release -p rolidium-doc --test thread_cuts -- --ignored --nocapture` prints the table (`ROLIDIUM_THREAD_CUTS=quick` runs one size, `flush`
//! only the profiles drawn with their base on the surface, `extra` only the pipe threads and the long tubes;
//! `ROLIDIUM_THREAD_CUTS_ONLY=<label>` the tubes whose label contains it). `ROLIDIUM_TEST_THREAD_FILE` names a copy of a file with a threaded body for
//! `cuts_of_a_file`: the same kinds of cut are made at the radii found on its thread (nothing of the file is written anywhere; `ROLIDIUM_THREAD_SLEEVE`
//! turns the body down to a sleeve round its thread first, `ROLIDIUM_THREAD_WATCH` prints the tolerances of the body after each cut,
//! `ROLIDIUM_THREAD_REPEAT=<name>` makes the cuts of that name five times). One test runs by default: a cut leaves the body it was given as it was.

use glam::DVec3;
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{Command, CurveDef, Document, PullMode, SketchTarget};
use rolidium_kernel::meshdist::MeshTree;
use rolidium_kernel::{FaceKind, HelixDef, Solid};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const TAN30: f64 = 0.577_350_269_189_625_8;
/// The longest a cut may take before it is cancelled (a case that runs longer is reported as such).
const CUT_LIMIT: Duration = Duration::from_secs(150);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Metric,
    Triangle,
    /// The same profiles drawn with their base on the surface of the core or of the bore (snapped to its edge), not reaching into it.
    MetricFlush,
    TriangleFlush,
    /// The Whitworth profile of pipe threads: a sharp triangle of 55 degrees, 0.64 of the pitch deep.
    Whitworth,
    Plain,
}

impl Shape {
    fn flush(self) -> bool {
        matches!(self, Shape::MetricFlush | Shape::TriangleFlush)
    }

    fn triangle(self) -> bool {
        matches!(self, Shape::Triangle | Shape::TriangleFlush | Shape::Whitworth)
    }

    /// The tangent of half the angle of the flanks.
    fn half_angle_tan(self) -> f64 {
        if self == Shape::Whitworth {
            27.5f64.to_radians().tan()
        } else {
            TAN30
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Spec {
    label: &'static str,
    /// Major diameter and pitch of the outside thread.
    outer: (f64, f64),
    /// Major diameter and pitch of the inside thread.
    inner: (f64, f64),
    length: f64,
    shape: Shape,
}

/// The radii of a threaded tube: the core of the outside thread (root) and its crest, the bore (crest of the inside thread) and the root of its grooves.
#[derive(Clone, Copy, Debug)]
struct Radii {
    out_root: f64,
    out_crest: f64,
    in_crest: f64,
    in_root: f64,
    po: f64,
    pi: f64,
    length: f64,
}

/// Height of the tooth above the root radius: the basic metric profile (5/8 of the triangle of 60 degrees) or a sharp triangle of 0.6 of the pitch.
fn tooth_height(shape: Shape, p: f64) -> f64 {
    if shape == Shape::Whitworth {
        0.640_327 * p
    } else if shape.triangle() {
        0.6 * p
    } else {
        0.625 * 0.866_025_403_784_438_6 * p
    }
}

fn radii(s: &Spec) -> Radii {
    let (dout, po) = s.outer;
    let (din, pi) = s.inner;
    let ho = tooth_height(s.shape, po);
    let hi = tooth_height(s.shape, pi);
    // the core and the bore by the basic profile of the kind (metric, or Whitworth for pipe threads)
    let basic = if s.shape == Shape::Whitworth {
        Shape::Whitworth
    } else {
        Shape::Metric
    };
    Radii {
        out_root: dout / 2.0 - tooth_height(basic, po),
        out_crest: dout / 2.0 - tooth_height(basic, po) + ho,
        in_crest: din / 2.0 - tooth_height(basic, pi),
        in_root: din / 2.0 - tooth_height(basic, pi) + hi,
        po,
        pi,
        length: s.length,
    }
}

/// The profile of a tooth (outside thread) or of a groove (inside thread) in the sketch on the XZ plane (x = radius, y = height): from `base - 0.1 p` (inside
/// the core, or in the empty bore) out to `base + height`, symmetric about `z0`; the width at `base` is 3/4 of the pitch (metric) or the sides of 60 degrees
/// of the triangle. It is narrower than the pitch, so the turns do not touch.
fn tooth(shape: Shape, p: f64, base: f64, z0: f64) -> Vec<DVec2> {
    tooth_reaching(shape, p, base, z0, if shape.flush() { 0.0 } else { 0.1 * p })
}

/// The same profile reaching `e` past the core or the bore (R3-4: a flush profile moved by 0.001 mm, as the advice says).
fn tooth_reaching(shape: Shape, p: f64, base: f64, z0: f64, e: f64) -> Vec<DVec2> {
    let h = tooth_height(shape, p);
    let below = if shape.triangle() {
        (h + e) * shape.half_angle_tan()
    } else {
        3.0 * p / 8.0 + e * TAN30
    };
    let mut v = vec![DVec2::new(base - e, z0 - below)];
    match shape.triangle() {
        true => v.push(DVec2::new(base + h, z0)),
        false => {
            v.push(DVec2::new(base + h, z0 - p / 16.0));
            v.push(DVec2::new(base + h, z0 + p / 16.0));
        }
    }
    v.push(DVec2::new(base - e, z0 + below));
    v
}

fn polygon(d: &mut Document, plane: PlaneDef, body: Option<u64>, pts: &[DVec2]) -> u64 {
    let mut sk = None;
    for i in 0..pts.len() {
        let target = match sk {
            None => SketchTarget::New { plane, body },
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

/// The region of a sketch whose area is nearest to `area`.
fn region_by_area(d: &Document, sk: u64, area: f64) -> usize {
    let s = d.sketches().iter().find(|s| s.id == sk).unwrap();
    let regions = s.sketch.regions();
    (0..regions.len())
        .min_by(|a, b| {
            (regions[*a].area() - area)
                .abs()
                .total_cmp(&(regions[*b].area() - area).abs())
        })
        .unwrap()
}

/// A threaded tube made as a person makes it in the window. `None` with the reason when the program refused a step.
fn build(s: &Spec) -> Result<Document, String> {
    build_reaching(s, None)
}

/// [`build`] with the profiles reaching `reach` past the core and the bore (`None`: as the shape draws them).
fn build_reaching(s: &Spec, reach: Option<f64>) -> Result<Document, String> {
    let profile = |shape: Shape, p: f64, base: f64, z0: f64| match reach {
        Some(e) => tooth_reaching(shape, p, base, z0, e),
        None => tooth(shape, p, base, z0),
    };
    let r = radii(s);
    let mut d = Document::new();
    // the tube: the core of the outside thread with the bore of the inside thread, pulled up by the length
    let c = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::base(),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: r.out_root,
            },
        })
        .map_err(|e| e.to_string())?;
    let sk = c.created_sketch.unwrap();
    d.apply(Command::AddEntity {
        target: SketchTarget::Existing(sk),
        entity: Entity::Circle {
            center: DVec2::ZERO,
            radius: r.in_crest,
        },
    })
    .map_err(|e| e.to_string())?;
    let ring = region_by_area(&d, sk, PI * (r.out_root.powi(2) - r.in_crest.powi(2)));
    d.apply(Command::PullRegion {
        sketch: sk,
        region: ring,
        distance: s.length,
        mode: PullMode::New,
    })
    .map_err(|e| format!("tube: {e}"))?;
    if s.shape == Shape::Plain {
        return Ok(d);
    }
    let core = d.bodies()[0].id;
    // the outside thread: teeth added to the core from one pitch above the bottom to one pitch below the top
    let turns = (s.length - 2.0 * r.po) / r.po;
    let c = d
        .apply(Command::AddCurve {
            def: CurveDef::Helix(HelixDef {
                origin: DVec3::new(0.0, 0.0, r.po),
                axis: DVec3::Z,
                x_dir: DVec3::X,
                radius: r.out_root,
                pitch: r.po,
                turns,
                right: true,
                start_deg: 0.0,
                cone_deg: 0.0,
            }),
        })
        .map_err(|e| e.to_string())?;
    let curve = c.created_curve.unwrap();
    let sk = polygon(
        &mut d,
        PlaneDef::xz(),
        Some(core),
        &profile(s.shape, r.po, r.out_root, r.po),
    );
    d.apply(Command::Sweep {
        profile: rolidium_doc::LoftRef::Region {
            sketch: sk,
            region: 0,
        },
        path: rolidium_doc::SweepPath::Curve(curve),
        mode: rolidium_doc::SweepMode::Add,
        rounded: false,
    })
    .map_err(|e| format!("outside thread: {e}"))?;
    // the inside thread: grooves cut into the bore through the whole length (the helix starts and ends a pitch outside the tube)
    let turns = (s.length + 2.0 * r.pi) / r.pi;
    let c = d
        .apply(Command::AddCurve {
            def: CurveDef::Helix(HelixDef {
                origin: DVec3::new(0.0, 0.0, -r.pi),
                axis: DVec3::Z,
                x_dir: DVec3::X,
                radius: r.in_crest,
                pitch: r.pi,
                turns,
                right: true,
                start_deg: 0.0,
                cone_deg: 0.0,
            }),
        })
        .map_err(|e| e.to_string())?;
    let curve = c.created_curve.unwrap();
    let sk = polygon(
        &mut d,
        PlaneDef::xz(),
        None,
        &profile(s.shape, r.pi, r.in_crest, -r.pi),
    );
    d.apply(Command::Sweep {
        profile: rolidium_doc::LoftRef::Region {
            sketch: sk,
            region: 0,
        },
        path: rolidium_doc::SweepPath::Curve(curve),
        mode: rolidium_doc::SweepMode::Cut,
        rounded: false,
    })
    .map_err(|e| format!("inside thread: {e}"))?;
    if d.bodies().len() != 1 {
        return Err(format!("{} bodies after the threads", d.bodies().len()));
    }
    Ok(d)
}

/// The tool of a cut: what is drawn, on which plane, how far it is pulled, and a test of a point for the independent count.
#[derive(Clone, Debug)]
enum Draw {
    Circle(DVec2, f64),
    Ring(f64, f64),
    Rect(DVec2, DVec2),
}

#[derive(Clone, Debug)]
struct Cut {
    kind: &'static str,
    name: String,
    plane: PlaneDef,
    draw: Draw,
    /// Along the normal of the plane (negative: into the body below a top face).
    distance: f64,
}

impl Cut {
    fn inside(&self, p: DVec3) -> bool {
        let q = self.plane.to_2d(p);
        let h = (p - self.plane.origin).dot(self.plane.normal);
        let (lo, hi) = if self.distance < 0.0 {
            (self.distance, 0.0)
        } else {
            (0.0, self.distance)
        };
        if h < lo || h > hi {
            return false;
        }
        match &self.draw {
            Draw::Circle(c, r) => (q - *c).length() <= *r,
            Draw::Ring(a, b) => (a..=b).contains(&&q.length()),
            Draw::Rect(a, b) => {
                q.x >= a.x.min(b.x) && q.x <= a.x.max(b.x) && q.y >= a.y.min(b.y) && q.y <= a.y.max(b.y)
            }
        }
    }

    fn volume(&self) -> f64 {
        let area = match &self.draw {
            Draw::Circle(_, r) => PI * r * r,
            Draw::Ring(a, b) => PI * (b * b - a * a),
            Draw::Rect(a, b) => ((a.x - b.x) * (a.y - b.y)).abs(),
        };
        area * self.distance.abs()
    }

    /// The box of the tool in space (for the points of the count).
    fn bounds(&self) -> (DVec3, DVec3) {
        let pts2: Vec<DVec2> = match &self.draw {
            Draw::Circle(c, r) => vec![*c - DVec2::splat(*r), *c + DVec2::splat(*r)],
            Draw::Ring(_, b) => vec![DVec2::splat(-b), DVec2::splat(*b)],
            Draw::Rect(a, b) => vec![*a, *b],
        };
        let mut lo = DVec3::splat(f64::MAX);
        let mut hi = DVec3::splat(f64::MIN);
        for x in [pts2[0].x, pts2[1].x] {
            for y in [pts2[0].y, pts2[1].y] {
                for h in [0.0, self.distance] {
                    let p = self.plane.to_3d(DVec2::new(x, y)) + self.plane.normal * h;
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        (lo, hi)
    }
}

fn top(z: f64) -> PlaneDef {
    PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z)
}

/// The cuts a person makes on a tube with an outside thread (root `r.out_root`, crest `r.out_crest`) and an inside one (crest `r.in_crest`, root `r.in_root`),
/// all but the cross hole from the plane of the top face.
fn cuts(r: &Radii) -> Vec<Cut> {
    let l = r.length;
    let t = top(l);
    let through = -(l + 1.0);
    let wall = r.out_root - r.in_root;
    let c = |kind: &'static str, name: &str, draw: Draw, distance: f64| Cut {
        kind,
        name: name.into(),
        plane: t,
        draw,
        distance,
    };
    let mut v = vec![
        c(
            "coaxial circle through the inside thread",
            "into the teeth, through",
            Draw::Circle(DVec2::ZERO, (r.in_crest + r.in_root) / 2.0),
            through,
        ),
        c(
            "coaxial circle through the inside thread",
            "into the teeth, a third of the length",
            Draw::Circle(DVec2::ZERO, (r.in_crest + r.in_root) / 2.0),
            -l / 3.0,
        ),
        c(
            "coaxial circle beyond the inside thread",
            "past the roots, through",
            Draw::Circle(DVec2::ZERO, r.in_root + 0.3 * r.pi),
            through,
        ),
        c(
            "inside thread taken away on a length",
            "past the roots, a third of the length",
            Draw::Circle(DVec2::ZERO, r.in_root + 0.3 * r.pi),
            -l / 3.0,
        ),
        c(
            "coaxial ring through the outside thread",
            "crests turned down, through",
            Draw::Ring((r.out_root + r.out_crest) / 2.0, r.out_crest + 1.0),
            through,
        ),
        c(
            "outside thread taken away on a length",
            "below the roots, a third of the length",
            Draw::Ring(r.out_root - 0.3 * r.po, r.out_crest + 1.0),
            -l / 3.0,
        ),
        c(
            "coaxial ring round the thread",
            "a groove in the wall between the threads",
            Draw::Ring(r.in_root + 0.3 * wall, r.out_root - 0.3 * wall),
            -l / 4.0,
        ),
        c(
            "circle round everything",
            "the top quarter cut off",
            Draw::Circle(DVec2::ZERO, r.out_crest + 2.0),
            -l / 4.0,
        ),
        c(
            "off-axis circle through the outside thread",
            "on the crest, half the length",
            Draw::Circle(DVec2::new(r.out_crest, 0.0), 0.6 * r.po),
            -l / 2.0,
        ),
        c(
            "off-axis circle through the inside thread",
            "on the root, half the length",
            Draw::Circle(DVec2::new(r.in_root, 0.0), 0.6 * r.pi),
            -l / 2.0,
        ),
        c(
            "off-axis circle through both threads",
            "across the wall, through",
            Draw::Circle(
                DVec2::new((r.in_crest + r.out_crest) / 2.0, 0.0),
                (r.out_crest - r.in_crest) / 2.0 + 0.3,
            ),
            through,
        ),
        c(
            "off-axis circle through both threads",
            "eccentric by 0.5, a third of the length",
            Draw::Circle(DVec2::new(0.5, 0.0), r.out_crest - 0.5),
            -l / 3.0,
        ),
        c(
            "rectangle across the thread",
            "a slot 2 mm wide, a quarter of the length",
            Draw::Rect(
                DVec2::new(-r.out_crest - 1.0, -1.0),
                DVec2::new(r.out_crest + 1.0, 1.0),
            ),
            -l / 4.0,
        ),
        c(
            "rectangle across the thread",
            "a slot 2 mm wide, through (two halves)",
            Draw::Rect(
                DVec2::new(-r.out_crest - 1.0, -1.0),
                DVec2::new(r.out_crest + 1.0, 1.0),
            ),
            through,
        ),
        c(
            "rectangle across the thread",
            "a flat on the outside thread, half the length",
            Draw::Rect(
                DVec2::new(r.out_root - 0.2, -r.out_crest - 1.0),
                DVec2::new(r.out_crest + 1.0, r.out_crest + 1.0),
            ),
            -l / 2.0,
        ),
        // the tool on a face of the thread: a circle snapped to the bore (the crests of the inside thread), to the roots of its grooves, a ring on the
        // core of the outside thread (its roots), on its crests, and a circle a tenth of a millimetre inside the crests
        c(
            "coaxial circle on a face of the thread",
            "the radius of the bore (the crests inside), through",
            Draw::Circle(DVec2::ZERO, r.in_crest),
            through,
        ),
        c(
            "coaxial circle on a face of the thread",
            "the radius of the roots inside, through",
            Draw::Circle(DVec2::ZERO, r.in_root),
            through,
        ),
        c(
            "coaxial circle on a face of the thread",
            "a ring from the roots outside, through",
            Draw::Ring(r.out_root, r.out_crest + 1.0),
            through,
        ),
        c(
            "coaxial circle on a face of the thread",
            "a ring from the crests outside, through",
            Draw::Ring(r.out_crest, r.out_crest + 1.0),
            through,
        ),
        c(
            "coaxial ring through the outside thread",
            "0.1 mm inside the crests, through",
            Draw::Ring(r.out_crest - 0.1, r.out_crest + 1.0),
            through,
        ),
        // the same circle as "on the root, half the length", turned by 90 degrees from the plane where the pieces of the helix meet
        c(
            "off-axis circle through the inside thread",
            "on the root at 90 degrees, half the length",
            Draw::Circle(DVec2::new(0.0, r.in_root), 0.6 * r.pi),
            -l / 2.0,
        ),
    ];
    // a cross hole through both walls at half the length: a circle on a plane square to Y outside the tube, pulled through
    let side = PlaneDef {
        origin: DVec3::new(0.0, -(r.out_crest + 2.0), 0.0),
        normal: DVec3::Y,
        x_dir: DVec3::X,
    };
    let centre = side.to_2d(DVec3::new(0.0, -(r.out_crest + 2.0), l / 2.0));
    v.push(Cut {
        kind: "cross hole",
        name: "square to the axis through both walls".into(),
        plane: side,
        draw: Draw::Circle(centre, (0.4 * wall).min(2.0)),
        distance: 2.0 * (r.out_crest + 2.0),
    });
    v
}

#[derive(Debug)]
enum Outcome {
    Done {
        bodies: usize,
        /// The volumes of the bodies but the largest (the pieces a cut made).
        pieces: Vec<f64>,
        removed: f64,
        reference: (f64, f64),
        left_in_tool: f64,
        notice: Option<String>,
    },
    Refused(String),
    Cancelled,
}

/// Points spread over a box: one random point in each cell of a grid of about `n` cells (stratified, so the count is close to the volume), in 8 interleaved sets.
fn points(lo: DVec3, hi: DVec3, n: usize, seed: u64) -> (Vec<DVec3>, f64) {
    let size = hi - lo;
    let cell = (size.x * size.y * size.z / n as f64).cbrt();
    let nx = (size.x / cell).ceil().max(1.0) as usize;
    let ny = (size.y / cell).ceil().max(1.0) as usize;
    let nz = (size.z / cell).ceil().max(1.0) as usize;
    let step = DVec3::new(size.x / nx as f64, size.y / ny as f64, size.z / nz as f64);
    let mut s = seed | 1;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut v = Vec::with_capacity(nx * ny * nz);
    for i in 0..nx {
        for j in 0..ny {
            for k in 0..nz {
                v.push(
                    lo + DVec3::new(
                        (i as f64 + rnd()) * step.x,
                        (j as f64 + rnd()) * step.y,
                        (k as f64 + rnd()) * step.z,
                    ),
                );
            }
        }
    }
    (v, step.x * step.y * step.z)
}

fn tree(s: &Solid) -> MeshTree {
    MeshTree::new(&s.mesh(0.002, 0.05).unwrap())
}

/// The volume of the body inside the tool counted by points (and its standard error from 8 interleaved sets).
fn count_in_tool(body: &MeshTree, cut: &Cut) -> (f64, f64) {
    let (lo, hi) = cut.bounds();
    let (pts, cell) = points(lo, hi, 400_000, 0x5eed);
    let mut sets = [0usize; 8];
    for (i, p) in pts.iter().enumerate() {
        if cut.inside(*p) && body.contains(*p) {
            sets[i % 8] += 1;
        }
    }
    let total: usize = sets.iter().sum();
    let mean = total as f64 * cell;
    let per: Vec<f64> = sets.iter().map(|c| *c as f64 * cell * 8.0).collect();
    let var = per.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 7.0;
    (mean, (var / 8.0).sqrt())
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The sketch of a cut on its plane: the circle, the ring (two circles) or the rectangle.
fn sketch_of(d: &mut Document, cut: &Cut) -> u64 {
    let first = match &cut.draw {
        Draw::Circle(c, r) => Entity::Circle {
            center: *c,
            radius: *r,
        },
        Draw::Ring(_, b) => Entity::Circle {
            center: DVec2::ZERO,
            radius: *b,
        },
        Draw::Rect(a, b) => Entity::Rect { a: *a, b: *b },
    };
    let c = d
        .apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: cut.plane,
                body: None,
            },
            entity: first,
        })
        .unwrap();
    let sk = c.created_sketch.unwrap();
    if let Draw::Ring(a, _) = cut.draw {
        d.apply(Command::AddEntity {
            target: SketchTarget::Existing(sk),
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: a,
            },
        })
        .unwrap();
    }
    sk
}

fn run_cut(d: &Document, body: &MeshTree, cut: &Cut) -> (Outcome, f64) {
    let mut d = d.clone();
    let before: f64 = d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum();
    let sk = sketch_of(&mut d, cut);
    let area = cut.volume() / cut.distance.abs();
    let region = region_by_area(&d, sk, area);
    // a watchdog cancels a cut that runs too long
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    rolidium_kernel::reset_cancel();
    std::thread::spawn(move || {
        std::thread::sleep(CUT_LIMIT);
        if GENERATION.load(Ordering::SeqCst) == generation {
            rolidium_kernel::request_cancel();
        }
    });
    let t = Instant::now();
    let r = d.apply(Command::PullRegion {
        sketch: sk,
        region,
        distance: cut.distance,
        mode: PullMode::Cut,
    });
    let secs = t.elapsed().as_secs_f64();
    GENERATION.fetch_add(1, Ordering::SeqCst);
    rolidium_kernel::reset_cancel();
    let out = match r {
        Err(e) => {
            let m = e.to_string();
            if m.to_lowercase().contains("cancel") {
                Outcome::Cancelled
            } else {
                Outcome::Refused(m)
            }
        }
        Ok(c) => {
            let after: f64 = d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum();
            let reference = count_in_tool(body, cut);
            // what is left inside the tool by the bodies after the cut (nothing should be)
            let trees: Vec<MeshTree> = d.bodies().iter().map(|b| tree(&b.solid)).collect();
            let (lo, hi) = cut.bounds();
            let (pts, cell) = points(lo, hi, 100_000, 0xbeef);
            let left = pts
                .iter()
                .filter(|p| cut.inside(**p) && trees.iter().any(|t| t.contains(**p)))
                .count() as f64
                * cell;
            let mut vols: Vec<f64> = d.bodies().iter().map(|b| b.solid.volume().unwrap()).collect();
            vols.sort_by(|a, b| b.total_cmp(a));
            Outcome::Done {
                bodies: d.bodies().len(),
                pieces: vols.into_iter().skip(1).collect(),
                removed: before - after,
                reference,
                left_in_tool: left,
                notice: c.notice,
            }
        }
    };
    (out, secs)
}

/// The verdict of one cut: "ok", "WRONG" (it removed another volume than the count says) or "refused"/"cancelled".
/// The kernel integrates the volume of a body with a thread to about 1e-5 of it, so what a cut removed (the difference of two such volumes) is known to that.
/// `parts`: how many bodies the cut must leave, when that is known. A body of no volume is always wrong.
fn verdict(o: &Outcome, tool: f64, body: f64, parts: Option<usize>) -> &'static str {
    match o {
        Outcome::Done {
            removed,
            reference: (m, err),
            left_in_tool,
            bodies,
            pieces,
            ..
        } => {
            let allowed = (4.0 * err).max(0.005 * tool).max(0.05).max(2e-5 * body);
            if (removed - m).abs() > allowed
                || *left_in_tool > allowed
                || parts.is_some_and(|p| p != *bodies)
                || pieces.iter().any(|v| *v < 1e-3)
            {
                "WRONG"
            } else {
                "ok"
            }
        }
        Outcome::Refused(_) => "refused",
        Outcome::Cancelled => "cancelled",
    }
}

/// Pipe threads of the Whitworth profile (G1 outside, G1/2 inside) and a metric tube four times as long as the first one: more turns in the way of a cut.
fn extra_specs() -> Vec<Spec> {
    vec![
        Spec {
            label: "G1 / G1/2 Whitworth",
            outer: (33.249, 2.309),
            inner: (20.955, 1.814),
            length: 40.0,
            shape: Shape::Whitworth,
        },
        Spec {
            label: "M16x2 / M8x1.25 long Metric",
            outer: (16.0, 2.0),
            inner: (8.0, 1.25),
            length: 80.0,
            shape: Shape::Metric,
        },
        Spec {
            label: "M16x2 / M8x1.25 long Triangle",
            outer: (16.0, 2.0),
            inner: (8.0, 1.25),
            length: 80.0,
            shape: Shape::Triangle,
        },
    ]
}

/// A size of the tubes: its name, the outside thread, the inside thread (diameter and pitch) and the length.
type Size = (&'static str, (f64, f64), (f64, f64), f64);

fn specs(quick: bool, flush_only: bool) -> Vec<Spec> {
    let sizes: &[Size] = if quick {
        &[("M16x2 / M8x1.25", (16.0, 2.0), (8.0, 1.25), 20.0)]
    } else {
        &[
            ("M16x2 / M8x1.25", (16.0, 2.0), (8.0, 1.25), 20.0),
            ("M24x1.5 / M16x2", (24.0, 1.5), (16.0, 2.0), 20.0),
            ("M12x1.75 / M5x0.8", (12.0, 1.75), (5.0, 0.8), 15.0),
        ]
    };
    let mut v = Vec::new();
    for (name, outer, inner, length) in sizes {
        let shapes: &[Shape] = if flush_only {
            &[Shape::MetricFlush, Shape::TriangleFlush]
        } else {
            &[
                Shape::Metric,
                Shape::Triangle,
                Shape::MetricFlush,
                Shape::TriangleFlush,
                Shape::Plain,
            ]
        };
        for &shape in shapes {
            let label: &'static str = Box::leak(format!("{name} {shape:?}").into_boxed_str());
            v.push(Spec {
                label,
                outer: *outer,
                inner: *inner,
                length: *length,
                shape,
            });
        }
    }
    v
}

fn short(m: &str) -> String {
    let m = m.replace('\n', " ");
    if m.chars().count() > 160 {
        format!("{}...", m.chars().take(160).collect::<String>())
    } else {
        m
    }
}

/// The pieces a cut must leave: two for the slot through the whole tube, else one.
fn parts(cut: &Cut) -> Option<usize> {
    if cut.name.contains("two halves") {
        Some(2)
    } else if cut.name.contains("eccentric") || cut.name.contains("(any parts)") {
        // the circle takes the core of the top third and leaves pieces of the teeth outside it, as many as the turns it crosses
        None
    } else {
        Some(1)
    }
}

/// The same cut with every radius of the tool larger or smaller by `dr`.
fn moved(cut: &Cut, dr: f64) -> Option<Cut> {
    let draw = match cut.draw {
        Draw::Circle(c, r) => Draw::Circle(c, r + dr),
        Draw::Ring(a, b) => Draw::Ring(a + dr, b + dr),
        Draw::Rect(..) => return None,
    };
    Some(Cut {
        draw,
        name: format!("{} (radii {dr:+})", cut.name),
        ..cut.clone()
    })
}

fn detail(o: &Outcome) -> String {
    match o {
        Outcome::Done {
            bodies,
            pieces,
            removed,
            reference: (m, err),
            left_in_tool,
            ..
        } => format!(
            "removed {removed:.3} counted {m:.3} +- {err:.3} left in tool {left_in_tool:.3}, {bodies} bodies{}",
            if pieces.is_empty() {
                String::new()
            } else {
                format!(
                    " (the others {})",
                    pieces.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>().join(" ")
                )
            }
        ),
        Outcome::Refused(m) => short(m),
        Outcome::Cancelled => format!("over {} s", CUT_LIMIT.as_secs()),
    }
}

/// A cut that failed or gave a wrong body is tried again: with the radii of the tool 0.01 mm larger and smaller (does a tool that lies exactly on a face of the
/// thread make it fail?) and, when the body carries large tolerances, on the body with its tolerances limited.
fn alternatives(label: &str, d: &Document, body: &MeshTree, cut: &Cut) {
    let vol: f64 = d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum();
    for dr in [0.01, -0.01, 0.001, -0.001] {
        if let Some(m) = moved(cut, dr) {
            let (o, secs) = run_cut(d, body, &m);
            println!(
                "ALT | {label} | {} | {} | {} | {secs:.1} s | {}",
                cut.kind,
                m.name,
                verdict(&o, m.volume(), vol, parts(&m)),
                detail(&o)
            );
        }
    }
    let s = &d.bodies()[0].solid;
    if s.max_tolerance() > 1e-3 {
        for limit in [1e-3, 1e-4] {
            let Some(t) = s.with_limited_tolerance(limit) else {
                println!(
                    "ALT | {label} | {} | {} (tolerances limited to {limit}) | the body is not valid so",
                    cut.kind, cut.name
                );
                continue;
            };
            let mut e = Document::new();
            e.apply(Command::AddSolids { solids: vec![t] }).unwrap();
            let (o, secs) = run_cut(&e, body, cut);
            println!(
                "ALT | {label} | {} | {} (tolerances limited to {limit}) | {} | {secs:.1} s | {}",
                cut.kind,
                cut.name,
                verdict(&o, cut.volume(), vol, parts(cut)),
                detail(&o)
            );
        }
    }
}

fn report(label: &str, d: &Document, cuts: &[Cut]) -> Vec<(String, &'static str, &'static str)> {
    let body = tree(&d.bodies()[0].solid);
    let vol: f64 = d.bodies().iter().map(|b| b.solid.volume().unwrap()).sum();
    let mut rows = Vec::new();
    for cut in cuts {
        let (o, secs) = run_cut(d, &body, cut);
        let mut v = verdict(&o, cut.volume(), vol, parts(cut));
        // R3-4: made with the tool moved off a face of the thread
        if v == "ok"
            && matches!(&o, Outcome::Done { notice: Some(n), .. } if n.contains("The tool lay on the radius"))
        {
            v = "ok, tool moved";
        }
        let detail = match &o {
            Outcome::Done {
                bodies,
                pieces,
                removed,
                reference: (m, err),
                left_in_tool,
                notice,
            } => format!(
                "removed {removed:.3} counted {m:.3} +- {err:.3} left in tool {left_in_tool:.3}, {bodies} bodies{}{}",
                if pieces.is_empty() {
                    String::new()
                } else {
                    format!(
                        " (the others {})",
                        pieces.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>().join(" ")
                    )
                },
                notice
                    .as_ref()
                    .map(|n| format!(", notice: {}", short(n)))
                    .unwrap_or_default()
            ),
            Outcome::Refused(m) => short(m),
            Outcome::Cancelled => format!("over {} s", CUT_LIMIT.as_secs()),
        };
        println!(
            "CUT | {label} | {} | {} | {v} | {secs:.1} s | {detail}",
            cut.kind, cut.name
        );
        // the body the cuts start from must not change (a cut works on a copy of the document): its tolerances and its edges after each cut
        if std::env::var("ROLIDIUM_THREAD_WATCH").is_ok() {
            let s = &d.bodies()[0].solid;
            let t = s.edge_tolerances().unwrap();
            println!(
                "WATCH | largest tolerance {:.3e}, sum of the edge tolerances {:.6e}, valid {}",
                s.max_tolerance(),
                t.iter().sum::<f64>(),
                s.is_valid()
            );
        }
        rows.push((label.to_string(), cut.kind, v));
        let nothing = matches!(&o, Outcome::Refused(m) if m.contains("nothing to remove"));
        if !v.starts_with("ok")
            && !nothing
            && !label.ends_with("Plain")
            && std::env::var("ROLIDIUM_THREAD_REPEAT").is_err()
        {
            alternatives(label, d, &body, cut);
        }
    }
    rows
}

#[test]
#[ignore]
fn cuts_through_threads() {
    let quick = std::env::var("ROLIDIUM_THREAD_CUTS").is_ok_and(|v| v == "quick");
    let flush_only = std::env::var("ROLIDIUM_THREAD_CUTS").is_ok_and(|v| v == "flush");
    let only = std::env::var("ROLIDIUM_THREAD_CUTS_ONLY").ok();
    let mut all = Vec::new();
    let extra = std::env::var("ROLIDIUM_THREAD_CUTS").is_ok_and(|v| v == "extra");
    let list = if extra {
        extra_specs()
    } else {
        let mut v = specs(quick, flush_only);
        if !quick && !flush_only {
            v.extend(extra_specs());
        }
        v
    };
    for s in list {
        if only.as_deref().is_some_and(|o| !s.label.contains(o)) {
            continue;
        }
        let t = Instant::now();
        let d = match build(&s) {
            Ok(d) => d,
            Err(e) => {
                println!("BUILD | {} | failed: {e}", s.label);
                // R3-4: the advice says 0.001 mm past the face is enough: tried
                if s.shape.flush() {
                    let t = Instant::now();
                    match build_reaching(&s, Some(0.001)) {
                        Ok(d) => println!(
                            "BUILD | {} moved 0.001 | {:.1} s | {} faces, volume {:.3}, valid {}",
                            s.label,
                            t.elapsed().as_secs_f64(),
                            d.bodies()[0].solid.face_count(),
                            d.bodies()[0].solid.volume().unwrap(),
                            d.bodies()[0].solid.is_valid()
                        ),
                        Err(e) => println!("BUILD | {} moved 0.001 | failed: {e}", s.label),
                    }
                }
                continue;
            }
        };
        let b = &d.bodies()[0].solid;
        println!(
            "BUILD | {} | {:.1} s | {} faces, volume {:.3}, valid {}, largest tolerance {:.2e}",
            s.label,
            t.elapsed().as_secs_f64(),
            b.face_count(),
            b.volume().unwrap(),
            b.is_valid(),
            b.max_tolerance()
        );
        all.extend(report(s.label, &d, &cuts(&radii(&s))));
    }
    // the sum by the kind of cut, the threads and the control apart
    let mut kinds: Vec<&str> = all.iter().map(|r| r.1).collect();
    kinds.dedup();
    let mut seen = std::collections::BTreeSet::new();
    for k in kinds {
        if !seen.insert(k) {
            continue;
        }
        for plain in [false, true] {
            let rows: Vec<_> = all
                .iter()
                .filter(|r| r.1 == k && r.0.ends_with("Plain") == plain)
                .collect();
            let n = |v: &str| rows.iter().filter(|r| r.2 == v).count();
            println!(
                "SUM | {k} | {} | {} cases: ok {}, ok with the tool moved {}, refused {}, WRONG {}, cancelled {}",
                if plain { "control" } else { "thread" },
                rows.len(),
                n("ok"),
                n("ok, tool moved"),
                n("refused"),
                n("WRONG"),
                n("cancelled")
            );
        }
    }
}

/// The radial extent and the heights of the freeform faces of a body round the Z axis through the middle of its box (where a thread made in the program lies).
fn thread_extent(s: &Solid, c: DVec3) -> Option<(DVec3, f64, f64, f64, f64)> {
    // every freeform face: its radial range and heights; the faces of the thread are the many with the same radial range
    let mut faces: Vec<(f64, f64, f64, f64)> = Vec::new();
    for f in s.faces() {
        if s.face_info(f).ok()?.kind != FaceKind::Other {
            continue;
        }
        let (mut r0, mut r1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for l in s.face_outline(f, 0.02).ok()? {
            for p in l {
                let p = p.as_dvec3();
                let r = DVec2::new(p.x - c.x, p.y - c.y).length();
                r0 = r0.min(r);
                r1 = r1.max(r);
                z0 = z0.min(p.z);
                z1 = z1.max(p.z);
            }
        }
        faces.push((r0, r1, z0, z1));
    }
    let like = |a: &(f64, f64, f64, f64), b: &(f64, f64, f64, f64)| {
        (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
    };
    let most = faces
        .iter()
        .max_by_key(|a| faces.iter().filter(|b| like(a, b)).count())?;
    let thread: Vec<_> = faces.iter().filter(|b| like(most, b)).collect();
    let rmin = thread.iter().map(|t| t.0).fold(f64::MAX, f64::min);
    let rmax = thread.iter().map(|t| t.1).fold(f64::MIN, f64::max);
    let zmin = thread.iter().map(|t| t.2).fold(f64::MAX, f64::min);
    let zmax = thread.iter().map(|t| t.3).fold(f64::MIN, f64::max);
    (rmin < rmax).then_some((c, rmin, rmax, zmin, zmax))
}

/// The same kinds of cut on the threaded body of a file (a copy named by `ROLIDIUM_TEST_THREAD_FILE`), at the radii of its own thread and walls. Prints only
/// the kinds of the cuts and the results, not the sizes of the body.
#[test]
#[ignore]
fn cuts_of_a_file() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_THREAD_FILE") else {
        eprintln!("ROLIDIUM_TEST_THREAD_FILE is not set: skipped");
        return;
    };
    let doc = Document::from_loaded(rolidium_doc::file::load_file(std::path::Path::new(&p)).unwrap());
    let Some(pos) = doc.bodies().iter().position(|b| b.solid.has_helix_faces()) else {
        eprintln!("no body with a thread");
        return;
    };
    let mut d = doc.clone();
    // only the threaded body stays (a cut goes through every visible body)
    let keep = d.bodies()[pos].id;
    let others: Vec<u64> = d.bodies().iter().map(|b| b.id).filter(|i| *i != keep).collect();
    for body in others {
        d.apply(Command::DeleteBody { body }).unwrap();
    }
    let s = d.bodies()[0].solid.clone();
    let (lo, hi) = s.bounding_box().unwrap();
    let (_, rmin, _, _, _) = thread_extent(&s, (lo + hi) * 0.5).unwrap();
    // the axis of the thread: the round face on the crests (or the roots) of the thread whose axis lies near the middle of the box
    let c0 = (lo + hi) * 0.5;
    let c = s
        .faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder && i.normal.cross(DVec3::Z).length() < 1e-6)
        .filter(|i| (i.radius - rmin).abs() < 0.05)
        .map(|i| DVec3::new(i.origin.x, i.origin.y, c0.z))
        .min_by(|a, b| (*a - c0).length().total_cmp(&(*b - c0).length()))
        .unwrap_or(c0);
    let (c, rmin, rmax, zmin, zmax) = thread_extent(&s, c).unwrap();
    // where the body carries large tolerances: the edges over 1e-4 mm and the kinds of their faces
    let tol = s.edge_tolerances().unwrap();
    let mut kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for f in s.faces() {
        let k = format!("{:?}", s.face_info(f).unwrap().kind);
        for e in s.face_edges(f).unwrap() {
            let t = tol[e.0 as usize];
            if t > 1e-4 {
                *kinds
                    .entry(format!(
                        "{k} {}",
                        if t > 1e-2 {
                            "> 0.01"
                        } else if t > 1e-3 {
                            "> 0.001"
                        } else {
                            "> 0.0001"
                        }
                    ))
                    .or_default() += 1;
            }
        }
    }
    println!("FILE | edges over 1e-4 mm by the kind of their faces: {kinds:?}");
    // the radii of the round faces on the axis: the bore is the smallest, the outside the largest
    let mut radii_on_axis: Vec<(f64, f64)> = s
        .faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder && i.normal.cross(DVec3::Z).length() < 1e-6)
        .filter(|i| DVec2::new(i.origin.x - c.x, i.origin.y - c.y).length() < 0.05)
        .map(|i| (i.radius, i.area))
        .collect();
    radii_on_axis.sort_by(|a, b| a.0.total_cmp(&b.0));
    let bore = radii_on_axis.first().map(|r| r.0).unwrap_or(rmin);
    // the outside wall: the radius on the axis with the most area (lugs that reach farther are not the wall)
    let mut by_radius: Vec<(f64, f64)> = Vec::new();
    for (r, a) in &radii_on_axis {
        match by_radius.iter_mut().find(|x| (x.0 - r).abs() < 1e-3) {
            Some(x) => x.1 += a,
            None => by_radius.push((*r, *a)),
        }
    }
    let outside = by_radius
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|r| r.0)
        .unwrap_or(rmax);
    // an inside thread has its crests on a round face of the bore
    let inside_thread = radii_on_axis.iter().any(|r| (r.0 - rmin).abs() < 0.05);
    println!(
        "FILE | {} faces, thread {} (from {:.0} % to {:.0} % of the outside radius, bore at {:.0} %, from {:.0} % to {:.0} % of the height), valid {}, largest tolerance {:.2e}",
        s.face_count(),
        if inside_thread { "inside" } else { "outside" },
        100.0 * rmin / outside,
        100.0 * rmax / outside,
        100.0 * bore / outside,
        100.0 * (zmin - lo.z) / (hi.z - lo.z),
        100.0 * (zmax - lo.z) / (hi.z - lo.z),
        s.is_valid(),
        s.max_tolerance()
    );
    // the thread as the inside or the outside thread of the generic tubes, the other one a plain wall
    let r = if inside_thread {
        Radii {
            out_root: outside,
            out_crest: outside,
            in_crest: rmin,
            in_root: rmax,
            po: 1.0,
            pi: (rmax - rmin) / 0.6,
            length: hi.z - lo.z,
        }
    } else {
        Radii {
            out_root: rmin,
            out_crest: rmax,
            in_crest: bore,
            in_root: bore,
            po: (rmax - rmin) / 0.6,
            pi: 1.0,
            length: hi.z - lo.z,
        }
    };
    // the cuts start on the plane of the top of the body, centred on the axis of the thread
    let mut list = cuts(&r);
    for cut in &mut list {
        if cut.kind == "cross hole" {
            cut.plane.origin += DVec3::new(c.x, c.y, lo.z);
        } else {
            cut.plane = PlaneDef {
                origin: DVec3::new(c.x, c.y, hi.z),
                normal: DVec3::Z,
                x_dir: DVec3::X,
            };
        }
    }
    if std::env::var("ROLIDIUM_THREAD_FILE_INFO").is_ok() {
        // the curves of the file and the edges of large tolerance with where they are, for the person who runs the study (printed only on the console)
        for c in doc.curves() {
            println!("CURVE {:?}", c.def);
        }
        for f in s.faces() {
            let k = s.face_info(f).unwrap().kind;
            for e in s.face_edges(f).unwrap() {
                let t = tol[e.0 as usize];
                if t > 1e-3 {
                    let i = s.edge_info(e).unwrap();
                    let r = |p: DVec3| DVec2::new(p.x - c.x, p.y - c.y).length();
                    println!(
                        "EDGE {} tol {t:.4} of face {} {k:?}: {:?} from r {:.3} z {:.3} to r {:.3} z {:.3}, length {:.3}",
                        e.0, f.0, i.kind, r(i.start), i.start.z, r(i.end), i.end.z, i.length
                    );
                }
            }
        }
        // the points of the outlines of the faces of the thread that lie inside the radius of its crests (printed only on the console)
        for f in s.faces() {
            if s.face_info(f).unwrap().kind != FaceKind::Other {
                continue;
            }
            for l in s.face_outline(f, 0.01).unwrap() {
                for p in l {
                    let p = p.as_dvec3();
                    let r = DVec2::new(p.x - c.x, p.y - c.y).length();
                    if r < rmin + 0.003 && r > rmin - 0.1 {
                        println!(
                            "LOW face {} r {r:.4} z {:.3} angle {:.1}",
                            f.0,
                            p.z,
                            (p.y - c.y).atan2(p.x - c.x).to_degrees()
                        );
                    }
                }
            }
        }
        // the faces of the body (printed only on the console)
        for f in s.faces() {
            let i = s.face_info(f).unwrap();
            let pts: Vec<DVec3> = s
                .face_outline(f, 0.05)
                .unwrap()
                .into_iter()
                .flatten()
                .map(|p| p.as_dvec3())
                .collect();
            let rr: Vec<f64> = pts
                .iter()
                .map(|p| DVec2::new(p.x - c.x, p.y - c.y).length())
                .collect();
            let (r0, r1) = rr
                .iter()
                .fold((f64::MAX, f64::MIN), |a, r| (a.0.min(*r), a.1.max(*r)));
            let (z0, z1) = pts
                .iter()
                .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.z), a.1.max(p.z)));
            println!(
                "FACE {} {:?} r {:.4} axis {:?} origin {:?} area {:.2} | outline r {r0:.3}..{r1:.3} z {z0:.3}..{z1:.3}",
                f.0, i.kind, i.radius, i.normal, i.origin, i.area
            );
        }
        return;
    }
    // `ROLIDIUM_THREAD_SLEEVE`: first turn the body down to a plain sleeve round the thread (a ring from the middle of the wall outwards, through), so that
    // only the thread and an exact new outside stay, and make the cuts on that
    let (d, mut list) = if std::env::var("ROLIDIUM_THREAD_SLEEVE").is_ok() {
        let mid = (rmax + outside) / 2.0;
        let far = (hi - lo).length() + 10.0;
        let mut d = d;
        let ring = Cut {
            kind: "sleeve",
            name: "the body turned down".into(),
            plane: PlaneDef {
                origin: DVec3::new(c.x, c.y, hi.z),
                normal: DVec3::Z,
                x_dir: DVec3::X,
            },
            draw: Draw::Ring(mid, far),
            distance: -(hi.z - lo.z + 1.0),
        };
        let sk = sketch_of(&mut d, &ring);
        let region = region_by_area(&d, sk, ring.volume() / ring.distance.abs());
        d.apply(Command::PullRegion {
            sketch: sk,
            region,
            distance: ring.distance,
            mode: PullMode::Cut,
        })
        .unwrap();
        let s = &d.bodies()[0].solid;
        println!(
            "SLEEVE | {} bodies, {} faces, valid {}, faces that nearly coincide {}, largest tolerance {:.2e}",
            d.bodies().len(),
            s.face_count(),
            s.is_valid(),
            s.near_faces(0.02).unwrap().len(),
            s.max_tolerance()
        );
        let r = Radii {
            out_root: mid,
            out_crest: mid,
            ..r
        };
        let mut list = cuts(&r);
        for cut in &mut list {
            if cut.kind == "cross hole" {
                cut.plane.origin += DVec3::new(c.x, c.y, lo.z);
            } else {
                cut.plane.origin = DVec3::new(c.x, c.y, hi.z);
            }
        }
        // the cuts of the outside are cuts of the new plain outside: left out
        list.retain(|c| !c.kind.contains("outside") && !c.name.contains("outside"));
        (d, list)
    } else {
        (d, list)
    };
    // `ROLIDIUM_THREAD_REPEAT=<name>`: the cuts whose name contains it, each made five times on the same body (is the kernel repeatable here?)
    if let Ok(name) = std::env::var("ROLIDIUM_THREAD_REPEAT") {
        let picked: Vec<Cut> = list.iter().filter(|c| c.name.contains(&name)).cloned().collect();
        list = picked
            .iter()
            .flat_map(|c| std::iter::repeat_n(c.clone(), 5))
            .collect();
    }
    // the parts are not known on the body of a file (lugs that reach out of a ring are cut off as bodies of their own)
    for cut in &mut list {
        if !cut.name.contains("two halves") {
            cut.name.push_str(" (any parts)");
        }
    }
    report("file", &d, &list);
}

/// The sliver of R3-3 on the copy of a file (`ROLIDIUM_TEST_THREAD_FILE`): a circle of the radius of the outside wall on the axis of the thread, cut through the
/// body without a repair of its faces. Prints whether the thin part is said and offered, what the check costs on the body, and what the offer makes.
#[test]
#[ignore]
fn sliver_of_a_file() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_THREAD_FILE") else {
        eprintln!("ROLIDIUM_TEST_THREAD_FILE is not set: skipped");
        return;
    };
    let mut d = Document::from_loaded(rolidium_doc::file::load_file(std::path::Path::new(&p)).unwrap());
    let Some(pos) = d.bodies().iter().position(|b| b.solid.has_helix_faces()) else {
        return;
    };
    let keep = d.bodies()[pos].id;
    let others: Vec<u64> = d.bodies().iter().map(|b| b.id).filter(|i| *i != keep).collect();
    for body in others {
        d.apply(Command::DeleteBody { body }).unwrap();
    }
    let s = d.bodies()[0].solid.clone();
    let t = Instant::now();
    let n = 10;
    for _ in 0..n {
        let _ = s.thin_parts(0.02).unwrap();
    }
    println!(
        "SLIVER | the check on the body of {} faces: {:.2} ms",
        s.face_count(),
        t.elapsed().as_secs_f64() * 1e3 / n as f64
    );
    let (lo, hi) = s.bounding_box().unwrap();
    let c0 = (lo + hi) * 0.5;
    let (_, rmin, _, _, _) = thread_extent(&s, c0).unwrap();
    let axis = s
        .faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder && (i.radius - rmin).abs() < 0.05)
        .map(|i| DVec2::new(i.origin.x, i.origin.y))
        .next()
        .unwrap();
    // the outside wall: the cylinder parallel to the axis with the most area
    let mut walls: Vec<(f64, f64)> = Vec::new();
    for i in s
        .faces()
        .filter_map(|f| s.face_info(f).ok())
        .filter(|i| i.kind == FaceKind::Cylinder)
    {
        if DVec2::new(i.origin.x, i.origin.y).distance(axis) > 0.05 {
            continue;
        }
        match walls.iter_mut().find(|w| (w.0 - i.radius).abs() < 1e-3) {
            Some(w) => w.1 += i.area,
            None => walls.push((i.radius, i.area)),
        }
    }
    let wall = walls.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
    let plane = PlaneDef {
        origin: DVec3::new(0.0, 0.0, hi.z),
        normal: DVec3::Z,
        x_dir: DVec3::X,
    };
    let sk = d
        .apply(Command::AddEntity {
            target: SketchTarget::New { plane, body: None },
            entity: Entity::Circle {
                center: axis,
                radius: wall,
            },
        })
        .unwrap()
        .created_sketch
        .unwrap();
    let t = Instant::now();
    let r = d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -(hi.z - lo.z + 1.0),
        mode: PullMode::Cut,
    });
    let secs = t.elapsed().as_secs_f64();
    match r {
        Err(e) => println!(
            "SLIVER | the cut failed in {secs:.1} s: {}",
            short(&e.to_string())
        ),
        Ok(c) => {
            let thin: Vec<String> = d
                .bodies()
                .iter()
                .flat_map(|b| b.solid.thin_parts(0.02).unwrap())
                .map(|t| format!("{:.4}", t.thickness))
                .collect();
            println!(
                "SLIVER | the cut in {secs:.1} s: {} bodies, thin parts {thin:?}, offered {}, notice: {}",
                d.bodies().len(),
                c.thin_fix.is_some(),
                c.notice.clone().unwrap_or_default()
            );
            if let Some(fix) = c.thin_fix {
                let depth = d.undo_depth();
                let t = Instant::now();
                match d.apply(fix) {
                    Ok(c) => println!(
                        "SLIVER | the offer in {:.1} s: {} bodies (undo depth {} -> {}), thin parts {}, notice: {}",
                        t.elapsed().as_secs_f64(),
                        d.bodies().len(),
                        depth,
                        d.undo_depth(),
                        d.bodies().iter().map(|b| b.solid.thin_parts(0.02).unwrap().len()).sum::<usize>(),
                        c.notice.unwrap_or_default()
                    ),
                    Err(e) => println!("SLIVER | the offer failed: {e}"),
                }
            }
        }
    }
}

/// A cut leaves the body it was given as it was, also when it fails (R3-3). The boolean operations of the kernel made the tolerances of the edges and vertices
/// of their arguments larger in the shapes themselves, which the body of the document shares: a cut at the radius of the roots of an inside thread (it fails)
/// left the tube with tolerances three times as large, and on a model a vertex 18 mm "wide" and an invalid body, so that every later cut failed. Not ignored.
#[test]
fn a_cut_leaves_the_body_it_was_given_as_it_was() {
    let spec = Spec {
        label: "M24x1.5 / M16x2 Metric",
        outer: (24.0, 1.5),
        inner: (16.0, 2.0),
        length: 20.0,
        shape: Shape::Metric,
    };
    let d = build(&spec).unwrap();
    let r = radii(&spec);
    let s0 = d.bodies()[0].solid.clone();
    let before = (s0.edge_tolerances().unwrap(), s0.max_tolerance(), s0.is_valid());
    assert!(before.2);
    for draw in [
        Draw::Circle(DVec2::ZERO, r.in_root),
        Draw::Ring(r.out_root, r.out_crest + 1.0),
        Draw::Ring(r.out_crest, r.out_crest + 1.0),
    ] {
        let cut = Cut {
            kind: "on a face",
            name: "through".into(),
            plane: top(r.length),
            draw,
            distance: -(r.length + 1.0),
        };
        let mut e = d.clone();
        let sk = sketch_of(&mut e, &cut);
        let region = region_by_area(&e, sk, cut.volume() / cut.distance.abs());
        let _ = e.apply(Command::PullRegion {
            sketch: sk,
            region,
            distance: cut.distance,
            mode: PullMode::Cut,
        });
        let s = &d.bodies()[0].solid;
        let after = (s.edge_tolerances().unwrap(), s.max_tolerance(), s.is_valid());
        assert_eq!(before, after, "the body of the document changed under a cut");
    }
}

/// The cuts of the own sketches of a file (`ROLIDIUM_TEST_THREAD_FILE`), each on a fresh copy of the document: every circle of a sketch alone and every two
/// circles about one centre (on the origin of the plane) as a ring, drawn again on the plane of the sketch and cut through the body and to the depths of `ROLIDIUM_THREAD_SKETCH_DEPTHS` (millimetres, parted by commas), into the body (the side of the plane where it lies).
/// Prints what each removed, whether the body stays valid, and the refusals (nothing of the file is written anywhere).
#[test]
#[ignore]
fn sketch_cuts_of_a_file() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_THREAD_FILE") else {
        eprintln!("ROLIDIUM_TEST_THREAD_FILE is not set: skipped");
        return;
    };
    let doc = Document::from_loaded(rolidium_doc::file::load_file(std::path::Path::new(&p)).unwrap());
    let Some(pos) = doc.bodies().iter().position(|b| b.solid.has_helix_faces()) else {
        return;
    };
    let mut d = doc.clone();
    let keep = d.bodies()[pos].id;
    let others: Vec<u64> = d.bodies().iter().map(|b| b.id).filter(|i| *i != keep).collect();
    for body in others {
        d.apply(Command::DeleteBody { body }).unwrap();
    }
    let (lo, hi) = d.bodies()[0].solid.bounding_box().unwrap();
    let mut depths: Vec<Option<f64>> = vec![None];
    if let Ok(v) = std::env::var("ROLIDIUM_THREAD_SKETCH_DEPTHS") {
        depths.extend(
            v.split(',')
                .filter_map(|x| x.trim().parse::<f64>().ok())
                .map(Some),
        );
    }
    let mut list = Vec::new();
    for sk in d.sketches().to_vec() {
        if !sk
            .sketch
            .entities()
            .iter()
            .any(|(_, e)| matches!(e, Entity::Circle { .. }))
        {
            continue;
        }
        if std::env::var("ROLIDIUM_THREAD_FILE_INFO").is_ok() {
            // printed only on the console
            println!(
                "SKETCH INFO {} plane {:?} target {:?} entities {:?} regions {}",
                sk.id,
                sk.plane,
                sk.target,
                sk.sketch.entities(),
                sk.sketch.regions().len()
            );
        }
        // into the body: the side of the plane where the middle of the body lies
        let side = (((lo + hi) * 0.5) - sk.plane.origin)
            .dot(sk.plane.normal)
            .signum();
        let through = (hi - lo).length() + 1.0;
        // each circle of the sketch alone, and each two circles about one centre as a ring, in a new sketch on its plane
        let circles: Vec<(DVec2, f64)> = sk
            .sketch
            .entities()
            .iter()
            .filter_map(|(_, e)| match e {
                Entity::Circle { center, radius } => Some((*center, *radius)),
                _ => None,
            })
            .collect();
        let mut shapes: Vec<(String, Draw)> = circles
            .iter()
            .enumerate()
            .map(|(i, (c, r))| (format!("circle {i}"), Draw::Circle(*c, *r)))
            .collect();
        for (i, (ci, ri)) in circles.iter().enumerate() {
            for (j, (cj, rj)) in circles.iter().enumerate() {
                if ri < rj && ci.distance(*cj) < 1e-6 && ci.length() < 1e-6 {
                    shapes.push((format!("ring of circles {i} and {j}"), Draw::Ring(*ri, *rj)));
                }
            }
        }
        // rings given by radii (`ROLIDIUM_THREAD_SKETCH_RINGS=a:b,...`) about the origin of the plane
        if let Ok(v) = std::env::var("ROLIDIUM_THREAD_SKETCH_RINGS") {
            for pair in v.split(',') {
                if let Some((a, b)) = pair.split_once(':') {
                    if let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                        shapes.push((format!("ring {a}:{b}"), Draw::Ring(a, b)));
                    }
                }
            }
        }
        for (name, draw) in shapes {
            for depth in &depths {
                list.push(Cut {
                    kind: "sketch of the file",
                    name: format!(
                        "sketch {} {name}, {} (any parts)",
                        sk.id,
                        match depth {
                            None => "through".to_string(),
                            Some(v) => format!("to the depth {v}"),
                        }
                    ),
                    plane: sk.plane,
                    draw: draw.clone(),
                    distance: side * depth.unwrap_or(through),
                });
            }
        }
    }
    report("file", &d, &list);
}

// ---------------------------------------------------------------- R3-4: the cases of the study that failed or were wrong, as tests

fn spec(outer: (f64, f64), inner: (f64, f64), length: f64, shape: Shape) -> Spec {
    Spec {
        label: "test",
        outer,
        inner,
        length,
        shape,
    }
}

/// The cut of the study whose name is `name`, on the tube of `s`.
fn study_cut(s: &Spec, name: &str) -> Cut {
    cuts(&radii(s)).into_iter().find(|c| c.name == name).unwrap()
}

/// Makes the cut of the study `name` on a tube of `s` and checks that it passed with the volume of the count, made with the tool moved off the thread by 0.001 mm.
fn passes_moved_off_the_thread(s: &Spec, name: &str) {
    let d = build(s).unwrap();
    let body = tree(&d.bodies()[0].solid);
    let vol = d.bodies()[0].solid.volume().unwrap();
    let cut = study_cut(s, name);
    let (o, _) = run_cut(&d, &body, &cut);
    assert_eq!(
        verdict(&o, cut.volume(), vol, parts(&cut)),
        "ok",
        "{name}: {}",
        detail(&o)
    );
    let Outcome::Done { notice, .. } = &o else {
        unreachable!()
    };
    let n = notice.as_deref().unwrap_or_default();
    assert!(
        n.contains("The tool lay on the radius of a crest or a root of the thread of 'Tube'")
            && n.contains("by 0.001 mm"),
        "{n}"
    );
}

#[test]
fn a_circle_on_the_roots_of_an_inside_thread_is_cut_off_the_face() {
    // failed as "not a closed solid (60 open edges)"
    passes_moved_off_the_thread(
        &spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Metric),
        "the radius of the roots inside, through",
    );
}

#[test]
fn a_circle_on_the_sharp_roots_of_an_inside_thread_is_cut_off_the_face() {
    // failed as "an invalid solid"
    passes_moved_off_the_thread(
        &spec((24.0, 1.5), (16.0, 2.0), 20.0, Shape::Triangle),
        "the radius of the roots inside, through",
    );
}

#[test]
fn an_off_axis_circle_touching_the_crests_of_an_inside_thread_is_cut_off_the_face() {
    // the circle round a point of the roots reaches exactly the bore (the crests): failed as "not a closed solid (162 open edges)"
    passes_moved_off_the_thread(
        &spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Triangle),
        "on the root at 90 degrees, half the length",
    );
}

#[test]
fn a_ring_on_the_flat_crests_of_an_outside_thread_removes_nothing() {
    // the kernel cut the tube into six bodies, five of no volume, and it was applied: now the pieces are dropped and nothing is changed
    let s = spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::Metric);
    let d = build(&s).unwrap();
    let body = tree(&d.bodies()[0].solid);
    let (o, _) = run_cut(
        &d,
        &body,
        &study_cut(&s, "a ring from the crests outside, through"),
    );
    match o {
        // R3-6: with the side of the prism of the hand of the crests the calculation may leave the tube in one piece with its faces split instead of pieces of
        // no volume; either way the cut is refused as touching only
        Outcome::Refused(m) => assert!(
            m == rolidium_doc::threadcut::NOTHING_TO_REMOVE_DROPPED
                || m == rolidium_doc::threadcut::NOTHING_TO_REMOVE_TOUCHES,
            "{m}"
        ),
        o => panic!("{}", detail(&o)),
    }
    // the same ring as a body cut from the tube by a merge: the same refusal, the tube as it was
    let r = radii(&s);
    let mut e = d.clone();
    let before = e.bodies()[0].solid.volume().unwrap();
    let ring = Solid::extrude_profile(
        &rolidium_kernel::Profile {
            loops: vec![
                vec![rolidium_kernel::ProfileSegment::Circle {
                    center: [0.0, 0.0],
                    radius: r.out_crest + 1.0,
                }],
                vec![rolidium_kernel::ProfileSegment::Circle {
                    center: [0.0, 0.0],
                    radius: r.out_crest,
                }],
            ],
        },
        DVec3::new(0.0, 0.0, -1.0),
        DVec3::Z,
        DVec3::X,
        s.length + 2.0,
    )
    .unwrap();
    e.apply(Command::AddSolids { solids: vec![ring] }).unwrap();
    let (tube, tool) = (e.bodies()[0].id, e.bodies()[1].id);
    match e.apply(Command::Combine {
        target: tube,
        tools: vec![tool],
        op: rolidium_doc::CombineOp::Cut,
        keep_tools: false,
        source_colors: false,
        tolerance: 0.0,
    }) {
        Err(err) => assert!(
            err.to_string().contains("There is nothing to remove here")
                || err.to_string().contains("do not overlap"),
            "{err}"
        ),
        Ok(_) => {
            // a merge that found a cut must have left one tube of the same volume
            assert_eq!(e.bodies().iter().filter(|b| b.id != tool).count(), 1);
            let after = e
                .bodies()
                .iter()
                .find(|b| b.id == tube)
                .unwrap()
                .solid
                .volume()
                .unwrap();
            assert!((after - before).abs() < 0.05, "{before} {after}");
        }
    }
    assert!(e.bodies().iter().all(|b| b.solid.volume().unwrap().abs() >= 1e-3));
}

#[test]
fn an_off_axis_circle_over_the_whole_tube_is_cut_and_not_refused_as_nothing() {
    // R3-6: with the sides of the prism right-handed the calculation gave the tube back whole and the cut was refused as "nothing to remove" although the circle
    // 0.5 mm off the axis covers the bore and the walls; the pull is made again with the seams turned and the sides of the other hand
    let s = spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Metric);
    let d = build(&s).unwrap();
    let body = tree(&d.bodies()[0].solid);
    let vol = d.bodies()[0].solid.volume().unwrap();
    let cut = study_cut(&s, "eccentric by 0.5, a third of the length");
    let (o, _) = run_cut(&d, &body, &cut);
    assert_eq!(
        verdict(&o, cut.volume(), vol, parts(&cut)),
        "ok",
        "{}",
        detail(&o)
    );
}

#[test]
fn the_off_axis_circle_is_cut_also_with_other_items_and_by_combine() {
    // R3-6: the same circle 0.5 mm off the axis by a pull of several items (refused as "nothing to remove" before the fix) and as a body of its own cut by Combine
    // (applied with nothing removed and the tool deleted before the fix): both remove what the pull of the region removes
    let s = spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Metric);
    let d = build(&s).unwrap();
    let vol = d.bodies()[0].solid.volume().unwrap();
    let cut = study_cut(&s, "eccentric by 0.5, a third of the length");
    let area = cut.volume() / cut.distance.abs();
    let reference = count_in_tool(&tree(&d.bodies()[0].solid), &cut);
    let mut e = d.clone();
    let sk = sketch_of(&mut e, &cut);
    let region = region_by_area(&e, sk, area);
    e.apply(Command::PullMany {
        items: vec![rolidium_doc::PullItem::Region { sketch: sk, region }],
        distance: cut.distance,
        mode: PullMode::Cut,
    })
    .unwrap();
    let removed = vol - e.bodies()[0].solid.volume().unwrap();
    assert!(
        (removed - reference.0).abs() < 3.0 * reference.1 + 0.5,
        "{removed} {reference:?}"
    );
    let mut e = d.clone();
    let sk = sketch_of(&mut e, &cut);
    let region = region_by_area(&e, sk, area);
    e.apply(Command::PullRegion {
        sketch: sk,
        region,
        distance: cut.distance,
        mode: PullMode::New,
    })
    .unwrap();
    let (tube, tool) = (e.bodies()[0].id, e.bodies()[1].id);
    e.apply(Command::Combine {
        target: tube,
        tools: vec![tool],
        op: rolidium_doc::CombineOp::Cut,
        keep_tools: false,
        source_colors: false,
        tolerance: 0.0,
    })
    .unwrap();
    assert_eq!(e.bodies().len(), 1);
    assert!(e.bodies()[0].solid.is_valid());
    let removed = vol - e.bodies()[0].solid.volume().unwrap();
    assert!(
        (removed - reference.0).abs() < 3.0 * reference.1 + 0.5,
        "{removed} {reference:?}"
    );
}

#[test]
fn rings_on_the_sharp_crests_of_a_triangle_thread_remove_nothing() {
    // R3-6: before, the cut was applied with 0.006 mm3 taken (the count of points: 0.000), now it is refused as touching only
    let s = spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::Triangle);
    let d = build(&s).unwrap();
    let body = tree(&d.bodies()[0].solid);
    let (o, _) = run_cut(
        &d,
        &body,
        &study_cut(&s, "a ring from the crests outside, through"),
    );
    match o {
        Outcome::Refused(m) => assert!(m.starts_with("There is nothing to remove here"), "{m}"),
        o => panic!("{}", detail(&o)),
    }
}

#[test]
fn a_flush_profile_of_a_thread_gets_advice_and_builds_moved_by_a_thousandth() {
    // an inside thread whose base lies on the bore removed nothing; an outside one on the core turned inside out
    for (s, side) in [
        (
            spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::MetricFlush),
            "inside thread",
        ),
        (
            spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::MetricFlush),
            "outside thread",
        ),
    ] {
        let e = build(&s).err().unwrap();
        assert!(
            e.contains("The profile lies with its base exactly on the round face of 'Tube'")
                && e.contains("towards the axis")
                && e.contains("0.001 mm is enough"),
            "{side}: {e}"
        );
        let d = build_reaching(&s, Some(0.001)).unwrap_or_else(|e| panic!("{side} moved: {e}"));
        assert!(d.bodies()[0].solid.is_valid());
    }
}

#[test]
fn a_tube_without_a_thread_has_no_thread_radii() {
    let s = spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::Plain);
    let d = build(&s).unwrap();
    assert!(d.bodies()[0].solid.thread_radii().is_empty());
    // the threaded tube: the crests and the roots of both threads, round the Z axis
    let t = build(&spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::Metric)).unwrap();
    let r = radii(&spec((16.0, 2.0), (8.0, 1.25), 20.0, Shape::Metric));
    let found = t.bodies()[0].solid.thread_radii();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].axis, DVec3::Z);
    assert!(found[0].origin.truncate().length() < 1e-6);
    for want in [r.out_root, r.out_crest, r.in_crest, r.in_root] {
        assert!(
            found[0].radii.iter().any(|x| (x - want).abs() < 1e-4),
            "{want} in {:?}",
            found[0].radii
        );
    }
}

#[test]
fn a_tool_on_a_thread_is_found_and_one_beside_it_is_not() {
    let s = spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Triangle);
    let r = radii(&s);
    let d = build(&s).unwrap();
    let plain = build(&spec((12.0, 1.75), (5.0, 0.8), 15.0, Shape::Plain)).unwrap();
    let on = |d: &Document, draw: Draw| {
        let mut d = d.clone();
        let cut = Cut {
            kind: "",
            name: String::new(),
            plane: top(r.length),
            draw,
            distance: -1.0,
        };
        let sk = sketch_of(&mut d, &cut);
        let sd = d.sketches().iter().find(|x| x.id == sk).unwrap().clone();
        let reg = sd.sketch.regions()[region_by_area(&d, sk, cut.volume())].clone();
        let ids: Vec<u64> = d.bodies().iter().map(|b| b.id).collect();
        rolidium_doc::threadcut::region_on_thread(d.state(), &sd.plane, &reg, &ids)
    };
    // on the roots and on the bore, coaxial; an off-axis circle that touches the bore from inside
    assert!(on(&d, Draw::Circle(DVec2::ZERO, r.in_root)).is_some());
    assert!(on(&d, Draw::Circle(DVec2::ZERO, r.in_crest)).is_some());
    assert!(on(&d, Draw::Ring(r.out_crest, r.out_crest + 1.0)).is_some());
    assert!(on(&d, Draw::Circle(DVec2::new(0.0, r.in_root), 0.6 * r.pi)).is_some());
    // between the radii, 0.001 mm off, a square across the thread, and anything on a tube without a thread
    assert!(on(&d, Draw::Circle(DVec2::ZERO, (r.in_root + r.in_crest) / 2.0)).is_none());
    assert!(on(&d, Draw::Circle(DVec2::ZERO, r.in_root + 0.001)).is_none());
    assert!(on(&d, Draw::Rect(DVec2::new(-1.0, -1.0), DVec2::new(1.0, 1.0))).is_none());
    assert!(on(&plain, Draw::Circle(DVec2::ZERO, r.in_crest)).is_none());
}

/// A cut that removes very little from a large body is a cut, not a touch (R3-6: the check of a cut that only touches decides by the volume the tool shares
/// with the body, not by the size of the body): a hole D 0.5 x 1 mm in a box 100 x 60 x 40 removes 0.196 mm3, within the noise of a body that size.
#[test]
fn a_tiny_hole_in_a_large_box_is_cut() {
    let mut d = Document::new();
    d.apply(Command::AddSolids {
        solids: vec![Solid::cuboid(DVec3::ZERO, DVec3::new(100.0, 60.0, 40.0)).unwrap()],
    })
    .unwrap();
    let id = d.bodies()[0].id;
    let plane = PlaneDef {
        origin: DVec3::new(0.0, 0.0, 40.0),
        normal: DVec3::Z,
        x_dir: DVec3::X,
    };
    let made = d
        .apply(Command::AddEntity {
            target: rolidium_doc::SketchTarget::New {
                plane,
                body: Some(id),
            },
            entity: rolidium_doc::rolidium_sketch::Entity::Circle {
                center: DVec2::new(50.0, 30.0),
                radius: 0.25,
            },
        })
        .unwrap();
    let sk = made.created_sketch.unwrap();
    d.apply(Command::PullRegion {
        sketch: sk,
        region: 0,
        distance: -1.0,
        mode: PullMode::Cut,
    })
    .unwrap();
    let v = d.bodies()[0].solid.volume().unwrap();
    let want = 240_000.0 - PI * 0.0625;
    assert!((v - want).abs() < 1e-6, "{v} {want}");
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The measurement of a mesh (docs/design/mesh-measurement.md): the regions with their kind, sizes and scatter, the outline of a section as lines and arcs, distances and angles between
//! regions, and how far the mesh is from a body. A preparation of 0.5.1: nothing of the program calls it yet, only the tests do.

use crate::fit::{self, Allow, FitOptions};
use crate::regions::neighbours;
use crate::{add, cross, dot, len, mul, sub, unit, TriMesh, V3};
use std::collections::HashMap;

/// What a region of the mesh is, with its sizes in millimetres and degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// The plane `normal . p = offset`; the normal points out of the material.
    Plane {
        normal: V3,
        offset: f64,
    },
    /// `point` is the middle of the axis within the region; `length` is along the axis; `turn` is how much of the full turn the region goes round.
    Cylinder {
        axis: V3,
        point: V3,
        radius: f64,
        length: f64,
        turn: f64,
        hole: bool,
    },
    /// The radius goes from `radii.0` at `point` to `radii.1` at `point + axis * length`.
    Cone {
        axis: V3,
        point: V3,
        half_angle: f64,
        radii: (f64, f64),
        length: f64,
        hole: bool,
    },
    Sphere {
        center: V3,
        radius: f64,
        hole: bool,
    },
    Torus {
        center: V3,
        axis: V3,
        big: f64,
        small: f64,
        hole: bool,
    },
    /// Anything else.
    Free,
}

impl Shape {
    pub fn kind(&self) -> &'static str {
        match self {
            Shape::Plane { .. } => "plane",
            Shape::Cylinder { .. } => "cylinder",
            Shape::Cone { .. } => "cone",
            Shape::Sphere { .. } => "sphere",
            Shape::Torus { .. } => "torus",
            Shape::Free => "free",
        }
    }

    /// How far a point is from the surface (negative inside a round one, under a plane).
    fn off(&self, p: V3) -> f64 {
        let axial = |o: V3, a: V3| {
            let d = sub(p, o);
            let h = dot(d, a);
            (h, len(sub(d, mul(a, h))))
        };
        match *self {
            Shape::Plane { normal, offset } => dot(normal, p) - offset,
            Shape::Cylinder {
                axis, point, radius, ..
            } => axial(point, axis).1 - radius,
            Shape::Cone {
                axis,
                point,
                half_angle,
                radii,
                ..
            } => {
                let (h, r) = axial(point, axis);
                let k = half_angle.to_radians();
                (r - radii.0) * k.cos() - h * k.sin()
            }
            Shape::Sphere { center, radius, .. } => len(sub(p, center)) - radius,
            Shape::Torus {
                center,
                axis,
                big,
                small,
                ..
            } => {
                let (h, r) = axial(center, axis);
                (r - big).hypot(h) - small
            }
            Shape::Free => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Region {
    pub shape: Shape,
    /// Triangles of [`Measured::mesh`].
    pub triangles: Vec<u32>,
    pub area: f64,
    /// How far the vertices of the region are from its surface: the mean and the largest distance (zero for a free region).
    pub mean: f64,
    pub largest: f64,
}

#[derive(Debug, Clone)]
pub struct Measured {
    /// The mesh with one vertex for every place and without triangles that have no area.
    pub mesh: TriMesh,
    /// The largest first.
    pub regions: Vec<Region>,
    pub of_triangle: Vec<u32>,
}

/// One vertex for every place (the same rule as the search of `fit`, so its numbers of triangles are those of this mesh).
fn joined(m: &TriMesh) -> TriMesh {
    let mut seen: HashMap<[i64; 3], u32> = HashMap::new();
    let mut positions = Vec::new();
    let of: Vec<u32> = m
        .positions
        .iter()
        .map(|p| {
            let key = p.map(|c| (c as f64 * 1e5).round() as i64);
            *seen.entry(key).or_insert_with(|| {
                positions.push(*p);
                (positions.len() - 1) as u32
            })
        })
        .collect();
    let triangles = m
        .triangles
        .iter()
        .map(|t| t.map(|v| of[v as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .collect();
    TriMesh { positions, triangles }
}

/// The regions of a mesh; a vertex lies on the surface of its region within `tolerance`. `None` when `stop` says so or the mesh is empty.
pub fn regions(m: &TriMesh, tolerance: f64, stop: &dyn Fn() -> bool) -> Option<Measured> {
    let mesh = joined(m);
    let n = mesh.triangles.len();
    let mut of_triangle = vec![u32::MAX; n];
    let mut found: Vec<Region> = Vec::new();
    let near = neighbours(&mesh);
    // A whole ball or ring first: the search gives up a face without an outline, and what it finds next are strips of cylinders on it.
    let mut seen = vec![false; n];
    for s in 0..n {
        if std::mem::replace(&mut seen[s], true) {
            continue;
        }
        let (mut piece, mut stack) = (Vec::new(), vec![s as u32]);
        while let Some(t) = stack.pop() {
            piece.push(t);
            for &o in &near[t as usize] {
                if !std::mem::replace(&mut seen[o as usize], true) {
                    stack.push(o);
                }
            }
        }
        let whole = fit::one_surface(&mesh, &piece, tolerance);
        if let Some(r) = whole.and_then(|(kind, q)| region_of(&mesh, piece.clone(), kind, &q)) {
            for &t in &piece {
                of_triangle[t as usize] = found.len() as u32;
            }
            found.push(r);
        }
    }
    // Two circles lie on a ball as well as on a cone, so a countersink that is one row of triangles is found as a piece of a ball now and then. The search is made with and without the
    // balls and the rings, and the largest region that is still whole is taken first: the cone goes all the way round, the piece of the ball does not.
    let mut candidates: Vec<Region> = Vec::new();
    for allow in [
        Allow::ALL,
        Allow {
            spheres: false,
            tori: false,
            ..Allow::ALL
        },
    ] {
        let fitted = fit::fit(
            &mesh,
            &FitOptions {
                tolerance,
                round: false,
                allow,
            },
            stop,
        )?;
        let total: f64 = fitted.faces.iter().map(|x| x.area).sum();
        for f in fitted.faces {
            // a single triangle is where nothing was found (unless it is a whole side of a coarse mesh)
            if f.tris.len() < 2 && f.area < 1e-3 * total {
                continue;
            }
            if let Some((kind, q)) = fitted.surfaces.get(f.surface as usize) {
                candidates.extend(region_of(&mesh, f.tris, *kind, q));
            }
        }
    }
    // (of two alike the one of the first search is taken: the sort keeps the order)
    candidates.sort_by(|a, b| b.area.total_cmp(&a.area));
    for r in candidates {
        if r.triangles.iter().any(|t| of_triangle[*t as usize] != u32::MAX) {
            continue;
        }
        for &t in &r.triangles {
            of_triangle[t as usize] = found.len() as u32;
        }
        found.push(r);
    }
    // what is left, by its connected pieces
    for s in 0..n {
        if of_triangle[s] != u32::MAX {
            continue;
        }
        let id = found.len() as u32;
        of_triangle[s] = id;
        let (mut triangles, mut stack) = (Vec::new(), vec![s as u32]);
        while let Some(t) = stack.pop() {
            triangles.push(t);
            for &o in &near[t as usize] {
                if of_triangle[o as usize] == u32::MAX {
                    of_triangle[o as usize] = id;
                    stack.push(o);
                }
            }
        }
        if let Some((kind, q)) = fit::one_surface(&mesh, &triangles, tolerance) {
            if let Some(r) = region_of(&mesh, triangles.clone(), kind, &q) {
                found.push(r);
                continue;
            }
        }
        let area = triangles.iter().map(|t| mesh.normal_area(*t as usize).1).sum();
        found.push(Region {
            shape: Shape::Free,
            triangles,
            area,
            mean: 0.0,
            largest: 0.0,
        });
    }
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|a, b| found[*b].area.total_cmp(&found[*a].area));
    let mut place = vec![0u32; found.len()];
    for (new, old) in order.iter().enumerate() {
        place[*old] = new as u32;
    }
    of_triangle.iter_mut().for_each(|t| *t = place[*t as usize]);
    let regions = order.iter().map(|i| found[*i].clone()).collect();
    Some(Measured {
        mesh,
        regions,
        of_triangle,
    })
}

fn region_of(mesh: &TriMesh, triangles: Vec<u32>, kind: u32, q: &[f64; 12]) -> Option<Region> {
    let v = |k: usize| [q[k], q[k + 1], q[k + 2]];
    let mut points: Vec<u32> = triangles
        .iter()
        .flat_map(|t| mesh.triangles[*t as usize])
        .collect();
    points.sort_unstable();
    points.dedup();
    let points: Vec<V3> = points.iter().map(|i| mesh.vertex(*i)).collect();
    // the way out of the material: the sum of the normals over the area, each against the direction away from the axis or the centre
    let outwards = |centre: &dyn Fn(V3) -> V3| {
        triangles
            .iter()
            .map(|t| {
                let (n, a) = mesh.normal_area(*t as usize);
                let c = mesh.corners(*t as usize);
                let mid = mul(add(add(c[0], c[1]), c[2]), 1.0 / 3.0);
                a * dot(n, unit(sub(mid, centre(mid))))
            })
            .sum::<f64>()
            < 0.0
    };
    let along = |o: V3, a: V3| {
        points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            let h = dot(sub(*p, o), a);
            (lo.min(h), hi.max(h))
        })
    };
    let (o, a) = (v(0), unit(v(3)));
    let on_axis = |p: V3| add(o, mul(a, dot(sub(p, o), a)));
    let shape = match kind {
        0 => {
            let sum = triangles.iter().fold([0.0; 3], |s, t| {
                let (n, area) = mesh.normal_area(*t as usize);
                add(s, mul(n, area))
            });
            let normal = if dot(sum, a) < 0.0 { mul(a, -1.0) } else { a };
            Shape::Plane {
                normal,
                offset: dot(normal, o),
            }
        }
        1 => {
            let (lo, hi) = along(o, a);
            Shape::Cylinder {
                axis: a,
                point: add(o, mul(a, (lo + hi) / 2.0)),
                radius: q[6],
                length: hi - lo,
                turn: turn(&points, o, a),
                hole: outwards(&on_axis),
            }
        }
        2 => {
            let (lo, hi) = along(o, a);
            let k = q[6].tan();
            Shape::Cone {
                axis: a,
                point: add(o, mul(a, lo)),
                half_angle: q[6].to_degrees(),
                radii: (q[7] + k * lo, q[7] + k * hi),
                length: hi - lo,
                hole: outwards(&on_axis),
            }
        }
        3 => Shape::Sphere {
            center: o,
            radius: q[6],
            hole: outwards(&|_| o),
        },
        4 => Shape::Torus {
            center: o,
            axis: a,
            big: q[6],
            small: q[7],
            hole: outwards(&|p| {
                let d = sub(p, on_axis(p));
                add(o, mul(unit(d), q[6]))
            }),
        },
        _ => return None,
    };
    let off: Vec<f64> = points.iter().map(|p| shape.off(*p).abs()).collect();
    Some(Region {
        shape,
        area: triangles.iter().map(|t| mesh.normal_area(*t as usize).1).sum(),
        triangles,
        mean: off.iter().sum::<f64>() / off.len().max(1) as f64,
        largest: off.iter().copied().fold(0.0, f64::max),
    })
}

/// How much of the full turn round the axis the points take (1 all the way round), from the largest gap between them.
fn turn(points: &[V3], o: V3, a: V3) -> f64 {
    let x = unit(cross(
        a,
        if a[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        },
    ));
    let y = cross(a, x);
    let mut at: Vec<f64> = points
        .iter()
        .map(|p| {
            let d = sub(*p, o);
            dot(d, y).atan2(dot(d, x))
        })
        .collect();
    at.sort_by(f64::total_cmp);
    let full = std::f64::consts::TAU;
    let mut gaps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    if let (Some(first), Some(last)) = (at.first(), at.last()) {
        gaps.push(first + full - last);
    }
    gaps.retain(|g| *g > 1e-6);
    let widest = gaps.iter().copied().fold(0.0, f64::max);
    let next = {
        let mut g = gaps.clone();
        g.sort_by(|a, b| b.total_cmp(a));
        g.get(1).copied().unwrap_or(0.0)
    };
    // all the way round every gap is one facet; an open piece has one gap that is much wider
    if widest <= next * 1.5 + 1e-6 {
        1.0
    } else {
        1.0 - widest / full
    }
}

/// What two regions are to each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Between {
    /// Degrees, 0 to 90: between the normals of two planes, between two axes, between a plane and an axis.
    pub angle: Option<f64>,
    /// Between two parallel planes, a plane and an axis (or a centre), two axes, an axis and a centre, two centres; `None` where the surfaces meet at an angle.
    pub distance: Option<f64>,
}

/// Directions that differ by less (degrees) are parallel.
pub const PARALLEL_DEG: f64 = 0.2;

pub fn between(a: &Shape, b: &Shape) -> Option<Between> {
    enum Datum {
        Plane(V3, f64),
        Axis(V3, V3),
        Point(V3),
    }
    let datum = |s: &Shape| {
        Some(match *s {
            Shape::Plane { normal, offset } => Datum::Plane(normal, offset),
            Shape::Cylinder { axis, point, .. } | Shape::Cone { axis, point, .. } => Datum::Axis(point, axis),
            Shape::Torus { center, axis, .. } => Datum::Axis(center, axis),
            Shape::Sphere { center, .. } => Datum::Point(center),
            Shape::Free => return None,
        })
    };
    // (the sine by the cross product: the cosine says nothing near zero)
    let angle = |a: V3, b: V3| len(cross(a, b)).atan2(dot(a, b).abs()).to_degrees();
    Some(match (datum(a)?, datum(b)?) {
        (Datum::Plane(n, d), Datum::Plane(m, e)) => {
            let w = angle(n, m);
            let same = if dot(n, m) < 0.0 { -1.0 } else { 1.0 };
            Between {
                angle: Some(w),
                distance: (w < PARALLEL_DEG).then_some((d - e * same).abs()),
            }
        }
        (Datum::Plane(n, d), Datum::Axis(o, x)) | (Datum::Axis(o, x), Datum::Plane(n, d)) => {
            let w = 90.0 - angle(n, x);
            Between {
                angle: Some(w),
                distance: (w < PARALLEL_DEG).then_some((dot(n, o) - d).abs()),
            }
        }
        (Datum::Plane(n, d), Datum::Point(p)) | (Datum::Point(p), Datum::Plane(n, d)) => Between {
            angle: None,
            distance: Some((dot(n, p) - d).abs()),
        },
        (Datum::Axis(o, x), Datum::Axis(p, y)) => {
            let w = angle(x, y);
            let d = sub(p, o);
            let distance = if w < PARALLEL_DEG {
                len(sub(d, mul(x, dot(d, x))))
            } else {
                dot(d, unit(cross(x, y))).abs()
            };
            Between {
                angle: Some(w),
                distance: Some(distance),
            }
        }
        (Datum::Axis(o, x), Datum::Point(p)) | (Datum::Point(p), Datum::Axis(o, x)) => {
            let d = sub(p, o);
            Between {
                angle: None,
                distance: Some(len(sub(d, mul(x, dot(d, x))))),
            }
        }
        (Datum::Point(o), Datum::Point(p)) => Between {
            angle: None,
            distance: Some(len(sub(p, o))),
        },
    })
}

/// A piece of the outline of a section, in the plane (`x` and `y` of [`Section`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    /// From `a` to `b` round `center`, counter-clockwise when `ccw`.
    Arc {
        a: [f64; 2],
        b: [f64; 2],
        center: [f64; 2],
        radius: f64,
        ccw: bool,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    /// Neither a line nor an arc: the points as they are.
    Curve {
        points: Vec<[f64; 2]>,
    },
}

#[derive(Debug, Clone)]
pub struct Outline {
    pub closed: bool,
    pub pieces: Vec<Piece>,
    /// The area inside a closed outline as it is cut from the triangles, positive when the material is inside, negative round a hole.
    pub area: f64,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub origin: V3,
    pub x: V3,
    pub y: V3,
    /// The outlines, the largest area first.
    pub outlines: Vec<Outline>,
}

/// The outline of the mesh in the plane through `origin`. A plane that lies in flat triangles gives the outline just above them (on the side of the normal).
pub fn section(m: &TriMesh, origin: V3, normal: V3, tolerance: f64) -> Section {
    let mesh = joined(m);
    let z = unit(normal);
    // as the sketches of the program lay their axes on a plane: x along the world x when it can
    let help = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = unit(sub(help, mul(z, dot(help, z))));
    let y = cross(z, x);
    let height: Vec<f64> = (0..mesh.positions.len() as u32)
        .map(|i| dot(sub(mesh.vertex(i), origin), z))
        .collect();
    // A vertex in the plane belongs to the side under it, so every triangle is crossed at two of its edges or not at all, and the pieces join by their edges, not by places.
    let above = |i: u32| height[i as usize] > 1e-6;
    let mut at: HashMap<(u32, u32), [f64; 2]> = HashMap::new();
    let mut next: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
    for t in &mesh.triangles {
        let mut cut = |a: u32, b: u32| {
            let key = (a.min(b), a.max(b));
            at.entry(key).or_insert_with(|| {
                let (p, q) = (mesh.vertex(key.0), mesh.vertex(key.1));
                let (h, k) = (height[key.0 as usize], height[key.1 as usize]);
                let s = (h / (h - k)).clamp(0.0, 1.0);
                let d = sub(add(p, mul(sub(q, p), s)), origin);
                [dot(d, x), dot(d, y)]
            });
            key
        };
        let (mut from, mut to) = (None, None);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // seen from above the material is on the left of the way
            match (above(a), above(b)) {
                (true, false) => from = Some(cut(a, b)),
                (false, true) => to = Some(cut(a, b)),
                _ => {}
            }
        }
        if let (Some(from), Some(to)) = (from, to) {
            next.entry(from).or_default().push(to);
        }
    }
    let mut starts: Vec<(u32, u32)> = next.keys().copied().collect();
    starts.sort_unstable();
    // open outlines (a mesh with a hole in it) start where nothing comes in
    let mut comes: HashMap<(u32, u32), usize> = HashMap::new();
    for to in next.values().flatten() {
        *comes.entry(*to).or_default() += 1;
    }
    starts.sort_by_key(|s| comes.get(s).copied().unwrap_or(0).min(1));
    let mut outlines = Vec::new();
    for s in starts {
        while next.get(&s).is_some_and(|v| !v.is_empty()) {
            let mut points = vec![at[&s]];
            let mut here = s;
            let mut closed = false;
            while let Some(to) = next.get_mut(&here).and_then(Vec::pop) {
                here = to;
                if to == s {
                    closed = true;
                    break;
                }
                points.push(at[&to]);
            }
            outlines.push(outline(points, closed, tolerance));
        }
    }
    outlines.retain(|o| !o.pieces.is_empty());
    outlines.sort_by(|a, b| b.area.abs().total_cmp(&a.area.abs()));
    Section {
        origin,
        x,
        y,
        outlines,
    }
}

fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The distance of `p` from the line through `a` and `b`.
fn beside(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let l = far(a, b);
    if l < 1e-12 {
        return far(p, a);
    }
    ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / l
}

fn outline(mut points: Vec<[f64; 2]>, closed: bool, tolerance: f64) -> Outline {
    points.dedup_by(|a, b| far(*a, *b) < 1e-6);
    while closed && points.len() > 1 && far(points[0], points[points.len() - 1]) < 1e-6 {
        points.pop();
    }
    let area = if closed {
        (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                (a[0] * b[1] - b[0] * a[1]) / 2.0
            })
            .sum()
    } else {
        0.0
    };
    let mut o = Outline {
        closed,
        pieces: Vec::new(),
        area,
    };
    if points.len() < 2 || (closed && points.len() < 3) {
        return o;
    }
    // the points between two triangles of one flat side lie on its line and say nothing (on a round side they lie on the chord, not on the circle)
    let points = corners(&points, closed, (tolerance * 0.05).max(2e-5));
    let n = points.len();
    if n < 2 {
        return o;
    }
    if closed {
        if let Some((center, radius)) = arc_through(&points, true, tolerance) {
            o.pieces.push(Piece::Circle { center, radius });
            return o;
        }
    }
    // a closed outline is walked from its sharpest corner, so that no arc is cut in two by the start
    let mut walk = points.clone();
    if closed {
        let bend = |i: usize| {
            let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs()
        };
        // (without a sharp corner the end of the longest side: an arc meets it there)
        let sharp = (0..n).max_by(|a, b| bend(*a).total_cmp(&bend(*b))).unwrap_or(0);
        let start = if bend(sharp) > MOST_BEND {
            sharp
        } else {
            (0..n)
                .max_by(|a, b| {
                    far(points[*a], points[(*a + 1) % n]).total_cmp(&far(points[*b], points[(*b + 1) % n]))
                })
                .unwrap_or(0)
        };
        walk.rotate_left(start);
        walk.push(walk[0]);
    }
    let mut i = 0;
    let mut curve: Vec<[f64; 2]> = Vec::new();
    while i + 1 < walk.len() {
        // the longest arc from here (three sides at least), by doubling and halving
        let fits = |e: usize| arc_through(&walk[i..=e], false, tolerance);
        let mut end = i + 3;
        let mut arc = None;
        if end < walk.len() {
            if let Some(a) = fits(end) {
                arc = Some(a);
                let mut step = 1;
                while end + step < walk.len() {
                    match fits(end + step) {
                        Some(a) => {
                            arc = Some(a);
                            end += step;
                            step *= 2;
                        }
                        None => break,
                    }
                }
                while step > 0 {
                    if end + step < walk.len() {
                        if let Some(a) = fits(end + step) {
                            arc = Some(a);
                            end += step;
                        }
                    }
                    step /= 2;
                }
            }
        }
        if let Some((center, radius)) = arc {
            flush(&mut curve, &mut o.pieces);
            let (a, m) = (walk[i], walk[i + 1]);
            let ccw = (a[0] - center[0]) * (m[1] - center[1]) - (a[1] - center[1]) * (m[0] - center[0]) > 0.0;
            o.pieces.push(Piece::Arc {
                a,
                b: walk[end],
                center,
                radius,
                ccw,
            });
            i = end;
            continue;
        }
        // a short side with a gentle bend at both of its ends is a piece of a curve, any other a line
        let bend = |k: usize| {
            if k == 0 || k + 1 >= walk.len() {
                return f64::MAX;
            }
            let (a, b, c) = (walk[k - 1], walk[k], walk[k + 1]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs()
        };
        let gentle = |k: usize| bend(k) < CURVE_BEND;
        if gentle(i) || gentle(i + 1) {
            if curve.is_empty() {
                curve.push(walk[i]);
            }
            curve.push(walk[i + 1]);
            if !gentle(i + 1) {
                flush(&mut curve, &mut o.pieces);
            }
        } else {
            flush(&mut curve, &mut o.pieces);
            o.pieces.push(Piece::Line {
                a: walk[i],
                b: walk[i + 1],
            });
        }
        i += 1;
    }
    flush(&mut curve, &mut o.pieces);
    o.pieces = without_chains(o.pieces);
    o
}

/// An ellipse or another smooth outline comes out as a chain of arcs, each with a radius of its own, that run into each other: that is one curve, not a drawing of arcs.
fn without_chains(pieces: Vec<Piece>) -> Vec<Piece> {
    let runs_on = |a: &Piece, b: &Piece| {
        let (
            Piece::Arc {
                b: m,
                center: c,
                radius: r,
                ccw,
                ..
            },
            Piece::Arc {
                center: d,
                radius: s,
                ccw: w,
                ..
            },
        ) = (a, b)
        else {
            return false;
        };
        let (u, v) = ([m[0] - c[0], m[1] - c[1]], [m[0] - d[0], m[1] - d[1]]);
        ccw == w
            && (r - s).abs() > 0.02 * r.min(*s)
            && (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs() < 0.2
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let mut e = i;
        while e + 1 < pieces.len() && runs_on(&pieces[e], &pieces[e + 1]) {
            e += 1;
        }
        if e - i + 1 >= CHAIN {
            let mut points = Vec::new();
            for p in &pieces[i..=e] {
                let Piece::Arc {
                    a,
                    b,
                    center,
                    radius,
                    ccw,
                } = p
                else {
                    continue;
                };
                points.push(*a);
                // the arc again as points (one at least every 10 degrees)
                let at = |q: &[f64; 2]| (q[1] - center[1]).atan2(q[0] - center[0]);
                let full = std::f64::consts::TAU;
                let w = if *ccw {
                    (at(b) - at(a)).rem_euclid(full)
                } else {
                    -(at(a) - at(b)).rem_euclid(full)
                };
                let n = (w.abs() / 0.17).ceil() as usize;
                for k in 1..n {
                    let t = at(a) + w * k as f64 / n as f64;
                    points.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
                }
            }
            if let Some(Piece::Arc { b, .. }) = pieces.get(e) {
                points.push(*b);
            }
            out.push(Piece::Curve { points });
        } else {
            out.extend_from_slice(&pieces[i..=e]);
        }
        i = e + 1;
    }
    out
}

/// So many arcs that run into each other are one curve.
const CHAIN: usize = 4;

/// The largest bend (radians) between two sides of one round outline.
const MOST_BEND: f64 = 0.88;
/// Two sides that meet at a smaller bend belong to one curve.
const CURVE_BEND: f64 = 0.44;

fn flush(curve: &mut Vec<[f64; 2]>, out: &mut Vec<Piece>) {
    match curve.len() {
        0 | 1 => {}
        2 => out.push(Piece::Line {
            a: curve[0],
            b: curve[1],
        }),
        _ => out.push(Piece::Curve {
            points: curve.clone(),
        }),
    }
    curve.clear();
}

/// The points without those that lie on the line between their neighbours.
fn corners(points: &[[f64; 2]], closed: bool, tolerance: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    let mut kept: Vec<[f64; 2]> = Vec::with_capacity(n);
    // start at a real corner: the point farthest from the first one is one of a closed outline
    let start = if closed {
        (0..n)
            .max_by(|a, b| far(points[*a], points[0]).total_cmp(&far(points[*b], points[0])))
            .unwrap_or(0)
    } else {
        0
    };
    let at = |i: usize| points[(start + i) % n];
    let last = if closed { n } else { n - 1 };
    kept.push(at(0));
    let mut from = 0;
    let mut i = 1;
    while i < last {
        // `i` goes when every point from the last corner to `i + 1` lies on one line
        let straight = (from + 1..=i).all(|k| beside(at(k), at(from), at(i + 1)) <= tolerance);
        if !straight {
            kept.push(at(i));
            from = i;
        }
        i += 1;
    }
    if !closed {
        kept.push(at(n - 1));
    }
    kept
}

/// The circle all the points lie on within the tolerance, when they go round it the same way in steps of one round outline.
fn arc_through(p: &[[f64; 2]], closed: bool, tolerance: f64) -> Option<([f64; 2], f64)> {
    let n = p.len();
    if n < if closed { 7 } else { 4 } {
        return None;
    }
    let (c, r) = crate::fit::fit_circle_2d(&p.iter().map(|q| (q[0], q[1])).collect::<Vec<_>>())?;
    let c = [c.0, c.1];
    if !r.is_finite() || p.iter().any(|q| (far(*q, c) - r).abs() > tolerance) {
        return None;
    }
    // the sides of a round outline are of one length (the first and the last may be shorter): a long side with short ones after it is a line that runs into an arc
    let mut sides: Vec<f64> = (0..if closed { n } else { n - 1 })
        .map(|i| far(p[i], p[(i + 1) % n]))
        .collect();
    sides.sort_by(|a, b| b.total_cmp(a));
    if sides[0] > 2.0 * sides[1] || (closed && sides[0] > 4.0 * sides[n / 2]) {
        return None;
    }
    let mut way = 0.0;
    let steps = if closed { n } else { n - 1 };
    for i in 0..steps {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (u, v) = ([a[0] - c[0], a[1] - c[1]], [b[0] - c[0], b[1] - c[1]]);
        let w = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
        if w.abs() > MOST_BEND || (i > 0 && w * way <= 0.0) {
            return None;
        }
        way += w;
    }
    // nearly straight: a line with a little noise lies on a huge circle as well
    if !closed && r * (1.0 - (way.abs() / 2.0).min(std::f64::consts::PI).cos()) < 2.0 * tolerance {
        return None;
    }
    Some((c, r))
}

/// How far a mesh is from a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deviation {
    pub mean: f64,
    pub largest: f64,
    /// Where the largest is.
    pub at: V3,
    /// The share (0 to 1) of the surface within the tolerance.
    pub within: f64,
}

/// The distances of the mesh from a surface, weighed by the area round every point; `distances` answers for many points at once (`Solid::surface_distances` of the kernel).
/// The corners of the triangles are asked, and with `middles` their middles too: a coarse mesh is right at its corners and off between them.
pub fn deviation<Er>(
    m: &TriMesh,
    tolerance: f64,
    middles: bool,
    distances: impl Fn(&[V3]) -> Result<Vec<f64>, Er>,
) -> Result<Option<Deviation>, Er> {
    let mesh = joined(m);
    let mut points: Vec<V3> = (0..mesh.positions.len() as u32).map(|i| mesh.vertex(i)).collect();
    let mut weight = vec![0.0; points.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let (_, a) = mesh.normal_area(t);
        let share = a / if middles { 6.0 } else { 3.0 };
        for v in tri {
            weight[*v as usize] += share;
        }
        if middles {
            let c = mesh.corners(t);
            points.push(mul(add(add(c[0], c[1]), c[2]), 1.0 / 3.0));
            weight.push(a / 2.0);
        }
    }
    let d = distances(&points)?;
    let total: f64 = weight.iter().sum();
    if total <= 0.0 || d.len() != points.len() {
        return Ok(None);
    }
    let mut out = Deviation {
        mean: 0.0,
        largest: 0.0,
        at: points[0],
        within: 0.0,
    };
    for ((p, w), d) in points.iter().zip(&weight).zip(&d) {
        let d = d.abs();
        out.mean += w * d / total;
        if d <= tolerance {
            out.within += w / total;
        }
        if *w > 0.0 && d > out.largest {
            (out.largest, out.at) = (d, *p);
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen;

    const NEVER: &dyn Fn() -> bool = &|| false;

    fn is(a: f64, b: f64, tol: f64, what: &str) {
        assert!((a - b).abs() <= tol, "{what}: {a} against {b}");
    }

    #[test]
    fn a_plate_with_a_hole_has_six_planes_and_a_cylinder() {
        let m = regions(&gen::plate_with_hole(40.0, 30.0, 8.0, 5.0, 48), 0.02, NEVER).unwrap();
        let planes = m.regions.iter().filter(|r| r.shape.kind() == "plane").count();
        assert_eq!(
            planes,
            6,
            "{:?}",
            m.regions.iter().map(|r| (r.shape, r.area)).collect::<Vec<_>>()
        );
        let round: Vec<_> = m
            .regions
            .iter()
            .filter(|r| r.shape.kind() == "cylinder")
            .collect();
        assert_eq!(round.len(), 1);
        let Shape::Cylinder {
            radius,
            length,
            turn,
            hole,
            axis,
            ..
        } = round[0].shape
        else {
            panic!()
        };
        is(radius, 5.0, 1e-3, "the radius");
        is(length, 8.0, 1e-3, "the length");
        is(turn, 1.0, 1e-9, "all the way round");
        is(axis[2].abs(), 1.0, 1e-6, "the axis");
        assert!(hole && round[0].largest < 1e-3);
        assert_eq!(m.regions.len(), 7);
        assert!(m.of_triangle.iter().all(|r| (*r as usize) < 7));
        // the thickness, and the axis is square to the plate
        let flat: Vec<_> = m
            .regions
            .iter()
            .filter(|r| matches!(r.shape, Shape::Plane { normal, .. } if normal[2].abs() > 0.9))
            .collect();
        let b = between(&flat[0].shape, &flat[1].shape).unwrap();
        is(b.distance.unwrap(), 8.0, 1e-4, "the thickness");
        let b = between(&flat[0].shape, &round[0].shape).unwrap();
        is(b.angle.unwrap(), 90.0, 1e-3, "square");
        assert_eq!(b.distance, None);
    }

    #[test]
    fn the_section_of_a_plate_is_four_lines_and_a_circle() {
        let m = gen::plate_with_hole(40.0, 30.0, 8.0, 5.0, 48);
        // through the middle, and in the bottom face (the outline just above it)
        for z in [3.0, 0.0] {
            let s = section(&m, [0.0, 0.0, z], [0.0, 0.0, 1.0], 0.02);
            assert_eq!(s.outlines.len(), 2, "z {z}: {:?}", s.outlines);
            assert!(s.outlines[0].closed);
            assert_eq!(s.outlines[0].pieces.len(), 4, "{:?}", s.outlines[0]);
            assert!(s.outlines[0]
                .pieces
                .iter()
                .all(|p| matches!(p, Piece::Line { .. })));
            is(s.outlines[0].area, 1200.0, 1e-2, "the area");
            let [Piece::Circle { radius, .. }] = s.outlines[1].pieces[..] else {
                panic!("{:?}", s.outlines[1])
            };
            is(radius, 5.0, 1e-3, "the radius");
            assert!(s.outlines[1].area < 0.0, "a hole runs the other way");
        }
        // beside the plate there is nothing
        assert!(section(&m, [0.0, 0.0, 9.0], [0.0, 0.0, 1.0], 0.02)
            .outlines
            .is_empty());
    }

    #[test]
    fn a_slanted_section_of_a_cylinder_is_a_curve() {
        let s = section(
            &gen::cylinder(10.0, 40.0, 96),
            [0.0, 0.0, 20.0],
            [0.0, 1.0, 1.0],
            0.01,
        );
        assert_eq!(s.outlines.len(), 1);
        assert!(
            s.outlines[0]
                .pieces
                .iter()
                .any(|p| matches!(p, Piece::Curve { .. })),
            "{:?}",
            s.outlines[0].pieces
        );
        assert!(!s.outlines[0]
            .pieces
            .iter()
            .any(|p| matches!(p, Piece::Circle { .. })));
        is(
            s.outlines[0].area,
            std::f64::consts::PI * 100.0 * 2f64.sqrt(),
            1.0,
            "the area of the ellipse",
        );
    }

    #[test]
    fn a_ball_is_a_sphere_and_its_distance_is_its_own() {
        let ball = gen::sphere(12.0, 4000);
        let m = regions(&ball, 0.02, NEVER).unwrap();
        let Shape::Sphere { radius, hole, .. } = m.regions[0].shape else {
            panic!("{:?}", m.regions[0].shape)
        };
        is(radius, 12.0, 1e-3, "the radius");
        assert!(!hole);
        let to_ball = |p: &[V3]| Ok::<_, ()>(p.iter().map(|q| len(*q) - 12.0).collect::<Vec<f64>>());
        let d = deviation(&ball, 0.01, false, to_ball).unwrap().unwrap();
        assert!(d.largest < 1e-4 && d.within > 0.999, "{d:?}");
        // the middles of the triangles lie inside the ball
        let d = deviation(&ball, 0.001, true, to_ball).unwrap().unwrap();
        assert!(d.largest > 0.01 && d.within < 0.6, "{d:?}");
    }

    #[test]
    fn distances_and_angles_between_axes() {
        let rod = |point, axis| Shape::Cylinder {
            axis,
            point,
            radius: 1.0,
            length: 5.0,
            turn: 1.0,
            hole: false,
        };
        let b = between(
            &rod([0.0; 3], [0.0, 0.0, 1.0]),
            &rod([3.0, 4.0, 9.0], [0.0, 0.0, -1.0]),
        )
        .unwrap();
        assert_eq!((b.angle.unwrap(), b.distance.unwrap()), (0.0, 5.0));
        let b = between(
            &rod([0.0; 3], [0.0, 0.0, 1.0]),
            &rod([0.0, 7.0, 0.0], [1.0, 0.0, 0.0]),
        )
        .unwrap();
        assert_eq!((b.angle.unwrap(), b.distance.unwrap()), (90.0, 7.0));
        assert!(between(&Shape::Free, &Shape::Free).is_none());
    }
}

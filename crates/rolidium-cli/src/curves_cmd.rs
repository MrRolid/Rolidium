// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The curves of a sketch that are given by a formula or by a table (0.5.0, D160): the ellipse, the superellipse, the wing profile of the four-digit series, a profile from a file
//! of coordinates, and the offset of an outline or of a curve. Each is drawn as the smooth curve of the sketch (arcs that continue each other with the same tangent, marked as the
//! pieces of one curve: a body made from it has one face along the curve).
//!
//! The four-digit profile is the one of the textbooks on the theory of wing sections: the half thickness
//! `y_t = 5 t (0.2969 sqrt(x) - 0.1260 x - 0.3516 x^2 + 0.2843 x^3 - 0.1015 x^4)` (the last coefficient -0.1036 closes the trailing edge), the mean line of two parabolas with the
//! largest camber `m` at `p`, and the thickness laid off square to the mean line; `x` runs from 0 to 1 with the cosine spacing, which puts the points where the nose turns.
//! The five-digit series (D170) has the same thickness and the cubic mean line of the literature, plain or reflexed, with its tabulated constants (see `Five`).

use super::Runner;
use crate::spline_cmd::{chain_through, ends_meet, spline_entities};
use glam::DVec2;
use rolidium_doc::rolidium_sketch::{offset_chain, Entity, Segment};
use rolidium_doc::{Command, SketchTarget};

fn left(v: DVec2) -> DVec2 {
    DVec2::new(-v.y, v.x)
}

/// The points of an ellipse with the half axes `rx`, `ry` round the origin and the directions of the curve at them (counter-clockwise).
pub fn ellipse_points(rx: f64, ry: f64, n: usize) -> (Vec<DVec2>, Vec<DVec2>) {
    superellipse_points(rx, ry, 2.0, n)
}

/// The points of the superellipse `|x/a|^e + |y/b|^e = 1` and the directions of the curve at them (counter-clockwise). The points are spread evenly in the angle of the
/// parametric form `x = a sgn(cos t) |cos t|^(2/e)`, which puts them close together where the curve turns for an exponent above two.
pub fn superellipse_points(a: f64, b: f64, e: f64, n: usize) -> (Vec<DVec2>, Vec<DVec2>) {
    let k = 2.0 / e;
    let pow = |v: f64| v.signum() * v.abs().powf(k);
    let mut pts = Vec::with_capacity(n);
    let mut tan = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 * std::f64::consts::TAU / n as f64;
        let (s, c) = t.sin_cos();
        pts.push(DVec2::new(a * pow(c), b * pow(s)));
        // the direction: the normal of the curve is the gradient (|x/a|^(e-1) sgn x / a, |y/b|^(e-1) sgn y / b); on an axis the curve is square to the axis
        let g = DVec2::new(
            pow(c).signum() * pow(c).abs().powf(e - 1.0) / a,
            pow(s).signum() * pow(s).abs().powf(e - 1.0) / b,
        );
        let g = if c.abs() < 1e-12 {
            DVec2::new(0.0, s.signum())
        } else if s.abs() < 1e-12 {
            DVec2::new(c.signum(), 0.0)
        } else {
            g
        };
        tan.push(left(g).normalize_or_zero());
    }
    (pts, tan)
}

/// The mean line of a profile of the five-digit series (LPQXX). The design lift coefficient is 0.15 L, the largest camber lies at 5 P % of the chord; Q 0 is the plain
/// mean line (a cubic up to `m`, then straight to the trailing edge), Q 1 the reflexed one (the trailing part bends up, for a small moment about the quarter chord).
/// The constants `m`, `k1` and `k2/k1` are the ones tabulated in the literature on the theory of wing sections for the design lift coefficient 0.3; another one scales
/// the mean line by cl / 0.3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Five {
    /// The design lift coefficient (0.15 L).
    pub lift: f64,
    /// Where the largest camber is, as a part of the chord (0.05 P).
    pub position: f64,
    /// The reflexed mean line (Q = 1).
    pub reflex: bool,
    pub m: f64,
    pub k1: f64,
    /// k2 / k1 of the reflexed mean line (0 for the plain one).
    pub k21: f64,
}

/// The table of the mean lines: P, m, k1 (plain); P, m, k1, k2/k1 (reflexed).
const FIVE_PLAIN: [(u32, f64, f64); 5] = [
    (1, 0.0580, 361.400),
    (2, 0.1260, 51.640),
    (3, 0.2025, 15.957),
    (4, 0.2900, 6.643),
    (5, 0.3910, 3.230),
];
// 0.3180 is the tabulated m of the mean line 241, not an approximation of 1/π
#[allow(clippy::approx_constant)]
const FIVE_REFLEX: [(u32, f64, f64, f64); 4] = [
    (2, 0.1300, 51.990, 0.000764),
    (3, 0.2170, 15.793, 0.00677),
    (4, 0.3180, 6.520, 0.0303),
    (5, 0.4410, 3.191, 0.1355),
];

/// What a number outside the two series is told.
pub const NACA_ALLOWED: &str = "four digits MPXX (M the camber 0 to 9 % of the chord, P its place 1 to 9 tenths of the chord, XX the thickness 1 to 40 %, for example 2412) or five digits LPQXX (L 1 to 9: the design lift coefficient 0.15 L, P 1 to 5: the largest camber at 5 P % of the chord, Q 0: a plain mean line or 1: a reflexed one with P 2 to 5, XX the thickness 1 to 40 %, for example 23012 or 23112)";

impl Five {
    /// The mean line at `x` (0 to 1) and its slope.
    pub fn mean_line(&self, x: f64) -> (f64, f64) {
        let (m, k1, r) = (self.m, self.k1, self.k21);
        let scale = self.lift / 0.3;
        let (y, dy) = if !self.reflex {
            if x < m {
                (
                    k1 / 6.0 * (x.powi(3) - 3.0 * m * x * x + m * m * (3.0 - m) * x),
                    k1 / 6.0 * (3.0 * x * x - 6.0 * m * x + m * m * (3.0 - m)),
                )
            } else {
                (k1 * m.powi(3) / 6.0 * (1.0 - x), -k1 * m.powi(3) / 6.0)
            }
        } else {
            let tail = r * (1.0 - m).powi(3);
            if x < m {
                (
                    k1 / 6.0 * ((x - m).powi(3) - tail * x - m.powi(3) * x + m.powi(3)),
                    k1 / 6.0 * (3.0 * (x - m).powi(2) - tail - m.powi(3)),
                )
            } else {
                (
                    k1 / 6.0 * (r * (x - m).powi(3) - tail * x - m.powi(3) * x + m.powi(3)),
                    k1 / 6.0 * (3.0 * r * (x - m).powi(2) - tail - m.powi(3)),
                )
            }
        };
        (y * scale, dy * scale)
    }
}

/// What a wing profile of the four-digit or the five-digit series is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Naca4 {
    /// The largest camber as a part of the chord (0.02 for the first digit 2).
    pub camber: f64,
    /// Where it is along the chord (0.4 for the second digit 4).
    pub position: f64,
    /// The largest thickness as a part of the chord (0.12 for the last two digits 12).
    pub thickness: f64,
    /// The trailing edge is closed to a point (the coefficient -0.1036); otherwise it has the small thickness of the classic formula.
    pub closed: bool,
    /// A profile of the five-digit series: its mean line (`camber` and `position` are then not used).
    pub five: Option<Five>,
}

impl Naca4 {
    /// From the four digits ("2412", "0012") or the five digits ("23012", "23112").
    pub fn from_code(code: &str) -> Result<Naca4, String> {
        let d: Vec<u32> = code.trim().chars().filter_map(|c| c.to_digit(10)).collect();
        let bad = || {
            format!(
                "the profile '{}' is not of the series: {NACA_ALLOWED}",
                code.trim()
            )
        };
        if d.len() != code.trim().len() || !(d.len() == 4 || d.len() == 5) {
            return Err(bad());
        }
        let thickness = (d[d.len() - 2] * 10 + d[d.len() - 1]) as f64 / 100.0;
        let n = if d.len() == 4 {
            if d[0] > 0 && d[1] == 0 {
                return Err(bad());
            }
            Naca4 {
                camber: d[0] as f64 / 100.0,
                position: d[1] as f64 / 10.0,
                thickness,
                closed: true,
                five: None,
            }
        } else {
            let (l, p, q) = (d[0], d[1], d[2]);
            let row = match q {
                0 => FIVE_PLAIN.iter().find(|r| r.0 == p).map(|r| (r.1, r.2, 0.0)),
                1 => FIVE_REFLEX.iter().find(|r| r.0 == p).map(|r| (r.1, r.2, r.3)),
                _ => None,
            };
            let (Some((m, k1, k21)), true) = (row, l >= 1) else {
                return Err(bad());
            };
            Naca4 {
                camber: 0.0,
                position: 0.0,
                thickness,
                closed: true,
                five: Some(Five {
                    lift: 0.15 * l as f64,
                    position: 0.05 * p as f64,
                    reflex: q == 1,
                    m,
                    k1,
                    k21,
                }),
            }
        };
        n.check()?;
        Ok(n)
    }

    pub fn check(&self) -> Result<(), String> {
        if !(0.01..=0.40).contains(&self.thickness) {
            return Err("the thickness of the profile must be 1 to 40 % of the chord".into());
        }
        if !(0.0..=0.095).contains(&self.camber) {
            return Err("the camber of the profile must be 0 to 9.5 % of the chord".into());
        }
        if self.camber > 0.0 && !(0.1..=0.9).contains(&self.position) {
            return Err("the place of the largest camber must be 10 to 90 % of the chord (a profile with a camber needs it)".into());
        }
        Ok(())
    }

    /// The half thickness at `x` (0 to 1).
    pub fn half_thickness(&self, x: f64) -> f64 {
        let a4 = if self.closed { -0.1036 } else { -0.1015 };
        5.0 * self.thickness
            * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) + a4 * x.powi(4))
    }

    /// The mean line at `x` and its slope.
    pub fn mean_line(&self, x: f64) -> (f64, f64) {
        if let Some(f) = &self.five {
            return f.mean_line(x);
        }
        let (m, p) = (self.camber, self.position);
        if m == 0.0 {
            return (0.0, 0.0);
        }
        if x < p {
            (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x))
        } else {
            (
                m / ((1.0 - p) * (1.0 - p)) * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x),
                2.0 * m / ((1.0 - p) * (1.0 - p)) * (p - x),
            )
        }
    }

    /// The upper and the lower point at `x`, for the chord 1.
    pub fn at(&self, x: f64) -> (DVec2, DVec2) {
        let yt = self.half_thickness(x).max(0.0);
        let (yc, slope) = self.mean_line(x);
        let th = slope.atan();
        (
            DVec2::new(x - yt * th.sin(), yc + yt * th.cos()),
            DVec2::new(x + yt * th.sin(), yc - yt * th.cos()),
        )
    }

    /// The outline for the chord 1: from the trailing edge along the upper side to the nose and back along the lower side, `n` points on each side (the cosine spacing).
    pub fn outline(&self, n: usize) -> Vec<DVec2> {
        let n = n.max(8);
        let xs: Vec<f64> = (0..=n)
            .map(|k| 0.5 * (1.0 - (std::f64::consts::PI * k as f64 / n as f64).cos()))
            .collect();
        let mut out: Vec<DVec2> = xs.iter().rev().map(|x| self.at(*x).0).collect();
        out.extend(xs.iter().skip(1).map(|x| self.at(*x).1));
        out
    }
}

/// The points of a file of coordinates of a profile: rows of `x y`, a row that is no two numbers is a title or a blank. The two usual orders are read: one run from the trailing
/// edge over the nose back to the trailing edge, and two blocks (the upper side and the lower side, each from the nose to the trailing edge, after a row with the two counts).
/// The answer is one run from the trailing edge over the upper side and the nose back along the lower side.
pub fn profile_points(text: &str) -> Result<Vec<DVec2>, String> {
    let mut rows: Vec<DVec2> = Vec::new();
    for line in text.lines() {
        let nums: Vec<f64> = line
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse::<f64>())
            .collect::<Result<_, _>>()
            .unwrap_or_default();
        if nums.len() == 2 && nums.iter().all(|v| v.is_finite()) {
            rows.push(DVec2::new(nums[0], nums[1]));
        }
    }
    if rows.len() > 20_000 {
        return Err("the file has more than 20 000 rows of numbers".into());
    }
    // two blocks: the first row is the two counts
    let mut pts = if rows.len() > 3
        && rows[0].x > 1.5
        && rows[0].y > 1.5
        && (rows[0].x + rows[0].y) as usize == rows.len() - 1
    {
        let (nu, _) = (rows[0].x as usize, rows[0].y as usize);
        let upper = &rows[1..1 + nu];
        let lower = &rows[1 + nu..];
        let mut v: Vec<DVec2> = upper.iter().rev().copied().collect();
        // the nose is given in both blocks
        let skip = usize::from(
            lower
                .first()
                .is_some_and(|p| p.distance(*v.last().unwrap()) < 1e-9),
        );
        v.extend(lower.iter().skip(skip).copied());
        v
    } else {
        rows
    };
    pts.dedup_by(|a, b| a.distance(*b) < 1e-9);
    if pts.len() < 5 {
        return Err("the file has fewer than five points: a profile is rows of x y, from the trailing edge over the nose and back".into());
    }
    // the run that starts at the nose and goes there and back (x falls, then rises) is what is wanted; a run that starts at the nose is two blocks without the row of counts
    let chord =
        pts.iter().map(|p| p.x).fold(f64::MIN, f64::max) - pts.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    if chord < 1e-9 {
        return Err("the points of the file have no extent along x (the chord)".into());
    }
    let x_min = pts.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    if (pts[0].x - x_min).abs() < 1e-6 * chord {
        // from the nose to the trailing edge and again from the nose: turn the first half round
        if let Some(k) = (1..pts.len()).find(|k| (pts[*k].x - x_min).abs() < 1e-6 * chord && *k > 1) {
            let mut v: Vec<DVec2> = pts[..k].iter().rev().copied().collect();
            let skip = usize::from(pts[k].distance(pts[0]) < 1e-9);
            v.extend(pts[k + skip..].iter().copied());
            pts = v;
        } else {
            return Err("the points of the file start at the nose and do not come back to it: give them from the trailing edge over the nose and back, or as two blocks".into());
        }
    }
    // the upper side first: the run turns counter-clockwise when x is to the right and y up
    let area: f64 = (0..pts.len())
        .map(|i| pts[i].perp_dot(pts[(i + 1) % pts.len()]))
        .sum();
    if area < 0.0 {
        pts.reverse();
    }
    Ok(pts)
}

/// A place in the sketch: the points of a shape given round the origin are turned by `angle` (degrees) and moved to `at`.
fn placed(pts: &[DVec2], at: DVec2, angle: f64) -> Vec<DVec2> {
    let r = DVec2::from_angle(angle.to_radians());
    pts.iter()
        .map(|p| at + DVec2::new(p.x * r.x - p.y * r.y, p.x * r.y + p.y * r.x))
        .collect()
}

fn turned(dirs: &[DVec2], angle: f64) -> Vec<DVec2> {
    placed(dirs, DVec2::ZERO, angle)
}

/// The outline of a profile as the entities of a sketch: the smooth curve from the trailing edge over the nose and back, and the short line that closes a trailing edge that has a
/// thickness. `pts` is that run.
pub fn profile_entities(pts: &[DVec2]) -> Result<Vec<Entity>, String> {
    let mut pts = pts.to_vec();
    let gap = pts[0].distance(pts[pts.len() - 1]);
    let size = pts.iter().map(|p| p.distance(pts[0])).fold(0.0, f64::max);
    if gap < 1e-6 * size.max(1e-9) {
        // a trailing edge that is a point: the curve comes back to its first point and closes there with a corner
        let n = pts.len();
        pts[n - 1] = pts[0];
    }
    let (mut es, _) = spline_entities(&pts, false, None, None)?;
    if !ends_meet(&pts) {
        es.push(Entity::Line {
            a: pts[pts.len() - 1],
            b: pts[0],
        });
    }
    Ok(es)
}

/// The entities of a superellipse (the exponent 2: an ellipse) at `centre`, turned by `angle` degrees; and how many of its spans are straight pieces.
pub fn superellipse_entities(
    rx: f64,
    ry: f64,
    e: f64,
    centre: DVec2,
    angle: f64,
) -> Result<(Vec<Entity>, usize), String> {
    if !(rx > 0.0 && ry > 0.0 && rx.is_finite() && ry.is_finite()) {
        return Err("the half axes must be positive numbers".into());
    }
    if !(1.2..=20.0).contains(&e) {
        return Err("the exponent must be 1.2 to 20 (2 is the ellipse; below 2 the shape is pointed on the axes, above 2 it goes towards the rectangle)".into());
    }
    // enough points for the corners of a high exponent
    let n = if e > 2.5 { 64 } else { 40 };
    let (pts, tan) = superellipse_points(rx, ry, e, n);
    Ok(chain_through(
        &placed(&pts, centre, angle),
        &turned(&tan, angle),
        true,
    ))
}

/// The entities of a profile of the four-digit series: the chord `chord` along x from the nose at `at`, turned by `angle` degrees, `count` points on each side.
pub fn naca_entities(
    n: &Naca4,
    chord: f64,
    count: usize,
    at: DVec2,
    angle: f64,
) -> Result<Vec<Entity>, String> {
    n.check()?;
    if !(chord > 0.0 && chord.is_finite()) {
        return Err("the chord must be a positive number".into());
    }
    if !(10..=200).contains(&count) {
        return Err("'points' (on each side of the profile) must be 10 to 200".into());
    }
    let pts: Vec<DVec2> = n.outline(count).iter().map(|p| *p * chord).collect();
    profile_entities(&placed(&pts, at, angle))
}

/// What a file of coordinates gave.
pub struct FileProfile {
    pub entities: Vec<Entity>,
    pub points: usize,
    /// The largest extent across the chord (mm).
    pub thickness: f64,
    pub closed_trailing_edge: bool,
}

/// The entities of the profile of a file of coordinates (its text), scaled to `chord`, the nose at `at`, turned by `angle` degrees.
pub fn file_profile(text: &str, chord: f64, at: DVec2, angle: f64) -> Result<FileProfile, String> {
    if !(chord > 0.0 && chord.is_finite()) {
        return Err("the chord must be a positive number".into());
    }
    let mut pts = profile_points(text)?;
    // the chord of the file becomes the chord that is asked for, the nose comes to the given place
    let x0 = pts.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    let x1 = pts.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    let nose = *pts.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let k = chord / (x1 - x0);
    for p in pts.iter_mut() {
        *p = (*p - nose) * k;
    }
    let (lo, hi) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    Ok(FileProfile {
        entities: profile_entities(&placed(&pts, at, angle))?,
        points: pts.len(),
        thickness: hi - lo,
        closed_trailing_edge: pts[0].distance(pts[pts.len() - 1]) < 1e-6 * chord,
    })
}

/// The offset of the outline of a region by `d` (positive outwards) as entities, and whether they are the pieces of a smooth curve.
/// The offset of the closed region of `sketch` under the point `p` (the click of the Shapes tool): the smallest region that holds the point.
pub fn offset_at(
    sketch: &rolidium_doc::rolidium_sketch::Sketch,
    p: DVec2,
    d: f64,
) -> Result<(Vec<Entity>, bool), String> {
    let regions = sketch.regions();
    let r = regions
        .iter()
        .filter(|r| r.contains(p))
        .min_by(|a, b| a.area().abs().total_cmp(&b.area().abs()))
        .ok_or("No closed region there")?;
    offset_region(r, d)
}

pub fn offset_region(
    region: &rolidium_doc::rolidium_sketch::Region,
    d: f64,
) -> Result<(Vec<Entity>, bool), String> {
    if d == 0.0 || !d.is_finite() {
        return Err("the distance of an offset must not be zero".into());
    }
    // outwards is to the right of an outline that runs counter-clockwise
    let e = if region.outer.signed_area() >= 0.0 { d } else { -d };
    let out = offset_chain(&region.outer.segments, true, e)?;
    let entities: Vec<Entity> = out.iter().map(seg_entity).collect();
    for en in &entities {
        en.validate()
            .map_err(|_| "the distance is too large: a piece of the curve shrinks to nothing".to_string())?;
    }
    Ok((entities, !region.smooth.is_empty()))
}

fn seg_entity(s: &Segment) -> Entity {
    match *s {
        Segment::Line { a, b } => Entity::Line { a, b },
        // a whole circle is a circle of the sketch
        Segment::Arc {
            center,
            radius,
            sweep,
            ..
        } if sweep.abs() > std::f64::consts::TAU - 1e-9 => Entity::Circle { center, radius },
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => Entity::Arc {
            center,
            radius,
            start,
            sweep,
        },
    }
}

/// The open chain of the lines and arcs of a sketch that ends with the entity drawn last, in the order from its free start to its free end.
fn last_chain(entities: &[Entity]) -> Vec<Segment> {
    let seg = |e: &Entity| match *e {
        Entity::Line { a, b } => Some(Segment::Line { a, b }),
        Entity::Arc {
            center,
            radius,
            start,
            sweep,
        } if sweep.abs() < std::f64::consts::TAU - 1e-9 => Some(Segment::Arc {
            center,
            radius,
            start,
            sweep,
        }),
        _ => None,
    };
    let mut rest: Vec<Segment> = entities.iter().filter_map(seg).collect();
    let Some(last) = rest.pop() else { return vec![] };
    let mut chain = std::collections::VecDeque::from([last]);
    loop {
        let (head, tail) = (
            chain.front().unwrap().start_point(),
            chain.back().unwrap().end_point(),
        );
        if let Some(k) = rest.iter().position(|s| s.end_point().distance(head) < 2e-5) {
            chain.push_front(rest.remove(k));
        } else if let Some(k) = rest.iter().position(|s| s.start_point().distance(tail) < 2e-5) {
            chain.push_back(rest.remove(k));
        } else if let Some(k) = rest.iter().position(|s| s.start_point().distance(head) < 2e-5) {
            chain.push_front(rest.remove(k).reversed());
        } else if let Some(k) = rest.iter().position(|s| s.end_point().distance(tail) < 2e-5) {
            chain.push_back(rest.remove(k).reversed());
        } else {
            break;
        }
    }
    chain.into()
}

impl Runner {
    fn curve_target(&self) -> Result<SketchTarget, String> {
        match (self.sketch, self.plane) {
            (Some(id), _) if self.doc.sketch(id).is_some() => Ok(SketchTarget::Existing(id)),
            (_, Some((plane, body))) => Ok(SketchTarget::New { plane, body }),
            _ => Err("choose a plane first with 'sketch xy' or 'sketch top'".into()),
        }
    }

    fn add_smooth(&mut self, entities: Vec<Entity>) -> Result<usize, String> {
        let target = self.curve_target()?;
        let n = entities.len();
        let c = self
            .doc
            .apply(Command::AddSmooth { target, entities })
            .map_err(|e| e.to_string())?;
        if let Some(id) = c.created_sketch {
            self.sketch = Some(id);
        }
        Ok(n)
    }

    /// Adds the pieces as ONE shape that is not a smooth curve (a polygon, a star, a slot, a rounded rectangle, an annulus: D170).
    fn add_figure(&mut self, pieces: Vec<Entity>) -> Result<usize, String> {
        let target = self.curve_target()?;
        let n = pieces.len();
        let c = self
            .doc
            .apply(Command::AddShapes {
                target,
                shapes: vec![rolidium_doc::rolidium_sketch::ShapeCopy {
                    smooth: vec![false; n],
                    pieces,
                }],
            })
            .map_err(|e| e.to_string())?;
        if let Some(id) = c.created_sketch {
            self.sketch = Some(id);
        }
        Ok(n)
    }

    /// Runs `ellipse`, `superellipse`, `naca`, `profile-file`, `offset`, `polygon`, `star`, `slot`, `rounded-rect` and `annulus`. `Ok(false)`: the word is none of them.
    pub(crate) fn run_curves_command(&mut self, w: &[&str]) -> Result<bool, String> {
        let after = |word: &str, count: usize| -> Result<Option<Vec<f64>>, String> {
            let Some(i) = w.iter().position(|t| *t == word) else {
                return Ok(None);
            };
            let mut v = Vec::new();
            for k in 0..count {
                v.push(
                    w.get(i + 1 + k)
                        .and_then(|t| t.replace(',', ".").parse::<f64>().ok())
                        .ok_or_else(|| format!("'{word}' needs {count} number(s)"))?,
                );
            }
            Ok(Some(v))
        };
        let one = |word: &str| -> Result<Option<f64>, String> { Ok(after(word, 1)?.map(|v| v[0])) };
        let positive = |word: &str| -> Result<f64, String> {
            let v = one(word)?.ok_or_else(|| format!("'{word}' is missing"))?;
            if v > 0.0 && v.is_finite() {
                Ok(v)
            } else {
                Err(format!("'{word}' must be a positive number"))
            }
        };
        let at = |word: &str| -> Result<DVec2, String> {
            Ok(after(word, 2)?.map_or(DVec2::ZERO, |v| DVec2::new(v[0], v[1])))
        };
        match w[0] {
            "ellipse" | "superellipse" => {
                let (rx, ry) = (positive("rx")?, positive("ry")?);
                let e = if w[0] == "ellipse" {
                    2.0
                } else {
                    one("exponent")?
                        .ok_or("'exponent' is missing (2 is the ellipse, 4 a rounded rectangle)")?
                };
                let (es, lines) =
                    superellipse_entities(rx, ry, e, at("center")?, one("angle")?.unwrap_or(0.0))?;
                let arcs = self.add_smooth(es)?;
                // the area: 4 a b Gamma(1 + 1/e)^2 / Gamma(1 + 2/e); for the ellipse pi a b
                self.say(if w[0] == "ellipse" {
                    format!("ellipse: half axes {rx} and {ry} mm, area {:.3} mm2; one smooth closed curve ({arcs} arcs)", std::f64::consts::PI * rx * ry)
                } else {
                    format!(
                        "superellipse: half axes {rx} and {ry} mm, exponent {e}; one smooth closed curve ({arcs} arcs{})",
                        if lines > 0 { format!(", {lines} short straight pieces") } else { String::new() }
                    )
                });
            }
            "naca" => {
                let closed = !w.contains(&"open_trailing_edge");
                let mut n = match w.iter().position(|t| *t == "code").and_then(|i| w.get(i + 1)) {
                    Some(code) => Naca4::from_code(code)?,
                    None => Naca4 {
                        thickness: one("thickness")?.ok_or("give the profile as `code` (four digits, for example 2412) or as `thickness` (and `camber`, `camber_position`), in % of the chord")? / 100.0,
                        camber: one("camber")?.unwrap_or(0.0) / 100.0,
                        position: one("camber_position")?.unwrap_or(40.0) / 100.0,
                        closed,
                        five: None,
                    },
                };
                n.closed = closed;
                n.check()?;
                let chord = positive("chord")?;
                let count = one("points")?.map_or(40, |v| v as usize);
                let es = naca_entities(&n, chord, count, at("at")?, one("angle")?.unwrap_or(0.0))?;
                let arcs = self.add_smooth(es)?;
                let te = n.half_thickness(1.0) * 2.0 * chord;
                if let Some(f) = n.five {
                    self.say(format!(
                        "naca: five-digit series, design lift coefficient {:.2}, largest camber at {:.0} % of the chord, {} mean line, thickness {:.4} %, chord {chord} mm, {count} points on each side; the trailing edge {}; the nose at the given place, the chord along x ({arcs} pieces)",
                        f.lift,
                        f.position * 100.0,
                        if f.reflex { "a reflexed" } else { "a plain" },
                        n.thickness * 100.0,
                        if closed { "is closed to a point".to_string() } else { format!("is {:.3} mm thick and closed by a line", te) },
                    ));
                    return Ok(true);
                }
                self.say(format!(
                    "naca: thickness {:.4} %, camber {:.4} % at {:.4} % of the chord, chord {chord} mm, {count} points on each side; the trailing edge {}; the nose at the given place, the chord along x ({arcs} pieces)",
                    n.thickness * 100.0,
                    n.camber * 100.0,
                    if n.camber > 0.0 { n.position * 100.0 } else { 0.0 },
                    if closed { "is closed to a point".to_string() } else { format!("is {:.3} mm thick and closed by a line", te) },
                ));
            }
            "polygon" => {
                use std::f64::consts::{PI, TAU};
                let n = one("sides")?.ok_or("'sides' is missing (3 to 64)")?;
                if n.fract() != 0.0 {
                    return Err("'sides' must be a whole number (3 to 64)".into());
                }
                let n = n as usize;
                let r = positive("radius")?;
                let inscribed = w.contains(&"inscribed");
                let es = crate::figures::polygon_entities(
                    n,
                    r,
                    inscribed,
                    at("center")?,
                    one("angle")?.unwrap_or(0.0),
                )?;
                let big = if inscribed { r / (PI / n as f64).cos() } else { r };
                self.add_figure(es)?;
                self.say(format!(
                    "polygon: {n} sides of {:.3} mm, the circumscribed circle {:.3} mm in radius, the inscribed {:.3} mm; area {:.3} mm2; one shape, one region",
                    2.0 * big * (PI / n as f64).sin(),
                    big,
                    big * (PI / n as f64).cos(),
                    n as f64 * big * big * (TAU / n as f64).sin() / 2.0
                ));
            }
            "star" => {
                let n = one("tips")?.ok_or("'tips' is missing (3 to 64)")?;
                if n.fract() != 0.0 {
                    return Err("'tips' must be a whole number (3 to 64)".into());
                }
                let n = n as usize;
                let (ro, ri) = (positive("outer")?, positive("inner")?);
                let es =
                    crate::figures::star_entities(n, ro, ri, at("center")?, one("angle")?.unwrap_or(0.0))?;
                self.add_figure(es)?;
                self.say(format!(
                    "star: {n} tips, radii {ro} and {ri} mm; area {:.3} mm2; one shape, one region",
                    n as f64 * ro * ri * (std::f64::consts::PI / n as f64).sin()
                ));
            }
            "slot" => {
                let (l, wd) = (positive("length")?, positive("width")?);
                let es = crate::figures::slot_entities(l, wd, at("center")?, one("angle")?.unwrap_or(0.0))?;
                self.add_figure(es)?;
                self.say(format!(
                    "slot: the centres {l} mm apart, {wd} mm wide, {:.3} mm long overall; area {:.3} mm2; one shape, one region",
                    l + wd,
                    l * wd + std::f64::consts::PI * wd * wd / 4.0
                ));
            }
            "rounded-rect" => {
                let (wd, h) = (positive("width")?, positive("height")?);
                let r = one("radius")?.ok_or("'radius' is missing (the radius of the corners)")?;
                let es = crate::figures::rounded_rect_entities(
                    wd,
                    h,
                    r,
                    at("center")?,
                    one("angle")?.unwrap_or(0.0),
                )?;
                self.add_figure(es)?;
                self.say(format!(
                    "rounded-rect: {wd} x {h} mm, corners of {r} mm; area {:.3} mm2; one shape, one region",
                    wd * h - (4.0 - std::f64::consts::PI) * r * r
                ));
            }
            "annulus" => {
                let (d, di) = (positive("outer")?, positive("inner")?);
                let es = crate::figures::annulus_entities(d, di, at("center")?)?;
                self.add_figure(es)?;
                self.say(format!(
                    "annulus: diameters {d} and {di} mm; area of the ring {:.3} mm2; one shape, the ring is one region with a hole (the inside of the inner circle is not a region)",
                    std::f64::consts::PI / 4.0 * (d * d - di * di)
                ));
            }
            "profile-file" => {
                let path = w.get(1).ok_or("profile-file needs the name of the file")?;
                let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
                let chord = positive("chord")?;
                let made = file_profile(&text, chord, at("at")?, one("angle")?.unwrap_or(0.0))?;
                let (count, thickness, closed_te) = (made.points, made.thickness, made.closed_trailing_edge);
                let arcs = self.add_smooth(made.entities)?;
                self.say(format!(
                    "profile-file: {count} points, chord {chord} mm, thickness {:.3} mm ({:.2} % of the chord); the trailing edge {} ({arcs} pieces)",
                    thickness,
                    thickness / chord * 100.0,
                    if closed_te { "is a point" } else { "has a thickness and is closed by a line" }
                ));
            }
            "offset" => {
                let d = one("distance")?
                    .ok_or("'distance' is missing (mm; a positive distance makes a closed outline larger)")?;
                if d == 0.0 || !d.is_finite() {
                    return Err("the distance of an offset must not be zero".into());
                }
                let id = self.sketch.ok_or("there is no current sketch")?;
                let (segs, closed, smooth, e) = if w.contains(&"curve") {
                    let sk = &self
                        .doc
                        .sketch(id)
                        .ok_or("the current sketch no longer exists")?
                        .sketch;
                    let all: Vec<Entity> = sk.entities().iter().map(|(_, e)| *e).collect();
                    let chain = last_chain(&all);
                    if chain.is_empty() {
                        return Err("the sketch has no line or arc to offset".into());
                    }
                    let closed = chain.len() > 1
                        && chain[0]
                            .start_point()
                            .distance(chain[chain.len() - 1].end_point())
                            < 2e-5;
                    // an open curve: a positive distance is to the left of the direction in which it was drawn
                    (
                        chain,
                        closed,
                        sk.entities().last().is_some_and(|(i, _)| sk.is_smooth(*i)),
                        -d,
                    )
                } else {
                    let label = one("region")?.map(|v| v as usize);
                    let list = self.region_list()?;
                    let index = match label {
                        Some(l) => self.region_index(l)?,
                        None if list.len() == 1 => list[0].index,
                        None => return Err(format!("the sketch has {} closed regions: say which one with `region` (list_regions), or `curve` for the open curve drawn last", list.len())),
                    };
                    let sk = &self
                        .doc
                        .sketch(id)
                        .ok_or("the current sketch no longer exists")?
                        .sketch;
                    let regions = sk.regions();
                    let r = regions.get(index).ok_or("that region is gone")?;
                    // outwards is to the right of an outline that runs counter-clockwise
                    let e = if r.outer.signed_area() >= 0.0 { d } else { -d };
                    (r.outer.segments.clone(), true, !r.smooth.is_empty(), e)
                };
                let out = offset_chain(&segs, closed, e)?;
                let entities: Vec<Entity> = out.iter().map(seg_entity).collect();
                for en in &entities {
                    en.validate().map_err(|_| {
                        "the distance is too large: a piece of the curve shrinks to nothing".to_string()
                    })?;
                }
                let n = entities.len();
                let target = SketchTarget::Existing(id);
                // the offset outline is one shape (D168)
                let shapes = vec![rolidium_doc::rolidium_sketch::ShapeCopy {
                    smooth: vec![smooth; entities.len()],
                    pieces: entities,
                }];
                self.doc
                    .apply(Command::AddShapes { target, shapes })
                    .map_err(|e| e.to_string())?;
                let len: f64 = out.iter().map(Segment::length).sum();
                self.say(format!(
                    "offset: {} by {d} mm, {n} pieces, length {:.3} mm",
                    if closed { "the outline" } else { "the open curve" },
                    len
                ));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A body through sections with guide curves, round ends and a wall (0.5.0, D161): the skin of a fuselage or of a wing. The sections are rows of points, the same number in
//! each; the points of the same number belong together and make a line along the body. The method is the skinning of the textbooks on curves and surfaces: every section is a
//! closed cubic curve through its points, all with the same knots, and the surface through them is one surface.
//!
//! * **Guide curves** say where a line along the body runs (the back and the belly of a fuselage, seen from the side). Between the given sections more sections are worked out
//!   (every point by a cubic curve along the body) and moved so that the line of the guide lies on the guide; the points beside it move less, down to nothing at the next guide.
//! * **A round end**: sections that shrink like the end of an ellipsoid to a point at the given length before the first or after the last section.
//! * **A wall**: the same body made again from the sections moved inwards (or outwards) by the thickness and taken out: a skin as one body, open at flat ends.

use glam::{DVec2, DVec3};
use rolidium_kernel::{BooleanOp, Solid};

/// What a skin is made from.
pub struct SkinInput {
    /// 0, 1, 2: the sections are spread along x, y or z.
    pub axis: usize,
    /// Where each section lies along the axis and its points in the plane (axis x: Y and Z; axis y: X and Z; axis z: X and Y).
    pub sections: Vec<(f64, Vec<DVec2>)>,
    /// The guide curves, as points of the model.
    pub guides: Vec<Vec<DVec3>>,
    /// The length of the round end before the first section and after the last one.
    pub nose: Option<f64>,
    pub tail: Option<f64>,
    /// The thickness of the wall: positive inwards from the sections, negative outwards.
    pub wall: Option<f64>,
}

/// What was made.
pub struct SkinMade {
    pub solid: Solid,
    /// How many sections the surface goes through (the given ones and the ones worked out between them and in the round ends).
    pub stations: usize,
    /// For every guide: the line of points it leads (1 is the first point of a section), how far the given sections were from it at most, and how far the finished surface is
    /// from it at most (mm).
    pub guides: Vec<(usize, f64, f64)>,
}

/// A cubic curve through values at rising places (the natural spline of the textbooks: the second derivative is zero at the ends).
pub struct Cubic {
    x: Vec<f64>,
    y: Vec<f64>,
    m: Vec<f64>,
}

impl Cubic {
    pub fn new(x: &[f64], y: &[f64]) -> Cubic {
        let n = x.len();
        let mut m = vec![0.0; n];
        if n > 2 {
            // the three-diagonal system for the second derivatives
            let (mut c, mut d) = (vec![0.0; n], vec![0.0; n]);
            for i in 1..n - 1 {
                let (h0, h1) = (x[i] - x[i - 1], x[i + 1] - x[i]);
                let b = 2.0 * (h0 + h1) - h0 * c[i - 1];
                c[i] = h1 / b;
                d[i] = (6.0 * ((y[i + 1] - y[i]) / h1 - (y[i] - y[i - 1]) / h0) - h0 * d[i - 1]) / b;
            }
            for i in (1..n - 1).rev() {
                m[i] = d[i] - c[i] * m[i + 1];
            }
        }
        Cubic {
            x: x.to_vec(),
            y: y.to_vec(),
            m,
        }
    }

    pub fn at(&self, t: f64) -> f64 {
        let n = self.x.len();
        if n == 1 {
            return self.y[0];
        }
        let i = self.x.partition_point(|v| *v <= t).clamp(1, n - 1) - 1;
        let h = self.x[i + 1] - self.x[i];
        let (a, b) = ((self.x[i + 1] - t) / h, (t - self.x[i]) / h);
        a * self.y[i]
            + b * self.y[i + 1]
            + ((a * a * a - a) * self.m[i] + (b * b * b - b) * self.m[i + 1]) * h * h / 6.0
    }
}

fn to_model(axis: usize, at: f64, p: DVec2) -> DVec3 {
    match axis {
        0 => DVec3::new(at, p.x, p.y),
        1 => DVec3::new(p.x, at, p.y),
        _ => DVec3::new(p.x, p.y, at),
    }
}

fn to_plane(axis: usize, p: DVec3) -> (f64, DVec2) {
    match axis {
        0 => (p.x, DVec2::new(p.y, p.z)),
        1 => (p.y, DVec2::new(p.x, p.z)),
        _ => (p.z, DVec2::new(p.x, p.y)),
    }
}

/// A guide as two curves over the place along the axis.
struct Guide {
    from: f64,
    to: f64,
    u: Cubic,
    v: Cubic,
    /// The number of the point of a section that the guide leads.
    index: usize,
}

impl Guide {
    fn at(&self, s: f64) -> Option<DVec2> {
        (s >= self.from - 1e-9 && s <= self.to + 1e-9).then(|| DVec2::new(self.u.at(s), self.v.at(s)))
    }
}

/// The section moved towards the inside by `t` in its plane (a negative `t`: outwards).
fn inset(points: &[DVec2], t: f64) -> Vec<DVec2> {
    let n = points.len();
    let area: f64 = (0..n).map(|i| points[i].perp_dot(points[(i + 1) % n])).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    (0..n)
        .map(|i| {
            let d = (points[(i + 1) % n] - points[(i + n - 1) % n]).normalize_or_zero();
            // the left of the direction is the inside of an outline that runs counter-clockwise
            points[i] + DVec2::new(-d.y, d.x) * (t * sign)
        })
        .collect()
}

pub fn skin(input: &SkinInput) -> Result<SkinMade, String> {
    let axis = input.axis;
    let n = input.sections.len();
    if n < 2 {
        return Err("a loft needs at least two sections".into());
    }
    let per = input.sections[0].1.len();
    if per < 4 {
        return Err("a section needs at least four points".into());
    }
    if let Some(k) = input.sections.iter().position(|s| s.1.len() != per) {
        return Err(format!(
            "with guide curves, round ends or a wall every section needs the same number of points (the points of the same number belong together): section 1 has {per}, section {} has {}",
            k + 1,
            input.sections[k].1.len()
        ));
    }
    let ats: Vec<f64> = input.sections.iter().map(|s| s.0).collect();
    if ats.windows(2).any(|w| w[1] - w[0] < 1e-6) {
        return Err("the sections must be given in the order along the axis, each at a larger `at` than the one before".into());
    }
    // every line of points along the body, as two curves over the place along the axis
    let lines: Vec<(Cubic, Cubic)> = (0..per)
        .map(|i| {
            let u: Vec<f64> = input.sections.iter().map(|s| s.1[i].x).collect();
            let v: Vec<f64> = input.sections.iter().map(|s| s.1[i].y).collect();
            (Cubic::new(&ats, &u), Cubic::new(&ats, &v))
        })
        .collect();
    let section_at =
        |s: f64| -> Vec<DVec2> { lines.iter().map(|(u, v)| DVec2::new(u.at(s), v.at(s))).collect() };

    // the guides
    let mut guides: Vec<Guide> = Vec::new();
    let mut report: Vec<(usize, f64, f64)> = Vec::new();
    for (g, pts) in input.guides.iter().enumerate() {
        if pts.len() < 2 {
            return Err(format!("guide {} needs at least two points (x y z each)", g + 1));
        }
        let mut rows: Vec<(f64, DVec2)> = pts.iter().map(|p| to_plane(axis, *p)).collect();
        if rows[0].0 > rows[rows.len() - 1].0 {
            rows.reverse();
        }
        if rows.windows(2).any(|w| w[1].0 - w[0].0 < 1e-6) {
            return Err(format!("guide {} must run along the axis of the sections without turning back (each point further along than the one before)", g + 1));
        }
        let t: Vec<f64> = rows.iter().map(|r| r.0).collect();
        let (from, to) = (t[0], t[t.len() - 1]);
        let u = Cubic::new(&t, &rows.iter().map(|r| r.1.x).collect::<Vec<_>>());
        let v = Cubic::new(&t, &rows.iter().map(|r| r.1.y).collect::<Vec<_>>());
        // the point of the sections that the guide leads: the one nearest to it, added up over the sections it passes
        let inside: Vec<usize> = (0..n)
            .filter(|k| ats[*k] >= from - 1e-9 && ats[*k] <= to + 1e-9)
            .collect();
        if inside.is_empty() {
            return Err(format!(
                "guide {} passes none of the sections (it runs from {from} to {to} along the axis)",
                g + 1
            ));
        }
        let index = (0..per)
            .min_by(|a, b| {
                let far = |i: usize| -> f64 {
                    inside
                        .iter()
                        .map(|k| input.sections[*k].1[i].distance(DVec2::new(u.at(ats[*k]), v.at(ats[*k]))))
                        .sum()
                };
                far(*a).total_cmp(&far(*b))
            })
            .unwrap();
        if let Some(o) = guides.iter().position(|o| o.index == index) {
            return Err(format!("the guides {} and {} lead the same line of points (point {} of the sections): give each guide for another place of the outline", o + 1, g + 1, index + 1));
        }
        let off = inside
            .iter()
            .map(|k| input.sections[*k].1[index].distance(DVec2::new(u.at(ats[*k]), v.at(ats[*k]))))
            .fold(0.0, f64::max);
        report.push((index + 1, off, 0.0));
        guides.push(Guide {
            from,
            to,
            u,
            v,
            index,
        });
    }

    // a section at a place along the axis, moved onto the guides
    let guided = |s: f64| -> Vec<DVec2> {
        let mut pts = section_at(s);
        let mut active: Vec<(usize, DVec2)> = guides
            .iter()
            .filter_map(|g| g.at(s).map(|p| (g.index, p - pts[g.index])))
            .collect();
        if active.is_empty() {
            return pts;
        }
        active.sort_by_key(|a| a.0);
        let m = active.len();
        for (i, p) in pts.iter_mut().enumerate() {
            if m == 1 {
                *p += active[0].1;
                continue;
            }
            // between which two guides round the outline the point lies
            let b = active.iter().position(|a| a.0 > i).unwrap_or(0);
            let a = (b + m - 1) % m;
            let span = (active[b].0 + per - active[a].0) % per;
            let f = ((i + per - active[a].0) % per) as f64 / span.max(1) as f64;
            let w = 0.5 * (1.0 + (std::f64::consts::PI * f).cos());
            *p += active[a].1 * w + active[b].1 * (1.0 - w);
        }
        pts
    };

    // the places of the sections: the given ones and `between[k]` more between the sections k and k + 1
    let stations_for = |between: &[usize]| -> Vec<f64> {
        let mut stations: Vec<f64> = Vec::new();
        for k in 0..n {
            stations.push(ats[k]);
            if k + 1 < n {
                for j in 1..=between[k] {
                    stations.push(ats[k] + (ats[k + 1] - ats[k]) * j as f64 / (between[k] + 1) as f64);
                }
            }
        }
        stations
    };
    // (also without guides: the surface of the kernel through few sections swings out where the spacing or the curvature changes, a round end next to a long straight part;
    // the sections worked out between the given ones hold it to the curves through the given sections)
    let mut between: Vec<usize> = vec![3; n - 1];

    // the body through rows of sections, with its ends
    let make = |rows: &[(f64, Vec<DVec2>)],
                nose: Option<f64>,
                tail: Option<f64>,
                open_longer: bool|
     -> Result<(Solid, usize), String> {
        let mut all: Vec<Vec<DVec3>> = Vec::new();
        let centre = |r: &(f64, Vec<DVec2>)| r.1.iter().copied().sum::<DVec2>() / r.1.len() as f64;
        // the round end: sections that shrink like the end of an ellipsoid
        let cap = |r: &(f64, Vec<DVec2>), len: f64, dir: f64| -> (Vec<Vec<DVec3>>, DVec3) {
            let c = centre(r);
            // (evenly spread along the quarter of the ellipse)
            let rings = [15.0f64, 30.0, 45.0, 60.0, 75.0]
                .iter()
                .map(|deg| {
                    let (f, k) = deg.to_radians().sin_cos();
                    r.1.iter()
                        .map(|p| to_model(axis, r.0 + dir * f * len, c + (*p - c) * k))
                        .collect()
                })
                .collect();
            (rings, to_model(axis, r.0 + dir * len, c))
        };
        // a flat end of a part that is taken out reaches a little past the end, so that nothing of a skin is left there
        let longer = |a: &(f64, Vec<DVec2>), b: &(f64, Vec<DVec2>)| -> Vec<DVec3> {
            let d = (a.0 - b.0).signum() * 0.5;
            let k = d / (a.0 - b.0);
            a.1.iter()
                .zip(&b.1)
                .map(|(p, q)| to_model(axis, a.0 + d, *p + (*p - *q) * k))
                .collect()
        };
        let (first, last) = (&rows[0], &rows[rows.len() - 1]);
        let mut start_tip = None;
        if let Some(len) = nose {
            let (mut rings, tip) = cap(first, len, -1.0);
            rings.reverse();
            all.extend(rings);
            start_tip = Some(tip);
        } else if open_longer {
            all.push(longer(first, &rows[1]));
        }
        all.extend(
            rows.iter()
                .map(|r| r.1.iter().map(|p| to_model(axis, r.0, *p)).collect::<Vec<_>>()),
        );
        let mut end_tip = None;
        if let Some(len) = tail {
            let (rings, tip) = cap(last, len, 1.0);
            all.extend(rings);
            end_tip = Some(tip);
        } else if open_longer {
            all.push(longer(last, &rows[rows.len() - 2]));
        }
        let count = all.len();
        Solid::loft_points(&all, start_tip, end_tip)
            .map(|s| (s, count))
            .map_err(|e| e.to_string())
    };
    for (what, len) in [("nose", input.nose), ("tail", input.tail)] {
        if len.is_some_and(|l| !(l > 0.0 && l.is_finite())) {
            return Err(format!(
                "`{what}` (the length of the round end) must be a positive number"
            ));
        }
    }
    // The surface between two sections is the kernel's own smooth surface through them: where it leaves a guide by more than the tolerance, more sections are worked out
    // there (twice as many, at most four times), so that a hump of a guide between two given sections is followed too.
    const GUIDE_TOLERANCE: f64 = 0.25;
    let mut round = 0;
    let (solid, count) = loop {
        let stations = stations_for(&between);
        let rows: Vec<(f64, Vec<DVec2>)> = stations.iter().map(|s| (*s, guided(*s))).collect();
        let built: (Solid, usize) = match input.wall {
            None => make(&rows, input.nose, input.tail, false)?,
            Some(t) => {
                if t == 0.0 || !t.is_finite() {
                    return Err("the thickness of the wall must not be zero".into());
                }
                let moved: Vec<(f64, Vec<DVec2>)> = rows.iter().map(|r| (r.0, inset(&r.1, t))).collect();
                // a wall that is thicker than a section allows turns the moved section inside out
                for (r, m) in rows.iter().zip(&moved) {
                    let folded = (0..per)
                        .any(|i| (m.1[(i + 1) % per] - m.1[i]).dot(r.1[(i + 1) % per] - r.1[i]) <= 0.0);
                    if folded {
                        return Err(format!(
                        "the wall of {} mm is thicker than the section at {} allows: the moved outline would fold over itself",
                        t.abs(),
                        crate::spec::fmt_num((r.0 * 1000.0).round() / 1000.0)
                    ));
                    }
                }
                // the wall is between the given sections and the moved ones; the round end of the inner part is shorter by the thickness
                let (outer_rows, inner_rows) = if t > 0.0 { (&rows, &moved) } else { (&moved, &rows) };
                let a = t.abs();
                let ends = |len: Option<f64>, inner: bool| -> Result<Option<f64>, String> {
                    match len {
                        None => Ok(None),
                        Some(l) => {
                            // the given length is the one of the surface of the sections
                            let own = if (t > 0.0) == inner {
                                l - if inner { a } else { 0.0 }
                            } else {
                                l + if inner { 0.0 } else { a }
                            };
                            if own <= 1e-6 {
                                return Err(format!(
                                    "the round end of {l} mm is not longer than the wall of {a} mm"
                                ));
                            }
                            Ok(Some(own))
                        }
                    }
                };
                let (outer, count) = make(
                    outer_rows,
                    ends(input.nose, false)?,
                    ends(input.tail, false)?,
                    false,
                )?;
                let (inner, _) = make(inner_rows, ends(input.nose, true)?, ends(input.tail, true)?, true)
                    .map_err(|e| format!("the inner side of the wall could not be made (the wall may be thicker than the sections allow): {e}"))?;
                let r = outer
                    .boolean(&inner, BooleanOp::Cut)
                    .map_err(|e| format!("the inside could not be taken out: {e}"))?;
                (r.solid, count)
            }
        };
        let (solid, count) = built;
        // how far the finished surface is from each guide, and between which sections
        let mut worst = vec![0.0f64; n - 1];
        for (g, row) in guides.iter().zip(report.iter_mut()) {
            let (from, to) = (g.from.max(ats[0]), g.to.min(ats[n - 1]));
            // between the sections, where the surface is on its own: the middle and the quarters of every gap
            let places: Vec<f64> = stations
                .windows(2)
                .flat_map(|w| [0.25, 0.5, 0.75].map(|f| w[0] + (w[1] - w[0]) * f))
                .filter(|s| *s >= from && *s <= to)
                .collect();
            let pts: Vec<DVec3> = places
                .iter()
                .map(|s| to_model(axis, *s, DVec2::new(g.u.at(*s), g.v.at(*s))))
                .collect();
            let d = solid.surface_distances(&pts).map_err(|e| e.to_string())?;
            row.2 = d.iter().copied().fold(0.0, f64::max);
            for (s, d) in places.iter().zip(&d) {
                let k = ats.partition_point(|a| *a <= *s).clamp(1, n - 1) - 1;
                worst[k] = worst[k].max(*d);
            }
        }
        let far: Vec<usize> = (0..n - 1)
            .filter(|k| worst[*k] > GUIDE_TOLERANCE && between[*k] < 31)
            .collect();
        if far.is_empty() || round >= 4 {
            break (solid, count);
        }
        for k in far {
            between[k] = 2 * between[k] + 1;
        }
        round += 1;
    };
    Ok(SkinMade {
        solid,
        stations: count,
        guides: report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cubic_goes_through_its_values_and_is_a_line_for_values_on_a_line() {
        let x = [0.0, 1.0, 3.0, 4.0, 7.0];
        let y = [1.0, 2.0, 0.0, 5.0, 3.0];
        let c = Cubic::new(&x, &y);
        for (a, b) in x.iter().zip(&y) {
            assert!((c.at(*a) - b).abs() < 1e-12);
        }
        let line = Cubic::new(&x, &[2.0, 4.0, 8.0, 10.0, 16.0]);
        assert!((line.at(2.2) - 6.4).abs() < 1e-12 && (line.at(5.5) - 13.0).abs() < 1e-12);
        // smooth where the pieces meet: the slope from the left and from the right
        let h = 1e-6;
        let (l, r) = ((c.at(3.0) - c.at(3.0 - h)) / h, (c.at(3.0 + h) - c.at(3.0)) / h);
        assert!((l - r).abs() < 1e-4, "{l} {r}");
    }

    #[test]
    fn a_section_moved_inwards_is_smaller_by_the_distance_all_round() {
        let ring: Vec<DVec2> = (0..24)
            .map(|k| DVec2::from_angle(k as f64 * std::f64::consts::TAU / 24.0) * 10.0)
            .collect();
        for p in inset(&ring, 2.0) {
            assert!((p.length() - 8.0).abs() < 1e-9);
        }
        let back: Vec<DVec2> = ring.iter().rev().copied().collect();
        for p in inset(&back, -1.5) {
            assert!((p.length() - 11.5).abs() < 1e-9);
        }
    }
}

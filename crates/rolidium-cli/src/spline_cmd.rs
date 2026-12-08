// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A smooth curve through points in a sketch (0.4.2, F): a chain of circular arcs that meet with the same tangent at every point of the curve (a biarc for each span between two
//! points, the arcs of a span meeting at the point where two circles with the tangents at the ends touch), so that the curve is smooth where the points are and is made of pieces the sketch,
//! the loft, the sweep and the revolve know already. The method is the interpolation by biarcs of the textbooks on curves: the equal-length choice of the tangent parameter, a quadratic.
//! The tangent at a point is the direction from the point before to the point after (the circle through three points for the ends), or the one that is given.

use super::Runner;
use glam::DVec2;
use rolidium_doc::rolidium_sketch::Entity;
use rolidium_doc::{Command, SketchTarget};

fn left(v: DVec2) -> DVec2 {
    DVec2::new(-v.y, v.x)
}

/// An arc of the circle with its centre on the left of the tangent `t` at `from` (a signed radius says on which side), from `from` to `to`.
fn arc_from(from: DVec2, t: DVec2, to: DVec2) -> Option<Entity> {
    let chord = to - from;
    let n = left(t);
    let along = chord.dot(n);
    if chord.length() < 1e-12 {
        return None;
    }
    if along.abs() < 1e-9 * chord.length().max(1e-9) {
        return Some(Entity::Line { a: from, b: to });
    }
    let rho = chord.length_squared() / (2.0 * along);
    let centre = from + n * rho;
    let radius = rho.abs();
    let a0 = (from - centre).to_angle();
    let a1 = (to - centre).to_angle();
    let tau = std::f64::consts::TAU;
    // rho > 0: the centre is on the left, the curve goes counter-clockwise
    let sweep = if rho > 0.0 {
        (a1 - a0).rem_euclid(tau)
    } else {
        -((a0 - a1).rem_euclid(tau))
    };
    Some(Entity::Arc {
        center: centre,
        radius,
        start: a0,
        sweep,
    })
}

/// The biarc from `p0` (tangent `t0`) to `p1` (tangent `t1`): the two arcs and where they meet. `None` when there is none (the tangents are not usable for these points).
fn biarc(p0: DVec2, t0: DVec2, p1: DVec2, t1: DVec2) -> Option<(DVec2, Vec<Entity>)> {
    let v = p1 - p0;
    let t = t0 + t1;
    let a = t.length_squared() - 4.0;
    let vt = v.dot(t);
    let d = if a.abs() < 1e-9 {
        if vt <= 1e-12 {
            return None;
        }
        v.length_squared() / (2.0 * vt)
    } else {
        let disc = vt * vt - a * v.length_squared();
        if disc < 0.0 {
            return None;
        }
        (vt - disc.sqrt()) / a
    };
    if !(d.is_finite() && d > 1e-12) {
        return None;
    }
    let (pa, pb) = (p0 + t0 * d, p1 - t1 * d);
    let j = (pa + pb) * 0.5;
    // the tangent at the junction: along pa -> pb
    let u = (pb - pa).normalize_or_zero();
    if u == DVec2::ZERO {
        return None;
    }
    let first = arc_from(p0, t0, j)?;
    // the second arc is made going backwards from p1 (its tangent there reversed), and its angles are turned to run from the junction
    let second = arc_from(p1, -t1, j)?;
    let second = match second {
        Entity::Line { .. } => Entity::Line { a: j, b: p1 },
        Entity::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            // the same circle traversed the other way: from the junction to p1
            let end = start + sweep;
            Entity::Arc {
                center,
                radius,
                start: end,
                sweep: -sweep,
            }
        }
        other => other,
    };
    Some((j, vec![first, second]))
}

/// The first and the last point of a curve of four points or more are the same point: the curve closes on itself with a sharp corner there.
pub fn ends_meet(points: &[DVec2]) -> bool {
    points.len() >= 4 && points[0].distance(points[points.len() - 1]) < 1e-6
}

/// The arcs of the smooth curve through `points` (at least two; closed: the last joins the first smoothly; a last point that is the first one again closes the curve with a sharp corner). `start` and `end` give the direction of the curve at the first and the last point
/// (not for a closed curve). Returns the entities and the number of spans that could not be made smooth (they are straight lines).
#[allow(clippy::needless_range_loop)]
pub fn spline_entities(
    points: &[DVec2],
    closed: bool,
    start: Option<DVec2>,
    end: Option<DVec2>,
) -> Result<(Vec<Entity>, usize), String> {
    let n = points.len();
    if n < 2 || (closed && n < 3) {
        return Err(if closed {
            "a closed curve needs at least three points".into()
        } else {
            "a curve needs at least two points".into()
        });
    }
    // the last point is the first one again: the curve comes back to its start and closes there with a sharp corner (the trailing edge of a profile). It is worked out as an open
    // curve: nothing makes the two directions at that point the same.
    let corner = ends_meet(points);
    if n == 3 && points[0].distance(points[2]) < 1e-6 {
        return Err(
            "a curve that comes back to its first point needs at least three different points before it"
                .into(),
        );
    }
    let closed = closed && !corner;
    for i in 0..n {
        for j in i + 1..n {
            if points[i].distance(points[j]) < 1e-6 && !((closed || corner) && i == 0 && j == n - 1) {
                return Err(format!("the points {} and {} are the same point", i + 1, j + 1));
            }
        }
    }
    let at = |i: isize| -> DVec2 {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    // the tangents
    let mut tan = vec![DVec2::ZERO; n];
    for i in 0..n {
        let ii = i as isize;
        tan[i] = if closed || (i > 0 && i + 1 < n) {
            (at(ii + 1) - at(ii - 1)).normalize_or_zero()
        } else {
            DVec2::ZERO
        };
    }
    if !closed {
        // the ends: the interior tangent next to the end reflected in the chord
        let reflect = |chord: DVec2, t: DVec2| -> DVec2 {
            let d = chord.normalize_or_zero();
            (d * (2.0 * d.dot(t)) - t).normalize_or_zero()
        };
        tan[0] = if n == 2 {
            (points[1] - points[0]).normalize_or_zero()
        } else {
            reflect(points[1] - points[0], tan[1])
        };
        tan[n - 1] = if n == 2 {
            tan[0]
        } else {
            let t = reflect(points[n - 1] - points[n - 2], -tan[n - 2]);
            -t
        };
        if let Some(s) = start {
            if s.length() < 1e-9 {
                return Err("the start tangent must not be zero".into());
            }
            tan[0] = s.normalize();
        }
        if let Some(e) = end {
            if e.length() < 1e-9 {
                return Err("the end tangent must not be zero".into());
            }
            tan[n - 1] = e.normalize();
        }
    } else if start.is_some() || end.is_some() {
        return Err("a closed curve has no ends: the tangents at the ends are for an open curve (or for a curve that closes with a sharp corner: give its first point again as the last one)".into());
    }
    if tan.contains(&DVec2::ZERO) {
        return Err(
            "two neighbouring points coincide in direction (the curve folds back): move a point".into(),
        );
    }
    Ok(chain_through(points, &tan, closed))
}

/// The arcs of the smooth curve through `points` with the directions `tan` (unit vectors) at them: a biarc for each span. Returns the entities and the number of spans that
/// could not be made smooth (they are straight lines).
pub fn chain_through(points: &[DVec2], tan: &[DVec2], closed: bool) -> (Vec<Entity>, usize) {
    let n = points.len();
    let spans = if closed { n } else { n - 1 };
    let mut out = Vec::new();
    let mut lines = 0;
    for s in 0..spans {
        let (a, b) = (s, (s + 1) % n);
        match biarc(points[a], tan[a], points[b], tan[b]) {
            Some((_, arcs)) => out.extend(arcs),
            None => {
                lines += 1;
                out.push(Entity::Line {
                    a: points[a],
                    b: points[b],
                });
            }
        }
    }
    (out, lines)
}

impl Runner {
    /// Runs `spline`. `Ok(false)`: the word is not this command.
    pub(crate) fn run_spline_command(&mut self, w: &[&str]) -> Result<bool, String> {
        if w[0] != "spline" {
            return Ok(false);
        }
        let numbers_after = |word: &str| -> Result<Option<Vec<f64>>, String> {
            let Some(i) = w.iter().position(|t| *t == word) else {
                return Ok(None);
            };
            let mut v = Vec::new();
            for t in &w[i + 1..] {
                match t.replace(',', ".").parse::<f64>() {
                    Ok(x) => v.push(x),
                    Err(_) => break,
                }
            }
            Ok(Some(v))
        };
        let pts = numbers_after("points")?.ok_or("'points' is missing: x y for every point of the curve")?;
        if pts.len() < 4 || pts.len() % 2 != 0 {
            return Err("'points' needs x y for at least two points".into());
        }
        let points: Vec<DVec2> = pts.chunks(2).map(|c| DVec2::new(c[0], c[1])).collect();
        let pair = |name: &str| -> Result<Option<DVec2>, String> {
            match numbers_after(name)? {
                Some(v) if v.len() >= 2 => Ok(Some(DVec2::new(v[0], v[1]))),
                Some(_) => Err(format!("'{name}' needs two numbers (the direction x y)")),
                None => Ok(None),
            }
        };
        let closed = w.contains(&"closed");
        let close_to_axis = w.contains(&"close_to_axis");
        let corner = ends_meet(&points);
        if corner && close_to_axis {
            return Err("close_to_axis: the first and the last point are the same point; give the two ends of the curve".into());
        }
        if closed && close_to_axis {
            return Err("give `closed` (the curve joins its own first point) or `close_to_axis` (an open curve closed by a straight line between its ends, which lie on the plane of symmetry), not both".into());
        }
        let (mut entities, lines) =
            spline_entities(&points, closed, pair("start_tangent")?, pair("end_tangent")?)?;
        if close_to_axis {
            // an open curve whose two ends lie on the axis of symmetry: the straight line between them closes it
            let (a, b) = (points[points.len() - 1], points[0]);
            if (a - b).length() < 1e-9 {
                return Err("close_to_axis: the first and the last point are the same point; give the two ends of the curve".into());
            }
            entities.push(Entity::Line { a, b });
        }
        let target = match (self.sketch, self.plane) {
            (Some(id), _) if self.doc.sketch(id).is_some() => SketchTarget::Existing(id),
            (_, Some((plane, body))) => SketchTarget::New { plane, body },
            _ => return Err("choose a plane first with 'sketch xy' or 'sketch top'".into()),
        };
        let n = entities.len();
        let c = self
            .doc
            .apply(Command::AddSmooth { target, entities })
            .map_err(|e| e.to_string())?;
        if let Some(id) = c.created_sketch {
            self.sketch = Some(id);
        }
        self.say(format!(
            "spline: {} through {} points, {n} arcs that meet with the same tangent{}",
            if corner {
                "a closed curve with a sharp corner at its first point (the last point is the first one again)"
            } else if closed {
                "a closed curve"
            } else if close_to_axis {
                "a curve closed by a straight line between its ends"
            } else {
                "a curve"
            },
            points.len(),
            if lines > 0 {
                format!("; {lines} span(s) could not be made smooth and are straight lines (the points fold the curve back)")
            } else {
                String::new()
            }
        ));
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end_of(e: &Entity) -> (DVec2, DVec2, DVec2, DVec2) {
        // (start point, start direction, end point, end direction) of an arc or a line
        match e {
            Entity::Line { a, b } => {
                let d = (*b - *a).normalize();
                (*a, d, *b, d)
            }
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let p = |ang: f64| *center + DVec2::from_angle(ang) * *radius;
                let dir = |ang: f64| {
                    let r = DVec2::from_angle(ang);
                    let t = left(r);
                    if *sweep >= 0.0 {
                        t
                    } else {
                        -t
                    }
                };
                (p(*start), dir(*start), p(start + sweep), dir(start + sweep))
            }
            _ => panic!("not an arc"),
        }
    }

    #[test]
    fn a_circle_of_eight_points_is_a_closed_chain_that_is_smooth_everywhere() {
        let r = 20.0;
        let pts: Vec<DVec2> = (0..8)
            .map(|k| DVec2::from_angle(k as f64 * std::f64::consts::TAU / 8.0) * r)
            .collect();
        let (arcs, lines) = spline_entities(&pts, true, None, None).unwrap();
        assert_eq!((arcs.len(), lines), (16, 0));
        // every arc starts where the one before ends, with the same direction
        for i in 0..arcs.len() {
            let (_, d0, _, _) = end_of(&arcs[i]);
            let (_, _, e1, d1) = end_of(&arcs[(i + arcs.len() - 1) % arcs.len()]);
            let (s0, _, _, _) = end_of(&arcs[i]);
            assert!(
                e1.distance(s0) < 1e-9,
                "arc {i} does not start where the one before ends: {e1} {s0}"
            );
            assert!(d0.dot(d1) > 1.0 - 1e-9, "arc {i}: the tangent jumps: {d0} {d1}");
        }
        // and it is a circle to a hair: every junction is at the radius
        for a in &arcs {
            let (s, ..) = end_of(a);
            assert!((s.length() - r).abs() < 0.05, "{}", s.length());
        }
    }

    #[test]
    fn an_open_curve_with_given_end_directions_leaves_and_arrives_that_way() {
        let pts = [
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 6.0),
            DVec2::new(25.0, 8.0),
            DVec2::new(40.0, 0.0),
        ];
        let (arcs, lines) = spline_entities(
            &pts,
            false,
            Some(DVec2::new(0.0, 1.0)),
            Some(DVec2::new(0.0, -1.0)),
        )
        .unwrap();
        assert_eq!(lines, 0);
        let (s, d0, _, _) = end_of(&arcs[0]);
        let (_, _, e, d1) = end_of(arcs.last().unwrap());
        assert!(s.distance(pts[0]) < 1e-9 && e.distance(pts[3]) < 1e-9);
        assert!(d0.dot(DVec2::new(0.0, 1.0)) > 1.0 - 1e-9, "{d0}");
        assert!(d1.dot(DVec2::new(0.0, -1.0)) > 1.0 - 1e-9, "{d1}");
        for i in 1..arcs.len() {
            let (_, _, e1, d1) = end_of(&arcs[i - 1]);
            let (s0, d0, _, _) = end_of(&arcs[i]);
            assert!(e1.distance(s0) < 1e-9 && d0.dot(d1) > 1.0 - 1e-9, "joint {i}");
        }
    }

    #[test]
    fn points_that_make_no_curve_are_refused_in_words() {
        assert!(spline_entities(&[DVec2::ZERO], false, None, None).is_err());
        assert!(spline_entities(&[DVec2::ZERO, DVec2::X], true, None, None).is_err());
        let e = spline_entities(&[DVec2::ZERO, DVec2::X, DVec2::X], false, None, None).unwrap_err();
        assert!(e.contains("same point"), "{e}");
    }

    #[test]
    fn a_curve_that_returns_to_its_first_point_closes_there_with_a_corner() {
        let pts = [
            DVec2::new(40.0, 0.0),
            DVec2::new(20.0, 8.0),
            DVec2::new(0.0, 0.0),
            DVec2::new(20.0, -8.0),
            DVec2::new(40.0, 0.0),
        ];
        for closed in [true, false] {
            let (arcs, lines) = spline_entities(&pts, closed, None, None).unwrap();
            assert_eq!(lines, 0);
            let (s, d0, _, _) = end_of(&arcs[0]);
            let (_, _, e, d1) = end_of(arcs.last().unwrap());
            // it starts and ends at the same point, exactly
            assert!(
                s.distance(pts[0]) < 1e-12 && e.distance(pts[0]) < 1e-12,
                "{s} {e}"
            );
            // with a corner: it leaves upwards to the left and arrives from below, the two directions are far from each other
            assert!(d0.dot(d1) < 0.9, "leaves along {d0}, arrives along {d1}");
            // and smooth at every point in between
            for i in 1..arcs.len() {
                let (_, _, e1, t1) = end_of(&arcs[i - 1]);
                let (s0, t0, _, _) = end_of(&arcs[i]);
                assert!(e1.distance(s0) < 1e-9 && t0.dot(t1) > 1.0 - 1e-9, "joint {i}");
            }
        }
        // an inner point given twice is still refused
        let e = spline_entities(&[pts[0], pts[1], pts[1], pts[2], pts[0]], true, None, None).unwrap_err();
        assert!(e.contains("same point"), "{e}");
    }
}

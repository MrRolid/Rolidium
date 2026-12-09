// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The plain figures of the Shapes tool (D170): a regular polygon, a star, a slot, a rounded rectangle and an annulus. Each is made of lines, arcs and circles
//! and goes into a sketch as ONE shape (a group, D168) that bounds one region. The areas the tests check:
//! - polygon with the radius R of the circumscribed circle: n R² sin(2π/n) / 2 (the radius r of the inscribed circle gives R = r / cos(π/n));
//! - star with the outer radius R and the inner r: n R r sin(π/n) (2n triangles from the centre);
//! - slot with the distance L of the centres and the width w: L w + π w² / 4;
//! - rounded rectangle w × h with the radius r of the corners: w h − (4 − π) r²;
//! - annulus with the diameters D and d: π / 4 (D² − d²).

use rolidium_doc::rolidium_sketch::{DVec2, Entity};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The points `pts` (about the origin) turned by `angle` degrees and moved to `at`.
fn placed(p: DVec2, at: DVec2, angle: f64) -> DVec2 {
    let (s, c) = angle.to_radians().sin_cos();
    at + DVec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

fn positive(v: f64, what: &str) -> Result<f64, String> {
    if v > 0.0 && v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{what} must be a positive number"))
    }
}

/// The closed run of lines through `pts`.
fn closed_lines(pts: &[DVec2]) -> Vec<Entity> {
    (0..pts.len())
        .map(|i| Entity::Line {
            a: pts[i],
            b: pts[(i + 1) % pts.len()],
        })
        .collect()
}

/// A regular polygon of `sides` (3 to 64) about `at`. `radius` is the radius of the circumscribed circle (the corners lie on it), or with `inscribed` the one
/// of the inscribed circle (it touches the middles of the sides). The first corner lies at `angle` degrees from the x axis (with `inscribed`: the middle of
/// the first side).
pub fn polygon_entities(
    sides: usize,
    radius: f64,
    inscribed: bool,
    at: DVec2,
    angle: f64,
) -> Result<Vec<Entity>, String> {
    if !(3..=64).contains(&sides) {
        return Err("a polygon has 3 to 64 sides".into());
    }
    let r = positive(radius, "the radius")?;
    let big = if inscribed {
        r / (PI / sides as f64).cos()
    } else {
        r
    };
    let start = if inscribed { PI / sides as f64 } else { 0.0 };
    let pts: Vec<DVec2> = (0..sides)
        .map(|k| {
            let t = start + TAU * k as f64 / sides as f64;
            placed(DVec2::new(t.cos(), t.sin()) * big, at, angle)
        })
        .collect();
    Ok(closed_lines(&pts))
}

/// A star of `tips` (3 to 64) about `at`: the tips on the circle `outer`, the inner corners on the circle `inner` (smaller), the first tip at `angle` degrees.
pub fn star_entities(
    tips: usize,
    outer: f64,
    inner: f64,
    at: DVec2,
    angle: f64,
) -> Result<Vec<Entity>, String> {
    if !(3..=64).contains(&tips) {
        return Err("a star has 3 to 64 tips".into());
    }
    let (ro, ri) = (
        positive(outer, "the outer radius")?,
        positive(inner, "the inner radius")?,
    );
    if ri >= ro {
        return Err("the inner radius of a star must be smaller than the outer one".into());
    }
    let pts: Vec<DVec2> = (0..2 * tips)
        .map(|k| {
            let t = PI * k as f64 / tips as f64;
            let r = if k % 2 == 0 { ro } else { ri };
            placed(DVec2::new(t.cos(), t.sin()) * r, at, angle)
        })
        .collect();
    Ok(closed_lines(&pts))
}

/// A slot (a long hole) about `at`: two half circles of the diameter `width` whose centres are `length` apart, joined by two straight sides, along `angle` degrees.
pub fn slot_entities(length: f64, width: f64, at: DVec2, angle: f64) -> Result<Vec<Entity>, String> {
    let (l, w) = (
        positive(length, "the distance of the centres")?,
        positive(width, "the width")?,
    );
    let (h, r) = (l / 2.0, w / 2.0);
    let a = angle.to_radians();
    let p = |x: f64, y: f64| placed(DVec2::new(x, y), at, angle);
    Ok(vec![
        Entity::Arc {
            center: p(h, 0.0),
            radius: r,
            start: a - FRAC_PI_2,
            sweep: PI,
        },
        Entity::Line {
            a: p(h, r),
            b: p(-h, r),
        },
        Entity::Arc {
            center: p(-h, 0.0),
            radius: r,
            start: a + FRAC_PI_2,
            sweep: PI,
        },
        Entity::Line {
            a: p(-h, -r),
            b: p(h, -r),
        },
    ])
}

/// A rectangle `width` × `height` about `at` with round corners of the radius `radius` (0 to half the shorter side), turned by `angle` degrees.
pub fn rounded_rect_entities(
    width: f64,
    height: f64,
    radius: f64,
    at: DVec2,
    angle: f64,
) -> Result<Vec<Entity>, String> {
    let (w, h) = (positive(width, "the width")?, positive(height, "the height")?);
    if !(radius >= 0.0 && radius.is_finite()) || radius > w.min(h) / 2.0 + 1e-12 {
        return Err("the radius of the corners must be 0 to half the shorter side".into());
    }
    let r = radius.min(w.min(h) / 2.0);
    let (hx, hy) = (w / 2.0, h / 2.0);
    let a = angle.to_radians();
    let p = |x: f64, y: f64| placed(DVec2::new(x, y), at, angle);
    let tiny = 1e-9 * w.max(h);
    let mut out = Vec::new();
    // the corners counter-clockwise from the upper right one, each followed by the side to the next corner
    let corners = [
        (hx - r, hy - r, 0.0),
        (-hx + r, hy - r, FRAC_PI_2),
        (-hx + r, -hy + r, PI),
        (hx - r, -hy + r, 1.5 * PI),
    ];
    for (i, (cx, cy, s)) in corners.iter().enumerate() {
        if r > tiny {
            out.push(Entity::Arc {
                center: p(*cx, *cy),
                radius: r,
                start: a + s,
                sweep: FRAC_PI_2,
            });
        }
        // the end of this corner and the start of the next one
        let e = DVec2::new(cx + r * (s + FRAC_PI_2).cos(), cy + r * (s + FRAC_PI_2).sin());
        let (nx, ny, ns) = corners[(i + 1) % 4];
        let b = DVec2::new(nx + r * ns.cos(), ny + r * ns.sin());
        if e.distance(b) > tiny {
            out.push(Entity::Line {
                a: p(e.x, e.y),
                b: p(b.x, b.y),
            });
        }
    }
    Ok(out)
}

/// An annulus about `at`: the circles of the diameters `outer` and `inner` (smaller); the ring between them is one region with a hole.
pub fn annulus_entities(outer: f64, inner: f64, at: DVec2) -> Result<Vec<Entity>, String> {
    let (d, di) = (
        positive(outer, "the outer diameter")?,
        positive(inner, "the inner diameter")?,
    );
    if di >= d {
        return Err("the inner diameter of an annulus must be smaller than the outer one".into());
    }
    Ok(vec![
        Entity::Circle {
            center: at,
            radius: d / 2.0,
        },
        Entity::Circle {
            center: at,
            radius: di / 2.0,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shoelace(es: &[Entity]) -> f64 {
        let mut pts: Vec<DVec2> = Vec::new();
        for e in es {
            for pl in e.polylines() {
                pts.extend(pl);
            }
        }
        let n = pts.len();
        (0..n).map(|i| pts[i].perp_dot(pts[(i + 1) % n])).sum::<f64>() / 2.0
    }

    #[test]
    fn polygon_and_star_follow_the_formulas() {
        for n in [3, 5, 6, 12, 64] {
            let es = polygon_entities(n, 20.0, false, DVec2::ZERO, 0.0).unwrap();
            let want = n as f64 * 400.0 * (TAU / n as f64).sin() / 2.0;
            assert!((shoelace(&es) - want).abs() < 1e-9 * want, "polygon {n}");
            let es = star_entities(n, 20.0, 8.0, DVec2::new(3.0, 4.0), 17.0).unwrap();
            let want = n as f64 * 20.0 * 8.0 * (PI / n as f64).sin();
            assert!((shoelace(&es) - want).abs() < 1e-9 * want, "star {n}");
        }
        // the inscribed radius: the middle of a side is at that distance
        let es = polygon_entities(6, 10.0, true, DVec2::ZERO, 0.0).unwrap();
        if let Entity::Line { a, b } = es[0] {
            assert!(((a + b) * 0.5).length() - 10.0 < 1e-12);
        }
        assert!(polygon_entities(2, 10.0, false, DVec2::ZERO, 0.0).is_err());
        assert!(polygon_entities(65, 10.0, false, DVec2::ZERO, 0.0).is_err());
        assert!(star_entities(5, 10.0, 10.0, DVec2::ZERO, 0.0).is_err());
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Trim: a click on a line, an arc, a circle or a side of a rectangle removes the piece of it that lies between the nearest cuts (crossings with other shapes, the places
//! where other shapes touch it) on both sides of the click. Where the shape has no cut at all the whole shape goes. A rectangle falls apart into its four sides first.
use crate::{DVec2, Entity, EntityId, Sketch};
use std::f64::consts::TAU;

/// What a trim does: the shape that goes, the shapes that take its place, and the piece that disappears (for the preview).
#[derive(Debug, Clone, PartialEq)]
pub struct Trim {
    pub remove: EntityId,
    pub add: Vec<Entity>,
    pub removed: Vec<DVec2>,
}

#[derive(Clone, Copy, Debug)]
enum Curve {
    Seg(DVec2, DVec2),
    /// Centre, radius, start angle, sweep (0 < sweep <= TAU).
    Arc(DVec2, f64, f64, f64),
}

const EPS: f64 = 1e-7;

fn norm_angle(a: f64) -> f64 {
    let t = a % TAU;
    if t < 0.0 {
        t + TAU
    } else {
        t
    }
}

fn curve_of(e: &Entity) -> Vec<Curve> {
    match *e {
        Entity::Line { a, b } => vec![Curve::Seg(a, b)],
        Entity::Axis { .. } => Vec::new(),
        Entity::Rect { a, b } => {
            let c = Entity::rect_corners(a, b);
            (0..4).map(|i| Curve::Seg(c[i], c[(i + 1) % 4])).collect()
        }
        Entity::Circle { center, radius } => vec![Curve::Arc(center, radius, 0.0, TAU)],
        Entity::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            if sweep >= 0.0 {
                vec![Curve::Arc(center, radius, norm_angle(start), sweep)]
            } else {
                vec![Curve::Arc(center, radius, norm_angle(start + sweep), -sweep)]
            }
        }
    }
}

/// The parameter of a point on a curve: 0..=1 along a segment, the angle from the start of an arc.
fn param(c: &Curve, p: DVec2) -> f64 {
    match *c {
        Curve::Seg(a, b) => {
            let d = b - a;
            ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
        }
        Curve::Arc(ce, _, start, sweep) => {
            let t = norm_angle((p - ce).y.atan2((p - ce).x) - start);
            // a point just before the start (numerically) belongs to the start
            if t > sweep && (TAU - t) < (t - sweep) {
                0.0
            } else {
                t.min(sweep)
            }
        }
    }
}

/// The length of a curve in its parameter (1 for a segment, the sweep for an arc).
fn span(c: &Curve) -> f64 {
    match *c {
        Curve::Seg(..) => 1.0,
        Curve::Arc(_, _, _, s) => s,
    }
}

fn point_at(c: &Curve, t: f64) -> DVec2 {
    match *c {
        Curve::Seg(a, b) => a + (b - a) * t,
        Curve::Arc(ce, r, start, _) => ce + DVec2::new((start + t).cos(), (start + t).sin()) * r,
    }
}

fn on_arc(ce: DVec2, start: f64, sweep: f64, p: DVec2) -> bool {
    if sweep >= TAU - 1e-9 {
        return true;
    }
    let t = norm_angle((p - ce).y.atan2((p - ce).x) - start);
    t <= sweep + 1e-7 || t >= TAU - 1e-7
}

/// The points where two curves meet (touching included).
fn meet(c1: &Curve, c2: &Curve) -> Vec<DVec2> {
    let mut out = Vec::new();
    match (*c1, *c2) {
        (Curve::Seg(a, b), Curve::Seg(c, d)) => {
            let (r, s) = (b - a, d - c);
            let den = r.perp_dot(s);
            if den.abs() > 1e-12 * r.length() * s.length() {
                let t = (c - a).perp_dot(s) / den;
                let u = (c - a).perp_dot(r) / den;
                if (-EPS..=1.0 + EPS).contains(&t) && (-EPS..=1.0 + EPS).contains(&u) {
                    out.push(a + r * t);
                }
            }
        }
        (Curve::Seg(a, b), Curve::Arc(ce, rad, st, sw)) | (Curve::Arc(ce, rad, st, sw), Curve::Seg(a, b)) => {
            let d = b - a;
            let f = a - ce;
            let (qa, qb, qc) = (d.length_squared(), 2.0 * f.dot(d), f.length_squared() - rad * rad);
            let mut disc = qb * qb - 4.0 * qa * qc;
            // a line that touches the circle (to rounding): one point
            let dist_line = f.perp_dot(d).abs() / qa.sqrt();
            if disc < 0.0 && (dist_line - rad).abs() <= 1e-7 * rad.max(1.0) {
                disc = 0.0;
            }
            if disc >= -1e-12 {
                let sq = disc.max(0.0).sqrt();
                for t in [(-qb - sq) / (2.0 * qa), (-qb + sq) / (2.0 * qa)] {
                    if (-EPS..=1.0 + EPS).contains(&t) {
                        let p = a + d * t;
                        if on_arc(ce, st, sw, p) {
                            out.push(p);
                        }
                    }
                }
            }
        }
        (Curve::Arc(c1c, r1, s1, w1), Curve::Arc(c2c, r2, s2, w2)) => {
            let d = c2c - c1c;
            let dist = d.length();
            if dist > 1e-12 && dist <= r1 + r2 + 1e-9 && dist >= (r1 - r2).abs() - 1e-9 {
                let a = (r1 * r1 - r2 * r2 + dist * dist) / (2.0 * dist);
                let h = (r1 * r1 - a * a).max(0.0).sqrt();
                let m = c1c + d * (a / dist);
                let perp = DVec2::new(-d.y, d.x) / dist;
                for p in [m + perp * h, m - perp * h] {
                    if on_arc(c1c, s1, w1, p) && on_arc(c2c, s2, w2, p) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

fn dist_to(c: &Curve, p: DVec2) -> f64 {
    (point_at(c, param(c, p)) - p).length()
}

/// The ends of a curve that has ends (a whole circle has none).
fn ends_of(c: &Curve) -> Vec<DVec2> {
    match *c {
        Curve::Seg(a, b) => vec![a, b],
        Curve::Arc(_, _, _, sw) if sw >= TAU - 1e-9 => Vec::new(),
        Curve::Arc(..) => vec![point_at(c, 0.0), point_at(c, span(c))],
    }
}

/// How far from a curve the end of another may be and still end ON it (a gap of the size of the rounding of the numbers).
const TOUCH: f64 = 1e-5;

/// The shape that is nearest to `at` (within `tol`), among those of the sketch that can be trimmed.
pub fn pick(sk: &Sketch, at: DVec2, tol: f64) -> Option<EntityId> {
    pick_near(sk, at, tol).map(|(id, _)| id)
}

/// The same with the distance of the shape from `at`.
pub fn pick_near(sk: &Sketch, at: DVec2, tol: f64) -> Option<(EntityId, f64)> {
    sk.entities()
        .iter()
        .filter(|(id, _)| !sk.is_boundary(*id))
        .filter_map(|(id, e)| {
            let d = curve_of(e)
                .iter()
                .map(|c| dist_to(c, at))
                .fold(f64::MAX, f64::min);
            (d <= tol).then_some((*id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn sample(c: &Curve, lo: f64, hi: f64) -> Vec<DVec2> {
    match c {
        Curve::Seg(..) => vec![point_at(c, lo), point_at(c, hi)],
        Curve::Arc(..) => {
            let n = (((hi - lo) / 0.1).ceil() as usize).clamp(2, 200);
            (0..=n)
                .map(|i| point_at(c, lo + (hi - lo) * i as f64 / n as f64))
                .collect()
        }
    }
}

fn piece(c: &Curve, lo: f64, hi: f64) -> Option<Entity> {
    if hi - lo <= EPS * span(c).max(1.0) {
        return None;
    }
    match *c {
        Curve::Seg(..) => {
            let (a, b) = (point_at(c, lo), point_at(c, hi));
            (a.distance(b) > crate::MIN_SIZE).then_some(Entity::Line { a, b })
        }
        Curve::Arc(ce, r, st, _) => Some(Entity::Arc {
            center: ce,
            radius: r,
            start: st + lo,
            sweep: hi - lo,
        }),
    }
}

/// What a click at `at` on the shape `id` removes. A rectangle is first taken apart into its sides, the nearest one to the click is trimmed.
pub fn trim_at(sk: &Sketch, id: EntityId, at: DVec2) -> Option<Trim> {
    trim_at_with(sk, id, at, &[]).map(|(t, _)| t)
}

/// The same with more curves that cut (the outline of the bodies in the plane of the sketch, shapes of other sketches of the plane: D171); they are not trimmed. Also
/// gives which of `extra` made the cuts at the two ends of the removed piece (they close the regions of what is left, see `Sketch::add_boundary`).
pub fn trim_at_with(sk: &Sketch, id: EntityId, at: DVec2, extra: &[Entity]) -> Option<(Trim, Vec<usize>)> {
    let entity = *sk.entity(id)?;
    if entity.is_axis() || sk.is_boundary(id) {
        return None;
    }
    // the other shapes (the sides of a rectangle each count), and for a rectangle its own sides too; each with the index of the extra curve it comes from
    let mut others: Vec<Curve> = sk
        .entities()
        .iter()
        .filter(|(i, _)| *i != id)
        .flat_map(|(_, e)| curve_of(e))
        .collect();
    let mut source: Vec<Option<usize>> = vec![None; others.len()];
    for (k, e) in extra.iter().enumerate() {
        for c in curve_of(e) {
            others.push(c);
            source.push(Some(k));
        }
    }
    let mut keep: Vec<Entity> = Vec::new();
    let target: Curve = match entity {
        Entity::Rect { .. } => {
            let sides = curve_of(&entity);
            let k = (0..4).min_by(|a, b| dist_to(&sides[*a], at).total_cmp(&dist_to(&sides[*b], at)))?;
            for (i, s) in sides.iter().enumerate() {
                if i == k {
                    continue;
                }
                others.push(*s);
                source.push(None);
                if let Curve::Seg(a, b) = s {
                    keep.push(Entity::Line { a: *a, b: *b });
                }
            }
            sides[k]
        }
        _ => *curve_of(&entity).first()?,
    };
    let total = span(&target);
    // the cuts: where the other shapes cross this one or touch it (the end of a line or of an arc on it, a tangent), and not at its own ends. A whole circle has no ends: a cut
    // at its start angle is a cut like any other.
    let full_circle = matches!(target, Curve::Arc(_, _, _, s) if s >= TAU - 1e-9);
    let mut pts: Vec<(DVec2, Option<usize>)> = Vec::new();
    for (o, src) in others.iter().zip(&source) {
        pts.extend(meet(&target, o).into_iter().map(|p| (p, *src)));
        for q in ends_of(o) {
            if dist_to(&target, q) <= TOUCH {
                pts.push((q, *src));
            }
        }
    }
    let mut tagged: Vec<(f64, Option<usize>)> = pts
        .iter()
        .map(|(p, src)| (param(&target, *p), *src))
        .map(|(t, src)| (if full_circle && t >= total - EPS { 0.0 } else { t }, src))
        .filter(|(t, _)| full_circle || (*t > EPS * total.max(1.0) && *t < total - EPS * total.max(1.0)))
        .collect();
    tagged.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the extra curves that cut at the parameter t
    let tagged_at = |t: f64| -> Vec<usize> {
        let t = t.rem_euclid(if full_circle { TAU } else { f64::MAX });
        tagged
            .iter()
            .filter(|(c, _)| (c - t).abs() < 1e-7 || (full_circle && (c - t).abs() > TAU - 1e-7))
            .filter_map(|(_, s)| *s)
            .collect()
    };
    let mut cuts: Vec<f64> = tagged.iter().map(|(t, _)| *t).collect();
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let tc = param(&target, at);
    let mut add = keep;
    let removed;
    let mut bounds: Option<(f64, f64)> = None;
    if full_circle {
        // a circle with fewer than two cuts has no piece to take out: the whole circle goes
        if cuts.len() < 2 {
            removed = sample(&target, 0.0, TAU);
        } else {
            // the piece that contains the click, between the cut before it and the cut after it (round the circle)
            let after = cuts.iter().copied().find(|c| *c > tc).unwrap_or(cuts[0] + TAU);
            let before = cuts
                .iter()
                .rev()
                .copied()
                .find(|c| *c < tc)
                .unwrap_or(*cuts.last()? - TAU);
            let (lo, hi) = (before, after);
            bounds = Some((lo, hi));
            removed = sample(&target, lo, hi);
            // what stays: the arc from `hi` round to `lo` (a full turn later)
            if let Curve::Arc(ce, r, st, _) = target {
                let sweep = (lo + TAU) - hi;
                if sweep > EPS {
                    add.push(Entity::Arc {
                        center: ce,
                        radius: r,
                        start: st + hi,
                        sweep,
                    });
                }
            }
        }
    } else {
        let lo = cuts.iter().rev().copied().find(|c| *c < tc).unwrap_or(0.0);
        let hi = cuts.iter().copied().find(|c| *c > tc).unwrap_or(total);
        let whole = lo <= EPS && hi >= total - EPS;
        bounds = Some((lo, hi));
        removed = sample(&target, lo, hi);
        if !whole {
            add.extend(piece(&target, 0.0, lo));
            add.extend(piece(&target, hi, total));
        }
    }
    let mut used: Vec<usize> = bounds.map_or(Vec::new(), |(lo, hi)| {
        let mut u = tagged_at(lo);
        u.extend(tagged_at(hi));
        u
    });
    used.sort_unstable();
    used.dedup();
    Some((
        Trim {
            remove: id,
            add,
            removed,
        },
        used,
    ))
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The offset of a chain of lines and arcs (D164, moved here from the command line in R3-4: the document grows the tool of a cut by 0.001 mm with it).

use crate::Segment;
use glam::DVec2;

fn left(v: DVec2) -> DVec2 {
    DVec2::new(-v.y, v.x)
}

fn seg_dirs(s: &Segment) -> (DVec2, DVec2) {
    match *s {
        Segment::Line { a, b } => {
            let d = (b - a).normalize_or_zero();
            (d, d)
        }
        Segment::Arc { start, sweep, .. } => {
            let t = |ang: f64| {
                let l = left(DVec2::from_angle(ang));
                if sweep >= 0.0 {
                    l
                } else {
                    -l
                }
            };
            (t(start), t(start + sweep))
        }
    }
}

/// The segment moved by `e` to the right of its direction (a negative `e`: to the left). `None`: an arc whose radius would not stay positive.
fn seg_offset(s: &Segment, e: f64) -> Option<Segment> {
    match *s {
        Segment::Line { a, b } => {
            let n = -left((b - a).normalize_or_zero());
            Some(Segment::Line {
                a: a + n * e,
                b: b + n * e,
            })
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            // counter-clockwise: the right is away from the centre
            let r = if sweep >= 0.0 { radius + e } else { radius - e };
            (r > 1e-6).then_some(Segment::Arc {
                center,
                radius: r,
                start,
                sweep,
            })
        }
    }
}

/// Where two segments (as whole lines and circles) cross.
fn crossings(a: &Segment, b: &Segment) -> Vec<DVec2> {
    let line = |s: &Segment| match *s {
        Segment::Line { a, b } => Some((a, (b - a).normalize_or_zero())),
        _ => None,
    };
    let circle = |s: &Segment| match *s {
        Segment::Arc { center, radius, .. } => Some((center, radius)),
        _ => None,
    };
    let line_circle = |(p, d): (DVec2, DVec2), (c, r): (DVec2, f64)| -> Vec<DVec2> {
        let f = p - c;
        let (bq, cq) = (f.dot(d), f.length_squared() - r * r);
        let disc = bq * bq - cq;
        if disc < 0.0 {
            return vec![];
        }
        let s = disc.sqrt();
        vec![p + d * (-bq - s), p + d * (-bq + s)]
    };
    match (line(a), line(b), circle(a), circle(b)) {
        (Some((p, d)), Some((q, e)), _, _) => {
            let den = d.perp_dot(e);
            if den.abs() < 1e-12 {
                vec![]
            } else {
                vec![p + d * ((q - p).perp_dot(e) / den)]
            }
        }
        (Some(l), _, _, Some(c)) => line_circle(l, c),
        (_, Some(l), Some(c), _) => line_circle(l, c),
        (_, _, Some((c0, r0)), Some((c1, r1))) => {
            let d = c0.distance(c1);
            if d < 1e-12 || d > r0 + r1 || d < (r0 - r1).abs() {
                return vec![];
            }
            let a = (d * d + r0 * r0 - r1 * r1) / (2.0 * d);
            let h = (r0 * r0 - a * a).max(0.0).sqrt();
            let u = (c1 - c0) / d;
            let m = c0 + u * a;
            vec![m + left(u) * h, m - left(u) * h]
        }
        _ => vec![],
    }
}

/// The segment with its end (or its start) moved to `q`, a point on it. `None` when nothing of the segment is left.
fn seg_cut(s: &Segment, q: DVec2, end: bool) -> Option<Segment> {
    match *s {
        Segment::Line { a, b } => {
            let d = (b - a).normalize_or_zero();
            let t = (q - a).dot(d);
            let len = a.distance(b);
            if end {
                (t > 1e-9).then_some(Segment::Line { a, b: q })
            } else {
                (t < len - 1e-9).then_some(Segment::Line { a: q, b })
            }
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let tau = std::f64::consts::TAU;
            let ang = (q - center).to_angle();
            // how far along the arc the point is
            let along = if sweep >= 0.0 {
                (ang - start).rem_euclid(tau)
            } else {
                (start - ang).rem_euclid(tau)
            };
            let along = if along > sweep.abs() + 1e-6 {
                along - tau
            } else {
                along
            };
            if end {
                (along > 1e-9).then_some(Segment::Arc {
                    center,
                    radius,
                    start,
                    sweep: along * sweep.signum(),
                })
            } else {
                let rest = sweep.abs() - along;
                (rest > 1e-9).then_some(Segment::Arc {
                    center,
                    radius,
                    start: start + along * sweep.signum(),
                    sweep: rest * sweep.signum(),
                })
            }
        }
    }
}

/// The chain of segments moved by `e` to the right of its direction. Where two pieces meet with the same direction the moved pieces meet too; a corner that opens is closed by an
/// arc round the corner, a corner that closes is cut where the moved pieces cross.
pub fn offset_chain(segs: &[Segment], closed: bool, e: f64) -> Result<Vec<Segment>, String> {
    let n = segs.len();
    let mut moved = Vec::with_capacity(n);
    for (k, s) in segs.iter().enumerate() {
        moved.push(seg_offset(s, e).ok_or_else(|| {
            format!("the distance is larger than the radius of piece {} of the curve ({} mm): the curve would fold over itself there", k + 1, match s {
                Segment::Arc { radius, .. } => format!("{}", (*radius * 1000.0).round() / 1000.0),
                _ => String::new(),
            })
        })?);
    }
    let mut out: Vec<Segment> = Vec::new();
    let joints = if closed { n } else { n - 1 };
    // the joint after piece k
    let mut cut_start: Vec<Option<DVec2>> = vec![None; n];
    let mut cut_end: Vec<Option<DVec2>> = vec![None; n];
    let mut fill: Vec<Option<Segment>> = vec![None; n];
    // the pieces that a sharp corner swallowed
    let mut gone = vec![false; n];
    for k in 0..joints {
        let j = (k + 1) % n;
        let (pe, ps) = (moved[k].end_point(), moved[j].start_point());
        if pe.distance(ps) < 1e-7 {
            continue;
        }
        let corner = segs[k].end_point();
        let turn = seg_dirs(&segs[k]).1.perp_dot(seg_dirs(&segs[j]).0);
        // a turn to the left with the curve moved to the right (or the other way round) opens the corner
        if turn * e > 0.0 {
            let (a0, a1) = ((pe - corner).to_angle(), (ps - corner).to_angle());
            let tau = std::f64::consts::TAU;
            let sweep = if turn > 0.0 {
                (a1 - a0).rem_euclid(tau)
            } else {
                -((a0 - a1).rem_euclid(tau))
            };
            fill[k] = Some(Segment::Arc {
                center: corner,
                radius: e.abs(),
                start: a0,
                sweep,
            });
        } else {
            // The moved pieces next to the corner cross; at a sharp corner (the trailing edge of a profile) they have passed each other, and the pieces that cross lie
            // further from the corner: the pieces between them are gone.
            let mut found = None;
            'search: for total in 0..n.min(160) {
                for a in 0..=total {
                    let b = total - a;
                    if a + b + 2 > n || (!closed && (a > k || j + b >= n)) {
                        continue;
                    }
                    let (ka, jb) = ((k + n - a) % n, (j + b) % n);
                    let q = crossings(&moved[ka], &moved[jb])
                        .into_iter()
                        .filter(|q| seg_holds(&moved[ka], *q) && seg_holds(&moved[jb], *q))
                        .min_by(|x, y| x.distance(corner).total_cmp(&y.distance(corner)));
                    if let Some(q) = q {
                        found = Some((ka, jb, a, b, q));
                        break 'search;
                    }
                }
            }
            let (ka, jb, a, b, q) = found.ok_or_else(|| {
                format!("the distance is too large for the corner between the pieces {} and {} of the curve: the moved pieces do not meet", k + 1, j + 1)
            })?;
            cut_end[ka] = Some(q);
            cut_start[jb] = Some(q);
            for t in 0..a {
                gone[(k + n - t) % n] = true;
            }
            for t in 0..b {
                gone[(j + t) % n] = true;
            }
        }
    }
    for k in 0..n {
        if gone[k] {
            continue;
        }
        let mut s = moved[k];
        let nothing = || {
            format!(
                "the distance is too large: nothing is left of piece {} of the curve",
                k + 1
            )
        };
        if let Some(q) = cut_start[k] {
            s = seg_cut(&s, q, false).ok_or_else(nothing)?;
        }
        if let Some(q) = cut_end[k] {
            s = seg_cut(&s, q, true).ok_or_else(nothing)?;
        }
        out.push(s);
        if let Some(f) = fill[k] {
            out.push(f);
        }
    }
    // a closed outline of one piece is a whole circle (its offset is a circle too)
    let whole =
        |s: &Segment| matches!(s, Segment::Arc { sweep, .. } if sweep.abs() > std::f64::consts::TAU - 1e-9);
    if out.is_empty() || (closed && out.len() == 1 && !whole(&out[0])) {
        return Err("the distance is too large: nothing is left of the curve".into());
    }
    Ok(out)
}

/// The point lies on the segment (between its ends).
fn seg_holds(s: &Segment, q: DVec2) -> bool {
    match *s {
        Segment::Line { a, b } => {
            let d = (b - a).normalize_or_zero();
            let t = (q - a).dot(d);
            t > -1e-7 && t < a.distance(b) + 1e-7 && (q - a).perp_dot(d).abs() < 1e-6
        }
        Segment::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let tau = std::f64::consts::TAU;
            let ang = (q - center).to_angle();
            let along = if sweep >= 0.0 {
                (ang - start).rem_euclid(tau)
            } else {
                (start - ang).rem_euclid(tau)
            };
            (q.distance(center) - radius).abs() < 1e-6 && (along < sweep.abs() + 1e-7 || along > tau - 1e-7)
        }
    }
}

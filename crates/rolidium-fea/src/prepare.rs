// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The surface for the mesh generator (D179). The triangles of the kernel follow the faces closely, and on a thread, a narrow band or a plane with a fine round
//! edge many of them are long and thin (a side a hundred times the height) or far smaller than the elements: the mesh generator ended its process on such a surface
//! (a body with a thread: thousands of such triangles, every order of them tried). Before the meshing the surface is made fit for it by the local operations of the
//! remeshing of triangle meshes that the textbooks of geometry processing give: an edge shorter than a twelfth of the size of the elements (half the smallest element
//! the mesher makes) is collapsed, a long and thin triangle loses its short edge, or the long edge is flipped when the two triangles beside it lie in one plane, or it
//! is split. The edges between two faces of the body and the corners stay where they are (a corner never moves, a point of an edge only along it), so a feature of the
//! body is kept unless it is narrower than the collapsed edges. Nothing moves more than such an edge; the elements are still measured and placed on the faces of the
//! body by the surface of the kernel. A surface with no triangle far smaller than the elements is given as it is (see `for_mesher`).

use crate::surface::{closest_on_triangle, cross, dot, len, sub, SurfaceMesh, V3};
use std::collections::HashMap;

/// The ratio of the longest side to the smallest height above which a triangle counts as long and thin, and the ratio the operations aim at: a thin triangle above it
/// is worked on (its short edge collapsed, its long edge flipped or split), and a collapse is refused when a triangle round it would end above both this ratio and
/// its ratio before (so a collapse makes no triangle worse than it was, or than this ratio). It is a target,
/// not a bound that is kept: a surface with no triangle far smaller than the elements is given as it is with all its thin triangles, and on a prepared surface a thin
/// triangle stays where no operation is allowed (an edge or a corner of the body, a move over the tolerance, the rounds used up). The worst ratio after the preparation
/// (`Prepared::worst_after`) was over 270 000 on a body with a thread (D179); `thin_after` counts what is left above this ratio.
pub const MAX_ASPECT: f64 = 20.0;
/// An edge shorter than the size of the elements over this is collapsed.
pub const SMALL_OVER: f64 = 12.0;
/// No collapse moves the surface farther than the size of the elements over this.
pub const TOLERANCE_OVER: f64 = 25.0;

/// What the preparation found and did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Prepared {
    pub triangles_before: usize,
    pub triangles_after: usize,
    /// Triangles over `MAX_ASPECT`.
    pub thin_before: usize,
    pub thin_after: usize,
    /// Triangles whose longest side is shorter than the size of the elements over `SMALL_OVER`.
    pub small_before: usize,
    pub small_after: usize,
    pub worst_before: f64,
    pub worst_after: f64,
    pub collapsed: usize,
    pub flipped: usize,
    pub split: usize,
    /// The farthest that the surface was moved (mm).
    pub moved: f64,
    /// The surface of the kernel was given as it is, and why: it needed nothing, or the prepared one did not pass the check (`check`).
    pub kept: Option<&'static str>,
}

impl Prepared {
    /// The surface had triangles far smaller than the elements, the sign of narrow faces (a thread): the faces narrower than the elements get elements of their width
    /// (`netgen_mesh::narrow_face_sizes`). On other bodies the mesh is made as before (a tube whose end is narrower than the elements kept its meshes).
    pub fn narrow(&self) -> bool {
        self.small_before > 0
    }
}

/// The check of a surface for the mesher: closed (every edge has two triangles, turned against each other), no triangle without area, no two triangles that lie
/// back to back (a fold).
pub fn check(s: &SurfaceMesh) -> Result<(), &'static str> {
    let mut edges: HashMap<(u32, u32), (u8, u32)> = HashMap::with_capacity(s.triangles.len() * 2);
    let mut n: Vec<V3> = Vec::with_capacity(s.triangles.len());
    for (k, t) in s.triangles.iter().enumerate() {
        let p = s.tri(k);
        match unit(normal(p[0], p[1], p[2])) {
            Some(u) => n.push(u),
            None => return Err("a triangle without area"),
        }
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            let e = edges.entry((a.min(b), a.max(b))).or_insert((0, k as u32));
            e.0 += 1;
            if e.0 == 2 && dot(n[e.1 as usize], n[k]) < -0.97 {
                return Err("a fold");
            }
        }
    }
    if edges.values().any(|e| e.0 != 2) {
        return Err("an edge without two triangles");
    }
    Ok(())
}

/// The ratio of the longest side to the smallest height (2/sqrt(3) for the equilateral triangle; infinite for a flat one).
pub fn aspect(p: &[V3; 3]) -> f64 {
    let l = [len(sub(p[1], p[0])), len(sub(p[2], p[1])), len(sub(p[0], p[2]))];
    let lmax = l[0].max(l[1]).max(l[2]);
    let area2 = len(cross(sub(p[1], p[0]), sub(p[2], p[0])));
    if area2 <= 0.0 {
        return f64::INFINITY;
    }
    lmax * lmax / area2
}

fn longest(p: &[V3; 3]) -> f64 {
    len(sub(p[1], p[0]))
        .max(len(sub(p[2], p[1])))
        .max(len(sub(p[0], p[2])))
}

fn count(s: &SurfaceMesh, small: f64) -> (usize, usize, f64) {
    let (mut thin, mut tiny, mut worst) = (0, 0, 0.0f64);
    for t in 0..s.triangles.len() {
        let p = s.tri(t);
        let a = aspect(&p);
        worst = worst.max(a);
        if a > MAX_ASPECT {
            thin += 1;
        }
        if longest(&p) < small {
            tiny += 1;
        }
    }
    (thin, tiny, worst)
}

struct Work {
    p: Vec<V3>,
    t: Vec<[u32; 3]>,
    face: Vec<u32>,
    alive: Vec<bool>,
    /// The triangles at every point.
    vt: Vec<Vec<u32>>,
    moved: f64,
    /// The farthest that a collapse may move the surface.
    tolerance: f64,
    collapsed: usize,
    flipped: usize,
    split: usize,
}

fn normal(a: V3, b: V3, c: V3) -> V3 {
    cross(sub(b, a), sub(c, a))
}

fn unit(v: V3) -> Option<V3> {
    let l = len(v);
    (l > 0.0).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

impl Work {
    fn pts(&self, t: u32) -> [V3; 3] {
        let i = self.t[t as usize];
        [
            self.p[i[0] as usize],
            self.p[i[1] as usize],
            self.p[i[2] as usize],
        ]
    }

    fn edge_tris(&self, a: u32, b: u32) -> Vec<u32> {
        self.vt[a as usize]
            .iter()
            .copied()
            .filter(|&t| self.t[t as usize].contains(&b))
            .collect()
    }

    /// An edge between two faces of the body (or an edge with other than two triangles, which is kept as it is).
    fn feature(&self, a: u32, b: u32) -> bool {
        let ts = self.edge_tris(a, b);
        ts.len() != 2 || self.face[ts[0] as usize] != self.face[ts[1] as usize]
    }

    fn neighbours(&self, v: u32) -> Vec<u32> {
        let mut n: Vec<u32> = self.vt[v as usize]
            .iter()
            .flat_map(|&t| self.t[t as usize])
            .filter(|&w| w != v)
            .collect();
        n.sort_unstable();
        n.dedup();
        n
    }

    /// 0: inside a face; 1: on an edge between faces (two such edges meet at it, nearly in a line); 2: a corner (stays where it is).
    fn class(&self, v: u32) -> u8 {
        let along: Vec<u32> = self
            .neighbours(v)
            .into_iter()
            .filter(|&w| self.feature(v, w))
            .collect();
        match along.len() {
            0 => 0,
            2 => {
                let pv = self.p[v as usize];
                let (a, b) = (
                    unit(sub(self.p[along[0] as usize], pv)),
                    unit(sub(self.p[along[1] as usize], pv)),
                );
                match (a, b) {
                    // the two edges nearly in a line (an angle over 150 degrees between them): a point of the edge of the body, not its corner
                    (Some(a), Some(b)) if dot(a, b) < -0.866 => 1,
                    _ => 2,
                }
            }
            _ => 2,
        }
    }

    fn remove_tri_from(&mut self, v: u32, t: u32) {
        let l = &mut self.vt[v as usize];
        if let Some(i) = l.iter().position(|&x| x == t) {
            l.swap_remove(i);
        }
    }

    /// Collapses the edge `from`-`to` into `to`, which is put at `at`. Refused when the surface would stop being a closed surface without folds, when a triangle
    /// round it would turn over, or when the worst triangle round it would get worse than `limit`.
    fn collapse(&mut self, from: u32, to: u32, at: V3, limit: f64) -> bool {
        let ts = self.edge_tris(from, to);
        if ts.len() != 2 {
            return false;
        }
        // the condition of the link: the points next to both ends are only the two opposite corners of the triangles of the edge
        let opposite: Vec<u32> = ts
            .iter()
            .map(|&t| {
                *self.t[t as usize]
                    .iter()
                    .find(|&&w| w != from && w != to)
                    .unwrap()
            })
            .collect();
        if opposite[0] == opposite[1] {
            return false;
        }
        let nf = self.neighbours(from);
        let nt = self.neighbours(to);
        let common = nf.iter().filter(|w| nt.contains(w)).count();
        if common != 2 {
            return false;
        }
        // the triangles that change
        let mut changed: Vec<u32> = self.vt[from as usize]
            .iter()
            .chain(self.vt[to as usize].iter())
            .copied()
            .filter(|t| !ts.contains(t))
            .collect();
        changed.sort_unstable();
        changed.dedup();
        for &t in &changed {
            let before = self.pts(t);
            let mut after = before;
            for (k, &w) in self.t[t as usize].iter().enumerate() {
                if w == from || w == to {
                    after[k] = at;
                }
            }
            let (Some(n0), Some(n1)) = (
                unit(normal(before[0], before[1], before[2])),
                unit(normal(after[0], after[1], after[2])),
            ) else {
                return false;
            };
            // no triangle turns over (by more than about 30 degrees: a fold of the surface made of several small turns was seen with a weaker limit)
            if dot(n0, n1) < 0.85 {
                return false;
            }
            if aspect(&after) > limit.max(aspect(&before)) {
                return false;
            }
        }
        // how far the surface moves: the distance of the point that goes from the triangles that take its place
        let gone = self.p[from as usize];
        let mut d = f64::INFINITY;
        for &t in &changed {
            if !self.t[t as usize].contains(&from) {
                continue;
            }
            let mut q = self.pts(t);
            for (k, &w) in self.t[t as usize].iter().enumerate() {
                if w == from || w == to {
                    q[k] = at;
                }
            }
            d = d.min(len(sub(gone, closest_on_triangle(gone, q[0], q[1], q[2]))));
        }
        // (a distance that is not a number is too far)
        if d.is_nan() || d > self.tolerance {
            return false;
        }
        for &t in &ts {
            self.alive[t as usize] = false;
            for w in self.t[t as usize] {
                self.remove_tri_from(w, t);
            }
        }
        let moving = std::mem::take(&mut self.vt[from as usize]);
        for t in moving {
            for w in self.t[t as usize].iter_mut() {
                if *w == from {
                    *w = to;
                }
            }
            self.vt[to as usize].push(t);
        }
        self.p[to as usize] = at;
        self.moved = self.moved.max(d);
        self.collapsed += 1;
        true
    }

    /// Flips the edge `a`-`b` inside a face when the two triangles beside it lie nearly in one plane and the worse of the two gets better.
    fn flip(&mut self, a: u32, b: u32) -> bool {
        let ts = self.edge_tris(a, b);
        if ts.len() != 2 || self.face[ts[0] as usize] != self.face[ts[1] as usize] {
            return false;
        }
        // t0 = (a, b, c) and t1 = (b, a, d) in their own turn
        let turn = |t: [u32; 3], x: u32| -> [u32; 3] {
            let i = t.iter().position(|&w| w == x).unwrap();
            [t[i], t[(i + 1) % 3], t[(i + 2) % 3]]
        };
        let (t0, t1) = (ts[0], ts[1]);
        let mut r0 = turn(self.t[t0 as usize], a);
        let (mut ta, mut tb) = (t0, t1);
        if r0[1] != b {
            r0 = turn(self.t[t1 as usize], a);
            (ta, tb) = (t1, t0);
            if r0[1] != b {
                return false;
            }
        }
        let c = r0[2];
        let r1 = turn(self.t[tb as usize], b);
        if r1[1] != a {
            return false;
        }
        let d = r1[2];
        if c == d || self.neighbours(c).contains(&d) {
            return false;
        }
        let p = |v: u32| self.p[v as usize];
        let (Some(n0), Some(n1)) = (unit(normal(p(a), p(b), p(c))), unit(normal(p(b), p(a), p(d)))) else {
            return false;
        };
        // nearly one plane (20 degrees)
        if dot(n0, n1) < 0.94 {
            return false;
        }
        let new0 = [c, a, d];
        let new1 = [c, d, b];
        let q = |t: [u32; 3]| [p(t[0]), p(t[1]), p(t[2])];
        let worse_before = aspect(&q([a, b, c])).max(aspect(&q([b, a, d])));
        let worse_after = aspect(&q(new0)).max(aspect(&q(new1)));
        let Some(mean) = unit([n0[0] + n1[0], n0[1] + n1[1], n0[2] + n1[2]]) else {
            return false;
        };
        for t in [new0, new1] {
            match unit(normal(p(t[0]), p(t[1]), p(t[2]))) {
                Some(n) if dot(n, mean) > 0.9 => {}
                _ => return false,
            }
        }
        if worse_after >= worse_before {
            return false;
        }
        self.t[ta as usize] = new0;
        self.t[tb as usize] = new1;
        self.remove_tri_from(a, tb);
        self.remove_tri_from(b, ta);
        self.vt[c as usize].push(tb);
        self.vt[d as usize].push(ta);
        self.flipped += 1;
        true
    }

    /// Splits the edge `a`-`b` at `at` (a point of the edge): every triangle of the edge becomes two. The new point.
    fn split(&mut self, a: u32, b: u32, at: V3) -> Option<u32> {
        let ts = self.edge_tris(a, b);
        if ts.is_empty() {
            return None;
        }
        let m = self.p.len() as u32;
        self.p.push(at);
        self.vt.push(Vec::new());
        for t in ts {
            let tri = self.t[t as usize];
            let i = tri.iter().position(|&w| w == a).unwrap();
            let r = [tri[i], tri[(i + 1) % 3], tri[(i + 2) % 3]];
            // (a, b, c) -> (a, m, c) and (m, b, c); or (a, c, b) -> (a, c, m) and (m, c, b)
            let (keep, new) = if r[1] == b {
                ([a, m, r[2]], [m, b, r[2]])
            } else {
                ([a, r[1], m], [m, r[1], b])
            };
            let other = if r[1] == b { r[2] } else { r[1] };
            self.t[t as usize] = keep;
            let nt = self.t.len() as u32;
            self.t.push(new);
            self.face.push(self.face[t as usize]);
            self.alive.push(true);
            self.remove_tri_from(b, t);
            self.vt[b as usize].push(nt);
            self.vt[m as usize].push(t);
            self.vt[m as usize].push(nt);
            self.vt[other as usize].push(nt);
        }
        self.split += 1;
        Some(m)
    }

    /// Collapses the edge `u`-`v` the way the features allow: the point of the lower class goes to the other one (a corner never moves, a point of an edge of the
    /// body only along it, or across a band narrower than `small`).
    fn collapse_edge(&mut self, u: u32, v: u32, small: f64, limit: f64) -> bool {
        let (cu, cv) = (self.class(u), self.class(v));
        let along = self.feature(u, v);
        let short = len(sub(self.p[u as usize], self.p[v as usize])) < small;
        let ok = |from_class: u8| match from_class {
            0 => true,
            1 => along || short,
            _ => false,
        };
        let (first, second) = if cu <= cv {
            ((u, v), (v, u))
        } else {
            ((v, u), (u, v))
        };
        for (from, to) in [first, second] {
            let c = if from == u { cu } else { cv };
            if ok(c) && self.collapse(from, to, self.p[to as usize], limit) {
                return true;
            }
        }
        false
    }
}

/// Makes the surface fit for the mesh generator for elements of about `size` (see the head of the file). The faces of the triangles are kept.
pub fn for_mesher(surface: &SurfaceMesh, size: f64) -> (SurfaceMesh, Prepared) {
    let target = MAX_ASPECT;
    let small = size / SMALL_OVER;
    let (thin_before, small_before, worst_before) = count(surface, small);
    let mut report = Prepared {
        triangles_before: surface.triangles.len(),
        thin_before,
        small_before,
        worst_before,
        ..Default::default()
    };
    // a surface without triangles far smaller than the elements is given as it is: the mesher makes triangles of its own on it, and long thin triangles alone (the strips of a
    // round face: 6552 of 6596 triangles of the bracket of the tests) did not make it fail, while turning them over and joining them made its elements worse there (the smallest
    // angle between faces 7.5 instead of 17 degrees). The small ones, among the thin ones of narrow faces (a thread), are where it failed.
    if small_before == 0 {
        report.triangles_after = report.triangles_before;
        report.thin_after = thin_before;
        report.worst_after = worst_before;
        report.kept = Some("no triangle far smaller than the elements");
        return (surface.clone(), report);
    }
    // the points of the faces are joined (the kernel gives every face its own points; the points of an edge between two faces are the same numbers)
    let mut index: HashMap<[u64; 3], u32> = HashMap::with_capacity(surface.positions.len());
    let mut p: Vec<V3> = Vec::new();
    let mut map = vec![0u32; surface.positions.len()];
    for (i, q) in surface.positions.iter().enumerate() {
        let key = [q[0].to_bits(), q[1].to_bits(), q[2].to_bits()];
        map[i] = *index.entry(key).or_insert_with(|| {
            p.push(*q);
            (p.len() - 1) as u32
        });
    }
    let mut t: Vec<[u32; 3]> = Vec::with_capacity(surface.triangles.len());
    let mut face = Vec::with_capacity(surface.triangles.len());
    for (k, tri) in surface.triangles.iter().enumerate() {
        let n = [map[tri[0] as usize], map[tri[1] as usize], map[tri[2] as usize]];
        if n[0] == n[1] || n[1] == n[2] || n[0] == n[2] {
            continue;
        }
        t.push(n);
        face.push(surface.face_of_tri[k]);
    }
    let mut vt: Vec<Vec<u32>> = vec![Vec::new(); p.len()];
    for (k, tri) in t.iter().enumerate() {
        for &v in tri {
            vt[v as usize].push(k as u32);
        }
    }
    // a surface that is not closed (an edge with other than two triangles) is given as it is: the operations need two triangles at every edge
    {
        let mut edges: HashMap<(u32, u32), u8> = HashMap::with_capacity(t.len() * 2);
        for tri in &t {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        if edges.values().any(|&c| c != 2) {
            report.triangles_after = surface.triangles.len();
            report.thin_after = thin_before;
            report.small_after = small_before;
            report.worst_after = worst_before;
            return (surface.clone(), report);
        }
    }
    let mut w = Work {
        alive: vec![true; t.len()],
        p,
        t,
        face,
        vt,
        moved: 0.0,
        tolerance: size / TOLERANCE_OVER,
        collapsed: 0,
        flipped: 0,
        split: 0,
    };
    // the small edges first, then the thin triangles, again until nothing changes
    for _round in 0..30 {
        let mut changed = 0usize;
        // 1. edges shorter than `small`
        for tri in 0..w.t.len() {
            if !w.alive[tri] {
                continue;
            }
            let ids = w.t[tri];
            let pts = w.pts(tri as u32);
            let mut best: Option<(f64, usize)> = None;
            for k in 0..3 {
                let l = len(sub(pts[(k + 1) % 3], pts[k]));
                if l < small && best.is_none_or(|b| l < b.0) {
                    best = Some((l, k));
                }
            }
            if let Some((_, k)) = best {
                if w.collapse_edge(ids[k], ids[(k + 1) % 3], small, target) {
                    changed += 1;
                }
            }
        }
        // 2. a point inside a face with three triangles round it (it blocks the collapse of the edges round it): taken out
        for v in 0..w.p.len() as u32 {
            if w.vt[v as usize].len() == 3 && w.class(v) == 0 {
                for n in w.neighbours(v) {
                    if w.collapse(v, n, w.p[n as usize], f64::INFINITY) {
                        changed += 1;
                        break;
                    }
                }
            }
        }
        // 3. thin triangles
        for tri in 0..w.t.len() {
            if !w.alive[tri] {
                continue;
            }
            let pts = w.pts(tri as u32);
            if aspect(&pts) <= target {
                continue;
            }
            let ids = w.t[tri];
            let l: Vec<f64> = (0..3).map(|k| len(sub(pts[(k + 1) % 3], pts[k]))).collect();
            let kmax = (0..3).max_by(|&x, &y| l[x].total_cmp(&l[y])).unwrap();
            let kmin = (0..3).min_by(|&x, &y| l[x].total_cmp(&l[y])).unwrap();
            let (a, b) = (ids[kmax], ids[(kmax + 1) % 3]);
            let c = ids[(kmax + 2) % 3];
            let (pa, pb, pc) = (pts[kmax], pts[(kmax + 1) % 3], pts[(kmax + 2) % 3]);
            let ab = sub(pb, pa);
            let s = dot(sub(pc, pa), ab) / dot(ab, ab);
            let height = len(cross(ab, sub(pc, pa))) / l[kmax];
            // a needle (a short side): the short side collapsed (or, when the points round it do not let it, another side)
            if l[kmin] < 0.25 * l[kmax] {
                if w.collapse_edge(ids[kmin], ids[(kmin + 1) % 3], small, target) {
                    changed += 1;
                    continue;
                }
                if l[kmax] < small
                    && (0..3).any(|k| k != kmin && w.collapse_edge(ids[k], ids[(k + 1) % 3], small, target))
                {
                    changed += 1;
                    continue;
                }
            }
            // a cap (the third corner near the long side): the long side flipped
            if w.flip(a, b) {
                changed += 1;
                continue;
            }
            // a low cap: the long side split under the third corner and the corner put on it
            if height < small && (0.02..=0.98).contains(&s) {
                let at = [pa[0] + s * ab[0], pa[1] + s * ab[1], pa[2] + s * ab[2]];
                if let Some(m) = w.split(a, b, at) {
                    changed += 1;
                    w.collapse_edge(c, m, small, target);
                    continue;
                }
            }
            // else the long side halved (a thin triangle of a curved face or of a narrow band becomes two less thin ones)
            if l[kmax] > 2.0 * small {
                let at = [pa[0] + 0.5 * ab[0], pa[1] + 0.5 * ab[1], pa[2] + 0.5 * ab[2]];
                if w.split(a, b, at).is_some() {
                    changed += 1;
                }
            }
        }
        if changed == 0 {
            break;
        }
    }
    // the surface of what is left
    let mut renum = vec![u32::MAX; w.p.len()];
    let mut out = SurfaceMesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        face_of_tri: Vec::new(),
    };
    for (k, tri) in w.t.iter().enumerate() {
        if !w.alive[k] {
            continue;
        }
        let mut n = [0u32; 3];
        for (j, &v) in tri.iter().enumerate() {
            if renum[v as usize] == u32::MAX {
                renum[v as usize] = out.positions.len() as u32;
                out.positions.push(w.p[v as usize]);
            }
            n[j] = renum[v as usize];
        }
        out.triangles.push(n);
        out.face_of_tri.push(w.face[k]);
    }
    if let Err(why) = check(&out) {
        report.triangles_after = surface.triangles.len();
        report.thin_after = thin_before;
        report.small_after = small_before;
        report.worst_after = worst_before;
        report.kept = Some(why);
        return (surface.clone(), report);
    }
    let (thin_after, small_after, worst_after) = count(&out, small);
    report.triangles_after = out.triangles.len();
    report.thin_after = thin_after;
    report.small_after = small_after;
    report.worst_after = worst_after;
    report.collapsed = w.collapsed;
    report.flipped = w.flipped;
    report.split = w.split;
    report.moved = w.moved;
    (out, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::box_surface;

    /// The volume inside a closed surface and the area of each face.
    fn volume_and_areas(s: &SurfaceMesh) -> (f64, HashMap<u32, f64>) {
        let mut v = 0.0;
        let mut a: HashMap<u32, f64> = HashMap::new();
        for t in 0..s.triangles.len() {
            let p = s.tri(t);
            v += dot(p[0], cross(p[1], p[2])) / 6.0;
            *a.entry(s.face_of_tri[t]).or_default() += 0.5 * len(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        }
        (v, a)
    }

    /// A cube of 20 mm whose top is made of a tiny triangle (sides of 0.1 mm) and long thin triangles around it, as a kernel gives a face with a small hole that was filled.
    fn cube_with_a_tiny_triangle() -> SurfaceMesh {
        let mut s = box_surface(20.0, 20.0, 20.0);
        let (a, b, c) = (8u32, 9u32, 10u32);
        s.positions
            .extend([[10.0, 5.0, 20.0], [10.1, 5.0, 20.0], [10.05, 5.08, 20.0]]);
        let keep: Vec<usize> = (0..s.triangles.len())
            .filter(|&t| s.face_of_tri[t] != 1)
            .collect();
        let mut t: Vec<[u32; 3]> = keep.iter().map(|&k| s.triangles[k]).collect();
        let mut f: Vec<u32> = keep.iter().map(|&k| s.face_of_tri[k]).collect();
        for tri in [
            [4, 5, b],
            [4, b, a],
            [5, 6, b],
            [6, c, b],
            [6, 7, c],
            [7, a, c],
            [7, 4, a],
            [a, b, c],
        ] {
            t.push(tri);
            f.push(1);
        }
        s.triangles = t;
        s.face_of_tri = f;
        s
    }

    #[test]
    fn a_tiny_triangle_and_the_thin_ones_around_it_are_removed_without_changing_the_body() {
        let raw = cube_with_a_tiny_triangle();
        assert!(check(&raw).is_ok());
        let size = 2.0;
        let (fit, report) = for_mesher(&raw, size);
        assert!(report.small_before >= 1 && report.thin_before >= 3, "{report:?}");
        assert_eq!(report.kept, None, "{report:?}");
        assert_eq!(report.small_after, 0, "{report:?}");
        assert_eq!(report.thin_after, 0, "{report:?}");
        assert!(report.worst_after <= MAX_ASPECT, "{report:?}");
        assert!(report.moved <= size / TOLERANCE_OVER + 1e-12, "{report:?}");
        assert!(check(&fit).is_ok());
        // the body is the same: the volume and the area of every face
        let (v0, a0) = volume_and_areas(&raw);
        let (v1, a1) = volume_and_areas(&fit);
        assert!((v0 - 8000.0).abs() < 1e-6 && (v1 - v0).abs() < 1e-6, "{v0} {v1}");
        for (face, area) in a0 {
            assert!(
                (a1[&face] - area).abs() < 1e-6,
                "face {face}: {area} {}",
                a1[&face]
            );
        }
        // every triangle of the result is no worse than the limit
        for t in 0..fit.triangles.len() {
            assert!(aspect(&fit.tri(t)) <= MAX_ASPECT + 1e-9);
        }
    }

    #[test]
    fn a_surface_with_long_thin_triangles_and_no_small_one_is_given_as_it_is() {
        // a bar of 100 x 2 x 2 mm with elements of 10 mm: its long faces are two triangles with a side fifty times the height, none smaller than the elements over 12
        let raw = box_surface(100.0, 2.0, 2.0);
        let (fit, report) = for_mesher(&raw, 10.0);
        assert!(report.thin_before > 0 && report.small_before == 0, "{report:?}");
        assert!(report.kept.is_some());
        assert_eq!(fit.triangles, raw.triangles);
        assert_eq!(fit.positions, raw.positions);
    }
}

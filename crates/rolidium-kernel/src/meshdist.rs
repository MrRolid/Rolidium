// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The distance of two triangle meshes with a tree of boxes (0.4.2): the check of collisions decides touch and nearness here and asks the exact kernel only for the volume that two
//! bodies share. The exact distance of two lofted bodies (B-spline surfaces) takes seconds to minutes; the same question on meshes with a bounding volume hierarchy takes
//! milliseconds. The answer is as exact as the meshes are (their deviation from the true shape, which the caller knows).
//!
//! The method is the textbook one for the distance of two models: a tree of axis-aligned boxes over each mesh, a traversal of pairs of nodes that goes down only where the distance of the
//! two boxes is less than the best distance found so far, and the distance of two triangles as the least of the distances of the vertices to the other triangle and of the edges to the
//! edges of the other (when the triangles do not cross). A pair of triangles that cross each other properly says that the surfaces cut through each other.

use crate::Mesh;
use glam::DVec3;

const LEAF: usize = 4;

#[derive(Clone, Copy)]
struct Node {
    lo: DVec3,
    hi: DVec3,
    /// A leaf: the range of `order`; an inner node: `start` is the left child, `right` the right child and `count` is 0.
    start: u32,
    count: u32,
    right: u32,
}

/// A mesh with a tree of boxes over its triangles.
pub struct MeshTree {
    tris: Vec<[DVec3; 3]>,
    order: Vec<u32>,
    nodes: Vec<Node>,
}

/// What two meshes say about each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshPair {
    /// The least distance between a triangle of one and a triangle of the other, at most the cutoff that was asked (the cutoff itself when the meshes are farther apart).
    pub distance: f64,
    /// Two triangles cross each other properly: the surfaces cut through each other (the bodies overlap, or only touch and the meshes are a little off).
    pub crossing: bool,
    /// When the surfaces cross: how deep one reaches behind the other, at the most (the triangles are outward): about the deviation of the meshes for two bodies that only touch, the
    /// depth of the overlap for bodies that cut into each other.
    pub depth: f64,
}

fn boxes_of(tris: &[[DVec3; 3]], ids: &[u32]) -> (DVec3, DVec3) {
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for &i in ids {
        for p in &tris[i as usize] {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    (lo, hi)
}

impl MeshTree {
    pub fn new(mesh: &Mesh) -> MeshTree {
        let tris = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                [
                    mesh.positions[t[0] as usize].as_dvec3(),
                    mesh.positions[t[1] as usize].as_dvec3(),
                    mesh.positions[t[2] as usize].as_dvec3(),
                ]
            })
            .collect();
        Self::of_triangles(tris)
    }

    pub(crate) fn of_triangles(tris: Vec<[DVec3; 3]>) -> MeshTree {
        let mut order: Vec<u32> = (0..tris.len() as u32).collect();
        let mut nodes = Vec::new();
        if !tris.is_empty() {
            Self::build(&tris, &mut order[..], 0, &mut nodes);
        }
        MeshTree { tris, order, nodes }
    }

    /// Builds the node for `ids` (the part of `order` that starts at `base`) and its children; returns the index of the node.
    fn build(tris: &[[DVec3; 3]], ids: &mut [u32], base: usize, nodes: &mut Vec<Node>) -> usize {
        let (lo, hi) = boxes_of(tris, ids);
        let me = nodes.len();
        nodes.push(Node {
            lo,
            hi,
            start: base as u32,
            count: ids.len() as u32,
            right: 0,
        });
        if ids.len() <= LEAF {
            return me;
        }
        // split at the middle of the centres along the longest side of the box of the centres
        let centre = |i: u32| (tris[i as usize][0] + tris[i as usize][1] + tris[i as usize][2]) / 3.0;
        let (mut clo, mut chi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for &i in ids.iter() {
            let c = centre(i);
            clo = clo.min(c);
            chi = chi.max(c);
        }
        let ext = chi - clo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };
        let mid = (clo[axis] + chi[axis]) * 0.5;
        // partition: the centres below the middle first
        let mut k = 0;
        for j in 0..ids.len() {
            if centre(ids[j])[axis] < mid {
                ids.swap(j, k);
                k += 1;
            }
        }
        if k == 0 || k == ids.len() {
            k = ids.len() / 2;
            ids.sort_by(|a, b| centre(*a)[axis].total_cmp(&centre(*b)[axis]));
        }
        let (left, right) = ids.split_at_mut(k);
        let l = Self::build(tris, left, base, nodes);
        let r = Self::build(tris, right, base + k, nodes);
        nodes[me].start = l as u32;
        nodes[me].right = r as u32;
        nodes[me].count = 0;
        me
    }

    pub(crate) fn len(&self) -> usize {
        self.tris.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    /// A point of the surface (a vertex of the first triangle), for asking whether one body lies inside the other.
    pub fn sample_point(&self) -> Option<DVec3> {
        self.tris.first().map(|t| t[0])
    }

    /// Whether a point lies inside this closed mesh: a ray from it in a direction that no face is square to, and the number of triangles it passes through (odd: inside). The meshes of
    /// solids are closed and outward; a point that is within a few thousandths of the surface is not reliable, the callers keep a distance.
    pub fn contains(&self, p: DVec3) -> bool {
        self.contains_along(p, DVec3::new(0.577_350_3, 0.580_189_4, 0.573_219_1).normalize())
    }

    /// The same with the direction of the ray: one along the shortest side of the body passes the fewest triangles.
    pub(crate) fn contains_along(&self, p: DVec3, d: DVec3) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = DVec3::new(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut hits = 0u32;
        // the nodes still to look at: a fixed place for a tree of the usual depth (millions of points are asked), more only when that is full
        let (mut near, mut n_near, mut more) = ([0u32; 64], 1usize, Vec::new());
        loop {
            let i = match more.pop() {
                Some(i) => i,
                None if n_near > 0 => {
                    n_near -= 1;
                    near[n_near]
                }
                None => break,
            };
            let n = &self.nodes[i as usize];
            // the slab test of the ray with the box of the node
            let t1 = (n.lo - p) * inv;
            let t2 = (n.hi - p) * inv;
            let (tmin, tmax) = (t1.min(t2).max_element(), t1.max(t2).min_element());
            if tmax < 0.0 || tmin > tmax {
                continue;
            }
            if n.count > 0 {
                for t in &self.order[n.start as usize..(n.start + n.count) as usize] {
                    if ray_hits(p, d, &self.tris[*t as usize]) {
                        hits += 1;
                    }
                }
            } else {
                for child in [n.start, n.right] {
                    if n_near < near.len() {
                        near[n_near] = child;
                        n_near += 1;
                    } else {
                        more.push(child);
                    }
                }
            }
        }
        hits % 2 == 1
    }

    /// The distance of a point to the surface of this mesh.
    pub fn point_distance(&self, p: DVec3) -> f64 {
        if self.nodes.is_empty() {
            return f64::MAX;
        }
        let mut best2 = f64::MAX;
        let mut stack = vec![0usize];
        let box2 = |n: &Node| (n.lo - p).max(p - n.hi).max(DVec3::ZERO).length_squared();
        while let Some(i) = stack.pop() {
            let n = self.nodes[i];
            if box2(&n) >= best2 {
                continue;
            }
            if n.count > 0 {
                for t in &self.order[n.start as usize..(n.start + n.count) as usize] {
                    best2 = best2.min(point_tri2(p, &self.tris[*t as usize]));
                }
            } else {
                // the nearer child last, so that it is searched first
                let (l, r) = (n.start as usize, n.right as usize);
                if box2(&self.nodes[l]) < box2(&self.nodes[r]) {
                    stack.push(r);
                    stack.push(l);
                } else {
                    stack.push(l);
                    stack.push(r);
                }
            }
        }
        best2.sqrt()
    }

    /// Points of this surface that are in contact with the other mesh (within `within` mm of it), each with the outward normal of its triangle: the centre of the triangle and the normal, at
    /// most `max` of them, taken evenly from all that there are. A body whose surface lies on the surface of another one touches it, or lies in it: a point a little inside (the centre
    /// less the normal times a small distance) tells which (it is in the other body only when the two share volume).
    pub fn contact_samples(&self, other: &MeshTree, within: f64, max: usize) -> Vec<(DVec3, DVec3)> {
        let mut found: Vec<u32> = Vec::new();
        if self.is_empty() || other.is_empty() {
            return Vec::new();
        }
        let w2 = within * within;
        let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
        while let Some((a, b)) = stack.pop() {
            let (na, nb) = (self.nodes[a], other.nodes[b]);
            if box_distance2(&na, &nb) > w2 {
                continue;
            }
            match (na.count > 0, nb.count > 0) {
                (true, true) => {
                    for i in &self.order[na.start as usize..(na.start + na.count) as usize] {
                        let t1 = &self.tris[*i as usize];
                        let hit = other.order[nb.start as usize..(nb.start + nb.count) as usize]
                            .iter()
                            .any(|j| tri_distance2(t1, &other.tris[*j as usize]) <= w2);
                        if hit {
                            found.push(*i);
                        }
                    }
                }
                (false, true) => {
                    stack.push((na.start as usize, b));
                    stack.push((na.right as usize, b));
                }
                (true, false) => {
                    stack.push((a, nb.start as usize));
                    stack.push((a, nb.right as usize));
                }
                (false, false) => {
                    if size(&na) >= size(&nb) {
                        stack.push((na.start as usize, b));
                        stack.push((na.right as usize, b));
                    } else {
                        stack.push((a, nb.start as usize));
                        stack.push((a, nb.right as usize));
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        let step = (found.len() as f64 / max.max(1) as f64).max(1.0);
        let mut out = Vec::new();
        let mut at = 0.0;
        while (at as usize) < found.len() && out.len() < max {
            let t = &self.tris[found[at as usize] as usize];
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            if n != DVec3::ZERO {
                out.push(((t[0] + t[1] + t[2]) / 3.0, n));
            }
            at += step;
        }
        out
    }

    /// Triangles of this surface that are in contact with the other mesh (within `within` mm of it), at most `max` of them, taken evenly from all that there are. Their corners are
    /// points of the surface of the body itself (the centre of a triangle of a curved face is not).
    pub fn contact_triangles(&self, other: &MeshTree, within: f64, max: usize) -> Vec<[DVec3; 3]> {
        let mut found: Vec<u32> = Vec::new();
        if self.is_empty() || other.is_empty() {
            return Vec::new();
        }
        let w2 = within * within;
        let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
        while let Some((a, b)) = stack.pop() {
            let (na, nb) = (self.nodes[a], other.nodes[b]);
            if box_distance2(&na, &nb) > w2 {
                continue;
            }
            match (na.count > 0, nb.count > 0) {
                (true, true) => {
                    for i in &self.order[na.start as usize..(na.start + na.count) as usize] {
                        let t1 = &self.tris[*i as usize];
                        let hit = other.order[nb.start as usize..(nb.start + nb.count) as usize]
                            .iter()
                            .any(|j| tri_distance2(t1, &other.tris[*j as usize]) <= w2);
                        if hit {
                            found.push(*i);
                        }
                    }
                }
                (false, true) => {
                    stack.push((na.start as usize, b));
                    stack.push((na.right as usize, b));
                }
                (true, false) => {
                    stack.push((a, nb.start as usize));
                    stack.push((a, nb.right as usize));
                }
                (false, false) => {
                    if size(&na) >= size(&nb) {
                        stack.push((na.start as usize, b));
                        stack.push((na.right as usize, b));
                    } else {
                        stack.push((a, nb.start as usize));
                        stack.push((a, nb.right as usize));
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        let step = (found.len() as f64 / max.max(1) as f64).max(1.0);
        let mut out = Vec::new();
        let mut at = 0.0;
        while (at as usize) < found.len() && out.len() < max {
            out.push(self.tris[found[at as usize] as usize]);
            at += step;
        }
        out
    }

    /// The least distance to the other mesh (see [`MeshPair`]); the search stops as soon as a distance of at most `stop_at` is found, or two triangles cross.
    pub fn pair(&self, other: &MeshTree, cutoff: f64, stop_at: f64) -> MeshPair {
        let mut best = MeshPair {
            distance: cutoff,
            crossing: false,
            depth: 0.0,
        };
        if self.is_empty() || other.is_empty() {
            return best;
        }
        // the traversal keeps the best distance squared
        let mut best2 = cutoff * cutoff;
        let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
        while let Some((a, b)) = stack.pop() {
            let (na, nb) = (self.nodes[a], other.nodes[b]);
            let bd = box_distance2(&na, &nb);
            // once the surfaces are known to cross, the nodes that overlap are all searched (for the depth), the others are not needed
            if (best.crossing && bd > 0.0) || (!best.crossing && bd >= best2) {
                continue;
            }
            match (na.count > 0, nb.count > 0) {
                (true, true) => {
                    for i in &self.order[na.start as usize..(na.start + na.count) as usize] {
                        for j in &other.order[nb.start as usize..(nb.start + nb.count) as usize] {
                            let (t1, t2) = (&self.tris[*i as usize], &other.tris[*j as usize]);
                            if crosses(t1, t2) {
                                best.crossing = true;
                                best.distance = 0.0;
                                best2 = 0.0;
                                // how deep: the end of a crossing edge that lies behind the other triangle, as far from the surface of the other mesh as it is
                                for p in behind_ends(t1, t2) {
                                    best.depth = best.depth.max(other.point_distance(p));
                                }
                                for p in behind_ends(t2, t1) {
                                    best.depth = best.depth.max(self.point_distance(p));
                                }
                                continue;
                            }
                            if best.crossing {
                                continue;
                            }
                            let d2 = tri_distance2(t1, t2);
                            if d2 < best2 {
                                best2 = d2;
                                best.distance = d2.sqrt();
                                if best.distance <= stop_at {
                                    return best;
                                }
                            }
                        }
                    }
                }
                // the node with the larger box is opened (a leaf cannot be)
                (false, true) => {
                    stack.push((na.start as usize, b));
                    stack.push((na.right as usize, b));
                }
                (true, false) => {
                    stack.push((a, nb.start as usize));
                    stack.push((a, nb.right as usize));
                }
                (false, false) => {
                    if size(&na) >= size(&nb) {
                        stack.push((na.start as usize, b));
                        stack.push((na.right as usize, b));
                    } else {
                        stack.push((a, nb.start as usize));
                        stack.push((a, nb.right as usize));
                    }
                }
            }
        }
        best
    }
}

/// A ray from `o` in the direction `d` (forward only) passes through the triangle (Moller and Trumbore).
fn ray_hits(o: DVec3, d: DVec3, t: &[DVec3; 3]) -> bool {
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let h = d.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-14 {
        return false;
    }
    let f = 1.0 / a;
    let s = o - t[0];
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = f * d.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    f * e2.dot(q) > 1e-9
}

/// The ends of the edges of `t` that cut through `other` and lie behind it (on the inner side of the outward triangle).
fn behind_ends(t: &[DVec3; 3], other: &[DVec3; 3]) -> Vec<DVec3> {
    let n = (other[1] - other[0])
        .cross(other[2] - other[0])
        .normalize_or_zero();
    let mut out = Vec::new();
    for i in 0..3 {
        let (p, q) = (t[i], t[(i + 1) % 3]);
        if segment_crosses_tri(p, q, other) {
            for v in [p, q] {
                if (v - other[0]).dot(n) < 0.0 {
                    out.push(v);
                }
            }
        }
    }
    out
}

fn size(n: &Node) -> f64 {
    (n.hi - n.lo).length_squared()
}

fn box_distance2(a: &Node, b: &Node) -> f64 {
    let d = (a.lo - b.hi).max(b.lo - a.hi).max(DVec3::ZERO);
    d.length_squared()
}

/// The squared distance of a point to a triangle (the closest point by the regions of the triangle, after Ericson).
fn point_tri2(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length_squared();
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v - p).length_squared();
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w - p).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w - p).length_squared();
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w - p).length_squared()
}

/// The squared distance of two segments.
fn segment_segment2(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> f64 {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);
    let eps = 1e-18;
    let (s, t);
    if a <= eps && e <= eps {
        return r.length_squared();
    }
    if a <= eps {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= eps {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s0 = if denom > eps * a * e {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    ((p1 + d1 * s) - (p2 + d2 * t)).length_squared()
}

/// The squared distance of two triangles that do not cross: the least of the vertex-triangle and edge-edge distances.
fn tri_distance2(t1: &[DVec3; 3], t2: &[DVec3; 3]) -> f64 {
    let mut best = f64::MAX;
    for p in t1 {
        best = best.min(point_tri2(*p, t2));
    }
    for p in t2 {
        best = best.min(point_tri2(*p, t1));
    }
    for i in 0..3 {
        for j in 0..3 {
            best = best.min(segment_segment2(t1[i], t1[(i + 1) % 3], t2[j], t2[(j + 1) % 3]));
        }
    }
    best
}

/// A segment `p`-`q` cuts through the triangle (not along its plane, and not only with its ends).
fn segment_crosses_tri(p: DVec3, q: DVec3, t: &[DVec3; 3]) -> bool {
    let dir = q - p;
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let h = dir.cross(e2);
    let a = e1.dot(h);
    let scale = (dir.length() * e1.length() * e2.length()).max(1e-300);
    if a.abs() < 1e-9 * scale {
        return false;
    }
    let f = 1.0 / a;
    let s = p - t[0];
    let u = f * s.dot(h);
    // the edge may hit the triangle on its own edge (the diagonal of a face that two boxes share the middle of): the hit counts; the ends of the segment do not (a segment that only reaches the plane touches)
    let inside = 1e-9;
    if u < -inside || u > 1.0 + inside {
        return false;
    }
    let qv = s.cross(e1);
    let v = f * dir.dot(qv);
    if v < -inside || u + v > 1.0 + inside {
        return false;
    }
    let tt = f * e2.dot(qv);
    let margin = 1e-6;
    tt > margin && tt < 1.0 - margin
}

/// Two triangles cross each other properly: an edge of one cuts through the inside of the other.
fn crosses(t1: &[DVec3; 3], t2: &[DVec3; 3]) -> bool {
    for i in 0..3 {
        if segment_crosses_tri(t1[i], t1[(i + 1) % 3], t2) || segment_crosses_tri(t2[i], t2[(i + 1) % 3], t1)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn cube(c: Vec3, h: f32) -> Mesh {
        let p = |x: f32, y: f32, z: f32| c + Vec3::new(x, y, z) * h;
        let positions = vec![
            p(-1.0, -1.0, -1.0),
            p(1.0, -1.0, -1.0),
            p(1.0, 1.0, -1.0),
            p(-1.0, 1.0, -1.0),
            p(-1.0, -1.0, 1.0),
            p(1.0, -1.0, 1.0),
            p(1.0, 1.0, 1.0),
            p(-1.0, 1.0, 1.0),
        ];
        let indices = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0,
            4, 3, 4, 7,
        ];
        Mesh {
            positions,
            indices,
            ..Default::default()
        }
    }

    #[test]
    fn two_cubes_apart_touching_and_cutting_through_each_other() {
        let a = MeshTree::new(&cube(Vec3::ZERO, 5.0));
        // 3 mm between the faces
        let b = MeshTree::new(&cube(Vec3::new(13.0, 0.0, 0.0), 5.0));
        let r = a.pair(&b, 100.0, 0.0);
        assert!((r.distance - 3.0).abs() < 1e-9 && !r.crossing, "{r:?}");
        // a cutoff nearer than the distance: the cutoff is the answer
        assert_eq!(a.pair(&b, 2.0, 0.0).distance, 2.0);
        // touching with a face
        let t = MeshTree::new(&cube(Vec3::new(10.0, 0.0, 0.0), 5.0));
        let r = a.pair(&t, 100.0, 0.0);
        assert!(r.distance < 1e-9 && !r.crossing, "{r:?}");
        // cutting through (a cube moved half way in)
        let o = MeshTree::new(&cube(Vec3::new(5.0, 2.0, 1.0), 5.0));
        let r = a.pair(&o, 100.0, 0.0);
        assert!(r.crossing && r.distance == 0.0, "{r:?}");
        // a cube that cuts 5 mm into the other: the depth is about that
        assert!(r.depth > 4.0 && r.depth < 12.0, "{r:?}");
    }

    #[test]
    fn a_point_is_inside_a_closed_mesh_or_not() {
        let a = MeshTree::new(&cube(Vec3::ZERO, 5.0));
        assert!(a.contains(DVec3::new(0.3, 0.2, 0.1)));
        assert!(a.contains(DVec3::new(4.9, -4.9, 4.9)));
        assert!(!a.contains(DVec3::new(5.1, 0.0, 0.0)));
        assert!(!a.contains(DVec3::new(0.0, 0.0, 9.0)));
    }

    #[test]
    fn a_tree_over_many_triangles_finds_the_same_distance_as_the_brute_force() {
        // a grid of small cubes against another, moved a little: compare with all the pairs
        let mut m1 = Mesh::default();
        let mut m2 = Mesh::default();
        for i in 0..6 {
            for j in 0..6 {
                let c1 = cube(Vec3::new(i as f32 * 4.0, j as f32 * 4.0, 0.0), 1.0);
                let c2 = cube(
                    Vec3::new(
                        i as f32 * 4.0 + 1.3,
                        j as f32 * 4.0 + 0.7,
                        12.0 + (i + j) as f32 * 0.31,
                    ),
                    1.0,
                );
                for (m, c) in [(&mut m1, c1), (&mut m2, c2)] {
                    let base = m.positions.len() as u32;
                    m.positions.extend(c.positions);
                    m.indices.extend(c.indices.iter().map(|k| k + base));
                }
            }
        }
        let (t1, t2) = (MeshTree::new(&m1), MeshTree::new(&m2));
        let fast = t1.pair(&t2, 1000.0, 0.0);
        let mut brute = f64::MAX;
        for a in &t1.tris {
            for b in &t2.tris {
                brute = brute.min(tri_distance2(a, b));
            }
        }
        assert!(
            (fast.distance - brute.sqrt()).abs() < 1e-9,
            "{} {}",
            fast.distance,
            brute.sqrt()
        );
    }
}

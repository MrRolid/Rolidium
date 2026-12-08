// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
use crate::nat::MeshData;
use glam::Vec3;
use std::io::Write;

/// What the mesh of a body says about its shape (see [`Mesh::topology`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Topology {
    /// No edge belongs to one triangle only.
    pub closed: bool,
    pub open_edges: usize,
    /// Separate pieces of the surface.
    pub pieces: usize,
    /// Pieces that enclose material.
    pub parts: usize,
    /// Pieces that enclose an empty space inside the body.
    pub cavities: usize,
    /// Holes that go right through the body (the genus of its surface).
    pub through_holes: usize,
}

/// One topological edge as a polyline.
#[derive(Debug, Clone)]
pub struct EdgePolyline {
    pub edge: crate::EdgeId,
    pub points: Vec<Vec3>,
    /// The two faces continue each other smoothly here (or it is the seam of one face): drawn faintly.
    pub smooth: bool,
}

/// Triangulated solid. Triangles carry the index of the B-rep face they came from.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// One face index per triangle.
    pub tri_face: Vec<u32>,
    pub edges: Vec<EdgePolyline>,
    /// The largest distance (mm) of the triangles and of the edge polylines from the exact shape that this mesh was made for;
    /// 0 when not known.
    pub deflection: f64,
    /// The linear deflection (mm) each B-rep face was asked for (0 when not known); the faces outside the view are coarser.
    pub face_deflection: Vec<f64>,
    /// The deflection the display wanted for each face when it was last meshed (what the program compares with the zoom to decide whether
    /// a face needs a new mesh). It differs from `face_deflection` where a limit (the budget of triangles, the step of one pass) held the
    /// mesh back; empty when not known (then `face_deflection` is used).
    pub face_asked: Vec<f64>,
}

impl Mesh {
    /// The mesh moved as a whole (the movement of `Solid::moved`): the same triangles at the new place.
    pub fn moved(&self, from: &crate::MovedFrom) -> Mesh {
        let q = from.turn();
        let point = |p: &Vec3| from.point(p.as_dvec3()).as_vec3();
        let vector = |v: &Vec3| (q * v.as_dvec3()).as_vec3();
        Mesh {
            positions: self.positions.iter().map(point).collect(),
            normals: self.normals.iter().map(vector).collect(),
            indices: self.indices.clone(),
            tri_face: self.tri_face.clone(),
            edges: self
                .edges
                .iter()
                .map(|e| EdgePolyline {
                    edge: e.edge,
                    points: e.points.iter().map(point).collect(),
                    smooth: e.smooth,
                })
                .collect(),
            deflection: self.deflection,
            face_deflection: self.face_deflection.clone(),
            face_asked: self.face_asked.clone(),
        }
    }
}

fn vec3s(f: &[f32]) -> Vec<Vec3> {
    f.as_chunks::<3>()
        .0
        .iter()
        .map(|c| Vec3::new(c[0], c[1], c[2]))
        .collect()
}

impl Mesh {
    pub(crate) fn from_native(m: MeshData) -> Mesh {
        let pts = vec3s(&m.edge_points);
        let edges = m
            .edge_ids
            .iter()
            .enumerate()
            .map(|(i, &id)| EdgePolyline {
                edge: crate::EdgeId(id),
                points: pts[m.edge_offsets[i] as usize..m.edge_offsets[i + 1] as usize].to_vec(),
                smooth: m.edge_smooth.get(i).copied().unwrap_or(0) == 1,
            })
            .collect();
        Mesh {
            positions: vec3s(&m.positions),
            normals: vec3s(&m.normals),
            indices: m.indices,
            tri_face: m.tri_face,
            edges,
            deflection: 0.0,
            face_deflection: Vec::new(),
            face_asked: Vec::new(),
        }
    }

    /// The number of triangles of each of `faces` B-rep faces.
    pub fn triangles_per_face(&self, faces: usize) -> Vec<usize> {
        let mut n = vec![0usize; faces];
        for f in &self.tri_face {
            if let Some(c) = n.get_mut(*f as usize) {
                *c += 1;
            }
        }
        n
    }

    /// The area of the triangles of every face (`faces` entries).
    pub fn area_per_face(&self, faces: usize) -> Vec<f64> {
        let mut a = vec![0.0f64; faces];
        for (t, tri) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            let Some(slot) = a.get_mut(self.tri_face[t] as usize) else {
                continue;
            };
            let p = |i: u32| self.positions[i as usize].as_dvec3();
            *slot += 0.5 * (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0])).length();
        }
        a
    }

    /// This mesh with the faces marked in `mask` (and the edges in `part`) taken from `part`, a mesh of those faces only.
    pub fn merged_with(&self, part: &Mesh, mask: &[u8]) -> Mesh {
        let mut out = Mesh {
            positions: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            tri_face: Vec::new(),
            edges: Vec::new(),
            deflection: self.deflection,
            face_deflection: Vec::new(),
            face_asked: Vec::new(),
        };
        // the triangles of the faces that are kept (their vertices are copied as they are used)
        let mut remap: Vec<u32> = vec![u32::MAX; self.positions.len()];
        for (t, tri) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            let f = self.tri_face[t] as usize;
            if mask.get(f) == Some(&1) {
                continue;
            }
            for &i in tri {
                let slot = &mut remap[i as usize];
                if *slot == u32::MAX {
                    *slot = out.positions.len() as u32;
                    out.positions.push(self.positions[i as usize]);
                    out.normals.push(self.normals[i as usize]);
                }
                out.indices.push(*slot);
            }
            out.tri_face.push(f as u32);
        }
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&part.positions);
        out.normals.extend_from_slice(&part.normals);
        out.indices.extend(part.indices.iter().map(|i| i + base));
        out.tri_face.extend_from_slice(&part.tri_face);
        // the edges: the new polylines replace the old ones with the same edge
        let new_ids: std::collections::HashSet<u32> = part.edges.iter().map(|e| e.edge.0).collect();
        out.edges = self
            .edges
            .iter()
            .filter(|e| !new_ids.contains(&e.edge.0))
            .cloned()
            .collect();
        out.edges.extend(part.edges.iter().cloned());
        out
    }

    /// Adds the triangles of `other` (used to write several bodies into one STL file).
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices.extend(other.indices.iter().map(|i| i + base));
        self.tri_face.extend_from_slice(&other.tri_face);
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// The number of edges that only one triangle has (after the vertices that lie at the same place are taken for one): a closed mesh has none. The faces of a solid are meshed one by one, so a face
    /// whose mesh does not reach the mesh of its neighbour leaves such edges: a hole in the exported file. The places are compared within a millionth of the size of the mesh (at least a
    /// thousandth of a millimetre).
    pub fn open_edges(&self) -> usize {
        use std::collections::HashMap;
        if self.indices.is_empty() {
            return 0;
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &self.positions {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let cell = ((hi - lo).max_element() * 1e-6).max(1e-3);
        let mut ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut weld: Vec<u32> = Vec::with_capacity(self.positions.len());
        for p in &self.positions {
            let key = (
                (p.x / cell).round() as i64,
                (p.y / cell).round() as i64,
                (p.z / cell).round() as i64,
            );
            let n = ids.len() as u32;
            weld.push(*ids.entry(key).or_insert(n));
        }
        let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            let v = [weld[t[0] as usize], weld[t[1] as usize], weld[t[2] as usize]];
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                if a == b {
                    continue;
                }
                *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        uses.values().filter(|n| **n % 2 == 1).count()
    }

    /// Binary STL (80-byte header, little-endian). Facet normals are computed from the triangle.
    pub fn write_stl_binary<W: Write>(&self, w: &mut W) -> std::io::Result<()> {
        let mut header = [0u8; 80];
        let tag = b"Rolidium binary STL";
        header[..tag.len()].copy_from_slice(tag);
        w.write_all(&header)?;
        w.write_all(&(self.triangle_count() as u32).to_le_bytes())?;
        for t in self.indices.as_chunks::<3>().0 {
            let a = self.positions[t[0] as usize];
            let b = self.positions[t[1] as usize];
            let c = self.positions[t[2] as usize];
            let n = (b - a).cross(c - a).normalize_or_zero();
            for v in [n, a, b, c] {
                for x in v.to_array() {
                    w.write_all(&x.to_le_bytes())?;
                }
            }
            w.write_all(&[0u8, 0u8])?;
        }
        Ok(())
    }

    /// ASCII STL.
    pub fn write_stl_ascii<W: Write>(&self, w: &mut W) -> std::io::Result<()> {
        writeln!(w, "solid rolidium")?;
        for t in self.indices.as_chunks::<3>().0 {
            let a = self.positions[t[0] as usize];
            let b = self.positions[t[1] as usize];
            let c = self.positions[t[2] as usize];
            let n = (b - a).cross(c - a).normalize_or_zero();
            writeln!(w, "  facet normal {:e} {:e} {:e}", n.x, n.y, n.z)?;
            writeln!(w, "    outer loop")?;
            for v in [a, b, c] {
                writeln!(w, "      vertex {:e} {:e} {:e}", v.x, v.y, v.z)?;
            }
            writeln!(w, "    endloop")?;
            writeln!(w, "  endfacet")?;
        }
        writeln!(w, "endsolid rolidium")
    }

    /// What the mesh says about the shape of the body: whether it is closed, how many separate pieces it has (a part is a piece that encloses material, a cavity a piece that
    /// encloses an empty space inside the body), and how many holes go through it (the genus of the surface, from the Euler characteristic V - E + F = 2 (pieces - holes)).
    pub fn topology(&self) -> Topology {
        use std::collections::HashMap;
        let n = self.positions.len();
        if n == 0 || self.indices.is_empty() {
            return Topology::default();
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &self.positions {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let cell = ((hi - lo).max_element() * 1e-6).max(1e-3);
        let mut ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut weld: Vec<u32> = Vec::with_capacity(n);
        for p in &self.positions {
            let key = (
                (p.x / cell).round() as i64,
                (p.y / cell).round() as i64,
                (p.z / cell).round() as i64,
            );
            let k = ids.len() as u32;
            weld.push(*ids.entry(key).or_insert(k));
        }
        let nv = ids.len();
        let mut parent: Vec<u32> = (0..nv as u32).collect();
        fn find(p: &mut [u32], mut x: u32) -> u32 {
            while p[x as usize] != x {
                p[x as usize] = p[p[x as usize] as usize];
                x = p[x as usize];
            }
            x
        }
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        for t in self.indices.as_chunks::<3>().0 {
            let v = [weld[t[0] as usize], weld[t[1] as usize], weld[t[2] as usize]];
            if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
                continue;
            }
            tris.push(v);
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra as usize] = rb;
                }
            }
        }
        let open = edges.values().filter(|c| **c % 2 == 1).count();
        // the pieces: the vertices and the signed volume of each
        let mut volume: HashMap<u32, f64> = HashMap::new();
        let mut used = std::collections::HashSet::new();
        let mut first_pos: HashMap<u32, Vec3> = HashMap::new();
        for (i, w) in weld.iter().enumerate() {
            first_pos.entry(*w).or_insert(self.positions[i]);
        }
        for t in &tris {
            let root = find(&mut parent, t[0]);
            used.insert(root);
            let (a, b, c) = (first_pos[&t[0]], first_pos[&t[1]], first_pos[&t[2]]);
            *volume.entry(root).or_insert(0.0) += (a.dot(b.cross(c)) / 6.0) as f64;
        }
        let used_vertices: std::collections::HashSet<u32> = tris.iter().flatten().copied().collect();
        let v = used_vertices.len() as i64;
        let e = edges.len() as i64;
        let f = tris.len() as i64;
        let pieces = used.len() as i64;
        let euler = v - e + f;
        let holes = ((2 * pieces - euler) / 2).max(0) as usize;
        let cavities = volume.values().filter(|x| **x < 0.0).count();
        Topology {
            closed: open == 0,
            open_edges: open,
            pieces: pieces as usize,
            parts: pieces as usize - cavities.min(pieces as usize),
            cavities,
            through_holes: holes,
        }
    }

    /// The area of the shadow of the mesh on a plane square to `dir` (the union of all the triangles seen along `dir`), and the size of the shadow in the plane (width, height) along the two axes
    /// that go with `dir`. Exact across each scan line and sampled along them (`rows` lines; the error is of the order of the size divided by `rows`).
    pub fn projected_area(&self, dir: Vec3, rows: usize) -> (f64, [f64; 2]) {
        let d = dir.normalize_or_zero();
        if d == Vec3::ZERO || self.indices.is_empty() {
            return (0.0, [0.0, 0.0]);
        }
        let helper = if d.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let u = d.cross(helper).normalize();
        let v = d.cross(u);
        let pts: Vec<[f64; 2]> = self
            .positions
            .iter()
            .map(|p| [p.dot(u) as f64, p.dot(v) as f64])
            .collect();
        let (mut ylo, mut yhi, mut xlo, mut xhi) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in &pts {
            ylo = ylo.min(p[1]);
            yhi = yhi.max(p[1]);
            xlo = xlo.min(p[0]);
            xhi = xhi.max(p[0]);
        }
        let rows = rows.clamp(50, 20000);
        let dy = (yhi - ylo) / rows as f64;
        if dy <= 0.0 {
            return (0.0, [xhi - xlo, yhi - ylo]);
        }
        let mut lines: Vec<Vec<(f64, f64)>> = vec![Vec::new(); rows];
        for t in self.indices.as_chunks::<3>().0 {
            let q = [pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]];
            let (tlo, thi) = (
                q[0][1].min(q[1][1]).min(q[2][1]),
                q[0][1].max(q[1][1]).max(q[2][1]),
            );
            if thi - tlo < 1e-12 {
                continue;
            }
            let r0 = (((tlo - ylo) / dy).floor().max(0.0)) as usize;
            let r1 = ((((thi - ylo) / dy).ceil()) as usize).min(rows);
            for (r, line) in lines.iter_mut().enumerate().take(r1).skip(r0) {
                let y = ylo + (r as f64 + 0.5) * dy;
                if y < tlo || y > thi {
                    continue;
                }
                let mut xs: Vec<f64> = Vec::with_capacity(2);
                for k in 0..3 {
                    let (a, b) = (q[k], q[(k + 1) % 3]);
                    if (a[1] <= y && b[1] > y) || (b[1] <= y && a[1] > y) {
                        let s = (y - a[1]) / (b[1] - a[1]);
                        xs.push(a[0] + s * (b[0] - a[0]));
                    }
                }
                if xs.len() == 2 {
                    line.push((xs[0].min(xs[1]), xs[0].max(xs[1])));
                }
            }
        }
        let mut area = 0.0;
        for mut line in lines {
            line.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut end = f64::MIN;
            let mut len = 0.0;
            for (a, b) in line {
                let a = a.max(end);
                if b > a {
                    len += b - a;
                    end = b;
                }
            }
            area += len * dy;
        }
        (area, [xhi - xlo, yhi - ylo])
    }

    /// Signed volume of the triangle mesh (positive for a correctly oriented closed mesh).
    pub fn signed_volume(&self) -> f64 {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let a = self.positions[t[0] as usize].as_dvec3();
                let b = self.positions[t[1] as usize].as_dvec3();
                let c = self.positions[t[2] as usize].as_dvec3();
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }
}

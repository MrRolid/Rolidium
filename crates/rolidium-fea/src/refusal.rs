// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Why a calculation was not started or did not end, said truly (D179): a mesh that does not fit in the memory, a mesh that falls apart into parts that are not held,
//! a body that the supports do not hold, a system that cannot be solved although they do, a meshing that failed. Every message is a pattern with `{}` and the values,
//! so that the window can say it in its language, and it carries what the window can offer (a size of the elements that fits) or show (the parts of the mesh).

use crate::mesh::{FeaError, TetMesh};
use crate::surface::V3;

/// The mesh does not fit in the memory (the values: the size of the elements, the nodes, the memory needed, the memory free, the size that fits).
pub const MEMORY: &str = "The mesh of elements of {} mm has {} nodes: the calculation needs about {} of memory and the machine has {} free (the need with 15 % added and 1 GB left to the system must fit), so it was not started. Elements of {} mm or more fit";
/// The same for the simpler lattice mesh made when the mesh generator failed (the values: the error of the mesh generator, then as `MEMORY`).
pub const LATTICE_MEMORY: &str = "The meshing failed ({}). The simpler lattice mesh of elements of {} mm has {} nodes: the calculation needs about {} of memory and the machine has {} free (the need with 15 % added and 1 GB left to the system must fit), so it was not started. Use elements of {} mm or more, or simplify the body (for example without the thread)";
/// The factor of the matrix does not fit (the values: the nodes, the numbers of the factor in millions, the memory needed, the memory free, the size that fits).
pub const FACTOR_MEMORY: &str = "The mesh has {} nodes and the factor of its matrix {} million numbers: the calculation needs about {} of memory and the machine has {} free, so it was not finished. Elements of {} mm or more fit";
/// The mesh falls apart (the values: the parts, the elements of the largest, the parts that are not held, what they are).
pub const PARTS: &str = "The mesh falls apart into {} parts that do not hold together (the largest has {} elements); {} of them are not held by any support and can move freely, so the system cannot be solved: {}. The parts are shown in the view. Smaller elements or a simpler body (for example without the thread) keep the mesh together";
/// The supports do not hold the body (the values: the held nodes, the nodes, the movements that nothing stops).
pub const RIGID: &str = "The body can move as a whole: the supports hold {} nodes of the mesh of {} and nothing stops {} (a fixed face holds the body in all directions; a face that only slides holds it in the directions that it takes away)";
/// The supports hold the body, yet the factorisation failed (the values: the held nodes, the nodes).
pub const NUMERIC: &str = "The system of the calculation cannot be solved although the supports hold the body ({} nodes of the mesh of {} are held): the mesh has elements that are too flat, or the numbers lost their precision. Other elements (smaller, or a little larger) or a simpler body (for example without the thread) help";
/// The warning that goes with "Calculate anyway" (D181).
pub const ANYWAY_WARNING: &str = "The calculation does not fit in the free memory: the computer may slow down very much while other programs are moved to the swap, or the system may end the program. Save the document first";
/// The estimate is larger than the physical memory of the machine: nothing to start anyway (the values: the memory needed, the physical memory).
pub const NEVER_NOTE: &str = "The calculation needs about {} and the machine has {} of memory in all: it cannot be calculated here with these elements";

/// The guard of the memory ended the calculation before its first mesh was done (R3-7; the values: the memory that was still free).
pub const LOW_MEMORY: &str = "The strength analysis was stopped: the computer was running out of memory ({} free). Use larger elements, or close other programs";

/// The thread of the factorisation ended without a result (the values: what it said).
pub const STOPPED: &str =
    "The calculation stopped without a result ({}): the memory may have run out. Use larger elements";
/// The mesh generator failed and no other mesh could be made (the values: what failed).
pub const MESH_FAILED: &str =
    "The meshing failed: {}. Use larger elements or simplify the body (for example without the thread)";
/// The note of a calculation on the lattice mesh (the values: the error of the mesh generator).
pub const LATTICE_NOTE: &str = "The mesh generator did not mesh this surface ({}); the simpler lattice mesh is used. If the result looks wrong, use larger elements or simplify the body (for example without the thread)";

/// The words of the movements that the supports may leave free (`RIGID`), listed for the translation.
pub const MOVEMENTS: [&str; 6] = [
    "the movement along X",
    "the movement along Y",
    "the movement along Z",
    "the turn about X",
    "the turn about Y",
    "the turn about Z",
];

/// A part of a mesh that falls apart: where it is, how big, how many elements, whether a support holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshPart {
    pub centre: V3,
    pub radius: f64,
    pub elements: usize,
    pub held: bool,
}

/// A calculation that was refused or failed: the pattern and its values, a size of the elements that fits, the parts of the mesh to show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Refusal {
    pub pattern: &'static str,
    pub values: Vec<String>,
    pub suggested_size: Option<f64>,
    pub parts: Vec<MeshPart>,
    /// A refusal for the memory: the memory needed and the memory free (MB).
    pub memory: Option<(f64, f64)>,
    /// The calculation does not fit in the free memory but its estimate is below the physical memory: "Calculate anyway" may start it (D181).
    pub anyway: bool,
}

impl Refusal {
    pub fn text(&self) -> String {
        fill(self.pattern, &self.values)
    }
}

/// The pattern with its values put in.
pub fn fill(pattern: &str, values: &[String]) -> String {
    let mut out = String::new();
    for (i, piece) in pattern.split("{}").enumerate() {
        if i > 0 {
            out.push_str(values.get(i - 1).map_or("", |s| s.as_str()));
        }
        out.push_str(piece);
    }
    out
}

static LAST: std::sync::Mutex<Option<(String, Refusal)>> = std::sync::Mutex::new(None);

/// Keeps the refusal for the window (`refusal_for`) and gives the error with its text.
pub fn refuse(r: Refusal) -> FeaError {
    let text = r.text();
    if let Ok(mut g) = LAST.lock() {
        *g = Some((text.clone(), r));
    }
    FeaError::Invalid(text)
}

/// The refusal whose text is `error` (the last one made), for the window: the pattern and the values to translate, the size to offer, the parts to show.
pub fn refusal_for(error: &str) -> Option<Refusal> {
    let g = LAST.lock().ok()?;
    g.as_ref()
        .filter(|(t, _)| error.contains(t.as_str()))
        .map(|(_, r)| r.clone())
}

/// Memory as a text: GB above one GB, else MB.
pub fn memory_text(mb: f64) -> String {
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{:.0} MB", mb)
    }
}

/// The size of the elements at which a mesh of `nodes` nodes made with elements of `size` would need `fits_mb`, rounded up to two digits. The nodes grow with the cube of one
/// over the size in a block but slower where faces narrower than the elements keep their own size (a body with a thread: the power 1.85 between two sizes): the
/// power 1.8 is taken, so that the size offered is never refused again (D181: it errs to the larger size; `fits_mb` is `machine::usable_memory_mb` of the free memory).
pub fn size_that_fits(size: f64, nodes: usize, fits_mb: f64, scale: f64) -> f64 {
    let ok = crate::machine::nodes_for_memory(fits_mb / scale.max(1.0)).max(1000) as f64;
    let h = size * (nodes as f64 / ok).powf(1.0 / 1.8).max(1.0) * 1.05;
    let digits = 10f64.powf(h.log10().floor() - 1.0);
    (h / digits).ceil() * digits
}

/// The parts of `mesh` (`crate::mesh::parts`) with whether a node of each is held.
pub fn mesh_parts(mesh: &TetMesh, held_node: &[bool]) -> Vec<MeshPart> {
    let (part, count) = crate::mesh::parts(mesh);
    let mut lo = vec![[f64::MAX; 3]; count.len()];
    let mut hi = vec![[f64::MIN; 3]; count.len()];
    let mut held = vec![false; count.len()];
    for (e, t) in mesh.tets.iter().enumerate() {
        let p = part[e] as usize;
        for &n in &t[..4] {
            let x = mesh.nodes[n as usize];
            for c in 0..3 {
                lo[p][c] = lo[p][c].min(x[c]);
                hi[p][c] = hi[p][c].max(x[c]);
            }
        }
        if t.iter().any(|&n| held_node[n as usize]) {
            held[p] = true;
        }
    }
    (0..count.len())
        .map(|p| MeshPart {
            centre: [
                0.5 * (lo[p][0] + hi[p][0]),
                0.5 * (lo[p][1] + hi[p][1]),
                0.5 * (lo[p][2] + hi[p][2]),
            ],
            radius: 0.5
                * ((hi[p][0] - lo[p][0]).powi(2)
                    + (hi[p][1] - lo[p][1]).powi(2)
                    + (hi[p][2] - lo[p][2]).powi(2))
                .sqrt(),
            elements: count[p],
            held: held[p],
        })
        .collect()
}

/// The movements of a body as a whole that the held degrees of freedom of the nodes `nodes` do not stop: the indices of `MOVEMENTS` (a free movement that is a mix is named by
/// its largest part). Every held degree of freedom (a node, a direction) stops the rigid movements whose value there is not zero; the movements that no held degree stops are the
/// null space of the sum of the outer products of those values (a matrix 6 x 6).
pub fn free_movements(positions: &[V3], held: &[bool], nodes: &[usize]) -> Vec<usize> {
    if nodes.is_empty() {
        return Vec::new();
    }
    // about the centre, in units of the size of the part, so that the turns and the movements weigh alike
    let mut c = [0.0; 3];
    for &n in nodes {
        for k in 0..3 {
            c[k] += positions[n][k];
        }
    }
    for v in &mut c {
        *v /= nodes.len() as f64;
    }
    let mut l = 0.0f64;
    for &n in nodes {
        for k in 0..3 {
            l = l.max((positions[n][k] - c[k]).abs());
        }
    }
    let l = l.max(1e-9);
    let mut m = [[0.0f64; 6]; 6];
    for &n in nodes {
        let x = [
            (positions[n][0] - c[0]) / l,
            (positions[n][1] - c[1]) / l,
            (positions[n][2] - c[2]) / l,
        ];
        for d in 0..3 {
            if !held[3 * n + d] {
                continue;
            }
            // the value of the six movements in the direction d at x: a movement along d gives 1; a turn about axis a gives (e_a x x)_d = (x x e_d)_a
            let mut r = [0.0; 6];
            r[d] = 1.0;
            let e = {
                let mut e = [0.0; 3];
                e[d] = 1.0;
                e
            };
            let xe = crate::surface::cross(x, e);
            r[3..6].copy_from_slice(&xe);
            for i in 0..6 {
                for j in 0..6 {
                    m[i][j] += r[i] * r[j];
                }
            }
        }
    }
    let (values, vectors) = jacobi6(m);
    let top = values.iter().cloned().fold(0.0f64, f64::max);
    let mut free = Vec::new();
    for k in 0..6 {
        if values[k] <= 1e-9 * top.max(1e-300) || top == 0.0 {
            let v = vectors[k];
            let i = (0..6)
                .max_by(|&a, &b| v[a].abs().total_cmp(&v[b].abs()))
                .unwrap_or(0);
            if !free.contains(&i) {
                free.push(i);
            }
        }
    }
    free.sort_unstable();
    free
}

/// The eigenvalues and the eigenvectors of a symmetric 6 x 6 matrix (the rotations of Jacobi).
fn jacobi6(mut a: [[f64; 6]; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
    let mut v = [[0.0f64; 6]; 6];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..100 {
        let mut off = 0.0;
        for i in 0..6 {
            for j in i + 1..6 {
                off += a[i][j] * a[i][j];
            }
        }
        if off < 1e-30 {
            break;
        }
        for p in 0..6 {
            for q in p + 1..6 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let cs = 1.0 / (t * t + 1.0).sqrt();
                let sn = t * cs;
                for k in 0..6 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = cs * akp - sn * akq;
                    a[k][q] = sn * akp + cs * akq;
                }
                for k in 0..6 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = cs * apk - sn * aqk;
                    a[q][k] = sn * apk + cs * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = cs * vkp - sn * vkq;
                    row[q] = sn * vkp + cs * vkq;
                }
            }
        }
    }
    let values = [a[0][0], a[1][1], a[2][2], a[3][3], a[4][4], a[5][5]];
    // the eigenvector k is the column k of v
    let mut vectors = [[0.0; 6]; 6];
    for k in 0..6 {
        for i in 0..6 {
            vectors[k][i] = v[i][k];
        }
    }
    (values, vectors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_nodes() -> Vec<V3> {
        let mut p = Vec::new();
        for x in 0..3 {
            for y in 0..3 {
                for z in 0..3 {
                    p.push([x as f64, y as f64, z as f64]);
                }
            }
        }
        p
    }

    #[test]
    fn a_fixed_face_stops_everything_and_a_sliding_face_leaves_its_plane() {
        let p = cube_nodes();
        let all: Vec<usize> = (0..p.len()).collect();
        // the face z = 0 fixed
        let mut held = vec![false; 3 * p.len()];
        for (i, q) in p.iter().enumerate() {
            if q[2] == 0.0 {
                held[3 * i..3 * i + 3].fill(true);
            }
        }
        assert!(free_movements(&p, &held, &all).is_empty());
        // the face z = 0 held only in z: free are the movements along x and y and the turn about z
        let mut held = vec![false; 3 * p.len()];
        for (i, q) in p.iter().enumerate() {
            if q[2] == 0.0 {
                held[3 * i + 2] = true;
            }
        }
        assert_eq!(free_movements(&p, &held, &all), vec![0, 1, 5]);
        // nothing held: all six
        assert_eq!(free_movements(&p, &vec![false; 3 * p.len()], &all).len(), 6);
    }

    #[test]
    fn a_size_that_fits_is_larger_and_rounded() {
        let s = size_that_fits(1.0, 800_000, 4000.0, 1.0);
        assert!(s > 1.0 && s < 3.0, "{s}");
        assert_eq!(s, (s * 100.0).round() / 100.0);
    }
}

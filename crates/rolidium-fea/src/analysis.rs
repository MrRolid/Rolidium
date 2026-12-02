// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The linear static analysis: the stiffness of every element (ten nodes, four integration points), the sparse system with the held nodes taken out, the direct solution by a sparse
//! Cholesky factorisation, and the stress at the nodes (the stress is worked out in every element at the node and the values of the elements that share the node are averaged).
//! The theory is that of any textbook of the finite element method (the isoparametric element, the principle of virtual work); the checks are in `tests/verification.rs`.

use crate::material::Material;
use crate::mesh::{jacobian, mesh_body, FeaError, TetMesh, GAUSS_A, GAUSS_B, TET_EDGES};
use crate::surface::{cross, dot, len, sub, SurfaceMesh, V3};
use std::time::Instant;

/// A face of the body that is held: the components of the movement that are taken away (all three: fixed; one or two: the face slides, which is how a symmetry is said).
#[derive(Debug, Clone, PartialEq)]
pub struct Support {
    pub face: u32,
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Load {
    /// A force in newtons, spread evenly over the face.
    Force { face: u32, force: V3 },
    /// A pressure in megapascals on the face, pressing on it (a negative one pulls).
    Pressure { face: u32, pressure: f64 },
}

/// The part is printed in layers: the axis is the direction of printing (the layers are square to it); `factor` is the strength across the layers as a part of the strength along them.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintSetup {
    pub axis: V3,
    pub factor: f64,
}

#[derive(Debug, Clone)]
pub struct Setup {
    pub material: Material,
    /// The size of the elements (mm).
    pub size: f64,
    pub supports: Vec<Support>,
    pub loads: Vec<Load>,
    pub print: Option<PrintSetup>,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub nodes: usize,
    pub elements: usize,
    pub dofs: usize,
    pub mesh_s: f64,
    pub assemble_s: f64,
    pub solve_s: f64,
    pub recover_s: f64,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub mesh: TetMesh,
    /// The movement of every node (mm), three numbers per node.
    pub displacement: Vec<f64>,
    /// The stress at every node (xx, yy, zz, yz, zx, xy; MPa).
    pub stress: Vec<[f64; 6]>,
    /// Von Mises at every node (MPa).
    pub von_mises: Vec<f64>,
    pub max_von_mises: f64,
    pub max_von_mises_at: V3,
    pub max_displacement: f64,
    pub max_displacement_at: V3,
    /// Yield strength over the largest von Mises stress.
    pub safety: f64,
    /// For a printed part: the strength across the layers over the largest tension across them (None when nothing pulls across the layers).
    pub safety_across_layers: Option<f64>,
    /// The sum of the forces that hold the part and the sum of the forces that act on it, to see that they are equal.
    pub reaction: V3,
    pub applied: V3,
    pub stats: Stats,
    pub warnings: Vec<String>,
}

pub fn von_mises(s: &[f64; 6]) -> f64 {
    (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2))
        + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
        .sqrt()
}

fn inverse3(j: &[[f64; 3]; 3], det: f64) -> [[f64; 3]; 3] {
    let id = 1.0 / det;
    [
        [
            (j[1][1] * j[2][2] - j[1][2] * j[2][1]) * id,
            (j[0][2] * j[2][1] - j[0][1] * j[2][2]) * id,
            (j[0][1] * j[1][2] - j[0][2] * j[1][1]) * id,
        ],
        [
            (j[1][2] * j[2][0] - j[1][0] * j[2][2]) * id,
            (j[0][0] * j[2][2] - j[0][2] * j[2][0]) * id,
            (j[0][2] * j[1][0] - j[0][0] * j[1][2]) * id,
        ],
        [
            (j[1][0] * j[2][1] - j[1][1] * j[2][0]) * id,
            (j[0][1] * j[2][0] - j[0][0] * j[2][1]) * id,
            (j[0][0] * j[1][1] - j[0][1] * j[1][0]) * id,
        ],
    ]
}

/// The matrix B (6 x 30) of an element at a point, and the determinant of the Jacobian.
fn strain_matrix(all: &[V3], t: &[u32; 10], l: [f64; 4]) -> ([[f64; 30]; 6], f64) {
    let (j, det, dn) = jacobian(all, t, l);
    let inv = inverse3(&j, det);
    let mut b = [[0.0f64; 30]; 6];
    for n in 0..10 {
        // the gradient with respect to the place: the inverse of the Jacobian times the derivatives with respect to the natural coordinates
        let mut g = [0.0; 3];
        for d in 0..3 {
            for m in 0..3 {
                g[d] += inv[d][m] * dn[n][m];
            }
        }
        let c = 3 * n;
        b[0][c] = g[0];
        b[1][c + 1] = g[1];
        b[2][c + 2] = g[2];
        b[3][c + 1] = g[2];
        b[3][c + 2] = g[1];
        b[4][c] = g[2];
        b[4][c + 2] = g[0];
        b[5][c] = g[1];
        b[5][c + 1] = g[0];
    }
    (b, det)
}

/// The stiffness of one element (30 x 30, row by row).
fn element_stiffness(all: &[V3], t: &[u32; 10], d: &[[f64; 6]; 6]) -> Vec<f64> {
    let mut k = vec![0.0f64; 900];
    for gp in 0..4 {
        let mut l = [GAUSS_A; 4];
        l[gp] = GAUSS_B;
        let (b, det) = strain_matrix(all, t, l);
        let w = det / 24.0;
        // D B
        let mut db = [[0.0f64; 30]; 6];
        for i in 0..6 {
            for j in 0..6 {
                if d[i][j] != 0.0 {
                    for c in 0..30 {
                        db[i][c] += d[i][j] * b[j][c];
                    }
                }
            }
        }
        for r in 0..30 {
            for c in 0..30 {
                let mut s = 0.0;
                for i in 0..6 {
                    s += b[i][r] * db[i][c];
                }
                k[r * 30 + c] += w * s;
            }
        }
    }
    k
}

fn triangle_area_normal(a: V3, b: V3, c: V3) -> (f64, V3) {
    let n = cross(sub(b, a), sub(c, a));
    let l = len(n);
    (
        l / 2.0,
        if l > 0.0 {
            [n[0] / l, n[1] / l, n[2] / l]
        } else {
            [0.0; 3]
        },
    )
}

/// Makes the mesh and solves. `stop` is asked now and then; a `true` ends the work with `Cancelled`.
pub fn analyze(surface: &SurfaceMesh, setup: &Setup, stop: &dyn Fn() -> bool) -> Result<Analysis, FeaError> {
    if setup.supports.is_empty() {
        return Err(FeaError::Invalid(
            "The body is not held anywhere: add a support (a fixed face)".into(),
        ));
    }
    if setup.loads.is_empty() {
        return Err(FeaError::Invalid(
            "Nothing acts on the body: add a force or a pressure on a face".into(),
        ));
    }
    let faces = surface.face_ids();
    for f in setup
        .supports
        .iter()
        .map(|s| s.face)
        .chain(setup.loads.iter().map(|l| match l {
            Load::Force { face, .. } | Load::Pressure { face, .. } => *face,
        }))
    {
        if !faces.contains(&f) {
            return Err(FeaError::Invalid(format!(
                "The body has no face {f} (it has the faces {})",
                list(&faces)
            )));
        }
    }
    // a few threads for the factorisation: with all the threads of a big processor (twenty here) the library spent most of the time waiting for the others on a computer that
    // had other work to do, and the solution took ten times longer than on one thread (measured: 14 s against 0.9 s for 20 000 unknowns)
    faer::set_global_parallelism(faer::Par::rayon(4));
    let t0 = Instant::now();
    let mesh = mesh_body(surface, setup.size, stop)?;
    let mesh_s = t0.elapsed().as_secs_f64();
    let n_nodes = mesh.nodes.len();
    let ndof = 3 * n_nodes;
    let mut warnings = mesh.notes.clone();
    // the faces that hold or load must have elements on them
    for f in setup
        .supports
        .iter()
        .map(|s| s.face)
        .chain(setup.loads.iter().map(|l| match l {
            Load::Force { face, .. } | Load::Pressure { face, .. } => *face,
        }))
    {
        if !mesh.boundary.iter().any(|b| b.face == f) {
            return Err(FeaError::Invalid(format!(
                "No element lies on the face {f}: the elements of {} mm are too big for it, ask for smaller ones",
                setup.size
            )));
        }
    }
    // the held degrees of freedom
    let mut held = vec![false; ndof];
    for s in &setup.supports {
        for b in mesh.boundary.iter().filter(|b| b.face == s.face) {
            for &n in &b.nodes {
                for (c, on) in [s.x, s.y, s.z].iter().enumerate() {
                    if *on {
                        held[3 * n as usize + c] = true;
                    }
                }
            }
        }
    }
    // the forces
    let mut force = vec![0.0f64; ndof];
    let mut applied = [0.0; 3];
    for l in &setup.loads {
        match l {
            Load::Force { face, force: f } => {
                let tris: Vec<_> = mesh.boundary.iter().filter(|b| b.face == *face).collect();
                let area: f64 = tris
                    .iter()
                    .map(|b| {
                        triangle_area_normal(
                            mesh.nodes[b.nodes[0] as usize],
                            mesh.nodes[b.nodes[1] as usize],
                            mesh.nodes[b.nodes[2] as usize],
                        )
                        .0
                    })
                    .sum();
                for b in tris {
                    let (a, _) = triangle_area_normal(
                        mesh.nodes[b.nodes[0] as usize],
                        mesh.nodes[b.nodes[1] as usize],
                        mesh.nodes[b.nodes[2] as usize],
                    );
                    for &n in &b.nodes[3..] {
                        for c in 0..3 {
                            let v = f[c] * a / area / 3.0;
                            force[3 * n as usize + c] += v;
                            applied[c] += v;
                        }
                    }
                }
            }
            Load::Pressure { face, pressure } => {
                for b in mesh.boundary.iter().filter(|b| b.face == *face) {
                    let (a, n) = triangle_area_normal(
                        mesh.nodes[b.nodes[0] as usize],
                        mesh.nodes[b.nodes[1] as usize],
                        mesh.nodes[b.nodes[2] as usize],
                    );
                    for &nd in &b.nodes[3..] {
                        for c in 0..3 {
                            // the pressure presses on the face: against the outward normal
                            let v = -pressure * n[c] * a / 3.0;
                            force[3 * nd as usize + c] += v;
                            applied[c] += v;
                        }
                    }
                }
            }
        }
    }
    // the system without the held degrees of freedom
    let t1 = Instant::now();
    let mut free_index = vec![usize::MAX; ndof];
    let mut nfree = 0usize;
    for i in 0..ndof {
        if !held[i] {
            free_index[i] = nfree;
            nfree += 1;
        }
    }
    if nfree == 0 {
        return Err(FeaError::Invalid("Everything is held".into()));
    }
    let d = setup.material.matrix();
    let mut triplets: Vec<faer::sparse::Triplet<usize, usize, f64>> =
        Vec::with_capacity(mesh.tets.len() * 500);
    for (ei, t) in mesh.tets.iter().enumerate() {
        if ei % 512 == 0 && stop() {
            return Err(FeaError::Cancelled);
        }
        let k = element_stiffness(&mesh.nodes, t, &d);
        let mut dofs = [0usize; 30];
        for n in 0..10 {
            for c in 0..3 {
                dofs[3 * n + c] = 3 * t[n] as usize + c;
            }
        }
        for r in 0..30 {
            let fr = free_index[dofs[r]];
            if fr == usize::MAX {
                continue;
            }
            for c in 0..30 {
                let fc = free_index[dofs[c]];
                if fc != usize::MAX && fr >= fc {
                    triplets.push(faer::sparse::Triplet::new(fr, fc, k[r * 30 + c]));
                }
            }
        }
    }
    let assemble_s = t1.elapsed().as_secs_f64();
    if stop() {
        return Err(FeaError::Cancelled);
    }
    let t2 = Instant::now();
    let mat = faer::sparse::SparseColMat::<usize, f64>::try_new_from_triplets(nfree, nfree, &triplets)
        .map_err(|e| FeaError::Invalid(format!("The matrix could not be made: {e:?}")))?;
    drop(triplets);
    let llt = mat.sp_cholesky(faer::Side::Lower).map_err(|_| {
        FeaError::Invalid(
            "The body can move as a whole: the supports do not hold it (a fixed face holds it in all directions; a face that only slides holds it in the directions that it takes away)".into(),
        )
    })?;
    let mut rhs = faer::Mat::<f64>::zeros(nfree, 1);
    for i in 0..ndof {
        if free_index[i] != usize::MAX {
            rhs[(free_index[i], 0)] = force[i];
        }
    }
    {
        use faer::linalg::solvers::SolveCore;
        llt.solve_in_place_with_conj(faer::Conj::No, rhs.as_mut());
    }
    let solve_s = t2.elapsed().as_secs_f64();
    let mut u = vec![0.0f64; ndof];
    for i in 0..ndof {
        if free_index[i] != usize::MAX {
            u[i] = rhs[(free_index[i], 0)];
        }
    }
    if u.iter().any(|v| !v.is_finite()) {
        return Err(FeaError::Invalid(
            "The solution is not a number: the body is held in a way that does not work".into(),
        ));
    }
    // the stress at the nodes
    let t3 = Instant::now();
    let mut sum = vec![[0.0f64; 6]; n_nodes];
    let mut count = vec![0u32; n_nodes];
    for t in &mesh.tets {
        let mut ue = [0.0f64; 30];
        for n in 0..10 {
            for c in 0..3 {
                ue[3 * n + c] = u[3 * t[n] as usize + c];
            }
        }
        for n in 0..10 {
            let mut l = [0.0; 4];
            if n < 4 {
                l[n] = 1.0;
            } else {
                let e = TET_EDGES[n - 4];
                l[e[0]] = 0.5;
                l[e[1]] = 0.5;
            }
            let (b, _) = strain_matrix(&mesh.nodes, t, l);
            let mut eps = [0.0; 6];
            for i in 0..6 {
                for c in 0..30 {
                    eps[i] += b[i][c] * ue[c];
                }
            }
            let mut sig = [0.0; 6];
            for i in 0..6 {
                for j in 0..6 {
                    sig[i] += d[i][j] * eps[j];
                }
            }
            let id = t[n] as usize;
            for i in 0..6 {
                sum[id][i] += sig[i];
            }
            count[id] += 1;
        }
    }
    let mut stress = vec![[0.0f64; 6]; n_nodes];
    let mut vm = vec![0.0f64; n_nodes];
    for i in 0..n_nodes {
        if count[i] > 0 {
            for k in 0..6 {
                stress[i][k] = sum[i][k] / count[i] as f64;
            }
        }
        vm[i] = von_mises(&stress[i]);
    }
    let recover_s = t3.elapsed().as_secs_f64();
    let (mut max_vm, mut at_vm, mut max_u, mut at_u) = (0.0f64, [0.0; 3], 0.0f64, [0.0; 3]);
    for i in 0..n_nodes {
        if vm[i] > max_vm {
            max_vm = vm[i];
            at_vm = mesh.nodes[i];
        }
        let du = (u[3 * i] * u[3 * i] + u[3 * i + 1] * u[3 * i + 1] + u[3 * i + 2] * u[3 * i + 2]).sqrt();
        if du > max_u {
            max_u = du;
            at_u = mesh.nodes[i];
        }
    }
    // the forces that hold the part: the sum of the forces of the elements at the held nodes equals minus the applied ones (told as a check)
    let mut reaction = [0.0; 3];
    {
        let mut internal = vec![0.0f64; ndof];
        for t in &mesh.tets {
            let k = element_stiffness(&mesh.nodes, t, &d);
            for r in 0..30 {
                let gr = 3 * t[r / 3] as usize + r % 3;
                if held[gr] {
                    let mut s = 0.0;
                    for c in 0..30 {
                        s += k[r * 30 + c] * u[3 * t[c / 3] as usize + c % 3];
                    }
                    internal[gr] += s;
                }
            }
        }
        for i in 0..ndof {
            if held[i] {
                reaction[i % 3] += internal[i];
            }
        }
    }
    let safety = if max_vm > 0.0 {
        setup.material.yield_strength / max_vm
    } else {
        f64::INFINITY
    };
    let mut safety_across = None;
    if let Some(p) = &setup.print {
        let a = {
            let l = len(p.axis);
            if l > 0.0 {
                [p.axis[0] / l, p.axis[1] / l, p.axis[2] / l]
            } else {
                [0.0, 0.0, 1.0]
            }
        };
        let mut worst = 0.0f64;
        for s in &stress {
            let sa = [
                s[0] * a[0] + s[5] * a[1] + s[4] * a[2],
                s[5] * a[0] + s[1] * a[1] + s[3] * a[2],
                s[4] * a[0] + s[3] * a[1] + s[2] * a[2],
            ];
            worst = worst.max(dot(a, sa));
        }
        if worst > 1e-9 {
            safety_across = Some(p.factor * setup.material.yield_strength / worst);
        }
    }
    if safety < 1.0 {
        warnings.push("The largest stress is above the strength of the material: the part would yield or break, and the linear result is no longer true".into());
    }
    let thinnest = {
        let (lo, hi) = surface.bounds();
        (hi[0] - lo[0]).min(hi[1] - lo[1]).min(hi[2] - lo[2])
    };
    if thinnest < 2.0 * setup.size {
        warnings.push(format!(
            "The thinnest size of the body ({thinnest:.2} mm) is less than two elements of {} mm: bending is stiffer in the result than in the part; ask for smaller elements",
            setup.size
        ));
    }
    Ok(Analysis {
        stats: Stats {
            nodes: n_nodes,
            elements: mesh.tets.len(),
            dofs: ndof,
            mesh_s,
            assemble_s,
            solve_s,
            recover_s,
        },
        mesh,
        displacement: u,
        stress,
        von_mises: vm,
        max_von_mises: max_vm,
        max_von_mises_at: at_vm,
        max_displacement: max_u,
        max_displacement_at: at_u,
        safety,
        safety_across_layers: safety_across,
        reaction,
        applied,
        warnings,
    })
}

fn list(v: &[u32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The linear static analysis: the stiffness of every element (ten nodes, four integration points), the sparse system with the held nodes taken out, the direct solution by a sparse
//! Cholesky factorisation, and the stress at the nodes (the stress is worked out in every element at the node and the values of the elements that share the node are averaged).
//! The theory is that of any textbook of the finite element method (the isoparametric element, the principle of virtual work); the checks are in `tests/verification.rs`.

use crate::material::Material;
use crate::mesh::{jacobian, mesh_body, FeaError, TetMesh, GAUSS_A, GAUSS_B, TET_EDGES};
use crate::surface::{cross, dot, len, sub, SurfaceMesh, V3};
use std::time::Instant;

/// The entries of a part of the matrix (row, column, value).
type Triplets = Vec<faer::sparse::Triplet<usize, usize, f64>>;

/// The ultimate load over the limit load (the load that is applied is the limit load, the largest that the structure meets in service).
pub const ULTIMATE_FACTOR: f64 = 1.5;

/// A face of the body that is held: the components of the movement that are taken away (all three: fixed; one or two: the face slides, which is how a symmetry is said).
#[derive(Debug, Clone, PartialEq)]
pub struct Support {
    pub face: u32,
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

/// How the load of a wing or a beam is spread along the span, from the root (0) to the tip (1) of the faces that carry it.
#[derive(Debug, Clone, PartialEq)]
pub enum SpanShape {
    /// The same per unit of span.
    Uniform,
    /// Linear from the root to the tip: the intensity at the tip over the intensity at the root.
    Linear { tip: f64 },
    /// An ellipse: the intensity is the square root of one minus the square of the distance from the root over the span (the ideal lift of a wing, Schrenk's approximation is its mean with the chord).
    Elliptic,
    /// A table: pairs (the coordinate along the axis in mm, the relative intensity), joined by straight lines.
    Table(Vec<(f64, f64)>),
}

impl SpanShape {
    /// The relative intensity at the coordinate `c` of a span from `lo` to `hi`.
    pub fn intensity(&self, c: f64, lo: f64, hi: f64) -> f64 {
        let eta = if hi > lo {
            ((c - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self {
            SpanShape::Uniform => 1.0,
            SpanShape::Linear { tip } => (1.0 + (tip - 1.0) * eta).max(0.0),
            SpanShape::Elliptic => (1.0 - eta * eta).max(0.0).sqrt(),
            SpanShape::Table(t) => {
                if t.is_empty() {
                    return 1.0;
                }
                if c <= t[0].0 {
                    return t[0].1.max(0.0);
                }
                for w in t.windows(2) {
                    if c <= w[1].0 {
                        let f = if w[1].0 > w[0].0 {
                            (c - w[0].0) / (w[1].0 - w[0].0)
                        } else {
                            0.0
                        };
                        return (w[0].1 + (w[1].1 - w[0].1) * f).max(0.0);
                    }
                }
                t[t.len() - 1].1.max(0.0)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Load {
    /// A force in newtons, spread evenly over the face.
    Force { face: u32, force: V3 },
    /// A pressure in megapascals on the face, pressing on it (a negative one pulls).
    Pressure { face: u32, pressure: f64 },
    /// A force in newtons that is the TOTAL on several faces: it is shared among them by the size of their areas (one force, not one for every face).
    ForceMany { faces: Vec<u32>, force: V3 },
    /// A force in newtons that is the TOTAL on the faces of a wing or a beam and varies along the span (the axis `axis`, 0 to 2): the faces are cut into strips across the span, a strip carries the part of the total that
    /// the shape says (`SpanShape`), and inside a strip the force is shared by the area. The load of a wing in a static test is of this kind: the lift per unit of span is not even.
    Span {
        faces: Vec<u32>,
        axis: usize,
        shape: SpanShape,
        force: V3,
    },
    /// A force in newtons on an edge or at a point: `curve` is the polyline of the edge (one point: a vertex). It is spread over the surface within half of `width` from it (the size of the contact: a line or
    /// a point that carries a force has an infinite stress in the theory). A `width` that the elements cannot resolve (under two of them) is not believed: the force is spread over the elements next to
    /// the curve and the place is left out of the stress that is believed, like the end of a support.
    ForceNear { curve: Vec<V3>, force: V3, width: f64 },
    /// A moment (a couple) in newton millimetres on a flat face, about its centre of area: the part about the normal of the face is a shear stress that turns round the centre (a torque), the part about an axis in the
    /// face is a normal stress that is linear across the face (a bending moment). The resultant force of the load is zero. Meant for the checks of the solver (the bars of RLD-VER-001 with a moment at the end).
    Moment { face: u32, moment: V3 },
}

impl Load {
    /// The face that the load acts on (None for a force on an edge or at a point, or on several faces).
    pub fn face(&self) -> Option<u32> {
        match self {
            Load::Force { face, .. } | Load::Pressure { face, .. } | Load::Moment { face, .. } => Some(*face),
            Load::ForceMany { .. } | Load::Span { .. } | Load::ForceNear { .. } => None,
        }
    }

    /// All the faces that the load acts on.
    pub fn faces(&self) -> Vec<u32> {
        match self {
            Load::Force { face, .. } | Load::Pressure { face, .. } | Load::Moment { face, .. } => vec![*face],
            Load::ForceMany { faces, .. } | Load::Span { faces, .. } => faces.clone(),
            Load::ForceNear { .. } => Vec::new(),
        }
    }
}

/// The distance of a point from a polyline (from the point when the curve is one point).
fn distance_to_curve(p: V3, curve: &[V3]) -> f64 {
    if curve.len() == 1 {
        return len(sub(p, curve[0]));
    }
    let mut best = f64::MAX;
    for w in curve.windows(2) {
        let ab = sub(w[1], w[0]);
        let l2 = dot(ab, ab);
        let t = if l2 > 0.0 {
            (dot(sub(p, w[0]), ab) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [w[0][0] + ab[0] * t, w[0][1] + ab[1] * t, w[0][2] + ab[2] * t];
        best = best.min(len(sub(p, q)));
    }
    best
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
    /// Places (x, y, z, size) where the elements are to be smaller than the size above: the places where the error of an earlier calculation was large (`Analysis::refine_hint`).
    pub refine: Vec<[f64; 4]>,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub nodes: usize,
    pub elements: usize,
    pub dofs: usize,
    pub mesh_s: f64,
    pub assemble_s: f64,
    /// The mesh of the calculation before was used (the same surface and the same size of the elements).
    pub mesh_reused: bool,
    pub solve_s: f64,
    pub recover_s: f64,
    /// The order of the unknowns (METIS), the analysis of the structure of the matrix, the numeric factorisation and the substitutions: the parts of `solve_s`.
    pub build_s: f64,
    pub order_s: f64,
    pub symbolic_s: f64,
    pub factor_s: f64,
    pub back_s: f64,
    /// The threads that the factorisation was allowed.
    pub threads: usize,
}

impl Stats {
    /// One line for the log: what a calculation cost and where the time went, to be sent from a machine where it is slow.
    pub fn log_line(&self) -> String {
        format!(
            "analysis: {} elements, {} nodes, {} unknowns, {} threads; mesh {:.2} s{}, matrix {:.2} s (entries) + {:.2} s (built), order {:.2} s, symbolic {:.2} s, factorisation {:.2} s, substitution {:.2} s, stress {:.2} s",
            self.elements, self.nodes, self.dofs, self.threads, self.mesh_s, if self.mesh_reused { " (the mesh of the calculation before)" } else { "" }, self.assemble_s, self.build_s, self.order_s, self.symbolic_s, self.factor_s, self.back_s, self.recover_s
        )
    }
}

/// A place where the stress of the calculation is not to be believed (it grows with every refinement, or it depends on a size that the person did not give).
#[derive(Debug, Clone)]
pub struct SingularPlace {
    pub kind: crate::singular::Kind,
    /// Where the stress of the calculation is largest in it.
    pub at: V3,
    pub stress: f64,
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
    /// The estimate of the error of the stress in every element (Zienkiewicz and Zhu): large where the mesh is too coarse for the stress.
    pub element_error: Vec<f64>,
    /// Where the next mesh should be finer (x, y, z, size): the middles of the elements with the largest error away from the singular places, with a size half of their own.
    pub refine_hint: Vec<[f64; 4]>,
    pub max_von_mises: f64,
    pub max_von_mises_at: V3,
    /// The largest stress away from the places where it is singular (the ends of the supports and of the loads, the sharp inner edges), and where: the number that the settling check follows.
    pub max_von_mises_away: f64,
    pub max_von_mises_away_at: V3,
    /// The largest stress that can be believed lies at the edge of a place that is left out (within a third of its reach beyond it): the stress rises towards such a place, so the number is the value at the edge of the zone
    /// and depends a little on how wide the zone is.
    pub believed_at_zone_edge: bool,
    /// True when the largest stress of all is in the zone of a singularity (it grows with every refinement and is not to be believed).
    pub peak_is_singular: bool,
    /// The stress that the check of the settling follows: the largest stress outside the wide zones of the singularities (half of the thickness, not shrinking with the elements).
    pub settle_stress: f64,
    pub max_displacement: f64,
    pub max_displacement_at: V3,
    /// Yield strength over the largest von Mises stress that can be believed (away from the singular places).
    pub safety: f64,
    /// The ultimate load is this many times the limit load that was applied (a static test of a structure: 1.5, the usual factor of safety of aircraft structures).
    pub ultimate_factor: f64,
    /// Ultimate strength of the material over the largest stress at the ultimate load (the stress that can be believed times `ultimate_factor`): 1 or more means that the part carries the ultimate load without breaking
    /// (the stress is that of the linear calculation: where the part would yield before that, the real stress is lower and the number is on the safe side for strength, not for deflection).
    pub safety_ultimate: f64,
    /// Yield strength over the largest von Mises stress of all, the singular places included (the same as `safety` when the largest stress is not in one).
    pub safety_with_singular: f64,
    /// For a printed part: the strength of the joints between the layers (`PrintSetup::factor` of the yield strength) over what acts across them, away from the places that are
    /// left out: the stress across the layers (the traction on the plane of a layer: its normal part in tension and its shear part, combined as sqrt((sn/S)^2 + (tau/(0.577 S))^2)).
    /// None when nothing acts across the layers.
    pub safety_across_layers: Option<f64>,
    /// The same with the places that are left out (the same rule as `safety` and `safety_with_singular`).
    pub safety_across_with_singular: Option<f64>,
    /// Where the part is nearest to failing across the layers.
    pub safety_across_at: V3,
    /// The strength of the joints between the layers in tension (MPa: `PrintSetup::factor` of the yield strength); 0 when the part is not printed (D181).
    pub layer_strength: f64,
    /// The ultimate strength over the yield strength of the material: the load at break over the load at yield, along the layers and across them alike (the joints have the
    /// same share of both strengths, D181).
    pub ultimate_over_yield: f64,
    /// The places where the stress is not to be believed (largest first), for the view and the text: what makes them singular, where the stress of the calculation is largest there.
    pub singular: Vec<SingularPlace>,
    /// The sum of the forces that hold the part and the sum of the forces that act on it, to see that they are equal.
    pub reaction: V3,
    pub applied: V3,
    pub stats: Stats,
    pub warnings: Vec<String>,
    /// The thinnest wall of the body (mm) and the number of elements that lie through the wall where that number is smallest (`walls::WallMap`; 0 when it was not measured).
    pub wall_thinnest: f64,
    pub wall_fewest: f64,
    /// The share of the surface with fewer than two elements through the wall.
    pub wall_coarse_share: f64,
    /// For every triangle of the surface of the mesh (`mesh.boundary`): the number of elements through the wall behind it.
    pub wall_through: Vec<f32>,
}

impl Analysis {
    /// Drops what only the picture of the result needs (the mesh, the movements, the stresses at the nodes, the errors of the elements) and keeps the numbers: the meshes of the earlier rounds of a check are kept
    /// for their numbers only, and a window that held all of them held gigabytes (D134).
    pub fn slim(&mut self) {
        self.mesh.nodes = Vec::new();
        self.mesh.tets = Vec::new();
        self.mesh.boundary = Vec::new();
        self.displacement = Vec::new();
        self.stress = Vec::new();
        self.von_mises = Vec::new();
        self.element_error = Vec::new();
        self.refine_hint = Vec::new();
        self.wall_through = Vec::new();
    }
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

/// The first mesh of the last calculation: the key (the surface and the size) and the mesh.
static MESH_CACHE: std::sync::Mutex<Option<(u64, std::sync::Arc<TetMesh>)>> = std::sync::Mutex::new(None);

/// A key of a surface and a size of the elements: two calculations with the same key have the same first mesh.
fn mesh_key(surface: &SurfaceMesh, size: f64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    size.to_bits().hash(&mut h);
    for p in &surface.positions {
        for c in p {
            c.to_bits().hash(&mut h);
        }
    }
    surface.triangles.hash(&mut h);
    surface.face_of_tri.hash(&mut h);
    h.finish()
}

/// How far from the singular curves, in units of the reach of the zone that is left out, the stress that is believed is taken (D148).
pub const BELIEF_MARGIN: f64 = 1.5;

/// The stress at the corner nodes by the recovery of Zienkiewicz and Zhu (the "superconvergent patch recovery", Int. J. Numer. Methods Eng. 33, 1992): for every corner node the stresses at the points of integration of
/// the elements that share it are fitted by a plane (a linear polynomial in x, y, z, by least squares) and the plane is evaluated at the node; at the boundary it extrapolates from the inside, which the plain average of
/// the elements does not (and a node of the boundary then has the noise of the few elements it touches). If the patch is too thin to fit a plane the elements of the neighbours are taken in as well. The nodes in the
/// middle of the edges get the mean of their two ends. Also the error of every element, the root of the integral of the square of the difference of the recovered stress and the stress of the element (the estimate of the
/// error of Zienkiewicz and Zhu: the elements where it is large are those to make smaller).
pub fn recover_stress(mesh: &TetMesh, u: &[f64], d: &[[f64; 6]; 6]) -> (Vec<[f64; 6]>, Vec<f64>, Vec<f64>) {
    let n_nodes = mesh.nodes.len();
    let corners = mesh.corners;
    // the stress at the four points of integration of every element, and where they are
    let mut samples: Vec<[([f64; 3], [f64; 6]); 4]> = Vec::with_capacity(mesh.tets.len());
    let mut weights: Vec<[f64; 4]> = Vec::with_capacity(mesh.tets.len());
    for t in &mesh.tets {
        let mut ue = [0.0f64; 30];
        for n in 0..10 {
            for c in 0..3 {
                ue[3 * n + c] = u[3 * t[n] as usize + c];
            }
        }
        let mut s4 = [([0.0; 3], [0.0; 6]); 4];
        let mut w4 = [0.0; 4];
        for gp in 0..4 {
            let mut l = [GAUSS_A; 4];
            l[gp] = GAUSS_B;
            let (b, det) = strain_matrix(&mesh.nodes, t, l);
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
            let mut x = [0.0; 3];
            for k in 0..4 {
                for c in 0..3 {
                    x[c] += l[k] * mesh.nodes[t[k] as usize][c];
                }
            }
            s4[gp] = (x, sig);
            w4[gp] = det / 24.0;
        }
        samples.push(s4);
        weights.push(w4);
    }
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); corners];
    for (ti, t) in mesh.tets.iter().enumerate() {
        for v in &t[..4] {
            around[*v as usize].push(ti as u32);
        }
    }
    let mut stress = vec![[0.0f64; 6]; n_nodes];
    for v in 0..corners {
        let xv = mesh.nodes[v];
        let mut elems: Vec<u32> = around[v].clone();
        let mut ring = 0;
        loop {
            // the least squares fit of a plane to the samples of the elements
            let mut hmax = 0.0f64;
            for &e in &elems {
                for (x, _) in &samples[e as usize] {
                    hmax = hmax.max(len(sub(*x, xv)));
                }
            }
            let hs = hmax.max(1e-12);
            let mut a = [[0.0f64; 4]; 4];
            let mut rhs = [[0.0f64; 6]; 4];
            for &e in &elems {
                for (x, sig) in &samples[e as usize] {
                    let p = [1.0, (x[0] - xv[0]) / hs, (x[1] - xv[1]) / hs, (x[2] - xv[2]) / hs];
                    for i in 0..4 {
                        for j in 0..4 {
                            a[i][j] += p[i] * p[j];
                        }
                        for k in 0..6 {
                            rhs[i][k] += p[i] * sig[k];
                        }
                    }
                }
            }
            // the fit of a quadratic polynomial (the recovery that suits the elements of ten nodes, whose stress varies linearly in an element) when the patch has the samples for it
            let nsamples: usize = elems.len() * 4;
            if quadratic_recovery() && nsamples >= 28 {
                if let Some(q) = fit_quadratic(&elems, &samples, xv, hs) {
                    // the quadratic polynomial is trusted where it stays near the plane: at a corner or an edge of the body the points can leave it free to run away (a spike of several times the stress)
                    let plane = solve4(a, rhs);
                    let patch_max = elems
                        .iter()
                        .flat_map(|e| samples[*e as usize].iter())
                        .map(|(_, sg)| von_mises(sg))
                        .fold(0.0f64, f64::max);
                    let ok = match &plane {
                        Some(l) => {
                            let d: f64 = (0..6)
                                .map(|k| (if k < 3 { 1.0 } else { 2.0 }) * (q[k] - l[k]).powi(2))
                                .sum::<f64>()
                                .sqrt();
                            d <= 0.3 * (von_mises(l) + 0.1 * patch_max)
                        }
                        None => false,
                    };
                    if ok {
                        stress[v] = q;
                        break;
                    }
                }
            }
            if let Some(sol) = solve4(a, rhs) {
                stress[v] = sol;
                break;
            }
            ring += 1;
            if ring > 3 {
                // a patch that does not fit a plane even so: the mean of the samples
                let mut m = [0.0; 6];
                let mut k = 0.0f64;
                for &e in &elems {
                    for (_, sig) in &samples[e as usize] {
                        for i in 0..6 {
                            m[i] += sig[i];
                        }
                        k += 1.0;
                    }
                }
                for i in 0..6 {
                    stress[v][i] = m[i] / k.max(1.0);
                }
                break;
            }
            // the elements of the neighbours as well
            let mut more: Vec<u32> = Vec::new();
            for &e in &elems {
                for w in &mesh.tets[e as usize][..4] {
                    more.extend(around[*w as usize].iter().copied());
                }
            }
            more.sort_unstable();
            more.dedup();
            elems = more;
        }
    }
    // the nodes in the middle of the edges: the mean of the two ends
    for t in &mesh.tets {
        for (s, e) in TET_EDGES.iter().enumerate() {
            let m = t[4 + s] as usize;
            for k in 0..6 {
                stress[m][k] = 0.5 * (stress[t[e[0]] as usize][k] + stress[t[e[1]] as usize][k]);
            }
        }
    }
    let vm: Vec<f64> = stress.iter().map(von_mises).collect();
    // the error of every element
    let mut err = vec![0.0f64; mesh.tets.len()];
    for (ti, t) in mesh.tets.iter().enumerate() {
        let mut sum = 0.0;
        for gp in 0..4 {
            let mut l = [GAUSS_A; 4];
            l[gp] = GAUSS_B;
            let mut rec = [0.0; 6];
            for k in 0..4 {
                for c in 0..6 {
                    rec[c] += l[k] * stress[t[k] as usize][c];
                }
            }
            let sig = samples[ti][gp].1;
            let mut dd = 0.0;
            for c in 0..6 {
                let w = if c < 3 { 1.0 } else { 2.0 };
                dd += w * (rec[c] - sig[c]).powi(2);
            }
            sum += weights[ti][gp] * dd;
        }
        err[ti] = sum.max(0.0).sqrt();
    }
    (stress, vm, err)
}

/// Whether the recovery of the stress uses quadratic polynomials where the patch is big enough: only with `ROLIDIUM_SPR=quadratic` (an experiment, D148: on the shoulder fillet of a flat bar it is closer to the
/// handbook, -0.5 % against -4.4 % at 0.8 mm, but on a bore or a hole it overshoots by 1.5 to 2 %, and it needs the guard against the spikes at corners, so the plane stays the default).
fn quadratic_recovery() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ROLIDIUM_SPR").is_ok_and(|v| v == "quadratic"))
}

/// The value at the node `xv` of the quadratic polynomial (in the scaled coordinates `(x - xv) / hs`) that fits the stresses at the sampling points of the elements `elems` by least squares: the constant term. `None`
/// when the points do not determine it (a patch on a line or a plane).
fn fit_quadratic(elems: &[u32], samples: &[[([f64; 3], [f64; 6]); 4]], xv: V3, hs: f64) -> Option<[f64; 6]> {
    const N: usize = 10;
    let mut a = [[0.0f64; N]; N];
    let mut rhs = [[0.0f64; 6]; N];
    for &e in elems {
        for (x, sig) in &samples[e as usize] {
            let (u, v, w) = ((x[0] - xv[0]) / hs, (x[1] - xv[1]) / hs, (x[2] - xv[2]) / hs);
            let p = [1.0, u, v, w, u * u, v * v, w * w, u * v, v * w, w * u];
            for i in 0..N {
                for j in 0..N {
                    a[i][j] += p[i] * p[j];
                }
                for k in 0..6 {
                    rhs[i][k] += p[i] * sig[k];
                }
            }
        }
    }
    // Gauss elimination with a pivot; a small pivot means that the points do not determine the polynomial
    let scale = (0..N).map(|i| a[i][i]).fold(0.0f64, f64::max).max(1e-300);
    for c in 0..N {
        let mut piv = c;
        for i in c + 1..N {
            if a[i][c].abs() > a[piv][c].abs() {
                piv = i;
            }
        }
        if a[piv][c].abs() < 1e-9 * scale {
            return None;
        }
        a.swap(c, piv);
        rhs.swap(c, piv);
        for i in c + 1..N {
            let f = a[i][c] / a[c][c];
            for j in c..N {
                a[i][j] -= f * a[c][j];
            }
            for k in 0..6 {
                rhs[i][k] -= f * rhs[c][k];
            }
        }
    }
    let mut x = [[0.0f64; 6]; N];
    for i in (0..N).rev() {
        for k in 0..6 {
            let mut s = rhs[i][k];
            for j in i + 1..N {
                s -= a[i][j] * x[j][k];
            }
            x[i][k] = s / a[i][i];
        }
    }
    Some(x[0])
}

/// Solves the 4 x 4 system `a x = rhs` for six right-hand sides; `None` when the matrix is (nearly) singular.
fn solve4(mut a: [[f64; 4]; 4], mut r: [[f64; 6]; 4]) -> Option<[f64; 6]> {
    for c in 0..4 {
        let mut piv = c;
        for i in c + 1..4 {
            if a[i][c].abs() > a[piv][c].abs() {
                piv = i;
            }
        }
        if a[piv][c].abs() < 1e-9 * (a[0][0].max(1e-300)) {
            return None;
        }
        a.swap(c, piv);
        r.swap(c, piv);
        for i in c + 1..4 {
            let f = a[i][c] / a[c][c];
            for j in c..4 {
                a[i][j] -= f * a[c][j];
            }
            for k in 0..6 {
                r[i][k] -= f * r[c][k];
            }
        }
    }
    let mut x = [[0.0f64; 6]; 4];
    for i in (0..4).rev() {
        for k in 0..6 {
            let mut s = r[i][k];
            for j in i + 1..4 {
                s -= a[i][j] * x[j][k];
            }
            x[i][k] = s / a[i][i];
        }
    }
    Some(x[0])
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
        .chain(setup.loads.iter().flat_map(Load::faces))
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
    // the threads of the factorisation are those of our own layer over the library (`parfactor`); the library itself runs on one thread
    faer::set_global_parallelism(faer::Par::Seq);
    let t0 = Instant::now();
    // the first mesh of a body does not depend on the supports and the loads: when the surface and the size are the same as in the calculation before (the person changed a load, a force, the material), it is not made
    // again (a few seconds to a minute for a big body)
    let key = (setup.refine.is_empty() && std::env::var_os("ROLIDIUM_LATTICE_MESH").is_none())
        .then(|| mesh_key(surface, setup.size));
    let cached: Option<TetMesh> = key.and_then(|k| {
        let g = MESH_CACHE.lock().ok()?;
        g.as_ref().filter(|c| c.0 == k).map(|c| (*c.1).clone())
    });
    let mesh_reused = cached.is_some();
    // the error of the mesh generator when the lattice mesh is used instead
    let mut lattice_after: Option<String> = None;
    let mesh = if let Some(m) = cached {
        m
    } else if std::env::var_os("ROLIDIUM_LATTICE_MESH").is_some() {
        mesh_body(surface, setup.size, stop)?
    } else {
        let m = match crate::netgen_mesh::mesh_body_netgen(surface, setup.size, &setup.refine, stop) {
            Ok(m) => m,
            Err(FeaError::Cancelled) => return Err(FeaError::Cancelled),
            // what Netgen cannot mesh (a surface with a gap, a sliver of a wall) the lattice may still do; it is used only when it fits in the memory (below)
            Err(e) => {
                let e = e.to_string();
                let mut m = match mesh_body(surface, setup.size, stop) {
                    Ok(m) => m,
                    Err(FeaError::Cancelled) => return Err(FeaError::Cancelled),
                    Err(l) => {
                        return Err(crate::refusal::refuse(crate::refusal::Refusal {
                            pattern: crate::refusal::MESH_FAILED,
                            values: vec![format!("{e}; {l}")],
                            ..Default::default()
                        }))
                    }
                };
                m.notes.push(crate::refusal::fill(
                    crate::refusal::LATTICE_NOTE,
                    std::slice::from_ref(&e),
                ));
                lattice_after = Some(e);
                m
            }
        };
        if let (Some(k), Ok(mut g)) = (key, MESH_CACHE.lock()) {
            *g = Some((k, std::sync::Arc::new(m.clone())));
        }
        m
    };
    let mesh_s = t0.elapsed().as_secs_f64();
    let n_nodes = mesh.nodes.len();
    let ndof = 3 * n_nodes;
    let mut warnings = mesh.notes.clone();
    // the faces that hold or load must have elements on them
    for f in setup
        .supports
        .iter()
        .map(|s| s.face)
        .chain(setup.loads.iter().flat_map(Load::faces))
    {
        if !mesh.boundary.iter().any(|b| b.face == f) {
            return Err(FeaError::Invalid(format!(
                "No element lies on the face {f}: the elements of {} mm are too big for it, ask for smaller ones",
                crate::mm(setup.size)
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
    let held_nodes = (0..n_nodes)
        .filter(|i| held[3 * i] || held[3 * i + 1] || held[3 * i + 2])
        .count();
    let held_node: Vec<bool> = (0..n_nodes)
        .map(|i| held[3 * i] || held[3 * i + 1] || held[3 * i + 2])
        .collect();
    // D179, D181: the memory of the calculation from the real nodes of the mesh, before the matrix is made: the estimate with its margin and the reserve of the system must fit
    // in the free memory (`machine::fits_in_memory`); "Calculate anyway" lets a mesh below the physical memory through (the lattice mesh of the fallback too: it is used only
    // when it fits)
    let free_mb = crate::machine::available_memory_mb();
    let total_mb = crate::machine::total_memory_mb();
    let anyway = crate::machine::memory_anyway();
    let checked = std::env::var_os("ROLIDIUM_NO_MEMORY_CHECK").is_none();
    if let Some(free) = free_mb.filter(|_| checked) {
        let need = crate::machine::memory_for_nodes_mb(n_nodes);
        let call = crate::machine::memory_call(need, free, total_mb);
        let go = match call {
            crate::machine::MemoryCall::Fits => true,
            crate::machine::MemoryCall::Anyway => anyway,
            crate::machine::MemoryCall::Never => false,
        };
        if !go {
            let fits = crate::refusal::size_that_fits(
                setup.size,
                n_nodes,
                crate::machine::usable_memory_mb(free),
                1.0,
            );
            let mut values = vec![
                crate::mm(setup.size),
                n_nodes.to_string(),
                crate::refusal::memory_text(need),
                crate::refusal::memory_text(free),
                crate::mm(fits),
            ];
            let pattern = match &lattice_after {
                Some(e) => {
                    values.insert(0, e.clone());
                    crate::refusal::LATTICE_MEMORY
                }
                None => crate::refusal::MEMORY,
            };
            return Err(crate::refusal::refuse(crate::refusal::Refusal {
                pattern,
                values,
                suggested_size: Some(fits),
                parts: Vec::new(),
                memory: Some((need, free)),
                anyway: call == crate::machine::MemoryCall::Anyway,
            }));
        }
    }
    // D179: a mesh that falls apart into parts (elements that touch the others only at an edge or a corner, a piece cut off): a part that no support holds moves freely and
    // the system cannot be solved; said with the parts, which the window shows
    let parts = crate::refusal::mesh_parts(&mesh, &held_node);
    if parts.len() > 1 {
        let loose: Vec<(usize, &crate::refusal::MeshPart)> =
            parts.iter().enumerate().filter(|(_, p)| !p.held).collect();
        if !loose.is_empty() {
            let named: Vec<String> = loose
                .iter()
                .take(5)
                .map(|(i, p)| {
                    format!(
                        "{} ({} el., {} {} {})",
                        i + 1,
                        p.elements,
                        crate::mm(p.centre[0]),
                        crate::mm(p.centre[1]),
                        crate::mm(p.centre[2])
                    )
                })
                .collect();
            return Err(crate::refusal::refuse(crate::refusal::Refusal {
                pattern: crate::refusal::PARTS,
                values: vec![
                    parts.len().to_string(),
                    parts[0].elements.to_string(),
                    loose.len().to_string(),
                    named.join(", ") + if loose.len() > 5 { ", ..." } else { "" },
                ],
                parts,
                ..Default::default()
            }));
        }
    }
    // D179: the supports must stop every movement of the body as a whole (every part of it), before the system is solved
    {
        let (part_of, count) = crate::mesh::parts(&mesh);
        let mut nodes_of: Vec<Vec<usize>> = vec![Vec::new(); count.len()];
        let mut seen = vec![false; n_nodes];
        for (e, t) in mesh.tets.iter().enumerate() {
            for &n in t {
                if !seen[n as usize] {
                    seen[n as usize] = true;
                    nodes_of[part_of[e] as usize].push(n as usize);
                }
            }
        }
        let mut free: Vec<usize> = Vec::new();
        for nodes in &nodes_of {
            for m in crate::refusal::free_movements(&mesh.nodes, &held, nodes) {
                if !free.contains(&m) {
                    free.push(m);
                }
            }
        }
        if !free.is_empty() {
            free.sort_unstable();
            return Err(crate::refusal::refuse(crate::refusal::Refusal {
                pattern: crate::refusal::RIGID,
                values: vec![
                    held_nodes.to_string(),
                    n_nodes.to_string(),
                    free.iter()
                        .map(|&m| crate::refusal::MOVEMENTS[m])
                        .collect::<Vec<_>>()
                        .join(", "),
                ],
                ..Default::default()
            }));
        }
    }
    // the forces
    let mut force = vec![0.0f64; ndof];
    let mut applied = [0.0; 3];
    for l in &setup.loads {
        match l {
            Load::Force { .. } | Load::ForceMany { .. } => {
                let (faces, f): (Vec<u32>, &V3) = match l {
                    Load::Force { face, force } => (vec![*face], force),
                    Load::ForceMany { faces, force } => (faces.clone(), force),
                    _ => unreachable!(),
                };
                let tris: Vec<_> = mesh.boundary.iter().filter(|b| faces.contains(&b.face)).collect();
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
            Load::Span {
                faces,
                axis,
                shape,
                force: f,
            } => {
                let tris: Vec<&crate::mesh::BoundaryTri> =
                    mesh.boundary.iter().filter(|b| faces.contains(&b.face)).collect();
                let area_of = |b: &crate::mesh::BoundaryTri| {
                    triangle_area_normal(
                        mesh.nodes[b.nodes[0] as usize],
                        mesh.nodes[b.nodes[1] as usize],
                        mesh.nodes[b.nodes[2] as usize],
                    )
                    .0
                };
                let coord = |b: &crate::mesh::BoundaryTri| {
                    (0..3)
                        .map(|k| mesh.nodes[b.nodes[k] as usize][*axis])
                        .sum::<f64>()
                        / 3.0
                };
                let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                for b in &tris {
                    for k in 0..3 {
                        let c = mesh.nodes[b.nodes[k] as usize][*axis];
                        lo = lo.min(c);
                        hi = hi.max(c);
                    }
                }
                if tris.is_empty() || hi <= lo {
                    return Err(FeaError::Invalid(
                        "The faces of the load along the span have no extent along the axis".into(),
                    ));
                }
                // the strips across the span
                const STRIPS: usize = 48;
                let strip_of = |c: f64| {
                    (((c - lo) / (hi - lo)) * STRIPS as f64)
                        .floor()
                        .clamp(0.0, STRIPS as f64 - 1.0) as usize
                };
                let mut strip_area = [0.0f64; STRIPS];
                for b in &tris {
                    strip_area[strip_of(coord(b))] += area_of(b);
                }
                // the weight of a triangle: the intensity of its strip times its share of the area of the strip; the weights are scaled to the total
                let mut weights: Vec<f64> = Vec::with_capacity(tris.len());
                for b in &tris {
                    let k = strip_of(coord(b));
                    let mid = lo + (k as f64 + 0.5) * (hi - lo) / STRIPS as f64;
                    let w = shape.intensity(mid, lo, hi) * area_of(b) / strip_area[k].max(1e-30);
                    weights.push(w);
                }
                let total_w: f64 = weights.iter().sum();
                if total_w <= 0.0 {
                    return Err(FeaError::Invalid(
                        "The load along the span is zero everywhere on the faces".into(),
                    ));
                }
                for (b, w) in tris.iter().zip(&weights) {
                    for &n in &b.nodes[3..] {
                        for c in 0..3 {
                            let v = f[c] * w / total_w / 3.0;
                            force[3 * n as usize + c] += v;
                            applied[c] += v;
                        }
                    }
                }
            }
            Load::ForceNear {
                curve,
                force: f,
                width,
            } => {
                let centre = |b: &crate::mesh::BoundaryTri| -> V3 {
                    let p = |k: usize| mesh.nodes[b.nodes[k] as usize];
                    [
                        (p(0)[0] + p(1)[0] + p(2)[0]) / 3.0,
                        (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0,
                        (p(0)[2] + p(1)[2] + p(2)[2]) / 3.0,
                    ]
                };
                let mut r = if *width >= 2.0 * setup.size {
                    *width / 2.0
                } else {
                    setup.size
                };
                let mut tris: Vec<_> = Vec::new();
                for _ in 0..8 {
                    tris = mesh
                        .boundary
                        .iter()
                        .filter(|b| distance_to_curve(centre(b), curve) <= r)
                        .collect();
                    if !tris.is_empty() {
                        break;
                    }
                    r *= 1.6;
                }
                if tris.is_empty() {
                    return Err(FeaError::Invalid(
                        "A force on an edge or at a point is not on the surface of the body".into(),
                    ));
                }
                let area_of = |b: &crate::mesh::BoundaryTri| {
                    triangle_area_normal(
                        mesh.nodes[b.nodes[0] as usize],
                        mesh.nodes[b.nodes[1] as usize],
                        mesh.nodes[b.nodes[2] as usize],
                    )
                    .0
                };
                let area: f64 = tris.iter().map(|b| area_of(b)).sum();
                for b in tris {
                    let a = area_of(b);
                    for &n in &b.nodes[3..] {
                        for c in 0..3 {
                            let v = f[c] * a / area / 3.0;
                            force[3 * n as usize + c] += v;
                            applied[c] += v;
                        }
                    }
                }
            }
            Load::Moment { face, moment } => {
                let tris: Vec<_> = mesh.boundary.iter().filter(|b| b.face == *face).collect();
                let p = |n: u32| mesh.nodes[n as usize];
                let (mut area, mut c, mut nsum) = (0.0f64, [0.0; 3], [0.0; 3]);
                for b in &tris {
                    let (a, n) = triangle_area_normal(p(b.nodes[0]), p(b.nodes[1]), p(b.nodes[2]));
                    area += a;
                    for k in 0..3 {
                        c[k] += a * (p(b.nodes[0])[k] + p(b.nodes[1])[k] + p(b.nodes[2])[k]) / 3.0;
                        nsum[k] += a * n[k];
                    }
                }
                if area <= 0.0 {
                    return Err(FeaError::Invalid("The face of the moment has no area".into()));
                }
                for k in 0..3 {
                    c[k] /= area;
                }
                let nl = len(nsum);
                let n = [nsum[0] / nl, nsum[1] / nl, nsum[2] / nl];
                // the axes in the plane of the face
                let helper = if n[0].abs() < 0.9 {
                    [1.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0]
                };
                let mut u = sub(
                    helper,
                    [
                        n[0] * dot(helper, n),
                        n[1] * dot(helper, n),
                        n[2] * dot(helper, n),
                    ],
                );
                let ul = len(u);
                u = [u[0] / ul, u[1] / ul, u[2] / ul];
                let v = [
                    n[1] * u[2] - n[2] * u[1],
                    n[2] * u[0] - n[0] * u[2],
                    n[0] * u[1] - n[1] * u[0],
                ];
                // the second moments of the area of the face about its centre, in the axes u, v (exact for the flat triangles)
                let (mut iuu, mut iuv, mut ivv) = (0.0, 0.0, 0.0);
                for b in &tris {
                    let (a, _) = triangle_area_normal(p(b.nodes[0]), p(b.nodes[1]), p(b.nodes[2]));
                    let q: Vec<[f64; 2]> = (0..3)
                        .map(|k| {
                            let d = sub(p(b.nodes[k]), c);
                            [dot(d, u), dot(d, v)]
                        })
                        .collect();
                    let (su, sv) = (q[0][0] + q[1][0] + q[2][0], q[0][1] + q[1][1] + q[2][1]);
                    iuu += a / 12.0 * (q.iter().map(|x| x[0] * x[0]).sum::<f64>() + su * su);
                    ivv += a / 12.0 * (q.iter().map(|x| x[1] * x[1]).sum::<f64>() + sv * sv);
                    iuv += a / 12.0 * (q.iter().map(|x| x[0] * x[1]).sum::<f64>() + su * sv);
                }
                let m_n = dot(*moment, n);
                let m_in = sub(*moment, [n[0] * m_n, n[1] * m_n, n[2] * m_n]);
                // the normal stress s = lambda . r that has the moment m_in: I2 lambda = n x m_in
                let w = [
                    n[1] * m_in[2] - n[2] * m_in[1],
                    n[2] * m_in[0] - n[0] * m_in[2],
                    n[0] * m_in[1] - n[1] * m_in[0],
                ];
                let (wu, wv) = (dot(w, u), dot(w, v));
                let det = iuu * ivv - iuv * iuv;
                let (lu, lv) = if det.abs() > 1e-12 * (iuu * ivv).abs().max(1e-30) {
                    ((wu * ivv - wv * iuv) / det, (iuu * wv - iuv * wu) / det)
                } else {
                    (0.0, 0.0)
                };
                let jp = iuu + ivv;
                for b in &tris {
                    let (a, _) = triangle_area_normal(p(b.nodes[0]), p(b.nodes[1]), p(b.nodes[2]));
                    for &nd in &b.nodes[3..] {
                        let d = sub(p(nd), c);
                        let (ru, rv) = (dot(d, u), dot(d, v));
                        let s = lu * ru + lv * rv;
                        // the torque about the normal: the shear stress (m_n / Jp) n x r
                        let nr = [
                            n[1] * d[2] - n[2] * d[1],
                            n[2] * d[0] - n[0] * d[2],
                            n[0] * d[1] - n[1] * d[0],
                        ];
                        for k in 0..3 {
                            let t = s * n[k] + m_n / jp * nr[k];
                            let f = t * a / 3.0;
                            force[3 * nd as usize + k] += f;
                            applied[k] += f;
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
    // the matrix is put together by several threads, every one for a run of the elements (the parts are joined in the order of the elements, so the sums are the same as on one thread)
    let workers = crate::solve::threads_for_assembly(mesh.tets.len());
    let chunk = mesh.tets.len().div_ceil(workers).max(1);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let parts: Vec<Result<Triplets, FeaError>> = std::thread::scope(|sc| {
        let handles: Vec<_> = mesh
            .tets
            .chunks(chunk)
            .map(|run| {
                let (nodes, free_index, d, cancel) = (&mesh.nodes, &free_index, &d, &cancel);
                sc.spawn(move || {
                    let mut out: Vec<faer::sparse::Triplet<usize, usize, f64>> =
                        Vec::with_capacity(run.len() * 500);
                    for (ei, t) in run.iter().enumerate() {
                        if ei % 256 == 0 && cancel.load(std::sync::atomic::Ordering::Relaxed) {
                            return Err(FeaError::Cancelled);
                        }
                        let k = element_stiffness(nodes, t, d);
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
                                    out.push(faer::sparse::Triplet::new(fr, fc, k[r * 30 + c]));
                                }
                            }
                        }
                    }
                    Ok(out)
                })
            })
            .collect();
        // the workers do not know `stop`: this thread asks it and tells them
        while !handles.iter().all(|h| h.is_finished()) {
            if stop() {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or(Err(FeaError::Invalid("A thread of the assembly failed".into())))
            })
            .collect()
    });
    // the parts stay apart (the matrix is made from them as they are, by several threads)
    let mut triplets: Vec<Triplets> = Vec::with_capacity(parts.len());
    for p in parts {
        triplets.push(p?);
    }
    let assemble_s = t1.elapsed().as_secs_f64();
    if stop() {
        return Err(FeaError::Cancelled);
    }
    let t2 = Instant::now();
    let mut rhs = vec![0.0f64; nfree];
    for i in 0..ndof {
        if free_index[i] != usize::MAX {
            rhs[free_index[i]] = force[i];
        }
    }
    // the order of the unknowns (METIS, or the default of the library with ROLIDIUM_FEA_ORDER=amd): made on the thread of the solution, so that Cancel does not wait for it
    let order: crate::solve::OrderJob = {
        let mesh_for_order = mesh.clone();
        let free = free_index.clone();
        Box::new(move || match std::env::var("ROLIDIUM_FEA_ORDER").as_deref() {
            Ok("amd") => None,
            other => {
                let nodes = if other == Ok("nd") {
                    Some(crate::solve::nested_dissection(&mesh_for_order))
                } else {
                    crate::solve::metis_order(&mesh_for_order)
                };
                let mut o = Vec::with_capacity(nfree);
                for &node in nodes.as_deref().unwrap_or(&[]) {
                    for c in 0..3 {
                        let fi = free[3 * node as usize + c];
                        if fi != usize::MAX {
                            o.push(fi);
                        }
                    }
                }
                (o.len() == nfree).then_some(o)
            }
        })
    };
    // the factor must fit by the same rule; started anyway, it must fit in the physical memory
    let factor_limit_mb = free_mb.filter(|_| checked).map(|f| {
        if anyway {
            total_mb.unwrap_or(f64::INFINITY)
        } else {
            crate::machine::usable_memory_mb(f)
        }
    });
    let (solution, times) = crate::solve::solve_spd(triplets, nfree, rhs, order, factor_limit_mb, stop)
        .map_err(|e| match e {
            crate::solve::SolveError::Stopped => FeaError::Cancelled,
            // the factor of the matrix is larger than the estimate from the nodes said: not made
            crate::solve::SolveError::Memory { numbers, need_mb } => {
                let free = free_mb.unwrap_or(0.0);
                let scale = need_mb / crate::machine::memory_for_nodes_mb(n_nodes);
                let fits = crate::refusal::size_that_fits(
                    setup.size,
                    n_nodes,
                    crate::machine::usable_memory_mb(free),
                    scale,
                );
                crate::refusal::refuse(crate::refusal::Refusal {
                    pattern: crate::refusal::FACTOR_MEMORY,
                    values: vec![
                        n_nodes.to_string(),
                        format!("{:.0}", numbers as f64 / 1.0e6),
                        crate::refusal::memory_text(need_mb),
                        crate::refusal::memory_text(free),
                        crate::mm(fits),
                    ],
                    suggested_size: Some(fits),
                    parts: Vec::new(),
                    memory: Some((need_mb, free)),
                    anyway: !anyway && total_mb.is_none_or(|t| need_mb < t),
                })
            }
            // the supports hold the body (checked above): a factorisation that failed is a matter of the numbers
            crate::solve::SolveError::Failed(why) if why == crate::solve::NOT_POSITIVE => {
                crate::refusal::refuse(crate::refusal::Refusal {
                    pattern: crate::refusal::NUMERIC,
                    values: vec![held_nodes.to_string(), n_nodes.to_string()],
                    ..Default::default()
                })
            }
            crate::solve::SolveError::Failed(why) => crate::refusal::refuse(crate::refusal::Refusal {
                pattern: crate::refusal::STOPPED,
                values: vec![why],
                ..Default::default()
            }),
        })?;
    let solve_s = t2.elapsed().as_secs_f64();
    let mut u = vec![0.0f64; ndof];
    for i in 0..ndof {
        if free_index[i] != usize::MAX {
            u[i] = solution[free_index[i]];
        }
    }
    if u.iter().any(|v| !v.is_finite()) {
        return Err(FeaError::Invalid(
            "The solution is not a number: the body is held in a way that does not work".into(),
        ));
    }
    // the stress at the nodes
    let t3 = Instant::now();
    let (stress, vm, element_error) = recover_stress(&mesh, &u, &d);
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
                reaction[i % 3] += internal[i] - force[i];
            }
        }
    }
    // the largest stress away from the singular places
    let t_pieces = Instant::now();
    let held: Vec<u32> = setup.supports.iter().map(|s| s.face).collect();
    let mut pieces = crate::singular::singular_pieces(surface, &held, setup.size);
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!(
            "singular pieces: {} pieces, {} triangles, {:.2} s",
            pieces.len(),
            surface.triangles.len(),
            t_pieces.elapsed().as_secs_f64()
        );
    }
    let mut unresolved_forces = 0usize;
    for l in &setup.loads {
        if let Load::ForceNear { curve, width, .. } = l {
            if *width < 2.0 * setup.size {
                unresolved_forces += 1;
                // a force with no width has no size of its own: the stress around it falls off slowly (as one over the distance), the reach is two elements
                let reach = 2.0 * setup.size;
                if curve.len() == 1 {
                    pieces.push(crate::singular::Piece {
                        a: curve[0],
                        b: curve[0],
                        kind: crate::singular::Kind::ConcentratedForce,
                        reach,
                        wide: reach,
                    });
                }
                for w in curve.windows(2) {
                    pieces.push(crate::singular::Piece {
                        a: w[0],
                        b: w[1],
                        kind: crate::singular::Kind::ConcentratedForce,
                        reach,
                        wide: reach,
                    });
                }
            }
        }
    }
    // the zones of the singularities do not shrink with the elements (half of the thickness of the wall at least): a zone that shrank would let the stress that is believed creep up to the singular place with every
    // finer mesh (the stress there grows without a limit), and the number would depend on the mesh and not on the part
    let wide_zone = crate::singular::Zone::new(&pieces, true);
    let zone = &wide_zone;
    // the stress that is believed is taken at a distance from the zone as well (`BELIEF_MARGIN` of its reach), so that the largest one is not on the edge of the places that are left out (where the stress rises
    // towards the singular curve and the number would be the value at the edge of the zone): the hot spot stress of the literature is read at half to one thickness from the singular toe
    let outside = |p: V3| zone.nearness(p) >= BELIEF_MARGIN;
    // which node carries the stress that is believed (D149): never one in a place that is left out or on its edge, and one on the slope that rises towards such a place only when the rise is that of
    // the part (a beam towards its root) and not that of the singularity
    let (away, away_at, believed_on_slope) =
        match believed_node(&mesh, &vm, n_nodes, &pieces, zone, setup.size) {
            Some((i, on_slope)) => (vm[i], mesh.nodes[i], on_slope),
            // every node is in a place that is left out (a body that is all support): the largest stress of all is what there is
            None => (max_vm, at_vm, false),
        };
    // the largest stress of all is not the one that is believed: it is in a place that is left out or on the slope towards one
    let peak_is_singular = max_vm > 0.0 && away < max_vm && len(sub(away_at, at_vm)) > 1e-9;
    let settle_stress = if peak_is_singular { away } else { max_vm };
    let singular = singular_places(&pieces, &mesh.nodes, &vm, setup.size, surface);
    let refine_hint = refinement_hint(&mesh, &element_error, &wide_zone);
    // the safety is measured on the stress that can be believed: where the largest stress is at the end of a support, it grows with every refinement and would give a safety that is too small
    let basis = if peak_is_singular { away } else { max_vm };
    let safety = if basis > 0.0 {
        setup.material.yield_strength / basis
    } else {
        f64::INFINITY
    };
    let safety_with_singular = if max_vm > 0.0 {
        setup.material.yield_strength / max_vm
    } else {
        f64::INFINITY
    };
    let mut safety_across = None;
    let mut safety_across_with = None;
    let mut across_at = [0.0; 3];
    if let Some(p) = &setup.print {
        let a = {
            let l = len(p.axis);
            if l > 0.0 {
                [p.axis[0] / l, p.axis[1] / l, p.axis[2] / l]
            } else {
                [0.0, 0.0, 1.0]
            }
        };
        // across the layers the part is held by the joints between them: they bear a tension square to them and a shear along them together (a quadratic interaction, the strength of the
        // joint in shear taken as 0.577 of its strength in tension), and the strength of the joint is `factor` of the strength of the material
        let strength = p.factor * setup.material.yield_strength;
        // the same rule as the safety along the layers (D179): the worst place away from the places that are left out, and the worst of all of them
        let (mut worst, mut worst_all) = (0.0f64, 0.0f64);
        for (i, s) in stress.iter().enumerate().take(n_nodes) {
            let t = [
                s[0] * a[0] + s[5] * a[1] + s[4] * a[2],
                s[5] * a[0] + s[1] * a[1] + s[3] * a[2],
                s[4] * a[0] + s[3] * a[1] + s[2] * a[2],
            ];
            let sn = dot(a, t);
            let tau = len(sub(t, [a[0] * sn, a[1] * sn, a[2] * sn]));
            let ratio = ((sn.max(0.0) / strength).powi(2) + (tau / (0.577 * strength)).powi(2)).sqrt();
            worst_all = worst_all.max(ratio);
            if outside(mesh.nodes[i]) && ratio > worst {
                worst = ratio;
                across_at = mesh.nodes[i];
            }
        }
        if worst > 1e-9 {
            safety_across = Some(1.0 / worst);
            safety_across_with = Some(1.0 / worst_all.max(worst));
        }
    }
    if peak_is_singular {
        let more = (max_vm / away - 1.0) * 100.0;
        warnings.push(if more > 20.0 {
            format!(
                "The stress is {max_vm:.1} MPa (safety {safety_with_singular:.2}) with the singular places and {away:.1} MPa (safety {safety:.2}) without them: they differ by {more:.0} %. The largest stress of all is at the end of a support, at a force with no width or at a sharp inner edge, where it grows with every refinement of the mesh and is not to be believed; the safety is worked out without these places. Round the edge, or spread the support or the force over more of the face, to see what the part really bears there"
            )
        } else {
            format!(
                "The largest stress of all ({max_vm:.1} MPa) is at a singular place (the end of a support, a force with no width, a sharp inner edge); the safety is worked out without these places ({away:.1} MPa)"
            )
        });
    }
    if unresolved_forces > 0 {
        warnings.push(format!(
            "{unresolved_forces} force(s) on an edge or at a point have no width that the elements of {} mm can show: the force is spread over the elements next to the place and the place is left out of the stress that is believed. Give the force a width (the size of the real contact, at least {:.1} mm) to see what it does",
            crate::mm(setup.size),
            2.0 * setup.size
        ));
    }
    if safety < 1.0 {
        warnings.push("The largest stress is above the strength of the material: the part would yield or break, and the linear result is no longer true".into());
    }
    // the walls that the elements cannot resolve: rays from the surface find the thickness of the body at some hundreds of places
    let t_walls = Instant::now();
    let walls = crate::singular::thickness_samples(surface, 300);
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!("wall rays: {:.2} s", t_walls.elapsed().as_secs_f64());
    }
    let thin = walls.iter().filter(|t| **t < 2.0 * setup.size).count();
    // the number of elements through the wall, place by place (the row of the summary and the layer of the view); its thinnest wall is also the one of the warning
    // (D179: the warning told the thinnest of the rays, the row the thinnest by area, two numbers for one wall)
    let wall = crate::walls::wall_map(surface, &mesh);
    if !walls.is_empty() && thin as f64 > 0.02 * walls.len() as f64 {
        warnings.push(format!(
            "The wall of the body is thinner than two elements of {} mm at about {:.0} % of the surface (the thinnest {:.2} mm): bending is stiffer in the result than in the part, and the stress there is not to be trusted; ask for smaller elements",
            crate::mm(setup.size),
            100.0 * thin as f64 / walls.len() as f64,
            wall.thinnest
        ));
    }
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!("wall map: {:.2} s", t_walls.elapsed().as_secs_f64());
    }
    Ok(Analysis {
        wall_thinnest: wall.thinnest,
        wall_fewest: wall.fewest,
        wall_coarse_share: wall.coarse_share,
        wall_through: wall.through,
        stats: Stats {
            nodes: n_nodes,
            elements: mesh.tets.len(),
            dofs: ndof,
            mesh_s,
            assemble_s,
            mesh_reused,
            solve_s,
            recover_s,
            build_s: times.build_s,
            order_s: times.order_s,
            symbolic_s: times.symbolic_s,
            factor_s: times.factor_s,
            back_s: times.back_s,
            threads: times.threads,
        },
        mesh,
        displacement: u,
        stress,
        von_mises: vm,
        element_error,
        refine_hint,
        max_von_mises: max_vm,
        max_von_mises_at: at_vm,
        max_von_mises_away: away,
        max_von_mises_away_at: away_at,
        believed_at_zone_edge: believed_on_slope,
        peak_is_singular,
        settle_stress,
        max_displacement: max_u,
        max_displacement_at: at_u,
        safety,
        ultimate_factor: ULTIMATE_FACTOR,
        safety_ultimate: if basis > 0.0 {
            setup.material.ultimate / (ULTIMATE_FACTOR * basis)
        } else {
            f64::INFINITY
        },
        safety_with_singular,
        safety_across_layers: safety_across,
        safety_across_with_singular: safety_across_with,
        safety_across_at: across_at,
        layer_strength: setup
            .print
            .as_ref()
            .map_or(0.0, |p| p.factor * setup.material.yield_strength),
        ultimate_over_yield: setup.material.ultimate / setup.material.yield_strength.max(1e-12),
        singular,
        reaction,
        applied,
        warnings,
    })
}

/// The node whose stress is believed (D149), and whether it lies on a slope that rises towards a place that is left out. The nodes outside the places that are left out (`BELIEF_MARGIN` reaches from every
/// singular curve) are taken from the largest stress down:
/// - a node that is a peak of the whole field (no node of the elements around it and around those has a larger stress, the nodes in the places that are left out counted too) is taken: the stress has its
///   largest value there and falls on every side, so it is a stress of the part;
/// - a node that is no peak lies on a slope that leads into a place that is left out (every larger node outside was looked at before it). The stress of a singularity falls quickly with the distance, the
///   stress of the part (a beam towards its held end) changes evenly. The largest stress is read in two bands farther from the singular curve, one and two reaches beyond the node (the largest value
///   of a band: the stress on the surface, where a bent wall has it): the node is taken only when the rise over the last reach towards the curve is under 5 % of the stress or not more than twice
///   the rise over the reach before it. Otherwise the node is in the band where the singularity lifts the stress, and it is passed over.
///
/// This is the reading of the hot spot stress of the literature on welded joints: the stress is read where the peak of the notch no longer shows, not at the edge of what is left out.
fn believed_node(
    mesh: &TetMesh,
    vm: &[f64],
    n_nodes: usize,
    pieces: &[crate::singular::Piece],
    zone: &crate::singular::Zone,
    size: f64,
) -> Option<(usize, bool)> {
    let outside = |p: V3| zone.nearness(p) >= BELIEF_MARGIN;
    let mut order: Vec<u32> = (0..n_nodes as u32)
        .filter(|&i| vm[i as usize] > 0.0 && outside(mesh.nodes[i as usize]))
        .collect();
    if order.is_empty() {
        return None;
    }
    order.sort_by(|a, b| vm[*b as usize].total_cmp(&vm[*a as usize]).then(a.cmp(b)));
    if pieces.is_empty() {
        return Some((order[0] as usize, false));
    }
    // node -> its elements
    let mut start = vec![0u32; n_nodes + 1];
    for t in &mesh.tets {
        for &n in t.iter() {
            start[n as usize + 1] += 1;
        }
    }
    for i in 0..n_nodes {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut tets_of = vec![0u32; start[n_nodes] as usize];
    for (e, t) in mesh.tets.iter().enumerate() {
        for &n in t.iter() {
            tets_of[fill[n as usize] as usize] = e as u32;
            fill[n as usize] += 1;
        }
    }
    let ring = |i: usize| -> Vec<u32> {
        let mut v: Vec<u32> = tets_of[start[i] as usize..start[i + 1] as usize]
            .iter()
            .flat_map(|&e| mesh.tets[e as usize].iter().copied())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let is_peak = |i: usize| -> bool {
        let first = ring(i);
        if first.iter().any(|&j| vm[j as usize] > vm[i]) {
            return false;
        }
        first
            .iter()
            .all(|&j| ring(j as usize).iter().all(|&k| vm[k as usize] <= vm[i]))
    };
    // how far a node is from the singular curves, in reaches, out to FAR of them (a zone of the same curves with a reach that is FAR times as long)
    const FAR: f64 = 8.0;
    let far_pieces: Vec<crate::singular::Piece> = pieces
        .iter()
        .map(|p| crate::singular::Piece {
            wide: p.wide * FAR,
            ..*p
        })
        .collect();
    let far = crate::singular::Zone::new(&far_pieces, true);
    // (reaches from the curve, the reach in mm); `None`: farther than FAR reaches from every curve
    let from_curve = |p: V3| far.nearest(p).map(|(n, reach)| (n * FAR, reach / FAR));
    // the nodes by cells
    let cell = size.max(1e-9);
    let key = |p: V3| {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    let mut grid: std::collections::HashMap<[i64; 3], Vec<u32>> = std::collections::HashMap::new();
    let mut reaches_of: Vec<f32> = Vec::new();
    let debug = std::env::var_os("ROLIDIUM_BELIEF_DEBUG").is_some();
    let mut first_slope: Option<usize> = None;
    for (tested, &i) in order.iter().enumerate() {
        let i = i as usize;
        let p = mesh.nodes[i];
        if is_peak(i) {
            if debug {
                eprintln!(
                    "BELIEF peak {:.2} MPa at ({:.2}, {:.2}, {:.2}) after {tested} nodes on slopes",
                    vm[i], p[0], p[1], p[2]
                );
            }
            return Some((i, false));
        }
        let Some((d0, reach)) = from_curve(p) else {
            // no peak, and far from every singular curve: the stress of the part, on its way up to a place that is left out
            return Some((i, false));
        };
        if grid.is_empty() {
            for (j, q) in mesh.nodes.iter().enumerate().take(n_nodes) {
                grid.entry(key(*q)).or_default().push(j as u32);
            }
            reaches_of = vec![f32::NAN; n_nodes];
        }
        // the largest stress in the bands one and two reaches farther from the curve, among the nodes around this one
        let mut band = [0.0f64; 2];
        let mut found = [false; 2];
        let radius = 2.75 * reach;
        let (k, span) = (key(p), (radius / cell).ceil() as i64);
        for dz in -span..=span {
            for dy in -span..=span {
                for dx in -span..=span {
                    let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &j in list {
                        let q = mesh.nodes[j as usize];
                        let apart = len(sub(q, p));
                        if apart > radius {
                            continue;
                        }
                        if reaches_of[j as usize].is_nan() {
                            reaches_of[j as usize] = from_curve(q).map_or(f32::MAX, |(n, _)| n as f32);
                        }
                        let more = reaches_of[j as usize] as f64 - d0;
                        for (b, done) in found.iter_mut().enumerate() {
                            let mid = (b + 1) as f64;
                            if (more - mid).abs() <= 0.5 && apart <= (mid + 0.75) * reach {
                                band[b] = band[b].max(vm[j as usize]);
                                *done = true;
                            }
                        }
                    }
                }
            }
        }
        let v0 = vm[i];
        let singular_rise = if found[0] {
            let rise_near = v0 - band[0];
            let rise_far = if found[1] {
                (band[0] - band[1]).max(0.0)
            } else {
                0.0
            };
            rise_near > 0.05 * v0 && rise_near > 2.0 * rise_far
        } else {
            // the body ends within a reach beyond the node: nothing to compare with
            false
        };
        if debug && tested < 40 {
            eprintln!(
                "BELIEF slope {:.2} MPa at ({:.2}, {:.2}, {:.2}), {:.2} reaches from the curve: one reach farther {:.2}, two {:.2} -> {}",
                v0, p[0], p[1], p[2], d0, band[0], band[1],
                if singular_rise { "the rise of a singularity, passed over" } else { "the rise of the part, taken" }
            );
        }
        if !singular_rise {
            return Some((i, true));
        }
        first_slope.get_or_insert(i);
        // (a guard for a mesh where very many nodes lie on such slopes: the search ends with the largest of them, and the note says that it is at the edge)
        if tested >= 50_000 {
            break;
        }
    }
    first_slope.map(|i| (i, true))
}

/// The places for a finer mesh (D123): the elements with the largest error of the stress (the estimate of Zienkiewicz and Zhu) outside the zones of the singularities, where more elements do not help; every one
/// gives its middle and 0.6 of its own size. At most a sixth of the elements and 20 000 places, none where the error is under an eighth of the largest (a first round that is too timid leaves the stress where the mesh is coarse 10 % short, and the second round then jumps: measured on the bracket).
fn refinement_hint(mesh: &TetMesh, error: &[f64], zone: &crate::singular::Zone) -> Vec<[f64; 4]> {
    let centre = |t: &[u32; 10]| -> V3 {
        let mut c = [0.0; 3];
        for &v in &t[..4] {
            for k in 0..3 {
                c[k] += mesh.nodes[v as usize][k] / 4.0;
            }
        }
        c
    };
    let mut cand: Vec<(f64, usize)> = Vec::new();
    for (i, t) in mesh.tets.iter().enumerate() {
        if !zone.contains(centre(t)) {
            cand.push((error[i], i));
        }
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(&(top, _)) = cand.first() else {
        return Vec::new();
    };
    let limit = (mesh.tets.len() / 6).min(20_000);
    cand.iter()
        .take(limit)
        .take_while(|(e, _)| *e >= top / 8.0)
        .map(|&(_, i)| {
            let t = &mesh.tets[i];
            let p = [
                mesh.nodes[t[0] as usize],
                mesh.nodes[t[1] as usize],
                mesh.nodes[t[2] as usize],
                mesh.nodes[t[3] as usize],
            ];
            // the edge of the regular tetrahedron of the same volume
            let h = (6.0 * std::f64::consts::SQRT_2 * crate::mesh::tet_volume(&p).abs()).cbrt();
            let c = centre(t);
            [c[0], c[1], c[2], 0.5 * h]
        })
        .collect()
}

/// The singular places for the text and the view: the pieces of the curves are put into groups by nearness (a place is told once, with the kind that matters most: a force with no width, the end of a
/// support, a sharp inner edge), and every group says where the stress is largest within the reach of its own pieces (not farther: a place that is no singularity is not to be named by it).
fn singular_places(
    pieces: &[crate::singular::Piece],
    nodes: &[V3],
    vm: &[f64],
    size: f64,
    surface: &SurfaceMesh,
) -> Vec<SingularPlace> {
    use crate::singular::Kind;
    let (lo, hi) = surface.bounds();
    let diag = len(sub(hi, lo));
    let radius = (5.0 * size).max(0.08 * diag);
    let rank = |k: Kind| match k {
        Kind::ConcentratedForce => 3,
        Kind::SupportEdge => 2,
        Kind::InnerEdge => 1,
        Kind::LoadEdge => 0,
    };
    // (kind, sum of the middles, count, the pieces)
    struct Group {
        kind: Kind,
        sum: V3,
        n: usize,
        pieces: Vec<crate::singular::Piece>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for pc in pieces {
        let (a, b, k) = (&pc.a, &pc.b, &pc.kind);
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
        let found = groups.iter_mut().find(|g| {
            let c = [
                g.sum[0] / g.n as f64,
                g.sum[1] / g.n as f64,
                g.sum[2] / g.n as f64,
            ];
            len(sub(m, c)) <= radius
        });
        match found {
            Some(g) => {
                for c in 0..3 {
                    g.sum[c] += m[c];
                }
                g.n += 1;
                if rank(*k) > rank(g.kind) {
                    g.kind = *k;
                }
                g.pieces.push(*pc);
            }
            None => groups.push(Group {
                kind: *k,
                sum: m,
                n: 1,
                pieces: vec![*pc],
            }),
        }
    }
    let mut out: Vec<SingularPlace> = groups
        .into_iter()
        .map(|g| {
            let c = [
                g.sum[0] / g.n as f64,
                g.sum[1] / g.n as f64,
                g.sum[2] / g.n as f64,
            ];
            let zone = crate::singular::Zone::new(&g.pieces, false);
            let (mut best, mut at) = (0.0f64, c);
            for (i, p) in nodes.iter().enumerate() {
                if vm[i] > best && zone.contains(*p) {
                    best = vm[i];
                    at = *p;
                }
            }
            SingularPlace {
                kind: g.kind,
                at,
                stress: best,
            }
        })
        .collect();
    out.sort_by(|a, b| b.stress.total_cmp(&a.stress));
    // two groups that name the same node are one place
    let mut seen: Vec<V3> = Vec::new();
    out.retain(|p| {
        if seen.iter().any(|q| len(sub(*q, p.at)) < 1e-9) {
            false
        } else {
            seen.push(p.at);
            true
        }
    });
    // the places where the stress is small are no trouble: only those near the largest one are told
    let top = out.first().map_or(0.0, |p| p.stress);
    out.retain(|p| p.stress >= 0.3 * top || p.kind == Kind::ConcentratedForce);
    out.truncate(8);
    out
}

fn list(v: &[u32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")
}

/// A virtual strain gauge: a point on the part, and the direction in which the strain is read (None: the three directions of the axes and the stress only).
#[derive(Debug, Clone, PartialEq)]
pub struct Gauge {
    pub at: V3,
    pub dir: Option<V3>,
}

/// What a virtual strain gauge reads.
#[derive(Debug, Clone)]
pub struct GaugeResult {
    pub at: V3,
    pub dir: Option<V3>,
    /// The strain tensor of the element that the point lies in (xx, yy, zz, yz, zx, xy; the shear as the engineering strain).
    pub strain: [f64; 6],
    /// The strain along `dir`, in microstrain (millionths), what a real gauge reads (None without a direction).
    pub microstrain: Option<f64>,
    /// The stress at the point (xx, yy, zz, yz, zx, xy; MPa) from the smoothed field, its von Mises value, and its component along `dir`.
    pub stress: [f64; 6],
    pub von_mises: f64,
    pub stress_along: Option<f64>,
    /// The movement of the point (mm).
    pub displacement: [f64; 3],
    /// How far the point is from the body (mm; 0 when it lies in an element): a point that is off the surface reads the nearest element.
    pub distance: f64,
}

/// The readings of virtual strain gauges at points of a result: the element that holds the point (the nearest when it is outside), the strain from the movement of its nodes at the point, the stress from the smoothed
/// field of the corners, the movement of the point from the shape functions of the element. A gauge in the model reads in an instant: the calculation is not made again.
pub fn gauge_results(a: &Analysis, setup: &Setup, gauges: &[Gauge]) -> Vec<GaugeResult> {
    let mesh = &a.mesh;
    let d = setup.material.matrix();
    let mut out = Vec::new();
    for g in gauges {
        // the element with the barycentric coordinates that are the least negative
        let mut best: Option<(f64, usize, [f64; 4])> = None;
        for (ti, t) in mesh.tets.iter().enumerate() {
            let p: [V3; 4] = std::array::from_fn(|k| mesh.nodes[t[k] as usize]);
            let (e1, e2, e3) = (sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0]));
            let det = dot(e1, cross(e2, e3));
            if det.abs() < 1e-18 {
                continue;
            }
            let r = sub(g.at, p[0]);
            let l1 = dot(r, cross(e2, e3)) / det;
            let l2 = dot(e1, cross(r, e3)) / det;
            let l3 = dot(e1, cross(e2, r)) / det;
            let l = [1.0 - l1 - l2 - l3, l1, l2, l3];
            let worst = l.iter().cloned().fold(f64::MAX, f64::min);
            if best.is_none_or(|b| worst > b.0) {
                best = Some((worst, ti, l));
            }
        }
        let Some((worst, ti, l)) = best else { continue };
        let t = &mesh.tets[ti];
        let mut ue = [0.0f64; 30];
        for n in 0..10 {
            for c in 0..3 {
                ue[3 * n + c] = a.displacement[3 * t[n] as usize + c];
            }
        }
        let (b, _) = strain_matrix(&mesh.nodes, t, l);
        let mut strain = [0.0; 6];
        for i in 0..6 {
            for c in 0..30 {
                strain[i] += b[i][c] * ue[c];
            }
        }
        let _ = d;
        // the stress of the smoothed field at the corners, joined at the point
        let mut stress = [0.0; 6];
        for k in 0..4 {
            for i in 0..6 {
                stress[i] += l[k].clamp(0.0, 1.0) * a.stress[t[k] as usize][i];
            }
        }
        let norm: f64 = l.iter().map(|v| v.clamp(0.0, 1.0)).sum::<f64>().max(1e-12);
        for v in &mut stress {
            *v /= norm;
        }
        // the movement: the quadratic shape functions of the element at the point
        let phi = [
            l[0] * (2.0 * l[0] - 1.0),
            l[1] * (2.0 * l[1] - 1.0),
            l[2] * (2.0 * l[2] - 1.0),
            l[3] * (2.0 * l[3] - 1.0),
            4.0 * l[0] * l[1],
            4.0 * l[1] * l[2],
            4.0 * l[0] * l[2],
            4.0 * l[0] * l[3],
            4.0 * l[1] * l[3],
            4.0 * l[2] * l[3],
        ];
        let mut disp = [0.0; 3];
        for n in 0..10 {
            for c in 0..3 {
                disp[c] += phi[n] * ue[3 * n + c];
            }
        }
        let along = |tensor: &[f64; 6], shear_half: f64, n: V3| -> f64 {
            // the order xx, yy, zz, yz, zx, xy; a shear stored as the engineering one is halved for the tensor
            let (xx, yy, zz) = (tensor[0], tensor[1], tensor[2]);
            let (yz, zx, xy) = (
                tensor[3] * shear_half,
                tensor[4] * shear_half,
                tensor[5] * shear_half,
            );
            n[0] * (xx * n[0] + xy * n[1] + zx * n[2])
                + n[1] * (xy * n[0] + yy * n[1] + yz * n[2])
                + n[2] * (zx * n[0] + yz * n[1] + zz * n[2])
        };
        let unit = g.dir.map(|v| {
            let l = len(v);
            if l > 0.0 {
                [v[0] / l, v[1] / l, v[2] / l]
            } else {
                [1.0, 0.0, 0.0]
            }
        });
        out.push(GaugeResult {
            at: g.at,
            dir: unit,
            strain,
            microstrain: unit.map(|n| along(&strain, 0.5, n) * 1.0e6),
            von_mises: von_mises(&stress),
            stress_along: unit.map(|n| along(&stress, 1.0, n)),
            stress,
            displacement: disp,
            distance: if worst >= 0.0 {
                0.0
            } else {
                -worst * len(sub(mesh.nodes[t[1] as usize], mesh.nodes[t[0] as usize]))
            },
        });
    }
    out
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The volume mesh by Netgen (D121): the triangles of the surface of the body go to the mesh generator, which makes its own surface mesh (keeping the sharp edges) and fills the body with tetrahedra; the sizes
//! are the size asked for, smaller where the surface is curved (a hole, a round) and where the caller wants more (the places where the error of the stress was large). The nodes of the mesh lie on the
//! triangles of the surface; the nodes in the middle of the edges of the boundary are put on the surface afterwards (`mesh::quadratic`), which is what makes a round hole round.

use crate::mesh::{quadratic, tet_volume, FeaError, TetMesh};
use crate::quality::measure;
use crate::surface::{cross, dot, len, mul, sub, SurfaceIndex, SurfaceMesh, V3};
use std::collections::HashMap;

/// Places where the elements have to be smaller because the surface is curved there: the radius of curvature is found from the angle between two neighbouring triangles of one face; the size is a
/// part of the radius (an element of a third of the radius makes a circle of nineteen), but never more than `size` nor less than a sixth of it.
pub fn curvature_sizes(surface: &SurfaceMesh, size: f64) -> Vec<[f64; 4]> {
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let mut normal = Vec::with_capacity(surface.triangles.len());
    let mut centre = Vec::with_capacity(surface.triangles.len());
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(n);
        normal.push(if l > 0.0 { mul(n, 1.0 / l) } else { [0.0; 3] });
        centre.push([
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ]);
    }
    let mut edges: HashMap<([i64; 3], [i64; 3]), Vec<u32>> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (key(p[e]), key(p[(e + 1) % 3]));
            edges
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(t as u32);
        }
    }
    let min_h = size / 6.0;
    let mut best: HashMap<[i64; 3], (f64, V3)> = HashMap::new();
    let mut pairs: Vec<_> = edges.into_values().filter(|u| u.len() == 2).collect();
    pairs.sort();
    for u in pairs {
        let (a, b) = (u[0] as usize, u[1] as usize);
        if surface.face_of_tri[a] != surface.face_of_tri[b] {
            continue;
        }
        let cosv = dot(normal[a], normal[b]).clamp(-1.0, 1.0);
        let theta = cosv.acos();
        // a flat place, or a corner that is not a smooth curve
        if theta < 0.5f64.to_radians() || theta > 40f64.to_radians() {
            continue;
        }
        let d = len(sub(centre[a], centre[b]));
        let r = d / theta;
        let h = (0.35 * r).clamp(min_h, size);
        if h >= size * 0.999 {
            continue;
        }
        let at = mul(
            [
                centre[a][0] + centre[b][0],
                centre[a][1] + centre[b][1],
                centre[a][2] + centre[b][2],
            ],
            0.5,
        );
        let cell = (h * 0.5).max(1e-6);
        let k = [
            (at[0] / cell).floor() as i64,
            (at[1] / cell).floor() as i64,
            (at[2] / cell).floor() as i64,
        ];
        let e = best.entry(k).or_insert((h, at));
        if h < e.0 {
            *e = (h, at);
        }
    }
    let mut out: Vec<[f64; 4]> = best.into_values().map(|(h, p)| [p[0], p[1], p[2], h]).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // at most a few thousand places: the finest first
    if out.len() > 6000 {
        out.sort_by(|a, b| a[3].total_cmp(&b[3]));
        out.truncate(6000);
    }
    out
}

/// A face narrower than the elements gets elements of its width, but not smaller than the size of the elements over this.
pub const NARROW_LOWEST: f64 = 3.0;

/// The width of every face of the surface: twice its area over the length of its edges (the width of a band; a disc gets half its radius). Faces are numbered as in `face_of_tri`.
pub fn face_widths(surface: &SurfaceMesh) -> HashMap<u32, f64> {
    let mut area: HashMap<u32, f64> = HashMap::new();
    let mut open: HashMap<[u64; 6], (u32, f64)> = HashMap::new();
    let mut rim: HashMap<u32, f64> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        let f = surface.face_of_tri[t];
        *area.entry(f).or_insert(0.0) += 0.5 * len(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        for e in 0..3 {
            let (a, b) = (p[e], p[(e + 1) % 3]);
            let (a, b) = if a < b { (a, b) } else { (b, a) };
            let k = [
                a[0].to_bits(),
                a[1].to_bits(),
                a[2].to_bits(),
                b[0].to_bits(),
                b[1].to_bits(),
                b[2].to_bits(),
            ];
            match open.remove(&k) {
                Some((g, l)) if g != f => {
                    *rim.entry(f).or_insert(0.0) += l;
                    *rim.entry(g).or_insert(0.0) += l;
                }
                Some(_) => {}
                None => {
                    open.insert(k, (f, len(sub(b, a))));
                }
            }
        }
    }
    area.into_iter()
        .filter_map(|(f, a)| rim.get(&f).filter(|r| **r > 0.0).map(|r| (f, 2.0 * a / r)))
        .collect()
}

/// Places where the elements have to be smaller because a face of the body is narrower than `size` (a flank of a thread, a narrow band): its points get elements of its width
/// (`face_widths`), but not smaller than `size` over `NARROW_LOWEST` (D179: the mesher ended its process on the narrow faces of a thread with elements wider than them).
pub fn narrow_face_sizes(surface: &SurfaceMesh, size: f64) -> Vec<[f64; 4]> {
    let widths = face_widths(surface);
    let min_h = size / NARROW_LOWEST;
    let mut best: HashMap<[i64; 3], (f64, V3)> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let Some(width) = widths.get(&surface.face_of_tri[t]) else {
            continue;
        };
        let h = width.max(min_h);
        if h >= size {
            continue;
        }
        let p = surface.tri(t);
        let at = [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ];
        let k = [
            (at[0] / h).floor() as i64,
            (at[1] / h).floor() as i64,
            (at[2] / h).floor() as i64,
        ];
        let e = best.entry(k).or_insert((h, at));
        if h < e.0 {
            *e = (h, at);
        }
    }
    let mut out: Vec<[f64; 4]> = best.into_values().map(|(h, p)| [p[0], p[1], p[2], h]).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if out.len() > 6000 {
        out.sort_by(|a, b| a[3].total_cmp(&b[3]));
        out.truncate(6000);
    }
    out
}

/// What decides how many elements the mesher makes of a surface, for the forecast: the area of the surface in units of the square of the local size of the elements (smaller than `size` where the surface is
/// curved and, when `narrow` (the surface was prepared for the mesher: `prepare::Prepared::narrow`), on a face narrower than the elements, the same rules as `curvature_sizes`
/// and `narrow_face_sizes`).
pub fn local_sizes(surface: &SurfaceMesh, size: f64, narrow: bool) -> (Vec<f64>, Vec<f64>) {
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let n = surface.triangles.len();
    let mut normal = Vec::with_capacity(n);
    let mut centre = Vec::with_capacity(n);
    let mut area = Vec::with_capacity(n);
    for t in 0..n {
        let p = surface.tri(t);
        let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(c);
        area.push(0.5 * l);
        normal.push(if l > 0.0 { mul(c, 1.0 / l) } else { [0.0; 3] });
        centre.push([
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ]);
    }
    let mut edges: HashMap<([i64; 3], [i64; 3]), Vec<u32>> = HashMap::new();
    for t in 0..n {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (key(p[e]), key(p[(e + 1) % 3]));
            edges
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(t as u32);
        }
    }
    let mut h = vec![size; n];
    for u in edges.into_values().filter(|u| u.len() == 2) {
        let (a, b) = (u[0] as usize, u[1] as usize);
        if surface.face_of_tri[a] != surface.face_of_tri[b] {
            continue;
        }
        let theta = dot(normal[a], normal[b]).clamp(-1.0, 1.0).acos();
        if theta < 0.5f64.to_radians() || theta > 40f64.to_radians() {
            continue;
        }
        let r = len(sub(centre[a], centre[b])) / theta;
        let local = (0.35 * r).clamp(size / 6.0, size);
        h[a] = h[a].min(local);
        h[b] = h[b].min(local);
    }
    // the faces narrower than the elements (the same rule as `narrow_face_sizes`)
    let widths = if narrow {
        face_widths(surface)
    } else {
        HashMap::new()
    };
    for t in 0..n {
        if let Some(w) = widths.get(&surface.face_of_tri[t]) {
            h[t] = h[t].min(w.max(size / NARROW_LOWEST));
        }
    }
    (area, h)
}

/// How many tetrahedra the mesher makes of a body with elements of about `size` (the first mesh, before any refinement). The body is `volume` mm3 of regular elements (about 3.8 per h^3) and, near the surface,
/// elements that are smaller where the surface is curved and where the wall is thin (the local size is the thickness over 1.2, but not below a sixth of `size`): a layer of two sizes beside the surface counts
/// with its local size. Fitted on the examples of the program and on a thin-walled model (the elements of the first mesh within 1.3 times, docs/SIMULATION.md).
pub fn estimate_elements(surface: &SurfaceMesh, volume: f64, size: f64, narrow: bool) -> usize {
    const PER_CUBE: f64 = 3.8;
    const THICKNESS_OVER: f64 = 1.2;
    const LAYER: f64 = 2.0;
    const LOWEST: f64 = 1.0 / 6.0;
    let samples = crate::singular::thickness_by_triangle(surface, 400);
    // the estimate at one size of the elements
    let at = |h: f64| -> f64 {
        let (area, curved) = local_sizes(surface, h, narrow);
        let total: f64 = area.iter().sum();
        let covered: f64 = samples.iter().map(|(t, _)| area[*t]).sum();
        let mut extra = 0.0;
        if covered > 0.0 {
            for (t, thickness) in &samples {
                let local = curved[*t]
                    .min((thickness / THICKNESS_OVER).max(h * LOWEST))
                    .max(h * LOWEST);
                let depth = (thickness / 2.0).min(LAYER * h);
                extra += (area[*t] / covered * total) * depth * (1.0 / local.powi(3) - 1.0 / h.powi(3));
            }
        }
        if std::env::var_os("ROLIDIUM_ESTIMATE_DEBUG").is_some() {
            eprintln!(
                "estimate: size {h:.3} base {:.0} extra {:.0} surface {:.0} narrow {narrow}",
                volume.abs() / h.powi(3),
                extra,
                surface_load(surface, h, narrow)
            );
        }
        PER_CUBE * (volume.abs() / h.powi(3) + extra)
    };
    // D181: the estimate jumps with the size where faces and walls cross the size of the elements (a body with a thread: the estimate at one size was 0.63 of the one at
    // a size 3 % smaller, and the mesh had 1.3 times it), so it is taken as the largest of the estimates at the size and at 5 and 10 % smaller sizes, each scaled to the size
    // by the cube; on a body with faces narrower than the elements the mesher makes more than that (up to 1.2 times), so 25 % are added there: the forecast errs high
    let mut n = at(size);
    for k in [0.95, 0.9] {
        n = n.max(at(size * k) * k * k * k);
    }
    if narrow {
        n *= NARROW_MARGIN;
    }
    n.max(500.0) as usize
}

/// What the estimate of the elements of a body with faces narrower than the elements is raised by (D181, see `estimate_elements`).
pub const NARROW_MARGIN: f64 = 1.25;

pub fn surface_load(surface: &SurfaceMesh, size: f64, narrow: bool) -> f64 {
    let (a, h) = local_sizes(surface, size, narrow);
    a.iter().zip(&h).map(|(a, h)| a / (h * h)).sum()
}

static WORKER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Names the program that meshes in a process of its own (it must call `rolidium_netgen::worker_main` when its first argument is `rolidium_netgen::WORKER_ARG`; the program itself does). From then on the mesh
/// generator runs in a child process: when the library ends the process (it calls `abort` on some surfaces), the analysis gets an error and goes on with the simpler mesh, and a cancel stops the meshing at
/// once. Without it (the tests of the library) the mesh generator runs on a thread of this process.
pub fn set_mesh_worker(program: std::path::PathBuf) {
    let _ = WORKER.set(program);
}

/// When the program was started as the process that only meshes (`rolidium_netgen::WORKER_ARG` and two files), does that and gives the code to end with; else names this
/// program as the mesh worker (`set_mesh_worker`) and gives None. For the programs of the command line and of the server (D179: their meshes ran on a thread, and a cancelled one
/// ran on into the end of the process).
pub fn worker_or_set(args: &[String]) -> Option<i32> {
    if args.first().map(String::as_str) == Some(rolidium_netgen::WORKER_ARG) && args.len() == 3 {
        return Some(rolidium_netgen::worker_main(
            std::path::Path::new(&args[1]),
            std::path::Path::new(&args[2]),
        ));
    }
    if let Ok(me) = std::env::current_exe() {
        set_mesh_worker(me);
    }
    None
}

/// Ends the program with `code` (`rolidium_netgen::exit`: a mesh that still runs on a thread of the process does not make the end fail).
pub fn exit(code: i32) -> ! {
    rolidium_netgen::exit(code)
}

/// The program named by `set_mesh_worker`, if any (`ROLIDIUM_MESH_IN_PROCESS` turns the separate process off).
pub fn mesh_worker() -> Option<&'static std::path::Path> {
    if std::env::var_os("ROLIDIUM_MESH_IN_PROCESS").is_some() {
        return None;
    }
    WORKER.get().map(|p| p.as_path())
}

/// How many more orders of the triangles are tried when the library ends its process.
const RETRIES: usize = 5;

/// Another order of the triangles, the same for the same `seed` (a linear congruential generator and the shuffle of Fisher and Yates).
fn shuffle(order: &mut [usize], seed: u64) {
    for (i, o) in order.iter_mut().enumerate() {
        *o = i;
    }
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for i in (1..order.len()).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = ((state >> 33) as usize) % (i + 1);
        order.swap(i, j);
    }
}

/// One run of the mesh generator: in the process of its own when there is one, else on a thread of this process (which the library cannot be told to stop: the thread is let go when the person cancels).
fn run_netgen(
    tris: Vec<[[f64; 3]; 3]>,
    size: f64,
    local: Vec<[f64; 4]>,
    stop: &dyn Fn() -> bool,
) -> Result<rolidium_netgen::Tets, FeaError> {
    use rolidium_netgen::NetgenError;
    if let Some(worker) = mesh_worker() {
        // The library ends its process on some closed, valid surfaces (a check of a range in its mesher of the surface: seen on a body of 1 728 flat faces made from a triangle mesh), and whether it does depends
        // on the order of the triangles only: the same surface in another order is meshed. So a run that ended that way is made again with the triangles in another order (the same orders every time).
        let mut order: Vec<usize> = (0..tris.len()).collect();
        let mut first: Option<String> = None;
        for attempt in 0..=RETRIES {
            let given: Vec<[[f64; 3]; 3]> = order.iter().map(|i| tris[*i]).collect();
            match rolidium_netgen::mesh_surface_isolated(worker, &given, size, 0.3, &local, stop) {
                Ok(m) => {
                    if attempt > 0 && std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
                        eprintln!("mesh: the mesh generator took the surface in the order number {attempt}");
                    }
                    return Ok(m);
                }
                Err(NetgenError::Cancelled) => return Err(FeaError::Cancelled),
                // the program file is gone (replaced by a newer package while the program runs): mesh here
                Err(NetgenError::NotStarted(_)) => break,
                Err(e @ NetgenError::Crashed { .. }) => {
                    first.get_or_insert(e.to_string());
                    if attempt == RETRIES {
                        return Err(FeaError::Invalid(first.unwrap_or_default()));
                    }
                    shuffle(&mut order, attempt as u64 + 1);
                }
                Err(e) => return Err(FeaError::Invalid(e.to_string())),
            }
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .name("netgen".into())
        .spawn(move || {
            let r = rolidium_netgen::mesh_surface(&tris, size, 0.3, &local);
            let _ = tx.send(r);
        })
        .map_err(|e| FeaError::Invalid(e.to_string()))?;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(r) => return r.map_err(|e| FeaError::Invalid(e.to_string())),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if stop() {
                    return Err(FeaError::Cancelled);
                }
            }
            Err(_) => {
                return Err(FeaError::Invalid(
                    "The mesh generator stopped without an answer".into(),
                ))
            }
        }
    }
}

/// Meshes the body with Netgen, elements of about `size`; `extra` are more places (x, y, z, size) where the elements have to be smaller.
pub fn mesh_body_netgen(
    surface: &SurfaceMesh,
    size: f64,
    extra: &[[f64; 4]],
    stop: &dyn Fn() -> bool,
) -> Result<TetMesh, FeaError> {
    if surface.triangles.is_empty() {
        return Err(FeaError::Invalid("The body has no surface".into()));
    }
    if !(size.is_finite() && size > 0.0) {
        return Err(FeaError::Invalid(
            "The size of the elements must be a positive number".into(),
        ));
    }
    let t_all = std::time::Instant::now();
    // the mesher gets a surface without long thin triangles and without triangles far smaller than the elements when it has such small ones (`prepare`); the elements are
    // placed on the faces of the body by the surface of the kernel (`quadratic` below)
    let (fit, prepared) = crate::prepare::for_mesher(surface, size);
    // (what the preparation found and did, for the log: the triangles before and after, the long and thin and the small ones before and after, how far the surface moved)
    crate::log(&format!("analysis: the surface for the mesher: {prepared:?}"));
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!("mesh: {prepared:?}");
    }
    let tris: Vec<[[f64; 3]; 3]> = (0..fit.triangles.len()).map(|t| fit.tri(t)).collect();
    let mut local = curvature_sizes(&fit, size);
    if prepared.narrow() {
        local.extend(narrow_face_sizes(&fit, size));
    }
    local.extend_from_slice(extra);

    if let Some(file) = std::env::var_os("ROLIDIUM_FEA_DUMP") {
        dump_surface(&fit, std::path::Path::new(&file));
    }
    crate::log(&format!(
        "analysis: meshing starts: a surface of {} triangles, elements of {} mm, {} places with smaller ones, {}",
        tris.len(),
        crate::mm(size),
        local.len(),
        if mesh_worker().is_some() {
            "the mesh generator in a process of its own"
        } else {
            "the mesh generator in this process"
        }
    ));
    let made = run_netgen(tris, size, local, stop);
    match &made {
        Ok(m) => crate::log(&format!("analysis: meshing done: {} tetrahedra", m.tets.len())),
        Err(e) => crate::log(&format!("analysis: meshing failed: {e}")),
    }
    let t_netgen = t_all.elapsed().as_secs_f64();
    let made = made?;
    let nodes: Vec<V3> = made.points;
    let mut tets: Vec<[u32; 4]> = Vec::with_capacity(made.tets.len());
    let mut flat = 0usize;
    let ideal = size * size * size / 100.0;
    for t in made.tets {
        let p = [
            nodes[t[0] as usize],
            nodes[t[1] as usize],
            nodes[t[2] as usize],
            nodes[t[3] as usize],
        ];
        let v = tet_volume(&p);
        if v.abs() < 1e-6 * ideal {
            flat += 1;
        } else if v < 0.0 {
            tets.push([t[0], t[2], t[1], t[3]]);
        } else {
            tets.push(t);
        }
    }
    if tets.is_empty() {
        return Err(FeaError::Invalid(format!(
            "No element of {} mm fits in the body: ask for smaller elements",
            crate::mm(size)
        )));
    }
    let t1 = std::time::Instant::now();
    let index = SurfaceIndex::new(surface, size);
    let t_index = t1.elapsed().as_secs_f64();
    let mut mesh = quadratic(surface, &index, nodes, tets, flat);
    let t_quad = t1.elapsed().as_secs_f64() - t_index;
    mesh.quality = Some(measure(&mesh, surface, &index));
    if std::env::var_os("ROLIDIUM_FEA_DEBUG").is_some() {
        eprintln!(
            "mesh: netgen {t_netgen:.2} s, index {t_index:.2} s, quadratic {t_quad:.2} s, quality {:.2} s",
            t1.elapsed().as_secs_f64() - t_index - t_quad
        );
    }
    Ok(mesh)
}

/// The surface that goes to the mesher, as a text file (a line per triangle: the face of the body and the nine coordinates), for the search of a body that the mesher does not take (`ROLIDIUM_FEA_DUMP=file`).
fn dump_surface(surface: &SurfaceMesh, file: &std::path::Path) {
    let mut text = String::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        text.push_str(&format!(
            "{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}\n",
            surface.face_of_tri[t],
            p[0][0],
            p[0][1],
            p[0][2],
            p[1][0],
            p[1][1],
            p[1][2],
            p[2][0],
            p[2][1],
            p[2][2]
        ));
    }
    let _ = std::fs::write(file, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen::box_surface;

    #[test]
    fn a_box_is_filled_by_netgen_with_good_elements() {
        let s = box_surface(20.0, 10.0, 10.0);
        let m = mesh_body_netgen(&s, 2.5, &[], &|| false).unwrap();
        let q = m.quality.unwrap();
        assert!((q.volume_ratio - 1.0).abs() < 1e-6, "{q:?}");
        assert!(q.min_dihedral > 10.0, "{q:?}");
        assert!(q.boundary_gap < 1e-6, "{q:?}");
        // every face of the box has triangles on it
        for f in 0..6 {
            assert!(m.boundary.iter().any(|b| b.face == f), "face {f}");
        }
    }
}

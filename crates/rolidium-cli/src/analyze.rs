// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `rolidium analyze`: the strength analysis of a body of a document (D95 to D97), a prototype for the command line. The setup is a small text file:
//!
//! ```text
//! # lines that start with # are notes
//! model plate.rolidium          the document (or give it as the first argument)
//! body 1                        the number of the body (as in describe_model; default 1)
//! material PLA                  a name of the table (see `rolidium analyze --materials`), or: material custom E=3500 nu=0.36 yield=50 density=1.24e-9
//! size 2                        the size of the elements in mm (default: a twentieth of the longest side of the body, at most a third of the thinnest)
//! fix face 5                    a face that is held; `fix face 5 x y` only takes away the movement in x and y (a symmetry plane)
//! force face 3 0 0 -100         newtons, spread over the face; `face near x y z` names the face that is closest to the point
//! force point x y z fx fy fz [width w]            a force at a point of the surface, spread over a width w mm (without it: over the elements next to it, and the place is left out of the stress that is believed)
//! force edge x1 y1 z1 x2 y2 z2 fx fy fz [width w] the same along a straight edge
//! pressure face 7 2.5           megapascals, presses on the face
//! print z 0.5                   the part is printed in layers (the direction of printing x, y, z or three numbers), the strength across the layers as a part of the strength along them
//! image stress.png iso 1280 720 the map of the von Mises stress on the deformed part (the view: iso, front, top, ...)
//! ```
//!
//! The units are millimetres, newtons and megapascals. The result is an estimate for a part of one material with ideal connections: see docs/SIMULATION.md for what it does not know.

use crate::soft::{ColorBar, ColoredMesh, SoftScene};
use crate::Runner;
use glam::Vec3;
use rolidium_fea::material::{by_name, Material};
use rolidium_fea::surface::{SurfaceIndex, SurfaceMesh};
use rolidium_fea::{analyze, Analysis, Load, PrintSetup, Setup, Support};
use rolidium_render::{Camera, StandardView};
use std::path::{Path, PathBuf};

/// What the setup file says.
#[derive(Debug, Clone, Default)]
pub struct SetupFile {
    pub model: Option<String>,
    pub body: usize,
    pub material: Option<Material>,
    pub size: Option<f64>,
    pub supports: Vec<(FaceRef, [bool; 3])>,
    pub loads: Vec<(FaceRef, LoadKind)>,
    pub print: Option<PrintSetup>,
    pub image: Option<(String, String, u32, u32)>,
}

#[derive(Debug, Clone)]
pub enum FaceRef {
    Id(u32),
    Near([f64; 3]),
}

#[derive(Debug, Clone)]
pub enum LoadKind {
    Force([f64; 3]),
    Pressure(f64),
    /// A force on an edge (a polyline) or at a point (one point), spread over a width (mm; 0: over the elements next to it, and the place is not believed).
    Near {
        curve: Vec<[f64; 3]>,
        force: [f64; 3],
        width: f64,
    },
}

fn num(w: &[&str], i: usize, line: usize) -> Result<f64, String> {
    w.get(i)
        .ok_or_else(|| format!("line {line}: a number is missing"))?
        .parse::<f64>()
        .map_err(|_| format!("line {line}: '{}' is not a number", w[i]))
}

fn face_ref(w: &[&str], i: usize, line: usize) -> Result<(FaceRef, usize), String> {
    if w.get(i) != Some(&"face") {
        return Err(format!(
            "line {line}: 'face <number>' or 'face near <x> <y> <z>' is expected"
        ));
    }
    if w.get(i + 1) == Some(&"near") {
        Ok((
            FaceRef::Near([num(w, i + 2, line)?, num(w, i + 3, line)?, num(w, i + 4, line)?]),
            i + 5,
        ))
    } else {
        let id = w
            .get(i + 1)
            .ok_or_else(|| format!("line {line}: the number of the face is missing"))?
            .parse::<u32>()
            .map_err(|_| format!("line {line}: '{}' is not the number of a face", w[i + 1]))?;
        Ok((FaceRef::Id(id), i + 2))
    }
}

pub fn parse_setup(text: &str) -> Result<SetupFile, String> {
    let mut s = SetupFile {
        body: 1,
        ..Default::default()
    };
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        let t = raw.split('#').next().unwrap_or("").trim();
        if t.is_empty() {
            continue;
        }
        let w: Vec<&str> = t.split_whitespace().collect();
        match w[0] {
            "model" => s.model = Some(t["model".len()..].trim().to_string()),
            "body" => s.body = num(&w, 1, line)? as usize,
            "size" => s.size = Some(num(&w, 1, line)?),
            "material" => {
                if w.get(1) == Some(&"custom") {
                    let mut m = Material::custom(210_000.0, 0.3, 235.0, 7.85e-9);
                    for kv in &w[2..] {
                        let (k, v) = kv.split_once('=').ok_or_else(|| format!("line {line}: '{kv}' should be name=value"))?;
                        let v: f64 = v.parse().map_err(|_| format!("line {line}: '{v}' is not a number"))?;
                        match k.to_lowercase().as_str() {
                            "e" => m.e = v,
                            "nu" => m.nu = v,
                            "yield" => m.yield_strength = v,
                            "density" => m.density = v,
                            "printed" => m.printed = v != 0.0,
                            _ => return Err(format!("line {line}: '{k}' is not E, nu, yield, density or printed")),
                        }
                    }
                    if !(m.e > 0.0 && m.nu > 0.0 && m.nu < 0.5 && m.yield_strength > 0.0) {
                        return Err(format!("line {line}: E and yield must be positive and nu between 0 and 0.5"));
                    }
                    s.material = Some(m);
                } else {
                    let name = t["material".len()..].trim();
                    s.material = Some(by_name(name).ok_or_else(|| {
                        format!(
                            "line {line}: no material '{name}'; the materials are: {}",
                            rolidium_fea::material::all().iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(", ")
                        )
                    })?);
                }
            }
            "fix" => {
                let (f, i) = face_ref(&w, 1, line)?;
                let mut dofs = [false; 3];
                if w.len() == i {
                    dofs = [true; 3];
                }
                for a in &w[i..] {
                    match *a {
                        "x" => dofs[0] = true,
                        "y" => dofs[1] = true,
                        "z" => dofs[2] = true,
                        _ => return Err(format!("line {line}: '{a}' is not x, y or z")),
                    }
                }
                s.supports.push((f, dofs));
            }
            "force" if matches!(w.get(1), Some(&"point") | Some(&"edge")) => {
                let n = if w[1] == "point" { 3 } else { 6 };
                let coords: Vec<f64> = (0..n).map(|k| num(&w, 2 + k, line)).collect::<Result<_, _>>()?;
                let curve: Vec<[f64; 3]> = coords.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
                let force = [num(&w, 2 + n, line)?, num(&w, 3 + n, line)?, num(&w, 4 + n, line)?];
                let width = if w.get(5 + n) == Some(&"width") { num(&w, 6 + n, line)? } else { 0.0 };
                if width < 0.0 {
                    return Err(format!("line {line}: the width of a force cannot be negative"));
                }
                s.loads.push((FaceRef::Id(0), LoadKind::Near { curve, force, width }));
            }
            "force" => {
                let (f, i) = face_ref(&w, 1, line)?;
                s.loads.push((f, LoadKind::Force([num(&w, i, line)?, num(&w, i + 1, line)?, num(&w, i + 2, line)?])));
            }
            "pressure" => {
                let (f, i) = face_ref(&w, 1, line)?;
                s.loads.push((f, LoadKind::Pressure(num(&w, i, line)?)));
            }
            "print" => {
                let axis = match w.get(1).copied() {
                    Some("x") => [1.0, 0.0, 0.0],
                    Some("y") => [0.0, 1.0, 0.0],
                    Some("z") => [0.0, 0.0, 1.0],
                    Some(_) => [num(&w, 1, line)?, num(&w, 2, line)?, num(&w, 3, line)?],
                    None => return Err(format!("line {line}: the direction of printing is missing (x, y, z or three numbers)")),
                };
                let factor = num(&w, if w.len() >= 5 { 4 } else { 2 }, line)?;
                if !(factor > 0.0 && factor <= 1.0) {
                    return Err(format!("line {line}: the strength across the layers is a part of the strength along them: a number above 0 and up to 1"));
                }
                s.print = Some(PrintSetup { axis, factor });
            }
            "image" => {
                s.image = Some((
                    w.get(1).ok_or_else(|| format!("line {line}: the name of the picture is missing"))?.to_string(),
                    w.get(2).unwrap_or(&"iso").to_string(),
                    w.get(3).map_or(Ok(1280.0), |_| num(&w, 3, line))? as u32,
                    w.get(4).map_or(Ok(720.0), |_| num(&w, 4, line))? as u32,
                ));
            }
            other => return Err(format!("line {line}: '{other}' is not a line of the setup (model, body, material, size, fix, force, pressure, print, image)")),
        }
    }
    Ok(s)
}

/// The surface of a solid for the mesher, made for elements of `size` mm.
pub fn surface_of(solid: &rolidium_kernel::Solid, size: f64) -> Result<SurfaceMesh, String> {
    let m = solid
        .mesh_private((size * 0.01).max(0.002), 0.05)
        .map_err(|e| e.to_string())?;
    Ok(SurfaceMesh {
        positions: m
            .positions
            .iter()
            .map(|p| [f64::from(p.x), f64::from(p.y), f64::from(p.z)])
            .collect(),
        triangles: m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [t[0], t[1], t[2]])
            .collect(),
        face_of_tri: m.tri_face.clone(),
    })
}

fn resolve_face(surface: &SurfaceMesh, index: &SurfaceIndex, f: &FaceRef) -> u32 {
    match f {
        FaceRef::Id(i) => *i,
        FaceRef::Near(p) => surface.face_of_tri[index.closest(*p).1 as usize],
    }
}

/// The colour of a value from 0 (blue) to 1 (red) through cyan, green and yellow.
pub fn colormap(t: f64) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) as f32;
    let stops: [[f32; 3]; 5] = [
        [0.10, 0.20, 0.85],
        [0.05, 0.75, 0.90],
        [0.15, 0.80, 0.25],
        [0.95, 0.90, 0.10],
        [0.90, 0.10, 0.08],
    ];
    let x = t * 4.0;
    let i = (x.floor() as usize).min(3);
    let f = x - i as f32;
    [
        stops[i][0] + (stops[i + 1][0] - stops[i][0]) * f,
        stops[i][1] + (stops[i + 1][1] - stops[i][1]) * f,
        stops[i][2] + (stops[i + 1][2] - stops[i][2]) * f,
    ]
}

fn view_of(name: &str) -> StandardView {
    match name {
        "top" => StandardView::Top,
        "bottom" => StandardView::Bottom,
        "front" => StandardView::Front,
        "back" => StandardView::Back,
        "left" => StandardView::Left,
        "right" => StandardView::Right,
        _ => StandardView::Isometric,
    }
}

/// The picture of the von Mises stress on the surface of the deformed part.
pub fn stress_image(a: &Analysis, view: &str, w: u32, h: u32) -> Vec<u8> {
    stress_image_with(a, view, w, h, 1.0)
}

/// The same with the deformation drawn `exaggeration` times the size that is chosen so that it is seen (0: the part as it was). The colours go up to the stress that can be believed: a peak at the end of a
/// support is shown in the colour of the top.
pub fn stress_image_with(a: &Analysis, view: &str, w: u32, h: u32, exaggeration: f64) -> Vec<u8> {
    // the deformation is shown larger than it is, so that it is seen: the largest movement is a twentieth of the size of the part
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in &a.mesh.nodes {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    let scale = if a.max_displacement > 0.0 {
        (0.05 * diag / a.max_displacement).min(1000.0) * exaggeration
    } else {
        1.0
    };
    let max = believed(a).max(1e-12);
    let mut remap = std::collections::HashMap::new();
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut triangles = Vec::new();
    for b in &a.mesh.boundary {
        let mut tri = [0u32; 3];
        for (s, &n) in b.nodes[..3].iter().enumerate() {
            tri[s] = *remap.entry(n).or_insert_with(|| {
                let p = a.mesh.nodes[n as usize];
                let u = &a.displacement[3 * n as usize..3 * n as usize + 3];
                positions.push(Vec3::new(
                    (p[0] + u[0] * scale) as f32,
                    (p[1] + u[1] * scale) as f32,
                    (p[2] + u[2] * scale) as f32,
                ));
                colors.push(colormap((a.von_mises[n as usize] / max).min(1.0)));
                (positions.len() - 1) as u32
            });
        }
        triangles.push(tri);
    }
    let mut vlo = Vec3::splat(f32::MAX);
    let mut vhi = Vec3::splat(f32::MIN);
    for p in &positions {
        vlo = vlo.min(*p);
        vhi = vhi.max(*p);
    }
    let mut camera = Camera::default();
    camera.set_view(view_of(view));
    camera.fit(vlo, vhi);
    let scene = SoftScene {
        colored: vec![ColoredMesh {
            positions,
            triangles,
            colors,
        }],
        colorbar: Some(ColorBar {
            colors: (0..64).map(|i| colormap(i as f64 / 63.0)).collect(),
            low: "0".into(),
            high: if a.peak_is_singular {
                format!("{max:.1} MPa+")
            } else {
                format!("{max:.1} MPa")
            },
        }),
        ..Default::default()
    };
    crate::soft::render(&scene, &camera, w as usize, h as usize)
}

/// The surface of a result for the window: the boundary of the mesh drawn as triangles (every triangle of six nodes as four, so that a round surface is round), the colour of every vertex from its von Mises
/// stress on the scale 0 to the stress that can be believed, the movement of every vertex (the surface is drawn at `place + movement * scale`), and the normals (smooth inside a face of the body, sharp
/// where two faces meet).
pub struct ResultSurface {
    pub draw: rolidium_render::ResultDraw,
    /// The von Mises stress at every vertex of `draw`.
    pub values: Vec<f32>,
    /// The top of the scale (MPa).
    pub top: f64,
    /// The scale of the movement that makes the largest one a twentieth of the size of the part, so that it is seen (the movements of a stiff part are a hundredth of a millimetre).
    pub natural_scale: f32,
}

/// The scale of the movement that makes the largest movement a twentieth of the size of the part (at most 1000 times).
pub fn natural_scale(a: &Analysis) -> f32 {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in &a.mesh.nodes {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    if a.max_displacement > 0.0 {
        (0.05 * diag / a.max_displacement).min(1000.0) as f32
    } else {
        1.0
    }
}

pub fn result_surface(a: &Analysis) -> ResultSurface {
    let top = believed(a).max(1e-12);
    let mut key: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
    let mut d = rolidium_render::ResultDraw::default();
    let mut values: Vec<f32> = Vec::new();
    let mut vertex = |d: &mut rolidium_render::ResultDraw, n: u32, face: u32| -> u32 {
        *key.entry((n, face)).or_insert_with(|| {
            let p = a.mesh.nodes[n as usize];
            let u = &a.displacement[3 * n as usize..3 * n as usize + 3];
            d.positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            d.movements.push([u[0] as f32, u[1] as f32, u[2] as f32]);
            d.normals.push([0.0; 3]);
            let v = a.von_mises[n as usize];
            d.colors.push(colormap((v / top).min(1.0)));
            values.push(v as f32);
            (d.positions.len() - 1) as u32
        })
    };
    for b in &a.mesh.boundary {
        let [c0, c1, c2, m01, m12, m20] = b.nodes;
        for t in [[c0, m01, m20], [m01, c1, m12], [m20, m12, c2], [m01, m12, m20]] {
            let idx = [
                vertex(&mut d, t[0], b.face),
                vertex(&mut d, t[1], b.face),
                vertex(&mut d, t[2], b.face),
            ];
            let p = |i: u32| d.positions[i as usize];
            let (e1, e2) = (
                [
                    p(idx[1])[0] - p(idx[0])[0],
                    p(idx[1])[1] - p(idx[0])[1],
                    p(idx[1])[2] - p(idx[0])[2],
                ],
                [
                    p(idx[2])[0] - p(idx[0])[0],
                    p(idx[2])[1] - p(idx[0])[1],
                    p(idx[2])[2] - p(idx[0])[2],
                ],
            );
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            for i in idx {
                for (acc, add) in d.normals[i as usize].iter_mut().zip(n) {
                    *acc += add;
                }
            }
            d.indices.extend_from_slice(&idx);
        }
    }
    for n in &mut d.normals {
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l > 0.0 {
            for c in n.iter_mut() {
                *c /= l;
            }
        }
    }
    ResultSurface {
        draw: d,
        values,
        top,
        natural_scale: natural_scale(a),
    }
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) -> Result<(), String> {
    let img = rolidium_render::encode_png(rgba, w, h).map_err(|e| e.to_string())?;
    std::fs::write(path, img).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The text of the result.
/// The stress that settling follows: the largest one, or when that is at a singularity the largest one away from it.
fn believed(a: &Analysis) -> f64 {
    if a.peak_is_singular {
        a.max_von_mises_away
    } else {
        a.max_von_mises
    }
}

fn believed_at(a: &Analysis) -> [f64; 3] {
    if a.peak_is_singular {
        a.max_von_mises_away_at
    } else {
        a.max_von_mises_at
    }
}

pub fn report(a: &Analysis, setup: &Setup, body_name: &str, size: f64) -> String {
    use std::fmt::Write;
    let m = &setup.material;
    let mut t = String::new();
    let _ = writeln!(t, "Strength analysis (a prototype, linear, one material, ideal connections: an estimate, see docs/SIMULATION.md)");
    let _ = writeln!(
        t,
        "Body: {body_name}. Material: {} (E {} MPa, nu {}, yield {} MPa; {})",
        m.name, m.e, m.nu, m.yield_strength, m.source
    );
    let s = &a.stats;
    let _ = writeln!(
        t,
        "Mesh: {} nodes, {} elements (tetrahedra with 10 nodes) of about {size} mm, {} unknowns; time {:.2} s (mesh {:.2}, matrix {:.2}, solution {:.2}, stress {:.2})",
        s.nodes,
        s.elements,
        s.dofs,
        s.mesh_s + s.assemble_s + s.solve_s + s.recover_s,
        s.mesh_s,
        s.assemble_s,
        s.solve_s,
        s.recover_s
    );
    let p = a.max_displacement_at;
    let _ = writeln!(
        t,
        "Largest movement: {:.4} mm at ({:.1}, {:.1}, {:.1})",
        a.max_displacement, p[0], p[1], p[2]
    );
    let p = a.max_von_mises_at;
    let _ = writeln!(
        t,
        "Largest von Mises stress: {:.2} MPa at ({:.1}, {:.1}, {:.1})",
        a.max_von_mises, p[0], p[1], p[2]
    );
    if a.peak_is_singular {
        let p = a.max_von_mises_away_at;
        let _ = writeln!(
            t,
            "Largest von Mises stress away from the ends of the supports and loads and from sharp inner edges: {:.2} MPa at ({:.1}, {:.1}, {:.1}) (the number the safety is worked out on)",
            a.max_von_mises_away, p[0], p[1], p[2]
        );
    }
    let q = if a.peak_is_singular {
        a.max_von_mises_away_at
    } else {
        a.max_von_mises_at
    };
    let _ = writeln!(
        t,
        "Smallest safety factor (yield / largest stress that can be believed): {:.2} at ({:.1}, {:.1}, {:.1})",
        a.safety, q[0], q[1], q[2]
    );
    if let Some(q) = &a.mesh.quality {
        let _ = writeln!(
            t,
            "Quality of the mesh: the angles between the faces of the elements are {:.1} to {:.1} degrees, the worst shape is {:.1} times that of the regular tetrahedron, the elements fill {:.2} % of the volume of the surface",
            q.min_dihedral,
            q.max_dihedral,
            q.worst_aspect,
            q.volume_ratio * 100.0
        );
    }
    if let Some(sz) = a.safety_across_layers {
        let q = a.safety_across_at;
        let _ = writeln!(
            t,
            "Across the layers of printing (the joints between the layers have {}% of the strength of the material; tension across them and shear along them together): safety factor {:.2} at ({:.1}, {:.1}, {:.1}). Along the layers: {:.2}. {} decides.",
            (setup.print.as_ref().unwrap().factor * 100.0).round(),
            sz,
            q[0], q[1], q[2],
            a.safety,
            if sz < a.safety { "The strength across the layers" } else { "The strength along the layers" }
        );
    } else if setup.print.is_some() {
        let _ = writeln!(
            t,
            "Across the layers of printing: nothing pulls across the layers"
        );
    }
    let _ = writeln!(
        t,
        "Check: the forces that act ({:.3}, {:.3}, {:.3}) N and the reactions of the supports ({:.3}, {:.3}, {:.3}) N",
        a.applied[0], a.applied[1], a.applied[2], a.reaction[0], a.reaction[1], a.reaction[2]
    );
    if m.printed {
        let _ = writeln!(
            t,
            "Note: a printed part with layers and a filling is not a solid piece of the material: it is weaker across the layers and with a thin filling, and the numbers above are an estimate that the real part may not reach. Test a print."
        );
    }
    if !a.singular.is_empty() {
        let _ = writeln!(t, "Singular places (the stress of the calculation there depends on the size of the elements and the rounding of the real part, it is not counted in the safety):");
        for p in &a.singular {
            let _ = writeln!(
                t,
                "  - {} at ({:.1}, {:.1}, {:.1}): the calculation gives {:.1} MPa there; {}",
                p.kind.name(),
                p.at[0],
                p.at[1],
                p.at[2],
                p.stress,
                p.kind.advice()
            );
        }
    }
    let _ = writeln!(t, "Note: near a support and at a sharp inner corner the stress of the calculation is larger than the real one (it grows without limit where the corner is sharp); look at a few elements away.");
    for w in &a.warnings {
        let _ = writeln!(t, "Warning: {w}");
    }
    t
}

/// Solves the setup of `sf` (the material, the supports, the loads, the printing) on `solid` with elements of `size` mm.
fn solve_at(
    sf: &SetupFile,
    solid: &rolidium_kernel::Solid,
    size: f64,
    refine: &[[f64; 4]],
    stop: &dyn Fn() -> bool,
) -> Result<(Analysis, Setup), String> {
    let surface = surface_of(solid, size)?;
    let index = SurfaceIndex::new(&surface, size);
    let material = sf
        .material
        .clone()
        .ok_or("The setup names no material (material steel S235, PLA, ...)")?;
    let setup = Setup {
        material,
        size,
        supports: sf
            .supports
            .iter()
            .map(|(f, d)| Support {
                face: resolve_face(&surface, &index, f),
                x: d[0],
                y: d[1],
                z: d[2],
            })
            .collect(),
        loads: sf
            .loads
            .iter()
            .map(|(f, k)| {
                if let LoadKind::Near { curve, force, width } = k {
                    return Load::ForceNear {
                        curve: curve.clone(),
                        force: *force,
                        width: *width,
                    };
                }
                let face = resolve_face(&surface, &index, f);
                match k {
                    LoadKind::Force(v) => Load::Force { face, force: *v },
                    LoadKind::Pressure(p) => Load::Pressure { face, pressure: *p },
                    LoadKind::Near { .. } => unreachable!(),
                }
            })
            .collect(),
        print: sf.print.clone(),
        refine: refine.to_vec(),
    };
    let a = analyze(&surface, &setup, stop).map_err(|e| e.to_string())?;
    Ok((a, setup))
}

/// The default size of the elements for a body: a twentieth of its longest side, at most a third of its thinnest, at least a sixtieth of the longest.
fn default_size(solid: &rolidium_kernel::Solid) -> Result<f64, String> {
    let p = solid.props().map_err(|e| e.to_string())?;
    let ext = p.max - p.min;
    Ok((ext.max_element() / 20.0)
        .min(ext.min_element() / 3.0)
        .max(ext.max_element() / 60.0))
}

/// How much two results may differ for the result to count as settled (the largest stress, 5 %; the largest movement, 3 %).
pub const SETTLED_STRESS: f64 = 0.05;
pub const SETTLED_MOVEMENT: f64 = 0.03;

/// The setup that the window saved in the document (`analysis` in `manifest.json`, docs/FILE-FORMAT.md) as the analysis wants it: the faces are found again by a point on them. The window and the tool
/// `analyze` of the MCP use the same setup, so what is set in one is calculated by the other.
pub fn setup_from_saved(v: &serde_json::Value) -> Result<SetupFile, String> {
    let point = |f: &serde_json::Value| -> Option<(usize, [f64; 3])> {
        let p = f.get("point")?.as_array()?;
        Some((
            f.get("body")?.as_u64()? as usize,
            [p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?],
        ))
    };
    let material = v
        .get("material")
        .and_then(|m| m.as_str())
        .and_then(rolidium_fea::material::by_any_name)
        .ok_or("The material is not in the list")?;
    // a held face: the body, a point on it and the directions that are held (all three when the entry does not say)
    let fixed: Vec<(usize, [f64; 3], [bool; 3])> = v
        .get("fixed")
        .and_then(|f| f.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let (b, p) = point(f)?;
                    let d = f.get("dofs").and_then(|d| d.as_array());
                    let on = |i: usize| d.and_then(|d| d.get(i)).and_then(|x| x.as_bool()).unwrap_or(true);
                    Some((b, p, [on(0), on(1), on(2)]))
                })
                .collect()
        })
        .unwrap_or_default();
    let loads = v
        .get("loads")
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default();
    if fixed.is_empty() {
        return Err("Mark the faces that are held".into());
    }
    if loads.is_empty() {
        return Err("Mark the faces that are loaded".into());
    }
    let body = fixed[0].0;
    let mut sf = SetupFile {
        body,
        material: Some(material.clone()),
        size: v
            .get("size")
            .and_then(|s| s.as_str())
            .and_then(|s| s.replace(',', ".").trim().parse::<f64>().ok())
            .filter(|s| *s > 0.0),
        ..Default::default()
    };
    for (b, p, dofs) in &fixed {
        if *b != body {
            return Err("The faces of the analysis must all belong to one body".into());
        }
        sf.supports.push((FaceRef::Near(*p), *dofs));
    }
    for l in &loads {
        let n = l.get("newtons").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let force_vector = || -> Result<[f64; 3], String> {
            let d = l
                .get("dir")
                .and_then(|x| x.as_array())
                .ok_or("A force has no direction")?;
            let c = |i: usize| d.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) * n;
            Ok([c(0), c(1), c(2)])
        };
        if l.get("kind").and_then(|k| k.as_str()) == Some("force_near") {
            // a force on an edge or at a point: the curve itself (one point for a vertex)
            if l.get("body").and_then(|b| b.as_u64()).unwrap_or(body as u64) as usize != body {
                return Err("The faces of the analysis must all belong to one body".into());
            }
            let curve: Vec<[f64; 3]> = l
                .get("curve")
                .and_then(|c| c.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            let p = p.as_array()?;
                            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?])
                        })
                        .collect()
                })
                .unwrap_or_default();
            if curve.is_empty() {
                return Err("A force on an edge or at a point has no place".into());
            }
            sf.loads.push((
                FaceRef::Id(0),
                LoadKind::Near {
                    curve,
                    force: force_vector()?,
                    width: l.get("width").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0),
                },
            ));
            continue;
        }
        let (b, p) = l.get("face").and_then(point).ok_or("A load has no face")?;
        if b != body {
            return Err("The faces of the analysis must all belong to one body".into());
        }
        match l.get("kind").and_then(|k| k.as_str()) {
            Some("force") => {
                sf.loads
                    .push((FaceRef::Near(p), LoadKind::Force(force_vector()?)));
            }
            Some("pressure") => sf.loads.push((
                FaceRef::Near(p),
                LoadKind::Pressure(l.get("mpa").and_then(|x| x.as_f64()).unwrap_or(0.0)),
            )),
            _ => return Err("A load is neither a force nor a pressure".into()),
        }
    }
    if material.printed {
        let mut axis = [0.0; 3];
        axis[v.get("print_axis").and_then(|x| x.as_u64()).unwrap_or(2).min(2) as usize] = 1.0;
        let percent = v.get("print_percent").and_then(|x| x.as_f64()).unwrap_or(50.0);
        sf.print = Some(PrintSetup {
            axis,
            factor: (percent / 100.0).clamp(0.05, 1.0),
        });
    }
    Ok(sf)
}

/// The result of a solution on one or more meshes.
pub struct Settled {
    /// The size, the analysis and the setup of every mesh, the coarsest first.
    pub levels: Vec<(f64, Analysis, Setup)>,
    /// What the meshes gave and whether the result is settled (empty in the quick mode).
    pub text: String,
    /// `Some(true)`: settled, `Some(false)`: not settled, `None`: not checked (the quick mode).
    pub settled: Option<bool>,
}

/// Solves the setup of `sf` (the material, the supports, the loads, the printing) on `solid` with elements of `size` mm and (unless `quick`) on up to three finer meshes until the stress that can be believed
/// changes by less than 5 % and the movement by less than 3 % (D123). The finer meshes are not the same mesh with smaller elements everywhere (four times as many elements for each step) but the mesh that
/// is made finer where the error of the stress was largest (`Analysis::refine_hint`, the estimate of Zienkiewicz and Zhu, away from the singular places where more elements do not help). `progress` is told
/// what is being done.
pub fn solve_settled(
    sf: &SetupFile,
    solid: &rolidium_kernel::Solid,
    size: f64,
    quick: bool,
    progress: &dyn Fn(&str),
    stop: &dyn Fn() -> bool,
) -> Result<Settled, String> {
    let started = std::time::Instant::now();
    progress(&format!("mesh of {size:.2} mm"));
    let first = solve_at(sf, solid, size, &[], stop)?;
    let mut levels: Vec<(f64, Analysis, Setup)> = vec![(size, first.0, first.1)];
    let mut text = String::new();
    let mut settled_flag = None;
    if !quick {
        let mut verdict: Option<String> = None;
        // the places that are finer, from every round (a place that was finer stays so)
        let mut refine: Vec<[f64; 4]> = Vec::new();
        for round in 1..=4 {
            let last = &levels.last().unwrap().1;
            if last.refine_hint.is_empty() {
                verdict = Some(format!(
                    "The check was not made further: the error of the stress is small everywhere away from the singular places (round {round}). The result is SETTLED."
                ));
                settled_flag = Some(true);
                break;
            }
            refine.extend_from_slice(&last.refine_hint);
            // a hint is a place where the elements are to be 0.6 of what they are; a place that is hinted again is smaller still
            let expected = last.stats.elements as f64
                * (1.0 + 0.8 * (last.refine_hint.len() as f64 / last.stats.elements.max(1) as f64) * 3.6);
            if expected > 150_000.0 {
                verdict = Some(format!(
                    "The check with a finer mesh was not made: it would be more than 150 000 elements, which is too slow. The result with {} elements is NOT SETTLED (not checked); give `size` a bigger value to be checked, or look at the result as an estimate.",
                    last.stats.elements
                ));
                settled_flag = Some(false);
                break;
            }
            if started.elapsed().as_secs_f64() > 90.0 {
                verdict = Some(format!(
                    "The check with a finer mesh was not made: the first ones took {:.0} s. NOT SETTLED (not checked).",
                    started.elapsed().as_secs_f64()
                ));
                settled_flag = Some(false);
                break;
            }
            progress(&format!("finer mesh, round {round} ({} places)", refine.len()));
            match solve_at(sf, solid, size, &refine, stop) {
                Ok((a2, s2)) => levels.push((size, a2, s2)),
                Err(e) if e.contains("Cancelled") => return Err(e),
                Err(e) => {
                    verdict = Some(format!("The check with a finer mesh could not be made ({e}); the result is NOT SETTLED (not checked). Try another `size`."));
                    settled_flag = Some(false);
                    break;
                }
            }
            // the comparison is with the last mesh that has at least a third fewer elements: two meshes that are nearly the same say nothing
            let n = levels.len();
            let cur_elements = levels[n - 1].1.stats.elements as f64;
            let Some(base) = (0..n - 1)
                .rev()
                .find(|i| levels[*i].1.stats.elements as f64 * 1.3 <= cur_elements)
            else {
                settled_flag = Some(false);
                verdict = Some(format!(
                    "The finer mesh has only {:.0} % more elements than the one before: not enough to say anything. NOT SETTLED (not checked)",
                    (cur_elements / levels[n - 2].1.stats.elements as f64 - 1.0) * 100.0
                ));
                continue;
            };
            let (p1, p2) = (believed(&levels[base].1), believed(&levels[n - 1].1));
            let (m1, m2) = (levels[base].1.max_displacement, levels[n - 1].1.max_displacement);
            let ds = (p2 - p1).abs() / p2.max(1e-12);
            let dm = (m2 - m1).abs() / m2.max(1e-12);
            if ds <= SETTLED_STRESS && dm <= SETTLED_MOVEMENT {
                settled_flag = Some(true);
                verdict = Some(format!(
                    "The result is SETTLED: the mesh with {} elements and the one with {} differ by {:.1} % in the stress that can be believed and by {:.1} % in the largest movement (limits 5 % and 3 %).",
                    levels[base].1.stats.elements,
                    levels[n - 1].1.stats.elements,
                    ds * 100.0,
                    dm * 100.0
                ));
                break;
            }
            settled_flag = Some(false);
            verdict = Some(format!(
                "The result is NOT SETTLED: the mesh with {} elements and the one with {} differ by {:.1} % in the stress that can be believed and by {:.1} % in the largest movement (limits 5 % and 3 %). The stress at a sharp corner, a hole or a support changes with the size of the elements. Give `size` a smaller value, round the corner, or read the safety as an estimate.",
                levels[base].1.stats.elements,
                levels[n - 1].1.stats.elements,
                ds * 100.0,
                dm * 100.0
            ));
        }
        for (i, (sz, a, s)) in levels.iter().enumerate() {
            let st = &a.stats;
            text.push_str(&format!(
                "MESH {sz:.3} mm{}: {} elements, stress {:.2} MPa at ({:.1}, {:.1}, {:.1}){}, largest movement {:.4} mm, {:.1} s\n",
                if s.refine.is_empty() {
                    String::new()
                } else {
                    format!(" finer at {} places (round {i})", s.refine.len())
                },
                st.elements,
                believed(a),
                believed_at(a)[0],
                believed_at(a)[1],
                believed_at(a)[2],
                if a.peak_is_singular {
                    " (away from the singular places)"
                } else {
                    ""
                },
                a.max_displacement,
                st.mesh_s + st.assemble_s + st.solve_s + st.recover_s
            ));
        }
        text.push_str(&format!("SETTLING: {}\n", verdict.unwrap_or_default()));
    }
    Ok(Settled {
        levels,
        text,
        settled: settled_flag,
    })
}

/// The result of the last `analyze` of the MCP, for the window: the live window takes it (`take_last_result`) after the call and shows the map of the stress on the body in the view, so that the person
/// sees what the agent calculated (D123). The body is its number (1-based).
pub struct LastResult {
    pub body: usize,
    pub settled: Settled,
    pub seconds: f64,
}

static LAST_RESULT: std::sync::Mutex<Option<LastResult>> = std::sync::Mutex::new(None);

pub fn take_last_result() -> Option<LastResult> {
    LAST_RESULT.lock().ok().and_then(|mut g| g.take())
}

/// The part of `mcp_analyze` after the setup is known: the meshes, the settling, the text and the picture.
fn analyze_tail(
    sf: &SetupFile,
    solid: &rolidium_kernel::Solid,
    body_number: usize,
    body_name: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<(String, Option<Vec<u8>>), String> {
    let size = sf.size.map_or_else(|| default_size(solid), Ok)?;
    let quick = args.get("quick").and_then(|v| v.as_bool()).unwrap_or(false);
    let started = std::time::Instant::now();
    let settled = solve_settled(
        sf,
        solid,
        size,
        quick,
        &|_| {},
        &rolidium_kernel::cancel_requested,
    )?;
    let mut text = settled.text.clone();
    if let Ok(mut g) = LAST_RESULT.lock() {
        *g = Some(LastResult {
            body: body_number,
            settled: Settled {
                levels: settled.levels.clone(),
                text: settled.text.clone(),
                settled: settled.settled,
            },
            seconds: started.elapsed().as_secs_f64(),
        });
    }
    let (size_best, best, setup_best) = settled.levels.into_iter().last().unwrap();
    text.push_str(&report(&best, &setup_best, body_name, size_best));
    let image = if args.get("image").and_then(|v| v.as_bool()).unwrap_or(true) {
        Some(stress_image(&best, "iso", 960, 540))
    } else {
        None
    };
    let png = match image {
        Some(rgba) => Some(rolidium_render::encode_png(&rgba, 960, 540).map_err(|e| e.to_string())?),
        None => None,
    };
    Ok((text, png))
}

/// The tool `analyze` of the MCP: the setup is given as a few arguments, the body is analysed at the element size asked for and (unless `quick`) once more with elements 1.5 times
/// smaller, and the answer says whether the largest stress and the largest movement changed by less than the limits ("settled") or not. Returns the text and the picture of the stress map
/// (of the finer run). `selectors` of faces are the ones of `start_sketch` (`#N`, `+z@0`, `-x/largest`).
pub fn mcp_analyze(
    runner: &Runner,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<(String, Option<Vec<u8>>), String> {
    let text_arg = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|t| !t.is_empty())
    };
    // no material, no faces: the setup that the window saved in the document (the panel Analysis), the same that the window calculates
    if ["material", "fix", "force", "pressure"]
        .iter()
        .all(|k| text_arg(k).is_none())
    {
        let Some(saved) = runner.doc.extras.manifest.get("analysis") else {
            return Err("analyze needs `material`, `fix` and `force` (or `pressure`), or a setup saved in the document by the panel Analysis of the window".into());
        };
        let mut sf = setup_from_saved(saved)?;
        if let Some(sz) = args.get("size").and_then(|v| v.as_f64()) {
            sf.size = Some(sz);
        }
        let body = runner
            .doc
            .bodies()
            .get(sf.body.saturating_sub(1))
            .ok_or("The body of the saved setup is not in the document")?;
        return analyze_tail(&sf, &body.solid, sf.body, &body.name, args);
    }
    let body_n = args.get("body").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let id = runner.body_by_number(body_n)?;
    let body = runner.doc.body(id).ok_or("the body is gone")?;
    let solid = &body.solid;
    let material = text_arg("material").ok_or("analyze needs `material` (a name of the table: `rolidium analyze --materials`, for example \"steel S235\" or PLA)")?;
    let mut lines: Vec<String> = vec![format!("material {material}")];
    if let Some(sz) = args.get("size").and_then(|v| v.as_f64()) {
        lines.push(format!("size {sz}"));
    }
    let face_of = |sel: &str| -> Result<u32, String> { crate::select_face(solid, sel.trim()).map(|f| f.0) };
    let items = |k: &str| -> Vec<String> {
        text_arg(k)
            .map(|t| {
                t.split(';')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    for it in items("fix") {
        // `<selector> [x] [y] [z]`: the directions that are held (all when none is named)
        let mut w = it.split_whitespace();
        let sel = w.next().ok_or("an item of `fix` is empty")?;
        let dofs: Vec<&str> = w.collect();
        lines.push(format!(
            "fix face {}{}",
            face_of(sel)?,
            if dofs.is_empty() {
                String::new()
            } else {
                format!(" {}", dofs.join(" "))
            }
        ));
    }
    for it in items("force") {
        let mut w = it.split_whitespace();
        let sel = w.next().ok_or("an item of `force` is empty")?;
        if sel == "point" || sel == "edge" {
            // `point x y z fx fy fz [width w]`, `edge x1 y1 z1 x2 y2 z2 fx fy fz [width w]`: a force on a point or a straight edge
            lines.push(format!("force {it}"));
            continue;
        }
        let v: Vec<&str> = w.collect();
        if v.len() != 3 {
            return Err(format!(
                "`force` items are `<face> fx fy fz` in newtons (not '{it}')"
            ));
        }
        lines.push(format!("force face {} {} {} {}", face_of(sel)?, v[0], v[1], v[2]));
    }
    for it in items("pressure") {
        let mut w = it.split_whitespace();
        let sel = w.next().ok_or("an item of `pressure` is empty")?;
        let p = w
            .next()
            .ok_or_else(|| format!("`pressure` items are `<face> MPa` (not '{it}')"))?;
        lines.push(format!("pressure face {} {p}", face_of(sel)?));
    }
    if let Some(p) = text_arg("print") {
        lines.push(format!("print {p}"));
    }
    let sf = parse_setup(&lines.join("\n"))?;
    if sf.supports.is_empty() {
        return Err("analyze needs `fix`: at least one face that is held (for example \"-z@0\"); without a support the part would fly away".into());
    }
    if sf.loads.is_empty() {
        return Err("analyze needs `force` or `pressure`: something that loads the part".into());
    }
    analyze_tail(&sf, solid, body_n, &body.name, args)
}

/// Runs the analysis of the setup file; `base` is the folder that the paths of the file are counted from. Returns the text of the result and the analysis.
pub fn run_setup(
    setup_text: &str,
    model: Option<&Path>,
    base: &Path,
    runner: &mut Runner,
) -> Result<(String, Analysis), String> {
    let sf = parse_setup(setup_text)?;
    let model_path: PathBuf =
        match (&sf.model, model) {
            (_, Some(m)) => m.to_path_buf(),
            (Some(m), None) => base.join(m),
            (None, None) => return Err(
                "The setup names no document: give it as the first argument or write 'model file.rolidium'"
                    .into(),
            ),
        };
    runner
        .open_file(&model_path)
        .map_err(|e| format!("cannot open {}: {e}", model_path.display()))?;
    let bodies = runner.doc.bodies();
    if sf.body == 0 || sf.body > bodies.len() {
        return Err(format!(
            "The document has {} bodies, there is no body {}",
            bodies.len(),
            sf.body
        ));
    }
    let body = &bodies[sf.body - 1];
    let (lo, hi) = {
        let p = body.solid.props().map_err(|e| e.to_string())?;
        (p.min, p.max)
    };
    let ext = hi - lo;
    let size = sf.size.unwrap_or_else(|| {
        (ext.max_element() / 20.0)
            .min(ext.min_element() / 3.0)
            .max(ext.max_element() / 60.0)
    });
    let (a, setup) = solve_at(&sf, &body.solid, size, &[], &rolidium_kernel::cancel_requested)?;
    let mut text = report(&a, &setup, &body.name, size);
    if let Some((name, view, w, h)) = &sf.image {
        let rgba = stress_image(&a, view, *w, *h);
        let path = base.join(name);
        write_png(&path, &rgba, *w, *h)?;
        text.push_str(&format!("Picture of the von Mises stress on the deformed part (the movement is drawn larger than it is): {}\n", path.display()));
    }
    Ok((text, a))
}

const HELP: &str = "rolidium analyze - strength analysis of a body (a prototype; docs/SIMULATION.md)

USAGE:
    rolidium analyze <setup.txt>               the setup names the document (model file.rolidium)
    rolidium analyze <model.rolidium> <setup.txt>
    rolidium analyze --materials               the table of the materials
    rolidium analyze --example                 a setup file to start from (a beam)

The setup file (lines; # starts a note): model, body, material, size, fix face, force face, pressure face, print, image. Units: mm, N, MPa.";

const EXAMPLE: &str = "# A cantilever beam: a box 100 x 10 x 10 mm (rolidium cli exec \"box 100 10 10\" --file beam.rolidium), held at one end, loaded at the other
model beam.rolidium
material steel S235
size 2.5
fix face near 0 5 5          # the end at x = 0
force face near 100 5 5 0 0 -100   # 100 N down on the end at x = 100
image beam-stress.png iso 1280 720
";

/// `rolidium analyze ...`; returns the exit code.
pub fn entry(args: Vec<String>) -> i32 {
    rolidium_kernel::par::configure(0);
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") | Some("-h") => {
            println!("{HELP}");
            0
        }
        Some("--example") => {
            print!("{EXAMPLE}");
            0
        }
        Some("--materials") => {
            println!(
                "{:<22} {:>9} {:>6} {:>9} {:>11}  source",
                "material", "E (MPa)", "nu", "yield", "density t/mm3"
            );
            for m in rolidium_fea::material::all() {
                println!(
                    "{:<22} {:>9} {:>6} {:>9} {:>11}  {}",
                    m.name, m.e, m.nu, m.yield_strength, m.density, m.source
                );
            }
            0
        }
        Some(first) => {
            let (model, setup_path): (Option<PathBuf>, PathBuf) = if args.len() >= 2 {
                (Some(PathBuf::from(first)), PathBuf::from(&args[1]))
            } else {
                (None, PathBuf::from(first))
            };
            let text = match std::fs::read_to_string(&setup_path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("cannot read {}: {e}", setup_path.display());
                    return 2;
                }
            };
            let base = setup_path
                .parent()
                .map(Path::to_path_buf)
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| PathBuf::from("."));
            let mut runner = Runner::new();
            match run_setup(&text, model.as_deref(), &base, &mut runner) {
                Ok((t, _)) => {
                    print!("{t}");
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
    }
}

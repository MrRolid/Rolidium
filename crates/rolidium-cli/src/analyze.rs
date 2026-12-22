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
//! span faces 3,5 axis y elliptic 0 0 -4000   the TOTAL force of a wing or a beam spread along the span (uniform, linear <tip/root>, elliptic, table <pos:value,...>)
//! gauge 120 15 4 dir 1 0 0      a virtual strain gauge at a point of the part, reading along a direction
//! force faces 3,5,9-12 0 0 -100  ONE force of newtons shared among the faces by their areas (add `each` at the end: the full force on every face); `faces like 3`: the face and the faces of the same kind and lie (the same plane normal, the same axis and radius); also for `fix` and `pressure`
//! force point x y z fx fy fz [width w]            a force at a point of the surface, spread over a width w mm (without it: over the elements next to it, and the place is left out of the stress that is believed)
//! force edge x1 y1 z1 x2 y2 z2 fx fy fz [width w] the same along a straight edge
//! pressure face 7 2.5           megapascals, presses on the face
//! print z 0.5                   the part is printed in layers (the direction of printing x, y, z or three numbers), the strength across the layers as a part of the strength along them
//! image stress.png iso 1280 720 the map of the von Mises stress on the deformed part (the view: iso, front, top, ...)
//! ```
//!
//! The units are millimetres, newtons and megapascals. The result is an estimate for a part of one material with ideal connections: see docs/SIMULATION.md for what it does not know.

use crate::soft::{ColoredMesh, SoftScene};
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
    /// Virtual strain gauges (`gauge x y z [dir dx dy dz]`): the readings are told with the result.
    pub gauges: Vec<rolidium_fea::Gauge>,
}

#[derive(Debug, Clone)]
pub enum FaceRef {
    Id(u32),
    Near([f64; 3]),
    /// Several faces (`faces 3,5,9-12`).
    List(Vec<FaceRef>),
    /// The face and all the faces of the body that are of the same kind and lie the same way (`faces like 3`): the same plane normal, the same axis and radius of a cylinder, a cone, a sphere or a torus.
    Like(Box<FaceRef>),
    /// The face and all the faces that join it smoothly, up to the sharp edges (`faces connected 3`): a wing made of many strips with one click.
    Connected(Box<FaceRef>),
    /// The same, to both sides: also the faces that turn away from the first one by 90 degrees or more (the lower side of a wing profile too; `faces connected all 3`).
    ConnectedAll(Box<FaceRef>),
    /// A face found again by a point on it and the way it faces (the setup that the window saved): when the body was changed and no face is there any more, the setup is refused with the name of the face and does not
    /// turn silently to another face (D134).
    At {
        point: [f64; 3],
        normal: [f64; 3],
        label: String,
    },
}

#[derive(Debug, Clone)]
pub enum LoadKind {
    /// A force in newtons; on several faces it is the TOTAL, shared among them by their areas.
    Force([f64; 3]),
    /// A force that acts in full on every one of several faces (`each`).
    ForceEach([f64; 3]),
    /// A force square to the faces: one direction, the mean of the normals of the faces weighted by their areas, pointing out of the part (`outward`) or into it; the size is the total (or on each).
    ForceNormal {
        newtons: f64,
        outward: bool,
        each: bool,
    },
    /// The TOTAL force on the faces of a wing or a beam, varying along the span (`span <faces> axis y elliptic fx fy fz`).
    Span {
        axis: usize,
        shape: rolidium_fea::SpanShape,
        force: [f64; 3],
    },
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
    if w.get(i) == Some(&"faces") {
        // faces 3,5,9-12   |   faces like 3   |   faces like near x y z
        if w.get(i + 1) == Some(&"like") {
            let (inner, next) = face_ref_single(w, i + 2, line)?;
            return Ok((FaceRef::Like(Box::new(inner)), next));
        }
        if w.get(i + 1) == Some(&"connected") {
            let all = w.get(i + 2) == Some(&"all");
            let (inner, next) = face_ref_single(w, i + 2 + usize::from(all), line)?;
            return Ok((
                if all {
                    FaceRef::ConnectedAll(Box::new(inner))
                } else {
                    FaceRef::Connected(Box::new(inner))
                },
                next,
            ));
        }
        let list = w
            .get(i + 1)
            .ok_or_else(|| format!("line {line}: the numbers of the faces are missing (faces 3,5,9-12)"))?;
        let mut out = Vec::new();
        for part in list.split(',').filter(|p| !p.is_empty()) {
            let bad = || format!("line {line}: '{part}' is not the number of a face or a range such as 9-12");
            if let Some((a, b)) = part.split_once('-') {
                let (a, b) = (
                    a.parse::<u32>().map_err(|_| bad())?,
                    b.parse::<u32>().map_err(|_| bad())?,
                );
                out.extend((a.min(b)..=a.max(b)).map(FaceRef::Id));
            } else {
                out.push(FaceRef::Id(part.parse::<u32>().map_err(|_| bad())?));
            }
        }
        if out.is_empty() {
            return Err(format!(
                "line {line}: the numbers of the faces are missing (faces 3,5,9-12)"
            ));
        }
        return Ok((FaceRef::List(out), i + 2));
    }
    face_ref_single(w, i, line)
}

fn face_ref_single(w: &[&str], i: usize, line: usize) -> Result<(FaceRef, usize), String> {
    if w.get(i) != Some(&"face") {
        return Err(format!(
            "line {line}: 'face <number>', 'face near <x> <y> <z>', 'faces 3,5,9-12' or 'faces like <number>' is expected"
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

/// The size of a unit of force in newtons (`N`, `kN`, `MN`), or of pressure in MPa (`Pa`, `kPa`, `MPa`); the names are not case sensitive but the M of mega and m of milli are told apart by the unit.
pub fn unit_factor(unit: &str, pressure: bool) -> Option<f64> {
    let u = unit.trim();
    if pressure {
        match u {
            "Pa" | "pa" => Some(1.0e-6),
            "kPa" | "kpa" => Some(1.0e-3),
            "MPa" | "mpa" => Some(1.0),
            _ => None,
        }
    } else {
        match u {
            "N" | "n" => Some(1.0),
            "kN" | "kn" => Some(1.0e3),
            "MN" | "mn" => Some(1.0e6),
            _ => None,
        }
    }
}

/// The loads of the setup in the base units (newtons, MPa) from the ones that were given in `force_factor` newtons and `pressure_factor` MPa.
fn scale_loads(s: &mut SetupFile, force_factor: f64, pressure_factor: f64) {
    let mul = |v: &mut [f64; 3]| v.iter_mut().for_each(|c| *c *= force_factor);
    for (_, k) in &mut s.loads {
        match k {
            LoadKind::Force(v) | LoadKind::ForceEach(v) => mul(v),
            LoadKind::Span { force, .. } | LoadKind::Near { force, .. } => mul(force),
            LoadKind::ForceNormal { newtons, .. } => *newtons *= force_factor,
            LoadKind::Pressure(p) => *p *= pressure_factor,
        }
    }
}

pub fn parse_setup(text: &str) -> Result<SetupFile, String> {
    let mut s = SetupFile {
        body: 1,
        ..Default::default()
    };
    let (mut force_unit, mut pressure_unit) = (1.0f64, 1.0f64);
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
            "span" => {
                // span <faces> axis x|y|z uniform|linear <tip/root>|elliptic|table <pos:value,...> fx fy fz   (the force is the TOTAL)
                let (f, i) = face_ref(&w, 1, line)?;
                if w.get(i) != Some(&"axis") {
                    return Err(format!("line {line}: 'axis x|y|z' is expected after the faces of a load along the span"));
                }
                let axis = match w.get(i + 1) {
                    Some(&"x") => 0,
                    Some(&"y") => 1,
                    Some(&"z") => 2,
                    _ => return Err(format!("line {line}: the axis of the span is x, y or z")),
                };
                let (shape, j) = match w.get(i + 2).copied() {
                    Some("uniform") => (rolidium_fea::SpanShape::Uniform, i + 3),
                    Some("elliptic") => (rolidium_fea::SpanShape::Elliptic, i + 3),
                    Some("linear") => (rolidium_fea::SpanShape::Linear { tip: num(&w, i + 3, line)? }, i + 4),
                    Some("table") => {
                        let text = w.get(i + 3).ok_or_else(|| format!("line {line}: the table is missing (position:value,position:value,...)"))?;
                        let mut t = Vec::new();
                        for pair in text.split(',').filter(|p| !p.is_empty()) {
                            let (a, b) = pair.split_once(':').ok_or_else(|| format!("line {line}: '{pair}' is not position:value"))?;
                            t.push((
                                a.parse::<f64>().map_err(|_| format!("line {line}: '{a}' is not a number"))?,
                                b.parse::<f64>().map_err(|_| format!("line {line}: '{b}' is not a number"))?,
                            ));
                        }
                        if t.len() < 2 {
                            return Err(format!("line {line}: a table needs at least two pairs position:value"));
                        }
                        t.sort_by(|a, b| a.0.total_cmp(&b.0));
                        (rolidium_fea::SpanShape::Table(t), i + 4)
                    }
                    _ => return Err(format!("line {line}: the shape of the load along the span is uniform, linear <tip/root>, elliptic or table <position:value,...>")),
                };
                let force = [num(&w, j, line)?, num(&w, j + 1, line)?, num(&w, j + 2, line)?];
                s.loads.push((f, LoadKind::Span { axis, shape, force }));
            }
            "gauge" => {
                let at = [num(&w, 1, line)?, num(&w, 2, line)?, num(&w, 3, line)?];
                let dir = if w.get(4) == Some(&"dir") {
                    Some([num(&w, 5, line)?, num(&w, 6, line)?, num(&w, 7, line)?])
                } else {
                    None
                };
                s.gauges.push(rolidium_fea::Gauge { at, dir });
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
            "force" if face_ref(&w, 1, line).is_ok_and(|(_, i)| matches!(w.get(i), Some(&"normal"))) => {
                // force <faces> normal in|out N [each]
                let (f, i) = face_ref(&w, 1, line)?;
                let outward = match w.get(i + 1) {
                    Some(&"out") => true,
                    Some(&"in") => false,
                    _ => return Err(format!("line {line}: `normal` is followed by `in` (presses on the part) or `out` (pulls it)")),
                };
                let newtons = num(&w, i + 2, line)?;
                s.loads.push((
                    f,
                    LoadKind::ForceNormal {
                        newtons,
                        outward,
                        each: w.get(i + 3) == Some(&"each"),
                    },
                ));
            }
            "force" => {
                let (f, i) = face_ref(&w, 1, line)?;
                let v = if w.get(i) == Some(&"angles") {
                    // force <faces> angles azimuth elevation N: a direction by two angles (degrees; the azimuth from +X in the plane XY, the elevation from that plane)
                    let (az, el, n) = (num(&w, i + 1, line)?.to_radians(), num(&w, i + 2, line)?.to_radians(), num(&w, i + 3, line)?);
                    [n * el.cos() * az.cos(), n * el.cos() * az.sin(), n * el.sin()]
                } else {
                    [num(&w, i, line)?, num(&w, i + 1, line)?, num(&w, i + 2, line)?]
                };
                let i = if w.get(i) == Some(&"angles") { i + 1 } else { i };
                s.loads.push((
                    f,
                    if w.get(i + 3) == Some(&"each") {
                        LoadKind::ForceEach(v)
                    } else {
                        LoadKind::Force(v)
                    },
                ));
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
            "unit" => {
                // unit force N|kN|MN   /   unit pressure Pa|kPa|MPa: the numbers of the forces and the pressures of the whole setup are in that unit (the file keeps newtons and MPa)
                let (kind, name) = (w.get(1).copied().unwrap_or(""), w.get(2).copied().unwrap_or(""));
                match kind {
                    "force" => {
                        force_unit = unit_factor(name, false)
                            .ok_or_else(|| format!("line {line}: the unit of a force is N, kN or MN (not '{name}')"))?
                    }
                    "pressure" => {
                        pressure_unit = unit_factor(name, true)
                            .ok_or_else(|| format!("line {line}: the unit of a pressure is Pa, kPa or MPa (not '{name}')"))?
                    }
                    _ => return Err(format!("line {line}: `unit force N|kN|MN` or `unit pressure Pa|kPa|MPa` is expected")),
                }
            }
            other => return Err(format!("line {line}: '{other}' is not a line of the setup (model, body, material, size, fix, force, pressure, print, image, unit)")),
        }
    }
    scale_loads(&mut s, force_unit, pressure_unit);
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
        FaceRef::Near(p) | FaceRef::At { point: p, .. } => surface.face_of_tri[index.closest(*p).1 as usize],
        FaceRef::List(l) => l.first().map_or(0, |f| resolve_face(surface, index, f)),
        FaceRef::Like(f) | FaceRef::Connected(f) | FaceRef::ConnectedAll(f) => {
            resolve_face(surface, index, f)
        }
    }
}

/// A point on a face of a mesh that is shown and the way the face faces there, for the reference of a setup: the middle of the largest triangle of the face (a triangle in the middle of the face, not a sliver at its edge).
pub fn face_reference(
    positions: &[glam::Vec3],
    indices: &[u32],
    tri_face: &[u32],
    face: u32,
) -> Option<([f64; 3], [f64; 3])> {
    let mut best: Option<(f64, [f64; 3], [f64; 3])> = None;
    for (t, f) in tri_face.iter().enumerate() {
        if *f != face {
            continue;
        }
        let p = |k: usize| {
            let q = positions[indices[3 * t + k] as usize];
            [f64::from(q.x), f64::from(q.y), f64::from(q.z)]
        };
        let (a, b, c) = (p(0), p(1), p(2));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l > 0.0 && best.as_ref().is_none_or(|x| l > x.0) {
            best = Some((
                l,
                [
                    (a[0] + b[0] + c[0]) / 3.0,
                    (a[1] + b[1] + c[1]) / 3.0,
                    (a[2] + b[2] + c[2]) / 3.0,
                ],
                [n[0] / l, n[1] / l, n[2] / l],
            ));
        }
    }
    best.map(|(_, p, n)| (p, n))
}

/// The distance and the cosine of the angle between the way the reference faces and the way the surface faces at its nearest point.
pub fn reference_fit(
    surface: &SurfaceMesh,
    index: &SurfaceIndex,
    point: [f64; 3],
    normal: [f64; 3],
) -> (u32, f64, f64) {
    let (_, t, d) = index.closest(point);
    let n = surface.tri(t as usize);
    let a = [n[1][0] - n[0][0], n[1][1] - n[0][1], n[1][2] - n[0][2]];
    let b = [n[2][0] - n[0][0], n[2][1] - n[0][1], n[2][2] - n[0][2]];
    let c = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt().max(1e-300);
    let cos = (c[0] * normal[0] + c[1] * normal[1] + c[2] * normal[2]) / l;
    (surface.face_of_tri[t as usize], d, cos)
}

/// The face that a reference (a point and the way it faces) leads to on the mesh of the surface, `None` when the body is not there any more (the point is off the surface or the surface faces another way).
pub fn face_found(
    surface: &SurfaceMesh,
    index: &SurfaceIndex,
    point: [f64; 3],
    normal: [f64; 3],
    size: f64,
) -> Option<u32> {
    let (face, d, cos) = reference_fit(surface, index, point, normal);
    (d <= reference_tolerance(size) && cos >= 0.7).then_some(face)
}

/// How far from the surface the point of a reference may lie (the shown mesh and the mesh of the analysis are cut differently from the same curved face).
fn reference_tolerance(size: f64) -> f64 {
    0.1f64.max(0.03 * size)
}

/// The faces of the setup that were found by a point and a direction must be there still: the point on the surface and the surface facing the way it did. Else the setup is refused with the names of the faces.
fn check_faces(sf: &SetupFile, surface: &SurfaceMesh, index: &SurfaceIndex, size: f64) -> Result<(), String> {
    fn walk<'a>(f: &'a FaceRef, out: &mut Vec<&'a FaceRef>) {
        match f {
            FaceRef::List(l) => l.iter().for_each(|x| walk(x, out)),
            FaceRef::Like(x) | FaceRef::Connected(x) | FaceRef::ConnectedAll(x) => walk(x, out),
            other => out.push(other),
        }
    }
    let mut refs: Vec<&FaceRef> = Vec::new();
    for (f, _) in &sf.supports {
        walk(f, &mut refs);
    }
    for (f, _) in &sf.loads {
        walk(f, &mut refs);
    }
    let mut lost: Vec<String> = Vec::new();
    for r in refs {
        if let FaceRef::At { point, normal, label } = r {
            if face_found(surface, index, *point, *normal, size).is_none() {
                lost.push(label.clone());
            }
        }
    }
    if lost.is_empty() {
        Ok(())
    } else {
        lost.sort();
        lost.dedup();
        Err(format!(
            "A face of the setup is no longer on the body (the body was changed there): {}. Mark the face again",
            lost.join(", ")
        ))
    }
}

/// The faces of the body that a reference means (one, several, or all that are like one).
fn resolve_faces(
    solid: &rolidium_kernel::Solid,
    surface: &SurfaceMesh,
    index: &SurfaceIndex,
    f: &FaceRef,
) -> Vec<u32> {
    match f {
        FaceRef::Id(_) | FaceRef::Near(_) | FaceRef::At { .. } => vec![resolve_face(surface, index, f)],
        FaceRef::List(l) => {
            let mut out: Vec<u32> = Vec::new();
            for f in l {
                for id in resolve_faces(solid, surface, index, f) {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
            out
        }
        FaceRef::Like(f) => faces_like(solid, surface.face_ids(), resolve_face(surface, index, f)),
        FaceRef::Connected(f) => faces_connected(surface, resolve_face(surface, index, f), true),
        FaceRef::ConnectedAll(f) => faces_connected(surface, resolve_face(surface, index, f), false),
    }
}

/// The faces that are like `face`: the same kind and the same way (the plane with the same normal, the cylinder, cone, sphere or torus with the same axis and radius), within a small tolerance.
pub fn faces_like(solid: &rolidium_kernel::Solid, ids: Vec<u32>, face: u32) -> Vec<u32> {
    let Ok(base) = solid.face_info(rolidium_kernel::FaceId(face)) else {
        return vec![face];
    };
    let mut out = vec![face];
    for id in ids {
        if id == face {
            continue;
        }
        let Ok(i) = solid.face_info(rolidium_kernel::FaceId(id)) else {
            continue;
        };
        if i.kind != base.kind {
            continue;
        }
        let same_way = i.normal.dot(base.normal).abs() > 0.999_9
            || (i.normal.length() < 1e-9 && base.normal.length() < 1e-9);
        let same_radius = (i.radius - base.radius).abs() <= 1e-3 * base.radius.abs().max(1.0);
        let plane = matches!(base.kind, rolidium_kernel::FaceKind::Plane);
        // a plane: the normal points the same way (not the opposite: the other side of the body); a round face: the same axis and radius
        let ok = if plane {
            i.normal.dot(base.normal) > 0.999_9
        } else {
            same_way && same_radius
        };
        if ok {
            out.push(id);
        }
    }
    out.sort_unstable();
    out
}

/// The sharpest edge that still counts as smooth when faces are followed from one to the next (degrees between the normals of the two faces along the edge): a wing made of strips has a few degrees between neighbours, a
/// box or the edge of a hole 90.
pub const SMOOTH_EDGE_DEGREES: f64 = 20.0;

/// The faces that join `start` smoothly: from a face the search goes over every edge that it shares with another face if the two faces turn by less than `SMOOTH_EDGE_DEGREES` along most of the edge, and stops at the
/// sharp edges. Found on the triangles of the surface (the normals of the two triangles on the two sides of every edge between faces).
pub fn faces_connected(surface: &SurfaceMesh, start: u32, same_side: bool) -> Vec<u32> {
    use std::collections::{BTreeMap, HashMap, HashSet};
    let normal = |t: usize| {
        let p = surface.tri(t);
        let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
        let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
        let n = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
        [n[0] / l, n[1] / l, n[2] / l]
    };
    // the triangles on the two sides of an edge (by the index of the corners: the corners of two faces at an edge are the same vertices of the surface)
    let (lo, hi) = surface.bounds();
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let key = |p: [f64; 3]| -> [i64; 3] {
        [
            (p[0] / scale * 1e7).round() as i64,
            (p[1] / scale * 1e7).round() as i64,
            (p[2] / scale * 1e7).round() as i64,
        ]
    };
    let mut edges: HashMap<([i64; 3], [i64; 3]), Vec<usize>> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        for e in 0..3 {
            let (a, b) = (key(p[e]), key(p[(e + 1) % 3]));
            edges
                .entry(if a < b { (a, b) } else { (b, a) })
                .or_default()
                .push(t);
        }
    }
    // for a pair of faces: the number of edges between them that are smooth and the number that are sharp
    let mut pairs: BTreeMap<(u32, u32), (usize, usize)> = BTreeMap::new();
    for ts in edges.values() {
        if ts.len() != 2 {
            continue;
        }
        let (fa, fb) = (surface.face_of_tri[ts[0]], surface.face_of_tri[ts[1]]);
        if fa == fb {
            continue;
        }
        let (a, b) = (normal(ts[0]), normal(ts[1]));
        let cos = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
        let smooth = cos.acos().to_degrees() < SMOOTH_EDGE_DEGREES;
        let e = pairs.entry((fa.min(fb), fa.max(fb))).or_default();
        if smooth {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for ((a, b), (smooth, sharp)) in pairs {
        if smooth > sharp {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
    }
    // the way a face faces: the normals of its triangles added by their areas (the sum of the area vectors)
    let mut facing: HashMap<u32, [f64; 3]> = HashMap::new();
    for t in 0..surface.triangles.len() {
        let p = surface.tri(t);
        let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
        let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
        let e = facing.entry(surface.face_of_tri[t]).or_insert([0.0; 3]);
        e[0] += a[1] * b[2] - a[2] * b[1];
        e[1] += a[2] * b[0] - a[0] * b[2];
        e[2] += a[0] * b[1] - a[1] * b[0];
    }
    let first = facing.get(&start).copied().unwrap_or([0.0; 3]);
    let mut seen: HashSet<u32> = HashSet::new();
    let mut stack = vec![start];
    while let Some(f) = stack.pop() {
        // on the same side: the face does not turn away from the first one by 90 degrees or more (a profile of a wing: the lower side is not taken with the upper one)
        if same_side {
            let n = facing.get(&f).copied().unwrap_or([0.0; 3]);
            if f != start && n[0] * first[0] + n[1] * first[1] + n[2] * first[2] <= 0.0 {
                continue;
            }
        }
        if !seen.insert(f) {
            continue;
        }
        if let Some(n) = next.get(&f) {
            stack.extend(n.iter().copied());
        }
    }
    let mut out: Vec<u32> = seen.into_iter().collect();
    out.sort_unstable();
    out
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

/// The readings of the virtual strain gauges as text (empty without gauges).
pub fn gauge_text(a: &Analysis, setup: &Setup, gauges: &[rolidium_fea::Gauge]) -> String {
    use std::fmt::Write;
    let mut t = String::new();
    if gauges.is_empty() {
        return t;
    }
    let _ = writeln!(t, "Virtual strain gauges (the strain from the movement of the nodes of the element at the point, the stress from the smoothed field; at the limit load):");
    for (i, g) in rolidium_fea::gauge_results(a, setup, gauges).iter().enumerate() {
        let dir = g.dir.map_or(String::new(), |d| {
            format!(" along ({:.2}, {:.2}, {:.2})", d[0], d[1], d[2])
        });
        let _ = writeln!(
            t,
            "  gauge {} at ({:.1}, {:.1}, {:.1}){dir}: {}stress {:.1} MPa{}, von Mises {:.1} MPa, movement ({:.4}, {:.4}, {:.4}) mm, strain xx {:.0} yy {:.0} zz {:.0} microstrain{}",
            i + 1,
            g.at[0],
            g.at[1],
            g.at[2],
            g.microstrain.map_or(String::new(), |m| format!("strain {m:.0} microstrain, ")),
            g.stress.iter().map(|v| v.abs()).fold(0.0, f64::max),
            g.stress_along.map_or(String::new(), |v| format!(" (along the direction {v:.1})")),
            g.von_mises,
            g.displacement[0],
            g.displacement[1],
            g.displacement[2],
            g.strain[0] * 1e6,
            g.strain[1] * 1e6,
            g.strain[2] * 1e6,
            if g.distance > 1e-6 {
                format!("; the point is {:.2} mm off the body: the nearest element is read", g.distance)
            } else {
                String::new()
            }
        );
    }
    t
}

/// The marks of a result for a picture: the place of the smallest safety and the singular places (the first of them with its text), at the shape that is drawn with the movement times `scale`; `project` gives the
/// pixel of a point of the world (None when it is behind the camera).
pub fn picture_notes(
    a: &Analysis,
    scale: f64,
    project: &dyn Fn([f32; 3]) -> Option<(i32, i32)>,
) -> Vec<crate::picture_text::Note> {
    use crate::picture_text::Note;
    let displaced = |p: [f64; 3]| -> [f32; 3] {
        let mut best = (f64::MAX, 0usize);
        for (i, n) in a.mesh.nodes.iter().enumerate() {
            let d = (n[0] - p[0]).powi(2) + (n[1] - p[1]).powi(2) + (n[2] - p[2]).powi(2);
            if d < best.0 {
                best = (d, i);
            }
        }
        let u = &a.displacement[3 * best.1..3 * best.1 + 3];
        let n = a.mesh.nodes[best.1];
        [
            (n[0] + u[0] * scale) as f32,
            (n[1] + u[1] * scale) as f32,
            (n[2] + u[2] * scale) as f32,
        ]
    };
    let mut out = Vec::new();
    // the mark of the safety that decides (D181: across the layers of a printed part when the joints are weaker)
    if let Some((x, y)) = project(displaced(crate::verdict::deciding(a).at)) {
        let (pattern, values) = crate::verdict::mark(a);
        out.push(Note::MinSafety {
            x,
            y,
            text: crate::verdict::fill(pattern, &values),
        });
    }
    for (i, p) in a.singular.iter().enumerate() {
        if let Some((x, y)) = project(displaced(p.at)) {
            out.push(Note::Singular {
                x,
                y,
                text: (i == 0).then(|| format!("{} ({:.0} MPa)", p.kind.name(), p.stress)),
            });
        }
    }
    out
}

/// The colours of the scale from the top (the value 1) down to 0, for `draw_result_notes`.
pub fn scale_colors() -> Vec<[f32; 3]> {
    (0..64).rev().map(|i| colormap(f64::from(i) / 63.0)).collect()
}

/// The pixel of a point of the world seen by `camera` in a picture of `w` x `h` pixels.
pub fn project_pixel(camera: &Camera, p: [f32; 3], w: i32, h: i32) -> Option<(i32, i32)> {
    let aspect = w as f32 / h.max(1) as f32;
    let c = camera.view_proj(aspect) * Vec3::from(p).extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    Some((
        ((c.x / c.w * 0.5 + 0.5) * w as f32) as i32,
        ((1.0 - (c.y / c.w * 0.5 + 0.5)) * h as f32) as i32,
    ))
}

/// The picture of the von Mises stress on the surface of the deformed part.
pub fn stress_image(a: &Analysis, view: &str, w: u32, h: u32) -> Vec<u8> {
    stress_image_with(a, view, w, h, 1.0)
}

/// The same with the deformation drawn `exaggeration` times the size that is chosen so that it is seen (0: the part as it was). The colours go up to the stress that can be believed: a peak at the end of a
/// support is shown in the colour of the top.
pub fn stress_image_with(a: &Analysis, view: &str, w: u32, h: u32, exaggeration: f64) -> Vec<u8> {
    let (mut rgba, notes, max) = stress_image_parts(a, view, w, h, exaggeration);
    // the numbers of the scale and the marks are in the picture too (the soft renderer draws a plain bar: its own is covered by the better one)
    crate::picture_text::draw_result_notes(
        &mut rgba,
        w as i32,
        h as i32,
        &scale_colors(),
        max,
        a.peak_is_singular,
        &notes,
    );
    crate::picture_text::draw_disclaimer(&mut rgba, w as i32, h as i32, crate::verdict::DISCLAIMER);
    rgba
}

/// The picture of the stress without anything written into it, the marks that belong to it (with their pixels) and the top of the scale (MPa): the report draws the scale and the
/// marks itself, as sharp lines and letters.
pub fn stress_image_parts(
    a: &Analysis,
    view: &str,
    w: u32,
    h: u32,
    exaggeration: f64,
) -> (Vec<u8>, Vec<crate::picture_text::Note>, f64) {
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
        ..Default::default()
    };
    let rgba = crate::soft::render(&scene, &camera, w as usize, h as usize);
    let notes = picture_notes(a, scale, &|p| project_pixel(&camera, p, w as i32, h as i32));
    (rgba, notes, max)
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
    /// The values are the numbers of elements through the wall, not the stress (`wall_surface`).
    pub walls: bool,
    /// The scale of the movement that makes the largest one a twentieth of the size of the part, so that it is seen (the movements of a stiff part are a hundredth of a millimetre).
    pub natural_scale: f32,
}

impl ResultSurface {
    /// The surface with the cut of the section on it (D125): the plane `plane` (a point is kept where `n . p + d >= 0`) cuts the elements, and the cut is a surface of its own coloured with the stress
    /// inside the body (the corners of the elements are interpolated; the movement too, so the cut deforms with the body). Its normals have the length two: the shader draws such a surface whole
    /// (the clip plane that cuts the rest does not cut it) and takes its normal for the direction of the face.
    pub fn with_cap(&self, a: &Analysis, plane: [f32; 4]) -> ResultSurface {
        let mut d = self.draw.clone();
        let mut values = self.values.clone();
        let n = [f64::from(plane[0]), f64::from(plane[1]), f64::from(plane[2])];
        let dd = f64::from(plane[3]);
        let top = self.top;
        let sd = |p: [f64; 3]| n[0] * p[0] + n[1] * p[1] + n[2] * p[2] + dd;
        // the cap faces the side that is cut away
        let face = [-n[0] as f32 * 2.0, -n[1] as f32 * 2.0, -n[2] as f32 * 2.0];
        // an element of ten nodes is cut as eight small tetrahedra of its ten nodes (the nodes in the middle of the edges lie on the curved surface of the body), so the cut reaches the round surface
        const PARTS: [[usize; 4]; 8] = [
            [0, 4, 6, 7],
            [1, 4, 5, 8],
            [2, 6, 5, 9],
            [3, 7, 8, 9],
            [4, 9, 5, 6],
            [4, 9, 6, 7],
            [4, 9, 7, 8],
            [4, 9, 8, 5],
        ];
        for whole in &a.mesh.tets {
            for part in &PARTS {
                let t = [whole[part[0]], whole[part[1]], whole[part[2]], whole[part[3]]];
                let c = [t[0], t[1], t[2], t[3]];
                let s: [f64; 4] = std::array::from_fn(|i| sd(a.mesh.nodes[c[i] as usize]));
                let kept = s.iter().filter(|v| **v >= 0.0).count();
                if kept == 0 || kept == 4 {
                    continue;
                }
                // the points where the plane cuts the edges between a corner on one side and a corner on the other
                let mut pts: Vec<([f64; 3], [f64; 3], f64)> = Vec::with_capacity(4);
                for (i, j) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
                    if (s[i] >= 0.0) != (s[j] >= 0.0) {
                        let f = s[i] / (s[i] - s[j]);
                        let (pi, pj) = (a.mesh.nodes[c[i] as usize], a.mesh.nodes[c[j] as usize]);
                        let lerp = |x: f64, y: f64| x + (y - x) * f;
                        let pos = [lerp(pi[0], pj[0]), lerp(pi[1], pj[1]), lerp(pi[2], pj[2])];
                        let u = |k: usize, m: usize| a.displacement[3 * c[k] as usize + m];
                        let mov = [
                            lerp(u(i, 0), u(j, 0)),
                            lerp(u(i, 1), u(j, 1)),
                            lerp(u(i, 2), u(j, 2)),
                        ];
                        let v = lerp(a.von_mises[c[i] as usize], a.von_mises[c[j] as usize]);
                        pts.push((pos, mov, v));
                    }
                }
                let order: &[[usize; 3]] = match pts.len() {
                    3 => &[[0, 1, 2]],
                    // four points: the quadrangle of the cut, in the order round it (the points of the edges that share a corner are neighbours)
                    4 => &[[0, 1, 3], [0, 3, 2]],
                    _ => continue,
                };
                let base = d.positions.len() as u32;
                for (pos, mov, v) in &pts {
                    d.positions.push([pos[0] as f32, pos[1] as f32, pos[2] as f32]);
                    d.movements.push([mov[0] as f32, mov[1] as f32, mov[2] as f32]);
                    d.normals.push(face);
                    if self.walls {
                        // the layer of the walls is about the surface: the cut is grey
                        d.colors.push([0.5, 0.5, 0.5]);
                        values.push(4.0);
                    } else {
                        d.colors.push(colormap((v / top).min(1.0)));
                        values.push(*v as f32);
                    }
                }
                for tri in order {
                    let (i0, i1, i2) = (base + tri[0] as u32, base + tri[1] as u32, base + tri[2] as u32);
                    let p = |i: u32| d.positions[i as usize];
                    let e1 = [p(i1)[0] - p(i0)[0], p(i1)[1] - p(i0)[1], p(i1)[2] - p(i0)[2]];
                    let e2 = [p(i2)[0] - p(i0)[0], p(i2)[1] - p(i0)[1], p(i2)[2] - p(i0)[2]];
                    let cr = [
                        e1[1] * e2[2] - e1[2] * e2[1],
                        e1[2] * e2[0] - e1[0] * e2[2],
                        e1[0] * e2[1] - e1[1] * e2[0],
                    ];
                    let toward = cr[0] * face[0] + cr[1] * face[1] + cr[2] * face[2];
                    if toward >= 0.0 {
                        d.indices.extend([i0, i1, i2]);
                    } else {
                        d.indices.extend([i0, i2, i1]);
                    }
                }
            }
        }
        ResultSurface {
            draw: d,
            values,
            top: self.top,
            walls: self.walls,
            natural_scale: self.natural_scale,
        }
    }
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

/// The surface of the result coloured by the number of elements through the wall (D163): red where fewer than two lie through it, green from four on. The values are the
/// numbers (up to 4), the top of the scale is 4. `None` when the walls of the result were not measured.
pub fn wall_surface(a: &Analysis) -> Option<ResultSurface> {
    if a.wall_through.len() != a.mesh.boundary.len() || a.mesh.boundary.is_empty() {
        return None;
    }
    let mut base = result_surface(a);
    // the vertices of the surface are made triangle by triangle in the order of the boundary: every vertex takes the smallest number of the triangles that use its node
    let mut low: std::collections::HashMap<u32, f32> = std::collections::HashMap::new();
    for (b, t) in a.mesh.boundary.iter().zip(&a.wall_through) {
        for n in b.nodes {
            let e = low.entry(n).or_insert(f32::MAX);
            *e = e.min(*t);
        }
    }
    // the same walk as `result_surface`, to know the node of every vertex
    let mut key: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
    let mut node_of: Vec<u32> = Vec::new();
    for b in &a.mesh.boundary {
        let [c0, c1, c2, m01, m12, m20] = b.nodes;
        for t in [[c0, m01, m20], [m01, c1, m12], [m20, m12, c2], [m01, m12, m20]] {
            for n in t {
                key.entry((n, b.face)).or_insert_with(|| {
                    node_of.push(n);
                    (node_of.len() - 1) as u32
                });
            }
        }
    }
    if node_of.len() != base.values.len() {
        return None;
    }
    for (i, n) in node_of.iter().enumerate() {
        let v = low.get(n).copied().unwrap_or(4.0).min(4.0);
        base.values[i] = v;
        // few elements are red (the top of the colours), four and more are the bottom
        base.draw.colors[i] = colormap(f64::from(1.0 - v / 4.0));
    }
    base.top = 4.0;
    base.walls = true;
    Some(base)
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
        walls: false,
        natural_scale: natural_scale(a),
    }
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) -> Result<(), String> {
    let img = rolidium_render::encode_png(rgba, w, h).map_err(|e| e.to_string())?;
    std::fs::write(path, img).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The text of the result.
/// The stress that settling follows: the largest one, or when that is at a singularity the largest one away from it.
pub fn believed_stress(a: &Analysis) -> f64 {
    believed(a)
}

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
    report_with(a, setup, body_name, size, None)
}

/// The text of a result; `settled` is what the check of the settling found (`None`: it was not made).
pub fn report_with(a: &Analysis, setup: &Setup, body_name: &str, size: f64, settled: Option<bool>) -> String {
    report_text(a, setup, body_name, size, Some(settled))
}

/// The text of a result; `verdict` is the verdict lines at the top (`Some(settled)`) or none (the caller put them elsewhere).
fn report_text(
    a: &Analysis,
    setup: &Setup,
    body_name: &str,
    size: f64,
    verdict: Option<Option<bool>>,
) -> String {
    use std::fmt::Write;
    let m = &setup.material;
    let mut t = String::new();
    // the summary first (the same block, in the same order, as in the panel of the window and in the report), the details after it
    if let Some(settled) = verdict {
        t.push_str(&crate::summary::summary(a, setup, settled, None, None).text(&crate::summary::english));
        t.push_str("DETAILS\n");
    }
    let _ = writeln!(t, "Strength analysis (a prototype, linear, one material, ideal connections: an estimate, see docs/SIMULATION.md)");
    let _ = writeln!(
        t,
        "Body: {body_name}. Material: {} (E {} MPa, nu {}, yield strength {} MPa, ultimate strength {} MPa; {})",
        m.name, m.e, m.nu, m.yield_strength, m.ultimate, m.source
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
    let _ = writeln!(t, "Stages: {}", s.log_line().trim_start_matches("analysis: "));
    let p = a.max_displacement_at;
    let _ = writeln!(
        t,
        "Largest movement: {} mm at ({:.1}, {:.1}, {:.1})",
        // a small movement (a unit load on a stiff bar, 1e-4 mm) keeps its digits: the four decimals of a millimetre would round it to one digit
        if a.max_displacement.abs() >= 0.01 || a.max_displacement == 0.0 {
            format!("{:.4}", a.max_displacement)
        } else {
            format!("{:.4e}", a.max_displacement)
        },
        p[0],
        p[1],
        p[2]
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
            "Largest von Mises stress away from the singular places (the end of a support, a force with no width, a sharp inner edge): {:.2} MPa at ({:.1}, {:.1}, {:.1}) (the number the safety is worked out on)",
            a.max_von_mises_away, p[0], p[1], p[2]
        );
        let _ = writeln!(
            t,
            "Safety factor without the singular places {:.2} (stress {:.2} MPa), with them {:.2} (stress {:.2} MPa): the two differ by {:.0} %{}",
            a.safety,
            a.max_von_mises_away,
            a.safety_with_singular,
            a.max_von_mises,
            (a.max_von_mises / a.max_von_mises_away.max(1e-12) - 1.0) * 100.0,
            if a.max_von_mises > 1.2 * a.max_von_mises_away {
                " - MORE THAN 20 %: the real part is stressed at those places by what the rounding and the spreading of the load make of it; round the edge or spread the support or the force and calculate again"
            } else {
                ""
            }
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
    // D181: across the layers of a printed part the joints may be weaker: then their safety decides the mark, the loads at yield and at break and the static test
    let deciding = crate::verdict::deciding(a);
    if deciding.decides == crate::verdict::Decides::Across {
        let c = deciding.at;
        let _ = writeln!(
            t,
            "Smallest safety factor that decides: {:.2} across the layers of printing (the strength of the joints {:.1} MPa over the stress across them {:.1} MPa) at ({:.1}, {:.1}, {:.1}); the loads at yield and at break and the static test follow it",
            deciding.safety, a.layer_strength, deciding.stress, c[0], c[1], c[2]
        );
    }
    if a.believed_at_zone_edge {
        let _ = writeln!(
            t,
            "Note: the largest stress that can be believed lies at the edge of the place that is left out (about half a wall thickness from the end of a support or a sharp edge): the stress rises towards that place, so the number grows a little with the width that is left out; read it as a guide"
        );
        if let Some((without, with)) = crate::verdict::both_safeties(a) {
            let _ = writeln!(
                t,
                "Safety with the places that are left out {with:.2} (stress {:.2} MPa), without them {without:.2}: the verdict follows the lower one",
                a.max_von_mises
            );
        }
    }
    if deciding.decides == crate::verdict::Decides::Across {
        let _ = writeln!(
            t,
            "Static test (the loads are the limit loads), across the layers of printing, which decide: the strength of the joints {:.1} MPa over the stress across them gives {:.2} at the limit load (1 or more: no joint yields); at the ultimate load, {:.1} times the limit load, the strength of the joints at break {:.1} MPa over {:.1} times the stress gives the reserve factor {:.2} (1 or more: the joints carry it without breaking{})",
            a.layer_strength,
            deciding.safety,
            a.ultimate_factor,
            a.layer_strength * a.ultimate_over_yield,
            a.ultimate_factor,
            deciding.reserve,
            if deciding.safety < 1.0 && deciding.reserve >= 1.0 {
                "; but they yield before the ultimate load: the linear stress above the yield is larger than the real one"
            } else {
                ""
            }
        );
    } else {
        let _ = writeln!(
        t,
        "Static test (the loads are the limit loads): the yield strength {:.0} MPa over the largest stress gives {:.2} at the limit load (1 or more: nothing yields); at the ultimate load, {:.1} times the limit load, the ultimate strength {:.0} MPa over {:.1} times the stress gives the reserve factor {:.2} (1 or more: the part carries it without breaking{})",
        setup.material.yield_strength,
        a.safety,
        a.ultimate_factor,
        setup.material.ultimate,
        a.ultimate_factor,
        a.safety_ultimate,
        if a.safety < 1.0 && a.safety_ultimate >= 1.0 {
            "; but it yields before the ultimate load: the linear stress above the yield is larger than the real one"
        } else {
            ""
        }
    );
    }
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
            "Across the layers of printing (the joints between the layers have {}% of the strength of the material; tension across them and shear along them together, not the von Mises stress): safety factor {:.2} at ({:.1}, {:.1}, {:.1}) without the places left out, {:.2} with them. Along the layers: {:.2}. {} decides.",
            (setup.print.as_ref().unwrap().factor * 100.0).round(),
            sz,
            q[0], q[1], q[2],
            crate::verdict::across_safety(a).unwrap_or(sz),
            crate::verdict::verdict_safety(a),
            if crate::verdict::across_safety(a).unwrap_or(sz) < crate::verdict::verdict_safety(a) { "The strength across the layers" } else { "The strength along the layers" }
        );
    } else if setup.print.is_some() {
        let _ = writeln!(
            t,
            "Across the layers of printing: nothing pulls across the layers"
        );
    }
    let _ = writeln!(
        t,
        "Check: the forces that act ({:.3}, {:.3}, {:.3}) N ({}) and the reactions of the supports ({:.3}, {:.3}, {:.3}) N ({})",
        a.applied[0], a.applied[1], a.applied[2],
        crate::verdict::force_text((a.applied[0].powi(2) + a.applied[1].powi(2) + a.applied[2].powi(2)).sqrt()),
        a.reaction[0], a.reaction[1], a.reaction[2],
        crate::verdict::force_text((a.reaction[0].powi(2) + a.reaction[1].powi(2) + a.reaction[2].powi(2)).sqrt())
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
    check_faces(sf, &surface, &index, size)?;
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
            .flat_map(|(f, d)| {
                resolve_faces(solid, &surface, &index, f)
                    .into_iter()
                    .map(move |face| Support {
                        face,
                        x: d[0],
                        y: d[1],
                        z: d[2],
                    })
            })
            .collect(),
        loads: sf
            .loads
            .iter()
            .flat_map(|(f, k)| -> Vec<Load> {
                if let LoadKind::Near { curve, force, width } = k {
                    return vec![Load::ForceNear {
                        curve: curve.clone(),
                        force: *force,
                        width: *width,
                    }];
                }
                let faces = resolve_faces(solid, &surface, &index, f);
                match k {
                    LoadKind::ForceNormal {
                        newtons,
                        outward,
                        each,
                    } => {
                        // the mean of the normals of the faces weighted by their areas: the sum of the area vectors
                        let mut sum = [0.0f64; 3];
                        for t in 0..surface.triangles.len() {
                            if faces.contains(&surface.face_of_tri[t]) {
                                let p = surface.tri(t);
                                let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                                let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
                                sum[0] += 0.5 * (a[1] * b[2] - a[2] * b[1]);
                                sum[1] += 0.5 * (a[2] * b[0] - a[0] * b[2]);
                                sum[2] += 0.5 * (a[0] * b[1] - a[1] * b[0]);
                            }
                        }
                        let l = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
                        if l < 1e-12 {
                            return Vec::new();
                        }
                        let sign = if *outward { 1.0 } else { -1.0 };
                        let v = [
                            sign * newtons * sum[0] / l,
                            sign * newtons * sum[1] / l,
                            sign * newtons * sum[2] / l,
                        ];
                        if *each || faces.len() == 1 {
                            faces
                                .into_iter()
                                .map(|face| Load::Force { face, force: v })
                                .collect()
                        } else {
                            vec![Load::ForceMany { faces, force: v }]
                        }
                    }
                    LoadKind::Force(v) if faces.len() > 1 => vec![Load::ForceMany { faces, force: *v }],
                    LoadKind::Force(v) | LoadKind::ForceEach(v) => faces
                        .into_iter()
                        .map(|face| Load::Force { face, force: *v })
                        .collect(),
                    LoadKind::Pressure(p) => faces
                        .into_iter()
                        .map(|face| Load::Pressure { face, pressure: *p })
                        .collect(),
                    LoadKind::Span { axis, shape, force } => vec![Load::Span {
                        faces,
                        axis: *axis,
                        shape: shape.clone(),
                        force: *force,
                    }],
                    LoadKind::Near { .. } => Vec::new(),
                }
            })
            .collect(),
        print: sf.print.clone(),
        refine: refine.to_vec(),
    };
    let mut a = analyze(&surface, &setup, stop).map_err(|e| e.to_string())?;
    // thin walls with a size that the program chose: the warning says what the automatic size did and does not tell the person to ask for what the program should have asked (D134)
    if sf.size.is_none()
        && a.warnings
            .iter()
            .any(|w| w.starts_with("The wall of the body is thinner"))
    {
        a.warnings.push(AUTO_SIZE_NOTE.to_string());
    }
    Ok((a, setup))
}

/// The default size of the elements for a body: a twentieth of its longest side, at most a third of its thinnest, at least a sixtieth of the longest.
/// The size of the elements that is chosen when the person gives none (D125): a twentieth of the largest extent and a third of the smallest one, as before, but not more than the thickness of the thin walls
/// (the tenth smallest part of the thickness found by rays from the surface), as long as the mesh stays under about 100 000 elements: a body with walls of a millimetre and a half and elements of twelve
/// millimetres cannot be calculated at all.
pub fn automatic_size(solid: &rolidium_kernel::Solid) -> Result<f64, String> {
    // the extent from a coarse mesh and the volume that the body remembers: the full properties of the kernel (the exact box, the area) take seconds on a body of hundreds of faces
    let coarse = solid.mesh_private(0.5, 0.5).map_err(|e| e.to_string())?;
    let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
    for q in &coarse.positions {
        lo = lo.min(*q);
        hi = hi.max(*q);
    }
    let ext = (hi - lo).as_dvec3();
    let volume = solid.volume().map_err(|e| e.to_string())?;
    let base = (ext.max_element() / 20.0)
        .min(ext.min_element() / 3.0)
        .max(ext.max_element() / 60.0);
    let Ok(surface) = surface_of(solid, base) else {
        return Ok(base);
    };
    let t = rolidium_fea::singular::thickness_samples(&surface, 400);
    if t.is_empty() {
        return Ok(base);
    }
    let thin = t[(t.len() - 1) / 10];
    // the volume of a regular tetrahedron of the edge h is h^3 / 8.49; the mesh has about 2.5 times as many elements as that (the elements are smaller where the surface is curved and where the walls are thin): 40 000 of them make about 100 000
    let cap = (8.49 * volume.abs() / 40_000.0).cbrt();
    Ok(base.min(thin).max(cap.min(base)))
}

/// Said after the warning about thin walls when the size of the elements was chosen by the program.
pub const AUTO_SIZE_NOTE: &str = "The size of the elements was chosen by the program: it takes the thin walls into account but is limited so that the calculation stays within minutes and within the memory (about 40 000 regular elements); a smaller size in the field of the size (the forecast under it says the time and the memory) resolves the walls";

/// What a calculation of a body with elements of `size` is expected to cost (D134), told before it starts.
#[derive(Debug, Clone)]
pub struct Forecast {
    pub size: f64,
    pub estimate: rolidium_fea::machine::Estimate,
    pub free_mb: Option<f64>,
    /// The physical memory of the machine (D181).
    pub total_mb: Option<f64>,
    /// The memory does not suffice for the first mesh (D181: `machine::fits_in_memory`): the calculation is not started unless the person starts it anyway.
    pub too_big: bool,
    /// It does not fit, but the estimate is below the physical memory: "Calculate anyway" is offered.
    pub anyway: bool,
    /// A size that fits (for a calculation that is too big).
    pub suggested_size: Option<f64>,
    pub volume: f64,
}

pub fn forecast(solid: &rolidium_kernel::Solid, size: f64) -> Result<Forecast, String> {
    let volume = solid.volume().map_err(|e| e.to_string())?.abs();
    // the surface that the mesher gets (the narrow faces and the small triangles as the mesher sees them)
    let (surface, prepared) = rolidium_fea::prepare::for_mesher(&surface_of(solid, size)?, size);
    let narrow = prepared.narrow();
    let elements = rolidium_fea::netgen_mesh::estimate_elements(&surface, volume, size, narrow);
    let threads = rolidium_fea::solve::automatic_threads(0, elements * 5);
    let estimate = rolidium_fea::machine::estimate(elements, threads);
    let free_mb = rolidium_fea::machine::available_memory_mb();
    let total_mb = rolidium_fea::machine::total_memory_mb();
    // D181: only the first mesh decides whether the calculation starts (the rule of the calculation itself, which checks the real mesh again: `rolidium_fea::analysis`); every
    // finer round of the check is judged before it is made and the rounds end when it does not fit (`solve_settled_with`)
    let need = estimate.memory_first_mb;
    let call = free_mb.map(|f| rolidium_fea::machine::memory_call(need, f, total_mb));
    let too_big = call.is_some_and(|c| c != rolidium_fea::machine::MemoryCall::Fits);
    let suggested_size = if too_big {
        free_mb.map(|f| {
            size_for_memory(
                &surface,
                narrow,
                volume,
                size,
                rolidium_fea::machine::usable_memory_mb(f),
            )
        })
    } else {
        None
    };
    Ok(Forecast {
        size,
        estimate,
        free_mb,
        total_mb,
        too_big,
        anyway: call == Some(rolidium_fea::machine::MemoryCall::Anyway),
        suggested_size,
        volume,
    })
}

/// How many times more nodes the real first mesh may have than the estimate before the meshing tells (D181, measured: a block 1.38 times at one size and 0.86 at the
/// next, a body with a thread 1.12 with the margin of the narrow faces): the size offered before the meshing leaves this room, so that the mesh it gives is not refused.
pub const OFFER_MARGIN: f64 = 1.4;

/// The size of elements for which the first mesh fits in `memory_mb` even with `OFFER_MARGIN` times the nodes of the estimate (found from the estimate of the elements, a few steps).
fn size_for_memory(surface: &SurfaceMesh, narrow: bool, volume: f64, from: f64, memory_mb: f64) -> f64 {
    let wanted = (rolidium_fea::machine::nodes_for_memory(memory_mb) as f64
        / OFFER_MARGIN
        / rolidium_fea::machine::NODES_PER_ELEMENT)
        .max(2000.0);
    let mut h = from;
    for _ in 0..6 {
        let n = rolidium_fea::netgen_mesh::estimate_elements(surface, volume, h, narrow) as f64;
        if n <= wanted * 1.02 && n >= wanted * 0.8 {
            break;
        }
        h *= (n / wanted).powf(1.0 / 2.2);
    }
    // never more than wanted (the steps may end above it), rounded up to two digits like the size offered after the meshing
    for _ in 0..20 {
        if rolidium_fea::netgen_mesh::estimate_elements(surface, volume, h, narrow) as f64 <= wanted * 1.02 {
            break;
        }
        h *= 1.05;
    }
    let digits = 10f64.powf(h.log10().floor() - 1.0);
    (h / digits).ceil() * digits
}

/// The line of the first mesh made, with its real numbers next to the forecast (D179); the answer of the MCP and the output of `rolidium analyze` (R3-1) have it, the window says
/// the same in its panel.
pub fn first_mesh_line(a: &Analysis, f: &Forecast) -> String {
    format!(
        "The first mesh made: {} elements, {} nodes, about {} of memory by its nodes (the forecast said about {} elements)\n",
        a.stats.elements,
        a.stats.nodes,
        rolidium_fea::refusal::memory_text(rolidium_fea::machine::memory_for_nodes_mb(a.stats.nodes)),
        f.estimate.elements
    )
}

/// A row of the list of the meshes calculated in the window: the number, the size of the elements, the elements, the stress, the seconds; and of a finer mesh, with the places
/// where it is finer (R3-1: every round has the same size of the elements, so the list did not show that the mesh changed).
pub const MESH_ROW: &str = "{}. {} mm, {} elements, {} MPa, {} s";
pub const MESH_ROW_FINER: &str = "{}. {} mm, finer at {} places, {} elements, {} MPa, {} s";

/// The pattern of the line of the memory before a calculation (D181): the memory the first mesh needs and the memory that is free.
pub const MEMORY_LINE: &str = "Memory: needs about {}, {} free";

/// The pattern of the line that tells what a calculation is expected to cost (the window translates the pattern; `{}` are the values).
pub const FORECAST_PATTERN: &str =
    "About {} elements in the first mesh, up to {} with the finer ones, about {} in all, about {} of memory";
/// The pattern of the refusal of a calculation that does not fit in the memory.
pub const REFUSAL_PATTERN: &str = "The calculation with elements of {} mm needs about {} of memory for its first mesh ({} elements) and the machine has {} free (the need with 15 % added and 1 GB left to the system must fit): it was not started. Elements of {} mm or more fit";

fn fill(pattern: &str, args: &[String]) -> String {
    let mut out = String::new();
    for (i, piece) in pattern.split("{}").enumerate() {
        if i > 0 {
            out.push_str(args.get(i - 1).map_or("", |s| s.as_str()));
        }
        out.push_str(piece);
    }
    out
}

fn memory_text(mb: f64) -> String {
    if mb < 1000.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.0)
    }
}

impl Forecast {
    /// The values of `FORECAST_PATTERN`.
    pub fn args(&self) -> Vec<String> {
        let e = &self.estimate;
        let t = if e.seconds < 90.0 {
            format!("{:.0} s", e.seconds.max(1.0))
        } else {
            format!("{:.0} min", e.seconds / 60.0)
        };
        vec![
            e.elements.to_string(),
            e.elements_max.to_string(),
            t,
            memory_text(e.memory_mb),
        ]
    }

    /// The values of `REFUSAL_PATTERN`.
    pub fn refusal_args(&self) -> Vec<String> {
        vec![
            rolidium_fea::mm(self.size),
            memory_text(self.estimate.memory_first_mb),
            self.estimate.elements.to_string(),
            memory_text(self.free_mb.unwrap_or(0.0)),
            rolidium_fea::mm(self.suggested_size.unwrap_or(self.size)),
        ]
    }

    /// One line for the text of the analysis.
    pub fn text(&self) -> String {
        fill(FORECAST_PATTERN, &self.args())
    }

    /// The refusal for a calculation that does not fit in the memory.
    pub fn refusal(&self) -> String {
        fill(REFUSAL_PATTERN, &self.refusal_args())
    }

    /// The values of `MEMORY_LINE` (None when the free memory is not known).
    pub fn memory_args(&self) -> Option<Vec<String>> {
        let free = self.free_mb?;
        Some(vec![
            memory_text(self.estimate.memory_first_mb),
            memory_text(free),
        ])
    }
}

fn default_size(solid: &rolidium_kernel::Solid) -> Result<f64, String> {
    automatic_size(solid)
}

/// How much two results may differ for the result to count as settled (the largest stress, 5 %; the largest movement, 3 %).
pub const SETTLED_STRESS: f64 = 0.05;
/// The largest last step of a stress that went the same way in the round before: above it the stress is still on its way and the result is not settled, even inside `SETTLED_STRESS` (D154).
pub const SETTLED_CLIMB: f64 = 0.02;
/// The most rounds of a finer mesh that the check of the settling makes (D123).
pub const MAX_ROUNDS: usize = 3;

/// The text of what `solve_settled` tells while it works (`mesh|<size>`, `round|<round>|<of>|<places>`), put together by `say` (the window gives a function that translates: the pattern with `{}` for the values).
pub fn progress_text(code: &str, say: &dyn Fn(&str, &[String]) -> String) -> String {
    let parts: Vec<String> = code.split('|').map(str::to_string).collect();
    match parts.first().map(String::as_str) {
        Some("mesh") => say("Mesh of {} mm", &parts[1..2.min(parts.len())]),
        Some("round") if parts.len() >= 4 => say("Finer mesh, round {} of {} ({} places)", &parts[1..4]),
        _ => code.to_string(),
    }
}
pub const SETTLED_MOVEMENT: f64 = 0.03;

/// The setup that the window saved in the document (`analysis` in `manifest.json`, docs/FILE-FORMAT.md) as the analysis wants it: the faces are found again by a point on them. The window and the tool
/// `analyze` of the MCP use the same setup, so what is set in one is calculated by the other.
pub fn setup_from_saved(v: &serde_json::Value) -> Result<SetupFile, String> {
    let point = |f: &serde_json::Value| -> Option<(usize, FaceRef)> {
        let p = f.get("point")?.as_array()?;
        let at = [p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?];
        let r = match f
            .get("normal")
            .and_then(|n| n.as_array())
            .filter(|n| n.len() == 3)
        {
            Some(n) => FaceRef::At {
                point: at,
                normal: [n[0].as_f64()?, n[1].as_f64()?, n[2].as_f64()?],
                label: f.get("label").and_then(|l| l.as_str()).unwrap_or("").to_string(),
            },
            None => FaceRef::Near(at),
        };
        Some((f.get("body")?.as_u64()? as usize, r))
    };
    let material = v
        .get("material")
        .and_then(|m| m.as_str())
        .and_then(rolidium_fea::material::by_any_name)
        .ok_or("The material is not in the list")?;
    // a held face: the body, a point on it and the directions that are held (all three when the entry does not say)
    let fixed: Vec<(usize, FaceRef, [bool; 3])> = v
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
        sf.supports.push((p.clone(), *dofs));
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
        // one face ("face") or several ("faces": the total force is shared among them by their areas, or acts in full on each when "each" is true)
        let mut places: Vec<FaceRef> = Vec::new();
        if let Some(list) = l.get("faces").and_then(|f| f.as_array()) {
            for f in list {
                let (b, p) = point(f).ok_or("A load has no face")?;
                if b != body {
                    return Err("The faces of the analysis must all belong to one body".into());
                }
                places.push(p);
            }
        } else {
            let (b, p) = l.get("face").and_then(point).ok_or("A load has no face")?;
            if b != body {
                return Err("The faces of the analysis must all belong to one body".into());
            }
            places.push(p);
        }
        let face_ref = if places.len() == 1 {
            places[0].clone()
        } else {
            FaceRef::List(places.clone())
        };
        let each = l.get("each").and_then(|x| x.as_bool()).unwrap_or(false);
        match l.get("kind").and_then(|k| k.as_str()) {
            Some("span") => {
                let axis = l.get("axis").and_then(|x| x.as_u64()).unwrap_or(1).min(2) as usize;
                let word = l.get("shape").and_then(|x| x.as_str()).unwrap_or("uniform");
                let w: Vec<&str> = word.split_whitespace().collect();
                let shape = match w.first().copied() {
                    Some("linear") => rolidium_fea::SpanShape::Linear {
                        tip: w.get(1).and_then(|t| t.parse().ok()).unwrap_or(0.0),
                    },
                    Some("elliptic") => rolidium_fea::SpanShape::Elliptic,
                    Some("table") => {
                        let mut t: Vec<(f64, f64)> = w
                            .get(1)
                            .map(|s| {
                                s.split(',')
                                    .filter_map(|p| p.split_once(':'))
                                    .filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        t.sort_by(|a, b| a.0.total_cmp(&b.0));
                        rolidium_fea::SpanShape::Table(t)
                    }
                    _ => rolidium_fea::SpanShape::Uniform,
                };
                sf.loads.push((
                    face_ref,
                    LoadKind::Span {
                        axis,
                        shape,
                        force: force_vector()?,
                    },
                ));
            }
            Some("force") => {
                let v = force_vector()?;
                sf.loads.push((
                    face_ref,
                    if each {
                        LoadKind::ForceEach(v)
                    } else {
                        LoadKind::Force(v)
                    },
                ));
            }
            Some("pressure") => sf.loads.push((
                face_ref,
                LoadKind::Pressure(l.get("mpa").and_then(|x| x.as_f64()).unwrap_or(0.0)),
            )),
            _ => return Err("A load is neither a force nor a pressure".into()),
        }
    }
    if let Some(g) = v.get("gauges").and_then(|g| g.as_array()) {
        for g in g {
            let at = g.get("at").and_then(|a| a.as_array()).filter(|a| a.len() == 3);
            let dir = g.get("dir").and_then(|a| a.as_array()).filter(|a| a.len() == 3);
            if let Some(at) = at {
                let n = |a: &Vec<serde_json::Value>| {
                    [
                        a[0].as_f64().unwrap_or(0.0),
                        a[1].as_f64().unwrap_or(0.0),
                        a[2].as_f64().unwrap_or(0.0),
                    ]
                };
                sf.gauges.push(rolidium_fea::Gauge {
                    at: n(at),
                    dir: dir.map(n),
                });
            }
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

/// What the check of the settling may do (D125): the time that it has (None: five times what the first mesh took, but not less than two minutes: a big mesh is given more than a small one), and the result of an earlier
/// check to go on from ("Refine further": the finer meshes of that check stay and the check goes on with more rounds).
#[derive(Clone, Default)]
pub struct SettleOptions {
    pub limit_s: Option<f64>,
    pub resume: Option<Settled>,
    /// "Calculate anyway" (D181): the first mesh is calculated even when it does not fit in the free memory, as long as its estimate is below the physical memory.
    pub anyway: bool,
}

/// Why the check of the settling ended where it did (the window says it in words, the list of the meshes of the panel and the text of the answer).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ended {
    /// Only one mesh was asked for.
    #[default]
    Quick,
    /// The finer meshes agree.
    Agreed,
    /// The error of the stress is small everywhere.
    NoHints,
    /// A finer mesh would have too many elements.
    Elements,
    /// A finer mesh would not fit in the free memory (D181: what it would need and what is free, MB).
    Memory { need_mb: u32, free_mb: u32 },
    /// The guard of the memory stopped a finer mesh: the computer was running out of memory (what was still free, MB; R3-7).
    LowMemory { free_mb: u32 },
    /// The time of the check is used up.
    Time,
    /// A finer mesh could not be made.
    Failed,
    /// The most rounds were made.
    Rounds,
}

impl Ended {
    /// The sentence for the person (English pattern; the window translates it).
    pub fn text(self) -> &'static str {
        match self {
            Ended::Quick => "Only one mesh was made",
            Ended::Agreed => "No more rounds: the finer meshes agree",
            Ended::NoHints => "No more rounds: the error of the stress is small everywhere",
            Ended::Elements => {
                "The rounds ended: a finer mesh would have too many elements (more than 150 000)"
            }
            Ended::Memory { .. } => {
                "The rounds ended: a further refinement would not fit in the memory (needs about {} with 15 % added and 1 GB for the system, {} free); the result of the meshes made stays"
            }
            Ended::LowMemory { .. } => {
                "The rounds ended: the computer was running out of memory ({} free) and the calculation was stopped; the result of the meshes made stays"
            }
            Ended::Time => "The rounds ended: the time for the check is used up",
            Ended::Failed => "The rounds ended: a finer mesh could not be made",
            Ended::Rounds => "The rounds ended: the most that the check makes (three finer meshes) were made",
        }
    }

    /// The values of `text` (only `Memory` has them).
    pub fn values(self) -> Vec<String> {
        match self {
            Ended::Memory { need_mb, free_mb } => {
                vec![memory_text(need_mb as f64), memory_text(free_mb as f64)]
            }
            Ended::LowMemory { free_mb } => vec![memory_text(free_mb as f64)],
            _ => Vec::new(),
        }
    }

    /// `text` with its values.
    pub fn sentence(self) -> String {
        fill(self.text(), &self.values())
    }
}

/// The result of a solution on one or more meshes.
#[derive(Clone)]
pub struct Settled {
    /// Why the rounds ended.
    pub ended: Ended,
    /// Seconds in all (what the call took) and seconds spent on a finer mesh that did not give a result (it could not be made or solved): the list of the meshes does not show them.
    pub total_s: f64,
    pub wasted_s: f64,
    /// The places that were made finer in the rounds so far (a place that was finer stays so).
    pub refine: Vec<[f64; 4]>,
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
    solve_settled_with(sf, solid, size, quick, &SettleOptions::default(), progress, stop)
}

/// How the messages of `check_body` start (the window offers the repair of the body under such a message).
pub const BODY_CHECK: &str = "The body cannot be analysed as it is";
pub const BODY_NOT_SOLID: &str = "The body cannot be analysed as it is: it is not one valid closed solid (the check of the kernel finds a fault in its faces or edges, or it is made of several solids). Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts";
pub const BODY_NO_VOLUME: &str = "The body cannot be analysed as it is: it encloses no volume. Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts";
pub const BODY_OPEN: &str = "The body cannot be analysed as it is: its surface is not closed ({} edges belong to one face only). Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts";
pub const BODY_PIECES: &str = "The body cannot be analysed as it is: it is made of {} separate pieces. Analyse the pieces one by one, or join them into one body with Combine";

/// The check of a body before its analysis: the mesh generator needs one valid closed solid. What is wrong comes as a pattern (one of the `BODY_` texts) and its values, for a caller that translates.
pub fn check_body_parts(solid: &rolidium_kernel::Solid) -> Result<(), (&'static str, Vec<String>)> {
    if !solid.is_valid() {
        return Err((BODY_NOT_SOLID, Vec::new()));
    }
    if !solid.volume().is_ok_and(|v| v.is_finite() && v > 1e-9) {
        return Err((BODY_NO_VOLUME, Vec::new()));
    }
    let Ok(mesh) = solid.mesh_private(0.05, 0.1) else {
        return Err((BODY_NOT_SOLID, Vec::new()));
    };
    let t = mesh.topology();
    if !t.closed {
        return Err((BODY_OPEN, vec![t.open_edges.to_string()]));
    }
    if t.parts > 1 {
        return Err((BODY_PIECES, vec![t.parts.to_string()]));
    }
    Ok(())
}

/// `check_body_parts` with the message in English: what is wrong is said in words that a person can act on, with what to do about it.
pub fn check_body(solid: &rolidium_kernel::Solid) -> Result<(), String> {
    check_body_parts(solid).map_err(|(pattern, values)| fill(pattern, &values))
}

/// What a calculation whose estimate is `need_mb` needs of the free memory by the rule of D181 (the estimate with its margin and the reserve of the system): the number the
/// sentence of the end of the rounds says, so that it is compared with the free memory as it is.
fn with_reserve(need_mb: f64) -> f64 {
    need_mb * rolidium_fea::machine::MEMORY_MARGIN + rolidium_fea::machine::MEMORY_RESERVE_MB
}

/// The end of the rounds of the check for the memory (D181): the sentence of `ended` goes after what the rounds said so far; with no finer mesh made the result is not checked
/// (not "not settled": nothing was compared).
fn end_for_memory(
    verdict: &mut Option<String>,
    settled_flag: &mut Option<bool>,
    levels: &[(f64, Analysis, Setup)],
    ended: Ended,
) {
    let sentence = ended.sentence();
    *verdict = Some(match verdict.take() {
        Some(v) => format!("{v} {sentence}."),
        None => format!(
            "{sentence}. The result with {} elements is not checked by a finer mesh.",
            levels.last().map_or(0, |l| l.1.stats.elements)
        ),
    });
    if levels.len() == 1 {
        *settled_flag = None;
    }
}

/// `solve_settled` with the options: the time that the check has, and the result of an earlier check to go on from.
pub fn solve_settled_with(
    sf: &SetupFile,
    solid: &rolidium_kernel::Solid,
    size: f64,
    quick: bool,
    options: &SettleOptions,
    progress: &dyn Fn(&str),
    stop: &dyn Fn() -> bool,
) -> Result<Settled, String> {
    let started = std::time::Instant::now();
    // the guard of the memory of the window may end the analysis (R3-7): a cancel for the parts below, with an end of its own here
    let running = rolidium_fea::machine::Running::new();
    let stop: &dyn Fn() -> bool = &|| stop() || running.stopped_with().is_some();
    if options.resume.is_none() {
        check_body(solid)?;
    }
    if options.resume.is_none() && std::env::var_os("ROLIDIUM_NO_MEMORY_CHECK").is_none() {
        if let Ok(f) = forecast(solid, size) {
            // D181: "Calculate anyway" starts what is below the physical memory
            if f.too_big && !(options.anyway && f.anyway) {
                // kept as a refusal, so that the window says it in its language and offers the size that fits (and "Calculate anyway" when the machine has the memory at all)
                let _ = rolidium_fea::refusal::refuse(rolidium_fea::refusal::Refusal {
                    pattern: REFUSAL_PATTERN,
                    values: f.refusal_args(),
                    suggested_size: f.suggested_size,
                    memory: f.free_mb.map(|free| (f.estimate.memory_first_mb, free)),
                    anyway: f.anyway,
                    ..Default::default()
                });
                return Err(f.refusal());
            }
        }
    }
    let mut size = size;
    let mut tries = 0;
    let first = loop {
        if let Some(r) = &options.resume {
            // going on: the meshes that are there stay, the first mesh is not made again
            let (sz, a, s) = r
                .levels
                .first()
                .cloned()
                .ok_or("There is nothing to go on from")?;
            break (a, s, sz);
        }
        progress(&format!("mesh|{size:.2}"));
        // "Calculate anyway" holds for the first mesh only: the finer ones of the check must fit (D181)
        match rolidium_fea::machine::with_memory_anyway(options.anyway, || {
            solve_at(sf, solid, size, &[], stop)
        }) {
            Ok(r) => break (r.0, r.1, size),
            // a mesh that cannot be solved (slivers on a thin wall that the elements are too big for) is made again with smaller elements when the size was chosen by the program
            Err(e) if sf.size.is_none() && tries < 2 && e.contains("cannot be solved") => {
                tries += 1;
                size *= 0.6;
            }
            Err(e) => match running.stopped_with().filter(|_| e.contains("Cancelled")) {
                Some(free) => {
                    return Err(rolidium_fea::refusal::refuse(rolidium_fea::refusal::Refusal {
                        pattern: rolidium_fea::refusal::LOW_MEMORY,
                        values: vec![memory_text(f64::from(free))],
                        ..Default::default()
                    })
                    .to_string())
                }
                None => return Err(e),
            },
        }
    };
    let size = first.2;
    let mut levels: Vec<(f64, Analysis, Setup)> = match &options.resume {
        Some(r) => r.levels.clone(),
        None => vec![(size, first.0, first.1)],
    };
    let mut text = String::new();
    let mut settled_flag = None;
    // the time of the first mesh says how long a round takes: the check has five times as much (at least two minutes) unless the person set it
    let first_s = {
        let st = &levels[0].1.stats;
        st.mesh_s + st.assemble_s + st.solve_s + st.recover_s
    };
    let limit = options.limit_s.unwrap_or_else(|| (5.0 * first_s).max(120.0));
    let mut refine_out: Vec<[f64; 4]> = Vec::new();
    let mut ended = if quick { Ended::Quick } else { Ended::Rounds };
    let mut wasted_s = 0.0f64;
    // D179: the meshes do not depend on the material. The check was cut short when the safety was 30 or more (D134), so a strong material kept the first mesh and a weak one got
    // the finer ones: the same body gave another stress, another thinnest wall and another verdict of the singular places in steel and in a plastic. The rounds follow the
    // error of the stress only (the same in every material but for the Poisson ratio).
    if !quick {
        let mut verdict: Option<String> = None;
        // the places that are finer, from every round (a place that was finer stays so)
        let mut refine: Vec<[f64; 4]> = options
            .resume
            .as_ref()
            .map(|r| r.refine.clone())
            .unwrap_or_default();
        let done_rounds = levels.len() - 1;
        for round in (done_rounds + 1)..=(done_rounds + MAX_ROUNDS) {
            let last = &levels.last().unwrap().1;
            if last.refine_hint.is_empty() {
                verdict = Some(format!(
                    "The check was not made further: the error of the stress is small everywhere away from the singular places (round {round}). The result is SETTLED."
                ));
                settled_flag = Some(true);
                ended = Ended::NoHints;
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
                ended = Ended::Elements;
                break;
            }
            // the memory: the finer mesh must fit in what the machine has free now by the rule of the first one (D142, D181): the rounds end, the result of the meshes that are
            // there stays (it is no refusal)
            if std::env::var_os("ROLIDIUM_NO_MEMORY_CHECK").is_none() {
                if let Some(free) = rolidium_fea::machine::available_memory_mb() {
                    let need = rolidium_fea::machine::memory_mb(expected as usize);
                    if !rolidium_fea::machine::fits_in_memory(need, free) {
                        ended = Ended::Memory {
                            need_mb: with_reserve(need) as u32,
                            free_mb: free as u32,
                        };
                        end_for_memory(&mut verdict, &mut settled_flag, &levels, ended);
                        break;
                    }
                }
            }
            let last_s = {
                let st = &levels.last().unwrap().1.stats;
                st.mesh_s + st.assemble_s + st.solve_s + st.recover_s
            };
            if started.elapsed().as_secs_f64() + 1.5 * last_s > limit {
                verdict = Some(format!(
                    "The check with a finer mesh was not made: the time that it has ({limit:.0} s) would be used up (the last mesh took {last_s:.0} s). NOT SETTLED (not checked); \"Refine further\" goes on."
                ));
                settled_flag = Some(false);
                ended = Ended::Time;
                break;
            }
            progress(&format!(
                "round|{round}|{}|{}",
                done_rounds + MAX_ROUNDS,
                refine.len()
            ));
            let attempt = std::time::Instant::now();
            match solve_at(sf, solid, size, &refine, stop) {
                Ok((a2, s2)) => {
                    levels.push((size, a2, s2));
                    // the meshes of the earlier rounds stay for their numbers, not for the picture
                    let k = levels.len();
                    levels[k - 2].1.slim();
                    rolidium_fea::machine::release_memory();
                }
                // the memory ran out (R3-7): the result of the meshes that are there stays
                Err(e) if e.contains("Cancelled") && running.stopped_with().is_some() => {
                    wasted_s += attempt.elapsed().as_secs_f64();
                    ended = Ended::LowMemory {
                        free_mb: running.stopped_with().unwrap_or_default(),
                    };
                    end_for_memory(&mut verdict, &mut settled_flag, &levels, ended);
                    break;
                }
                Err(e) if e.contains("Cancelled") => return Err(e),
                // the real finer mesh did not fit (it had more nodes than the estimate said): the rounds end as above, the result stays
                Err(e) if rolidium_fea::refusal::refusal_for(&e).is_some_and(|r| r.memory.is_some()) => {
                    wasted_s += attempt.elapsed().as_secs_f64();
                    let (need, free) = rolidium_fea::refusal::refusal_for(&e)
                        .and_then(|r| r.memory)
                        .unwrap_or_default();
                    ended = Ended::Memory {
                        need_mb: with_reserve(need) as u32,
                        free_mb: free as u32,
                    };
                    end_for_memory(&mut verdict, &mut settled_flag, &levels, ended);
                    break;
                }
                Err(e) => {
                    wasted_s += attempt.elapsed().as_secs_f64();
                    verdict = Some(format!("The check with a finer mesh could not be made ({e}); the result is NOT SETTLED (not checked). Try another `size`."));
                    settled_flag = Some(false);
                    ended = Ended::Failed;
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
            let (p1, p2) = (levels[base].1.settle_stress, levels[n - 1].1.settle_stress);
            let (m1, m2) = (levels[base].1.max_displacement, levels[n - 1].1.max_displacement);
            let ds = (p2 - p1).abs() / p2.max(1e-12);
            let dm = (m2 - m1).abs() / m2.max(1e-12);
            // a stress that went the same way in the round before, by more than the last step may be here: it is still on its way (14.2, 14.7, 15.7, 16.3 MPa: the last step of 3.6 % is under the
            // limit, but the value has not arrived), and the result is not called settled
            let climbing = (0..base)
                .rev()
                .find(|i| levels[*i].1.stats.elements as f64 * 1.3 <= levels[base].1.stats.elements as f64)
                .is_some_and(|before| {
                    let d1 = p1 - levels[before].1.settle_stress;
                    let d2 = p2 - p1;
                    d1 * d2 > 0.0 && ds > SETTLED_CLIMB
                });
            if ds <= SETTLED_STRESS && dm <= SETTLED_MOVEMENT && climbing {
                settled_flag = Some(false);
                verdict = Some(format!(
                    "The result is NOT SETTLED: the mesh with {} elements and the one with {} differ by {:.1} % in the stress that can be believed and by {:.1} % in the largest movement, which is within the limits (5 % and 3 %), but the stress went the same way in the round before and the last step is above {:.0} %: it is still on its way. Refine further.",
                    levels[base].1.stats.elements,
                    levels[n - 1].1.stats.elements,
                    ds * 100.0,
                    dm * 100.0,
                    SETTLED_CLIMB * 100.0
                ));
                continue;
            }
            if ds <= SETTLED_STRESS && dm <= SETTLED_MOVEMENT {
                settled_flag = Some(true);
                ended = Ended::Agreed;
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
        refine_out = refine.clone();
        rolidium_fea::machine::release_memory();
        for (i, (sz, a, s)) in levels.iter().enumerate() {
            let st = &a.stats;
            text.push_str(&format!(
                "MESH {} mm{}: {} elements, stress {:.2} MPa at ({:.1}, {:.1}, {:.1}){}, largest movement {:.4} mm, {:.1} s\n",
                rolidium_fea::mm(*sz),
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
    let listed: f64 = levels
        .iter()
        .map(|l| l.1.stats.mesh_s + l.1.stats.assemble_s + l.1.stats.solve_s + l.1.stats.recover_s)
        .sum();
    let total_s = started.elapsed().as_secs_f64();
    text.push_str(&format!("ROUNDS: {}\n", ended.sentence()));
    text.push_str(&format!(
        "TIME: {total_s:.0} s in all: the {} meshes {listed:.0} s{}, the rest {:.0} s (the forecast, the surface of the body, the faces of the setup)\n",
        levels.len(),
        if wasted_s > 0.0 {
            format!(", a finer mesh that did not give a result {wasted_s:.0} s")
        } else {
            String::new()
        },
        (total_s - listed - wasted_s).max(0.0)
    ));
    Ok(Settled {
        total_s,
        wasted_s,
        ended,
        refine: if quick { Vec::new() } else { refine_out },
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

/// What the analysis that runs now (in a job of the MCP) is doing, for `job_status`.
static PROGRESS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn clear_progress() {
    if let Ok(mut g) = PROGRESS.lock() {
        g.clear();
    }
    CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
}

pub fn progress_now() -> String {
    PROGRESS.lock().map(|g| g.clone()).unwrap_or_default()
}

/// Asks the analysis of a job to stop (the kernel flag does not reach it).
pub fn request_analysis_cancel() {
    CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Takes a cancel back that came too late for the calculation it was meant for (the next one must not be stopped by it).
pub fn clear_analysis_cancel() {
    CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// A copy of the analysis of the last `analyze` (the finest mesh), for `render_view` with `result` (it stays: the window takes its own with `take_last_result`).
pub fn last_analysis() -> Option<Analysis> {
    LAST_RESULT.lock().ok().and_then(|g| {
        g.as_ref()
            .and_then(|l| l.settled.levels.last().map(|x| x.1.clone()))
    })
}

pub fn take_last_result() -> Option<LastResult> {
    LAST_RESULT.lock().ok().and_then(|mut g| g.take())
}

/// The part of `mcp_analyze` after the setup is known: the meshes, the settling, the text and the picture.
fn analyze_tail(
    sf: &SetupFile,
    solid: &rolidium_kernel::Solid,
    body_number: usize,
    body_name: &str,
    body_material: Option<&str>,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<(String, Option<Vec<u8>>), String> {
    let size = sf.size.map_or_else(|| default_size(solid), Ok)?;
    let quick = args.get("quick").and_then(|v| v.as_bool()).unwrap_or(false);
    let started = std::time::Instant::now();
    let options = SettleOptions {
        limit_s: args
            .get("check_seconds")
            .and_then(|v| v.as_f64())
            .filter(|v| *v > 0.0),
        resume: None,
        anyway: args.get("anyway").and_then(|v| v.as_bool()).unwrap_or(false),
    };
    let settled = solve_settled_with(
        sf,
        solid,
        size,
        quick,
        &options,
        &|m| {
            if let Ok(mut g) = PROGRESS.lock() {
                *g = progress_text(m, &|t, a| {
                    let mut out = String::new();
                    for (i, piece) in t.split("{}").enumerate() {
                        if i > 0 {
                            out.push_str(a.get(i - 1).map_or("", |s| s.as_str()));
                        }
                        out.push_str(piece);
                    }
                    out
                });
            }
        },
        &|| rolidium_kernel::cancel_requested() || CANCEL.load(std::sync::atomic::Ordering::SeqCst),
    )
    .map_err(|e| {
        // D181: a calculation that did not fit in the free memory but fits in the machine can be started anyway
        if rolidium_fea::refusal::refusal_for(&e).is_some_and(|r| r.anyway) {
            format!("{e}. It can be started anyway with `anyway` true: the machine may slow down much while other programs are moved to the swap, or the system may end the program")
        } else {
            e
        }
    })?;
    // the summary first: the verdict, the safety, the stress, the movement, the accuracy, the load at yield and at break, the material, the notes and the warning
    let mut text = match settled.levels.last() {
        Some((_, a, s)) => crate::summary::summary(
            a,
            s,
            settled.settled,
            crate::summary::last_change(&settled.levels),
            body_material,
        )
        .text(&crate::summary::english),
        None => String::new(),
    };
    text.push_str("DETAILS\n");
    if let Ok(f) = forecast(solid, size) {
        text.push_str(&format!(
            "Forecast before the start: {} (elements of {} mm; the machine has {} physical cores{})\n",
            f.text(),
            rolidium_fea::mm(size),
            rolidium_fea::machine::cores().0,
            f.free_mb.map_or(String::new(), |m| format!(
                " and {:.1} GB of free memory",
                m / 1024.0
            ))
        ));
        // D179: the real numbers of the first mesh next to the forecast (the forecast of a body with a thread was wrong by far)
        if let Some((_, a, _)) = settled.levels.first() {
            text.push_str(&first_mesh_line(a, &f));
        }
    }
    text.push_str(&settled.text);
    if let Ok(mut g) = LAST_RESULT.lock() {
        *g = Some(LastResult {
            body: body_number,
            settled: Settled {
                total_s: settled.total_s,
                wasted_s: settled.wasted_s,
                ended: settled.ended,
                refine: settled.refine.clone(),
                levels: settled.levels.clone(),
                text: settled.text.clone(),
                settled: settled.settled,
            },
            seconds: started.elapsed().as_secs_f64(),
        });
    }
    // the whole field of the result as a file (CSV or an unstructured grid), when it was asked for
    if let Some(path) = args.get("export_file").and_then(|v| v.as_str()) {
        if let Some(l) = settled.levels.last() {
            text.push_str(&crate::field_export::write(
                &l.1,
                Path::new(path),
                &format!("Rolidium {}: {body_name}", crate::report::program_version()),
            )?);
            text.push('\n');
        }
    }
    // the report as a file (a PDF or Markdown), when it was asked for
    if let Some(path) = args.get("report_file").and_then(|v| v.as_str()) {
        let (say, in_english) = crate::report::say_for(Path::new(path), &crate::summary::program_language);
        let pictures = settled
            .levels
            .last()
            .map(|l| crate::report::standard_pictures(&l.1, say))
            .unwrap_or_default();
        let report = crate::report::build(
            crate::report::Source {
                file: args.get("document_file").and_then(|v| v.as_str()).unwrap_or(""),
                body: body_name,
                program: &crate::report::program_version(),
                levels: &settled.levels,
                settled: settled.settled,
                settling: crate::report::settling_line(&settled.text),
                automatic_size: sf.size.is_none(),
                body_material,
                gauges: &sf.gauges,
                pictures,
                time: crate::report::now(),
            },
            say,
        )?;
        let written = crate::report::write(&report, Path::new(path), say)?;
        text.push_str(&format!(
            "REPORT: {}\n",
            written
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if in_english {
            text.push_str(crate::report::IN_ENGLISH);
            text.push('\n');
        }
    }
    let (size_best, best, setup_best) = settled.levels.into_iter().last().unwrap();
    text.push_str(&report_text(&best, &setup_best, body_name, size_best, None));
    text.push_str(&gauge_text(&best, &setup_best, &sf.gauges));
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
    if ["material", "fix", "force", "pressure", "span"]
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
        // (a material that the person gave the body: a body without one has nothing to differ from)
        let body_material = body.material.as_ref().map(|m| m.name.to_string());
        return analyze_tail(
            &sf,
            &body.solid,
            sf.body,
            &body.name,
            body_material.as_deref(),
            args,
        );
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
    // a face, or several: `faces:3,5,9-12` (the numbers of the faces), `like:<selector>` (the face and all the faces that are like it: the same plane normal, the same axis and radius); as the text of a setup file
    // `connected:` takes the faces of the same side only (the normal turns by less than 90 degrees from the first face); `same_side: false` takes both sides
    let same_side = args.get("same_side").and_then(|v| v.as_bool()).unwrap_or(true);
    let faces_of = |sel: &str| -> Result<String, String> {
        if let Some(list) = sel.strip_prefix("faces:") {
            Ok(format!("faces {list}"))
        } else if let Some(one) = sel.strip_prefix("like:") {
            Ok(format!("faces like face {}", face_of(one)?))
        } else if let Some(one) = sel.strip_prefix("connected:") {
            Ok(format!(
                "faces connected{} face {}",
                if same_side { "" } else { " all" },
                face_of(one)?
            ))
        } else {
            Ok(format!("face {}", face_of(sel)?))
        }
    };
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
            "fix {}{}",
            faces_of(sel)?,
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
        let normal = v.first() == Some(&"normal") && (v.len() == 3 || (v.len() == 4 && v[3] == "each"));
        let angles = v.first() == Some(&"angles") && (v.len() == 4 || (v.len() == 5 && v[4] == "each"));
        if !normal && !angles && v.len() != 3 && !(v.len() == 4 && v[3] == "each") {
            return Err(format!(
                "`force` items are `<face> fx fy fz` in newtons, or `<face> normal in|out N` (square to the faces: the mean normal weighted by the areas), or `<face> angles azimuth elevation N` (degrees), with `each` at the end when the force acts in full on every one of several faces (not '{it}')"
            ));
        }
        lines.push(format!("force {} {}", faces_of(sel)?, v.join(" ")));
    }
    for it in items("span") {
        // `<face> axis y elliptic fx fy fz`: the total force of a wing or a beam along the span
        let mut w = it.split_whitespace();
        let sel = w.next().ok_or("an item of `span` is empty")?;
        let rest: Vec<&str> = w.collect();
        if rest.first() != Some(&"axis") {
            return Err(format!("`span` items are `<face> axis x|y|z uniform|linear <tip/root>|elliptic|table <pos:value,...> fx fy fz` (not '{it}')"));
        }
        lines.push(format!("span {} {}", faces_of(sel)?, rest.join(" ")));
    }
    for it in items("gauges") {
        // `x y z [dx dy dz]`
        let v: Vec<&str> = it.split_whitespace().collect();
        match v.len() {
            3 => lines.push(format!("gauge {} {} {}", v[0], v[1], v[2])),
            6 => lines.push(format!("gauge {} {} {} dir {} {} {}", v[0], v[1], v[2], v[3], v[4], v[5])),
            _ => return Err(format!("`gauges` items are `x y z` or `x y z dx dy dz` (the direction in which the strain is read), not '{it}'")),
        }
    }
    for it in items("pressure") {
        let mut w = it.split_whitespace();
        let sel = w.next().ok_or("an item of `pressure` is empty")?;
        let p = w
            .next()
            .ok_or_else(|| format!("`pressure` items are `<face> MPa` (not '{it}')"))?;
        lines.push(format!("pressure {} {p}", faces_of(sel)?));
    }
    if let Some(p) = text_arg("print") {
        lines.push(format!("print {p}"));
    }
    if let Some(u) = text_arg("force_unit") {
        lines.push(format!("unit force {u}"));
    }
    if let Some(u) = text_arg("pressure_unit") {
        lines.push(format!("unit pressure {u}"));
    }
    let sf = parse_setup(&lines.join("\n"))?;
    if sf.supports.is_empty() {
        return Err("analyze needs `fix`: at least one face that is held (for example \"-z@0\"); without a support the part would fly away".into());
    }
    if sf.loads.is_empty() {
        return Err("analyze needs `force` or `pressure`: something that loads the part".into());
    }
    let body_material = body.material.as_ref().map(|m| m.name.to_string());
    analyze_tail(&sf, solid, body_n, &body.name, body_material.as_deref(), args)
}

/// Runs the analysis of the setup file; `base` is the folder that the paths of the file are counted from. Returns the text of the result and the analysis.
pub fn run_setup(
    setup_text: &str,
    model: Option<&Path>,
    base: &Path,
    runner: &mut Runner,
) -> Result<(String, Analysis), String> {
    run_setup_report(setup_text, model, base, runner, None)
}

/// The report of the meshes `levels` of a document as a file (`report::write`); returns the line that says where it is.
#[allow(clippy::too_many_arguments)]
fn write_report(
    path: &Path,
    document: &Path,
    body: &rolidium_doc::Body,
    levels: &[(f64, Analysis, Setup)],
    settled: Option<bool>,
    settling: &str,
    sf: &SetupFile,
) -> Result<String, String> {
    let (say, in_english) = crate::report::say_for(path, &crate::summary::program_language);
    let pictures = levels
        .last()
        .map(|l| crate::report::standard_pictures(&l.1, say))
        .unwrap_or_default();
    let body_material = body.material.as_ref().map(|m| m.name.to_string());
    let file = document
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let report = crate::report::build(
        crate::report::Source {
            file: &file,
            body: &body.name,
            program: &crate::report::program_version(),
            levels,
            settled,
            settling: crate::report::settling_line(settling),
            automatic_size: sf.size.is_none(),
            body_material: body_material.as_deref(),
            gauges: &sf.gauges,
            pictures,
            time: crate::report::now(),
        },
        say,
    )?;
    let written = crate::report::write(&report, path, say)?;
    Ok(format!(
        "REPORT: {}\n{}",
        written
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", "),
        if in_english {
            format!("{}\n", crate::report::IN_ENGLISH)
        } else {
            String::new()
        }
    ))
}

/// `run_setup`, and the report of the result written to `report` (a PDF, or Markdown with `.md`).
pub fn run_setup_report(
    setup_text: &str,
    model: Option<&Path>,
    base: &Path,
    runner: &mut Runner,
    report_path: Option<&Path>,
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
    let _ = (lo, hi);
    let size = match sf.size {
        Some(s) => s,
        None => automatic_size(&body.solid)?,
    };
    let (a, setup) = solve_at(&sf, &body.solid, size, &[], &rolidium_kernel::cancel_requested)?;
    let mut text = report(&a, &setup, &body.name, size);
    // R3-1: the line of the first mesh, as the window and the MCP say it
    if let Ok(f) = forecast(&body.solid, size) {
        text.push_str(&first_mesh_line(&a, &f));
    }
    if let Some((name, view, w, h)) = &sf.image {
        let rgba = stress_image(&a, view, *w, *h);
        let path = base.join(name);
        write_png(&path, &rgba, *w, *h)?;
        text.push_str(&format!("Picture of the von Mises stress on the deformed part (the movement is drawn larger than it is): {}\n", path.display()));
    }
    if let Some(path) = report_path {
        let levels = [(size, a.clone(), setup.clone())];
        text.push_str(&write_report(path, &model_path, body, &levels, None, "", &sf)?);
    }
    Ok((text, a))
}

const HELP: &str = "rolidium analyze - strength analysis of a body (a prototype; docs/SIMULATION.md)

USAGE:
    rolidium analyze <setup.txt>               the setup names the document (model file.rolidium)
    rolidium analyze <model.rolidium> <setup.txt>
    rolidium analyze <setup.txt> --report <file.pdf>   also write the report of the result (a PDF on A4 pages; a name with .md: Markdown
                                               with its pictures next to it), in the language of the program
    rolidium analyze <setup.txt> --export <file.vtk>   also write the whole field of the result: .csv (a row for every node: place,
                                               movement, stress) or .vtk (an unstructured grid of the elements with the same)
    rolidium analyze --materials               the table of the materials
    rolidium analyze --example                 a setup file to start from (a beam)

The setup file (lines; # starts a note): model, body, material, size, fix face, force face, pressure face, print, image. Units: mm, N, MPa.";

const EXAMPLE: &str = "# A cantilever beam: a box 100 x 10 x 10 mm (rolidium cli exec \"box 100 10 10\" --file beam.rolidium --save), held at one end, loaded at the other
model beam.rolidium
material steel S235
size 2.5
fix face near 0 5 5          # the end at x = 0
force face near 100 5 5 0 0 -100   # 100 N down on the end at x = 100
image beam-stress.png iso 1280 720
";

/// `rolidium analyze ...`; returns the exit code.
/// The setup with the check of the settling (`ROLIDIUM_SETTLE=1 rolidium-cli analyze setup.txt`): the meshes of the rounds and the report of the last.
fn run_setup_settled(
    setup_text: &str,
    model: Option<&Path>,
    base: &Path,
    runner: &mut Runner,
    report_path: Option<&Path>,
) -> Result<String, String> {
    let sf = parse_setup(setup_text)?;
    let path: PathBuf = match (&sf.model, model) {
        (_, Some(m)) => m.to_path_buf(),
        (Some(m), None) => base.join(m),
        (None, None) => return Err("The setup names no document".into()),
    };
    runner.open_file(&path).map_err(|e| e.to_string())?;
    let solid = runner.doc.bodies()[sf.body.max(1) - 1].solid.clone();
    let size = sf.size.map_or_else(|| default_size(&solid), Ok)?;
    let r = solve_settled(&sf, &solid, size, false, &|m| eprintln!("  ... {m}"), &|| false)?;
    let (sz, a, s) = r.levels.last().ok_or("no result")?;
    let mut t = r.text.clone();
    // R3-1: the line of the first mesh, as the window and the MCP say it
    if let (Some((_, first, _)), Ok(f)) = (r.levels.first(), forecast(&solid, size)) {
        t.push_str(&first_mesh_line(first, &f));
    }
    t.push_str(&report_with(a, s, "Body", *sz, r.settled));
    if let Some(p) = report_path {
        let body = &runner.doc.bodies()[sf.body.max(1) - 1];
        t.push_str(&write_report(p, &path, body, &r.levels, r.settled, &r.text, &sf)?);
    }
    Ok(t)
}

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
        Some(_) => {
            // `--report <file.pdf|file.md>`: the report of the result as a file
            let mut args = args;
            let report = match args.iter().position(|a| a == "--report") {
                Some(i) if i + 1 < args.len() => {
                    let p = PathBuf::from(args.remove(i + 1));
                    args.remove(i);
                    Some(p)
                }
                Some(_) => {
                    eprintln!("--report needs the name of the file (a PDF, or Markdown with .md)");
                    return 2;
                }
                None => None,
            };
            // `--export <file.csv|file.vtk>`: the whole field of the result as a file
            let export = match args.iter().position(|a| a == "--export") {
                Some(i) if i + 1 < args.len() => {
                    let p = PathBuf::from(args.remove(i + 1));
                    args.remove(i);
                    Some(p)
                }
                Some(_) => {
                    eprintln!("--export needs the name of the file (.csv: a row for every node; .vtk: an unstructured grid)");
                    return 2;
                }
                None => None,
            };
            let Some(first) = args.first().cloned() else {
                println!("{HELP}");
                return 2;
            };
            let first = first.as_str();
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
            if std::env::var_os("ROLIDIUM_SETTLE").is_some() {
                return match run_setup_settled(&text, model.as_deref(), &base, &mut runner, report.as_deref())
                {
                    Ok(t) => {
                        print!("{t}");
                        0
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        1
                    }
                };
            }
            match run_setup_report(&text, model.as_deref(), &base, &mut runner, report.as_deref()).and_then(
                |(mut t, a)| {
                    if let Some(p) = &export {
                        t.push_str(&crate::field_export::write(
                            &a,
                            p,
                            &format!(
                                "Rolidium {}: {}",
                                crate::report::program_version(),
                                setup_path.display()
                            ),
                        )?);
                        t.push('\n');
                    }
                    Ok((t, a))
                },
            ) {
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

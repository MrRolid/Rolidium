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
        .mesh((size * 0.05).max(0.005), 0.15)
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
        (0.05 * diag / a.max_displacement).min(1000.0)
    } else {
        1.0
    };
    let max = a.max_von_mises.max(1e-12);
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
                colors.push(colormap(a.von_mises[n as usize] / max));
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
            high: format!("{:.1}", a.max_von_mises),
        }),
        ..Default::default()
    };
    crate::soft::render(&scene, &camera, w as usize, h as usize)
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) -> Result<(), String> {
    let img = rolidium_render::encode_png(rgba, w, h).map_err(|e| e.to_string())?;
    std::fs::write(path, img).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The text of the result.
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
    let _ = writeln!(
        t,
        "Smallest safety factor (yield / largest stress): {:.2}",
        a.safety
    );
    if let Some(sz) = a.safety_across_layers {
        let _ = writeln!(
            t,
            "Across the layers of printing (strength {}% of the strength along them): safety factor {:.2}",
            (setup.print.as_ref().unwrap().factor * 100.0).round(),
            sz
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
    let _ = writeln!(t, "Note: near a support and at a sharp inner corner the stress of the calculation is larger than the real one (it grows without limit where the corner is sharp); look at a few elements away.");
    for w in &a.warnings {
        let _ = writeln!(t, "Warning: {w}");
    }
    t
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
    let surface = surface_of(&body.solid, size)?;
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
                let face = resolve_face(&surface, &index, f);
                match k {
                    LoadKind::Force(v) => Load::Force { face, force: *v },
                    LoadKind::Pressure(p) => Load::Pressure { face, pressure: *p },
                }
            })
            .collect(),
        print: sf.print.clone(),
    };
    let stop = || rolidium_kernel::cancel_requested();
    let a = analyze(&surface, &setup, &stop).map_err(|e| e.to_string())?;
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

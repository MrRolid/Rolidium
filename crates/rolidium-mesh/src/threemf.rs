// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! 3MF files (geometry only): a zip with the model as XML. Every object of the build becomes one mesh (with the transforms of the build and of the
//! components applied and the unit of the file converted to millimetres). Colours, materials and print settings are ignored.

use crate::TriMesh;
use std::collections::HashMap;
use std::io::Read;

/// A mesh read from a 3MF file: the name of the object and its triangles in millimetres.
pub struct Part {
    pub name: String,
    pub mesh: TriMesh,
    /// The colour of the object (a `basematerials` entry that the object points to), 0 to 255.
    pub color: Option<[u8; 3]>,
    /// The colour of each triangle that has one of its own (a `pid` and `p1` on the triangle); empty when no triangle has.
    pub triangle_colors: Vec<Option<[u8; 3]>>,
}

/// A transform of the 3MF kind: 12 numbers, a 3 x 4 matrix of rows (the points are rows, so the translation is the last row).
type Tr = [f64; 12];
const IDENTITY: Tr = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

fn parse_transform(text: Option<&str>) -> Result<Tr, String> {
    let Some(t) = text else { return Ok(IDENTITY) };
    let v: Vec<f64> = t
        .split_whitespace()
        .map(|x| {
            x.parse::<f64>()
                .map_err(|_| format!("a transform has a bad number: {x}"))
        })
        .collect::<Result<_, _>>()?;
    if v.len() != 12 || v.iter().any(|x| !x.is_finite()) {
        return Err("a transform of the file does not have 12 numbers".into());
    }
    Ok([
        v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10], v[11],
    ])
}

/// `a` first, then `b` (a point is a row: `p * A + ta`, then `* B + tb`).
fn then(a: &Tr, b: &Tr) -> Tr {
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    for j in 0..3 {
        r[9 + j] = (0..3).map(|k| a[9 + k] * b[k * 3 + j]).sum::<f64>() + b[9 + j];
    }
    r
}

fn apply(t: &Tr, p: [f64; 3]) -> [f64; 3] {
    [
        p[0] * t[0] + p[1] * t[3] + p[2] * t[6] + t[9],
        p[0] * t[1] + p[1] * t[4] + p[2] * t[7] + t[10],
        p[0] * t[2] + p[1] * t[5] + p[2] * t[8] + t[11],
    ]
}

/// Millimetres per unit of the file (`unit` of the model; millimetre when it is not there).
fn unit_factor(unit: Option<&str>) -> Result<f64, String> {
    Ok(match unit.unwrap_or("millimeter") {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        other => return Err(format!("the unit of the file ({other}) is not known")),
    })
}

/// `#RRGGBB` or `#RRGGBBAA` as three bytes.
fn parse_color(text: &str) -> Option<[u8; 3]> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 && t.len() != 8 {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

struct Model {
    factor: f64,
    /// object id -> (name, kind)
    objects: HashMap<String, Object>,
    build: Vec<(String, Tr)>,
}

enum Object {
    Mesh {
        name: String,
        positions: Vec<[f64; 3]>,
        triangles: Vec<[u32; 3]>,
        color: Option<[u8; 3]>,
        triangle_colors: Vec<Option<[u8; 3]>>,
    },
    Components {
        name: String,
        /// (model path or empty for this file, object id, transform)
        parts: Vec<(String, String, Tr)>,
    },
}

fn attr<'a>(n: &roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

fn read_model(xml: &str) -> Result<Model, String> {
    let doc =
        roxmltree::Document::parse(xml).map_err(|e| format!("the model of the file cannot be read ({e})"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "model" {
        return Err("the model of the file is not a 3MF model".into());
    }
    let factor = unit_factor(attr(&root, "unit"))?;
    let mut objects = HashMap::new();
    let mut build = Vec::new();
    // the colours of the file: `basematerials` (id -> the colours of its entries) and the colour groups of the materials extension
    let mut palettes: HashMap<String, Vec<Option<[u8; 3]>>> = HashMap::new();
    for res in root.children().filter(|n| n.has_tag_name("resources")) {
        for g in res
            .children()
            .filter(|n| n.has_tag_name("basematerials") || n.has_tag_name("colorgroup"))
        {
            let Some(id) = attr(&g, "id") else { continue };
            let list = g
                .children()
                .filter(|n| n.has_tag_name("base") || n.has_tag_name("color"))
                .map(|b| {
                    attr(&b, "displaycolor")
                        .or(attr(&b, "color"))
                        .and_then(parse_color)
                })
                .collect();
            palettes.insert(id.to_string(), list);
        }
    }
    for res in root.children().filter(|n| n.has_tag_name("resources")) {
        for o in res.children().filter(|n| n.has_tag_name("object")) {
            let Some(id) = attr(&o, "id") else { continue };
            let name = attr(&o, "name").unwrap_or("").to_string();
            if let Some(m) = o.children().find(|n| n.has_tag_name("mesh")) {
                let mut positions = Vec::new();
                if let Some(vs) = m.children().find(|n| n.has_tag_name("vertices")) {
                    for v in vs.children().filter(|n| n.has_tag_name("vertex")) {
                        let c = |k: &str| -> Result<f64, String> {
                            attr(&v, k)
                                .and_then(|t| t.parse::<f64>().ok())
                                .filter(|x| x.is_finite())
                                .ok_or_else(|| "a vertex of the file has a bad number".to_string())
                        };
                        positions.push([c("x")?, c("y")?, c("z")?]);
                    }
                }
                let pick = |pid: Option<&str>, idx: Option<&str>| -> Option<[u8; 3]> {
                    palettes
                        .get(pid?)?
                        .get(idx?.parse::<usize>().ok()?)
                        .copied()
                        .flatten()
                };
                let color = pick(attr(&o, "pid"), attr(&o, "pindex"));
                let mut triangle_colors: Vec<Option<[u8; 3]>> = Vec::new();
                let mut triangles = Vec::new();
                if let Some(ts) = m.children().find(|n| n.has_tag_name("triangles")) {
                    for t in ts.children().filter(|n| n.has_tag_name("triangle")) {
                        let c = |k: &str| -> Result<u32, String> {
                            attr(&t, k)
                                .and_then(|x| x.parse::<u32>().ok())
                                .filter(|i| (*i as usize) < positions.len())
                                .ok_or_else(|| {
                                    "a triangle of the file points to a vertex that is not there".to_string()
                                })
                        };
                        triangles.push([c("v1")?, c("v2")?, c("v3")?]);
                        triangle_colors.push(pick(attr(&t, "pid"), attr(&t, "p1")));
                    }
                }
                objects.insert(
                    id.to_string(),
                    Object::Mesh {
                        name,
                        positions,
                        triangles,
                        color,
                        triangle_colors,
                    },
                );
            } else if let Some(cs) = o.children().find(|n| n.has_tag_name("components")) {
                let mut parts = Vec::new();
                for c in cs.children().filter(|n| n.has_tag_name("component")) {
                    let Some(oid) = attr(&c, "objectid") else { continue };
                    parts.push((
                        attr(&c, "path").unwrap_or("").trim_start_matches('/').to_string(),
                        oid.to_string(),
                        parse_transform(attr(&c, "transform"))?,
                    ));
                }
                objects.insert(id.to_string(), Object::Components { name, parts });
            }
        }
    }
    for b in root.children().filter(|n| n.has_tag_name("build")) {
        for i in b.children().filter(|n| n.has_tag_name("item")) {
            if let Some(oid) = attr(&i, "objectid") {
                build.push((oid.to_string(), parse_transform(attr(&i, "transform"))?));
            }
        }
    }
    Ok(Model {
        factor,
        objects,
        build,
    })
}

fn read_part(zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Result<String, String> {
    let mut f = zip
        .by_name(name)
        .map_err(|_| format!("the file has no part named {name}"))?;
    let mut s = String::new();
    f.read_to_string(&mut s)
        .map_err(|e| format!("the part {name} of the file cannot be read ({e})"))?;
    Ok(s)
}

/// The parts of a 3MF file.
pub fn parse(bytes: &[u8]) -> Result<Vec<Part>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "The file is not a 3MF file (it is not a zip)".to_string())?;
    // the model: named by the relationships of the package, else the usual place
    let mut model_path = "3D/3dmodel.model".to_string();
    if let Ok(rels) = read_part(&mut zip, "_rels/.rels") {
        if let Ok(doc) = roxmltree::Document::parse(&rels) {
            for r in doc.descendants().filter(|n| n.has_tag_name("Relationship")) {
                if attr(&r, "Type").is_some_and(|t| t.ends_with("/3dmodel")) {
                    if let Some(t) = attr(&r, "Target") {
                        model_path = t.trim_start_matches('/').to_string();
                        break;
                    }
                }
            }
        }
    }
    let main_xml = read_part(&mut zip, &model_path)
        .map_err(|_| "The file is not a 3MF file (there is no 3D model in it)".to_string())?;
    let main = read_model(&main_xml)?;
    let mut others: HashMap<String, Model> = HashMap::new();
    let mut parts = Vec::new();
    let items: Vec<(String, Tr)> = if main.build.is_empty() {
        // no build section: every object that is not a part of another is taken
        main.objects.keys().map(|k| (k.clone(), IDENTITY)).collect()
    } else {
        main.build.clone()
    };
    for (n, (oid, t0)) in items.iter().enumerate() {
        let mut positions: Vec<[f64; 3]> = Vec::new();
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let mut name = String::new();
        let mut color: Option<[u8; 3]> = None;
        let mut tri_colors: Vec<Option<[u8; 3]>> = Vec::new();
        // an explicit stack: (model path, object id, transform so far)
        let mut stack: Vec<(String, String, Tr, u32)> = vec![(String::new(), oid.clone(), *t0, 0)];
        while let Some((path, id, t, depth)) = stack.pop() {
            if depth > 16 {
                return Err("the components of the file are nested too deeply".into());
            }
            if !path.is_empty() && !others.contains_key(&path) {
                let xml = read_part(&mut zip, &path)?;
                others.insert(path.clone(), read_model(&xml)?);
            }
            let model = if path.is_empty() { &main } else { &others[&path] };
            let Some(obj) = model.objects.get(&id) else {
                return Err(format!("the file refers to an object ({id}) that is not in it"));
            };
            match obj {
                Object::Mesh {
                    name: nm,
                    positions: ps,
                    triangles: ts,
                    color: col,
                    triangle_colors: tcs,
                } => {
                    if name.is_empty() {
                        name = nm.clone();
                    }
                    if color.is_none() {
                        color = *col;
                    }
                    tri_colors.extend(tcs.iter().copied());
                    let base = positions.len() as u32;
                    positions.extend(ps.iter().map(|p| {
                        let q = apply(&t, *p);
                        [q[0] * model.factor, q[1] * model.factor, q[2] * model.factor]
                    }));
                    triangles.extend(ts.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
                }
                Object::Components { name: nm, parts: cs } => {
                    if name.is_empty() {
                        name = nm.clone();
                    }
                    for (p, cid, ct) in cs {
                        // the component's own transform first, then the one of what holds it
                        let total = then(ct, &t);
                        stack.push((
                            if p.is_empty() { path.clone() } else { p.clone() },
                            cid.clone(),
                            total,
                            depth + 1,
                        ));
                    }
                }
            }
        }
        if triangles.is_empty() {
            continue;
        }
        let mut mesh = TriMesh {
            positions: positions
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
                .collect(),
            triangles,
        };
        // a unit that turns the part inside out (a mirroring transform) is mended by turning the triangles
        if mesh.signed_volume() < 0.0 {
            for t in &mut mesh.triangles {
                t.swap(1, 2);
            }
        }
        // the triangles of a part that was joined from several meshes keep their colours in the same order
        if !tri_colors.iter().any(|c| c.is_some()) || tri_colors.len() != mesh.triangles.len() {
            tri_colors.clear();
        }
        parts.push(Part {
            name: if name.is_empty() {
                format!("Part {}", n + 1)
            } else {
                name
            },
            mesh,
            color,
            triangle_colors: tri_colors,
        });
    }
    if parts.is_empty() {
        return Err("The file has no triangles".into());
    }
    Ok(parts)
}

/// One body for a 3MF file (see [`write`]).
pub struct OutPart<'a> {
    pub name: &'a str,
    pub positions: &'a [[f32; 3]],
    pub triangles: &'a [[u32; 3]],
    /// The colour of the body, 0 to 255.
    pub color: [u8; 3],
    /// The colour of a triangle that has one of its own (a face with a colour of its own); empty or as long as `triangles`.
    pub triangle_colors: &'a [Option<[u8; 3]>],
}

fn xml_escape(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c if c.is_control() => " ".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn number(x: f32) -> String {
    let t = format!("{:.5}", x as f64);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0".to_string()
    } else {
        t.to_string()
    }
}

/// A 3MF file (the core specification of the 3MF Consortium, version 1.2): every part is an object of the model in millimetres, with its triangles (the vertices that lie at the same place are
/// joined, so that every object is one closed shell and not a heap of loose triangles), its colour as an entry of `basematerials`, and a colour of its own for a triangle where there is one
/// (`pid` and `p1` of the triangle: the faces of a body that have a colour of their own). A slicer shows the colours and gives them to the filaments of a multicolour print.
pub fn write(parts: &[OutPart]) -> Result<Vec<u8>, String> {
    use std::io::Write;
    if parts.is_empty() {
        return Err("there is nothing to write".into());
    }
    // the palette: the colours of the parts and of the triangles, each once
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let index_of = |c: [u8; 3], palette: &mut Vec<[u8; 3]>| -> usize {
        palette.iter().position(|x| *x == c).unwrap_or_else(|| {
            palette.push(c);
            palette.len() - 1
        })
    };
    let mut objects = String::new();
    let mut build = String::new();
    for (k, part) in parts.iter().enumerate() {
        let id = k + 2;
        let object_color = index_of(part.color, &mut palette);
        // join the vertices at the same place (0.1 micrometre)
        let mut at: HashMap<[i64; 3], u32> = HashMap::new();
        let mut vertices: Vec<[f32; 3]> = Vec::new();
        let mut map: Vec<u32> = Vec::with_capacity(part.positions.len());
        for p in part.positions {
            let key = [
                (p[0] as f64 * 1e4).round() as i64,
                (p[1] as f64 * 1e4).round() as i64,
                (p[2] as f64 * 1e4).round() as i64,
            ];
            let i = *at.entry(key).or_insert_with(|| {
                vertices.push(*p);
                (vertices.len() - 1) as u32
            });
            map.push(i);
        }
        objects.push_str(&format!(
            "  <object id=\"{id}\" type=\"model\" name=\"{}\" pid=\"1\" pindex=\"{object_color}\">\n   <mesh>\n    <vertices>\n",
            xml_escape(part.name)
        ));
        for v in &vertices {
            objects.push_str(&format!(
                "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
                number(v[0]),
                number(v[1]),
                number(v[2])
            ));
        }
        objects.push_str("    </vertices>\n    <triangles>\n");
        for (t, tri) in part.triangles.iter().enumerate() {
            let (a, b, tri_c) = (map[tri[0] as usize], map[tri[1] as usize], map[tri[2] as usize]);
            if a == b || b == tri_c || a == tri_c {
                continue;
            }
            let own = part
                .triangle_colors
                .get(t)
                .copied()
                .flatten()
                .filter(|c| *c != part.color);
            match own {
                Some(col) => {
                    let p = index_of(col, &mut palette);
                    objects.push_str(&format!(
                        "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{v3}\" pid=\"1\" p1=\"{p}\"/>\n",
                        v3 = tri_c
                    ));
                }
                None => objects.push_str(&format!(
                    "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{tri_c}\"/>\n"
                )),
            }
        }
        objects.push_str("    </triangles>\n   </mesh>\n  </object>\n");
        build.push_str(&format!("  <item objectid=\"{id}\"/>\n"));
    }
    let mut model = String::new();
    model.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    model.push_str("<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n");
    model.push_str(
        " <metadata name=\"Application\">Rolidium</metadata>\n <resources>\n  <basematerials id=\"1\">\n",
    );
    for (i, c) in palette.iter().enumerate() {
        model.push_str(&format!(
            "   <base name=\"Colour {}\" displaycolor=\"#{:02X}{:02X}{:02X}\"/>\n",
            i + 1,
            c[0],
            c[1],
            c[2]
        ));
    }
    model.push_str("  </basematerials>\n");
    model.push_str(&objects);
    model.push_str(" </resources>\n <build>\n");
    model.push_str(&build);
    model.push_str(" </build>\n</model>\n");
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n</Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\n</Relationships>\n";
    let mut out = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
        let opt =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in [
            ("[Content_Types].xml", types),
            ("_rels/.rels", rels),
            ("3D/3dmodel.model", model.as_str()),
        ] {
            z.start_file(name, opt).map_err(|e| e.to_string())?;
            z.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod write_tests {
    use super::*;

    #[test]
    fn two_cubes_with_a_coloured_face_are_written_and_read_again() {
        // a cube from 12 triangles with 24 vertices (every face has its own, as the mesh of a solid does)
        let cube = |x0: f32| -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
            let mut p = Vec::new();
            let mut t = Vec::new();
            let faces: [[[f32; 3]; 4]; 6] = [
                [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]],
                [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
                [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
                [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
                [[1., 1., 0.], [0., 1., 0.], [0., 1., 1.], [1., 1., 1.]],
                [[0., 1., 0.], [0., 0., 0.], [0., 0., 1.], [0., 1., 1.]],
            ];
            for f in faces {
                let b = p.len() as u32;
                for v in f {
                    p.push([v[0] * 10.0 + x0, v[1] * 10.0, v[2] * 10.0]);
                }
                t.push([b, b + 1, b + 2]);
                t.push([b, b + 2, b + 3]);
            }
            (p, t)
        };
        let (p1, t1) = cube(0.0);
        let (p2, t2) = cube(20.0);
        // the top of the first cube (triangles 2 and 3) is red
        let mut own: Vec<Option<[u8; 3]>> = vec![None; 12];
        own[2] = Some([255, 0, 0]);
        own[3] = Some([255, 0, 0]);
        let bytes = write(&[
            OutPart {
                name: "A & B",
                positions: &p1,
                triangles: &t1,
                color: [10, 120, 200],
                triangle_colors: &own,
            },
            OutPart {
                name: "Second",
                positions: &p2,
                triangles: &t2,
                color: [0, 200, 0],
                triangle_colors: &[],
            },
        ])
        .unwrap();
        let back = parse(&bytes).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "A & B");
        assert_eq!(back[0].color, Some([10, 120, 200]));
        assert_eq!(back[1].color, Some([0, 200, 0]));
        assert_eq!(
            back[0].mesh.positions.len(),
            8,
            "the vertices at the same place are joined"
        );
        assert_eq!(back[0].mesh.triangles.len(), 12);
        let red = back[0]
            .triangle_colors
            .iter()
            .filter(|c| **c == Some([255, 0, 0]))
            .count();
        assert_eq!(red, 2, "the two triangles of the coloured face");
        assert!(
            (back[0].mesh.signed_volume() - 1000.0).abs() < 1e-3,
            "{}",
            back[0].mesh.signed_volume()
        );
        assert!(back[1].triangle_colors.is_empty());
    }
}

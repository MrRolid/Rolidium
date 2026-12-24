// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#![forbid(unsafe_code)]
//! Scenario runner behind `rolidium-cli`. A scenario is a text file with one command per line
//! (`#` starts a comment):
//!
//! ```text
//! box 40 30 20            # new box from the origin
//! pull top 10 [add|cut]   # pull a face: top|bottom|left|right|front|back|#<index>; add/cut force the direction
//! round 5 near x y z      # round the edge of body 1 that passes closest to the point (chamfer: same, "chamfer")
//! chamfer 5 near x y z angle 30 [flip]   # chamfer with a distance and an angle
//! combine merge|cut|intersect <target> <tool>... [keep]   # bodies are numbered from 1 in the order of `info`
//! fill edges <id>... | fill near x y z   # closed flat loop of edges -> region 0 of a new sketch (pull it with pull-region)
//! join-ends <max_gap> [lines <n>...] | curves   # connect free ends closer than the gap (tiny gaps are welded)
//! features                # list the rounds and chamfers (index, kind, size)
//! edit-feature <i> <size> # change the size of round/chamfer <i>; size 0 brings the sharp edge back
//! undo | redo
//! info                    # print bodies, volume, face count
//! export-stl out.stl [--deviation <mm>] [--angle <deg>] [--ascii]   (defaults: 0.02 mm, 10 deg, binary; all bodies, or `body N`)
//! export-step out.step   (all bodies, or `body N`)
//! move <dx> <dy> <dz> [copy]   # move body 1; rotate <x|y|z> <degrees> [copy] turns it about its centre
//! revolve <region> <x|y|z> <degrees> [add|cut]   # revolve a region of the current sketch about a world axis
//! save [file.rolidium]    # write the document (to the file it was opened from, or the given one)
//! open file.rolidium      # replace the document with a saved one
//! import-step in.step     # add the solids of a STEP file as bodies (invalid ones are reported and skipped)
//! render out.png [width height] [iso|top|front|right|back|left]
//!
//! sketch xy | sketch <face selector>   choose where the next shapes are drawn (base plane or a face of body 1)
//! line x1 y1 x2 y2 | rect x1 y1 x2 y2 | circle cx cy diameter   draw in the current sketch (sketch units: mm)
//! sketch xy|xz|yz [offset]   (the plane can be moved along its normal)
//! curve [radius R] x y z x y z ...   a 3D line through points (a radius rounds the corners)
//! helix radius R pitch P (turns N | height H) [left] [start deg] [cone deg] [at x y z] [axis x y z]   a helix curve
//! curves                   list the curves
//! sweep <region> (curve N | chain S E) [auto|new|add|cut] [rounded]   sweep a region of the current sketch along a path
//! measure <element> <element>   element: point x y z | face <top|left|…|#N> | edge #N; distance, x/y/z parts, angle, axes
//! material <steel|aluminium|brass|copper|PLA|PETG|ABS|g/cm3>   material of the first body
//! mass                     mass of every body from its volume and material
//! loft ruled|smooth [add|cut]   join region 0 of every sketch, in creation order, into a solid
//! arc x1 y1 xm ym x2 y2   (from, a point on the arc, to)
//! regions                  list the closed regions of the current sketch (index, area, holes)
//! pull-region <index> <distance> [add|cut]   pull a region (positive adds / creates, negative cuts)
//! ```

use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
use rolidium_doc::{BodyId, Command, DocError, Document, PullMode, SketchId, SketchTarget};
use rolidium_kernel::{DVec3, FaceId, FaceKind, Solid};
use rolidium_render::{BodyDraw, Camera, Frame, Renderer, StandardView};
use std::io::Write;
use std::path::{Path, PathBuf};

pub mod analyze;
pub mod bench;
pub mod bench_analysis;
pub mod describe;
pub mod entry;
mod links_cmd;
pub mod live;
mod scene_cmd;
pub use scene_cmd::parse_color;
pub mod bodytools_cmd;
pub mod check_cmd;
pub mod curves_cmd;
pub mod field_export;
pub mod figures;
pub mod hole_cmd;
pub mod loft_cmd;
pub mod mcp;
pub mod mesh_cmd;
pub mod numbers;
pub mod phases;
pub mod picture_text;
pub mod regions;
pub mod report;
pub mod shapes_cmd;
pub mod skin_cmd;
pub mod soft;
pub mod spec;
pub mod spline_cmd;
pub mod stl_scale;
pub mod summary;
pub mod verdict;
pub mod verify;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("line {line}: {msg}")]
    Script { line: usize, msg: String },
    #[error("{0}")]
    Other(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub struct Runner {
    pub doc: Document,
    /// D178: the words `align` and `delete-swallowed` of the line (pull-region, combine): shapes that nearly lie on round faces are aligned and the operation made;
    /// the bodies a cut takes whole are deleted in the same step.
    align: bool,
    delete_swallowed: bool,
    /// `repair` in a line of a pull or a merge: faces that nearly coincide are repaired and the operation made again when it fails on them (R3-2).
    repair: bool,
    /// The X-ray view and the section of the next `render` (see the words of the command).
    render_xray: bool,
    render_clip: Option<[f32; 4]>,
    gpu: Option<(
        rolidium_render::wgpu::Device,
        rolidium_render::wgpu::Queue,
        Renderer,
        String,
    )>,
    pub log: Vec<String>,
    plane: Option<(PlaneDef, Option<BodyId>)>,
    sketch: Option<SketchId>,
    /// The file the document was opened from or last saved to.
    pub file: Option<PathBuf>,
    /// No printing (the times table runs scripts silently).
    pub quiet: bool,
    /// `body N` of the line being run: the body (1-based) the command works on instead of the first one.
    target_body: Option<usize>,
    /// `bodies N M ...` of the line being run: the bodies a bulk command works on (the first of them is `target_body`).
    target_bodies: Vec<usize>,
    /// Triangle meshes (STL) next to the document.
    pub meshes: Vec<mesh_cmd::MeshBody>,
    /// The lines of the commands of the live window (camera, caption...) that were run without a window.
    pub view_log: Vec<String>,
    /// The labels of the regions of the sketches (they stay with a region when others are used up).
    pub region_labels: regions::RegionLabels,
    /// The MCP server (not the scripts of the command line, whose demos count on the numbers going down): regions keep their labels.
    pub stable_regions: bool,
    /// The stable numbers of the bodies and links (only used when `stable_regions` is on, D99).
    pub numbers: numbers::Numbers,
    /// The results of the last check of collisions (a repeated check measures only the pairs of bodies that changed).
    pub(crate) collision_cache: std::sync::Mutex<check_cmd::CollisionCache>,
}

impl Default for Runner {
    fn default() -> Self {
        Self::new()
    }
}

/// A copy of the document with only the bodies `keep` (the others, and the links that made them, are taken away; sketches and curves stay): what `save_document` writes for a
/// list of bodies.
pub fn document_with_only(doc: &Document, keep: &[BodyId]) -> Result<Document, String> {
    let mut d = doc.clone();
    let others: Vec<BodyId> = d
        .bodies()
        .iter()
        .map(|b| b.id)
        .filter(|id| !keep.contains(id))
        .collect();
    let links: Vec<_> = d
        .state()
        .links
        .iter()
        .filter(|l| l.results.iter().any(|r| others.contains(r)))
        .map(|l| l.id)
        .collect();
    for l in links {
        let _ = d.apply(Command::Unlink { link: l });
    }
    for id in others {
        if d.body(id).is_some() {
            d.apply(Command::DeleteBody { body: id })
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(d)
}

/// The direction of a face selector word: `top`, `+z` ... and the unit vector.
fn selector_direction(word: &str) -> Option<DVec3> {
    Some(match word {
        "top" | "+z" => DVec3::Z,
        "bottom" | "-z" => -DVec3::Z,
        "right" | "+x" => DVec3::X,
        "left" | "-x" => -DVec3::X,
        "back" | "+y" => DVec3::Y,
        "front" | "-y" => -DVec3::Y,
        _ => return None,
    })
}

/// The middle of the box around the outline of a face (for choosing a face and for the lists in messages).
fn face_centre(solid: &Solid, face: FaceId, fallback: DVec3) -> DVec3 {
    let Ok(loops) = solid.face_outline(face, 1.0) else {
        return fallback;
    };
    let Some(outer) = loops.first().filter(|l| !l.is_empty()) else {
        return fallback;
    };
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for p in outer {
        let p = p.as_dvec3();
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo + hi) * 0.5
}

/// A normal as a short text: `+z` for an axis, else the three components.
fn normal_text(n: DVec3) -> String {
    for (name, d) in [
        ("+x", DVec3::X),
        ("-x", -DVec3::X),
        ("+y", DVec3::Y),
        ("-y", -DVec3::Y),
        ("+z", DVec3::Z),
        ("-z", -DVec3::Z),
    ] {
        if n.dot(d) > 0.9999 {
            return name.to_string();
        }
    }
    format!("({:.2}, {:.2}, {:.2})", n.x, n.y, n.z)
}

/// The point where the axis of the flat face meets it (D175): on the axis of a cylindrical or conical face of the body that shares an edge with it and stands square to
/// it (the centre of a round end), else the centre of the area of its outline.
fn face_axis_point(solid: &Solid, face: FaceId, origin: DVec3, n: DVec3) -> DVec3 {
    let on_face = |q: DVec3| q - n * (q - origin).dot(n);
    let mine = solid.face_edges(face).unwrap_or_default();
    for f in solid.faces().filter(|f| *f != face) {
        let Ok(i) = solid.face_info(f) else { continue };
        if !matches!(i.kind, FaceKind::Cylinder | FaceKind::Cone)
            || i.normal.normalize().dot(n).abs() < 1.0 - 1e-9
        {
            continue;
        }
        if solid
            .face_edges(f)
            .unwrap_or_default()
            .iter()
            .any(|e| mine.contains(e))
        {
            return on_face(i.origin);
        }
    }
    let loops = solid.face_outline(face, 0.01).unwrap_or_default();
    let Some(outer) = loops.iter().max_by_key(|l| l.len()) else {
        return origin;
    };
    let pts: Vec<DVec3> = outer.iter().map(|p| p.as_dvec3()).collect();
    let (mut area, mut c) = (0.0, DVec3::ZERO);
    for k in 0..pts.len() {
        let (a, b) = (pts[k] - pts[0], pts[(k + 1) % pts.len()] - pts[0]);
        let t = a.cross(b).dot(n) * 0.5;
        area += t;
        c += (pts[0] + pts[k] + pts[(k + 1) % pts.len()]) / 3.0 * t;
    }
    if area.abs() < 1e-12 {
        return origin;
    }
    on_face(c / area)
}

/// The flat faces of a body as a list for an error message: the number, the normal, the centre and the area (the largest first, at most `limit`).
pub fn planar_faces_text(solid: &Solid, limit: usize) -> String {
    let mut rows: Vec<(f64, String)> = Vec::new();
    for f in solid.faces() {
        let Ok(i) = solid.face_info(f) else { continue };
        if i.kind != FaceKind::Plane {
            continue;
        }
        let c = face_centre(solid, f, i.origin);
        rows.push((
            i.area,
            format!(
                "#{} normal {} centre ({:.2}, {:.2}, {:.2}) area {:.1} mm2",
                f.0,
                normal_text(i.normal),
                c.x,
                c.y,
                c.z,
                i.area
            ),
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let n = rows.len();
    let mut out: Vec<String> = rows.into_iter().take(limit).map(|r| r.1).collect();
    if n > limit {
        out.push(format!(
            "... and {} more flat faces (select_geometry kind=face surface=plane lists them)",
            n - limit
        ));
    }
    if out.is_empty() {
        "the body has no flat face".to_string()
    } else {
        out.join("; ")
    }
}

/// Finds a face by a selector. `#N` is the number of a face (as describe_model gives it; the numbers change with every operation, so ask again after one). A planar face by a direction
/// word (`top`, `bottom`, `front`, `back`, `left`, `right`, or `+x` `-x` `+y` `-y` `+z` `-z`: the outward normal), alone it is the outermost one in that direction; a query narrows it:
/// `@h` the face lies at the position `h` mm along that axis (`+z@3`), `/largest`, `/smallest`, `/highest`, `/lowest` choose among the faces left, `/near:x,y,z` the one whose centre is
/// nearest to the point (`+z@3/near:10,20,3`, `-x/largest`).
pub fn select_face(solid: &Solid, sel: &str) -> Result<FaceId, String> {
    if let Some(n) = sel.strip_prefix('#') {
        let i: u32 = n.parse().map_err(|_| format!("bad face index '{sel}'"))?;
        return if (i as usize) < solid.face_count() {
            Ok(FaceId(i))
        } else {
            Err(format!(
                "there is no face #{i}: the body has {} faces (#0 to #{}). The numbers of the faces change after an operation (a hole, a pull, a round); ask describe_model again, or pick the face by a query (+z, +z@3, -x/largest, +z/near:10,20,3). The flat faces now: {}",
                solid.face_count(),
                solid.face_count().saturating_sub(1),
                planar_faces_text(solid, 12)
            ))
        };
    }
    let (head, pick) = match sel.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (sel, None),
    };
    let (word, at) = match head.split_once('@') {
        Some((w, a)) => (
            w,
            Some(a.parse::<f64>().map_err(|_| {
                format!("bad position '{a}' in the face selector '{sel}' (a number in mm after @)")
            })?),
        ),
        None => (head, None),
    };
    let dir = selector_direction(word).ok_or_else(|| {
        format!("unknown face selector '{sel}': use #N, top, bottom, front, back, left, right, +x, -x, +y, -y, +z or -z, with @position and /largest, /smallest, /highest, /lowest or /near:x,y,z (for example +z@3/largest)")
    })?;
    // the flat faces that look that way
    let mut cands: Vec<(FaceId, f64, f64, DVec3)> = Vec::new();
    for f in solid.faces() {
        let Ok(i) = solid.face_info(f) else { continue };
        if i.kind != FaceKind::Plane || i.normal.dot(dir) < 0.99 {
            continue;
        }
        cands.push((f, i.origin.dot(dir), i.area, face_centre(solid, f, i.origin)));
    }
    if cands.is_empty() {
        return Err(format!(
            "no flat face looks along {} (the normal points out of the body). The flat faces now: {}",
            sel,
            planar_faces_text(solid, 12)
        ));
    }
    if let Some(h) = at {
        let tol = 1e-3_f64.max(h.abs() * 1e-6);
        let here: Vec<_> = cands.iter().copied().filter(|c| (c.1 - h).abs() <= tol).collect();
        if here.is_empty() {
            let mut heights: Vec<f64> = cands.iter().map(|c| (c.1 * 1000.0).round() / 1000.0).collect();
            heights.dedup();
            return Err(format!(
                "no flat face looking along {word} lies at {h} mm; the faces that look that way lie at {} mm. The flat faces now: {}",
                heights.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "),
                planar_faces_text(solid, 12)
            ));
        }
        cands = here;
    }
    let best = match pick {
        None | Some("outermost") | Some("highest") => cands.iter().max_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2))),
        Some("lowest") => cands.iter().min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2))),
        Some("largest") => cands.iter().max_by(|a, b| a.2.total_cmp(&b.2)),
        Some("smallest") => cands.iter().min_by(|a, b| a.2.total_cmp(&b.2)),
        Some(p) if p.starts_with("near:") => {
            let v: Vec<f64> = p[5..].split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 3 {
                return Err(format!("near: needs three numbers x,y,z (not '{p}')"));
            }
            let q = DVec3::new(v[0], v[1], v[2]);
            cands.iter().min_by(|a, b| (a.3 - q).length().total_cmp(&(b.3 - q).length()))
        }
        Some(p) => return Err(format!("unknown choice '/{p}' in the face selector '{sel}': largest, smallest, highest, lowest or near:x,y,z")),
    };
    best.map(|b| b.0)
        .ok_or_else(|| format!("no planar face facing '{sel}'"))
}

/// Cuts a comment off a script line: a `#` at the start of a word followed by a space or the end (`#3` is a face id).
fn strip_comment(raw: &str) -> &str {
    let b = raw.as_bytes();
    for (i, c) in raw.char_indices() {
        if c == '#'
            && (i == 0 || b[i - 1].is_ascii_whitespace())
            && b.get(i + 1).is_none_or(|n| n.is_ascii_whitespace() || *n == b'#')
        {
            return &raw[..i];
        }
    }
    raw
}

/// Splits a script line into words; a part in double quotes is one word (so paths may hold spaces).
pub fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err("a quote is not closed".into());
    }
    if any {
        out.push(cur);
    }
    Ok(out)
}

impl Runner {
    pub fn new() -> Self {
        Runner {
            doc: Document::new(),
            render_xray: false,
            render_clip: None,
            gpu: None,
            log: Vec::new(),
            plane: None,
            sketch: None,
            file: None,
            quiet: false,
            target_body: None,
            target_bodies: Vec::new(),
            align: false,
            delete_swallowed: false,
            repair: false,
            region_labels: regions::RegionLabels::default(),
            stable_regions: false,
            numbers: numbers::Numbers::default(),
            collision_cache: Default::default(),
            meshes: Vec::new(),
            view_log: Vec::new(),
        }
    }

    /// Loads a `.rolidium` file into the runner (the current document is replaced only on success).
    pub fn open_file(&mut self, path: &Path) -> Result<(), String> {
        let loaded = rolidium_doc::file::load_file(path).map_err(|e| e.to_string())?;
        self.doc = Document::from_loaded(loaded);
        self.file = Some(path.to_path_buf());
        self.plane = None;
        self.sketch = None;
        let n = self.doc.bodies().len();
        self.say(format!(
            "opened {} ({n} body(ies), {} sketch(es))",
            path.display(),
            self.doc.sketches().len()
        ));
        Ok(())
    }

    /// A cut that divided bodies (D174): which body kept the largest part and which new bodies the other parts are, with their labels, names and volumes.
    fn say_split(&mut self, split: &[(BodyId, Vec<BodyId>)]) {
        for (whole, made) in split {
            let all: Vec<BodyId> = std::iter::once(*whole).chain(made.iter().copied()).collect();
            let name = |id: BodyId| {
                self.doc
                    .bodies()
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.name.clone())
                    .unwrap_or_default()
            };
            let parts: Vec<String> = all
                .iter()
                .map(|id| {
                    let v = self
                        .doc
                        .bodies()
                        .iter()
                        .find(|b| b.id == *id)
                        .and_then(|b| b.solid.volume().ok())
                        .unwrap_or(0.0);
                    format!("body {} '{}' {v:.3} mm3", self.body_label(*id), name(*id))
                })
                .collect();
            let text = format!(
                "{}: {}",
                rolidium_doc::split_text(&name(*whole), all.len()),
                parts.join(", ")
            );
            self.say(text);
        }
    }

    fn say(&mut self, s: impl Into<String>) {
        let s = s.into();
        if !self.quiet {
            println!("{s}");
        }
        self.log.push(s);
    }

    /// The regions of the current sketch with their stable labels.
    fn region_list(&mut self) -> Result<Vec<regions::Listed>, String> {
        let id = self.sketch.ok_or("there is no current sketch")?;
        let sk = self.doc.sketch(id).ok_or("the current sketch no longer exists")?;
        let all = sk.sketch.regions();
        if !self.stable_regions {
            // scripts: the label is the index
            let mut l = regions::RegionLabels::default().sync(id, &all);
            for (i, r) in l.iter_mut().enumerate() {
                r.label = i;
            }
            return Ok(l);
        }
        Ok(self.region_labels.sync(id, &all))
    }

    /// The index in the sketch of the region with this label. A label that is gone (the region was used, or a shape that bordered it was changed) is answered with
    /// the regions there are now.
    fn region_index(&mut self, label: usize) -> Result<usize, String> {
        if !self.stable_regions {
            return Ok(label);
        }
        let list = self.region_list()?;
        if let Some(r) = list.iter().find(|r| r.label == label) {
            return Ok(r.index);
        }
        let rows = regions::describe_list(&list);
        Err(format!(
            "There is no region {label} in the current sketch: a region that was used (or that was cut into pieces by a new shape) is gone, and the labels of the others do not change. {}",
            if rows.is_empty() {
                "The sketch has no closed region now.".to_string()
            } else {
                format!("The regions now:\n{}", rows.join("\n"))
            }
        ))
    }

    /// Gives numbers to the bodies and links that have none (MCP server only).
    pub fn sync_numbers(&mut self) {
        if self.stable_regions {
            self.numbers.sync(&mut self.doc);
        }
    }

    /// The number of a body as the tools show it: stable in the MCP server, the place in the document in scripts.
    pub fn body_label(&self, id: BodyId) -> usize {
        if self.stable_regions {
            if let Some(n) = self.numbers.body_number(id) {
                return n;
            }
        }
        self.doc
            .bodies()
            .iter()
            .position(|b| b.id == id)
            .map_or(0, |i| i + 1)
    }

    /// The number a body had (also when it is gone from the document), if it had one.
    pub fn numbers_label_or(&self, id: BodyId) -> Option<usize> {
        if self.stable_regions {
            self.numbers.body_number(id)
        } else {
            None
        }
    }

    /// The number of a link as the tools show it.
    pub fn link_label(&self, id: rolidium_doc::LinkId) -> usize {
        if self.stable_regions {
            if let Some(n) = self.numbers.link_number(id) {
                return n;
            }
        }
        self.doc
            .state()
            .links
            .iter()
            .position(|l| l.id == id)
            .map_or(0, |i| i + 1)
    }

    /// The bodies as a short list for an error: `1 'Box', 4 'Lid'`.
    pub fn bodies_listing(&self) -> String {
        let rows: Vec<String> = self
            .doc
            .bodies()
            .iter()
            .map(|b| format!("{} '{}'", self.body_label(b.id), b.name))
            .collect();
        if rows.len() > 30 {
            format!("{} ... {} bodies in all", rows[..30].join(", "), rows.len())
        } else if rows.is_empty() {
            "the document has no body".to_string()
        } else {
            rows.join(", ")
        }
    }

    /// The body with this number (a whole number from 1).
    /// The merge of many bodies by a tree of the groups that touch (D141): from the target the bodies that touch it are followed (a cheap test of the distance of the meshes), the bodies of that group are merged in pairs
    /// (a body into the one before it in the order of the search, then the pairs of what is left, ...) and the last ones into the target; a pair that is refused stays for the sequential merge that follows. Returns
    /// the number of bodies joined and the tools that are left (the ones that do not touch the group, and those that the pairs refused). The model is unchanged when an error is returned.
    fn tree_merge(
        &mut self,
        target: BodyId,
        tools: &[BodyId],
        tolerance: f64,
        keep: bool,
        source_colors: bool,
    ) -> Result<(usize, Vec<BodyId>), String> {
        use rolidium_doc::{CombineOp, Command};
        let _ = keep;
        let solid = |doc: &rolidium_doc::Document, id: BodyId| doc.body(id).map(|b| b.solid.clone());
        let mut ids: Vec<BodyId> = vec![target];
        ids.extend(tools.iter().copied());
        // the neighbours: boxes that meet and meshes that are not clearly apart
        let n = ids.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        let solids: Vec<_> = ids.iter().map(|i| solid(&self.doc, *i)).collect();
        for a in 0..n {
            for b in a + 1..n {
                let (Some(x), Some(y)) = (&solids[a], &solids[b]) else {
                    continue;
                };
                if !x.may_be_within(y, 0.3) {
                    continue;
                }
                if x.quick_distance(y).is_some_and(|d| d > 0.3) {
                    continue;
                }
                adj[a].push(b);
                adj[b].push(a);
            }
        }
        // the group of the target in the order of a breadth-first search
        let mut order = vec![0usize];
        let mut seen = vec![false; n];
        seen[0] = true;
        let mut k = 0;
        let mut parent = vec![usize::MAX; n];
        while k < order.len() {
            let v = order[k];
            k += 1;
            for &w in &adj[v] {
                if !seen[w] {
                    seen[w] = true;
                    parent[w] = v;
                    order.push(w);
                }
            }
        }
        if order.len() < 4 {
            return Ok((0, tools.to_vec()));
        }
        let backup = self.doc.clone();
        let depth0 = self.doc.undo_depth();
        // the tree: from the leaves of the search to the root: a body is merged into its parent when all its children are in (a level at a time, the deepest first)
        let mut children_left = vec![0usize; n];
        for &v in &order[1..] {
            children_left[parent[v]] += 1;
        }
        let mut merged = vec![false; n];
        let mut joined = 0usize;
        let mut failed: Vec<usize> = Vec::new();
        let mut work: Vec<usize> = order[1..].iter().rev().copied().collect();
        // a body is merged into the parent when it has no children that are left; those merged into it before make it larger, which is the tree
        let mut rounds = 0;
        while !work.is_empty() && rounds < n {
            rounds += 1;
            let mut next: Vec<usize> = Vec::new();
            for v in work {
                if children_left[v] > 0 {
                    next.push(v);
                    continue;
                }
                let p = parent[v];
                let r = self.doc.apply(Command::Combine {
                    tolerance,
                    target: ids[p],
                    tools: vec![ids[v]],
                    op: CombineOp::Merge,
                    keep_tools: false,
                    source_colors,
                });
                match r {
                    Ok(_) => {
                        merged[v] = true;
                        joined += 1;
                    }
                    Err(_) => failed.push(v),
                }
                // the parent may go on whether the child was joined or not (a child that was refused is merged later into the target by the sequential merge)
                children_left[p] -= 1;
            }
            work = next;
        }
        let grown = self.doc.undo_depth().saturating_sub(depth0);
        if grown >= 2 {
            self.doc.merge_undo_steps(grown);
        }
        // a body that was refused is left for the sequential merge into the target; a body whose parent was merged away is not a body of the document any more: only the bodies that are there are left
        let mut left: Vec<BodyId> = Vec::new();
        for (i, id) in ids.iter().enumerate().skip(1) {
            if !merged[i] && self.doc.body(*id).is_some() {
                left.push(*id);
            }
        }
        let _ = backup;
        Ok((joined, left))
    }

    pub fn body_by_number(&self, n: usize) -> Result<BodyId, String> {
        let found = if self.stable_regions {
            self.numbers.body_id(&self.doc, n)
        } else {
            self.doc.bodies().get(n.wrapping_sub(1)).map(|b| b.id)
        };
        found.ok_or_else(|| {
            format!(
                "there is no body {n}; the bodies are: {}. (Numbers do not change when another body is deleted, and a deleted body's number is not given again.)",
                self.bodies_listing()
            )
        })
    }

    /// The link with this number.
    pub fn link_by_number(&self, n: usize) -> Result<rolidium_doc::LinkId, String> {
        let found = if self.stable_regions {
            self.numbers.link_id(&self.doc, n)
        } else {
            self.doc.state().links.get(n.wrapping_sub(1)).map(|l| l.id)
        };
        found.ok_or_else(|| {
            let rows: Vec<String> = self
                .doc
                .state()
                .links
                .iter()
                .map(|l| format!("{} '{}'", self.link_label(l.id), l.name))
                .collect();
            format!(
                "there is no link {n}; the links are: {}. (Link numbers do not change when another link is removed.)",
                if rows.is_empty() { "none".to_string() } else { rows.join(", ") }
            )
        })
    }

    /// The bodies a bulk command works on: the list `bodies N M ...`, else the one of `body N`, else the first.
    pub(crate) fn scope_bodies(&self) -> Result<Vec<BodyId>, String> {
        if self.target_bodies.is_empty() {
            return Ok(vec![self.first_body()?]);
        }
        let mut out = Vec::new();
        for n in &self.target_bodies {
            let id = self.body_by_number(*n)?;
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }

    fn first_body(&self) -> Result<BodyId, String> {
        if let Some(n) = self.target_body {
            return self.body_by_number(n);
        }
        self.doc
            .bodies()
            .first()
            .map(|b| b.id)
            .ok_or_else(|| "the document has no body yet".to_string())
    }

    pub fn run_script(&mut self, text: &str) -> Result<(), CliError> {
        for (n, raw) in text.lines().enumerate() {
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            self.run_line(line)
                .map_err(|msg| CliError::Script { line: n + 1, msg })?;
        }
        Ok(())
    }

    pub fn run_line(&mut self, line: &str) -> Result<(), String> {
        if !rolidium_kernel::remote::enabled() {
            return self.run_line_here(line);
        }
        // the helper process of the kernel may end in the middle of the line (it crashed, the system took its memory): whatever the line made of that, the document stays as it was, as in the
        // window (R4-2)
        // (for the tests: the first operation that a helper takes never returns)
        static HANG: std::sync::Once = std::sync::Once::new();
        HANG.call_once(|| {
            if std::env::var("ROLIDIUM_TEST_HANG").is_ok_and(|v| v == "helper") {
                rolidium_kernel::remote::hang_next(false);
            }
        });
        let before = self.doc.clone();
        let (r, lost) = rolidium_kernel::remote::watched(|| self.run_line_here(line));
        if lost && !rolidium_kernel::cancel_requested() {
            self.doc = before;
            return Err(rolidium_kernel::remote::HELPER_LOST.into());
        }
        r
    }

    fn run_line_here(&mut self, line: &str) -> Result<(), String> {
        self.doc.remarks.clear();
        let said = self.log.len();
        let r = self.run_line_numbered(line);
        // what a command remarked (a round that could not be kept) is said, unless the line said it already
        for t in std::mem::take(&mut self.doc.remarks) {
            if r.is_ok() && !self.log.iter().skip(said).any(|l| l.contains(&t)) {
                self.say(t);
            }
        }
        r
    }

    fn run_line_numbered(&mut self, line: &str) -> Result<(), String> {
        if !self.stable_regions {
            return self.run_line_inner(line);
        }
        // the numbers of a step that failed are taken back with it (the document is restored by the caller)
        self.sync_numbers();
        let saved = self.numbers.clone();
        let r = self.run_line_inner(line);
        match &r {
            Ok(()) => self.sync_numbers(),
            Err(_) => self.numbers = saved,
        }
        r
    }

    fn run_line_inner(&mut self, line: &str) -> Result<(), String> {
        let mut tokens = split_words(line)?;
        if tokens.is_empty() {
            return Ok(());
        }
        // `name "Text"` anywhere (except where a command has a name of its own) names the bodies the command creates
        let mut new_name = None;
        if !matches!(
            tokens[0].as_str(),
            "rename"
                | "material"
                | "delete"
                | "describe"
                | "select"
                | "linear-pattern"
                | "circular-pattern"
                | "repeat-feature"
                | "move-feature"
                | "mirror"
                | "group"
                | "edit-link"
                | "shell"
                | "text"
        ) {
            if let Some(i) = tokens.iter().position(|t| t == "name") {
                if let Some(n) = tokens.get(i + 1).cloned() {
                    if n.trim().is_empty() || n.chars().count() > 100 {
                        return Err("a name must have 1 to 100 characters".into());
                    }
                    new_name = Some(n);
                    tokens.drain(i..=i + 1);
                }
            }
        }
        let before: Vec<BodyId> = self.doc.bodies().iter().map(|b| b.id).collect();
        let r = self.run_line_tokens(tokens);
        if let (Ok(()), Some(name)) = (&r, new_name) {
            let created: Vec<BodyId> = self
                .doc
                .bodies()
                .iter()
                .map(|b| b.id)
                .filter(|id| !before.contains(id))
                .collect();
            for id in created {
                self.doc
                    .apply(Command::Rename {
                        target: rolidium_doc::ItemId::Body(id),
                        name: name.clone(),
                    })
                    .map_err(|e| e.to_string())?;
            }
        }
        r
    }

    /// D178: applies a pull or a merge. Shapes or faces that nearly lie on round faces: with `align` they are aligned and the operation is made (one step), else
    /// the refusal says how far off they are and that `align` does it. Bodies a cut took whole: with `delete-swallowed` they are deleted in the same step, else
    /// they are named.
    fn apply_offered(&mut self, cmd: Command) -> Result<rolidium_doc::Computed, String> {
        let names = |doc: &Document, ids: &[BodyId]| -> Vec<String> {
            ids.iter()
                .filter_map(|i| doc.body(*i))
                .map(|b| b.name.clone())
                .collect()
        };
        let c = match self.doc.apply(cmd) {
            Ok(c) => c,
            Err(DocError::NearMiss { text, fix }) => {
                if !self.align {
                    return Err(format!(
                        "{text}; give `align` to align them and make the operation"
                    ));
                }
                let c = self.doc.apply(*fix).map_err(|e| e.to_string())?;
                self.say(format!("aligned: {text}"));
                c
            }
            Err(DocError::NearFaces { text, fix }) => {
                if !self.repair {
                    return Err(format!(
                        "{text}; give `repair` to repair the faces and make the operation (or run repair-faces)"
                    ));
                }
                let c = self.doc.apply(*fix).map_err(|e| e.to_string())?;
                if let Some(t) = &c.notice {
                    self.say(t.clone());
                }
                c
            }
            Err(DocError::Swallowed { text, bodies, .. }) => {
                if !self.delete_swallowed {
                    return Err(format!("{text}; give `delete-swallowed` to delete them instead"));
                }
                let c = self
                    .doc
                    .apply(Command::DeleteSwallowed {
                        bodies,
                        join_undo: false,
                    })
                    .map_err(|e| e.to_string())?;
                return Ok(c);
            }
            Err(e) => return Err(e.to_string()),
        };
        // R3-3: the step left a thin part along faces that nearly coincide, which their repair takes away: with `repair` the faces are repaired and the step is
        // made again in its place (one step of Undo), else the answer says how
        let c = match c.thin_fix.clone() {
            Some(fix) if self.repair => self.doc.apply(fix).map_err(|e| e.to_string())?,
            Some(_) => {
                self.say(
                    "give `repair` to repair the faces and make the step again without the thin part (or undo, run repair-faces and make it again)",
                );
                c
            }
            None => c,
        };
        if !c.swallowed.is_empty() {
            let n = names(&self.doc, &c.swallowed);
            if self.delete_swallowed {
                let d = self
                    .doc
                    .apply(Command::DeleteSwallowed {
                        bodies: c.swallowed.clone(),
                        join_undo: true,
                    })
                    .map_err(|e| e.to_string())?;
                if let Some(t) = d.notice {
                    self.say(t);
                }
            } else {
                self.say(format!(
                    "{}; swallowed: {}; give `delete-swallowed` to delete them in the same step",
                    rolidium_doc::swallowed_text(&n),
                    n.join(", ")
                ));
            }
        }
        Ok(c)
    }

    fn run_line_tokens(&mut self, mut tokens: Vec<String>) -> Result<(), String> {
        // D178: the words that let a pull or a merge align shapes that nearly lie on round faces, and delete the bodies a cut takes whole
        self.align = false;
        self.delete_swallowed = false;
        self.repair = false;
        if matches!(tokens[0].as_str(), "pull-region" | "combine") {
            let before = tokens.len();
            tokens.retain(|t| t != "align");
            self.align = tokens.len() < before;
            // R3-2: faces of a body that nearly coincide are repaired and the operation is made again when it fails on them
            let before = tokens.len();
            tokens.retain(|t| t != "repair");
            self.repair = tokens.len() < before;
            let before = tokens.len();
            tokens.retain(|t| t != "delete-swallowed");
            self.delete_swallowed = tokens.len() < before;
        }
        // `body N` anywhere in the line chooses the body the command works on
        self.target_body = None;
        self.target_bodies.clear();
        if tokens[0] != "delete" {
            if let Some(i) = tokens.iter().position(|t| t == "body") {
                if let Some(n) = tokens.get(i + 1).and_then(|t| t.parse::<usize>().ok()) {
                    self.target_body = Some(n);
                    tokens.drain(i..=i + 1);
                }
            } else if let Some(i) = tokens.iter().position(|t| t == "bodies") {
                // a list: all the whole numbers that follow
                let mut j = i + 1;
                let mut list = Vec::new();
                while let Some(n) = tokens.get(j).and_then(|t| t.parse::<usize>().ok()) {
                    list.push(n);
                    j += 1;
                }
                if list.is_empty() {
                    return Err("'bodies' needs the numbers of the bodies".into());
                }
                self.target_body = Some(list[0]);
                self.target_bodies = list;
                tokens.drain(i..j);
            }
        }
        if tokens.is_empty() {
            return Err("the line has only a body number".into());
        }
        let w: Vec<&str> = tokens.iter().map(String::as_str).collect();
        let num = |i: usize| -> Result<f64, String> {
            w.get(i)
                .ok_or_else(|| format!("'{}' is missing argument {i}", w[0]))?
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| format!("'{}' is not a number", w[i]))
        };
        let mode = |i: usize| -> Result<PullMode, String> {
            match w.get(i).copied() {
                None | Some("auto") => Ok(PullMode::Auto),
                Some("add") => Ok(PullMode::Add),
                Some("cut") => Ok(PullMode::Cut),
                Some("new") => Ok(PullMode::New),
                Some(o) => Err(format!("unknown mode '{o}' (use auto, new, add or cut)")),
            }
        };
        match w[0] {
            "rename" => {
                // `rename "Name"` (one body, `body N`) or `rename pairs N "Name" M "Name"` (many)
                let mut pairs: Vec<(usize, String)> = Vec::new();
                if w.get(1) == Some(&"pairs") {
                    let mut i = 2;
                    while i < w.len() {
                        let n: usize = w[i]
                            .parse()
                            .map_err(|_| format!("'{}' is not a body number", w[i]))?;
                        let name = w.get(i + 1).ok_or_else(|| format!("the body {n} has no name"))?;
                        pairs.push((n, (*name).to_string()));
                        i += 2;
                    }
                    if pairs.is_empty() {
                        return Err("rename needs a name, or pairs of a body number and a name".into());
                    }
                } else {
                    let name = w.get(1).ok_or("rename needs a name")?;
                    let ids = self.scope_bodies()?;
                    for id in ids {
                        pairs.push((self.body_label(id), (*name).to_string()));
                    }
                }
                let mut resolved = Vec::new();
                for (n, name) in &pairs {
                    if name.trim().is_empty() || name.chars().count() > 100 {
                        return Err("a name must have 1 to 100 characters".into());
                    }
                    resolved.push((self.body_by_number(*n)?, name.clone()));
                }
                for (id, name) in &resolved {
                    self.doc
                        .apply(Command::Rename {
                            target: rolidium_doc::ItemId::Body(*id),
                            name: name.clone(),
                        })
                        .map_err(|e| e.to_string())?;
                }
                if let [(_, name)] = resolved.as_slice() {
                    self.say(format!("renamed to \"{name}\""));
                } else {
                    self.say(format!("renamed {} bodies", resolved.len()));
                }
            }
            "box" => {
                let (x, y, z) = (num(1)?, num(2)?, num(3)?);
                // (`box 8 60 10 at 26 0 14` made the box at the origin and said nothing, R4-2)
                if let Some(o) = w.get(4) {
                    return Err(format!(
                        "unexpected '{o}' after the sizes: a box starts at the origin, 'move' puts it elsewhere"
                    ));
                }
                self.doc
                    .apply(Command::AddBox {
                        name: String::new(),
                        min: DVec3::ZERO,
                        max: DVec3::new(x, y, z),
                    })
                    .map_err(|e| e.to_string())?;
                self.say(format!("box {x} x {y} x {z}"));
            }
            "pull" => {
                if w.contains(&"faces") {
                    // pull <distance> [mode] faces <id> <id> ...: several faces of one body by the same distance, one step
                    let d = num(1)?;
                    let m = match w.get(2) {
                        Some(&"faces") | None => PullMode::Auto,
                        Some(_) => mode(2)?,
                    };
                    let id = self.first_body()?;
                    let fp = w.iter().position(|t| *t == "faces").unwrap();
                    let solid = self.doc.body(id).unwrap().solid.clone();
                    let mut items = Vec::new();
                    for t in &w[fp + 1..] {
                        let n: u32 = t
                            .trim_start_matches('#')
                            .parse()
                            .map_err(|_| format!("'{t}' is not a face id"))?;
                        let face = FaceId(n);
                        if !solid.faces().any(|f| f == face) {
                            return Err(format!(
                                "the body has no face {n}; its faces are 0 to {}",
                                solid.face_count().saturating_sub(1)
                            ));
                        }
                        items.push(rolidium_doc::PullItem::Face { body: id, face });
                    }
                    if items.is_empty() {
                        return Err("'faces' needs the ids of the faces".into());
                    }
                    let n = items.len();
                    self.doc
                        .apply(Command::PullMany {
                            items,
                            distance: d,
                            mode: m,
                        })
                        .map_err(|e| e.to_string())?;
                    self.say(format!("pull: {n} faces by {d} mm in one step"));
                    return Ok(());
                }
                let sel = w.get(1).ok_or("pull needs a face selector and a distance")?;
                let d = num(2)?;
                let id = self.first_body()?;
                let face = select_face(&self.doc.body(id).unwrap().solid, sel)?;
                self.doc
                    .apply(Command::PullFace {
                        body: id,
                        face,
                        distance: d,
                        mode: mode(3)?,
                    })
                    .map_err(|e| e.to_string())?;
                let s = &self.doc.body(id).unwrap().solid;
                self.say(format!(
                    "pull {sel} {d}: volume {:.3} mm3, {} faces",
                    s.volume().map_err(|e| e.to_string())?,
                    s.face_count()
                ));
            }
            "fill" => {
                // fill (edges <id>... | near <x> <y> <z>)
                let id = self.first_body()?;
                let solid = self.doc.body(id).unwrap().solid.clone();
                let mut edges: Vec<u32> = Vec::new();
                let mut k = 1;
                while k < w.len() {
                    match w[k] {
                        "edges" => {
                            k += 1;
                            while k < w.len() && w[k] != "near" {
                                let e: u32 = w[k]
                                    .trim_start_matches('#')
                                    .parse()
                                    .map_err(|_| format!("'{}' is not an edge id", w[k]))?;
                                if e as usize >= solid.edge_count() {
                                    return Err(format!(
                                        "the body has no edge {e} (it has {} edges, numbered from 0)",
                                        solid.edge_count()
                                    ));
                                }
                                edges.push(e);
                                k += 1;
                            }
                        }
                        "near" => {
                            let target = DVec3::new(num(k + 1)?, num(k + 2)?, num(k + 3)?);
                            let near = solid.nearest_edge(target).map_err(|e| e.to_string())?;
                            edges.push(near.ok_or("the body has no edges")?.0);
                            k += 4;
                        }
                        o => {
                            return Err(format!(
                                "usage: fill (edges <id>... | near <x> <y> <z>); unexpected '{o}'"
                            ))
                        }
                    }
                }
                if edges.is_empty() {
                    return Err("usage: fill (edges <id>... | near <x> <y> <z>)".into());
                }
                let c = self
                    .doc
                    .apply(Command::FillLoop { body: id, edges })
                    .map_err(|e| e.to_string())?;
                let sk = c.created_sketch.ok_or("the fill made no sketch")?;
                self.sketch = Some(sk);
                let area = self
                    .doc
                    .sketch(sk)
                    .and_then(|s| s.sketch.regions().first().map(|r| r.area()))
                    .unwrap_or(0.0);
                self.say(format!("fill: region 0 of the new sketch, area {area:.3} mm2; pull it with pull-region 0 <distance>"));
            }
            "join-ends" => {
                // join-ends <max_gap> [lines <n>...] | [curves]
                let gap = num(1)?;
                if w.get(2) == Some(&"curves") {
                    self.doc
                        .apply(Command::JoinCurves {
                            curves: vec![],
                            max_gap: gap,
                        })
                        .map_err(|e| e.to_string())?;
                    self.say(format!(
                        "join-ends: 3D lines joined, {} curve(s) now",
                        self.doc.curves().len()
                    ));
                    return Ok(());
                }
                let id = self.sketch.ok_or("there is no current sketch")?;
                let all: Vec<_> = self
                    .doc
                    .sketch(id)
                    .map(|s| s.sketch.entities().to_vec())
                    .ok_or("the current sketch no longer exists")?;
                let mut chosen = Vec::new();
                if w.get(2) == Some(&"lines") {
                    for t in &w[3..] {
                        let n: usize = t.parse().map_err(|_| format!("'{t}' is not a line number"))?;
                        chosen.push(
                            all.get(n.wrapping_sub(1))
                                .ok_or(format!("the sketch has no line {n}"))?
                                .0,
                        );
                    }
                }
                let used: Vec<_> = all
                    .iter()
                    .filter(|(i, _)| chosen.is_empty() || chosen.contains(i))
                    .copied()
                    .collect();
                let plan = rolidium_doc::rolidium_sketch::join::plan_join(&used, gap);
                self.doc
                    .apply(Command::JoinEnds {
                        sketch: id,
                        entities: chosen,
                        max_gap: gap,
                    })
                    .map_err(|e| e.to_string())?;
                let regions = self.doc.sketch(id).map_or(0, |s| s.sketch.regions().len());
                self.say(format!(
                    "join-ends: joined {} gap(s), {} end(s) stayed free; the sketch has {regions} region(s)",
                    plan.joined(),
                    plan.free.len()
                ));
            }
            "round" | "chamfer" => {
                // round|chamfer <size> (edges <id>... | near <x> <y> <z>) [angle <deg>] [flip]
                let size = num(1)?;
                let keywords = ["edges", "near", "angle", "flip"];
                let id = self.first_body()?;
                let solid = self.doc.body(id).unwrap().solid.clone();
                let mut edges: Vec<u32> = Vec::new();
                let mut angle: Option<f64> = None;
                let mut flip = false;
                let mut k = 2;
                while k < w.len() {
                    match w[k] {
                        "edges" => {
                            k += 1;
                            while k < w.len() && !keywords.contains(&w[k]) {
                                let e: u32 = w[k]
                                    .trim_start_matches('#')
                                    .parse()
                                    .map_err(|_| format!("'{}' is not an edge id", w[k]))?;
                                if e as usize >= solid.edge_count() {
                                    return Err(format!(
                                        "the body has no edge {e} (it has {} edges, numbered from 0)",
                                        solid.edge_count()
                                    ));
                                }
                                edges.push(e);
                                k += 1;
                            }
                        }
                        "near" => {
                            let target = DVec3::new(num(k + 1)?, num(k + 2)?, num(k + 3)?);
                            let near = solid.nearest_edge(target).map_err(|e| e.to_string())?;
                            edges.push(near.ok_or("the body has no edges")?.0);
                            k += 4;
                        }
                        "angle" => {
                            angle = Some(num(k + 1)?);
                            k += 2;
                        }
                        "flip" => {
                            flip = true;
                            k += 1;
                        }
                        o => {
                            return Err(format!(
                                "usage: {} <size> (edges <id>... | near <x> <y> <z>); unexpected '{o}'",
                                w[0]
                            ))
                        }
                    }
                }
                if edges.is_empty() {
                    return Err(format!(
                        "usage: {} <size> (edges <id>... | near <x> <y> <z>)",
                        w[0]
                    ));
                }
                if let (true, Some(angle)) = (w[0] == "chamfer", angle) {
                    self.doc
                        .apply(Command::ChamferAngled {
                            body: id,
                            edges,
                            distance: size,
                            angle_deg: angle,
                            flip,
                        })
                        .map_err(|e| e.to_string())?;
                    let s = &self.doc.body(id).unwrap().solid;
                    self.say(format!(
                        "chamfer {size} at {angle}: volume {:.3} mm3",
                        s.volume().map_err(|e| e.to_string())?
                    ));
                    return Ok(());
                }
                self.doc
                    .apply(Command::FilletEdges {
                        body: id,
                        edges,
                        size,
                        chamfer: w[0] == "chamfer",
                    })
                    .map_err(|e| e.to_string())?;
                let s = &self.doc.body(id).unwrap().solid;
                self.say(format!(
                    "{} {size}: volume {:.3} mm3, {} faces",
                    w[0],
                    s.volume().map_err(|e| e.to_string())?,
                    s.face_count()
                ));
            }
            "new" => {
                self.doc = Document::new();
                self.plane = None;
                self.sketch = None;
                self.file = None;
                self.say("new document");
            }
            "delete" => {
                // `delete body 3`, a list `delete body 3 5 7`, or several kinds at once: `delete bodies 3 5 sketches 1 2 links 4 curves 1` (the numbers are resolved first: the step is all or nothing)
                let mut lists: Vec<(&str, Vec<usize>)> = Vec::new();
                for t in &w[1..] {
                    let kind = match *t {
                        "body" | "bodies" => Some("body"),
                        "sketch" | "sketches" => Some("sketch"),
                        "curve" | "curves" => Some("curve"),
                        "link" | "links" => Some("link"),
                        _ => None,
                    };
                    if let Some(k) = kind {
                        lists.push((k, Vec::new()));
                        continue;
                    }
                    let n = t.replace(',', ".").parse::<f64>().map_err(|_| {
                        format!("'{t}' is not a number (delete: body, sketch, curve or link, then numbers)")
                    })? as usize;
                    lists
                        .last_mut()
                        .ok_or("delete needs body, sketch, curve or link and a number")?
                        .1
                        .push(n);
                }
                if lists.iter().all(|(_, v)| v.is_empty()) {
                    return Err("delete needs the number (or numbers) of what to delete".into());
                }
                let mut cmds = Vec::new();
                let mut said: Vec<String> = Vec::new();
                for (what, ns) in &lists {
                    for n in ns {
                        let n = *n;
                        let cmd = match *what {
                            "body" => Command::DeleteBody {
                                body: self.body_by_number(n)?,
                            },
                            "sketch" => {
                                let id = self
                                    .doc
                                    .sketches()
                                    .get(n.wrapping_sub(1))
                                    .map(|s| s.id)
                                    .ok_or(format!("there is no sketch {n}"))?;
                                if self.sketch == Some(id) {
                                    self.sketch = None;
                                }
                                Command::DeleteSketch { sketch: id }
                            }
                            "curve" => Command::DeleteCurve {
                                curve: self
                                    .doc
                                    .curves()
                                    .get(n.wrapping_sub(1))
                                    .map(|c| c.id)
                                    .ok_or(format!("there is no curve {n}"))?,
                            },
                            _ => Command::DeleteLink {
                                link: self.link_by_number(n)?,
                            },
                        };
                        cmds.push(cmd);
                    }
                    if !ns.is_empty() {
                        said.push(format!(
                            "{} {what}{}: {}",
                            ns.len(),
                            if ns.len() == 1 { "" } else { "s" },
                            ns.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
                        ));
                    }
                }
                // one step of Undo for everything that was deleted
                let depth0 = self.doc.undo_depth();
                for cmd in cmds {
                    self.doc.apply(cmd).map_err(|e| e.to_string())?;
                }
                let grown = self.doc.undo_depth().saturating_sub(depth0);
                if grown >= 2 {
                    self.doc.merge_undo_steps(grown);
                }
                self.say(format!("deleted {}", said.join("; ")));
            }
            "describe" => {
                let detail = if w.contains(&"full") {
                    describe::Detail::Full
                } else if w.contains(&"summary") {
                    describe::Detail::Summary
                } else {
                    describe::Detail::Short
                };
                let after = |word: &str| -> Result<Option<usize>, String> {
                    match w.iter().position(|t| *t == word) {
                        Some(i) => Ok(Some(num(i + 1)? as usize)),
                        None => Ok(None),
                    }
                };
                let ask = describe::Ask {
                    only: match self.target_body {
                        Some(n) => Some(self.body_by_number(n)?),
                        None => None,
                    },
                    detail,
                    offset: after("offset")?.unwrap_or(0),
                    limit: after("limit")?.unwrap_or(100).clamp(1, 2000),
                };
                let current = self
                    .sketch
                    .and_then(|id| self.doc.sketches().iter().position(|s| s.id == id))
                    .map(|i| i + 1);
                self.sync_numbers();
                let labels: std::collections::HashMap<u64, usize> = self
                    .doc
                    .bodies()
                    .iter()
                    .map(|b| (b.id, self.body_label(b.id)))
                    .collect();
                let v = describe::describe(
                    &self.doc,
                    ask,
                    &|id| labels.get(&id).copied().unwrap_or(0),
                    current,
                    &mut self.region_labels,
                )?;
                self.say(v.to_string());
            }
            "select" => {
                // select face|edge [normal +z] [surface cylinder] [extreme +z] [of_face N] [edge_kind circle] [min_area A] [limit N]
                let id = self.first_body()?;
                let solid = self.doc.body(id).unwrap().solid.clone();
                let mut q = describe::Query {
                    edges: match *w.get(1).ok_or("select needs face or edge")? {
                        "face" => false,
                        "edge" => true,
                        o => return Err(format!("select face or edge, not '{o}'")),
                    },
                    ..Default::default()
                };
                let mut k = 2;
                while k < w.len() {
                    let val = |i: usize| {
                        w.get(i)
                            .copied()
                            .ok_or_else(|| format!("'{}' needs a value", w[k]))
                    };
                    match w[k] {
                        "normal" => q.normal = Some(describe::direction(val(k + 1)?)?),
                        "extreme" => q.extreme = Some(describe::direction(val(k + 1)?)?),
                        "surface" => q.surface = Some(val(k + 1)?.to_string()),
                        "edge_kind" => q.edge_kind = Some(val(k + 1)?.to_string()),
                        "of_face" => q.of_face = Some(num(k + 1)? as u32),
                        "min_area" => q.min_area = num(k + 1)?,
                        "limit" => q.limit = num(k + 1)? as usize,
                        o => return Err(format!("unknown select option '{o}'")),
                    }
                    k += 2;
                }
                let v = describe::select(&solid, &q)?;
                self.say(v.to_string());
            }
            "loft" => {
                let ruled = match *w.get(1).ok_or("loft needs ruled or smooth")? {
                    "ruled" => true,
                    "smooth" => false,
                    o => return Err(format!("unknown loft type '{o}'")),
                };
                let mode = match w.get(2).copied() {
                    None | Some("new") | Some("sketches") | Some("regions") | Some("faces")
                    | Some("ends") | Some("start") | Some("end") | Some("join") | Some("radius") => {
                        rolidium_doc::LoftMode::NewBody
                    }
                    Some("add") => rolidium_doc::LoftMode::Add,
                    Some("cut") => rolidium_doc::LoftMode::Cut,
                    Some(o) => return Err(format!("unknown mode '{o}'")),
                };
                // `sketches N M ...` (numbers from 1, in the order of the profiles) names the sketches that are joined, `regions` the region (its label) of each;
                // without them every sketch of the document is a profile, the first region of each
                let ints_after = |word: &str| -> Option<Vec<usize>> {
                    let i = w.iter().position(|t| *t == word)?;
                    let mut v = Vec::new();
                    let mut j = i + 1;
                    while let Some(n) = w.get(j).and_then(|t| t.parse::<usize>().ok()) {
                        v.push(n);
                        j += 1;
                    }
                    Some(v)
                };
                let chosen = ints_after("sketches");
                let region_labels = ints_after("regions");
                // `ends tangent [start s] [end e]`: the join leaves each of the two profiles square to its plane
                let after = |word: &str| {
                    w.iter()
                        .position(|t| *t == word)
                        .and_then(|i| w.get(i + 1))
                        .copied()
                };
                let strength = |word: &str| -> Result<f64, String> {
                    match after(word) {
                        None => Ok(1.0),
                        Some(t) => t.parse::<f64>().map_err(|_| {
                            format!(
                                "'{t}' is not a number (the strength of a tangent, 1 is the natural amount)"
                            )
                        }),
                    }
                };
                // `join direct|arc|mitre|smooth|auto [radius R]` (D173); `ends tangent` is the smooth join of before
                let radius = match after("radius") {
                    None => None,
                    Some(t) => Some(
                        t.parse::<f64>()
                            .map_err(|_| format!("'{t}' is not a number (the bend radius in mm)"))?,
                    ),
                };
                let kind = match (after("join"), after("ends")) {
                    (Some(k), _) => k,
                    (None, Some("tangent")) => "smooth",
                    (None, None | Some("direct")) => "direct",
                    (None, Some(o)) => {
                        return Err(format!("unknown way of joining '{o}': direct or tangent"))
                    }
                };
                let smooth = rolidium_doc::LoftJoin::Tangent {
                    start: strength("start")?,
                    end: strength("end")?,
                };
                let join_of = |k: &str| -> Result<rolidium_doc::LoftJoin, String> {
                    Ok(match k {
                        "direct" => rolidium_doc::LoftJoin::Direct,
                        "smooth" | "tangent" => smooth,
                        "arc" => rolidium_doc::LoftJoin::Arc { radius },
                        "mitre" => rolidium_doc::LoftJoin::Mitre,
                        o => {
                            return Err(format!(
                                "unknown kind of join '{o}': direct, arc, mitre, smooth or auto"
                            ))
                        }
                    })
                };
                let join = if kind == "auto" {
                    None
                } else {
                    Some(join_of(kind)?)
                };
                // `faces <body> <face> <body> <face> ...`: flat faces of bodies as the profiles (the ends of two tubes), each a body number and a face selector
                let face_profiles: Option<Vec<rolidium_doc::LoftRef>> = match w
                    .iter()
                    .position(|t| *t == "faces")
                {
                    None => None,
                    Some(i) => {
                        let stop = [
                            "ends", "start", "end", "name", "sketches", "regions", "join", "radius",
                        ];
                        let mut out = Vec::new();
                        let mut j = i + 1;
                        while let (Some(b), Some(f)) = (w.get(j), w.get(j + 1)) {
                            if stop.contains(b) {
                                break;
                            }
                            let n: usize = b.parse().map_err(|_| {
                                format!("'{b}' is not the number of a body (faces <body> <face> ...)")
                            })?;
                            let id = self.body_by_number(n)?;
                            let face = select_face(&self.doc.body(id).ok_or("the body is gone")?.solid, f)?;
                            out.push(rolidium_doc::LoftRef::Face { body: id, face });
                            j += 2;
                        }
                        if out.len() < 2 {
                            return Err(
                                "'faces' needs at least two faces: a body number and a face for each".into(),
                            );
                        }
                        Some(out)
                    }
                };
                let profiles: Vec<rolidium_doc::LoftRef> = if let Some(f) = face_profiles {
                    f
                } else {
                    match chosen {
                        None => self
                            .doc
                            .sketches()
                            .iter()
                            .map(|s| rolidium_doc::LoftRef::Region {
                                sketch: s.id,
                                region: 0,
                            })
                            .collect(),
                        Some(list) => {
                            if list.len() < 2 {
                                return Err("a loft needs at least two sketches".into());
                            }
                            if region_labels.as_ref().is_some_and(|r| r.len() != list.len()) {
                                return Err("'regions' needs one region for each of the sketches".into());
                            }
                            let mut out = Vec::new();
                            for (k, n) in list.iter().enumerate() {
                                let sk = self.doc.sketches().get(n.wrapping_sub(1)).ok_or_else(|| {
                                    format!(
                                        "there is no sketch {n}; the document has {} sketch(es)",
                                        self.doc.sketches().len()
                                    )
                                })?;
                                let (sid, all) = (sk.id, sk.sketch.regions());
                                let region = match &region_labels {
                                    None => 0,
                                    Some(r) if self.stable_regions => {
                                        let listed = self.region_labels.sync(sid, &all);
                                        listed
                                            .iter()
                                            .find(|x| x.label == r[k])
                                            .map(|x| x.index)
                                            .ok_or_else(|| format!("sketch {n} has no region {}", r[k]))?
                                    }
                                    Some(r) => r[k],
                                };
                                out.push(rolidium_doc::LoftRef::Region { sketch: sid, region });
                            }
                            out
                        }
                    }
                };
                // `auto`: the kind the window offers for these profiles
                let advice = if profiles.len() == 2 {
                    self.doc.loft_join_advice(&profiles).ok()
                } else {
                    None
                };
                let join = match join {
                    Some(j) => j,
                    None => match advice.map(|a| a.kind) {
                        Some(rolidium_kernel::JoinKind::Arc) => rolidium_doc::LoftJoin::Arc { radius },
                        Some(rolidium_kernel::JoinKind::Mitre) => rolidium_doc::LoftJoin::Mitre,
                        Some(rolidium_kernel::JoinKind::Smooth) => smooth,
                        _ => rolidium_doc::LoftJoin::Direct,
                    },
                };
                let (kind_text, radius_text) = match join {
                    rolidium_doc::LoftJoin::Direct => ("direct", String::new()),
                    rolidium_doc::LoftJoin::Tangent { .. } => ("smooth", String::new()),
                    rolidium_doc::LoftJoin::Mitre => ("mitre", String::new()),
                    rolidium_doc::LoftJoin::Arc { radius } => (
                        "arc",
                        radius
                            .or_else(|| advice.and_then(|a| a.meet).map(|m| m.largest_radius()))
                            .map(|r| format!(", bend radius {} mm", rolidium_kernel::short_mm(r)))
                            .unwrap_or_default(),
                    ),
                };
                let before: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                // the lengths of the tangents in mm: what the strengths mean for these profiles
                let tangents = match join {
                    rolidium_doc::LoftJoin::Tangent { start, end } if profiles.len() == 2 => self
                        .doc
                        .loft_preview(&profiles, start, end)
                        .ok()
                        .map(|p| {
                            format!(
                                "; the join runs on along the axes {} mm and {} mm before it turns (the natural lengths are {} mm and {} mm)",
                                rolidium_kernel::short_mm(p.lengths[0]),
                                rolidium_kernel::short_mm(p.lengths[1]),
                                rolidium_kernel::short_mm(p.natural[0]),
                                rolidium_kernel::short_mm(p.natural[1])
                            )
                        }),
                    _ => None,
                };
                self.doc
                    .apply(Command::Loft {
                        profiles,
                        ruled,
                        mode,
                        join,
                    })
                    .map_err(|e| e.to_string())?;
                let vol: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                self.say(format!(
                    "loft: join {kind_text}{radius_text}, the join adds {:.3} mm3; total volume {vol:.3} mm3, {} body(ies){}",
                    vol - before,
                    self.doc.bodies().len(),
                    tangents.unwrap_or_default()
                ));
            }
            "curve" => {
                // curve [radius R] x y z x y z ...   a 3D line; with a radius the corners are rounded
                let mut i = 1;
                let mut radius = 0.0;
                if w.get(1) == Some(&"radius") {
                    radius = num(2)?;
                    i = 3;
                }
                let rest = &w[i.min(w.len())..];
                if rest.len() < 6 || !rest.len().is_multiple_of(3) {
                    return Err("curve needs at least two points (x y z each)".into());
                }
                let mut points = Vec::new();
                for k in (0..rest.len()).step_by(3) {
                    let n = |j: usize| {
                        rest[k + j]
                            .replace(',', ".")
                            .parse::<f64>()
                            .map_err(|_| format!("'{}' is not a number", rest[k + j]))
                    };
                    points.push(DVec3::new(n(0)?, n(1)?, n(2)?));
                }
                let c = self
                    .doc
                    .apply(Command::AddCurve {
                        def: rolidium_doc::CurveDef::Polyline { points, radius },
                    })
                    .map_err(|e| e.to_string())?;
                let id = c.created_curve.ok_or("the curve was not created")?;
                let len = self
                    .doc
                    .curve(id)
                    .and_then(|c| c.def.path().ok())
                    .map_or(0.0, |p| p.length);
                self.say(format!("curve {}: length {len:.3} mm", self.doc.curves().len()));
            }
            "helix" => {
                // helix radius R pitch P (turns N | height H) [left] [start deg] [cone deg] [at x y z] [axis x y z]
                let mut h = rolidium_kernel::HelixDef {
                    origin: DVec3::ZERO,
                    axis: DVec3::Z,
                    x_dir: DVec3::X,
                    radius: 0.0,
                    pitch: 0.0,
                    turns: 0.0,
                    right: true,
                    start_deg: 0.0,
                    cone_deg: 0.0,
                };
                let mut height = None;
                let mut i = 1;
                while i < w.len() {
                    match w[i] {
                        "radius" => {
                            h.radius = num(i + 1)?;
                            i += 2;
                        }
                        "diameter" => {
                            h.radius = num(i + 1)? / 2.0;
                            i += 2;
                        }
                        "pitch" => {
                            h.pitch = num(i + 1)?;
                            i += 2;
                        }
                        "turns" => {
                            h.turns = num(i + 1)?;
                            i += 2;
                        }
                        "height" => {
                            height = Some(num(i + 1)?);
                            i += 2;
                        }
                        "start" => {
                            h.start_deg = num(i + 1)?;
                            i += 2;
                        }
                        "cone" => {
                            h.cone_deg = num(i + 1)?;
                            i += 2;
                        }
                        "left" => {
                            h.right = false;
                            i += 1;
                        }
                        "right" => {
                            h.right = true;
                            i += 1;
                        }
                        "at" => {
                            h.origin = DVec3::new(num(i + 1)?, num(i + 2)?, num(i + 3)?);
                            i += 4;
                        }
                        "axis" => {
                            h.axis = DVec3::new(num(i + 1)?, num(i + 2)?, num(i + 3)?);
                            i += 4;
                        }
                        o => return Err(format!("unknown helix option '{o}'")),
                    }
                }
                if let Some(ht) = height {
                    if h.pitch.abs() < 1e-9 {
                        return Err("a helix with a height needs a pitch".into());
                    }
                    h.turns = ht / h.pitch.abs();
                }
                let c = self
                    .doc
                    .apply(Command::AddCurve {
                        def: rolidium_doc::CurveDef::Helix(h),
                    })
                    .map_err(|e| e.to_string())?;
                let id = c.created_curve.ok_or("the helix was not created")?;
                let len = self
                    .doc
                    .curve(id)
                    .and_then(|c| c.def.path().ok())
                    .map_or(0.0, |p| p.length);
                self.say(format!(
                    "curve {}: helix, length {len:.3} mm, {:.3} turns",
                    self.doc.curves().len(),
                    h.turns
                ));
            }
            "curves" => {
                let list: Vec<String> = self
                    .doc
                    .curves()
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        format!(
                            "curve {} '{}': {:.3} mm",
                            i + 1,
                            c.name,
                            c.def.path().map_or(0.0, |p| p.length)
                        )
                    })
                    .collect();
                for l in list {
                    self.say(l);
                }
            }
            "sweep" => {
                // sweep <region> (curve N | chain <sketch N> <shape N>) [auto|new|add|cut] [rounded]
                let region_label = num(1)? as usize;
                let sk = self.sketch.ok_or("draw the profile in a sketch first")?;
                let path = match *w.get(2).ok_or("sweep needs 'curve N' or 'chain S E'")? {
                    "curve" => {
                        let n = num(3)? as usize;
                        let c = self
                            .doc
                            .curves()
                            .get(n.wrapping_sub(1))
                            .ok_or(format!("there is no curve {n}"))?;
                        rolidium_doc::SweepPath::Curve(c.id)
                    }
                    "chain" => {
                        let (sn, en) = (num(3)? as usize, num(4)? as usize);
                        let sd = self
                            .doc
                            .sketches()
                            .get(sn.wrapping_sub(1))
                            .ok_or(format!("there is no sketch {sn}"))?;
                        let seed = sd
                            .sketch
                            .entities()
                            .get(en.wrapping_sub(1))
                            .map(|e| e.0)
                            .ok_or(format!("there is no shape {en}"))?;
                        rolidium_doc::SweepPath::Sketch {
                            sketch: sd.id,
                            entities: rolidium_doc::sketch_chain(&sd.sketch, seed),
                        }
                    }
                    o => return Err(format!("unknown path '{o}'")),
                };
                let mut mode = rolidium_doc::SweepMode::Auto;
                let mut rounded = false;
                for o in &w[3..] {
                    match *o {
                        "auto" => mode = rolidium_doc::SweepMode::Auto,
                        "new" => mode = rolidium_doc::SweepMode::NewBody,
                        "add" => mode = rolidium_doc::SweepMode::Add,
                        "cut" => mode = rolidium_doc::SweepMode::Cut,
                        "rounded" => rounded = true,
                        _ => {}
                    }
                }
                let region = self.region_index(region_label)?;
                let t = std::time::Instant::now();
                let c = self
                    .doc
                    .apply(Command::Sweep {
                        profile: rolidium_doc::LoftRef::Region { sketch: sk, region },
                        path,
                        mode,
                        rounded,
                    })
                    .map_err(|e| e.to_string())?;
                if let Some(n) = &c.notice {
                    self.say(format!("note: {n}"));
                }
                let vol: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                self.say(format!(
                    "sweep: {:.1} ms, total volume {vol:.3} mm3, {} body(ies)",
                    t.elapsed().as_secs_f64() * 1000.0,
                    self.doc.bodies().len()
                ));
            }
            "combine" => {
                let op = match *w.get(1).ok_or("combine needs merge, cut or intersect")? {
                    "merge" => rolidium_doc::CombineOp::Merge,
                    "cut" => rolidium_doc::CombineOp::Cut,
                    "intersect" => rolidium_doc::CombineOp::Intersect,
                    o => return Err(format!("unknown operation '{o}'")),
                };
                let keep = w.contains(&"keep");
                // `tolerance <mm>`: the gap that a merge may fill (not a body number)
                let mut tolerance = 0.0f64;
                let mut body_words: Vec<&str> = Vec::new();
                let mut k = 2;
                while k < w.len() {
                    if w[k] == "tolerance" {
                        tolerance = w
                            .get(k + 1)
                            .and_then(|x| x.parse().ok())
                            .ok_or("tolerance needs a number in mm")?;
                        k += 2;
                    } else {
                        body_words.push(w[k]);
                        k += 1;
                    }
                }
                let nums: Vec<usize> = body_words.iter().filter_map(|x| x.parse().ok()).collect();
                if nums.len() < 2 {
                    return Err("combine needs a target and at least one tool (body numbers from 1)".into());
                }
                let id_of = |n: usize| self.body_by_number(n);
                let target = id_of(nums[0])?;
                let mut tools: Vec<_> = nums[1..].iter().map(|n| id_of(*n)).collect::<Result<_, _>>()?;
                // many bodies are merged by a tree of the bodies that touch (D141): the pairs first, then the pairs of the pairs, so that the big solid is not made again for every small body
                let backup = self.doc.clone();
                // the pairs that need a tolerance are noted over all the steps of this merge (a refusal names them)
                rolidium_doc::begin_merge_gaps();
                struct EndGaps;
                impl Drop for EndGaps {
                    fn drop(&mut self) {
                        rolidium_doc::end_merge_gaps();
                    }
                }
                let _end_gaps = EndGaps;
                if op == rolidium_doc::CombineOp::Merge && tools.len() >= 6 && !w.contains(&"sequential") {
                    let (merged, left) =
                        self.tree_merge(target, &tools, tolerance, keep, !w.contains(&"target_colors"))?;
                    let tree_done = merged;
                    tools = left;
                    if tools.is_empty() {
                        let vol: f64 = self
                            .doc
                            .bodies()
                            .iter()
                            .filter_map(|b| b.solid.volume().ok())
                            .sum();
                        self.say(format!(
                            "combine: {} body(ies), total volume {vol:.3} mm3 (a tree merge: {tree_done} bodies joined in groups that touch)",
                            self.doc.bodies().len()
                        ));
                        return Ok(());
                    }
                }
                let c = self
                    .apply_offered(Command::Combine {
                        tolerance,
                        target,
                        tools,
                        op,
                        keep_tools: keep,
                        source_colors: !w.contains(&"target_colors"),
                    })
                    .inspect_err(|_| {
                        // the groups that were merged before are undone: a merge is one step that works or leaves the model as it was
                        self.doc = backup.clone();
                    })?;
                if let Some(n) = &c.notice {
                    self.say(format!("note: {n}"));
                }
                self.say_split(&c.split);
                let vol: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                self.say(format!(
                    "combine: {} body(ies), total volume {vol:.3} mm3",
                    self.doc.bodies().len()
                ));
            }
            "features" => {
                let id = self.first_body()?;
                let rows: Vec<String> = self
                    .doc
                    .body(id)
                    .unwrap()
                    .features
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        format!(
                            "feature {i}: {:?} {} mm, {} face(s)",
                            f.kind,
                            f.size,
                            f.faces.len()
                        )
                    })
                    .collect();
                if rows.is_empty() {
                    self.say("no rounds or chamfers");
                }
                for r in rows {
                    self.say(r);
                }
            }
            "edit-feature" => {
                let idx = num(1)? as usize;
                let size = num(2)?;
                let id = self.first_body()?;
                let face = self
                    .doc
                    .body(id)
                    .unwrap()
                    .features
                    .get(idx)
                    .and_then(|f| f.faces.first().copied())
                    .ok_or_else(|| format!("there is no round or chamfer number {idx}"))?;
                let t = std::time::Instant::now();
                self.doc
                    .apply(Command::EditBlend {
                        body: id,
                        face,
                        size,
                        chain: true,
                    })
                    .map_err(|e| e.to_string())?;
                let ms = t.elapsed().as_secs_f64() * 1e3;
                let s = &self.doc.body(id).unwrap().solid;
                self.say(format!(
                    "edit-feature {idx} {size}: {ms:.1} ms, volume {:.3} mm3, {} faces",
                    s.volume().map_err(|e| e.to_string())?,
                    s.face_count()
                ));
            }
            "sketch" => {
                let sel = w.get(1).ok_or("sketch needs 'xy' or a face selector")?;
                if *sel == "xy" || *sel == "xz" || *sel == "yz" {
                    let pl = match *sel {
                        "xz" => PlaneDef::xz(),
                        "yz" => PlaneDef::yz(),
                        _ => PlaneDef::base(),
                    };
                    let off = w.get(2).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                    let pl = PlaneDef {
                        origin: pl.origin + pl.normal * off,
                        ..pl
                    };
                    self.plane = Some((pl, None));
                } else {
                    let id = self.first_body()?;
                    let solid = &self.doc.body(id).unwrap().solid;
                    let face = select_face(solid, sel)?;
                    let info = solid.face_info(face).map_err(|e| e.to_string())?;
                    // the plane of the face, the plane square to it through its axis, the plane through the axis of a cylindrical face (D175)
                    let kw = |k: &str| w.iter().position(|x| *x == k).and_then(|i| w.get(i + 1)).copied();
                    let how = kw("plane").unwrap_or("face");
                    let angle = match kw("angle") {
                        Some(a) => a
                            .parse::<f64>()
                            .map_err(|_| format!("angle '{a}' is not a number"))?,
                        None => 0.0,
                    };
                    let turn =
                        |axis: DVec3, v: DVec3| glam::DQuat::from_axis_angle(axis, angle.to_radians()) * v;
                    let plane = match (info.kind, how) {
                        (FaceKind::Plane, "face") => (PlaneDef::from_face(info.origin, info.normal), Some(id)),
                        (FaceKind::Plane, "square") => {
                            let n = info.normal.normalize();
                            let a = face_axis_point(solid, face, info.origin, n);
                            let d = turn(n, PlaneDef::first_axis(n));
                            (PlaneDef::through(a, n.cross(d)), None)
                        }
                        (FaceKind::Cylinder, "axis") => {
                            let ax = info.normal.normalize();
                            let d = turn(ax, PlaneDef::first_axis(ax));
                            (PlaneDef::through(info.origin, ax.cross(d)), None)
                        }
                        (FaceKind::Plane, _) => return Err(format!("face {sel} is flat: plane must be face or square, not {how}")),
                        _ => {
                            return Err(format!(
                                "face {sel} is not flat (it is a {:?}); a sketch can be drawn on a flat face (plane face or square) or on the plane through the axis of a cylindrical face (plane axis). The numbers of faces change after every operation: ask describe_model again or pick the face by a query (+z, +z@3, -x/largest). The flat faces now: {}",
                                info.kind,
                                planar_faces_text(solid, 12)
                            ))
                        }
                    };
                    self.plane = Some(plane);
                }
                self.sketch = None;
                let pl = self.plane.map(|p| p.0).unwrap_or_else(PlaneDef::base);
                let f = |v: DVec3| format!("({:.3}, {:.3}, {:.3})", v.x + 0.0, v.y + 0.0, v.z + 0.0);
                self.say(format!(
                    "sketch on {sel}: sketch point (0, 0) is at {}, sketch x axis = {}, sketch y axis = {}, normal = {}",
                    f(pl.origin),
                    f(pl.x_dir),
                    f(pl.y_dir()),
                    f(pl.normal)
                ));
            }
            "line" | "axis" | "rect" | "circle" | "arc" => {
                let entity = match w[0] {
                    "arc" => Entity::arc_through(
                        DVec2::new(num(1)?, num(2)?),
                        DVec2::new(num(3)?, num(4)?),
                        DVec2::new(num(5)?, num(6)?),
                    )
                    .ok_or("the three points of an arc must not lie in a line")?,
                    "line" => Entity::Line {
                        a: DVec2::new(num(1)?, num(2)?),
                        b: DVec2::new(num(3)?, num(4)?),
                    },
                    "axis" => Entity::Axis {
                        a: DVec2::new(num(1)?, num(2)?),
                        b: DVec2::new(num(3)?, num(4)?),
                    },
                    "rect" => Entity::Rect {
                        a: DVec2::new(num(1)?, num(2)?),
                        b: DVec2::new(num(3)?, num(4)?),
                    },
                    _ => Entity::Circle {
                        center: DVec2::new(num(1)?, num(2)?),
                        radius: num(3)? / 2.0,
                    },
                };
                let target = match (self.sketch, self.plane) {
                    (Some(id), _) if self.doc.sketch(id).is_some() => SketchTarget::Existing(id),
                    (_, Some((plane, body))) => SketchTarget::New { plane, body },
                    _ => return Err("choose a plane first with 'sketch xy' or 'sketch top'".into()),
                };
                let c = self
                    .doc
                    .apply(Command::AddEntity { target, entity })
                    .map_err(|e| e.to_string())?;
                if let Some(id) = c.created_sketch {
                    self.sketch = Some(id);
                }
                self.say(format!("{} added", w[0]));
            }
            "regions" => {
                let list = self.region_list()?;
                if list.is_empty() {
                    self.say("no closed regions");
                }
                for r in regions::describe_list(&list) {
                    self.say(r);
                }
            }
            "pull-region" => {
                if w.contains(&"regions") {
                    // pull-region <distance> [mode] regions <label> <label> ...: several regions of the current sketch by the same distance, one step
                    // (N circles of a sketch are N holes cut at once)
                    let id = self.sketch.ok_or("there is no current sketch")?;
                    let d = num(1)?;
                    let m = match w.get(2) {
                        Some(&"regions") | None => PullMode::Auto,
                        Some(_) => mode(2)?,
                    };
                    let rp = w.iter().position(|t| *t == "regions").unwrap();
                    let mut items = Vec::new();
                    for t in &w[rp + 1..] {
                        let label: usize = t.parse().map_err(|_| format!("'{t}' is not a region label"))?;
                        let region = self.region_index(label)?;
                        items.push(rolidium_doc::PullItem::Region { sketch: id, region });
                    }
                    if items.is_empty() {
                        return Err("'regions' needs the labels of the regions".into());
                    }
                    let n = items.len();
                    let c = self.apply_offered(Command::PullMany {
                        items,
                        distance: d,
                        mode: m,
                    })?;
                    self.say(format!("pull-region: {n} regions by {d} mm in one step"));
                    self.say_split(&c.split);
                    if let Some(n) = c.notice.clone() {
                        self.say(n);
                    }
                    return Ok(());
                }
                let id = self.sketch.ok_or("there is no current sketch")?;
                let region = self.region_index(num(1)? as usize)?;
                let d = num(2)?;
                let t = std::time::Instant::now();
                let c = self.apply_offered(Command::PullRegion {
                    sketch: id,
                    region,
                    distance: d,
                    mode: mode(3)?,
                })?;
                let ms = t.elapsed().as_secs_f64() * 1e3;
                let vol: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                self.say(format!(
                    "pull-region {region} {d}: {ms:.1} ms, total volume {vol:.3} mm3, {} body(ies)",
                    self.doc.bodies().len()
                ));
                self.say_split(&c.split);
                if let Some(n) = c.notice.clone() {
                    self.say(n);
                }
            }
            "duplicate" => {
                // duplicate [count n] [dx a] [dy b] [dz c] [axis x|y|z] [angle d] [pivot x y z]
                let ids = self.scope_bodies()?;
                let word = |name: &str| w.iter().position(|t| *t == name);
                let value = |name: &str| -> Result<f64, String> {
                    match word(name) {
                        Some(i) => num(i + 1),
                        None => Ok(0.0),
                    }
                };
                let count = match word("count") {
                    Some(i) => num(i + 1)?.round().max(1.0) as usize,
                    None => 1,
                };
                let shift = DVec3::new(value("dx")?, value("dy")?, value("dz")?);
                let angle = value("angle")?.to_radians();
                let axis = match word("axis").and_then(|i| w.get(i + 1)).copied() {
                    None => DVec3::Z,
                    Some("x") => DVec3::X,
                    Some("y") => DVec3::Y,
                    Some("z") => DVec3::Z,
                    Some(o) => return Err(format!("unknown axis '{o}'")),
                };
                let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
                for id in &ids {
                    let p = self
                        .doc
                        .body(*id)
                        .ok_or("the body is gone")?
                        .solid
                        .props()
                        .map_err(|e| e.to_string())?;
                    lo = lo.min(p.min);
                    hi = hi.max(p.max);
                }
                let pivot = match word("pivot") {
                    Some(i) => DVec3::new(num(i + 1)?, num(i + 2)?, num(i + 3)?),
                    None => (lo + hi) * 0.5,
                };
                let before: Vec<BodyId> = self.doc.bodies().iter().map(|b| b.id).collect();
                let originals = self.doc.copies_of(&ids);
                let mut copies = Vec::new();
                for k in 1..=count {
                    for o in &originals {
                        let mut c = o.clone();
                        c.translation = shift * k as f64;
                        c.pivot = pivot;
                        c.axis = axis;
                        c.angle = angle * k as f64;
                        copies.push(c);
                    }
                }
                let t0 = std::time::Instant::now();
                self.doc
                    .apply(Command::AddCopies { copies, group: None })
                    .map_err(|e| e.to_string())?;
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                self.sync_numbers();
                let made: Vec<BodyId> = self
                    .doc
                    .bodies()
                    .iter()
                    .map(|b| b.id)
                    .filter(|id| !before.contains(id))
                    .collect();
                let mut rows = Vec::new();
                for id in made.iter().take(12) {
                    let b = self.doc.body(*id).ok_or("the body is gone")?;
                    let p = b.solid.props().map_err(|e| e.to_string())?;
                    rows.push(format!(
                        "body {} '{}' box {:.3} {:.3} {:.3} .. {:.3} {:.3} {:.3}",
                        self.body_label(*id),
                        b.name,
                        p.min.x,
                        p.min.y,
                        p.min.z,
                        p.max.x,
                        p.max.y,
                        p.max.z
                    ));
                }
                self.say(format!(
                    "duplicate: {} copies made in {ms:.1} ms: {}{}",
                    made.len(),
                    rows.join("; "),
                    if made.len() > rows.len() { "; ..." } else { "" }
                ));
            }
            "move" | "rotate" => {
                let ids = self.scope_bodies()?;
                let before: Vec<BodyId> = self.doc.bodies().iter().map(|b| b.id).collect();
                let copy = w.last() == Some(&"copy");
                let mut pivot_given: Option<DVec3> = None;
                if let Some(i) = w.iter().position(|t| *t == "pivot") {
                    pivot_given = Some(DVec3::new(num(i + 1)?, num(i + 2)?, num(i + 3)?));
                }
                let (translation, axis, angle) = if w[0] == "move" {
                    (DVec3::new(num(1)?, num(2)?, num(3)?), DVec3::Z, 0.0)
                } else {
                    let axis = match *w.get(1).ok_or("rotate needs an axis (x, y or z) and an angle")? {
                        "x" => DVec3::X,
                        "y" => DVec3::Y,
                        "z" => DVec3::Z,
                        o => return Err(format!("unknown axis '{o}'")),
                    };
                    (DVec3::ZERO, axis, num(2)?.to_radians())
                };
                // the centre of the box of all the bodies moved (of the one body: its own centre)
                let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
                for id in &ids {
                    let p = self
                        .doc
                        .body(*id)
                        .ok_or("the body is gone")?
                        .solid
                        .props()
                        .map_err(|e| e.to_string())?;
                    lo = lo.min(p.min);
                    hi = hi.max(p.max);
                }
                let pivot = pivot_given.unwrap_or((lo + hi) * 0.5);
                self.doc
                    .apply(Command::Move {
                        bodies: ids.clone(),
                        translation,
                        pivot,
                        axis,
                        angle,
                        copy,
                    })
                    .map_err(|e| e.to_string())?;
                self.sync_numbers();
                // the bodies that were moved (or the copies that were made), with their boxes: what the person asked for, not the last body of the document
                let result: Vec<BodyId> = if copy {
                    self.doc
                        .bodies()
                        .iter()
                        .map(|b| b.id)
                        .filter(|id| !before.contains(id))
                        .collect()
                } else {
                    ids
                };
                let mut rows = Vec::new();
                for id in result.iter().take(6) {
                    let b = self.doc.body(*id).ok_or("the body is gone")?;
                    let p = b.solid.props().map_err(|e| e.to_string())?;
                    rows.push(format!(
                        "body {} '{}' box {:.3} {:.3} {:.3} .. {:.3} {:.3} {:.3}",
                        self.body_label(*id),
                        b.name,
                        p.min.x,
                        p.min.y,
                        p.min.z,
                        p.max.x,
                        p.max.y,
                        p.max.z
                    ));
                }
                let more = if result.len() > 6 {
                    format!("; and {} more", result.len() - 6)
                } else {
                    String::new()
                };
                self.say(format!(
                    "{}{}: {} body(ies): {}{more}",
                    w[0],
                    if copy { " copy" } else { "" },
                    result.len(),
                    rows.join("; ")
                ));
            }
            "revolve" => {
                let id = self.sketch.ok_or("there is no current sketch")?;
                // `axis-of S N` (a line or an auxiliary axis of the sketch S, shape N) stands for the axis
                let expanded: Vec<String> = if w.contains(&"axis-of") {
                    self.expand_sketch_lines(&w)?
                } else {
                    w.iter().map(|t| t.to_string()).collect()
                };
                let w: Vec<&str> = expanded.iter().map(String::as_str).collect();
                let num = |i: usize| -> Result<f64, String> {
                    w.get(i)
                        .ok_or_else(|| "a number is missing".to_string())?
                        .parse::<f64>()
                        .map_err(|_| format!("'{}' is not a number", w[i]))
                };
                let region = self.region_index(num(1)? as usize)?;
                let mut next = 3;
                let (mut axis_point, axis) = (
                    DVec3::ZERO,
                    match *w.get(2).ok_or("revolve needs an axis (x, y or z)")? {
                        "x" => DVec3::X,
                        "y" => DVec3::Y,
                        "z" => DVec3::Z,
                        t if t.parse::<f64>().is_ok() => {
                            next = 5;
                            DVec3::new(num(2)?, num(3)?, num(4)?)
                        }
                        o => return Err(format!("unknown axis '{o}'")),
                    },
                );
                if w.get(next) == Some(&"through") {
                    axis_point = DVec3::new(num(next + 1)?, num(next + 2)?, num(next + 3)?);
                    next += 4;
                }
                let angle = num(next)?.to_radians();
                let mode = match w.get(next + 1).copied() {
                    None | Some("auto") => PullMode::Auto,
                    Some("add") => PullMode::Add,
                    Some("cut") => PullMode::Cut,
                    Some("new") => PullMode::New,
                    Some(o) => return Err(format!("unknown mode '{o}'")),
                };
                self.doc
                    .apply(Command::Revolve {
                        sketch: id,
                        region,
                        axis_point,
                        axis_dir: axis,
                        angle,
                        mode,
                    })
                    .map_err(|e| e.to_string())?;
                let vol: f64 = self
                    .doc
                    .bodies()
                    .iter()
                    .filter_map(|b| b.solid.volume().ok())
                    .sum();
                self.say(format!(
                    "revolve: total volume {vol:.3} mm3, {} body(ies)",
                    self.doc.bodies().len()
                ));
            }
            "save" => {
                let path = w
                    .get(1)
                    .map(PathBuf::from)
                    .or_else(|| self.file.clone())
                    .ok_or("save needs a file name")?;
                if !self.target_bodies.is_empty() {
                    // only the bodies of the list are written; the document and its file name stay as they are
                    let keep = self.scope_bodies()?;
                    let part = document_with_only(&self.doc, &keep)?;
                    rolidium_doc::file::save_file(&part, &path, None, env!("CARGO_PKG_VERSION"))
                        .map_err(|e| e.to_string())?;
                    self.say(format!(
                        "saved {} with {} of {} bodies (the document in the window is not changed)",
                        path.display(),
                        keep.len(),
                        self.doc.bodies().len()
                    ));
                    return Ok(());
                }
                rolidium_doc::file::save_file(&self.doc, &path, None, env!("CARGO_PKG_VERSION"))
                    .map_err(|e| e.to_string())?;
                self.doc.mark_saved();
                self.say(format!("saved {}", path.display()));
                self.file = Some(path);
            }
            "open" => {
                let path = PathBuf::from(w.get(1).ok_or("open needs a file name")?);
                self.open_file(&path)?;
            }
            "import-step" => {
                let path = w.get(1).ok_or("import-step needs a file name")?;
                let data = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
                let (solids, skipped) = Solid::read_step_all_named(&data).map_err(|e| e.to_string())?;
                for s in &skipped {
                    self.say(format!("skipped: {s}"));
                }
                let n = solids.len();
                if n > 0 {
                    self.doc
                        .apply(Command::AddNamedSolids { solids })
                        .map_err(|e| e.to_string())?;
                }
                self.say(format!(
                    "import-step: {n} body(ies) added, {} skipped",
                    skipped.len()
                ));
            }
            "undo" => {
                if !self.doc.undo() {
                    return Err("nothing to undo".into());
                }
                self.say("undo");
            }
            "redo" => {
                if !self.doc.redo() {
                    return Err("nothing to redo".into());
                }
                self.say("redo");
            }
            "measure" => {
                // measure <element> <element>      element: point x y z | face <sel> | edge #N
                let id = self.first_body()?;
                let solid = self.doc.body(id).unwrap().solid.clone();
                let mut k = 1;
                let mut elems: Vec<rolidium_kernel::Elem> = Vec::new();
                let mut texts = Vec::new();
                while k < w.len() {
                    match w[k] {
                        "point" => {
                            elems.push(rolidium_kernel::Elem::Point(DVec3::new(
                                num(k + 1)?,
                                num(k + 2)?,
                                num(k + 3)?,
                            )));
                            texts.push(format!("point {} {} {}", w[k + 1], w[k + 2], w[k + 3]));
                            k += 4;
                        }
                        "face" => {
                            let sel = w.get(k + 1).ok_or("face needs a selector")?;
                            elems.push(rolidium_kernel::Elem::Face(&solid, select_face(&solid, sel)?));
                            texts.push(format!("face {sel}"));
                            k += 2;
                        }
                        "edge" => {
                            let sel = w
                                .get(k + 1)
                                .and_then(|s| s.strip_prefix('#'))
                                .ok_or("edge needs #index")?;
                            let i: u32 = sel.parse().map_err(|_| "bad edge index".to_string())?;
                            if i as usize >= solid.edge_count() {
                                return Err(format!("no edge #{i}"));
                            }
                            elems.push(rolidium_kernel::Elem::Edge(&solid, rolidium_kernel::EdgeId(i)));
                            texts.push(format!("edge #{i}"));
                            k += 2;
                        }
                        other => return Err(format!("unknown element '{other}' (point, face, edge)")),
                    }
                }
                if elems.len() != 2 {
                    return Err("measure needs two elements".into());
                }
                let m = rolidium_kernel::measure(&elems[0], &elems[1]).map_err(|e| e.to_string())?;
                let mut line = format!(
                    "measure {} / {}: distance {:.3} mm (dx {:.3}, dy {:.3}, dz {:.3})",
                    texts[0], texts[1], m.distance, m.delta.x, m.delta.y, m.delta.z
                );
                if let Some(d) = m.parallel_distance {
                    line += &format!(", parallel faces {d:.3} mm apart");
                }
                if let Some(a) = m.angle {
                    line += &format!(", angle {:.3} deg", a.degrees);
                }
                if let Some((d, _, _)) = m.axes_distance {
                    line += &format!(", axes {d:.3} mm apart");
                }
                self.say(line);
            }
            "material" => {
                // material <name|density g/cm3> [document]: a name of the list (the same list as the strength analysis: steel S235, aluminium 6061-T6, PLA ...; `steel` and `aluminium` too)
                // for the body (or the bodies), or for the whole document with `document`
                let what = w.get(1).ok_or("material needs a name or a density (g/cm3)")?;
                let material = match rolidium_doc::Material::named(what) {
                    Some(m) => m,
                    None => {
                        let d: f64 = what.replace(',', ".").parse().map_err(|_| {
                            format!(
                                "unknown material '{what}'; the materials are: {}, or a density in g/cm3",
                                rolidium_materials::all()
                                    .iter()
                                    .map(|m| m.name.clone())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        })?;
                        rolidium_doc::Material {
                            name: "custom".into(),
                            density: d,
                        }
                    }
                };
                if w.contains(&"document") {
                    self.doc
                        .apply(Command::SetDocumentMaterial {
                            material: Some(material.clone()),
                        })
                        .map_err(|e| e.to_string())?;
                    self.say(format!(
                        "material of the document {} ({} g/cm3): every body and every new body",
                        material.name, material.density
                    ));
                } else {
                    let ids = self.scope_bodies()?;
                    // one step for all of them
                    self.doc
                        .apply(Command::SetBodiesMaterial {
                            bodies: ids.clone(),
                            material: Some(material.clone()),
                        })
                        .map_err(|e| e.to_string())?;
                    self.say(format!("material {} for {} body(ies)", material.name, ids.len()));
                }
            }
            "mass" => {
                let rows: Vec<String> = self
                    .doc
                    .bodies()
                    .iter()
                    .map(|b| {
                        let m = b.material_or_default();
                        format!(
                            "body {} '{}': mass {:.3} g ({} {} g/cm3)",
                            self.body_label(b.id),
                            b.name,
                            b.mass_g().unwrap_or(f64::NAN),
                            m.name,
                            m.density
                        )
                    })
                    .collect();
                for r in rows {
                    self.say(r);
                }
            }
            "info" => {
                let rows: Vec<String> = self
                    .doc
                    .bodies()
                    .iter()
                    .map(|b| {
                        let p = b.solid.props().ok();
                        format!(
                            "body {} '{}': {} faces, volume {:.3}, valid {}",
                            self.body_label(b.id),
                            b.name,
                            b.solid.face_count(),
                            p.map(|p| p.volume).unwrap_or(f64::NAN),
                            b.solid.is_valid()
                        )
                    })
                    .collect();
                for r in rows {
                    self.say(r);
                }
                let meshes: Vec<String> = self
                    .doc
                    .meshes()
                    .iter()
                    .map(|m| {
                        format!(
                            "mesh {} '{}': {} triangles, {}{}",
                            m.id,
                            m.name,
                            m.mesh.triangles.len(),
                            rolidium_mesh::check::size_text(&m.mesh),
                            if m.visible { "" } else { " (hidden)" }
                        )
                    })
                    .collect();
                for r in meshes {
                    self.say(r);
                }
            }
            "export-stl" => {
                let path = w.get(1).ok_or("export-stl needs a file name")?;
                // `body N` exports that body, else all bodies go into one file
                let ids: Vec<BodyId> = if self.target_body.is_some() {
                    self.scope_bodies()?
                } else {
                    self.doc.bodies().iter().map(|b| b.id).collect()
                };
                // the meshes (STL) of the document go with the solids as they are (not when one body is asked for)
                let with_meshes = self.target_body.is_none() && !self.doc.meshes().is_empty();
                if ids.is_empty() && !with_meshes {
                    self.first_body()?;
                }
                let (mut dev, mut ang, mut ascii) = (0.02_f64, 10.0_f64, false);
                let mut k = 2;
                while k < w.len() {
                    match w[k] {
                        "--deviation" => {
                            dev = w
                                .get(k + 1)
                                .and_then(|v| v.parse().ok())
                                .ok_or("--deviation needs a number (mm)")?;
                            k += 1;
                        }
                        "--angle" => {
                            ang = w
                                .get(k + 1)
                                .and_then(|v| v.parse().ok())
                                .ok_or("--angle needs a number (degrees)")?;
                            k += 1;
                        }
                        "--ascii" => ascii = true,
                        "--binary" => ascii = false,
                        other => return Err(format!("unknown option '{other}'")),
                    }
                    k += 1;
                }
                if !(0.001..=10.0).contains(&dev) || !(1.0..=90.0).contains(&ang) {
                    return Err("deviation must be 0.001..10 mm and angle 1..90 degrees".into());
                }
                let mut mesh = rolidium_kernel::Mesh::default();
                let mut coarser: Vec<String> = Vec::new();
                for id in &ids {
                    let b = self.doc.body(*id).unwrap();
                    let (m, used, open) = b
                        .solid
                        .mesh_closed(dev, ang.to_radians())
                        .map_err(|e| e.to_string())?;
                    if open > 0 {
                        // a file with holes is never written
                        return Err(format!(
                            "The mesh of body {} '{}' has {open} open edge(s) at the deviation {dev} mm and at the coarser ones up to {used} mm, so no file was written (a file with holes would not print). \
Try a deviation of 0.02 to 0.1 mm, or a larger angle, or check the body (describe_model shows valid=false for a broken body).",
                            self.body_label(*id),
                            b.name
                        ));
                    }
                    if used > dev {
                        coarser.push(format!("body {} '{}': {used} mm", self.body_label(*id), b.name));
                    }
                    mesh.append(&m);
                }
                if !coarser.is_empty() {
                    self.say(format!(
                        "the mesh at {dev} mm had holes, so a coarser deviation was used: {}",
                        coarser.join("; ")
                    ));
                }
                if with_meshes {
                    for m in self.doc.meshes().iter().filter(|m| m.visible) {
                        let base = mesh.positions.len() as u32;
                        mesh.positions
                            .extend(m.mesh.positions.iter().map(|p| glam::Vec3::new(p[0], p[1], p[2])));
                        mesh.normals
                            .extend(std::iter::repeat_n(glam::Vec3::ZERO, m.mesh.positions.len()));
                        for t in &m.mesh.triangles {
                            mesh.indices.extend([t[0] + base, t[1] + base, t[2] + base]);
                            mesh.tri_face.push(0);
                        }
                    }
                }
                let mut f = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
                if ascii {
                    mesh.write_stl_ascii(&mut f).map_err(|e| e.to_string())?;
                } else {
                    mesh.write_stl_binary(&mut f).map_err(|e| e.to_string())?;
                }
                f.flush().map_err(|e| e.to_string())?;
                self.say(format!("wrote {path} ({} triangles)", mesh.triangle_count()));
            }
            "export-3mf" => {
                let path = w.get(1).ok_or("export-3mf needs a file name")?;
                // `body N` or `bodies N M ...` export those, else all the bodies go into one file as objects of their own
                let ids: Vec<BodyId> = if self.target_body.is_some() {
                    self.scope_bodies()?
                } else {
                    self.doc
                        .bodies()
                        .iter()
                        .filter(|b| b.visible)
                        .map(|b| b.id)
                        .collect()
                };
                if ids.is_empty() {
                    self.first_body()?;
                }
                let (mut dev, mut ang) = (0.02_f64, 10.0_f64);
                let mut k = 2;
                while k < w.len() {
                    match w[k] {
                        "--deviation" => {
                            dev = w
                                .get(k + 1)
                                .and_then(|v| v.parse().ok())
                                .ok_or("--deviation needs a number (mm)")?;
                            k += 1;
                        }
                        "--angle" => {
                            ang = w
                                .get(k + 1)
                                .and_then(|v| v.parse().ok())
                                .ok_or("--angle needs a number (degrees)")?;
                            k += 1;
                        }
                        other => return Err(format!("unknown option '{other}'")),
                    }
                    k += 1;
                }
                if !(0.001..=10.0).contains(&dev) || !(1.0..=90.0).contains(&ang) {
                    return Err("deviation must be 0.001..10 mm and angle 1..90 degrees".into());
                }
                let to_byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                let rgb = |c: [f32; 3]| [to_byte(c[0]), to_byte(c[1]), to_byte(c[2])];
                struct Made {
                    name: String,
                    positions: Vec<[f32; 3]>,
                    triangles: Vec<[u32; 3]>,
                    color: [u8; 3],
                    tri_colors: Vec<Option<[u8; 3]>>,
                }
                let mut made: Vec<Made> = Vec::new();
                let mut coarser: Vec<String> = Vec::new();
                for id in &ids {
                    let b = self.doc.body(*id).unwrap();
                    let (m, used, open) = b
                        .solid
                        .mesh_closed(dev, ang.to_radians())
                        .map_err(|e| e.to_string())?;
                    if open > 0 {
                        return Err(format!(
                            "The mesh of body {} '{}' has {open} open edge(s) at the deviation {dev} mm and at the coarser ones up to {used} mm, so no file was written (a file with holes would not print). \
Try a deviation of 0.02 to 0.1 mm, or check the body (describe_model shows valid=false for a broken body).",
                            self.body_label(*id),
                            b.name
                        ));
                    }
                    if used > dev {
                        coarser.push(format!("body {} '{}': {used} mm", self.body_label(*id), b.name));
                    }
                    let faces = self.doc.face_colors_of(*id);
                    let tri_colors: Vec<Option<[u8; 3]>> = m
                        .tri_face
                        .iter()
                        .map(|f| faces.iter().find(|(x, _)| x == f).map(|(_, c)| rgb(*c)))
                        .collect();
                    made.push(Made {
                        name: b.name.clone(),
                        positions: m.positions.iter().map(|p| [p.x, p.y, p.z]).collect(),
                        triangles: m.indices.as_chunks::<3>().0.to_vec(),
                        color: rgb(b.color),
                        tri_colors,
                    });
                }
                if !coarser.is_empty() {
                    self.say(format!(
                        "the mesh at {dev} mm had holes, so a coarser deviation was used: {}",
                        coarser.join("; ")
                    ));
                }
                let parts: Vec<rolidium_mesh::threemf::OutPart> = made
                    .iter()
                    .map(|m| rolidium_mesh::threemf::OutPart {
                        name: &m.name,
                        positions: &m.positions,
                        triangles: &m.triangles,
                        color: m.color,
                        triangle_colors: if m.tri_colors.iter().any(|c| c.is_some()) {
                            &m.tri_colors
                        } else {
                            &[]
                        },
                    })
                    .collect();
                let bytes = rolidium_mesh::threemf::write(&parts)?;
                std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
                let coloured: usize = made
                    .iter()
                    .map(|m| m.tri_colors.iter().filter(|c| c.is_some()).count())
                    .sum();
                self.say(format!(
                    "wrote {path}: {} object(s), {} triangles, {} bytes{}",
                    made.len(),
                    made.iter().map(|m| m.triangles.len()).sum::<usize>(),
                    bytes.len(),
                    if coloured > 0 {
                        format!(", {coloured} triangles with a colour of their own")
                    } else {
                        String::new()
                    }
                ));
            }
            "export-step" => {
                let path = w.get(1).ok_or("export-step needs a file name")?;
                // `body N` exports that body, else all bodies go into one file
                let solids: Vec<(Solid, String)> = if self.target_body.is_some() {
                    self.scope_bodies()?
                        .iter()
                        .filter_map(|id| self.doc.body(*id))
                        .map(|b| (b.solid.clone(), b.name.clone()))
                        .collect()
                } else {
                    self.doc
                        .bodies()
                        .iter()
                        .map(|b| (b.solid.clone(), b.name.clone()))
                        .collect()
                };
                if solids.is_empty() {
                    self.first_body()?;
                }
                let data = Solid::write_step_named(&solids).map_err(|e| e.to_string())?;
                std::fs::write(path, data).map_err(|e| e.to_string())?;
                self.say(format!("wrote {path}"));
            }
            "render" => {
                let path = w.get(1).ok_or("render needs a file name")?;
                let (mut width, mut height) = (800u32, 600u32);
                let mut view = StandardView::Isometric;
                let mut rest = &w[2..];
                // the X-ray view and a section: `xray`, `section x|y|z <position> [flip]` after the view
                self.render_xray = rest.contains(&"xray");
                self.render_clip = None;
                if let Some(i) = rest.iter().position(|t| *t == "section") {
                    let axis = match rest.get(i + 1) {
                        Some(&"x") => [1.0f32, 0.0, 0.0],
                        Some(&"y") => [0.0, 1.0, 0.0],
                        Some(&"z") => [0.0, 0.0, 1.0],
                        _ => return Err("section needs x, y or z and a position".into()),
                    };
                    let pos: f32 = rest
                        .get(i + 2)
                        .and_then(|t| t.replace(',', ".").parse().ok())
                        .ok_or("section needs a position in mm")?;
                    let sign = if rest.contains(&"flip") { -1.0 } else { 1.0 };
                    // what lies on the side of the normal beyond the position stays
                    self.render_clip = Some([axis[0] * sign, axis[1] * sign, axis[2] * sign, -pos * sign]);
                    rest = &rest[..i];
                }
                let rest_xray: Vec<&str> = rest.iter().copied().filter(|t| *t != "xray").collect();
                let mut rest = &rest_xray[..];
                if rest.len() >= 2 {
                    if let (Ok(a), Ok(b)) = (rest[0].parse(), rest[1].parse()) {
                        width = a;
                        height = b;
                        rest = &rest[2..];
                    }
                }
                if let Some(v) = rest.first() {
                    view = match *v {
                        "iso" => StandardView::Isometric,
                        "top" => StandardView::Top,
                        "bottom" => StandardView::Bottom,
                        "front" => StandardView::Front,
                        "back" => StandardView::Back,
                        "left" => StandardView::Left,
                        "right" => StandardView::Right,
                        other => return Err(format!("unknown view '{other}'")),
                    };
                }
                self.render_png(Path::new(path), width, height, view)?;
            }
            "import-stl" | "mesh-info" | "mesh-check" | "mesh-to-doc" => {
                self.run_mesh_command(&w)?;
            }
            "mesh-repair" | "mesh-regions" | "mesh-pull" => {
                self.run_mesh_command(&w)?;
            }
            "mesh-hole" | "mesh-undo" | "mesh-redo" => {
                self.run_mesh_command(&w)?;
            }
            "mesh-scale" | "mesh-move" | "mesh-rotate" => {
                self.run_mesh_command(&w)?;
            }
            "mesh-mirror" | "mesh-pattern" | "mesh-save" => {
                self.run_mesh_command(&w)?;
            }
            "mesh-open" | "export-mesh-stl" => {
                self.run_mesh_command(&w)?;
            }
            "linear-pattern" | "circular-pattern" | "mirror" | "links" | "shell" | "text" => {
                self.run_links_command(&w)?;
            }
            "repeat-feature" | "move-feature" => {
                self.run_links_command(&w)?;
            }
            "edit-link" | "unlink" | "delete-link" | "group" | "groups" => {
                self.run_links_command(&w)?;
            }
            "move-to-group" | "ungroup" | "sketch-pattern" | "sketch-mirror" => {
                self.run_links_command(&w)?;
            }
            "cylinder" | "cone" | "color" | "face-color" | "visible" | "camera" | "caption" | "pace"
            | "xray" | "section" | "snapshot" | "camera-mode" => {
                self.run_scene_command(&w)?;
            }
            "collisions" | "topology" | "projected-area" => {
                self.run_check_command(&w)?;
            }
            "hole" => {
                self.run_hole_command(&w)?;
            }
            "spline" => {
                self.run_spline_command(&w)?;
            }
            "loft-sections" => {
                self.run_loft_sections(&w)?;
            }
            "offset-body" | "split-body" | "section-sketch" | "repair-faces" => {
                self.run_bodytools_command(&w)?;
            }
            "ellipse" | "superellipse" | "naca" | "profile-file" | "offset" | "polygon" | "star" | "slot"
            | "rounded-rect" | "annulus" => {
                self.run_curves_command(&w)?;
            }
            "move-shapes" | "copy-sketch" => {
                self.run_shapes_command(&w)?;
            }
            other => return Err(format!("unknown command '{other}'")),
        }
        Ok(())
    }

    fn ensure_gpu(&mut self) -> Result<(), String> {
        if self.gpu.is_none() {
            let (device, queue, info) = rolidium_render::headless_device().map_err(|e| e.to_string())?;
            let renderer = Renderer::new(&device, rolidium_render::wgpu::TextureFormat::Rgba8Unorm);
            let name = format!("{} ({:?})", info.name, info.device_type);
            self.gpu = Some((device, queue, renderer, name));
        }
        Ok(())
    }

    pub fn adapter_name(&self) -> Option<&str> {
        self.gpu.as_ref().map(|g| g.3.as_str())
    }

    pub fn render_png(&mut self, path: &Path, w: u32, h: u32, view: StandardView) -> Result<(), String> {
        self.ensure_gpu()?;
        let mut lo = glam::Vec3::splat(f32::MAX);
        let mut hi = glam::Vec3::splat(f32::MIN);
        // hidden bodies (the tools of holes that a pattern repeats) are not in the picture
        for b in self.doc.bodies().iter().filter(|b| b.visible) {
            let p = b.solid.props().map_err(|e| e.to_string())?;
            lo = lo.min(p.min.as_vec3());
            hi = hi.max(p.max.as_vec3());
        }
        if lo.x > hi.x {
            lo = glam::Vec3::splat(-50.0);
            hi = glam::Vec3::splat(50.0);
        }
        let mut camera = Camera::default();
        camera.set_view(view);
        camera.fit(lo, hi);
        // the meshes are made for this picture, like the window does for its zoom: under half a pixel from the exact shape
        let pixel_mm =
            2.0 * f64::from(camera.distance) * (f64::from(camera.fov_y) * 0.5).tan() / f64::from(h.max(1));
        let cap = (1_500_000 / self.doc.bodies().len().max(1)).clamp(20_000, 300_000);
        let meshes: Vec<_> = self
            .doc
            .bodies()
            .iter()
            .filter(|b| b.visible)
            .map(|b| {
                b.solid
                    .view_mesh(pixel_mm, cap, None)
                    .map(|m| (b.id, m, b.color, self.doc.face_colors_of(b.id)))
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<_, _>>()?;
        let (device, queue, renderer, _) = self.gpu.as_mut().unwrap();
        let draws: Vec<BodyDraw> = meshes
            .iter()
            .map(|(id, m, c, fc)| BodyDraw {
                id: *id,
                mesh: m,
                stamp: 0,
                face_colors: fc,
                color: *c,
            })
            .collect();
        renderer.set_bodies(device, &draws);
        let mut layers = Vec::new();
        let mut fills = Vec::new();
        let mut lines = Vec::new();
        for sk in self.doc.sketches() {
            for r in sk.sketch.regions() {
                fills.push(rolidium_render::region_geometry(&sk.plane, &r));
            }
            lines.extend(rolidium_render::sketch_lines(&sk.plane, &sk.sketch));
        }
        let refs: Vec<&rolidium_render::RegionGeom> = fills.iter().collect();
        layers.push(rolidium_render::fill_layer(&refs, [0.35, 0.65, 1.0, 0.22]));
        layers.push(rolidium_render::PreviewDraw {
            triangles: vec![],
            lines,
            color: [0.0; 4],
            line_color: [1.0, 0.85, 0.35, 1.0],
            ..Default::default()
        });
        renderer.set_layers(device, &layers);
        let grid = self.plane.map(|(p, _)| rolidium_render::GridPlane {
            origin: p.origin.as_vec3(),
            u: p.x_dir.as_vec3(),
            v: p.y_dir().as_vec3(),
        });
        let frame = Frame {
            camera,
            hover: 0,
            selected: vec![],
            body_marks: Vec::new(),
            size: [w, h],
            grid,
            render_ids: true,
            grid_levels: None,
            scene_radius: 0.0,
            xray: self.render_xray,
            xray_bodies: Vec::new(),
            xray_alpha: 0.0,
            hidden_bodies: Vec::new(),
            clip: self.render_clip,
        };
        let rgba = renderer
            .render_to_rgba(device, queue, &frame)
            .map_err(|e| e.to_string())?;
        let png = rolidium_render::encode_png(&rgba, w, h).map_err(|e| e.to_string())?;
        std::fs::write(path, png).map_err(|e| e.to_string())?;
        let name = self.gpu.as_ref().unwrap().3.clone();
        self.say(format!("wrote {} ({w}x{h}, adapter: {name})", path.display()));
        Ok(())
    }
}

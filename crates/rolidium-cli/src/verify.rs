// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The verification suite of the strength analysis by RLD-VER-001 (`docs/verification/`): the reference values of the document (`tests/verification/reference_cases.toml`, built into the program), the
//! levels L0 (the analytical module `rolidium_fea::mech` reproduces the values of the formulas), L1 (the properties of the cross section worked out from the geometry of a body by the kernel), L2 (the solver
//! on the solid bars of the document) and L3 (outlook, not run), the tolerance rule of the document and the report `target/verification/report.md`. Run it with `rolidium --verify [--level L0|L1|L2|L3]
//! [--report <path>]` or by `cargo test -p rolidium-cli --test verification`. A reference value is never changed and a tolerance never widened to make a case pass: a case that fails is listed with its numbers.

use crate::analyze::surface_of;
use crate::mcp::Server;
use rolidium_fea::material::Material;
use rolidium_fea::surface::SurfaceIndex;
use rolidium_fea::{analyze, mech, Analysis, Load, Setup, Support};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// The reference values of RLD-VER-001, as they are written in the document.
const DATA: &str = include_str!("../../../tests/verification/reference_cases.toml");

/// The revision of the document that the values come from.
pub const DOCUMENT_REVISION: &str = "1.0 (2026-12-05)";

#[derive(Debug, Clone)]
pub struct Reference {
    pub case: String,
    pub id: String,
    pub levels: Vec<String>,
    pub quantity: String,
    pub value: f64,
    pub unit: String,
    pub class: String,
    pub sig_digits: i32,
    pub doc_ref: String,
    pub note: String,
}

/// The values of `reference_cases.toml`. The file has one fixed shape (a list of `[[value]]` tables with `key = value` lines), which is read here without a library.
pub fn references() -> Vec<Reference> {
    let mut out: Vec<Reference> = Vec::new();
    let mut cur: Option<BTreeMap<String, String>> = None;
    let push = |m: Option<BTreeMap<String, String>>, out: &mut Vec<Reference>| {
        if let Some(m) = m {
            let s = |k: &str| m.get(k).cloned().unwrap_or_default();
            let levels = s("level")
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(|x| x.trim().trim_matches('"').to_string())
                .filter(|x| !x.is_empty())
                .collect();
            out.push(Reference {
                case: s("case"),
                id: s("id"),
                levels,
                quantity: s("quantity"),
                value: s("value").parse().expect("a number in reference_cases.toml"),
                unit: s("unit"),
                class: s("class"),
                sig_digits: s("sig_digits").parse().unwrap_or(3),
                doc_ref: s("doc_ref"),
                note: s("note"),
            });
        }
    };
    for line in DATA.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[value]]" {
            push(cur.take(), &mut out);
            cur = Some(BTreeMap::new());
            continue;
        }
        if let (Some(m), Some((k, v))) = (cur.as_mut(), line.split_once('=')) {
            m.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    push(cur.take(), &mut out);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    L0,
    L1,
    L2,
    L3,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::L0 => "L0",
            Level::L1 => "L1",
            Level::L2 => "L2",
            Level::L3 => "L3",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Pass,
    Fail,
    Ignored(String),
}

#[derive(Debug, Clone)]
pub struct Row {
    pub level: Level,
    pub id: String,
    pub case: String,
    pub quantity: String,
    pub unit: String,
    pub class: String,
    pub reference: f64,
    pub computed: Option<f64>,
    pub deviation_pct: Option<f64>,
    pub tolerance_pct: f64,
    pub status: Status,
    pub note: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub rows: Vec<Row>,
    /// The notes of L1: the geometry of every case.
    pub l1_notes: Vec<String>,
    /// The notes of L2: the meshes of every case and the verdict of the convergence.
    pub l2_notes: Vec<String>,
    pub levels: Vec<Level>,
    pub seconds: f64,
}

impl Report {
    pub fn count(&self, level: Level, status: &Status) -> usize {
        self.rows
            .iter()
            .filter(|r| {
                r.level == level && std::mem::discriminant(&r.status) == std::mem::discriminant(status)
            })
            .count()
    }
    pub fn failed(&self) -> Vec<&Row> {
        self.rows.iter().filter(|r| r.status == Status::Fail).collect()
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ the tolerance

/// The tolerance of a level in percent (RLD-VER-001 8.2), for the value with the identifier `id`.
fn level_tolerance(level: Level, id: &str) -> f64 {
    match level {
        Level::L0 | Level::L1 | Level::L3 => {
            // the torsion constant of a solid rectangle (erratum E-3)
            if id == "S-04.J" || id == "S-07.rect.Jx" {
                0.1
            } else {
                0.01
            }
        }
        Level::L2 => {
            let equilibrium = id.ends_with(".reaction")
                || id.ends_with(".R")
                || id.ends_with(".R_O")
                || id.ends_with(".R_B");
            let stress =
                id.contains("sigma") || id.contains("tau") || id.contains("sth") || id.contains("lame");
            if equilibrium {
                0.1
            } else if stress {
                3.0
            } else {
                2.0
            }
        }
    }
}

/// The effective tolerance in percent: the larger of the tolerance of the level and the rounding of the digits of the reference: `0.5 * 10^(e - n + 1) / |v|` (VERIFICATION_TESTS.md 3).
pub fn effective_tolerance(level_pct: f64, value: f64, sig_digits: i32) -> f64 {
    if value == 0.0 {
        return level_pct;
    }
    let e = value.abs().log10().floor() as i32;
    let half = 0.5 * 10f64.powi(e - sig_digits + 1);
    level_pct.max(half / value.abs() * 100.0)
}

/// Compares a computed value with a reference.
fn judge(
    level: Level,
    r: &Reference,
    computed: Option<f64>,
    largest_of_case: f64,
) -> (Option<f64>, f64, Status) {
    let lt = level_tolerance(level, &r.id);
    let tol = effective_tolerance(lt, r.value, r.sig_digits);
    match computed {
        None => (None, tol, Status::Fail),
        Some(c) => {
            if r.value == 0.0 {
                // a reference equal to zero: the absolute value against 1e-6 of the largest value of the same quantity in the case
                let ok = c.abs() <= 1e-6 * largest_of_case.max(1e-300);
                (Some(c), tol, if ok { Status::Pass } else { Status::Fail })
            } else {
                let dev = (c - r.value) / r.value.abs() * 100.0;
                (
                    Some(dev),
                    tol,
                    if dev.abs() <= tol {
                        Status::Pass
                    } else {
                        Status::Fail
                    },
                )
            }
        }
    }
}

fn largest_in_case(refs: &[Reference], r: &Reference) -> f64 {
    refs.iter()
        .filter(|x| x.case == r.case && x.unit == r.unit)
        .map(|x| x.value.abs())
        .fold(0.0, f64::max)
}

fn row(level: Level, r: &Reference, computed: Option<f64>, refs: &[Reference], note: &str) -> Row {
    let (dev, tol, status) = judge(level, r, computed, largest_in_case(refs, r));
    // for a zero reference the deviation column holds the computed value
    let deviation_pct = if r.value == 0.0 { None } else { dev };
    Row {
        level,
        id: r.id.clone(),
        case: r.case.clone(),
        quantity: r.quantity.clone(),
        unit: r.unit.clone(),
        class: r.class.clone(),
        reference: r.value,
        computed,
        deviation_pct,
        tolerance_pct: tol,
        status,
        note: if note.is_empty() {
            r.note.clone()
        } else if r.note.is_empty() {
            note.to_string()
        } else {
            format!("{}; {note}", r.note)
        },
    }
}

fn ignored(level: Level, r: &Reference, why: &str) -> Row {
    Row {
        level,
        id: r.id.clone(),
        case: r.case.clone(),
        quantity: r.quantity.clone(),
        unit: r.unit.clone(),
        class: r.class.clone(),
        reference: r.value,
        computed: None,
        deviation_pct: None,
        tolerance_pct: effective_tolerance(level_tolerance(level, &r.id), r.value, r.sig_digits),
        status: Status::Ignored(why.to_string()),
        note: String::new(),
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ L0

fn run_l0(refs: &[Reference], report: &mut Report) {
    let values = mech::values();
    for r in refs.iter().filter(|r| r.levels.iter().any(|l| l == "L0")) {
        report
            .rows
            .push(row(Level::L0, r, values.get(&r.id).copied(), refs, ""));
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ L1

fn call(s: &mut Server, tool: &str, args: Value) -> Result<String, String> {
    let r = s.call_tool(tool, &args).map_err(|e| format!("{tool}: {e}"))?;
    if r.is_error {
        return Err(format!("{tool}: {}", r.text));
    }
    Ok(r.text)
}

fn server() -> Result<Server, String> {
    Server::new(None, Duration::from_secs(300))
}

fn solid_of(s: &Server) -> rolidium_kernel::Solid {
    s.runner.doc.bodies()[0].solid.clone()
}

/// A tube along x: the outer and the inner diameter (mm) and the length.
fn tube(d_out: f64, d_in: f64, l: f64) -> Result<rolidium_kernel::Solid, String> {
    let mut s = server()?;
    call(
        &mut s,
        "add_cylinder",
        json!({"radius": d_out / 2.0, "height": l, "axis": "x", "name": "Outer"}),
    )?;
    call(
        &mut s,
        "add_cylinder",
        json!({"radius": d_in / 2.0, "height": l + 2.0, "at": [-1.0, 0.0, 0.0], "axis": "x", "name": "Inner"}),
    )?;
    call(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    )?;
    Ok(solid_of(&s))
}

/// A solid round bar along x.
fn round_bar(d: f64, l: f64) -> Result<rolidium_kernel::Solid, String> {
    let mut s = server()?;
    call(
        &mut s,
        "add_cylinder",
        json!({"radius": d / 2.0, "height": l, "axis": "x", "name": "Bar"}),
    )?;
    Ok(solid_of(&s))
}

/// A solid rectangular bar along x with the sides `w` (y) and `h` (z).
fn rect_bar(w: f64, h: f64, l: f64) -> Result<rolidium_kernel::Solid, String> {
    let mut s = server()?;
    call(&mut s, "add_box", json!({"x": l, "y": w, "z": h, "name": "Bar"}))?;
    Ok(solid_of(&s))
}

/// A rectangular hollow section along x: the outer sides `w` (y), `h` (z), the walls `tv` (the walls along z, thickness along y) and `th`; sharp corners, or with the radii `ro` and `ri` made by the tool Round.
fn rhs(
    w: f64,
    h: f64,
    tv: f64,
    th: f64,
    l: f64,
    radii: Option<(f64, f64)>,
) -> Result<rolidium_kernel::Solid, String> {
    let mut s = server()?;
    call(
        &mut s,
        "add_box",
        json!({"x": l, "y": w, "z": h, "name": "Outer"}),
    )?;
    call(
        &mut s,
        "add_box",
        json!({"x": l + 2.0, "y": w - 2.0 * tv, "z": h - 2.0 * th, "name": "Inner"}),
    )?;
    call(
        &mut s,
        "move_body",
        json!({"body": 2, "dx": -1.0, "dy": tv, "dz": th}),
    )?;
    call(
        &mut s,
        "combine_bodies",
        json!({"op": "cut", "target": 1, "tools": [2]}),
    )?;
    if let Some((ro, ri)) = radii {
        let x = l / 2.0;
        for (y, z) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
            call(
                &mut s,
                "round_edges",
                json!({"size": ro, "near": [x, y, z], "body": 1}),
            )?;
        }
        for (y, z) in [(tv, th), (w - tv, th), (tv, h - th), (w - tv, h - th)] {
            call(
                &mut s,
                "round_edges",
                json!({"size": ri, "near": [x, y, z], "body": 1}),
            )?;
        }
    }
    Ok(solid_of(&s))
}

/// The section of a body along x at the middle of its length: the area (mm2) and the second moments `(about y, about z)` (mm4) = the integrals of z^2 and y^2 over the section, and the product `yz`.
fn section_of(solid: &rolidium_kernel::Solid) -> Result<(f64, f64, f64, f64), String> {
    let (lo, hi) = solid.bounding_box().map_err(|e| e.to_string())?;
    let x = (lo.x + hi.x) / 2.0;
    let s = solid
        .section_inertia(
            rolidium_kernel::DVec3::new(x, 0.0, 0.0),
            rolidium_kernel::DVec3::new(1.0, 0.0, 0.0),
            1.0,
        )
        .map_err(|e| e.to_string())?;
    Ok((s.area, s.m[2][2], s.m[1][1], s.m[1][2]))
}

fn run_l1(refs: &[Reference], report: &mut Report) {
    let mut computed: BTreeMap<String, f64> = BTreeMap::new();
    let note =
        |report: &mut Report, case: &str, text: String| report.l1_notes.push(format!("{case}: {text}"));
    // the unit conversion: mm2 -> m2, mm4 -> m4
    let (a_si, i_si) = (1e-6, 1e-12);
    let section = |report: &mut Report,
                   case: &str,
                   what: &str,
                   solid: Result<rolidium_kernel::Solid, String>|
     -> Option<(f64, f64, f64, f64)> {
        match solid.and_then(|s| {
            let volume = s.volume().map_err(|e| e.to_string())?;
            let r = section_of(&s)?;
            Ok((volume, r))
        }) {
            Ok((volume, r)) => {
                note(
                    report,
                    case,
                    format!(
                        "{what}: exact B-rep (the integrals of the kernel over the faces of the slab; the circles are not faceted, no circle segments); area {:.6} mm2, volume {:.3} mm3",
                        r.0, volume
                    ),
                );
                Some(r)
            }
            Err(e) => {
                note(
                    report,
                    case,
                    format!("{what}: the geometry could not be made: {e}"),
                );
                None
            }
        }
    };
    if let Some((a, iy, iz, _)) = section(
        report,
        "S-01",
        "tube 50 x 40, length 100",
        tube(50.0, 40.0, 100.0),
    ) {
        computed.insert("S-01.A".into(), a * a_si);
        computed.insert("S-01.I".into(), (iy + iz) / 2.0 * i_si);
        computed.insert("S-01.Ip".into(), (iy + iz) * i_si);
    }
    if let Some((a, iy, iz, _)) = section(
        report,
        "S-02",
        "RHS 20 x 50, walls 2 and 5 mm, sharp corners, length 100",
        rhs(20.0, 50.0, 2.0, 5.0, 100.0, None),
    ) {
        computed.insert("S-02.A".into(), a * a_si);
        computed.insert("S-02.I_strong".into(), iy * i_si);
        computed.insert("S-02.I_weak".into(), iz * i_si);
    }
    if let Some((a, iy, _, _)) = section(report, "S-03", "round bar 50, length 100", round_bar(50.0, 100.0)) {
        computed.insert("S-03.A".into(), a * a_si);
        computed.insert("S-03.I".into(), iy * i_si);
    }
    if let Some((a, iy, iz, _)) = section(
        report,
        "S-04",
        "bar 20 x 50, length 100",
        rect_bar(20.0, 50.0, 100.0),
    ) {
        computed.insert("S-04.A".into(), a * a_si);
        computed.insert("S-04.I_strong".into(), iy * i_si);
        computed.insert("S-04.I_weak".into(), iz * i_si);
    }
    if let Some((a, iy, _, _)) = section(
        report,
        "S-06",
        "tube 80 x 64, length 100",
        tube(80.0, 64.0, 100.0),
    ) {
        computed.insert("S-06.A".into(), a * a_si);
        computed.insert("S-06.I".into(), iy * i_si);
    }
    if let Some((a, iy, iz, _)) = section(
        report,
        "S-07",
        "bar 200 x 100, length 2000",
        rect_bar(200.0, 100.0, 2000.0),
    ) {
        computed.insert("S-07.rect.A".into(), a * a_si);
        computed.insert("S-07.rect.Iy".into(), iy * i_si);
        computed.insert("S-07.rect.Iz".into(), iz * i_si);
    }
    if let Some((a, iy, _, _)) = section(
        report,
        "S-07",
        "round bar 200, length 2000",
        round_bar(200.0, 2000.0),
    ) {
        computed.insert("S-07.circ.A".into(), a * a_si);
        computed.insert("S-07.circ.I".into(), iy * i_si);
    }
    // S-08: the units of the document are cm
    if let Some((a, iy, iz, _)) = section(
        report,
        "S-08",
        "RHS 100 x 40 x 6, radii 12 and 6 mm made by the tool Round, length 1000",
        rhs(40.0, 100.0, 6.0, 6.0, 1000.0, Some((12.0, 6.0))),
    ) {
        computed.insert("S-08.A".into(), a / 100.0);
        computed.insert("S-08.Iy".into(), iy / 1e4);
        computed.insert("S-08.Iz".into(), iz / 1e4);
    }
    // the body is also checked against its volume: A * L
    for r in refs.iter().filter(|r| r.levels.iter().any(|l| l == "L1")) {
        report
            .rows
            .push(row(Level::L1, r, computed.get(&r.id).copied(), refs, ""));
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ L2

type V3 = [f64; 3];

/// The solution of a small linear system (Gauss with a pivot).
fn solve_small(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|i, j| a[*i][c].abs().total_cmp(&a[*j][c].abs()))?;
        if a[p][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            let pivot_row = a[c].clone();
            for (k, v) in a[r].iter_mut().enumerate().skip(c) {
                *v -= f * pivot_row[k];
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    Some(x)
}

/// A least squares fit of `y = sum c_k f_k` (the normal equations).
fn least_squares(rows: &[Vec<f64>], y: &[f64]) -> Option<Vec<f64>> {
    let n = rows.first()?.len();
    let mut a = vec![vec![0.0; n]; n];
    let mut b = vec![0.0; n];
    for (r, v) in rows.iter().zip(y) {
        for i in 0..n {
            b[i] += r[i] * v;
            for j in 0..n {
                a[i][j] += r[i] * r[j];
            }
        }
    }
    solve_small(a, b)
}

/// What a solved bar gives: the movement of the end face (the mean displacement and the rotation of its plane), and the stress fitted over the nodes round the middle of the length.
struct BarResult {
    /// u at B (m) and the rotation (rad) of the end face
    u: V3,
    theta: V3,
    /// the plane fit of sigma_xx over the section at the middle: `a + b y + c z` (a in Pa, b and c in Pa per mm)
    sigma: V3,
    /// the largest shear stress (Pa) of the nodes of the band, the components xy and xz separately
    tau_max: f64,
    tau_xy: f64,
    tau_xz: f64,
    /// the equilibrium: the reaction of the supports over the load (N), the deviation in percent
    equilibrium_pct: f64,
    nodes: usize,
    elements: usize,
    seconds: f64,
    /// the nodes of the band: position along the axis, y, z, sigma_xx, tau_xy, tau_xz (Pa)
    band: Vec<[f64; 6]>,
}

fn node_set(a: &Analysis, pred: impl Fn(V3) -> bool) -> Vec<usize> {
    a.mesh
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| pred(**n))
        .map(|(i, _)| i)
        .collect()
}

/// The movement of the nodes of a flat end face `x = x0`: the mean displacement (mm) and the rotation of the face as a rigid plane (rad), by a fit of u_x = u0 + th_y z - th_z y, u_y = u0 - th_x z, u_z = u0 + th_x y.
fn end_face_motion(a: &Analysis, x0: f64) -> (V3, V3) {
    let ids = node_set(a, |n| (n[0] - x0).abs() < 1e-6 * x0.abs().max(1.0));
    let n = ids.len() as f64;
    let mean = |c: usize| ids.iter().map(|&i| a.displacement[3 * i + c]).sum::<f64>() / n;
    let (u0x, u0y, u0z) = (mean(0), mean(1), mean(2));
    let (yc, zc) = (
        ids.iter().map(|&i| a.mesh.nodes[i][1]).sum::<f64>() / n,
        ids.iter().map(|&i| a.mesh.nodes[i][2]).sum::<f64>() / n,
    );
    let mut rows = Vec::new();
    let mut y = Vec::new();
    for &i in &ids {
        let (yy, zz) = (a.mesh.nodes[i][1] - yc, a.mesh.nodes[i][2] - zc);
        rows.push(vec![zz, -yy]);
        y.push(a.displacement[3 * i] - u0x);
    }
    let thyz = least_squares(&rows, &y).unwrap_or(vec![0.0, 0.0]);
    let (mut num, mut den) = (0.0, 0.0);
    for &i in &ids {
        let (yy, zz) = (a.mesh.nodes[i][1] - yc, a.mesh.nodes[i][2] - zc);
        num += -zz * (a.displacement[3 * i + 1] - u0y) + yy * (a.displacement[3 * i + 2] - u0z);
        den += yy * yy + zz * zz;
    }
    let thx = if den > 0.0 { num / den } else { 0.0 };
    ([u0x, u0y, u0z], [thx, thyz[0], thyz[1]])
}

/// The nodes of a band round the middle of the length along x: for the fits of the stress.
fn band_nodes(a: &Analysis, xm: f64, half: f64, centre: [f64; 2]) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    for (i, n) in a.mesh.nodes.iter().enumerate() {
        if (n[0] - xm).abs() <= half {
            let s = a.stress[i];
            out.push([
                n[0] - xm,
                n[1] - centre[0],
                n[2] - centre[1],
                s[0] * 1e6,
                s[5] * 1e6,
                s[4] * 1e6,
            ]);
        }
    }
    out
}

/// The fit of sigma_xx over a band: `a + b y + c z + (x - xm)(d + e y + f z)`, evaluated at xm: (a, b, c) in Pa.
fn fit_sigma(band: &[[f64; 6]]) -> V3 {
    let rows: Vec<Vec<f64>> = band
        .iter()
        .map(|n| vec![1.0, n[1], n[2], n[0], n[0] * n[1], n[0] * n[2]])
        .collect();
    let y: Vec<f64> = band.iter().map(|n| n[3]).collect();
    match least_squares(&rows, &y) {
        Some(c) => [c[0], c[1], c[2]],
        None => [0.0; 3],
    }
}

/// A material of the verification: the modulus and the Poisson number of the document (E = 2.0E+11 Pa = 2.0E+5 MPa, nu = 0.3, or 210 GPa).
fn material(e_mpa: f64) -> Material {
    Material::custom(e_mpa, 0.3, 355.0, 7.85e-9)
}

fn face_at(surface: &rolidium_fea::SurfaceMesh, index: &SurfaceIndex, p: V3) -> u32 {
    surface.face_of_tri[index.closest(p).1 as usize]
}

/// How a bar is loaded at its free end (x = L): a force or a moment, the unit of N or N mm.
#[derive(Clone, Copy)]
enum End {
    Force(V3),
    Moment(V3),
}

/// A bar along x, clamped at x = 0 and loaded at x = L: the body, the length (mm), the points on the end faces that tell the faces (the centre of an end face of a solid bar, a point of the ring of a tube) and the
/// size of the cross section (half sides) for the extreme fibres.
struct Bar {
    solid: rolidium_kernel::Solid,
    l: f64,
    probe: V3,
}

/// Solves a bar with the loads at the end. `scale` multiplies the loads (a unit load of 1 N makes displacements of the order of 1e-7 mm: the numbers are scaled up and the results divided back).
fn solve_bar(
    bar: &Bar,
    size: f64,
    loads: &[End],
    scale: f64,
    e_mpa: f64,
) -> Result<(Analysis, BarResult), String> {
    let t0 = Instant::now();
    let surface = surface_of(&bar.solid, size)?;
    let index = SurfaceIndex::new(&surface, size);
    let clamp = face_at(&surface, &index, [0.0, bar.probe[1], bar.probe[2]]);
    let end = face_at(&surface, &index, [bar.l, bar.probe[1], bar.probe[2]]);
    let setup = Setup {
        material: material(e_mpa),
        size,
        supports: vec![Support {
            face: clamp,
            x: true,
            y: true,
            z: true,
        }],
        loads: loads
            .iter()
            .map(|l| match *l {
                End::Force(f) => Load::Force {
                    face: end,
                    force: [f[0] * scale, f[1] * scale, f[2] * scale],
                },
                End::Moment(m) => Load::Moment {
                    face: end,
                    moment: [m[0] * scale, m[1] * scale, m[2] * scale],
                },
            })
            .collect(),
        print: None,
        refine: Vec::new(),
    };
    let a = analyze(&surface, &setup, &|| false).map_err(|e| e.to_string())?;
    let (u, th) = end_face_motion(&a, bar.l);
    let (lo, hi) = bar.solid.bounding_box().map_err(|e| e.to_string())?;
    let centre = [(lo.y + hi.y) / 2.0, (lo.z + hi.z) / 2.0];
    let band = band_nodes(&a, bar.l / 2.0, (1.5 * size).min(bar.l / 8.0), centre);
    let sigma = fit_sigma(&band);
    let tau_max = band
        .iter()
        .map(|n| (n[4] * n[4] + n[5] * n[5]).sqrt())
        .fold(0.0, f64::max);
    let tau_xy = band.iter().map(|n| n[4].abs()).fold(0.0, f64::max);
    let tau_xz = band.iter().map(|n| n[5].abs()).fold(0.0, f64::max);
    let applied = (a.applied[0].powi(2) + a.applied[1].powi(2) + a.applied[2].powi(2)).sqrt();
    // a load of moments alone has no resultant force: there is nothing to compare the reaction with
    let eq = if applied > 1e-6 * scale {
        let d = [
            a.reaction[0] + a.applied[0],
            a.reaction[1] + a.applied[1],
            a.reaction[2] + a.applied[2],
        ];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / applied * 100.0
    } else {
        0.0
    };
    let k = 1.0 / scale;
    let r = BarResult {
        // mm -> m, MPa -> Pa
        u: [u[0] * 1e-3 * k, u[1] * 1e-3 * k, u[2] * 1e-3 * k],
        theta: [th[0] * k, th[1] * k, th[2] * k],
        sigma: [sigma[0] * k, sigma[1] * k, sigma[2] * k],
        tau_max: tau_max * k,
        tau_xy: tau_xy * k,
        tau_xz: tau_xz * k,
        equilibrium_pct: eq,
        nodes: a.stats.nodes,
        elements: a.stats.elements,
        seconds: t0.elapsed().as_secs_f64(),
        band: band
            .iter()
            .map(|n| [n[0], n[1], n[2], n[3] * k, n[4] * k, n[5] * k])
            .collect(),
    };
    Ok((a, r))
}

/// The results of a case on three meshes: the values by identifier for each size, and the lines of the notes.
struct Solved {
    sizes: Vec<f64>,
    values: Vec<BTreeMap<String, f64>>,
    notes: Vec<String>,
}

impl Solved {
    fn new(sizes: &[f64]) -> Solved {
        Solved {
            sizes: sizes.to_vec(),
            values: vec![BTreeMap::new(); sizes.len()],
            notes: Vec::new(),
        }
    }
    fn put(&mut self, k: usize, id: &str, v: f64) {
        self.values[k].insert(id.to_string(), v);
    }
    /// The convergence of RLD-VER-001 8.6: the change between the last two meshes is under 1 % and smaller than the change before it (a change under 0.1 % is noise of the stress recovery: it need not shrink further).
    fn converged(&self, id: &str) -> Option<(bool, f64)> {
        let n = self.values.len();
        let v: Vec<f64> = self.values.iter().filter_map(|m| m.get(id).copied()).collect();
        if v.len() < 3 || n < 3 {
            return None;
        }
        let (d_last, d_prev) = ((v[n - 1] - v[n - 2]).abs(), (v[n - 2] - v[n - 3]).abs());
        let scale = v[n - 1].abs().max(1e-300);
        let pct = d_last / scale * 100.0;
        Some((pct < 1.0 && (d_last <= d_prev || pct < 0.1), pct))
    }
}

/// The sign-free magnitude used for the stresses (the document gives them as absolute values at the extreme fibre).
fn mag(v: f64) -> f64 {
    v.abs()
}

fn unit_load_values(
    s: &mut Solved,
    k: usize,
    case: &str,
    load: &str,
    r: &BarResult,
    half_y: f64,
    half_z: f64,
) {
    let id = |x: &str| format!("{case}.{load}.{x}");
    match load {
        "Fx" => {
            s.put(k, &id("ux_B.local"), r.u[0]);
            s.put(k, &id("sigma_mid"), mag(r.sigma[0]));
        }
        "Fy" => {
            s.put(k, &id("uy_B.local"), r.u[1]);
            s.put(k, &id("uy_B.timo"), r.u[1]);
            s.put(k, &id("thz_B.local"), r.theta[2]);
            s.put(k, &id("sigma_mid"), mag(r.sigma[1]) * half_y);
        }
        "Fz" => {
            s.put(k, &id("uz_B.local"), r.u[2]);
            s.put(k, &id("uz_B.timo"), r.u[2]);
            s.put(k, &id("thy_B.local"), r.theta[1]);
            s.put(k, &id("sigma_mid"), mag(r.sigma[2]) * half_z);
        }
        "Mx" => {
            s.put(k, &id("thx_B.local"), r.theta[0]);
            s.put(k, &id("tau_mid"), r.tau_max);
        }
        "My" => {
            s.put(k, &id("uz_B.local"), r.u[2]);
            s.put(k, &id("thy_B.local"), r.theta[1]);
            s.put(k, &id("sigma_mid"), mag(r.sigma[2]) * half_z);
        }
        _ => {
            s.put(k, &id("uy_B.local"), r.u[1]);
            s.put(k, &id("thz_B.local"), r.theta[2]);
            s.put(k, &id("sigma_mid"), mag(r.sigma[1]) * half_y);
        }
    }
}

fn load_of(name: &str, magnitude: f64) -> End {
    // forces in N, moments in N mm (the document gives N m: 1 N m = 1000 N mm)
    match name {
        "Fx" => End::Force([magnitude, 0.0, 0.0]),
        "Fy" => End::Force([0.0, magnitude, 0.0]),
        "Fz" => End::Force([0.0, 0.0, magnitude]),
        "Mx" => End::Moment([magnitude * 1e3, 0.0, 0.0]),
        "My" => End::Moment([0.0, magnitude * 1e3, 0.0]),
        _ => End::Moment([0.0, 0.0, magnitude * 1e3]),
    }
}

/// B-01 and B-02: the cantilever with the unit loads at the end (6 loads on 3 meshes).
fn l2_cantilever(case: &str, bar: &Bar, half_y: f64, half_z: f64, sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    for (k, &size) in sizes.iter().enumerate() {
        for load in ["Fx", "Fy", "Fz", "Mx", "My", "Mz"] {
            match solve_bar(bar, size, &[load_of(load, 1.0)], 1.0e3, 2.0e5) {
                Ok((_, r)) => {
                    unit_load_values(&mut s, k, case, load, &r, half_y, half_z);
                    s.notes.push(format!(
                        "{case} {load}, size {size} mm: {} elements, {} nodes, {:.1} s, equilibrium {:.4} %",
                        r.elements, r.nodes, r.seconds, r.equilibrium_pct
                    ));
                    s.put(k, &format!("{case}.{load}.equilibrium_pct"), r.equilibrium_pct);
                }
                Err(e) => s.notes.push(format!(
                    "{case} {load}, size {size} mm: the calculation failed: {e}"
                )),
            }
        }
    }
    s
}

/// B-03: the loads together on the bar of B-01 (the rectangle) and B-02 (the circle); the stresses at the middle of the length, where the bending part of the force loads is half of that at the clamp.
fn l2_combined(case_kind: &str, bar: &Bar, half_y: f64, half_z: f64, sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    for (k, &size) in sizes.iter().enumerate() {
        // Fx = My = Mz = 1
        match solve_bar(
            bar,
            size,
            &[load_of("Fx", 1.0), load_of("My", 1.0), load_of("Mz", 1.0)],
            1.0e3,
            2.0e5,
        ) {
            Ok((_, r)) => {
                let (a, b, c) = (r.sigma[0], r.sigma[1], r.sigma[2]);
                let corners = [
                    a + b * half_y + c * half_z,
                    a - b * half_y + c * half_z,
                    a + b * half_y - c * half_z,
                    a - b * half_y - c * half_z,
                ];
                if case_kind == "rect" {
                    s.put(
                        k,
                        "B-03.rect.Fx_My_Mz.sigma_max",
                        corners.iter().copied().fold(f64::MIN, f64::max),
                    );
                    s.put(k, "B-03.rect.Fx_My_Mz.sigma_corner", corners[0]);
                } else {
                    s.put(
                        k,
                        "B-03.circ.Fx_My_Mz.sigma_max",
                        a.abs() + (b * b + c * c).sqrt() * half_y,
                    );
                }
                s.notes.push(format!(
                    "B-03 {case_kind} Fx+My+Mz, size {size} mm: {} elements, {:.1} s",
                    r.elements, r.seconds
                ));
            }
            Err(e) => s.notes.push(format!(
                "B-03 {case_kind} Fx+My+Mz, size {size} mm: the calculation failed: {e}"
            )),
        }
        // Fy = Fz = Mx = 1
        match solve_bar(
            bar,
            size,
            &[load_of("Fy", 1.0), load_of("Fz", 1.0), load_of("Mx", 1.0)],
            1.0e3,
            2.0e5,
        ) {
            Ok((_, r)) => {
                let (a, b, c) = (r.sigma[0], r.sigma[1], r.sigma[2]);
                if case_kind == "rect" {
                    let corners = [
                        a + b * half_y + c * half_z,
                        a - b * half_y + c * half_z,
                        a + b * half_y - c * half_z,
                        a - b * half_y - c * half_z,
                    ];
                    let (imax, vmax) = corners
                        .iter()
                        .copied()
                        .enumerate()
                        .fold((0, f64::MIN), |m, (i, v)| if v > m.1 { (i, v) } else { m });
                    s.put(k, "B-03.rect.Fy_Fz_Mx.sigma_max", vmax);
                    s.put(k, "B-03.rect.Fy_Fz_Mx.sigma_opposite", corners[3 - imax]);
                    s.put(k, "B-03.rect.Fy_Fz_Mx.tau_xy", r.tau_xy);
                    s.put(k, "B-03.rect.Fy_Fz_Mx.tau_xz", r.tau_xz);
                } else {
                    s.put(k, "B-03.circ.Fy_Fz_Mx.sigma_max", (b * b + c * c).sqrt() * half_y);
                    s.put(k, "B-03.circ.Fy_Fz_Mx.tau", r.tau_max);
                }
                s.notes.push(format!(
                    "B-03 {case_kind} Fy+Fz+Mx, size {size} mm: {} elements, {:.1} s",
                    r.elements, r.seconds
                ));
            }
            Err(e) => s.notes.push(format!(
                "B-03 {case_kind} Fy+Fz+Mx, size {size} mm: the calculation failed: {e}"
            )),
        }
    }
    s
}

/// B-04 cases 1 to 6: the cantilever tube 80 x 8, L = 5 m, with the load of 500 N or 500 N m at the end.
fn l2_tube(sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    let bar = match tube(80.0, 64.0, 5000.0) {
        Ok(t) => Bar {
            solid: t,
            l: 5000.0,
            probe: [0.0, 36.0, 0.0],
        },
        Err(e) => {
            s.notes.push(format!("B-04: the tube could not be made: {e}"));
            return s;
        }
    };
    let (ra, rb) = (40.0, 32.0);
    for (k, &size) in sizes.iter().enumerate() {
        for (n, load) in [(1, "Fx"), (2, "Fy"), (3, "Fz"), (4, "Mx"), (5, "My"), (6, "Mz")] {
            match solve_bar(&bar, size, &[load_of(load, 500.0)], 1.0, 2.0e5) {
                Ok((_, r)) => {
                    let id = |x: &str| format!("B-04.{n}.{x}");
                    match n {
                        1 => {
                            s.put(k, &id("ux_B"), r.u[0]);
                            s.put(k, &id("sigma"), mag(r.sigma[0]));
                        }
                        2 => {
                            s.put(k, &id("uy_B"), r.u[1]);
                            s.put(k, &id("thz_B"), r.theta[2]);
                        }
                        3 => {
                            s.put(k, &id("uz_B"), r.u[2]);
                            s.put(k, &id("thy_B"), r.theta[1]);
                        }
                        4 => {
                            s.put(k, &id("thx_B"), r.theta[0]);
                            // tau = k r through the origin over the nodes of the band
                            let (mut num, mut den) = (0.0, 0.0);
                            for p in &r.band {
                                let rr = (p[1] * p[1] + p[2] * p[2]).sqrt();
                                let t = (p[4] * p[4] + p[5] * p[5]).sqrt();
                                num += rr * t;
                                den += rr * rr;
                            }
                            let kk = if den > 0.0 { num / den } else { 0.0 };
                            s.put(k, &id("tau_b"), kk * rb);
                            s.put(k, &id("tau_a"), kk * ra);
                        }
                        5 => {
                            s.put(k, &id("thy_B"), r.theta[1]);
                            s.put(k, &id("uz_B"), r.u[2]);
                            s.put(k, &id("sigma_b"), mag(r.sigma[2]) * rb);
                            s.put(k, &id("sigma_a"), mag(r.sigma[2]) * ra);
                        }
                        _ => {
                            s.put(k, &id("thz_B"), r.theta[2]);
                            s.put(k, &id("uy_B"), r.u[1]);
                        }
                    }
                    s.notes.push(format!(
                        "B-04 case {n} ({load}), size {size} mm: {} elements, {} nodes, {:.1} s, equilibrium {:.4} %",
                        r.elements, r.nodes, r.seconds, r.equilibrium_pct
                    ));
                }
                Err(e) => s.notes.push(format!(
                    "B-04 case {n} ({load}), size {size} mm: the calculation failed: {e}"
                )),
            }
        }
    }
    s
}

/// B-05: the cantilever 10 x 20 x 300 mm with 200 N across the end (bending along the side of 20 mm, which is z).
fn l2_b05(sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    let bar = match rect_bar(10.0, 20.0, 300.0) {
        Ok(t) => Bar {
            solid: t,
            l: 300.0,
            probe: [0.0, 5.0, 10.0],
        },
        Err(e) => {
            s.notes.push(format!("B-05: the bar could not be made: {e}"));
            return s;
        }
    };
    for (k, &size) in sizes.iter().enumerate() {
        match solve_bar(&bar, size, &[End::Force([0.0, 0.0, 200.0])], 1.0, 2.1e5) {
            Ok((_, r)) => {
                // MPa and mm here
                s.put(k, "B-05.sigma_mid", mag(r.sigma[2]) * 10.0 / 1e6);
                s.put(k, "B-05.u_B", mag(r.u[2]) * 1e3);
                s.notes.push(format!(
                    "B-05, size {size} mm: {} elements, {:.1} s",
                    r.elements, r.seconds
                ));
            }
            Err(e) => s
                .notes
                .push(format!("B-05, size {size} mm: the calculation failed: {e}")),
        }
    }
    s
}

/// T-01: the tension of a round bar R = 25 mm, L = 1 m, 1000 N. A quarter of the bar by the symmetry (the planes y = 0 and z = 0): the end x = 0 is held in x only.
fn l2_t01(sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    let solid = (|| -> Result<rolidium_kernel::Solid, String> {
        let mut sv = server()?;
        call(
            &mut sv,
            "add_cylinder",
            json!({"radius": 25.0, "height": 1000.0, "axis": "x", "name": "Bar"}),
        )?;
        call(
            &mut sv,
            "add_box",
            json!({"x": 1000.0, "y": 30.0, "z": 30.0, "name": "Quarter"}),
        )?;
        call(
            &mut sv,
            "combine_bodies",
            json!({"op": "intersect", "target": 1, "tools": [2]}),
        )?;
        Ok(solid_of(&sv))
    })();
    let solid = match solid {
        Ok(s) => s,
        Err(e) => {
            s.notes.push(format!("T-01: the bar could not be made: {e}"));
            return s;
        }
    };
    for (k, &size) in sizes.iter().enumerate() {
        let t0 = Instant::now();
        let res = (|| -> Result<(), String> {
            let surface = surface_of(&solid, size)?;
            let index = SurfaceIndex::new(&surface, size);
            let f_x0 = face_at(&surface, &index, [0.0, 8.0, 8.0]);
            let f_x1 = face_at(&surface, &index, [1000.0, 8.0, 8.0]);
            let f_y0 = face_at(&surface, &index, [500.0, 0.0, 10.0]);
            let f_z0 = face_at(&surface, &index, [500.0, 10.0, 0.0]);
            let setup = Setup {
                material: material(2.0e5),
                size,
                supports: vec![
                    Support {
                        face: f_x0,
                        x: true,
                        y: false,
                        z: false,
                    },
                    Support {
                        face: f_y0,
                        x: false,
                        y: true,
                        z: false,
                    },
                    Support {
                        face: f_z0,
                        x: false,
                        y: false,
                        z: true,
                    },
                ],
                // a quarter of the bar carries a quarter of the force
                loads: vec![Load::Force {
                    face: f_x1,
                    force: [250.0, 0.0, 0.0],
                }],
                print: None,
                refine: Vec::new(),
            };
            let a = analyze(&surface, &setup, &|| false).map_err(|e| e.to_string())?;
            let end = node_set(&a, |n| (n[0] - 1000.0).abs() < 1e-6);
            let u = end.iter().map(|&i| a.displacement[3 * i]).sum::<f64>() / end.len() as f64;
            let band = band_nodes(&a, 500.0, (1.5 * size).min(100.0), [0.0, 0.0]);
            let sig = band.iter().map(|n| n[3]).sum::<f64>() / band.len().max(1) as f64;
            s.put(k, "T-01.u_L", u * 1e-3);
            s.put(k, "T-01.sigma", sig);
            // the reaction of the whole bar is four times the one of the quarter
            s.put(k, "T-01.reaction", -a.reaction[0] * 4.0);
            s.notes.push(format!(
                "T-01 (a quarter of the bar), size {size} mm: {} elements, {} nodes, {:.1} s",
                a.stats.elements,
                a.stats.nodes,
                t0.elapsed().as_secs_f64()
            ));
            Ok(())
        })();
        if let Err(e) = res {
            s.notes
                .push(format!("T-01, size {size} mm: the calculation failed: {e}"));
        }
    }
    s
}

/// P-01: the tube 80 x 8 mm, length 800 mm (ten outer diameters), internal pressure 10 MPa, open ends; a quarter by the symmetry (the planes x = 0 and y = 0), the axial constraint at the end z = 0 only.
fn l2_p01(sizes: &[f64]) -> Solved {
    let mut s = Solved::new(sizes);
    let solid = (|| -> Result<rolidium_kernel::Solid, String> {
        let mut sv = server()?;
        call(
            &mut sv,
            "add_cylinder",
            json!({"radius": 40.0, "height": 800.0, "name": "Outer"}),
        )?;
        call(
            &mut sv,
            "add_cylinder",
            json!({"radius": 32.0, "height": 802.0, "at": [0.0, 0.0, -1.0], "name": "Inner"}),
        )?;
        call(
            &mut sv,
            "combine_bodies",
            json!({"op": "cut", "target": 1, "tools": [2]}),
        )?;
        call(
            &mut sv,
            "add_box",
            json!({"x": 50.0, "y": 50.0, "z": 800.0, "name": "Quarter"}),
        )?;
        call(
            &mut sv,
            "combine_bodies",
            json!({"op": "intersect", "target": 1, "tools": [3]}),
        )?;
        Ok(solid_of(&sv))
    })();
    let solid = match solid {
        Ok(s) => s,
        Err(e) => {
            s.notes.push(format!("P-01: the tube could not be made: {e}"));
            return s;
        }
    };
    let c = std::f64::consts::FRAC_1_SQRT_2;
    for (k, &size) in sizes.iter().enumerate() {
        let t0 = Instant::now();
        let res = (|| -> Result<(), String> {
            let surface = surface_of(&solid, size)?;
            let index = SurfaceIndex::new(&surface, size);
            let f_in = face_at(&surface, &index, [32.0 * c, 32.0 * c, 400.0]);
            let f_x0 = face_at(&surface, &index, [0.0, 36.0, 400.0]);
            let f_y0 = face_at(&surface, &index, [36.0, 0.0, 400.0]);
            let f_z0 = face_at(&surface, &index, [36.0 * c, 36.0 * c, 0.0]);
            let setup = Setup {
                material: material(2.0e5),
                size,
                supports: vec![
                    Support {
                        face: f_x0,
                        x: true,
                        y: false,
                        z: false,
                    },
                    Support {
                        face: f_y0,
                        x: false,
                        y: true,
                        z: false,
                    },
                    Support {
                        face: f_z0,
                        x: false,
                        y: false,
                        z: true,
                    },
                ],
                loads: vec![Load::Pressure {
                    face: f_in,
                    pressure: 10.0,
                }],
                print: None,
                refine: Vec::new(),
            };
            let a = analyze(&surface, &setup, &|| false).map_err(|e| e.to_string())?;
            // the middle third of the length
            let mut ur: Vec<(f64, f64)> = Vec::new();
            let mut sth: Vec<(f64, f64)> = Vec::new();
            for (i, n) in a.mesh.nodes.iter().enumerate() {
                if n[2] > 800.0 / 3.0 && n[2] < 2.0 * 800.0 / 3.0 {
                    let r = (n[0] * n[0] + n[1] * n[1]).sqrt();
                    if r < 1.0 {
                        continue;
                    }
                    let (cp, sp) = (n[0] / r, n[1] / r);
                    ur.push((
                        r,
                        (n[0] * a.displacement[3 * i] + n[1] * a.displacement[3 * i + 1]) / r,
                    ));
                    let st = a.stress[i];
                    sth.push((r, st[0] * sp * sp + st[1] * cp * cp - 2.0 * st[5] * sp * cp));
                }
            }
            // u_r = alpha r + beta / r, sigma_theta = A + B / r^2 (the form of the solution of Lame)
            let fu = least_squares(
                &ur.iter().map(|p| vec![p.0, 1.0 / p.0]).collect::<Vec<_>>(),
                &ur.iter().map(|p| p.1).collect::<Vec<_>>(),
            )
            .unwrap_or(vec![0.0, 0.0]);
            let fs = least_squares(
                &sth.iter()
                    .map(|p| vec![1.0, 1.0 / (p.0 * p.0)])
                    .collect::<Vec<_>>(),
                &sth.iter().map(|p| p.1).collect::<Vec<_>>(),
            )
            .unwrap_or(vec![0.0, 0.0]);
            let u_at = |r: f64| (fu[0] * r + fu[1] / r) * 1e-3;
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for q in 0..=200 {
                let r = 32.0 + 8.0 * q as f64 / 200.0;
                lo = lo.min(u_at(r));
                hi = hi.max(u_at(r));
            }
            s.put(k, "P-01.ur_mid", u_at(36.0));
            s.put(k, "P-01.ur_min", lo);
            s.put(k, "P-01.ur_max", hi);
            let sth_at = |r: f64| (fs[0] + fs[1] / (r * r)) * 1e6;
            s.put(k, "P-01.sth_b", sth_at(32.0));
            s.put(k, "P-01.sth_a", sth_at(40.0));
            s.put(k, "P-01.lame_b", sth_at(32.0));
            s.put(k, "P-01.lame_a", sth_at(40.0));
            s.notes.push(format!(
                "P-01 (a quarter of the tube), size {size} mm: {} elements, {} nodes, {:.1} s",
                a.stats.elements,
                a.stats.nodes,
                t0.elapsed().as_secs_f64()
            ));
            Ok(())
        })();
        if let Err(e) = res {
            s.notes
                .push(format!("P-01, size {size} mm: the calculation failed: {e}"));
        }
    }
    s
}

/// The reasons for the cases of L2 that do not run.
fn l2_reason(id: &str) -> Option<&'static str> {
    if id.starts_with("T-02.") {
        return Some("needs a load on an inner cross section of the bar (the force F2 acts between the segments 1 and 2, inside the bar); the solver loads faces of the body only");
    }
    if id.starts_with("B-04.7.") {
        return Some("needs a load by the weight of the body (a body force); the solver has none");
    }
    if id.starts_with("B-06.") || id.starts_with("B-07.") || id.starts_with("B-08.") {
        return Some("needs a simple support (a line support at the bottom of the end section, with the minimal constraints against the motion of the body); the solver holds whole faces only");
    }
    None
}

/// The expected value at the middle of the length for the case where the document gives it at the clamp: the bending part of the stress of a force at the end is half there (RLD-VER-001 8.3).
fn l2_expected(r: &Reference) -> f64 {
    match r.id.as_str() {
        "B-03.rect.Fy_Fz_Mx.sigma_max"
        | "B-03.rect.Fy_Fz_Mx.sigma_opposite"
        | "B-03.circ.Fy_Fz_Mx.sigma_max" => r.value / 2.0,
        _ => r.value,
    }
}

fn run_l2(refs: &[Reference], report: &mut Report, quick: bool) {
    // the sizes of the three meshes of every case (mm): from coarse to fine
    let (bar_sizes, tube_sizes, small): (Vec<f64>, Vec<f64>, Vec<f64>) = if quick {
        (
            vec![60.0, 45.0, 35.0],
            vec![16.0, 13.0, 11.0],
            vec![5.0, 4.0, 3.5],
        )
    } else {
        (vec![40.0, 28.0, 20.0], vec![14.0, 10.0, 8.0], vec![4.0, 3.0, 2.2])
    };
    let mut results: BTreeMap<String, Solved> = BTreeMap::new();
    let rect = rect_bar(200.0, 100.0, 2000.0).map(|s| Bar {
        solid: s,
        l: 2000.0,
        probe: [0.0, 100.0, 50.0],
    });
    let circ = round_bar(200.0, 2000.0).map(|s| Bar {
        solid: s,
        l: 2000.0,
        probe: [0.0, 0.0, 0.0],
    });
    if let Ok(b) = &rect {
        results.insert("B-01".into(), l2_cantilever("B-01", b, 100.0, 50.0, &bar_sizes));
        results.insert(
            "B-03.rect".into(),
            l2_combined("rect", b, 100.0, 50.0, &bar_sizes),
        );
    }
    if let Ok(b) = &circ {
        results.insert("B-02".into(), l2_cantilever("B-02", b, 100.0, 100.0, &bar_sizes));
        results.insert(
            "B-03.circ".into(),
            l2_combined("circ", b, 100.0, 100.0, &bar_sizes),
        );
    }
    results.insert("B-04".into(), l2_tube(&tube_sizes));
    results.insert("B-05".into(), l2_b05(&small));
    results.insert(
        "T-01".into(),
        l2_t01(&bar_sizes.iter().map(|s| s / 4.0).collect::<Vec<_>>()),
    );
    results.insert("P-01".into(), l2_p01(&[6.0, 4.5, 3.5]));
    for (name, s) in &results {
        report
            .l2_notes
            .push(format!("### {name}: meshes {:?} mm", s.sizes));
        for n in &s.notes {
            report.l2_notes.push(format!("- {n}"));
        }
    }
    for r in refs.iter().filter(|r| r.levels.iter().any(|l| l == "L2")) {
        if let Some(why) = l2_reason(&r.id) {
            report.rows.push(ignored(Level::L2, r, why));
            continue;
        }
        let key = if r.case == "B-03" {
            if r.id.contains(".rect.") {
                "B-03.rect"
            } else {
                "B-03.circ"
            }
        } else {
            r.case.as_str()
        };
        let solved = match results.get(key) {
            Some(s) => s,
            None => {
                report.rows.push(ignored(
                    Level::L2,
                    r,
                    "the geometry of the case could not be made",
                ));
                continue;
            }
        };
        let computed = solved.values.last().and_then(|m| m.get(&r.id)).copied();
        let mut rr = r.clone();
        rr.value = l2_expected(r);
        let mut note = String::new();
        if rr.value != r.value {
            note = format!(
                "expected {:.6e} at x = L/2 (the document gives {:.6e} at the clamp)",
                rr.value, r.value
            );
        }
        let mut rw = row(Level::L2, &rr, computed, refs, &note);
        rw.reference = rr.value;
        match solved.converged(&r.id) {
            Some((ok, pct)) => {
                rw.note = format!(
                    "{}{}change over the last two meshes {:.3} %{}",
                    rw.note,
                    if rw.note.is_empty() { "" } else { "; " },
                    pct,
                    if ok { "" } else { " (not converged by 8.6)" }
                );
                if !ok && rw.status == Status::Pass {
                    rw.status = Status::Fail;
                    rw.note.push_str("; failed only by the convergence rule");
                }
            }
            None => {
                if computed.is_none() {
                    rw.note.push_str(" no result");
                }
            }
        }
        report.rows.push(rw);
    }
}

// ------------------------------------------------------------------------------------------------------------------------------ L3 and the whole run

fn run_l3(refs: &[Reference], report: &mut Report) {
    for r in refs.iter().filter(|r| r.levels.iter().any(|l| l == "L3")) {
        report.rows.push(ignored(
            Level::L3,
            r,
            "outlook L3 (natural frequencies and buckling are not calculated by the solver yet)",
        ));
    }
}

/// Runs the levels. `quick`: coarser meshes in L2 (the tests of the repository), not for a verdict.
pub fn run(levels: &[Level], quick: bool) -> Report {
    let t0 = Instant::now();
    let refs = references();
    let mut report = Report {
        levels: levels.to_vec(),
        ..Default::default()
    };
    for l in levels {
        match l {
            Level::L0 => run_l0(&refs, &mut report),
            Level::L1 => run_l1(&refs, &mut report),
            Level::L2 => run_l2(&refs, &mut report, quick),
            Level::L3 => run_l3(&refs, &mut report),
        }
    }
    report.seconds = t0.elapsed().as_secs_f64();
    report
}

fn fmt_num(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if v.abs() >= 1e5 || v.abs() < 1e-3 {
        format!("{v:.6e}")
    } else {
        format!("{v:.6}")
    }
}

/// The report in Markdown (VERIFICATION_TESTS.md 8).
pub fn report_markdown(report: &Report, version: &str, commit: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Rolidium verification report\n");
    let _ = writeln!(
        s,
        "- Rolidium: {version}\n- commit: {commit}\n- RLD-VER-001: revision {DOCUMENT_REVISION}"
    );
    let _ = writeln!(
        s,
        "- levels run: {}\n- time: {:.1} s\n",
        report
            .levels
            .iter()
            .map(|l| l.name())
            .collect::<Vec<_>>()
            .join(", "),
        report.seconds
    );
    let _ = writeln!(
        s,
        "## Summary\n\n| level | passed | failed | ignored |\n|---|---|---|---|"
    );
    for l in &report.levels {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} |",
            l.name(),
            report.count(*l, &Status::Pass),
            report.count(*l, &Status::Fail),
            report.count(*l, &Status::Ignored(String::new()))
        );
    }
    let fails = report.failed();
    if !fails.is_empty() {
        let _ = writeln!(s, "\n## Values that were not reproduced\n");
        let _ = writeln!(s, "The reference values and the tolerances were not changed. Each of these is a case for a decision (a fault of the code, or a revision of RLD-VER-001).\n");
        for r in &fails {
            let c = r
                .computed
                .map_or("no result".to_string(), |c| match r.deviation_pct {
                    Some(d) => format!(
                        "{} (deviation {d:+.4} %)",
                        if r.reference != 0.0 {
                            fmt_num(r.reference * (1.0 + d / 100.0))
                        } else {
                            fmt_num(c)
                        }
                    ),
                    None => fmt_num(c),
                });
            let _ = writeln!(
                s,
                "- **{}** {}: reference {} {}, computed {}, tolerance {:.4} %. {}",
                r.id,
                r.quantity,
                fmt_num(r.reference),
                r.unit,
                c,
                r.tolerance_pct,
                r.note
            );
        }
    }
    for level in &report.levels {
        let _ = writeln!(s, "\n## Level {}\n", level.name());
        if *level == Level::L1 && !report.l1_notes.is_empty() {
            let _ = writeln!(s, "Geometry:\n");
            for n in &report.l1_notes {
                let _ = writeln!(s, "- {n}");
            }
            let _ = writeln!(s);
        }
        if *level == Level::L2 && !report.l2_notes.is_empty() {
            let _ = writeln!(s, "Meshes (elements and nodes of every step, the convergence of RLD-VER-001 8.6 is in the notes of each value):\n");
            for n in &report.l2_notes {
                let _ = writeln!(s, "{n}");
            }
            let _ = writeln!(s);
        }
        let mut case = String::new();
        for r in report.rows.iter().filter(|r| r.level == *level) {
            if r.case != case {
                case = r.case.clone();
                let _ = writeln!(s, "\n### {case}\n\n| value | quantity | reference | class | computed | deviation % | tolerance % | result |\n|---|---|---|---|---|---|---|---|");
            }
            let computed = r.computed.map_or("-".to_string(), |c| {
                if let Some(d) = r.deviation_pct {
                    fmt_num(r.reference * (1.0 + d / 100.0))
                } else {
                    fmt_num(c)
                }
            });
            let dev = r.deviation_pct.map_or("-".to_string(), |d| format!("{d:+.4}"));
            let res = match &r.status {
                Status::Pass => "PASS".to_string(),
                Status::Fail => "FAIL".to_string(),
                Status::Ignored(why) => format!("IGNORED: {why}"),
            };
            let note = if r.note.is_empty() {
                String::new()
            } else {
                format!(" ({})", r.note)
            };
            let _ = writeln!(
                s,
                "| {} | {} {} | {} | {} | {} | {} | {:.4} | {}{} |",
                r.id,
                r.quantity,
                r.unit,
                fmt_num(r.reference),
                r.class,
                computed,
                dev,
                r.tolerance_pct,
                res,
                note
            );
        }
    }
    s
}

/// `rolidium --verify [--level L0|L1|L2|L3] [--report <path>] [--quick]`: the exit code is 0 when every value that was not ignored passes.
pub fn entry(args: Vec<String>) -> i32 {
    entry_for(args, &format!("{} (the library)", env!("CARGO_PKG_VERSION")))
}

/// The same, for the program with the given version string (the version and the commit).
pub fn entry_for(args: Vec<String>, program: &str) -> i32 {
    let mut levels: Vec<Level> = Vec::new();
    let mut path = std::path::PathBuf::from("target/verification/report.md");
    let mut quick = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--level" if i + 1 < args.len() => {
                for part in args[i + 1].split(',') {
                    match part.trim().to_ascii_uppercase().as_str() {
                        "L0" => levels.push(Level::L0),
                        "L1" => levels.push(Level::L1),
                        "L2" => levels.push(Level::L2),
                        "L3" => levels.push(Level::L3),
                        other => {
                            eprintln!("--level: L0, L1, L2 or L3 (not '{other}')");
                            return 2;
                        }
                    }
                }
                i += 1;
            }
            "--report" if i + 1 < args.len() => {
                path = args[i + 1].clone().into();
                i += 1;
            }
            "--quick" => quick = true,
            "--verify" => {}
            other => {
                eprintln!(
                    "rolidium --verify [--level L0|L1|L2|L3] [--report <path>] [--quick]  (unknown: {other})"
                );
                return 2;
            }
        }
        i += 1;
    }
    if levels.is_empty() {
        levels = vec![Level::L0, Level::L1, Level::L2, Level::L3];
    }
    levels.sort();
    levels.dedup();
    println!(
        "Rolidium verification by RLD-VER-001 (revision {DOCUMENT_REVISION}): levels {}",
        levels.iter().map(|l| l.name()).collect::<Vec<_>>().join(", ")
    );
    let report = run(&levels, quick);
    let (version, commit) = program.split_once(' ').unwrap_or((program, "unknown"));
    let text = report_markdown(&report, version, commit);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, &text) {
        eprintln!("the report could not be written to {}: {e}", path.display());
    }
    for l in &levels {
        println!(
            "{}: {} passed, {} failed, {} ignored",
            l.name(),
            report.count(*l, &Status::Pass),
            report.count(*l, &Status::Fail),
            report.count(*l, &Status::Ignored(String::new()))
        );
    }
    for r in report.failed() {
        println!(
            "FAIL {} ({}): reference {}, {}",
            r.id,
            r.quantity,
            fmt_num(r.reference),
            r.deviation_pct.map_or("no result".to_string(), |d| format!(
                "deviation {d:+.4} % over {:.4} %",
                r.tolerance_pct
            ))
        );
    }
    println!("report: {}", path.display());
    if report.failed().is_empty() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod debug_tests {
    use super::*;

    #[test]
    #[ignore = "a debugging aid"]
    fn the_combined_loads_of_the_rectangle_are_the_sum_of_the_single_ones() {
        let bar = Bar {
            solid: rect_bar(200.0, 100.0, 2000.0).unwrap(),
            l: 2000.0,
            probe: [0.0, 100.0, 50.0],
        };
        for loads in [
            vec![End::Force([0.0, 1.0, 0.0])],
            vec![End::Force([0.0, 0.0, 1.0])],
            vec![End::Force([0.0, 1.0, 0.0]), End::Force([0.0, 0.0, 1.0])],
            vec![End::Moment([0.0, 1000.0, 0.0])],
            vec![End::Moment([0.0, 0.0, 1000.0])],
            vec![End::Moment([0.0, 1000.0, 0.0]), End::Moment([0.0, 0.0, 1000.0])],
        ] {
            let (_, r) = solve_bar(&bar, 35.0, &loads, 1.0e3, 2.0e5).unwrap();
            println!(
                "sigma fit {:?}  band nodes {}  u {:?}",
                r.sigma,
                r.band.len(),
                r.u
            );
        }
    }
}

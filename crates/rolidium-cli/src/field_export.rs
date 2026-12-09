// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The whole field of a result as a file (0.5.0, D163), for a spreadsheet or for a program that draws fields:
//!
//! * **CSV**: one row for every node of the mesh: its number, its place (mm), its movement (mm), the six components of the stress and the von Mises stress (MPa);
//! * **VTK** (the legacy text format of an unstructured grid): the nodes, the quadratic tetrahedra of ten nodes (cell type 24: the four corners, then the nodes in the middle
//!   of the edges 0-1, 1-2, 0-2, 0-3, 1-3, 2-3, which is the order of the mesh of the program), and at the nodes the movement as a vector, the von Mises stress as a number
//!   and the stress as a symmetric tensor; at the elements the estimate of the error of the stress.
//!
//! The numbers are those of the calculation, with no smoothing beyond the one the result has and with the singular places in (the file is the field, not the verdict).

use rolidium_fea::Analysis;
use std::fmt::Write as _;
use std::path::Path;

/// The kinds of file by the end of the name.
pub const EXTENSIONS: [&str; 2] = ["csv", "vtk"];

pub const HEADER: &str =
    "node,x_mm,y_mm,z_mm,ux_mm,uy_mm,uz_mm,sxx_MPa,syy_MPa,szz_MPa,syz_MPa,szx_MPa,sxy_MPa,von_mises_MPa";

/// The result has its mesh (a result of which only the numbers were kept has none).
fn whole(a: &Analysis) -> Result<(), String> {
    let n = a.mesh.nodes.len();
    if n == 0
        || a.mesh.tets.is_empty()
        || a.displacement.len() != 3 * n
        || a.stress.len() != n
        || a.von_mises.len() != n
    {
        return Err(
            "This result has no field to export (only its numbers were kept): calculate again".into(),
        );
    }
    Ok(())
}

/// The field as CSV text.
pub fn csv(a: &Analysis) -> Result<String, String> {
    whole(a)?;
    let mut out = String::with_capacity(a.mesh.nodes.len() * 150);
    out.push_str(HEADER);
    out.push('\n');
    for (i, p) in a.mesh.nodes.iter().enumerate() {
        let u = &a.displacement[3 * i..3 * i + 3];
        let s = &a.stress[i];
        let _ = writeln!(
            out,
            "{},{:.6},{:.6},{:.6},{:.9e},{:.9e},{:.9e},{:.6e},{:.6e},{:.6e},{:.6e},{:.6e},{:.6e},{:.6e}",
            i + 1,
            p[0],
            p[1],
            p[2],
            u[0],
            u[1],
            u[2],
            s[0],
            s[1],
            s[2],
            s[3],
            s[4],
            s[5],
            a.von_mises[i]
        );
    }
    Ok(out)
}

/// The field as the text of an unstructured grid file. `title` is its second line (256 characters at most, one line).
pub fn vtk(a: &Analysis, title: &str) -> Result<String, String> {
    whole(a)?;
    let (n, m) = (a.mesh.nodes.len(), a.mesh.tets.len());
    let mut out = String::with_capacity(n * 260 + m * 70);
    let title: String = title.chars().filter(|c| !c.is_control()).take(255).collect();
    let _ = writeln!(
        out,
        "# vtk DataFile Version 3.0\n{title}\nASCII\nDATASET UNSTRUCTURED_GRID\nPOINTS {n} double"
    );
    for p in &a.mesh.nodes {
        let _ = writeln!(out, "{:.9e} {:.9e} {:.9e}", p[0], p[1], p[2]);
    }
    let _ = writeln!(out, "CELLS {m} {}", m * 11);
    for t in &a.mesh.tets {
        out.push_str("10");
        for k in t {
            let _ = write!(out, " {k}");
        }
        out.push('\n');
    }
    let _ = writeln!(out, "CELL_TYPES {m}");
    for _ in 0..m {
        out.push_str("24\n");
    }
    let _ = writeln!(out, "POINT_DATA {n}\nVECTORS displacement_mm double");
    for i in 0..n {
        let u = &a.displacement[3 * i..3 * i + 3];
        let _ = writeln!(out, "{:.9e} {:.9e} {:.9e}", u[0], u[1], u[2]);
    }
    let _ = writeln!(out, "SCALARS von_mises_MPa double 1\nLOOKUP_TABLE default");
    for v in &a.von_mises {
        let _ = writeln!(out, "{v:.6e}");
    }
    // the stress of the program is xx, yy, zz, yz, zx, xy
    let _ = writeln!(out, "TENSORS stress_MPa double");
    for s in &a.stress {
        let _ = writeln!(
            out,
            "{:.6e} {:.6e} {:.6e}\n{:.6e} {:.6e} {:.6e}\n{:.6e} {:.6e} {:.6e}\n",
            s[0], s[5], s[4], s[5], s[1], s[3], s[4], s[3], s[2]
        );
    }
    if a.element_error.len() == m {
        let _ = writeln!(
            out,
            "CELL_DATA {m}\nSCALARS stress_error_estimate double 1\nLOOKUP_TABLE default"
        );
        for e in &a.element_error {
            let _ = writeln!(out, "{e:.6e}");
        }
    }
    Ok(out)
}

/// Writes the field to `path`: CSV or the grid file, by the end of the name. Returns the line that says what was written.
pub fn write(a: &Analysis, path: &Path, title: &str) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let text = match ext.as_str() {
        "csv" => csv(a)?,
        "vtk" => vtk(a, title)?,
        _ => return Err("The field of a result is written as .csv (a row for every node) or as .vtk (an unstructured grid): give the name such an end".into()),
    };
    std::fs::write(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(format!(
        "FIELD: {} ({} nodes, {} elements, {:.1} MB)",
        path.display(),
        a.mesh.nodes.len(),
        a.mesh.tets.len(),
        text.len() as f64 / 1.0e6
    ))
}

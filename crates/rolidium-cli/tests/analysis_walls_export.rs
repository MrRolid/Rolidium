// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The number of elements through the thinnest wall in the summary, and the whole field of a result as a file (D163). A plate 3 mm thick meshed with elements of 3 mm has one
//! element through it and is warned about; with elements of 1 mm it has about three. The exported files hold every node and every element of the mesh of the result.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn plate(s: &mut Server, size: f64, extra: Value) -> String {
    let mut args = json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -50", "size": size, "quick": true, "image": false});
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    let r = s.call_tool("analyze", &args).unwrap();
    assert!(!r.is_error, "{}", r.text);
    r.text
}

/// The number at the start of the value of the row of the walls.
fn through(text: &str) -> f64 {
    let row = text
        .lines()
        .find(|l| l.contains("Elements through the thinnest wall"))
        .unwrap_or_else(|| panic!("no row of the walls in:\n{text}"));
    let value = row.split("Elements through the thinnest wall").nth(1).unwrap();
    value
        .trim_start_matches([':', ' '])
        .split(' ')
        .next()
        .unwrap()
        .trim_end_matches('+')
        .parse()
        .unwrap_or_else(|_| panic!("{row}"))
}

#[test]
fn the_summary_counts_the_elements_through_the_thinnest_wall_and_the_field_is_exported() {
    let dir = std::env::temp_dir().join(format!("rolidium-walls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(600)).unwrap();
    let r = s
        .call_tool("add_box", &json!({"x": 100.0, "y": 60.0, "z": 3.0}))
        .unwrap();
    assert!(!r.is_error);
    // elements as large as the plate is thick: one through the wall, and the summary says that this is too few
    let coarse = plate(&mut s, 3.0, json!({}));
    let n = through(&coarse);
    assert!(n < 2.0, "about one element through the plate: {n}");
    assert!(
        coarse.contains("fewer than two") && coarse.contains("the wall is 3.00 mm thick there"),
        "{coarse}"
    );
    // the warning about the thin walls tells the same thinnest wall as the row (D179: it told the thinnest of its rays, another number)
    if coarse.contains("The wall of the body is thinner") {
        assert!(coarse.contains("(the thinnest 3.00 mm)"), "{coarse}");
    }
    // smaller elements: about three, no warning in the row; and the field as two files
    let fine = plate(&mut s, 1.0, json!({"export": "plate.vtk"}));
    let n = through(&fine);
    assert!(
        (2.0..6.0).contains(&n),
        "about three elements through the plate: {n}"
    );
    let row = fine
        .lines()
        .find(|l| l.contains("Elements through the thinnest wall"))
        .unwrap();
    assert!(!row.contains("fewer than two"), "{row}");
    assert!(fine.contains("FIELD: ") && fine.contains("plate.vtk"), "{fine}");
    let vtk = std::fs::read_to_string(dir.join("plate.vtk")).unwrap();
    let lines: Vec<&str> = vtk.lines().collect();
    assert_eq!(lines[0], "# vtk DataFile Version 3.0");
    assert_eq!((lines[2], lines[3]), ("ASCII", "DATASET UNSTRUCTURED_GRID"));
    let count = |key: &str| -> usize {
        lines
            .iter()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split(' ').nth(1))
            .and_then(|t| t.parse().ok())
            .unwrap_or_else(|| panic!("no {key}"))
    };
    let (nodes, cells) = (count("POINTS "), count("CELLS "));
    assert!(nodes > 1000 && cells > 500, "{nodes} nodes, {cells} elements");
    assert_eq!(count("CELL_TYPES "), cells);
    assert_eq!(count("POINT_DATA "), nodes);
    assert_eq!(count("CELL_DATA "), cells);
    // every element is a quadratic tetrahedron of ten nodes that exist
    let first_cell = lines.iter().position(|l| l.starts_with("CELLS ")).unwrap() + 1;
    for l in &lines[first_cell..first_cell + cells] {
        let v: Vec<usize> = l.split(' ').map(|t| t.parse().unwrap()).collect();
        assert!(
            v.len() == 11 && v[0] == 10 && v[1..].iter().all(|k| *k < nodes),
            "{l}"
        );
    }
    let types = lines.iter().position(|l| l.starts_with("CELL_TYPES ")).unwrap() + 1;
    assert!(lines[types..types + cells].iter().all(|l| *l == "24"));
    for key in [
        "VECTORS displacement_mm double",
        "SCALARS von_mises_MPa double 1",
        "TENSORS stress_MPa double",
        "SCALARS stress_error_estimate double 1",
    ] {
        assert!(lines.contains(&key), "the file has {key}");
    }
    // the same result as rows of numbers
    let csv_text = plate(&mut s, 1.0, json!({"export": "plate.csv"}));
    assert!(csv_text.contains("plate.csv"), "{csv_text}");
    let csv = std::fs::read_to_string(dir.join("plate.csv")).unwrap();
    let mut rows = csv.lines();
    assert_eq!(rows.next().unwrap(), rolidium_cli::field_export::HEADER);
    let rows: Vec<Vec<f64>> = rows
        .map(|l| l.split(',').map(|t| t.parse().unwrap()).collect())
        .collect();
    assert_eq!(rows.len(), nodes, "a row for every node");
    assert!(rows.iter().all(|r| r.len() == 14));
    // the plate is held at x = 0 and pushed down at x = 100: the node that moves most is at the free end and moves down, and the von Mises stress of a row is that of its six components
    let most = rows
        .iter()
        .max_by(|a, b| (a[4].hypot(a[5]).hypot(a[6])).total_cmp(&b[4].hypot(b[5]).hypot(b[6])))
        .unwrap();
    assert!(most[1] > 99.0 && most[6] < 0.0, "{most:?}");
    for r in rows.iter().step_by(97) {
        let (sx, sy, sz, syz, szx, sxy) = (r[7], r[8], r[9], r[10], r[11], r[12]);
        let vm = (0.5 * ((sx - sy).powi(2) + (sy - sz).powi(2) + (sz - sx).powi(2))
            + 3.0 * (syz * syz + szx * szx + sxy * sxy))
            .sqrt();
        assert!((vm - r[13]).abs() <= 1e-4 * vm.max(1.0), "{vm} against {}", r[13]);
    }
    // a name that is neither kind, and a place outside the root, are refused before anything is calculated
    for bad in ["plate.txt", "../plate.vtk"] {
        let r = s.call_tool("analyze", &json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -50", "size": 3.0, "quick": true, "image": false, "export": bad})).unwrap();
        assert!(r.is_error && r.text.starts_with("export:"), "{bad}: {}", r.text);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

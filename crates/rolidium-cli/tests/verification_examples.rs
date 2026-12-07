// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The ready files of the cases of RLD-VER-001 that the solver runs (`examples/verification/*.rolidium`): each has the body, the material, the held faces and the load, so that it is enough to open it
//! and press Calculate. `write_the_example_files` (ignored) makes them; the test opens every file the way the MCP does and compares the largest movement with the value of the document.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

struct Case {
    file: &'static str,
    /// the movement that the document gives (mm) and where it is from
    expected_mm: f64,
    what: &'static str,
}

const CASES: &[Case] = &[
    Case { file: "T-01-tension-of-a-round-bar.rolidium", expected_mm: 2.54648e-3, what: "T-01: u(L) = F L / (E A) = 2.54648E-06 m" },
    Case { file: "B-01-cantilever-rectangle-Fy.rolidium", expected_mm: 2.0156e-4, what: "B-01: u_y(B) with the shear deformation = 2.0156E-07 m" },
    Case { file: "B-02-cantilever-circle-Fy.rolidium", expected_mm: 1.7068e-4, what: "B-02: u_y(B) with the shear deformation = 1.7068E-07 m" },
    Case { file: "B-04-cantilever-tube-Fy.rolidium", expected_mm: 87.751, what: "B-04 case 2: u_y(B) = 8.7751E-02 m" },
    Case { file: "B-05-cantilever-bar-F.rolidium", expected_mm: 1.2857, what: "B-05: deflection u(B) = F L^3 / (3 E I) = 1.2857 mm" },
    Case { file: "P-01-thick-tube-pressure.rolidium", expected_mm: 0.04267, what: "P-01: the axial movement of the free end of the open tube, L nu (sigma_theta + sigma_r) / E with the stresses of Lame (RLD-VER-001 6.6); the document gives the radial movement, which the text of the analysis does not print" },
];

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/verification")
}

fn call(s: &mut Server, tool: &str, args: Value) {
    let r = s.call_tool(tool, &args).unwrap();
    assert!(!r.is_error, "{tool}: {}", r.text);
}

fn face(body: u64, point: [f64; 3], normal: [f64; 3], label: &str) -> Value {
    json!({"body": body, "point": point, "normal": normal, "label": label})
}

fn save(name: &str, build: impl FnOnce(&mut Server), analysis: Value) {
    let mut s = Server::new(Some(&root()), Duration::from_secs(300)).unwrap();
    build(&mut s);
    s.runner
        .doc
        .extras
        .manifest
        .insert("analysis".to_string(), analysis);
    call(&mut s, "save_document", json!({"path": name}));
}

#[test]
#[ignore = "writes examples/verification/*.rolidium (run it when the cases change)"]
fn write_the_example_files() {
    std::fs::create_dir_all(root()).unwrap();
    let mat = "steel E 200 GPa";
    // T-01: a quarter of the bar R 25 mm, L 1 m (the planes y = 0 and z = 0 are planes of symmetry), 1000 N / 4 on the end
    save(
        "T-01-tension-of-a-round-bar.rolidium",
        |s| {
            call(
                s,
                "add_cylinder",
                json!({"radius": 25.0, "height": 1000.0, "axis": "x", "name": "Round bar, a quarter (symmetry planes y = 0 and z = 0)"}),
            );
            call(
                s,
                "add_box",
                json!({"x": 1000.0, "y": 30.0, "z": 30.0, "name": "Quarter"}),
            );
            call(
                s,
                "combine_bodies",
                json!({"op": "intersect", "target": 1, "tools": [2]}),
            );
        },
        json!({"version": 1, "material": mat, "size": "10",
               "fixed": [
                 {"body": 1, "point": [0.0, 8.0, 8.0], "normal": [-1.0, 0.0, 0.0], "label": "end x = 0 (held along x)", "dofs": [true, false, false]},
                 {"body": 1, "point": [500.0, 0.0, 10.0], "normal": [0.0, -1.0, 0.0], "label": "plane y = 0 (symmetry)", "dofs": [false, true, false]},
                 {"body": 1, "point": [500.0, 10.0, 0.0], "normal": [0.0, 0.0, -1.0], "label": "plane z = 0 (symmetry)", "dofs": [false, false, true]}],
               "loads": [{"kind": "force", "faces": [face(1, [1000.0, 8.0, 8.0], [1.0, 0.0, 0.0], "end x = 1000")], "newtons": 250.0, "dir": [1.0, 0.0, 0.0], "each": true}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    // B-01: the cantilever 200 x 100 mm, L 2 m, 1 N across the end (along y)
    save(
        "B-01-cantilever-rectangle-Fy.rolidium",
        |s| {
            call(
                s,
                "add_box",
                json!({"x": 2000.0, "y": 200.0, "z": 100.0, "name": "Cantilever 0.2 x 0.1 m"}),
            )
        },
        json!({"version": 1, "material": mat, "size": "25",
               "fixed": [{"body": 1, "point": [0.0, 100.0, 50.0], "normal": [-1.0, 0.0, 0.0], "label": "clamped end x = 0"}],
               "loads": [{"kind": "force", "faces": [face(1, [2000.0, 100.0, 50.0], [1.0, 0.0, 0.0], "end x = L")], "newtons": 1.0, "dir": [0.0, 1.0, 0.0], "each": true}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    // B-02: the cantilever of a solid circle R 0.1 m, L 2 m, 1 N across the end
    save(
        "B-02-cantilever-circle-Fy.rolidium",
        |s| {
            call(
                s,
                "add_cylinder",
                json!({"radius": 100.0, "height": 2000.0, "axis": "x", "name": "Cantilever R 0.1 m"}),
            )
        },
        json!({"version": 1, "material": mat, "size": "30",
               "fixed": [{"body": 1, "point": [0.0, 0.0, 0.0], "normal": [-1.0, 0.0, 0.0], "label": "clamped end x = 0"}],
               "loads": [{"kind": "force", "faces": [face(1, [2000.0, 0.0, 0.0], [1.0, 0.0, 0.0], "end x = L")], "newtons": 1.0, "dir": [0.0, 1.0, 0.0], "each": true}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    // B-04: the cantilever tube 80 x 8 mm, L 5 m, 500 N across the end (case 2)
    save(
        "B-04-cantilever-tube-Fy.rolidium",
        |s| {
            call(
                s,
                "add_cylinder",
                json!({"radius": 40.0, "height": 5000.0, "axis": "x", "name": "Tube 80 x 8"}),
            );
            call(
                s,
                "add_cylinder",
                json!({"radius": 32.0, "height": 5002.0, "at": [-1.0, 0.0, 0.0], "axis": "x", "name": "Bore"}),
            );
            call(
                s,
                "combine_bodies",
                json!({"op": "cut", "target": 1, "tools": [2]}),
            );
        },
        json!({"version": 1, "material": mat, "size": "14",
               "fixed": [{"body": 1, "point": [0.0, 36.0, 0.0], "normal": [-1.0, 0.0, 0.0], "label": "clamped end x = 0"}],
               "loads": [{"kind": "force", "faces": [face(1, [5000.0, 36.0, 0.0], [1.0, 0.0, 0.0], "end x = L")], "newtons": 500.0, "dir": [0.0, 1.0, 0.0], "each": true}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    // B-05: the cantilever 10 x 20 mm, L 300 mm, 200 N across the end (along z, the side of 20 mm), S235 (E = 210000 MPa as in the source)
    save(
        "B-05-cantilever-bar-F.rolidium",
        |s| {
            call(
                s,
                "add_box",
                json!({"x": 300.0, "y": 10.0, "z": 20.0, "name": "Bar 10 x 20 mm"}),
            )
        },
        json!({"version": 1, "material": "steel S235", "size": "3",
               "fixed": [{"body": 1, "point": [0.0, 5.0, 10.0], "normal": [-1.0, 0.0, 0.0], "label": "clamped end x = 0"}],
               "loads": [{"kind": "force", "faces": [face(1, [300.0, 5.0, 10.0], [1.0, 0.0, 0.0], "end x = L")], "newtons": 200.0, "dir": [0.0, 0.0, 1.0], "each": true}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
    // P-01: a quarter of the tube 80 x 8 mm, 800 mm long, 10 MPa inside, open ends (the axial constraint at the end z = 0 only)
    let c = std::f64::consts::FRAC_1_SQRT_2;
    save(
        "P-01-thick-tube-pressure.rolidium",
        |s| {
            call(
                s,
                "add_cylinder",
                json!({"radius": 40.0, "height": 800.0, "name": "Tube 80 x 8, a quarter (symmetry planes x = 0 and y = 0)"}),
            );
            call(
                s,
                "add_cylinder",
                json!({"radius": 32.0, "height": 802.0, "at": [0.0, 0.0, -1.0], "name": "Bore"}),
            );
            call(
                s,
                "combine_bodies",
                json!({"op": "cut", "target": 1, "tools": [2]}),
            );
            call(
                s,
                "add_box",
                json!({"x": 50.0, "y": 50.0, "z": 800.0, "name": "Quarter"}),
            );
            call(
                s,
                "combine_bodies",
                json!({"op": "intersect", "target": 1, "tools": [3]}),
            );
        },
        json!({"version": 1, "material": mat, "size": "5",
               "fixed": [
                 {"body": 1, "point": [0.0, 36.0, 400.0], "normal": [-1.0, 0.0, 0.0], "label": "plane x = 0 (symmetry)", "dofs": [true, false, false]},
                 {"body": 1, "point": [36.0, 0.0, 400.0], "normal": [0.0, -1.0, 0.0], "label": "plane y = 0 (symmetry)", "dofs": [false, true, false]},
                 {"body": 1, "point": [36.0 * c, 36.0 * c, 0.0], "normal": [0.0, 0.0, -1.0], "label": "end z = 0 (held along z)", "dofs": [false, false, true]}],
               "loads": [{"kind": "pressure", "faces": [face(1, [32.0 * c, 32.0 * c, 400.0], [-c, -c, 0.0], "the bore")], "mpa": 10.0}],
               "print_axis": 2, "print_percent": 50.0, "material_follows": false}),
    );
}

/// The largest movement in mm from the text of `analyze`.
fn movement(text: &str) -> f64 {
    let line = text
        .lines()
        .find(|l| l.starts_with("Largest movement:"))
        .expect("the line Largest movement");
    line.trim_start_matches("Largest movement:")
        .trim()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn the_ready_files_of_the_verification_cases_open_and_give_the_movement_of_the_document() {
    for case in CASES {
        let mut s = Server::new(Some(&root()), Duration::from_secs(600)).unwrap();
        call(&mut s, "open_document", json!({"path": case.file}));
        let r = s.call_tool("analyze", &json!({})).unwrap();
        assert!(!r.is_error, "{}: {}", case.file, r.text);
        let got = movement(&r.text);
        let dev = (got / case.expected_mm - 1.0) * 100.0;
        println!(
            "{}: {got:.6e} mm against {:.6e} ({dev:+.2} %), {}",
            case.file, case.expected_mm, case.what
        );
        assert!(
            dev.abs() < 2.0,
            "{}: {got} mm against {} mm ({dev:+.2} %)",
            case.file,
            case.expected_mm
        );
    }
}

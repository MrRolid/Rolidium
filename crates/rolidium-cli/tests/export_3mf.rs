// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The 3MF export: bodies as objects of their own with their colours and the colours of their faces; written, then read again by Rolidium's own reader (the same shapes, the same number
//! of objects, the same colours).

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn server() -> (Server, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("rolidium-3mf-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    (Server::new(Some(&d), Duration::from_secs(120)).unwrap(), d)
}

fn ok(s: &mut Server, tool: &str, args: Value) -> String {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    let t = r["content"][0]["text"].as_str().unwrap_or("").to_string();
    assert!(r["isError"].is_null(), "{tool} {args}: {t}");
    t
}

fn volume(m: &rolidium_mesh::TriMesh) -> f64 {
    m.signed_volume()
}

#[test]
fn bodies_become_objects_with_their_colours_and_face_colours() {
    let (mut s, dir) = server();
    ok(&mut s, "add_box", json!({"x": 40, "y": 30, "z": 20}));
    ok(&mut s, "set_color", json!({"color": "#336699", "body": 1}));
    ok(
        &mut s,
        "set_face_color",
        json!({"face": "top", "color": "red", "body": 1}),
    );
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 6, "height": 25, "at": [60, 15, 0]}),
    );
    ok(&mut s, "set_color", json!({"color": "green", "body": 2}));
    ok(
        &mut s,
        "add_cylinder",
        json!({"radius": 3, "height": 10, "at": [90, 15, 0]}),
    );
    let t = ok(
        &mut s,
        "export_3mf",
        json!({"path": "model.3mf", "bodies": [1, 2]}),
    );
    assert!(
        t.contains("2 object(s)") && t.contains("with a colour of their own"),
        "{t}"
    );
    let bytes = std::fs::read(dir.join("model.3mf")).unwrap();
    let parts = rolidium_mesh::threemf::parse(&bytes).unwrap();
    // two objects, the third body was not asked for
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].name, "Box");
    assert_eq!(parts[0].color, Some([0x33, 0x66, 0x99]));
    assert_eq!(
        parts[1].color.map(|c| c[1] > c[0] && c[1] > c[2]),
        Some(true),
        "{:?}",
        parts[1].color
    );
    // the shapes: the volumes of the meshes are those of the solids (a box, a cylinder)
    assert!(
        (volume(&parts[0].mesh) - 40.0 * 30.0 * 20.0).abs() < 1.0,
        "{}",
        volume(&parts[0].mesh)
    );
    let cyl = std::f64::consts::PI * 36.0 * 25.0;
    assert!(
        (volume(&parts[1].mesh) - cyl).abs() / cyl < 0.01,
        "{}",
        volume(&parts[1].mesh)
    );
    // the red top: two triangles of the box have a colour of their own
    let red = parts[0]
        .triangle_colors
        .iter()
        .filter(|c| c.map(|c| c[0] > 200 && c[1] < 60) == Some(true))
        .count();
    assert_eq!(red, 2, "the two triangles of the top");
    assert!(parts[1].triangle_colors.is_empty());
    // all the bodies when none is asked for
    let t = ok(&mut s, "export_3mf", json!({"path": "all.3mf"}));
    assert!(t.contains("3 object(s)"), "{t}");
    // the file is a zip with the three parts of a 3MF package
    let z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let names: Vec<String> = z
        .file_names()
        .filter_map(|n| n.ok().map(|c| c.to_string()))
        .collect();
    for n in ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"] {
        assert!(names.iter().any(|x| x == n), "{names:?}");
    }
}

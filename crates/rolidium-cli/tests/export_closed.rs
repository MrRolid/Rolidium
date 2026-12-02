//! The STL export must never write a mesh with holes (0.4.2, A3).
use rolidium_cli::mcp::Server;
use rolidium_cli::Runner;
use serde_json::json;
use std::time::Duration;

#[test]
fn a_mesh_with_a_missing_triangle_is_open_and_a_solid_mesh_is_closed() {
    let mut r = Runner::new();
    r.quiet = true;
    r.run_script("box 40 30 20\nround 4 edges 0 1 2 3\n").unwrap();
    let solid = &r.doc.bodies()[0].solid;
    for dev in [0.001, 0.01, 0.1] {
        let m = solid.mesh(dev, 10f64.to_radians()).unwrap();
        assert_eq!(m.open_edges(), 0, "deviation {dev}");
        let (m2, used, open) = solid.mesh_closed(dev, 10f64.to_radians()).unwrap();
        assert_eq!((open, used), (0, dev));
        assert_eq!(m2.triangle_count(), m.triangle_count());
    }
    let mut m = solid.mesh(0.05, 10f64.to_radians()).unwrap();
    m.indices.truncate(m.indices.len() - 3);
    m.tri_face.truncate(m.tri_face.len() - 1);
    assert!(
        m.open_edges() >= 3,
        "a missing triangle leaves its three edges open"
    );
}

#[test]
fn export_stl_writes_a_closed_mesh_at_a_fine_deviation() {
    let d = std::env::temp_dir().join(format!("rolidium-export-closed-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let mut s = Server::new(Some(&d), Duration::from_secs(300)).unwrap();
    let call = |s: &mut Server, tool: &str, args: serde_json::Value| {
        let o = s.call_tool(tool, &args).unwrap();
        assert!(!o.is_error, "{tool}: {}", o.text);
        o.text
    };
    call(&mut s, "add_cylinder", json!({"radius": 20, "height": 10}));
    call(&mut s, "add_box", json!({"x": 30, "y": 30, "z": 10}));
    let t = call(
        &mut s,
        "export_stl",
        json!({"path": "fine.stl", "deviation": 0.001}),
    );
    assert!(!t.contains("holes"), "a closed mesh needs no remark: {t}");
    let bytes = std::fs::read(d.join("fine.stl")).unwrap();
    let mesh = rolidium_mesh::stl::parse(&bytes).unwrap();
    let a = rolidium_mesh::check::analyse(&mesh);
    assert_eq!(a.report.open_edges, 0, "the file written is closed");
}

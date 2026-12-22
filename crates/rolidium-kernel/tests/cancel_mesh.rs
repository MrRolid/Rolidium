// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A mesh that is handed over is whole, and a cancelled one is never taken for a finished one.
//!
//! Two causes gave a mesh that was not whole. The cancel flag is global and the next job clears it: a mesher that was stopped half way and then looked at the cleared flag used to
//! hand back a mesh with missing faces. And the mesher itself, never cancelled, can leave the middle of a long round face undivided, with triangles across the tube (R3-7: a face with
//! 75 % of its area, closed and without any error); this test failed now and then because a mesh that ran to its end under load was one of those.
//! A test binary of its own: the flag is global.
use glam::DVec3;
use rolidium_kernel::*;

/// A round wire of 1 mm wound on a cone.
fn wire(radius: f64, turns: f64) -> Solid {
    let half = ((20.0_f64 - 10.0) / 30.0).atan().to_degrees();
    let h = HelixDef {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        x_dir: DVec3::X,
        radius,
        pitch: 3.0,
        turns,
        right: true,
        start_deg: 0.0,
        cone_deg: -half,
    };
    let path = Path::build(PathSource::Helix(h)).unwrap();
    let t = path.start_tangent;
    let disc = Profile {
        loops: vec![vec![ProfileSegment::Circle {
            center: [0.0, 0.0],
            radius: 0.5,
        }]],
    };
    let input = LoftInput::Profile {
        profile: &disc,
        origin: path.start,
        normal: t,
        x_dir: t.cross(DVec3::Z).normalize(),
    };
    Solid::sweep(&input, &path, &SweepOptions::default())
        .unwrap()
        .solid
}

/// Every face has its area to 3 %, and no edge is open.
fn whole(s: &Solid, exact: &[f64], m: &Mesh, what: &str) {
    let area = m.area_per_face(s.face_count());
    for (i, a) in area.iter().enumerate() {
        assert!(
            (0.97..1.03).contains(&(a / exact[i])),
            "{what}: face {i} has {:.0} % of its area",
            100.0 * a / exact[i]
        );
    }
    assert_eq!(m.open_edges(), 0, "{what}: open edges");
}

fn areas(s: &Solid) -> Vec<f64> {
    s.faces().map(|f| s.face_info(f).unwrap().area).collect()
}

#[test]
fn a_mesh_is_whole_or_an_error() {
    reset_cancel();
    // the mesher left faces of these undivided every time: one with 87 % of its area at 0.003 mm, one at 0.0045 mm
    for (radius, turns, deviation) in [(13.0, 1.5, 0.003), (20.0, 1.0, 0.0045)] {
        let s = wire(radius, turns);
        let m = s.mesh(deviation, 0.1).unwrap();
        whole(&s, &areas(&s), &m, &format!("not cancelled, {deviation} mm"));
        // the volume of the triangles is that of the wire
        let p = |i: u32| m.positions[i as usize].as_dvec3();
        let v: f64 = m
            .indices
            .chunks(3)
            .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0)
            .sum();
        let exact = s.volume().unwrap();
        assert!((v / exact - 1.0).abs() < 0.01, "the volume {v} of {exact}");
    }

    // a cancel that one single look of the mesher sees, and that is gone at the next one (the next job cleared the flag): the first look, the last one, and those between
    let s = wire(13.0, 1.5);
    let exact = areas(&s);
    let (mut stopped, mut finished) = (0, 0);
    let mut look = 1;
    while finished < 3 {
        journal::provoke_fault(1000 + look).unwrap();
        match s.mesh(0.03, 0.1) {
            Err(KernelError::Cancelled) => stopped += 1,
            Err(e) => panic!("{e}"),
            Ok(m) => {
                finished += 1;
                whole(&s, &exact, &m, &format!("look {look}"));
            }
        }
        look += 1 + look / 3;
    }
    journal::provoke_fault(1000).unwrap();
    println!(
        "a cancel at one look: {stopped} meshes stopped, {finished} finished (the look came after the end)"
    );
    assert!(stopped >= 20, "{stopped} meshes were stopped");

    // the same with the clock, as in the window
    let mut stopped = 0;
    for delay_ms in [0u64, 1, 3, 8, 15, 30, 60, 120] {
        let solid = s.clone();
        let job = std::thread::spawn(move || solid.mesh(0.006, 0.1));
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        request_cancel();
        // the next job clears the flag soon, before the mesher has finished its way out
        std::thread::sleep(std::time::Duration::from_millis(60));
        reset_cancel();
        match job.join().unwrap() {
            Err(KernelError::Cancelled) => stopped += 1,
            Err(e) => panic!("{e}"),
            Ok(m) => whole(&s, &exact, &m, &format!("delay {delay_ms} ms")),
        }
    }
    println!("a cancel by the clock: {stopped} of 8 meshes stopped");
    whole(&s, &exact, &s.mesh(0.006, 0.1).unwrap(), "the next mesh");
}

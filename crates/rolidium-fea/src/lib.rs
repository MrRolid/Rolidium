// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Strength analysis (D95 to D97): the volume mesh of a body, the linear static analysis, the stress. A prototype: the interface is the command line (`rolidium analyze`), see
//! `docs/SIMULATION.md` for the method, the checks against solutions that can be worked out by hand and the limits.

// the numerical code loops over indices of small matrices and nodes the way the textbooks write it
#![allow(clippy::needless_range_loop)]

pub mod analysis;
pub mod gen;
pub mod machine;
pub mod material;
pub mod mech;
pub mod mesh;
pub mod netgen_mesh;
pub mod parfactor;
pub mod prepare;
pub mod quality;
pub mod refusal;
pub mod singular;
pub mod solve;
pub mod surface;
pub mod walls;

pub use analysis::{
    analyze, gauge_results, Analysis, Gauge, GaugeResult, Load, PrintSetup, Setup, SpanShape, Stats, Support,
    ULTIMATE_FACTOR,
};
pub use material::Material;
pub use mesh::{mesh_body, FeaError, MeshQuality, TetMesh};
pub use netgen_mesh::{mesh_body_netgen, mesh_worker, set_mesh_worker};
pub use surface::SurfaceMesh;

/// A length in millimetres for a text: three significant digits, no trailing zeros (`2.55`, `0.8`, `12`), so that a size that the program worked out never shows as `2.5465005334390347`.
pub fn mm(x: f64) -> String {
    if !x.is_finite() || x == 0.0 {
        return "0".into();
    }
    let digits = 2 - x.abs().log10().floor() as i32;
    let places = digits.clamp(0, 6) as usize;
    let s = format!("{x:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

static LOG: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Names the function that writes a line into the log of the program (the window does; the line must be on the disk when the function returns). The analysis says there what it starts, before it starts it:
/// when a library ends the program, the log says where.
pub fn set_log(write: fn(&str)) {
    let _ = LOG.set(write);
}

/// A line for the log of the program (nothing without `set_log`).
pub fn log(line: &str) {
    if let Some(w) = LOG.get() {
        w(line);
    }
}

#[cfg(test)]
mod mm_tests {
    #[test]
    fn lengths_are_rounded_for_texts() {
        assert_eq!(super::mm(2.5465005334390347), "2.55");
        assert_eq!(super::mm(0.8), "0.8");
        assert_eq!(super::mm(12.0), "12");
        assert_eq!(super::mm(123.456), "123");
        assert_eq!(super::mm(0.0123456), "0.0123");
    }
}

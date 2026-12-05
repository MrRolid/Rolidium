// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Strength analysis (D95 to D97): the volume mesh of a body, the linear static analysis, the stress. A prototype: the interface is the command line (`rolidium analyze`), see
//! `docs/SIMULATION.md` for the method, the checks against solutions that can be worked out by hand and the limits.

// the numerical code loops over indices of small matrices and nodes the way the textbooks write it
#![allow(clippy::needless_range_loop)]

pub mod analysis;
pub mod gen;
pub mod material;
pub mod mesh;
pub mod netgen_mesh;
pub mod quality;
pub mod singular;
pub mod solve;
pub mod surface;

pub use analysis::{
    analyze, gauge_results, Analysis, Gauge, GaugeResult, Load, PrintSetup, Setup, SpanShape, Stats, Support,
    ULTIMATE_FACTOR,
};
pub use material::Material;
pub use mesh::{mesh_body, FeaError, MeshQuality, TetMesh};
pub use netgen_mesh::mesh_body_netgen;
pub use surface::SurfaceMesh;

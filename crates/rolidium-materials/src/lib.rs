// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#![allow(clippy::needless_range_loop)]
//! The materials (shared by the mass of a body in the document and the strength analysis; it was `rolidium_fea::material` before 0.4.2): the modulus of elasticity, the Poisson number, the yield strength and the density, in the units of the analysis (millimetre, newton, megapascal; the density in tonnes
//! per cubic millimetre, so that a weight in newtons comes out of a mass in tonnes and an acceleration in millimetres per second squared).
//!
//! The numbers are typical values of handbooks and data sheets, rounded; a real material differs from batch to batch, and the plastics of a 3D printer differ with the printer, the nozzle,
//! the temperature, the layer and the filling most of all. They are a start for an estimate, not data for a design to be certified: the person can give their own numbers.

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// Modulus of elasticity (MPa = N/mm2).
    pub e: f64,
    /// Poisson number.
    pub nu: f64,
    /// Yield strength, or for a plastic the tensile strength at yield or at break (MPa).
    pub yield_strength: f64,
    /// The ultimate (tensile) strength (MPa): the stress at which the part breaks; the static test of a structure is passed when 1.5 times the working load (the ultimate load) is carried to this.
    pub ultimate: f64,
    /// Density (t/mm3; steel 7.85e-9).
    pub density: f64,
    /// Where the numbers come from.
    pub source: &'static str,
    /// A material that is printed in layers: the strength across the layers (in the direction of printing) as a part of the strength along them.
    pub printed: bool,
}

impl Material {
    pub fn custom(e: f64, nu: f64, yield_strength: f64, density: f64) -> Material {
        Material {
            name: "custom".into(),
            e,
            nu,
            yield_strength,
            // not given: a quarter more than the yield (steel and aluminium alloys are about there)
            ultimate: yield_strength * 1.25,
            density,
            source: "given by the person",
            printed: false,
        }
    }

    /// The matrix of the isotropic elasticity, 6 x 6 for the order xx, yy, zz, yz, zx, xy (the shear as the engineering strain).
    pub fn matrix(&self) -> [[f64; 6]; 6] {
        let (e, nu) = (self.e, self.nu);
        let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = e / (2.0 * (1.0 + nu));
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = lambda;
            }
            d[i][i] = lambda + 2.0 * mu;
            d[i + 3][i + 3] = mu;
        }
        d
    }
}

struct Row(&'static str, f64, f64, f64, f64, &'static str, bool, f64);

const TABLE: &[Row] = &[
    Row("steel S235", 210_000.0, 0.30, 235.0, 7.85e-9, "handbook values of structural steel (EN 10025 S235: yield 235 MPa)", false, 360.0),
    Row("steel S355", 210_000.0, 0.30, 355.0, 7.85e-9, "handbook values of structural steel (EN 10025 S355: yield 355 MPa)", false, 490.0),
    Row("stainless 304", 193_000.0, 0.29, 215.0, 8.00e-9, "typical data sheet of the annealed austenitic steel 1.4301 (0.2 % yield about 215 MPa)", false, 505.0),
    Row("aluminium 6061-T6", 69_000.0, 0.33, 276.0, 2.70e-9, "handbook values of the alloy 6061 in the temper T6 (yield 276 MPa)", false, 310.0),
    Row("aluminium 7075-T6", 71_700.0, 0.33, 503.0, 2.81e-9, "handbook values of the alloy 7075 in the temper T6 (yield 503 MPa)", false, 572.0),
    Row("brass", 100_000.0, 0.34, 200.0, 8.50e-9, "typical values of the brass CuZn37, half hard (yield about 200 MPa)", false, 340.0),
    Row("copper", 117_000.0, 0.34, 70.0, 8.94e-9, "typical values of annealed copper (yield about 70 MPa)", false, 220.0),
    Row("titanium Ti-6Al-4V", 114_000.0, 0.34, 880.0, 4.43e-9, "typical values of the annealed alloy Ti-6Al-4V (yield about 880 MPa)", false, 950.0),
    Row("PLA", 3_500.0, 0.36, 50.0, 1.24e-9, "typical data sheets of PLA filaments (tensile strength 50 to 60 MPa; printed parts are weaker)", true, 55.0),
    Row("PETG", 2_100.0, 0.38, 45.0, 1.27e-9, "typical data sheets of PETG filaments (tensile strength about 45 MPa; printed parts are weaker)", true, 50.0),
    Row("ABS", 2_200.0, 0.35, 40.0, 1.04e-9, "typical data sheets of ABS filaments (tensile strength about 40 MPa; printed parts are weaker)", true, 44.0),
    Row("nylon PA12", 1_700.0, 0.39, 45.0, 1.01e-9, "typical data sheets of nylon PA12 (sintered powder or filament: yield about 45 MPa)", true, 48.0),
    Row("TPU", 26.0, 0.48, 8.0, 1.20e-9, "typical data sheets of a TPU filament of the hardness 95A (very soft: the linear result holds for small strains only)", true, 30.0),
    Row("steel E 200 GPa", 200_000.0, 0.30, 235.0, 7.80e-9, "the steel of the verification cases of RLD-VER-001 (E = 2.0E+11 Pa, nu = 0.3, density 7800 kg/m3, as in its sources); the strengths are those of S235 and are not part of the document", false, 360.0),
];

impl Material {
    /// The density in g/cm3 (the table has it in t/mm3, the unit of the analysis).
    pub fn density_g_cm3(&self) -> f64 {
        self.density * 1.0e9
    }
}

/// A material by a name that the program used before 0.4.2 for the mass (`steel`, `aluminium`) or by the name of the table.
pub fn by_any_name(name: &str) -> Option<Material> {
    let key = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>();
    let alias = match key.as_str() {
        "steel" => "steel S235",
        "aluminium" | "aluminum" => "aluminium 6061-T6",
        "stainless" | "stainlesssteel" => "stainless 304",
        "titanium" => "titanium Ti-6Al-4V",
        "nylon" | "pa12" => "nylon PA12",
        _ => name,
    };
    by_name(alias)
}

/// The materials of the table.
pub fn all() -> Vec<Material> {
    TABLE
        .iter()
        .map(|r| Material {
            name: r.0.into(),
            e: r.1,
            nu: r.2,
            yield_strength: r.3,
            density: r.4,
            source: r.5,
            printed: r.6,
            ultimate: r.7,
        })
        .collect()
}

/// A material by its name (capitals and spaces do not count: `pla`, `Steel S235`, `steel-s235`).
pub fn by_name(name: &str) -> Option<Material> {
    let key = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let k = key(name);
    all().into_iter().find(|m| key(&m.name) == k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_found_whatever_the_spelling() {
        assert_eq!(by_name("pla").unwrap().name, "PLA");
        assert_eq!(by_name("Steel-S235").unwrap().e, 210_000.0);
        assert!(by_name("unobtainium").is_none());
        for m in all() {
            assert!(
                m.e > 0.0 && m.nu > 0.0 && m.nu < 0.5 && m.yield_strength > 0.0 && m.density > 0.0,
                "{}",
                m.name
            );
        }
    }

    #[test]
    fn the_matrix_gives_the_modulus_and_the_poisson_number_back() {
        let m = by_name("steel S235").unwrap();
        let d = m.matrix();
        // a uniaxial stress: strain xx = 1/E, yy = zz = -nu/E gives sigma = (1, 0, 0)
        let (e, nu) = (m.e, m.nu);
        let eps = [1.0 / e, -nu / e, -nu / e];
        for i in 0..3 {
            let s: f64 = (0..3).map(|j| d[i][j] * eps[j]).sum();
            assert!((s - if i == 0 { 1.0 } else { 0.0 }).abs() < 1e-12, "{i}: {s}");
        }
    }
}

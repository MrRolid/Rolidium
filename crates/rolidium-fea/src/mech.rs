// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The analytical module of the verification (level L0 of RLD-VER-001): the formulas of the textbooks of its section 6 for the bars of the basic cross sections: the properties of the sections, the cantilever with
//! the loads at its end (Euler and Timoshenko), the stresses at the clamp, the simply supported beam with a linear load, the thick tube under pressure, the cantilever vibrating and the Euler buckling. The
//! formulas are written here from the textbooks; nothing is taken from the code of any other program. `values()` works out, for every case of the document, the values that the document gives, under the
//! same identifiers as `tests/verification/reference_cases.toml`, so that the runner can compare them with the references.

use std::collections::BTreeMap;
use std::f64::consts::PI;

// ---------------------------------------------------------------------------------------------------------------------------- the sections

/// A circle of the radius `r`: the area, the second moment about a diameter, the polar one (equal to the torsion constant).
pub fn circle(r: f64) -> (f64, f64, f64) {
    (PI * r * r, PI * r.powi(4) / 4.0, PI * r.powi(4) / 2.0)
}

/// An annulus of the outer diameter `d_out` and the inner diameter `d_in`: the area, the second moment about a diameter, the polar one (= the torsion constant) and the section modulus (RLD-VER-001 6.7).
pub fn annulus(d_out: f64, d_in: f64) -> (f64, f64, f64, f64) {
    let a = PI / 4.0 * (d_out * d_out - d_in * d_in);
    let i = PI / 64.0 * (d_out.powi(4) - d_in.powi(4));
    (a, i, 2.0 * i, 2.0 * i / d_out)
}

/// A rectangle with the sides `w` (along y) and `h` (along z): the area and the second moments `(about y, about z)` = `(w h^3 / 12, h w^3 / 12)`.
pub fn rectangle(w: f64, h: f64) -> (f64, f64, f64) {
    (w * h, w * h.powi(3) / 12.0, h * w.powi(3) / 12.0)
}

/// A hollow rectangle with sharp corners: the outer sides `w`, `h` and the inner opening `wi`, `hi`: the area and the second moments about y and z.
pub fn hollow_rectangle(w: f64, h: f64, wi: f64, hi: f64) -> (f64, f64, f64) {
    let (a0, iy0, iz0) = rectangle(w, h);
    let (a1, iy1, iz1) = rectangle(wi, hi);
    (a0 - a1, iy0 - iy1, iz0 - iz1)
}

/// The torsion constant of a solid rectangle with the sides `a >= b`: the series of Saint-Venant, J = a b^3 (1/3 - 64 b / (pi^5 a) sum tanh(n pi a / (2 b)) / n^5) over the odd n.
pub fn rectangle_torsion(a: f64, b: f64) -> f64 {
    let (a, b) = if a >= b { (a, b) } else { (b, a) };
    let mut sum = 0.0;
    let mut n = 1.0;
    while n < 200.0 {
        sum += (n * PI * a / (2.0 * b)).tanh() / n.powi(5);
        n += 2.0;
    }
    a * b.powi(3) * (1.0 / 3.0 - 64.0 / PI.powi(5) * (b / a) * sum)
}

// ---------------------------------------------------------------------------------------------------------------------------- the beam

/// The shear modulus.
pub fn shear_modulus(e: f64, nu: f64) -> f64 {
    e / (2.0 * (1.0 + nu))
}

/// The deflection at the free end of a cantilever of the length `l` under the force `f` across it, with the shear of the cross section (Timoshenko, RLD-VER-001 6.2): `k` is the coefficient of the shear
/// (1.2 for a rectangle, 10/9 for a circle), `a` the area and `i` the second moment of the bending.
pub fn timoshenko_tip(f: f64, l: f64, e: f64, i: f64, g: f64, a: f64, k: f64) -> f64 {
    let phi = 12.0 * e * i / (l * l * g * a / k);
    f * l.powi(3) * (4.0 + phi) / (12.0 * e * i)
}

/// A rotation (or a displacement) from the local axes of the bar `e1 = (1, 1, 1) / sqrt 3`, `e2 = (-1, 1, 0) / sqrt 2`, `e3 = (-1, -1, 2) / sqrt 6` to the global ones (RLD-VER-001 appendix A).
pub fn to_global(local: [f64; 3]) -> [f64; 3] {
    let (s3, s2, s6) = (3f64.sqrt(), 2f64.sqrt(), 6f64.sqrt());
    [
        local[0] / s3 - local[1] / s2 - local[2] / s6,
        local[0] / s3 + local[1] / s2 - local[2] / s6,
        local[0] / s3 + 2.0 * local[2] / s6,
    ]
}

/// The moment of a simply supported beam of the length `l` under the linear load `p x / l` (the largest `p`): `(M(x) = -p (l^2 x - x^3) / (6 l))`.
pub fn linear_load_moment(p: f64, l: f64, x: f64) -> f64 {
    -p / (6.0 * l) * (l * l * x - x.powi(3))
}

/// The deflection of that beam (RLD-VER-001 6.4), `ei` the stiffness of the bending.
pub fn linear_load_deflection(p: f64, l: f64, ei: f64, x: f64) -> f64 {
    p * x / (360.0 * l * ei) * (3.0 * x.powi(4) - 10.0 * l * l * x * x + 7.0 * l.powi(4))
}

/// The place of the largest deflection of that beam: the root of 15 x^4 - 30 l^2 x^2 + 7 l^4 = 0 in (0, l).
pub fn linear_load_peak(l: f64) -> f64 {
    let r = (30.0 - (900.0f64 - 420.0).sqrt()) / 30.0;
    l * r.sqrt()
}

/// The radial displacement of a thick tube (the inner radius `b`, the outer `a`) under the internal pressure `p`, open ends (RLD-VER-001 6.6).
pub fn lame_radial(p: f64, a: f64, b: f64, e: f64, nu: f64, r: f64) -> f64 {
    p * b * b * r / (e * (a * a - b * b)) * ((1.0 - nu) + (1.0 + nu) * a * a / (r * r))
}

/// The hoop stress of Lame at the radius `r`.
pub fn lame_hoop(p: f64, a: f64, b: f64, r: f64) -> f64 {
    p * b * b / (a * a - b * b) * (1.0 + a * a / (r * r))
}

/// The roots of cos(l) cosh(l) = -1 (the bending vibration of a cantilever): the `n`-th (from 1) by the method of Newton from the asymptote (n - 1/2) pi.
pub fn cantilever_lambda(n: usize) -> f64 {
    let mut x = if n == 1 { 1.875 } else { (n as f64 - 0.5) * PI };
    for _ in 0..60 {
        let f = x.cos() * x.cosh() + 1.0;
        let d = -x.sin() * x.cosh() + x.cos() * x.sinh();
        x -= f / d;
    }
    x
}

// ---------------------------------------------------------------------------------------------------------------------------- the values

fn put(m: &mut BTreeMap<String, f64>, id: &str, v: f64) {
    m.insert(id.to_string(), v);
}

/// The values of the cases of RLD-VER-001 worked out by the formulas above, under the identifiers of `reference_cases.toml`.
pub fn values() -> BTreeMap<String, f64> {
    let mut m = BTreeMap::new();
    let (e, nu) = (2.0e11, 0.3);
    let g = shear_modulus(e, nu);
    // S-01: a tube of the outer radius 25 mm, the wall 5 mm
    {
        let (a, i, ip, w) = annulus(0.05, 0.04);
        put(&mut m, "S-01.A", a);
        put(&mut m, "S-01.A_quarter", a / 4.0);
        put(&mut m, "S-01.I", i);
        put(&mut m, "S-01.Ip", ip);
        put(&mut m, "S-01.Wo", w);
    }
    // S-02: an RHS 20 x 50 with the walls of 2 and 5 mm and sharp corners
    {
        let (a, iy, iz) = hollow_rectangle(0.02, 0.05, 0.016, 0.04);
        put(&mut m, "S-02.A", a);
        put(&mut m, "S-02.I_strong", iy);
        put(&mut m, "S-02.I_weak", iz);
        put(&mut m, "S-02.Rmax", (0.01f64.powi(2) + 0.025f64.powi(2)).sqrt());
    }
    // S-03: a circle of the radius 25 mm
    {
        let (a, i, j) = circle(0.025);
        put(&mut m, "S-03.A", a);
        put(&mut m, "S-03.I", i);
        put(&mut m, "S-03.J", j);
    }
    // S-04: a rectangle 20 x 50
    {
        let (a, iy, iz) = rectangle(0.02, 0.05);
        put(&mut m, "S-04.A", a);
        put(&mut m, "S-04.I_strong", iy);
        put(&mut m, "S-04.I_weak", iz);
        put(&mut m, "S-04.J", rectangle_torsion(0.05, 0.02));
    }
    // S-05: a thin-walled tube (units mm)
    put(&mut m, "S-05.J", PI * (10f64.powi(4) - 9f64.powi(4)) / 2.0);
    // S-06: a tube 80 x 8
    let (a6, i6, j6) = {
        let (a, i, ip, _) = annulus(0.08, 0.064);
        put(&mut m, "S-06.A", a);
        put(&mut m, "S-06.I", i);
        put(&mut m, "S-06.J", ip);
        (a, i, ip)
    };
    // S-07 (RLD-VER-001): the sections of the problem
    let (hy, hz) = (0.2, 0.1);
    let (a_r, iy_r, iz_r) = rectangle(hy, hz);
    let j_r_source = 0.45776e-4;
    let rt_source = 0.0892632;
    {
        put(&mut m, "S-07.rect.A", a_r);
        put(&mut m, "S-07.rect.Iy", iy_r);
        put(&mut m, "S-07.rect.Iz", iz_r);
        put(&mut m, "S-07.rect.Jx", rectangle_torsion(hy, hz));
        put(&mut m, "S-07.rect.Ry", hy / 2.0);
        put(&mut m, "S-07.rect.Rz", hz / 2.0);
        // the distance of the point of the torsional stress is an input of the source (the stress 1950 Pa of the case B-01 follows from it)
        put(&mut m, "S-07.rect.RT", rt_source);
        let (a, i, j) = circle(0.1);
        put(&mut m, "S-07.circ.I", i);
        put(&mut m, "S-07.circ.A", a);
        put(&mut m, "S-07.circ.J", j);
    }
    // T-01: a tension of a round bar
    {
        let (a, _, _) = circle(0.025);
        put(&mut m, "T-01.u_L", 1000.0 * 1.0 / (e * a));
        put(&mut m, "T-01.reaction", 1000.0);
        put(&mut m, "T-01.sigma", 1000.0 / a);
    }
    // T-02: the stepped bar (mm, N, MPa): from the free end the segments 1, 2 (the side 28), 3 (32), 4 (39); the forces F1 at the free end, F2 against it at the boundary 1/2, F3 as F1 at the boundary 3/4
    {
        let side = [28.0f64, 28.0, 32.0, 39.0];
        let len = [80.0, 100.0, 150.0, 140.0];
        let (f1, f2, f3) = (40_000.0, 70_000.0, 90_000.0);
        let n = [f1, f1 - f2, f1 - f2, f1 - f2 + f3];
        let ee = 2.0e5;
        let mut dl = 0.0;
        for k in 0..4 {
            let s = side[k] * side[k];
            put(&mut m, &format!("T-02.N{}", k + 1), n[k]);
            put(&mut m, &format!("T-02.sigma{}", k + 1), n[k] / s);
            dl += n[k] * len[k] / (ee * s);
        }
        put(&mut m, "T-02.S1", 28.0 * 28.0);
        put(&mut m, "T-02.S2", 32.0 * 32.0);
        put(&mut m, "T-02.S3", 39.0 * 39.0);
        put(&mut m, "T-02.R", n[3]);
        put(&mut m, "T-02.dL", dl);
    }
    // B-01 and B-02: a cantilever of the length 2 m with the unit loads at the free end
    let l = 2.0;
    struct Sec {
        a: f64,
        iy: f64,
        iz: f64,
        j: f64,
        /// the distance of the extreme fibre for the bending about y (along z) and about z (along y)
        zmax: f64,
        ymax: f64,
        /// the coefficient of the shear
        k: f64,
        /// the torsional shear stress per the unit moment, and the mean shear stress per the unit force
        r_t: f64,
    }
    let rect = Sec {
        a: a_r,
        iy: iy_r,
        iz: iz_r,
        j: j_r_source,
        zmax: hz / 2.0,
        ymax: hy / 2.0,
        k: 1.2,
        r_t: rt_source,
    };
    let circ = {
        let (a, i, j) = circle(0.1);
        Sec {
            a,
            iy: i,
            iz: i,
            j,
            zmax: 0.1,
            ymax: 0.1,
            k: 10.0 / 9.0,
            r_t: 0.1,
        }
    };
    for (case, s) in [("B-01", &rect), ("B-02", &circ)] {
        let id = |x: &str| format!("{case}.{x}");
        // the local displacements and rotations
        let ux = l / (e * s.a);
        let uy = l.powi(3) / (3.0 * e * s.iz);
        let thz = l * l / (2.0 * e * s.iz);
        let uz = l.powi(3) / (3.0 * e * s.iy);
        let thy_f = -l * l / (2.0 * e * s.iy);
        let thx = l / (g * s.j);
        let uz_my = -l * l / (2.0 * e * s.iy);
        let thy_my = l / (e * s.iy);
        let uy_mz = l * l / (2.0 * e * s.iz);
        let thz_mz = l / (e * s.iz);
        put(&mut m, &id("Fx.ux_B.local"), ux);
        put(&mut m, &id("Fx.ux_B.global"), to_global([ux, 0.0, 0.0])[0]);
        put(&mut m, &id("Fy.uy_B.local"), uy);
        put(&mut m, &id("Fy.thz_B.local"), thz);
        put(&mut m, &id("Fy.uy_B.global"), to_global([0.0, uy, 0.0])[1]);
        put(&mut m, &id("Fy.thz_B.global"), to_global([0.0, 0.0, thz])[2]);
        put(&mut m, &id("Fz.uz_B.local"), uz);
        put(&mut m, &id("Fz.thy_B.local"), thy_f);
        put(&mut m, &id("Fz.uz_B.global"), to_global([0.0, 0.0, uz])[2]);
        put(&mut m, &id("Fz.thy_B.global"), to_global([0.0, thy_f, 0.0])[1]);
        put(&mut m, &id("Mx.thx_B.local"), thx);
        put(&mut m, &id("Mx.thx_B.global"), to_global([thx, 0.0, 0.0])[0]);
        put(&mut m, &id("My.uz_B.local"), uz_my);
        put(&mut m, &id("My.thy_B.local"), thy_my);
        put(&mut m, &id("My.uz_B.global"), to_global([0.0, 0.0, uz_my])[2]);
        put(&mut m, &id("My.thy_B.global"), to_global([0.0, thy_my, 0.0])[1]);
        put(&mut m, &id("Mz.uy_B.local"), uy_mz);
        put(&mut m, &id("Mz.thz_B.local"), thz_mz);
        put(&mut m, &id("Mz.uy_B.global"), to_global([0.0, uy_mz, 0.0])[1]);
        put(&mut m, &id("Mz.thz_B.global"), to_global([0.0, 0.0, thz_mz])[2]);
        // the stresses at O (the moment of a force at the end is F l) and at x = L/2 (F l / 2)
        put(&mut m, &id("Fx.sigma_O"), 1.0 / s.a);
        put(&mut m, &id("Fx.sigma_mid"), 1.0 / s.a);
        put(&mut m, &id("Fy.sigma_O"), l * s.ymax / s.iz);
        put(&mut m, &id("Fy.sigma_mid"), l / 2.0 * s.ymax / s.iz);
        put(&mut m, &id("Fz.sigma_O"), l * s.zmax / s.iy);
        put(&mut m, &id("Fz.sigma_mid"), l / 2.0 * s.zmax / s.iy);
        put(&mut m, &id("Fz.tau_O"), 1.0 / s.a);
        put(&mut m, &id("Mx.tau_O"), s.r_t / s.j);
        put(&mut m, &id("Mx.tau_mid"), s.r_t / s.j);
        put(&mut m, &id("My.sigma_O"), s.zmax / s.iy);
        put(&mut m, &id("My.sigma_mid"), s.zmax / s.iy);
        put(&mut m, &id("Mz.sigma_O"), s.ymax / s.iz);
        put(&mut m, &id("Mz.sigma_mid"), s.ymax / s.iz);
        // the shear deformation
        put(
            &mut m,
            &id("Fy.uy_B.timo"),
            timoshenko_tip(1.0, l, e, s.iz, g, s.a, s.k),
        );
        put(
            &mut m,
            &id("Fz.uz_B.timo"),
            timoshenko_tip(1.0, l, e, s.iy, g, s.a, s.k),
        );
        // B-03: the loads together
        let (sig_n, sig_my, sig_mz) = (1.0 / s.a, s.zmax / s.iy, s.ymax / s.iz);
        let kind = if case == "B-01" { "rect" } else { "circ" };
        if case == "B-01" {
            put(&mut m, "B-03.rect.Fx_My_Mz.sigma_max", sig_n + sig_my + sig_mz);
            put(&mut m, "B-03.rect.Fx_My_Mz.sigma_corner", sig_n - sig_mz + sig_my);
            put(&mut m, "B-03.rect.Fy_Fz_Mx.tau_xy", 1.0 / s.a + s.r_t / s.j);
            put(&mut m, "B-03.rect.Fy_Fz_Mx.tau_xz", 1.0 / s.a + s.r_t / s.j);
            put(
                &mut m,
                "B-03.rect.Fy_Fz_Mx.sigma_max",
                l * s.ymax / s.iz + l * s.zmax / s.iy,
            );
            put(
                &mut m,
                "B-03.rect.Fy_Fz_Mx.sigma_opposite",
                -(l * s.ymax / s.iz + l * s.zmax / s.iy),
            );
        } else {
            put(
                &mut m,
                &format!("B-03.{kind}.Fx_My_Mz.sigma_max"),
                sig_n + (sig_my * sig_my + sig_mz * sig_mz).sqrt(),
            );
            put(
                &mut m,
                &format!("B-03.{kind}.Fy_Fz_Mx.sigma_max"),
                (2.0f64).sqrt() * l * s.ymax / s.iz,
            );
            put(
                &mut m,
                &format!("B-03.{kind}.Fy_Fz_Mx.tau"),
                1.0 / s.a + s.r_t / s.j,
            );
        }
    }
    // B-04: a tube 80 x 8, L = 5 m
    {
        let (l4, rho) = (5.0, 7800.0);
        let (a, i, j) = (a6, i6, j6);
        let (ra, rb) = (0.04, 0.032);
        let (f, mo) = (500.0, 500.0);
        put(&mut m, "B-04.1.ux_B", f * l4 / (e * a));
        put(&mut m, "B-04.1.sigma", f / a);
        put(&mut m, "B-04.1.eps", f / a / e);
        put(&mut m, "B-04.2.uy_B", f * l4.powi(3) / (3.0 * e * i));
        put(&mut m, "B-04.2.thz_B", f * l4 * l4 / (2.0 * e * i));
        put(&mut m, "B-04.2.kappa_O", f * l4 / (e * i));
        put(&mut m, "B-04.3.uz_B", f * l4.powi(3) / (3.0 * e * i));
        put(&mut m, "B-04.3.thy_B", -f * l4 * l4 / (2.0 * e * i));
        put(&mut m, "B-04.4.thx_B", mo * l4 / (g * j));
        // the number that the document calls the shear strain is the twist of the bar per unit of the length, M / (G J)
        put(&mut m, "B-04.4.gamma", mo / (g * j));
        put(&mut m, "B-04.4.tau_b", mo * rb / j);
        put(&mut m, "B-04.4.tau_a", mo * ra / j);
        put(&mut m, "B-04.5.thy_B", mo * l4 / (e * i));
        put(&mut m, "B-04.5.uz_B", -mo * l4 * l4 / (2.0 * e * i));
        put(&mut m, "B-04.5.sigma_b", mo * rb / i);
        put(&mut m, "B-04.5.sigma_a", mo * ra / i);
        put(&mut m, "B-04.5.kappa", mo / (e * i));
        put(&mut m, "B-04.6.thz_B", mo * l4 / (e * i));
        put(&mut m, "B-04.6.uy_B", mo * l4 * l4 / (2.0 * e * i));
        let p = rho * a * 10.0;
        put(&mut m, "B-04.7.uz_B", -p * l4.powi(4) / (8.0 * e * i));
        put(&mut m, "B-04.7.M_O", p * l4 * l4 / 2.0);
    }
    // B-05 (mm, N, MPa)
    {
        let (b, h, l5, f, ee): (f64, f64, f64, f64, f64) = (10.0, 20.0, 300.0, 200.0, 210_000.0);
        let iz = b * h.powi(3) / 12.0;
        put(&mut m, "B-05.Iz", iz);
        put(&mut m, "B-05.M_O", f * l5);
        put(&mut m, "B-05.sigma_O", f * l5 * (h / 2.0) / iz);
        put(&mut m, "B-05.sigma_mid", f * l5 / 2.0 * (h / 2.0) / iz);
        put(&mut m, "B-05.u_B", f * l5.powi(3) / (3.0 * ee * iz));
    }
    // B-06 and B-07: a simply supported beam of the length 6 m under the load 1000 x N/m
    {
        let (l6, p) = (6.0, 6000.0);
        let (_, i_t, _, _) = annulus(0.2, 0.18);
        let (_, i_s, _) = circle(0.1);
        let x_m = l6 * 3f64.sqrt() / 3.0;
        let m_max = linear_load_moment(p, l6, x_m);
        let r_o = p * l6 / 6.0;
        let r_b = p * l6 / 3.0;
        put(&mut m, "B-06.Iz", i_t);
        put(&mut m, "B-06.R_O", r_o);
        put(&mut m, "B-06.R_B", r_b);
        put(&mut m, "B-06.V_O", r_o);
        put(&mut m, "B-06.V_L", -r_b);
        put(&mut m, "B-06.Mmax", m_max);
        let xp = linear_load_peak(l6);
        put(&mut m, "B-06.x_umax", xp);
        put(&mut m, "B-06.u_max", linear_load_deflection(p, l6, e * i_t, xp));
        put(&mut m, "B-06.sigma_mid", m_max * 0.095 / i_t);
        put(&mut m, "B-06.sigma_neutral", 0.0);
        put(&mut m, "B-06.sigma_outer", m_max.abs() * 0.1 / i_t);
        put(&mut m, "B-07.V_O", r_o);
        put(&mut m, "B-07.V_L", -r_b);
        put(&mut m, "B-07.Mz", m_max);
        put(&mut m, "B-07.sigma", m_max.abs() * 0.1 / i_s);
        put(&mut m, "B-07.u_max", linear_load_deflection(p, l6, e * i_s, xp));
    }
    // B-08: the RHS 100 x 40 x 6 of the length 10 m, a clamp and a simple support, q = 0.8 kN/m (kN, m)
    {
        let (q, l8) = (0.8, 10.0);
        let w_el = 30.44e-6; // m3, the value of the source (section S-08)
        put(&mut m, "B-08.M_Ed", q * l8 * l8 / 8.0);
        put(&mut m, "B-08.V_Ed", 5.0 * q * l8 / 8.0);
        put(&mut m, "B-08.R_B", q * l8 - 5.0 * q * l8 / 8.0);
        put(&mut m, "B-08.sigma", q * l8 * l8 / 8.0 * 1e3 / w_el / 1e6);
    }
    // P-01: the tube 80 x 8 under 10 MPa inside, open ends
    {
        let (a, b, p) = (0.04, 0.032, 1.0e7);
        put(&mut m, "P-01.ur_mid", lame_radial(p, a, b, e, nu, 0.036));
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for k in 0..=1000 {
            let r = b + (a - b) * k as f64 / 1000.0;
            let u = lame_radial(p, a, b, e, nu, r);
            lo = lo.min(u);
            hi = hi.max(u);
        }
        put(&mut m, "P-01.ur_min", lo);
        put(&mut m, "P-01.ur_max", hi);
        put(&mut m, "P-01.sth_b", lame_hoop(p, a, b, b));
        put(&mut m, "P-01.sth_a", lame_hoop(p, a, b, a));
        put(&mut m, "P-01.eth_a", lame_hoop(p, a, b, a) / e);
        put(&mut m, "P-01.lame_b", lame_hoop(p, a, b, b));
        put(&mut m, "P-01.lame_a", lame_hoop(p, a, b, a));
    }
    // M-01: the bending frequencies of the cantilever tube 80 x 8, L = 5 m
    {
        let (l4, rho) = (5.0, 7800.0);
        for k in 1..=4 {
            let lam = cantilever_lambda(k);
            put(&mut m, &format!("M-01.lambda{k}"), lam);
            put(
                &mut m,
                &format!("M-01.f{k}.analytical"),
                (lam / l4).powi(2) / (2.0 * PI) * (e * i6 / (rho * a6)).sqrt(),
            );
        }
    }
    // K-01: the buckling of a bar 20 x 60, L = 1200 mm (mm, N, MPa)
    {
        let (b, h, l1, ee, su): (f64, f64, f64, f64, f64) = (20.0, 60.0, 1200.0, 2.1e5, 210.0);
        let imin = h * b.powi(3) / 12.0;
        let i_r = (imin / (b * h)).sqrt();
        put(&mut m, "K-01.Imin", imin);
        put(&mut m, "K-01.i", i_r);
        put(&mut m, "K-01.lambda", l1 / i_r);
        put(&mut m, "K-01.lambda_m", PI * (ee / su).sqrt());
        put(&mut m, "K-01.Fcrit", PI * PI * ee * imin / (l1 * l1));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formulas_reproduce_a_few_numbers_of_the_document() {
        let v = values();
        assert!((v["S-01.A"] - 7.0685745e-4).abs() / 7.0685745e-4 < 1e-4);
        assert!((v["B-01.Fy.uy_B.local"] - 2.0e-7).abs() < 1e-12);
        assert!((v["B-06.Mmax"] + 13856.41).abs() < 0.01);
        assert!((cantilever_lambda(1) - 1.87510407).abs() < 1e-7);
        assert!((v["K-01.Fcrit"] - 57572.7).abs() < 0.5);
    }
}

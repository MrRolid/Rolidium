# VERIFICATION_TESTS – Mechanical verification test specification

| Item | Value |
|---|---|
| Specification | Rolidium mechanical verification tests |
| Revision | 1.0 (2026-12-05) |
| Binding reference data | `docs/verification/RLD-VER-001-en.md` (Czech equivalent `docs/verification/RLD-VER-001-cs.md`) |
| Audience | Development agent and maintainer of Rolidium |

This file tells the development agent what to implement and how to test it. All reference values, sources, classes (Z/P/R), comparison rules and tolerances are defined in RLD-VER-001. If this file and RLD-VER-001 disagree, RLD-VER-001 wins.

## 1 Ground rules

1. Reference values are copied exactly from RLD-VER-001. Never round, "fix" or re-derive them in the test data.
2. A failing test is never fixed by changing a reference value or widening a tolerance. Either the code is wrong, or RLD-VER-001 needs a revision, which only the maintainer decides. Report it instead.
3. Clean room: implement all formulas and solvers yourself. Do not copy, translate or port code from Code_Aster, CalculiX, Elmer or any other program. Only the published data and formulas in RLD-VER-001 may be used.
4. Tests of levels that cannot run yet (L2 before the solver exists, L3) are written now, compile, and are marked ignored with the reason `requires L2 solver` or `outlook L3`. They must not be deleted.
5. Git commits must not contain a `Co-Authored-By` line or any other AI attribution.
6. Do not create side branches. Work in the main branch as usual for this project.

## 2 Files to create

| Path | Content |
|---|---|
| `tests/verification/reference_cases.toml` | Machine-readable copy of every reference value of RLD-VER-001 that a test uses. One entry per value. |
| analytical module (place it where it fits the existing architecture, e.g. a `mech` or `analysis` module) | Formulas of RLD-VER-001 section 6: section properties of circle, annulus, rectangle, hollow rectangle with sharp corners; cantilever end loads (Euler and Timoshenko); stresses per 6.3; simply supported beam with linear load (6.4); cantilever with distributed load (6.5); Lamé thick tube (6.6); Euler buckling (6.8). |
| section properties from geometry | Function that takes a body (B-rep), cuts it by a plane perpendicular to a given axis and returns $A$, centroid, $I_y$, $I_z$, $I_{yz}$, $I_p$. Also body volume (already exists, reuse). |
| `tests/verification.rs` (or the project's equivalent test location) | Data-driven test runner reading `reference_cases.toml`. |
| verification report | Each run writes `target/verification/report.md` and prints a summary to stdout. |
| CLI entry | `rolidium --verify [--level L0\|L1\|L2\|L3] [--report <path>]` runs the same tests outside `cargo test` and writes the report. Exit code 0 when all non-ignored cases pass, 1 otherwise. |

### 2.1 Format of `reference_cases.toml`

```toml
[[value]]
case      = "B-01"            # case id from RLD-VER-001
id        = "B-01.Fy.uy_B"    # unique value id
level     = ["L0", "L2"]      # levels that use this value
quantity  = "u_y(B)"
value     = 2.000E-07         # exactly as in RLD-VER-001
unit      = "m"
class     = "P"               # Z, P or R
sig_digits = 4                # significant digits as written in RLD-VER-001
doc_ref   = "RLD-VER-001 7.3 B-01"
note      = "local value, Euler beam"
```

Every case from RLD-VER-001 section 7 is represented, including M-01 and K-01 (level L3).

## 3 Tolerance rule

The effective tolerance of each value is

$$tol_{eff} = \max\left(tol_{level},\; \frac{0.5 \cdot 10^{\,e - n + 1}}{|v|}\right)$$

where $v$ is the reference value, $e$ its decimal exponent ($v = m \cdot 10^e$, $1 \le |m| < 10$) and $n$ = `sig_digits`. The level tolerances are those in RLD-VER-001 section 8.2:

| Level / quantity | $tol_{level}$ |
|---|---|
| L0 all | 0.01 % |
| L1 exact B-rep | 0.01 % |
| L1 faceted geometry | 0.5 % (report the number of circle segments) |
| L2 displacements | 2 % |
| L2 stresses in the evaluation section | 3 % |
| L2 equilibrium (sum of reactions vs. loads) | 0.1 % |
| Exception (erratum E-3): torsion constant of a solid rectangle | 0.1 % |

For reference values equal to zero, compare the absolute value against 1E-6 of the largest value of the same quantity in the same case.

## 4 Level L0 – analytical module (implement now)

The analytical module, fed with the inputs of each case, must reproduce every class Z and class P value that follows from a formula in RLD-VER-001 section 6.

| Case | What L0 computes |
|---|---|
| S-01, S-02, S-03, S-04, S-06, S-07 | $A$, $I_y$, $I_z$, $I_p$, $W_o$; $J$ for circle and annulus |
| S-04, S-07 rectangle | $J$ of a solid rectangle by the Saint-Venant series (tolerance 0.1 %, erratum E-3) |
| S-05 | $J$ of the thin tube (mm units) |
| T-01 | $u(L)$, $\sigma_{xx}$ |
| T-02 | $S_i$, $N_i$, $\sigma_i$, $\Delta L$ with the layout given in RLD-VER-001 7.2 |
| B-01, B-02 | all local displacements and rotations (Euler), Timoshenko displacements, stresses at $O$ and at $L/2$; global components via the matrix of Appendix A |
| B-03 | combined stresses |
| B-04 | local displacements and rotations, stresses at $r = b$ and $r = a$, self-weight case ($p = \rho A g$), global components with axes $x$ = (0.8, 0.6, 0), $y$ = (-0.6, 0.8, 0), $z$ = (0, 0, 1) |
| B-05 | $I_z$, $M$, $\sigma$, deflection |
| B-06, B-07 | reactions, $V$, $M_{max}$ and its location, $u_{max}$ and its location (exact curve of 6.4), stresses (mid-wall and outer surface) |
| B-08 | $\sigma = M_{Ed}/W_{el,y}$, reaction at the simple support |
| P-01 | $u_r$ at $b$, mid-surface and $a$; $\sigma_\theta$ at $b$ and $a$ |
| M-01 | analytical $f_1 .. f_4$ with the factor $1/(2\pi)$ |
| K-01 | $I_{min}$, $i$, $\lambda$, $\lambda_m$, $F_{crit}$ (Euler and Tetmajer variant) |

## 5 Level L1 – section properties and volume from geometry (implement now)

For each case, build the body in Rolidium programmatically (through the same internal API that the user tools and the MCP server use), cut it at mid-length perpendicular to the bar axis and compare $A$, $I_y$, $I_z$ (and $I_p$ where given) with the reference. Also check that the body volume equals $A \cdot L$ within the same tolerance. Report whether the geometry was exact B-rep or faceted, and the number of circle segments.

| Case | Body to build (dimensions in mm, length along $x$) |
|---|---|
| S-01 | tube, outer diameter 50, inner diameter 40, length 100 |
| S-02 | RHS, outer 20 x 50, inner opening 16 x 40 centred, sharp corners, length 100 |
| S-03 | solid round bar, diameter 50, length 100 |
| S-04 | solid rectangular bar 20 x 50, length 100 |
| S-06 | tube, outer diameter 80, inner diameter 64, length 100 |
| S-07 | solid rectangular bar 200 x 100, length 2000; solid round bar diameter 200, length 2000 |
| S-08 | RHS 100 x 40, wall 6, outer corner radius 12, inner corner radius 6, length 1000. Build it with the Rolidium fillet tool, not as an imported shape. |

$J$ of non-circular sections is not part of L1 (it needs a torsion solver). Add it to L2 when a section torsion solver exists.

## 6 Level L2 – 3D stress analysis (write now, mark ignored)

Write the setup of each case now so that it only needs the solver to run. Rules from RLD-VER-001 sections 8.3 to 8.6 apply: evaluation sections away from clamps and point loads, boundary conditions as in 8.4, Timoshenko reference for stocky bars, at least three refined meshes with a convergence check, element and node counts in the report.

| Case | Model (SI unless stated) | Boundary conditions and loads | Compare |
|---|---|---|---|
| T-01 | round bar R 0.025, L 1, E 2.0E+11, nu 0.3 | end face at $x$ = 0 fixed axially, minimal rigid-body constraints; 1000 N uniformly on the end face at $x$ = L | $u(L)$, $\sigma_{xx}$ at mid-length, reaction |
| T-02 | stepped square bar as in RLD-VER-001 7.2 (mm, MPa) | clamp at the end of segment 4; $F_1$, $F_2$, $F_3$ as surface loads | $\sigma$ at the middle of each segment, $\Delta L$, reaction |
| B-01 | bar 0.2 x 0.1, L 2, E 2.0E+11, nu 0.3 | face $x$ = 0 clamped; unit loads on face $x$ = L, each case separately | local $u$, $\theta$ at $B$ (Timoshenko reference for $F_y$, $F_z$); $\sigma_{xx}$ at $x = L/2$; torsional $\tau$ at mid-length |
| B-01 oriented | same bar, axis along (1, 1, 1) | as above in local axes | global components from RLD-VER-001 7.3 |
| B-02 | round bar R 0.1, L 2 | as B-01 | as B-01 |
| B-03 | B-01 and B-02 geometry | combined loads | combined stresses at $x = L/2$ (bending part scaled by the moment at $L/2$, see RLD-VER-001 8.3) |
| B-04 | tube 80 x 8 mm, L 5, E 2.0E+11, nu 0.3, rho 7800 | clamp at $O$; cases 1 to 7 | local displacements and rotations at $B$; $\tau$ at $r = b$ and $r = a$; $\sigma_{xx}$ at $r = b$ and $r = a$ at mid-length; self-weight $u_z(B)$ and reaction moment |
| B-05 | bar 10 x 20 mm, L 300 mm, E 210000 MPa | clamp at $x$ = 0; 200 N on the end face | $\sigma$ at $x = L/2$, $y = h/2$; deflection at $B$ |
| B-06 | tube R 0.1, e 0.01, L 6 | simple supports at both ends (line supports at the bottom of the end sections, plus minimal constraints); surface load varying linearly from 0 to 6000 N/m | reactions, $u_{y,max}$ and its position, $\sigma_{xx}$ at the outer surface at $x$ = 3.4641 |
| B-07 | round bar R 0.1, L 6 | as B-06 | reactions, $\sigma_{xx}$ at $x$ = 3.4641, $u_{y,max}$ |
| B-08 | RHS 100 x 40 x 6 with fillets (S-08), L 10 m, E 210 GPa, nu 0.3 | clamp at left end, simple support at right end, torsion prevented at both ends; 0.8 kN/m on the top face | reaction at the simple support, reaction moment at the clamp; $\sigma_{xx}$ near the clamp is compared only in the report as information (stress concentration) |
| P-01 | tube 80 x 8 mm, length at least 10 x outer diameter, open ends | 1.0E+07 Pa on the inner face, axial rigid-body constraint only at one end section | $u_r$ and $\sigma_\theta$ at $r = b$ and $r = a$ in the middle third of the length |

## 7 Level L3 – outlook (write now, mark ignored)

| Case | Compare |
|---|---|
| M-01 | first 4 bending frequencies of the cantilever tube (each double) |
| K-01 | Euler critical load, and the Tetmajer variant only as information |

## 8 Report format

`target/verification/report.md` contains:

1. Header: Rolidium version, git commit, date and time, levels run, RLD-VER-001 revision.
2. Summary: counts of passed, failed and ignored values per level.
3. Table per case: value id, quantity, reference, class, computed, deviation in %, effective tolerance in %, result (PASS, FAIL, IGNORED with reason).
4. For L1: geometry type (B-rep or faceted) and number of circle segments.
5. For L2: mesh sizes (elements, nodes) of each convergence step and the convergence verdict.

## 9 Acceptance of the first implementation step

- `reference_cases.toml` covers all cases of RLD-VER-001 section 7.
- L0 and L1 tests pass.
- L2 and L3 tests compile and are marked ignored with a reason.
- `cargo test --test verification` and `rolidium --verify` both produce the report.
- Any value that cannot be reproduced is listed at the end of the report with a short explanation, without changing the reference data.

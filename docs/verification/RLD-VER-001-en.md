# RLD-VER-001 – Verification basis: elasticity and strength of bars with basic cross-sections

| Item | Value |
|---|---|
| Document number | RLD-VER-001 |
| Language version | EN (equivalent Czech version: `RLD-VER-001-cs.md`) |
| Revision | 1.0 |
| Issue date | 2026-12-05 |
| Project | Rolidium (rolidium.com) |
| Publisher | Rolid spol. s r.o. |
| Status | Valid – binding basis for development and testing of the analysis modules |
| Related document | `tests/verification/VERIFICATION_TESTS.md` |

## 0 Revision history

| Revision | Date | Change |
|---|---|---|
| 1.0 | 2026-12-05 | First issue. Section properties, tension, cantilever, simply supported beam, thick-walled tube, outlook on natural frequencies and buckling. |

## 1 Purpose and scope

1.1 This document collects reference problems from publicly available academic and verification sources for verifying strength calculations in Rolidium. It is the single source of truth for the reference values of the automated tests.

1.2 The scope is limited to basic bodies:

- solid round bar,
- solid rectangular bar,
- tube (annulus, thin-walled and thick-walled),
- rectangular hollow section (RHS, with sharp and with rounded corners).

1.3 Load types covered: tension and compression, plane bending by a point force, bending by a distributed load, pure bending by a moment, torsion, combinations, internal pressure in a tube. Natural frequencies and buckling are listed as outlook categories (section 7.7).

1.4 All reference values come from sources [Z1] to [Z5]. The author of this document recomputed them independently (log in Appendix B). Only the comparison rules and tolerances in section 8 are the author's own choice and are marked as such.

## 2 Rules of use

2.1 Reference values change only by a new revision of this document, with the reason stated in the revision history. A failing test is not fixed by changing a reference value or widening a tolerance without a document revision.

2.2 All quantities are in SI units (m, N, Pa) unless explicitly stated otherwise. Cases taken from sources in mm and MPa keep their original units and are marked accordingly.

2.3 Only input data, formulas and results are taken from the cited sources. No source code of other programs (Code_Aster or any other) is taken into Rolidium.

2.4 Every value carries a class according to section 4.

## 3 Sources

| Ref. | Source | Licence / availability |
|---|---|---|
| [Z1] | EDF R&D: Code_Aster, Validation manual V3.01.102, *SSLL102 – Poutre encastrée soumise à des efforts unitaires* (Straight beam subjected to unitary forces). English version: https://docaster-en-codeaster-doc-4113bb35b8213385c636b94f1536856d7f617.gitlab.io/manuals/man_v/v3/v3.01.102/index.html ; French version (2016): https://ericca.uqtr.ca/fr14.4/man_v/v3/v3.01.102.pdf | GNU FDL |
| [Z2] | EDF R&D: Code_Aster, Validation manual V3.01.106, *SSLL106 – Tuyau droit* (Straight pipe). https://docaster-en-codeaster-doc-4113bb35b8213385c636b94f1536856d7f617.gitlab.io/manuals/man_v/v3/v3.01.106/ | GNU FDL |
| [Z3] | EDF R&D: Code_Aster, Validation manual V3.01.107, *SSLL107 – Validation de MACR_CARA_POUTRE*. https://docaster-en-codeaster-doc-4113bb35b8213385c636b94f1536856d7f617.gitlab.io/manuals/man_v/v3/v3.01.107/index.html ; older version: https://www-mdp.eng.cam.ac.uk/web/CD/engapps/aster_docs/VDocs-HTML/V301107a/V301107a.pdf.html | GNU FDL |
| [Z4] | Halama R., Adámková L., Fojtík F., Frydrýšek K., Šofer M., Rojíček J., Fusek M.: *Pružnost a pevnost* (Elasticity and Strength). VŠB-TU Ostrava, project Matematika pro inženýry 21. století, 2011. https://mi21.vsb.cz/sites/mi21.vsb.cz/files/unit/pruznost_a_pevnost.pdf | freely available textbook |
| [Z5] | FERPINTA – Indústrias de Tubos de Aço, SA (in cooperation with Simões da Silva L., Santiago A., Marques L., Universidade de Coimbra): *Design manual of welded and cold-formed hollow sections*, 1st ed., 2014, Worked example 2. https://ct.upt.ro/suscos/files/2016-2018/L2_Annex_Manual_Ferpinta_vEN_20-02-14.pdf | freely available manual |

The Code_Aster sources [Z1] to [Z3] give analytical beam-theory solutions as reference and cite Batoz & Dhatt, Pilkey (*Formulas for Stress, Strain, and Structural Matrices*) and Blevins.

Sources considered and not used: NAFEMS benchmarks (paid, not freely verifiable), Ansys Verification Manual VM2 (I-section, outside the basic-body scope), MIT OCW, D. Roylance (symbolic examples only, no numeric results), VUT FAST BD002 course material (T-section, outside scope).

## 4 Reference value classes

| Class | Meaning |
|---|---|
| **Z** | The value is stated directly in the source. |
| **P** | The value is recomputed from source values: by a coordinate transformation given in the source, by a formula given in the source with source inputs, or from the linear distribution of an internal force. The recomputation is in Appendix B. |
| **R** | Reconstructed input that the source does not state in the available text. Accepted only if it reproduces the source results (the deviation is stated). To be checked against the original at the next revision. |

The precision of a class Z value is limited by the number of significant digits in the source. The value 1.35E+07 carries a rounding uncertainty of $\pm 0.37\,\%$.

## 5 Notation and conventions

5.1 The bar axis is the local $x$ axis; the cross-section lies in the $y$–$z$ plane. The clamped end is point $O$ ($x = 0$), the free end point $B$ ($x = L$).

5.2 Symbols:

| Symbol | Meaning | Unit |
|---|---|---|
| $E$, $G$, $\nu$ | Young's modulus, shear modulus, Poisson's ratio; $G = E / (2(1+\nu))$ | Pa, Pa, – |
| $A$ (also $S$) | cross-section area | m$^2$ |
| $I_y$, $I_z$ | second moment of area about $y$, $z$ | m$^4$ |
| $I_p$ | polar second moment of area, $I_p = I_y + I_z$ | m$^4$ |
| $J$ (also $J_x$, $I_T$) | torsion constant (for circle and annulus $J = I_p$) | m$^4$ |
| $W_o$ | elastic section modulus in bending | m$^3$ |
| $N$, $V$, $M$, $M_k$ | axial force, shear force, bending moment, torque | N, N, N m, N m |
| $\sigma_{xx}$, $\tau$ | normal stress, shear stress | Pa |
| $u$, $\theta$ | displacement, rotation | m, rad |

5.3 Positive stresses are tensile. Where the source gives a stress as an absolute value at the extreme fibre, it is taken over as such.

## 6 Theoretical basis (formulas taken from the sources)

6.1 Cantilever of length $L$ clamped at $O$, loaded at the free end $B$ [Z1], [Z2]:

$$u_x = \frac{F_x L}{E A}, \qquad u_y = \frac{F_y L^3}{3 E I_z}, \qquad \theta_z = \frac{F_y L^2}{2 E I_z}, \qquad \theta_x = \frac{M_x L}{G J}$$

$$u_z = -\frac{M_y L^2}{2 E I_y}, \qquad \theta_y = \frac{M_y L}{E I_y}, \qquad u_y = \frac{M_z L^2}{2 E I_z}, \qquad \theta_z = \frac{M_z L}{E I_z}$$

6.2 Shear deformation (Timoshenko beam) according to [Z1]:

$$u_y = \frac{F_y L^3 (4 + \phi_y)}{12 E I_z}, \qquad \phi_y = \frac{12 E I_z}{L^2 G A'_y}, \qquad A'_y = A / k_y$$

Coefficient $k$ according to [Z1]: rectangle 1.2, circle 10/9.

6.3 Stresses at the clamped end [Z1]:

$$\sigma_{xx} = \frac{N}{A} + \frac{M_z\, y}{I_z} - \frac{M_y\, z}{I_y}, \qquad \tau_{V} = \frac{V}{k A}, \qquad \tau_{T} = \frac{M_x R_T}{J}$$

where $R_T$ is the distance of the torsional shear stress point (for a circle $R$).

6.4 Simply supported beam of length $L$ with a linear load $f_y(x) = p\,x/L$, $p = f_y(L)$ [Z1]:

$$M_z(x) = -\frac{p}{6L}\left(L^2 x - x^3\right), \qquad |M|_{max} \text{ at } x = \frac{L\sqrt{3}}{3}$$

$$u_y(x) = \frac{p\,x}{360\,L\,E I}\left(3x^4 - 10L^2x^2 + 7L^4\right), \qquad u_{y,max} \approx 0.00652\,\frac{p L^4}{E I} \text{ at } x \approx 0.519\,L$$

6.5 Cantilever with distributed load $p$ [Z2]: $M(O) = p L^2 / 2$, $u_z(B) = p L^4 / (8 E I)$.

6.6 Thick-walled tube with inner radius $b$, outer radius $a$ and internal pressure $P$, radial displacement [Z2] (written here with $b$ = inner, $a$ = outer radius):

$$u_r(r) = \frac{P\, b^2\, r}{E\,(a^2 - b^2)}\left[(1-\nu) + (1+\nu)\frac{a^2}{r^2}\right]$$

Hoop stress (Lamé, check computation in Appendix B): $\sigma_\theta(r) = \frac{P b^2}{a^2 - b^2}\left(1 + \frac{a^2}{r^2}\right)$.

6.7 Annulus [Z4]: $I_y = I_z = \frac{\pi}{64}(D^4 - d^4)$, $I_p = \frac{\pi}{32}(D^4 - d^4)$, $W_o = \frac{\pi}{32}\,\frac{D^4 - d^4}{D}$. The section modulus of an annulus cannot be obtained by subtracting the moduli of two circles [Z4].

6.8 Euler critical load [Z4]: $F_{crit} = \pi^2 E I_{min} / L_{red}^2$, valid for slenderness $\lambda = L / i$ greater than the limit slenderness $\lambda_m = n\pi\sqrt{E/\sigma_u}$.

## 7 Reference cases

Case identifiers are permanent. The tests refer to them.

### 7.1 Section properties (category S)

**S-01 Tube, outer radius 25 mm, wall thickness 5 mm** – [Z3], modelling B

| Quantity | Value | Class |
|---|---|---|
| $R$ / $t$ | 0.025 m / 0.005 m | Z |
| $A$ | 7.0685745E-04 m$^2$ | Z |
| $A$ of a quarter section | 1.76714E-04 m$^2$ | Z |
| $I_y = I_z$ | 1.81132E-07 m$^4$ | Z |
| $I_p = J$ | 3.62264E-07 m$^4$ | P |
| $W_o = I/R$ | 7.24528E-06 m$^3$ | P |

**S-02 RHS 20 x 50 mm, sharp corners, walls 2 mm and 5 mm** – [Z3], modelling C

Outer dimensions: width 0.020 m, height 0.050 m. The vertical walls (50 mm long) are 0.002 m thick, the horizontal walls (20 mm long) 0.005 m. The inner opening is therefore 0.016 x 0.040 m (P, consistent with the area).

| Quantity | Value | Class |
|---|---|---|
| $A$ | 3.60000E-04 m$^2$ | Z |
| $I$ about the axis parallel to the 20 mm side (bending along the 50 mm height) | 1.23000E-07 m$^4$ | Z |
| $I$ about the axis parallel to the 50 mm side | 1.96800E-08 m$^4$ | Z |
| $R_{max}$ (distance of a corner from the centroid) | 2.69258E-02 m | Z |

**S-03 Solid circle R = 25 mm** – [Z3], modelling F

| Quantity | Value | Class |
|---|---|---|
| $A$ | 1.963495E-03 m$^2$ | Z |
| $I_y = I_z$ | 3.067961E-07 m$^4$ | Z |
| $J$ | 6.135900E-07 m$^4$ | Z |

**S-04 Solid rectangle 20 x 50 mm** – [Z3], modelling G

| Quantity | Value | Class |
|---|---|---|
| $A$ | 1.0000000E-03 m$^2$ | Z |
| $I$ strong axis | 2.0833333E-07 m$^4$ | Z |
| $I$ weak axis | 3.3333330E-08 m$^4$ | Z |
| $J$ | 9.9805E-08 m$^4$ | Z (see erratum E-3) |

**S-05 Thin-walled tube, outer radius 10 mm, thickness 1 mm** – [Z3], modelling I (units mm)

| Quantity | Value | Class |
|---|---|---|
| $J$ | 5401.97 mm$^4$ | Z |

**S-06 Tube 80 x 8 mm** – [Z2]

| Quantity | Value | Class |
|---|---|---|
| outer radius $a$ / inner $b$ / thickness $e$ | 0.040 / 0.032 / 0.008 m | Z |
| $A$ | 1.809557E-03 m$^2$ | Z |
| $I_y = I_z$ | 1.18707E-06 m$^4$ | Z |
| $J$ | 2.37414E-06 m$^4$ | Z |

**S-07 Sections of problem SSLL102** – [Z1], modelling A

| Section | Quantity | Value | Class |
|---|---|---|---|
| Rectangle $H_y$ = 0.2 m, $H_z$ = 0.1 m | $A$ | 0.02 m$^2$ | Z |
| | $I_y$ | 0.1666E-04 m$^4$ (exactly 1.666667E-05) | Z |
| | $I_z$ | 0.6666E-04 m$^4$ (exactly 6.666667E-05) | Z |
| | $J_x$ | 0.45776E-04 m$^4$ | Z (see erratum E-3) |
| | $R_y$ / $R_z$ / $R_T$ | 0.1 / 0.05 / 0.0892632 m | Z |
| Circle $R$ = 0.1 m | $I_y = I_z = \pi R^4/4$ | 7.853982E-05 m$^4$ | Z (formula) / P (number) |
| | $A$ | 3.141593E-02 m$^2$ | P |
| | $J = \pi R^4 / 2$ | 1.570796E-04 m$^4$ | P |

**S-08 RHS 100 x 40 x 6 mm with rounded corners** – [Z5], example 2 (units cm)

| Quantity | Value | Class |
|---|---|---|
| $h$ / $b$ / $t$ | 100 / 40 / 6 mm | Z |
| $A$ | 14.43 cm$^2$ | Z |
| $I_y$ / $W_{el,y}$ / $W_{pl,y}$ | 152.21 cm$^4$ / 30.44 cm$^3$ / 41.26 cm$^3$ | Z |
| $I_z$ / $W_{el,z}$ / $W_{pl,z}$ | 33.96 cm$^4$ / 16.98 cm$^3$ / 21.0 cm$^3$ | Z |
| $I_T$ | 99.3 cm$^4$ | Z |
| Corner radius outer / inner | 12 mm / 6 mm | R |

The source does not state the corner radii in the available text. The values $r_o = 2t$ = 12 mm and $r_i = t$ = 6 mm reproduce $A$ = 14.433 cm$^2$ (+0.02 %), $I_y$ = 152.23 cm$^4$ (+0.02 %) and $I_z$ = 34.00 cm$^4$ (+0.12 %). With the same walls and sharp corners the area would be 15.37 cm$^2$, i.e. 6.5 % more. The case therefore also verifies the modelling of rounded edges.

### 7.2 Tension and compression (category T)

**T-01 Tension of a solid round bar** – [Z3], modelling F

Solid circle $R$ = 0.025 m (S-03), length $L$ = 1 m, $E$ = 2.0E+11 Pa, pure tension $F$ = 1000 N.

| Quantity | Value | Class |
|---|---|---|
| elongation $u(L) = FL/(EA)$ | 2.54648E-06 m (rounded to 2.55E-06 in the source table) | Z |
| reaction | 1.000E+03 N | Z |
| $\sigma_{xx} = F/A$ | 5.09296E+05 Pa | P |

**T-02 Stepped bar of square cross-section, tension and compression** – [Z4], example 6.1, pp. 98–100 (units mm, N, MPa)

Square sides $a_1$ = 28, $a_2$ = 32, $a_3$ = 39 mm. $E$ = 2E+05 MPa. Forces $F_1$ = 40 kN, $F_2$ = 70 kN, $F_3$ = 90 kN. Lengths $L_1$ = 80, $L_2$ = 100, $L_3$ = 150, $L_4$ = 140 mm.

Layout (R, derived from the axial force distribution in the source, because the figure is not in the text layer): from the free end, segment 1 ($L_1$, section $a_1$), segment 2 ($L_2$, $a_1$), segment 3 ($L_3$, $a_2$), segment 4 ($L_4$, $a_3$), clamped at the end of segment 4. $F_1$ acts at the free end in tension, $F_2$ in the opposite direction at the segment 1/2 boundary, $F_3$ in the direction of $F_1$ at the segment 3/4 boundary.

| Quantity | Value | Class |
|---|---|---|
| $S_1$ / $S_2$ / $S_3$ | 784 / 1024 / 1521 mm$^2$ | Z |
| reaction $R$ | 6E+04 N | Z |
| $N$ in segments 1 / 2 / 3 / 4 | 4E+04 / -3E+04 / -3E+04 / 6E+04 N | Z |
| $\sigma$ in segments 1 / 2 / 3 / 4 | 51.02 / -38.27 / -29.30 / 39.45 MPa | Z |
| total elongation $\Delta L$ | 6.92E-03 mm | Z |

### 7.3 Cantilever (category B)

**B-01 Cantilever of rectangular section 0.2 x 0.1 m, unit loads** – [Z1], modelling A

Inputs: $L$ = 2 m, $E$ = 2.0E+11 Pa (written "2.10^11 Pa" in the source, see erratum E-1), $\nu$ = 0.3, $G$ = 7.692308E+10 Pa (P). Section S-07: $H_y$ = 0.2 m along the local $y$ axis, $H_z$ = 0.1 m along $z$. Clamped at $O$, unit load of 1 N or 1 N m at $B$, each separately. Euler-Bernoulli beam ($k_y = k_z = 1$).

The source computes a bar oriented along (1, 1, 1) and reports components in the global frame. The local values (class P) are obtained by the transformation given in the source (Appendix A). A Rolidium test may model the bar along the $x$ axis and compare local values, or model it oriented along (1, 1, 1) and compare global components.

| Load | Quantity | Local value (P) | Global component in source (Z) | $\sigma$ or $\tau$ at $O$ (Z) | $\sigma$ at $x = L/2$ (P) |
|---|---|---|---|---|---|
| $F_x$ = 1 N | $u_x(B)$ | 5.000E-10 m | $u_X$ = 2.887E-10 | $\sigma_{xx}$ = 50 Pa | 50 Pa |
| $F_y$ = 1 N | $u_y(B)$ | 2.000E-07 m | $u_Y$ = +1.414E-07 | $\sigma_{xx}$ = 3000 Pa | 1500 Pa |
| | $\theta_z(B)$ | 1.500E-07 rad | $\theta_Z$ = 1.225E-07 | | |
| $F_z$ = 1 N | $u_z(B)$ | 8.000E-07 m | $u_Z$ = 6.532E-07 | $\sigma_{xx}$ = 6000 Pa; $\tau_{xz}$ = 50 Pa (mean) | 3000 Pa |
| | $\theta_y(B)$ | -6.000E-07 rad | $\theta_Y$ = -4.243E-07 | | |
| $M_x$ = 1 N m | $\theta_x(B)$ | 5.680E-07 rad | $\theta_X$ = 3.279E-07 | $\tau_{xy} = \tau_{xz}$ = 1950.0 Pa | 1950.0 Pa |
| $M_y$ = 1 N m | $u_z(B)$ | -6.000E-07 m | $u_Z$ = -4.899E-07 | $\sigma_{xx}$ = 3000 Pa | 3000 Pa |
| | $\theta_y(B)$ | 6.000E-07 rad | $\theta_Y$ = 4.243E-07 | | |
| $M_z$ = 1 N m | $u_y(B)$ | 1.500E-07 m | $u_Y$ = 1.061E-07 | $\sigma_{xx}$ = 1500.0 Pa | 1500.0 Pa |
| | $\theta_z(B)$ | 1.500E-07 rad | $\theta_Z$ = 1.225E-07 | | |

Shear deformation (P, formula 6.2, $k$ = 1.2): $u_y(B)$ from $F_y$ = 2.0156E-07 m (+0.78 %), $u_z(B)$ from $F_z$ = 8.0156E-07 m (+0.19 %).

**B-02 Cantilever of solid circular section R = 0.1 m, unit loads** – [Z1], modelling A

Inputs as B-01, circular section $R$ = 0.1 m (S-07).

| Load | Quantity | Local value (P) | Global component in source (Z) | $\sigma$ or $\tau$ at $O$ (Z) | $\sigma$ at $x = L/2$ (P) |
|---|---|---|---|---|---|
| $F_x$ = 1 N | $u_x(B)$ | 3.1831E-10 m | $u_X$ = 1.838E-10 | $\sigma_{xx}$ = 31.83 Pa | 31.83 Pa |
| $F_y$ = 1 N | $u_y(B)$ | 1.6977E-07 m | (not stated) | $\sigma_{xx}$ = 2546.479 Pa | 1273.240 Pa |
| $F_z$ = 1 N | $u_z(B)$ | 1.6977E-07 m | $u_Z$ = 1.386E-07 | $\sigma_{xx}$ = 2546.479 Pa; $\tau_{xz}$ = 31.831 Pa (mean) | 1273.240 Pa |
| | $\theta_y(B)$ | -1.2732E-07 rad | $\theta_Y$ = -9E-08 | | |
| $M_x$ = 1 N m | $\theta_x(B)$ | 1.6552E-07 rad | $\theta_X$ = 9.556E-08 | $\tau$ = 636.62 Pa | 636.62 Pa |
| $M_y$ = 1 N m | $u_z(B)$ | -1.2732E-07 m | $u_Z$ = -1.04E-07 | $\sigma_{xx}$ = 1273.2395 Pa | 1273.2395 Pa |
| | $\theta_y(B)$ | 1.2732E-07 rad | $\theta_Y$ = 9.0E-08 | | |
| $M_z$ = 1 N m | $u_y(B)$ | 1.2732E-07 m | $u_Y$ = 9.0E-08 (9.0E-07 in source, see erratum E-2) | $\sigma_{xx}$ = 1273.2395 Pa | 1273.2395 Pa |
| | $\theta_z(B)$ | 1.2732E-07 rad | $\theta_Z$ = 1.04E-07 | | |

Shear deformation (P, $k$ = 10/9): $u_y(B)$ from $F_y$ = 1.7068E-07 m (+0.54 %).

**B-03 Cantilever, combined loads** – [Z1], modelling A

Inputs as B-01 and B-02, loads acting simultaneously.

| Combination | Section | Quantity at $O$ | Value | Class |
|---|---|---|---|---|
| $F_x = M_y = M_z$ = 1 | rectangle | $\sigma_{xx,max}$ (corner) | 4550.0 Pa | Z |
| | rectangle | $\sigma_{xx}$ at corner $(a/2, b/2)$ | 1550.0 Pa | Z |
| | circle | $\sigma_{xx,max}$ | 1832.4636 Pa | Z |
| $F_y = F_z = M_x$ = 1 | rectangle | $\tau_{xy}$ / $\tau_{xz}$ | 2000.0 / 2000.0 Pa | Z |
| | rectangle | $\sigma_{xx,max}$ / $\sigma_{xx}$ at the opposite corner | 9000.0 / -9000.0 Pa | Z |
| | circle | $\sigma_{xx,max}$ | 3601.27 Pa | Z |
| | circle | $\tau$ | 668.451 Pa | Z |

The $\tau$ values are the sum of the mean shear component $V/A$ and the torsional shear according to 6.3.

**B-04 Cantilever tube 80 x 8 mm, L = 5 m** – [Z2], modelling A

Inputs: section S-06, $L$ = 5 m, $E$ = 2.0E+11 Pa, $\nu$ = 0.3, $\rho$ = 7800 kg/m$^3$. Clamped at $O$, loaded at $B$. The source computes the tube oriented along (4, 3, 0); the local axes are $x$ = (0.8, 0.6, 0), $y$ = (-0.6, 0.8, 0), $z$ = (0, 0, 1) (P, derived from the source components). Local values govern the test; global components serve as a check.

| Case | Load (local) | Quantity | Value | Class | Global components in source (Z) |
|---|---|---|---|---|---|
| 1 | tension $N$ = 500 N | $u_x(B)$ | 6.9078E-06 m | P | $u_X$ = 5.53E-06, $u_Y$ = 4.14E-06 |
| | | $\sigma_{xx}$ | 2.76E+05 Pa (recomputed 2.7631E+05) | Z | |
| | | $\varepsilon_{xx}$ | 1.38155E-06 | Z | |
| 2 | $F_y$ = 500 N | $u_y(B)$ | 8.7751E-02 m | P | $u_X$ = -5.27E-02, $u_Y$ = 7.02E-02 |
| | | $\theta_z(B)$ | 2.6325E-02 rad | P | $\theta_Z$ = 2.63E-02 |
| | | curvature $\kappa_z(O)$ | 1.0530E-02 1/m | Z | |
| 3 | $F_z$ = 500 N | $u_z(B)$ | 8.78E-02 m | Z | |
| | | $\theta_y(B)$ | -2.6325E-02 rad | P | $\theta_X$ = 1.58E-02, $\theta_Y$ = -2.11E-02 |
| 4 | torque $M_x$ = 500 N m | $\theta_x(B)$ | 1.3689E-02 rad | P | $\theta_X$ = 1.10E-02, $\theta_Y$ = 8.21E-03 |
| | | shear strain $\gamma$ | 2.73783E-03 | Z | |
| | | $\tau$ at inner surface $r = b$ | 6.75E+06 Pa | Z (location R) | |
| | | $\tau$ at outer surface $r = a$ | 8.42E+06 Pa | Z (location R) | |
| 5 | $M_y$ = 500 N m | $\theta_y(B)$ | 1.0530E-02 rad | P | $\theta_X$ = -6.32E-03, $\theta_Y$ = 8.42E-03 |
| | | $u_z(B)$ | -2.63E-02 m | Z | |
| | | $\sigma_{xx}$ at $r = b$ | 1.35E+07 Pa | Z (location R) | |
| | | $\sigma_{xx}$ at $r = a$ | 1.6848E+07 Pa | P | |
| | | curvature | 2.1060E-03 1/m | Z | |
| 6 | $M_z$ = 500 N m | $\theta_z(B)$ | 1.05E-02 rad | Z | |
| | | $u_y(B)$ | 2.6325E-02 m | P | $u_X$ = -1.58E-02, $u_Y$ = 2.11E-02 |
| 7 | self-weight, $g$ = 10 m/s$^2$ in $-Z$ (equivalent $p$ = 141.146 N/m) | $u_z(B)$ | -4.646E-02 m | Z | |
| | | $M(O)$ | 1764.3 N m | Z | |

Stress point locations (R): the source gives stresses at element integration points without their radius. Recomputation according to 6.3 shows that point "1" corresponds to the inner surface $r = b$ and point "693" to the outer surface $r = a$ (deviation up to 0.16 %, within the source rounding).

**B-05 Cantilever of rectangular section 10 x 20 mm** – [Z4], example 8.2, pp. 146–147 (units mm, N, MPa)

Inputs: $b$ = 10 mm, $h$ = 20 mm (bending along $h$), $L$ = 300 mm, $F$ = 200 N at the free end, $E$ = 210000 MPa.

| Quantity | Value | Class |
|---|---|---|
| $I_z = b h^3 / 12$ | 6666.6 mm$^4$ | Z |
| $M_z(O) = F L$ | 60000 N mm | Z |
| $\sigma$ at the clamped end, $y = h/2$ (tension) | 90 MPa | Z |
| $\sigma$ at $x = L/2$, $y = h/2$ | 45 MPa | P |
| deflection $u(B) = F L^3 / (3 E I_z)$ | 1.2857 mm | P (formula 6.1) |

### 7.4 Simply supported beam with a linear load (category B)

**B-06 Tube R = 0.1 m, e = 0.01 m, L = 6 m** – [Z1], modelling H

Inputs: hollow circular section, outer radius $R$ = 0.1 m, thickness $e$ = 0.01 m. $L$ = 6 m, simple supports at $O$ and $B$. Linear distributed load $f_y(x)$ = 1000 $x$ [N/m] (0 at $O$, 6000 N/m at $B$). $E$ = 2.0E+11 Pa, $\nu$ = 0.3.

| Quantity | Value | Class |
|---|---|---|
| $I_z$ | 2.700984E-05 m$^4$ | P |
| reaction at $O$ / at $B$ (magnitude) | 6.0000E+03 / 1.2000E+04 N | Z |
| $V_y(0)$ / $V_y(L)$ | 6.0000E+03 / -1.2000E+04 N | Z |
| $M_{z,max}$ at $x = L\sqrt{3}/3$ = 3.4641 m | -1.3856E+04 N m (-13856.41) | Z |
| $u_{y,max}$ at $x$ = 3.115977734 m | 9.38888E-03 m | Z |
| $\sigma_{xx}$ at $x = L\sqrt{3}/3$, $\alpha$ = 90 deg, wall mid-surface $r = R - e/2$ | -4.87363E+07 Pa | Z |
| $\sigma_{xx}$ same section, $\alpha$ = 0 deg (neutral axis) | 0 Pa | Z |
| $\sigma_{xx}$ same section, outer surface $r = R$ | 5.1301E+07 Pa (magnitude) | P |

The source computes the stress at the wall mid-surface because it uses a pipe element. For a solid model, the stress at the outer surface is compared (row P).

**B-07 Solid circle R = 0.1 m, L = 6 m** – [Z1], modellings F and G

Inputs as B-06, solid circular section $R$ = 0.1 m.

| Quantity | Value | Class |
|---|---|---|
| $V_y(0)$ / $V_y(L)$ | 6.0000E+03 / -1.2000E+04 N | Z |
| $M_z$ at $x = L\sqrt{3}/3$ | -1.3856E+04 N m | Z |
| $\sigma_{xx}$ (extreme fibre) at $x = L\sqrt{3}/3$ | 1.7642E+07 Pa | Z |
| $u_{y,max}$ | 3.2287E-03 m | P (formula 6.4) |

### 7.5 Rectangular hollow section (category B)

**B-08 RHS 100 x 40 x 6 mm, beam clamped at one end and simply supported at the other** – [Z5], example 2

Inputs: section S-08 (bending about the strong axis $y$), $L$ = 10.0 m, left end clamped, right end simply supported, torsion prevented at both ends. Uniform load $q$ = 0.8 kN/m applied at the shear centre. Steel S355J0, $E$ = 210 GPa, $G$ = 81 GPa, $f_y$ = 355 MPa.

| Quantity | Value | Class |
|---|---|---|
| bending moment at the clamped end $M_{Ed}$ | 10.0 kN m | Z |
| shear force at the clamped end $V_{Ed}$ | 5.0 kN | Z |
| reaction at the simple support | 3.0 kN | P (equilibrium, $qL - V_{Ed}$) |
| $\sigma_{xx}$ at the clamped end, extreme fibre, $M_{Ed}/W_{el,y}$ | 328.5 MPa | P |
| plastic moment resistance $M_{pl,Rd}$ | 14.65 kN m | Z |

The source values are design values (the load already includes partial factors). For a linear elastic analysis it is a load like any other.

### 7.6 Thick-walled tube with internal pressure (category P)

**P-01 Tube 80 x 8 mm, internal pressure 10 MPa** – [Z2], modelling A, case 7

Inputs: section S-06, $E$ = 2.0E+11 Pa, $\nu$ = 0.3, internal pressure $P$ = 1.0E+07 Pa. Open tube ends (zero axial stress, formula 6.6).

| Quantity | Value | Class |
|---|---|---|
| $u_r$ at the mid-surface $r$ = 0.036 m | 7.38E-06 m | Z |
| range of $u_r$ for $r \in [b, a]$ | 7.12E-06 to 7.78E-06 m | Z |
| $\sigma_\theta$ at $r = b$ | 4.56E+07 Pa | Z (location R) |
| $\sigma_\theta$ at $r = a$ | 3.56E+07 Pa | Z (location R) |
| $\varepsilon_\theta$ at $r = a$ | 1.78E-04 | Z |
| $\sigma_\theta$ by Lamé: $r = b$ / $r = a$ | 4.5556E+07 / 3.5556E+07 Pa | P |

### 7.7 Outlook categories (not tested yet)

**M-01 Natural frequencies of a cantilever tube 80 x 8 mm** – [Z2]

Inputs as B-04, $L$ = 5 m. Analytical relation of the source $f_i = \frac{1}{2\pi}\left(\frac{\lambda_i}{L}\right)^2\sqrt{\frac{EI}{\rho A}}$ (factor $1/(2\pi)$ added, see erratum E-5). Each bending mode of the tube is double (two planes).

| Mode | $\lambda_i$ (Z) | $f_i$ analytical (Z) | $f_i$ in the results table (Z) |
|---|---|---|---|
| 1 | 1.87510407 | 2.9030234 Hz | 2.90229 Hz |
| 2 | 4.69409113 | 18.192937 Hz | 18.18967 Hz |
| 3 | 7.85475744 | 50.9407506 Hz | 50.99367 Hz |
| 4 | 10.9955407 | 99.8235399 Hz | 99.81783 Hz |

**K-01 Buckling of a bar of rectangular section 20 x 60 mm** – [Z4], example 10.1, pp. 198–200 (units mm, N, MPa)

Inputs: $b$ = 20 mm, $h$ = 60 mm, $L$ = 1200 mm, $E$ = 2.1E+05 MPa, $\sigma_u$ = 210 MPa, $n$ = 1, $L_{red} = L$.

| Quantity | Value | Class |
|---|---|---|
| $I_{min} = h b^3/12$ | 40000 mm$^4$ | Z |
| $i$ / $\lambda$ / $\lambda_m$ | 5.774 mm / 207.828 / 99.3 | Z |
| $F_{crit}$ (Euler) | 57572.7 N | Z |
| variant $L$ = 300 mm (Tetmajer, $a$ = 320 MPa, $b$ = 1.2 MPa): $\sigma_{KR}$ / $F_{crit}$ | 257.652 MPa / 309182.4 N | Z |

## 8 Comparison rules and tolerances (set by the Rolidium project, not from the sources)

8.1 **Verification levels**

| Level | What is verified | When |
|---|---|---|
| L0 | The Rolidium analytical module (formulas of section 6) reproduces the reference values. | now |
| L1 | Section properties and volume computed from geometry (B-rep, section cut of a body). | now |
| L2 | 3D stress analysis (FEM) on a solid model. | once a solver exists |
| L3 | Natural frequencies (M-01) and buckling (K-01). | outlook |

8.2 **Tolerances** (relative deviation from the reference)

| Level and quantity | Tolerance |
|---|---|
| L0, all quantities | 0.01 % or the source rounding uncertainty, whichever is larger |
| L1, exact geometry (B-rep) | 0.01 % or the source rounding uncertainty, whichever is larger |
| L1, faceted geometry | 0.5 %, stating the number of circle segments |
| L2, displacements | 2 % |
| L2, stresses in the evaluation section | 3 % |
| L2, sum of reactions against loads (equilibrium) | 0.1 % |

8.3 **Evaluation location in a 3D model.** Stresses are not read directly at the clamped end or at a point load, because the 3D solution contains local concentrations there (Saint-Venant's principle). Stresses are evaluated in a section away from the clamp and from the load application by at least the largest cross-section dimension. For cantilevers the value at $x = L/2$ (class P column in section 7.3) is used. For distributed loads the stress is evaluated at the marked location of the maximum.

8.4 **Boundary conditions in 3D.** A clamp means all displacements of the whole end face are fixed. A point force is applied as a uniformly distributed load on the end face. A moment is applied as a couple or a linearly distributed surface load with zero resultant force. A simple support fixes the displacement in the load direction on a line or a small area at the support axis. The minimum necessary constraint is added against rigid-body motion.

8.5 **Shear deformation.** For stocky bars ($L/h < 10$) the 3D solution also contains shear deformation. The reference displacement is then the Timoshenko value (formula 6.2, given for B-01 and B-02). The Euler value is a lower bound.

8.6 **Mesh convergence.** Each L2 case is computed on at least three successively refined meshes. The result is accepted when the change between the last two meshes approaches zero monotonically and is below 1 %. The log states the numbers of elements and nodes.

8.7 **Log.** Every verification run produces a log with the case identifier, reference value, class, computed value, deviation, tolerance and result (pass or fail).

## 9 Discrepancies found in the sources (errata)

| Ref. | Source | Discrepancy | Resolution in this document |
|---|---|---|---|
| E-1 | [Z1] | Young's modulus is written "2.10^11 Pa", in the PDF text layer as "2.1011Pa", which can be misread as 2.1E+11. | $E$ = 2.0E+11 Pa applies. Verified: the source displacements (e.g. $u_X$ = 2.887E-10 for $F_x$) result only with 2.0E+11. |
| E-2 | [Z1] | Circle, load $M_z$ = 1: component $u_Y(B)$ given as 9.0E-07. | Recomputation gives 9.0E-08 (same as the symmetric case $M_y$). 9.0E-08 applies. |
| E-3 | [Z1], [Z3] | Torsion constant of a rectangle: 0.45776E-04 (200 x 100) and 9.9805E-08 (20 x 50). The exact Saint-Venant series solution gives 4.5736E-05 (-0.09 %) and 9.9746E-08 (-0.06 %). | The source values are kept. For the torsion constant test of a solid rectangle the tolerance is 0.1 %. |
| E-4 | [Z2] | The hoop strain $\varepsilon_\theta$ at the inner surface is given as 2.28E-04, but $u_r(b)/b$ = 2.43E-04, and the hoop stress at the same point (4.56E+07) corresponds exactly to $r = b$. | The value 2.28E-04 is not used as a reference. |
| E-5 | [Z2] | The frequency formula in the text lacks the factor $1/(2\pi)$. The table of analytical frequencies includes it (recomputed 2.903023 Hz). The tabulated reference 2.90229 Hz differs from the analytical value by 0.03 %. | Both values are given. To be decided by revision when M-01 is introduced. |
| E-6 | [Z1] | Modelling H: the mesh is described once as SEG3 and elsewhere as SEG4. | No effect on reference values. |
| E-7 | [Z4] | Example 10.1: the intermediate result (P10) shows 257,5652 instead of 257,652. The slenderness 207.828 is computed from a rounded $i$ (exactly 207.846). | $F_{crit}$ = 309182.4 N (= 257.652 x 1200) applies. |
| E-8 | [Z5] | The RHS corner radii are not stated in the text. | Reconstruction $r_o$ = 12 mm, $r_i$ = 6 mm (class R, section 7.1, S-08). |

## 10 Gaps and further development

10.1 The public sources used in revision 1.0 contain neither an RHS torsion problem with a published stress result nor an RHS bending problem with a published deflection. Filling this gap is a goal of the next revision.

10.2 Further revisions should add: a bar of variable cross-section (Code_Aster SSLL400), curved bars, plates and shells, contact, thermal loads.

## Appendix A – Coordinate transformation of problem SSLL102

For modelling A, source [Z1] gives the local axes $e_1 = \frac{1}{\sqrt3}(1, 1, 1)$, $e_2 = \frac{1}{\sqrt2}(-1, 1, 0)$, $e_3 = \frac{1}{\sqrt6}(-1, -1, 2)$ and the relation

$$\mathbf{u}_G = \begin{bmatrix} 1/\sqrt3 & -1/\sqrt2 & -1/\sqrt6 \\ 1/\sqrt3 & 1/\sqrt2 & -1/\sqrt6 \\ 1/\sqrt3 & 0 & 2/\sqrt6 \end{bmatrix} \mathbf{u}_{loc}$$

The same matrix applies to the rotation vector.

## Appendix B – Independent recomputation log

The recomputation was done in Python (double precision) from the inputs in section 7 and the formulas of section 6. The deviation of the recomputation from the source value is given.

| Case | Quantity | Recomputed | Source | Deviation |
|---|---|---|---|---|
| S-01 | $A$ / $I$ | 7.068583E-04 / 1.811325E-07 | 7.0685745E-04 / 1.81132E-07 | +0.0001 % / +0.0002 % |
| S-02 | $A$ / $I$ strong / $I$ weak | 3.6E-04 / 1.23E-07 / 1.968E-08 | same | 0 % |
| S-03 | $A$ / $I$ / $J$ | 1.963495E-03 / 3.067962E-07 / 6.135923E-07 | see 7.1 | up to +0.0004 % |
| S-04 | $J$ (series) | 9.974603E-08 | 9.9805E-08 | -0.059 % |
| S-05 | $J = \pi(10^4 - 9^4)/2$ | 5401.969 mm$^4$ | 5401.97 mm$^4$ | 0 % |
| S-06 | $A$ / $I$ / $J$ | 1.809557E-03 / 1.187070E-06 / 2.374139E-06 | see 7.1 | 0 % |
| S-08 | $A$ / $I_y$ / $I_z$ with $r_o$ = 12, $r_i$ = 6 mm | 14.433 / 152.23 / 34.00 | 14.43 / 152.21 / 33.96 | +0.02 / +0.02 / +0.12 % |
| T-01 | $u(L)$ | 2.546479E-06 | 2.54648E-06 | 0 % |
| T-02 | $\sigma_{1..4}$ / $\Delta L$ | 51.020 / -38.265 / -29.297 / 39.448 MPa / 6.9163E-03 mm | see 7.2 | up to -0.054 % |
| B-01 | all stresses at $O$ | 50 / 3000 / 6000 / 1950 / 3000 / 1500 Pa | same | 0 % |
| B-01 | global displacement and rotation components | e.g. 2.88675E-10; 1.41421E-07; 6.53197E-07; 3.27925E-07 | 2.887E-10; 1.414E-07; 6.532E-07; 3.279E-07 | within rounding |
| B-02 | stresses at $O$ | 31.831 / 2546.479 / 636.620 / 1273.240 Pa | same | 0 % |
| B-03 | combinations | 4550 / 1550 / 1832.464 / 9000 / 2000 / 3601.265 / 668.451 Pa | see 7.3 | up to -0.0001 % |
| B-04 | $u_z$ from $F_z$ / $\theta_x$ x 0.8 / $u_z$ self-weight / $M(O)$ | 8.7751E-02 / 1.0951E-02 / 4.6446E-02 / 1764.32 | 8.78E-02 / 1.10E-02 / 4.646E-02 / 1764.3 | within rounding |
| B-04 | $\tau$ ($r = b$, $r = a$) / $\sigma$ ($r = b$) | 6.7393E+06 / 8.4241E+06 / 1.3479E+07 | 6.75E+06 / 8.42E+06 / 1.35E+07 | -0.16 / +0.05 / -0.16 % |
| B-05 | $\sigma$ | 90.000 MPa | 90 MPa | 0 % |
| B-06 | $M_{max}$ / $\sigma(90^\circ)$ / $u_{max}$ (exact curve) | -13856.41 / -4.873626E+07 / 9.38852E-03 | -13856.41 / -4.87363E+07 / 9.38888E-03 | 0 / 0 / -0.004 % |
| B-07 | $\sigma$ | 1.764252E+07 | 1.7642E+07 | +0.003 % |
| B-08 | $M_{Ed} = qL^2/8$ / $V_{Ed} = 5qL/8$ | 10.0 kN m / 5.0 kN | 10.0 / 5.0 | 0 % |
| P-01 | $\sigma_\theta(b)$ / $\sigma_\theta(a)$ / $u_r$ mid | 4.5556E+07 / 3.5556E+07 / 7.3758E-06 | 4.56E+07 / 3.56E+07 / 7.38E-06 | within rounding |
| M-01 | $f_1$ | 2.903023 Hz | 2.9030234 Hz | 0 % |
| K-01 | $F_{crit}$ | 57572.69 N | 57572.7 N | 0 % |

End of document RLD-VER-001, revision 1.0.

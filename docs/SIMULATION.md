# Simulation in Rolidium: the design

Simulation is the main direction of the project (decision D95). This page is the design: what is built, in which steps, by which method, how it is checked and what it does not know. The first step, the strength analysis,
has a prototype for the command line since 0.4.2 (`rolidium analyze`, section 6); the window, the wind tunnel and the exchange with OpenFOAM are plans.

> **Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property.** (The program says this with every result: in the panel, in the picture of the view, in the text of `analyze` and in the answers of the MCP.)

**What a result of this page is and is not.** A result is an estimate for one body of one material with ideal connections, linear in the load, under the loads that the person wrote. It is not a proof that a part holds, and it
must not be the only check of a part that people depend on. The methods are those of textbooks (see the list at the end); the numbers of the materials are typical values, not values of the material that the person has.

## 1. Strength analysis (the goal of 0.5)

**What kind of calculation it is.** The solver computes the general three-dimensional elasticity on solid elements, so it is not limited to bars and beams: any shape that can be meshed with tetrahedra (a bracket, a housing, a hub, a thick plate) is calculated the same way, and the verification cases on bars are only the ones with exact answers. **What it does not have:** shell and beam elements (a thin wall or a slender member has to be meshed through its thickness, at least two elements, which makes thin-walled structures expensive or out of reach), contact between parts, plasticity, large deformations and dynamics. A printed part is taken as a full part of one uniform material: the layers, the infill and the direction of printing are not modelled. The designs for shell and beam elements, for parts joined at the level of the mesh, and for the export of the places of high stress are in [docs/design/](design/README.md).

### Method

1. **The surface** of the body comes from the kernel (the triangles of the display, every triangle knows the face of the body it belongs to).
2. **The volume mesh (D121):** the mesh generator **Netgen** (the library nglib, LGPL-2.1, linked statically) makes its own surface mesh from the triangles of the surface (it keeps the sharp edges and puts the triangles into good shape) and fills the body with tetrahedra; the nodes of the boundary lie on the surface. The size of the elements is chosen by the person (the default is a twentieth of the longest side of the body, and at most a third of the thinnest); where the surface is curved (a hole, a round) the elements are smaller, a third of the radius of curvature, so that a hole is round and a small round is resolved; a thin wall gets at least three elements through it. Then every element gets the nodes in the middle of its edges, **those of the boundary moved to the surface** (the closest point of the fine surface mesh, kept only where the element stays valid). The quality is measured and told: the smallest and the largest angle between the faces of the elements, the worst shape, the volume of the elements against the volume of the surface (no element is lost at the boundary). The lattice mesh of D96 stays as the way out when Netgen cannot mesh a surface.
3. **The element:** the quadratic tetrahedron, isoparametric, four points of integration; linear elastic isotropic material with the modulus E and the Poisson number nu (D97). The stiffness matrix of an element is
   `K_e = sum over the points of integration of (w * det J * B^T D B)`.
4. **The supports and the loads:** a face can be held in all three directions or in one or two (the plane of a symmetry); a force in newtons is spread over the area of a face, a pressure in megapascals acts against the outward
   normal of the triangles of a face (the consistent load of the quadratic triangle: the nodes in the middle of the edges get a third of it each). The held degrees of freedom are taken out of the system.
5. **The solution:** the sparse symmetric system `K u = f` by the sparse Cholesky factorisation (the library `faer`, MIT, pure Rust). If the body is not held (a rigid movement is left) the factorisation fails and the program says
   so in words.
6. **The stress:** in every element at its four points of integration (`sigma = D B u`); the stress at the corner nodes is **recovered by the superconvergent patch recovery of Zienkiewicz and Zhu** (a plane fitted by least squares to the stresses of the points of integration of the elements that share the node, evaluated at the node: at the boundary it extrapolates from the inside, which the plain average of the elements does not and which had given a boundary node the noise of the few elements it touches); the nodes in the middle of the edges get the mean of their ends; von Mises `sqrt(1/2((s1-s2)^2+(s2-s3)^2+(s3-s1)^2) + 3(t_yz^2+t_zx^2+t_xy^2))`. The root of the integral of the square of the difference of the recovered stress and the stress of the element is the estimate of the error of the element (Zienkiewicz and Zhu, 1987). The safety factor is the yield strength over the largest stress **that can be believed**: the stress at the end of a support or a load and along a sharp inner edge grows without limit with every refinement, so the settling and the safety look at the largest stress away from such places (`2 x size` from them) when the largest stress of all is there, and the result says so.
7. **The result:** the largest movement and stress with their places, the smallest safety factor, the map of the von Mises stress on the deformed part (the deformation is drawn larger than it is, so that it is seen), the sum of the
   forces that act and of the reactions of the supports (they are equal: a check), and warnings.

### 3D printing

A part for 3D printing is not a solid piece of the material: it is made of layers, with a filling, and it is weaker across the layers (in the direction of printing, Z) than along them, depending on the printer, the
temperature, the layer height and the filling. The prototype therefore:

* has the materials of the printers (PLA, PETG, ABS, nylon PA12, TPU) marked as printed, with the strength of the *solid* material from data sheets;
* takes **the direction of printing** (`print z 0.5`: the direction and the strength across the layers as a part of the strength along them) and reports **a second safety factor** for the tension across the layers (the largest
  normal stress along the direction of printing that pulls, against the reduced strength);
* says in the result that it is **an estimate** that the real part, with its filling and layers, may not reach, and that a print must be tried.

What it does not do yet: a thin filling, walls of the perimeter and the filling as different materials, the stiffness that differs with the direction, the creep of plastics, the temperature.

### The materials

The table is printed by `rolidium analyze --materials`: the modulus of elasticity, the Poisson number, the yield strength (for plastics the tensile strength at yield or break), the density and the source of every row.

| material | E (MPa) | nu | yield (MPa) | source |
|---|---|---|---|---|
| steel S235 | 210 000 | 0.30 | 235 | handbook values (EN 10025) |
| steel S355 | 210 000 | 0.30 | 355 | handbook values (EN 10025) |
| stainless 304 | 193 000 | 0.29 | 215 | typical data sheet, annealed 1.4301 |
| aluminium 6061-T6 | 69 000 | 0.33 | 276 | handbook values |
| aluminium 7075-T6 | 71 700 | 0.33 | 503 | handbook values |
| brass | 100 000 | 0.34 | 200 | typical values, CuZn37 half hard |
| copper | 117 000 | 0.34 | 70 | typical values, annealed |
| titanium Ti-6Al-4V | 114 000 | 0.34 | 880 | typical values, annealed |
| PLA | 3 500 | 0.36 | 50 | typical data sheets of filaments (printed parts are weaker) |
| PETG | 2 100 | 0.38 | 45 | typical data sheets of filaments |
| ABS | 2 200 | 0.35 | 40 | typical data sheets of filaments |
| nylon PA12 | 1 700 | 0.39 | 45 | typical data sheets |
| TPU (95A) | 26 | 0.48 | 8 | typical data sheets; very soft, the linear result holds for small strains only |

The values are rounded typical ones. The person can give their own: `material custom E=... nu=... yield=... density=...`.

### Checks against solutions that can be worked out by hand

The tests are `rolidium-fea/tests/verification.rs` (the beam, a surface of 12 triangles, no kernel) and `rolidium-cli/tests/analysis_verification.rs` (bodies made by the kernel: round surfaces). The tables show the error
(found against the value of the theory) at three sizes of the elements, with the mesh of Netgen and the recovery of the stress of Zienkiewicz and Zhu (D121); the numbers come from the run of 2026-12-04 and are the same at every run
(the mesh is repeatable); the times are of a machine that was loaded by other work (a load of 25), so they are upper bounds. All the cases are in steel S235.

**A cantilever beam**, 100 x 10 x 10 mm, held at one end (a fixed face), 100 N across the other end (spread over the face). Theory (Euler-Bernoulli with the shear of a rectangle, `P L^3 / 3EI + P L / (5/6 G A)`): the deflection of the free end
0.19196 mm, the bending stress at the top fibre in the middle of the beam 30.000 MPa (`M c / I`).

| size of elements | nodes | deflection found | error | stress found | error |
|---|---|---|---|---|---|
| 5 mm | 914 | 0.18978 | -1.14 % | 30.000 | +0.00 % |
| 2.5 mm | 5 190 | 0.19039 | -0.82 % | 29.994 | -0.02 % |
| 2 mm | 9 734 | 0.19047 | -0.78 % | 30.001 | +0.00 % |

**A plate with a hole in tension**, a quarter of the plate and half of its thickness (planes of symmetry), width 60, hole of 10 mm, 100 MPa far away. Theory (Peterson: `Kt = 3.00 - 3.13 d/H + 3.66 (d/H)^2 - 1.53 (d/H)^3`
on the stress of the net section): the largest stress is 3.0875 times the stress far away.

| size of elements | nodes | stress found / far away | error |
|---|---|---|---|
| 2.5 mm | 4 420 | 3.0893 | +0.06 % |
| 1.75 mm | 8 566 | 3.1102 | +0.73 % |
| 1.25 mm | 17 323 | 3.1015 | +0.45 % |

(With the lattice mesh of D96 the same three sizes gave -10.4, -6.4 and +0.2 %: the value of the finest was luck, the coarse ones were far off.)

**A thick pipe under internal pressure** (the formulas of Lame), inner radius 10, outer 20 mm, a quarter of it and half of its length; both ends slide in z (a pipe of unbounded length, for which the formulas hold exactly; the
first version of the check left one end free, a short free pipe is not what the formulas say). The hoop stress over the pressure: 1.6667 at the inner surface and 0.6667 at the outer one (the largest of the nodes at the radius).

| size of elements | nodes | inside found | error | outside found | error |
|---|---|---|---|---|---|
| 4 mm | 460 | 1.6559 | -0.65 % | 0.6671 | +0.06 % |
| 2.5 mm | 1 279 | 1.6681 | +0.09 % | 0.6679 | +0.18 % |
| 1.75 mm | 3 027 | 1.6739 | +0.44 % | 0.6683 | +0.24 % |

**The L-bracket** of `examples/models/01-bracket.rolidium` (aluminium 6061-T6, held by the bottom of the plate, 200 N sideways on the top of the wall, `rolidium-cli/tests/analysis_bracket.rs`): the largest stress that can be believed, at three densities.
The peak is at the inner bend (the round of the radius 4 between the plate and the wall) and is steady; the two finest meshes differ by 1.3 %. (The lattice mesh had given 123.7, 240.9 and 81.1 MPa at 2.4, 2.0 and 1.6 mm: a number
that was of no use.) The largest stress of all is at the end of the held face (a singularity: 54 MPa at 1.6 mm and 65 MPa at 1.2 mm, growing) and is kept out of the settling.

| size of elements | elements | largest stress that can be believed | largest movement | time | smallest angle between faces |
|---|---|---|---|---|---|
| 3.0 mm | 10 757 | 50.74 MPa | 0.2177 mm | 8.7 s | 17.3 degrees |
| 2.2 mm | 15 466 | 51.38 MPa | 0.2226 mm | 19.7 s | 23.2 degrees |
| 1.6 mm | 21 477 | 52.04 MPa | 0.2232 mm | 24.5 s | 18.0 degrees |

Finer meshes of the same bracket in the packaged program (a machine of a load of 17 to 26): at 1.3 mm 31 295 elements, 34 s (mesh 6.7 s, solution 26.9 s); at 1.1 mm 64 886 elements, 87 s (mesh 12.4 s, solution 72.0 s), and the stress that can be believed is then 57.4 MPa: **the peak at the bend still rises by 10 % between 1.6 and 1.1 mm**, so the check of settling over three meshes of 3.0, 2.0 and 1.3 mm would say what it should: the two finest differ by more than 5 % when the start is that fine. The goal of 50 000 elements in under a minute is not shown here (65 000 took 87 s, the solution is four fifths of it); it was not measured on the computer of the person.

The quality of the meshes: the angles between the faces 11 to 28 degrees at the smallest and 135 to 158 at the largest, the elements fill 99.7 to 100.2 % of the volume of the surface (nothing is lost at the boundary), the nodes of the boundary lie on the surface within 1e-6 mm.

### Time and size

**With Netgen (D121, a debug build on a machine of a load of 25):** the bracket at 1.2 mm is 66 000 elements and about 90 s; at 1.6 mm 21 000 elements and 25 s; the mesh is a quarter of the time, the solution (the factorisation) most of it. The measures of the packaged program are in the CHANGELOG of 0.4.3. The older table below is of the lattice mesh.

The times of the release build (the packaged program) on a machine of 20 threads that was loaded by other work all the time (a load of 25 to 30), so they are upper bounds:

| body | elements | unknowns | time (mesh / matrix / solution / stress) |
|---|---|---|---|
| beam 100 x 10 x 10, 2.5 mm | 3 840 | 19 683 | 1.8 s (0.02 / 0.05 / 1.68 / 0.02) |
| L-bracket of `examples/01-bracket.txt`, 2 mm | 11 567 | 61 968 | 5.6 s (0.3 / 0.2 / 5.1 / 0.04) |
| the same, 1.5 mm | 28 541 | 142 119 | 16.5 s (0.8 / 0.6 / 14.9 / 0.1) |
| the same, 1 mm | 110 231 | 500 526 | 135 s (1.7 / 1.8 / 131 / 0.4) |

(The first version of the prototype let the library use all the threads of the processor for the factorisation, and on a machine with other work it took ten times longer: 14 s against 0.9 s on one thread for the beam. It uses four
threads now, `faer::set_global_parallelism`.) The times of the checks of the plate (7 163 nodes: 1.6 s; 14 103 nodes: 3.0 s) and of the pipe (3 505 nodes: 1.0 s) are of the same kind of run.

The solution (the factorisation) is most of the time. For the window the goal is 50 000 elements (about 250 000 unknowns) in under a minute on the computer of the person: 110 000 elements took 135 s here, 28 000 took 16 s, so the goal is
within reach for a part of that size and not yet for 50 000 elements on a loaded computer; the ways: a quick preview with the elements of the first order, a better order of the unknowns, the assembly on threads.

### What it does not know

* **Singularities.** At a support, at a sharp inner corner and under a point load the stress of the calculation grows with every refinement; the largest stress is often there and is too large. Look at a few elements away;
  the result says so.
* **Thin walls.** Netgen puts three elements through a wall of 3 mm at an element size of 5 mm; a wall that is thinner than the surface mesh can follow (a sliver) may make it fail, and the lattice mesh of D96 is used then (the result says so; it leaves out elements at the boundary).
* **The mesh at a curved surface** follows the fine surface mesh of the kernel (the deviation a hundredth of the size of the elements), not the exact surface; the nodes in the middle of the edges are on that mesh.
* **The same mesh at every run**, but a small change of the model changes it as a whole, so the peak of the stress changes by a few per cent: that is what the check of settling is for.
* **Connections** are ideal: bolts, welds, glue and the contact of two bodies are not modelled (every body is analysed alone, and a body that is made of several bodies is not yet taken as one).
* **Linear** material and small movements; no plasticity, no buckling, no fatigue, no creep, no temperature.
* **One material**, isotropic. A printed part is an estimate (above).

## 2. Strength, further (after 0.5)

Several load cases and their combinations; a tool of the MCP for the setup saved in the window; contacts, the pre-load of a bolt, a weight and an acceleration (D97 and later). The two groups that were asked for at the end of the 0.5 series are
analysed below: the **static (breaking) test of a structure such as a wing** (2.1) and the **contact and the dynamics** (2.2). Every kind says what it needs, how reliable its results can be expected to be, and how it is verified
(only textbooks and papers; no source code or documentation of another program was read). The order and the effort are in `ROADMAP.md`; the decision is D132.

### 2.1 The static test of a wing (a structure that carries a load along a span)

**What is done in 0.5.0 (D130):** the TOTAL force along the span of the faces that carry it (uniform, linear from the root to the tip, elliptic, a table: `Load::Span`, the MCP parameter `span`, the panel "Along the span"); the strength
of the material as a pair (the yield strength and the **ultimate strength**, `Material::ultimate`); the reading of the result at the limit load (the yield safety) and at the ultimate load, 1.5 times the limit load (the reserve factor
`ultimate / (1.5 * stress)`); **virtual strain gauges** at points of the part (the strain along a direction in microstrain, the stress, the movement: `gauge_results`, the MCP parameter `gauges`, a click in the view). The checks
are in the table of section 7 (beam theory within 0.5 %).

**What is not done, with the way to it** (the effort in steps: one step is one session of the agent that develops the program, so far 3 to 6 hours; R3-4):

| kind | what it needs | how reliable it is | how it is verified | effort |
|---|---|---|---|---|
| **Linear buckling** (the load at which a thin part loses its shape: a compressed skin, a spar web) | the stress state of the linear solution; the geometric stiffness matrix `K_G(sigma)` of the same elements (Cook, Malkus, Plesha, Witt, chapter on stability: the matrix of the initial stress); the generalised eigenproblem `K x = lambda (-K_G) x`, the smallest `lambda` is the factor of the load that buckles the part; a shift-and-invert Lanczos or a LOBPCG over the factorisation that is there already (faer's Cholesky of `K - sigma K_G`) | good for slender parts and plates when the mesh has 3 to 4 elements in a half-wave; it over-estimates the load of a real part (imperfections lower it by 20 to 50 % for shells, much less for plates): the answer says "the linear buckling factor", not the load that fails; tetrahedra with ten nodes lock a little in thin walls (shell elements are better, below) | the Euler column (cantilever `P = pi^2 E I / (4 L^2)`), a simply supported plate (Timoshenko and Gere, *Theory of Elastic Stability*, the coefficient `k = 4` for a square plate), a long cylinder under axial load (`sigma = E t / (r sqrt(3 (1 - nu^2)))`, the classical value, which a real shell reaches at 20 to 30 %) | 1 to 3 steps |
| **Natural frequencies** (a wing flutters and resonates; a printed part on a motor) | the mass matrix (consistent, the density is in the materials already) and the same stiffness: `K x = w^2 M x`; the smallest 10 to 20 pairs by the shift-and-invert Lanczos or a subspace iteration with a factorised `K` (the factor is there) | good: the frequencies of a solid are right within 1 to 2 % with ten-node elements; the mode shapes are drawn on the result surface by the scale of the movement (the swing that is there) | the cantilever beam `f_n = (beta_n L)^2 / (2 pi L^2) sqrt(E I / (rho A))` with `beta_1 L = 1.875`, `4.694`, `7.855`; the free-free beam; a square plate (Leissa, *Vibration of Plates*, tables) | 1 to 2 steps (shares the eigen solver with the buckling) |
| **Large deflections** (a wing tip at 15 % of the span, a snap arm) | the total Lagrangian formulation or a co-rotational one: the Green-Lagrange strain, the second Piola-Kirchhoff stress, the tangent matrix (the material and the geometric part), the Newton-Raphson iteration with load steps and a line search or the arc length; the load follows the part or not (a pressure follows) | good while the strains are small (a few per cent) and the rotations large: the answer is the shape under the load, the stress is the Cauchy one; it does not converge near a buckling or a snap unless the arc length is used | the elastica of a cantilever with a tip force (Mattiasson 1981, the tables of the tip deflection and the rotation; Timoshenko and Gere), a bent strip (45 degrees), Cook's membrane (a check of the locking) | 3 to 5 steps |
| **Plasticity up to failure** (the breaking test) | the J2 plasticity with a hardening law (the multiplicative stress-strain curve of the material, `sigma_y` and `sigma_u` with the strain at break), the return mapping (Simo and Hughes, *Computational Inelasticity*), the consistent tangent, the Newton iteration, an automatic load step; failure when the equivalent plastic strain reaches the strain at break or the iteration cannot hold the load (the limit load) | the load at which the structure yields through is good (within 5 to 10 %) for ductile metals; the load at which it breaks is far less so (necking and the strain at break depend on the mesh): the answer is the limit load and the margin to the first element that fails | a thick cylinder under internal pressure (the collapse pressure of the perfectly plastic material `p = (2/sqrt(3)) sigma_y ln(b/a)`, Hill), a beam in bending (the plastic hinge `M = sigma_y W_pl`), a bar in tension with hardening (the true stress-strain curve is reproduced) | 4 to 8 steps |
| **Shell elements for thin-walled structures** (the skin of a wing is 0.8 mm thick over 600 mm: tetrahedra cannot mesh that) | the middle surface of a thin-walled body found from the solid (the faces that face each other), three-node triangles or six-node triangles of the Reissner-Mindlin type with the cure of the shear locking (MITC3 or MITC6, Bathe) and six degrees of freedom at a node, the join of a shell and a solid (a rib in a skin) by constraints; the thickness per face | good for thin walls; the stress is the membrane and bending stress on the two surfaces; the join with solids and the thickness at the edges need care | the Scordelis-Lo roof, the pinched cylinder and the hemispherical shell with holes (MacNeal and Harder, 1985), a square plate with a pressure (Timoshenko, *Plates and Shells*) | 4 to 8 steps |

A **strain gauge** of the plan is done; the **load along the span by a table** can be fed by a lift distribution that the person computes (a wind tunnel of the plan, section 3, would give the pressure on the skin instead).

### 2.2 Contact and dynamics

| kind | what it needs | how reliable it is | how it is verified | effort |
|---|---|---|---|---|
| **Static contact of two bodies** (a bolt in a hole, a snap fit, a press fit) | a contact pair (a master and a slave surface: the faces that can touch, chosen by the person or by the distance), the search for the contact points on the surfaces of the quadratic mesh, the gap function, a penalty method with the augmented Lagrangian (a pure penalty leaves a penetration, a pure Lagrange multiplier needs a mixed solver) or Nitsche's method; the friction of Coulomb with a regularisation; the Newton iteration with the contact status changing (an active set), small load steps; the contact is nonlinear, so the linear solution is only the first step | good for a few contacts with smooth surfaces and a sensible friction; the contact pressure is noisy at the edges of the contact (a singularity again); a snap fit needs also the large deflection; the convergence is the weak point | the Hertz contact of a sphere on a plane and of two cylinders (the contact radius `a = (3 F R / 4 E*)^(1/3)` and the pressure `p_0 = 3 F / (2 pi a^2)`), a thick-walled press fit (Lame: the interference `delta` gives the pressure `p = E delta (b^2 - a^2) / (2 a b^2)` ...), a bolt of a flange with a pre-load (the VDI 2230 stiffnesses, the load factor) | 4 to 8 steps |
| **A drop test of a printed part** | the explicit or the implicit dynamics with a contact to a rigid floor (the part has the speed of the fall at the start), the mass matrix, a damping, an anisotropic or a rate-dependent material of the print (the layers); the answer is the largest stress and strain in time, not at one moment | the order of the largest stress is right; the details (where a layer breaks) are not: the printed plastic is anisotropic and its strength depends on the rate and the temperature; the test of the real part decides | a bar that hits a rigid floor (the one-dimensional wave: the stress `rho c v` at the impact, `c = sqrt(E / rho)`), the free fall and the energy balance (the kinetic energy turns into the strain energy and back), a ball on a plate (Hertz in time) | 3 to 5 steps after the contact |
| **The impact (explicit) dynamics with contact** | the central difference time integration with a lumped mass matrix, the time step by the Courant limit `h / c` (a mesh of 1 mm in steel needs 0.2 microseconds: a millisecond is 5000 steps and a mesh of a million elements is a job of an hour; the threads scale well here, as there is no factorisation), the contact by the penalty or the kinematic method on the surfaces that are found at every step, the hourglass control for the one-point elements, the energy as a check (the total energy must be constant within a per cent) | good for the global response (the force in time, the deformation); the contact forces are noisy; the results depend on the time step and on the damping | Taylor's bar impact (the final length and the radius of the mushroom, the Wilkins-Guinan tests), the impact of a bar on a bar (the wave speed, the reflection), a sphere that falls on an elastic plate | 5 to 10 steps |
| **Materials that depend on the rate of strain, and fracture by erosion of the elements** (a ball against a tilted laminated glass) | a law with the rate (Johnson-Cook for metals, Cowper-Symonds as a factor of the yield; a viscoelastic law for the plastics), a damage law and a criterion of failure (the strain at break, or a stress and a time for glass), the **deletion of the elements** that fail (their stiffness and mass go, the contact must find the new surface), the layers of the glass and of the interlayer (PVB) as solids or shells with the join between them, the mass of the deleted elements is kept or not | qualitative: the crack path depends on the mesh (a crack follows the faces of the elements), the loss of mass and energy at the deletion must be told; the strength of glass is a statistical thing of its surface flaws, so one run says what can happen, not what will | a bar that is cut by a tension (the force-displacement curve against a mesh refinement: it converges to the energy of the failure only with a regularisation, so the deletion is tied to a length), the penetration of a plate by a projectile with the ballistic limit of Recht and Ipson (the residual speed against the impact speed); the glass: an experiment | 8 to 15 steps after the explicit dynamics |

Not planned in these kinds: a model of the real fracture of glass (the cohesive zones, the phase field), which is research; the answer for such a case is an estimate with its limits said.

### 2.3 A common design for the later kinds

All of them share a few things: the **nonlinear solver** (Newton with load steps, the tangent matrix from the elements, the same sparse factorisation with the ordering by METIS: the pattern of the matrix does not change between the steps, so the ordering and the symbolic analysis are made once), the **mass matrix**, the **element library** (tetrahedra with ten nodes now; shells and a few solid elements later), the **result surface with a scale of the movement and several frames** (a mode shape or a step of the dynamics is a frame: the renderer takes a movement per vertex now and a swing between two shapes; a list of frames costs a buffer per frame), the **progress and the cancel** (a job in the background, D131) and the **log of the times of the stages** (D128). The first group (2.1) is the better first step: the linear buckling and the frequencies share one eigen solver and add no new theory to the elements; the large deflections and the plasticity share the Newton solver; the shells are independent of both and are the biggest gain for a wing.

## 3. A virtual wind tunnel (a plan)

A rough calculation of the flow of air and of water round a body, by the **lattice Boltzmann method** (D3Q19, the collision with a single time, or with several for stability; the bounce-back wall with the interpolation at
the surface; the lattice of cubes with a block of the body marked as solid) in a compute shader through `wgpu` (the same graphics layer as the window: no new library, and it runs on the old graphics cards through the
OpenGL path as far as the compute shaders are there, **not checked**).

* *Result:* the streamlines of a few seeds, the pressure and the speed on a plane, the pressure on the surface (a map on the body), the force on the body and from it the coefficient of drag; the comparison of the drag of
  variants of a part (the same box, the same speed).
* *Marked as rough:* every picture and number says that it is an estimate at a low resolution of a method for low speeds (the Mach number under 0.1, the flow taken as incompressible), without a model of the turbulence
  at the beginning.
* *Uses:* the cooling of an electronics in a 3D printer (the flow of a fan through a cover), a keel and a rudder (the lift and the drag at a given angle), covers, drones. The surface of the water with waves comes later.
* *Checks, from textbooks and the literature (to be made before anything is shown):* the flow between plates (the profile of Poiseuille), the lid-driven cavity (the centre lines of the velocity of Ghia et al.), the drag of a
  cylinder and of a sphere against the Reynolds number (the tables of the textbooks of fluid mechanics), a flat plate at a small angle (the lift).
* *Not decided:* the size of the lattice that the old graphics cards of the people can hold (the memory is 19 numbers per cell, so that a lattice of 128 cubed needs 160 MB in single precision), and the time of a run.

## 4. An exchange with OpenFOAM (a plan)

For a person who has OpenFOAM and wants more than the rough result: an **export** of the task (the surface of the body as a file `.stl` in a folder, the dictionaries `blockMeshDict`, `snappyHexMeshDict`, `controlDict`,
`fvSchemes`, `fvSolution` for an incompressible steady flow, the fields of the start, with the speed and the size of the box that the person chose) and a **read** of a result (the file `.vtk` or `.foam` that the solver writes)
to show the pressure and the speed in the window. **Only an exchange of files:** no linking of code with it, nothing of it is shipped, the person starts it on their own. The dictionaries are written from its
documentation for users (what the files are called and what the entries mean).

## 5. Verification examples that every step must pass

* Strength: the three above (a beam, a plate with a hole, a thick pipe), and in addition a column (a rod pulled along: the movement `P L / E A` exactly), a torsion of a round bar (`T L / G J`), a flat plate loaded by its own
  weight (when the loads by weight are there). Every example is a test that runs with the other tests; a change of the mesher or the element must keep them within the tolerances of the tables.
* Wind tunnel: the examples of section 3, before it is shown to anybody.

## 6. The command line (the prototype)

```
rolidium analyze <setup.txt>                 the setup names the document (model file.rolidium)
rolidium analyze <model.rolidium> <setup.txt>
rolidium analyze --materials                 the table of the materials
rolidium analyze --example                   a setup file to start from
```

The setup is a text file (`#` starts a note; units: mm, N, MPa):

```
model bracket.rolidium
body 1                            # the number of the body (default 1)
material aluminium 6061-T6        # or: material custom E=69000 nu=0.33 yield=276 density=2.7e-9
size 2                            # the size of the elements in mm
fix face near 30 -20 0            # a face that is held; `fix face 5` by the number of the face (describe_model), `fix face 5 x y` only takes away x and y
force face near 2.5 -20 45 200 0 0   # newtons, spread over the face
pressure face 7 2.5               # megapascals on a face
print z 0.5                       # the direction of printing and the strength across the layers as a part of the strength along them
image stress.png iso 1280 720     # the map of the von Mises stress on the deformed part
```

`face near x y z` names the face of the body that is closest to the point (the faces have the numbers of `describe_model`). The output is the summary (the mesh, the time, the largest movement and stress and where, the smallest
safety factor, the check of the forces, warnings) and the picture.

Example of the L-bracket of `examples/01-bracket.txt`, held by the bottom of the plate, 200 N sideways on the top of the wall, aluminium 6061-T6, elements of 2 mm: 20 656 nodes, 11 567 elements, 61 968 unknowns, 5.6 s on a loaded
machine (5.6 s in the release build); the largest movement 0.223 mm at the top of the wall. **The largest stress of this part is not to be trusted:** it is a peak at the edge of a hole and depends on the mesh (241 MPa at 2 mm, 192 MPa at 1.5 mm,
115 MPa at 1 mm, somewhere else each time), while the movement is steady (0.223, 0.239 and 0.228 mm). The calculation also says that 17 to 19 % of the elements on the boundary were left out (the walls of 5 mm and the holes of
6 and 8 mm are of two to four elements). This is the state of the mesher (D96): for a part like this the map shows where the stress is high, and the number at the peak is an upper estimate.

## 7. What the window needs (D98)

**State after the step 0.4.3 (D121, D122):** the mesher is Netgen (above), the stress is recovered over patches, the settling follows the stress that can be believed over up to three meshes, and the quality of the mesh is told. The window has the panel *Analysis* in the document column: the material from the list of the materials (for a printed one the direction of printing and the strength across the layers), *Hold the marked faces*, *Force on the marked faces* (newtons and one of the six directions of the axes) and *Pressure on the marked faces*, the size of the elements, *Calculate* on a thread of its own with the progress and *Cancel* (the factorisation itself cannot be stopped: the cancel takes effect between the meshes), then the map of the von Mises stress with a bar of colours, the deformation with a slider (the picture is made again when the slider is let go), the largest stress and movement, the smallest safety factor with its place, the state of the settling (the meshes in the hint), the warning about the singular peak and for a printed part the warning that the numbers are an estimate. The setup is saved in the file (`analysis` in `manifest.json`, docs/FILE-FORMAT.md; 0.4.2 ignores it) and is what the tool `analyze` of the MCP calculates when it is given no material and no faces. **Not done:** the map on the part in the 3D view (it is a picture in the panel), the faces held in one or two directions only (a symmetry) in the window (the CLI and the MCP have them), several bodies as one, a stop of the factorisation, and the check by a person: a part that was tested in a real way, compared with the result.

**State after the step 0.5 (D123, D124):** the map of the stress is on the body in the view (the renderer draws a result surface: colours by the von Mises stress, the movement as a scale, the section cuts it), with the scale, the value under the pointer, the ring of the smallest safety, the yellow marks of the singular places, the blue cones of the holds, the arrows of the forces and of the pressures; the setup has forces on a face, on an edge or at a point (with a width) in an axis, square to the face, a vector or any direction aimed with the mouse; a face may be held in one or two directions; a printed part has the safety along and across the layers; the settling refines the mesh where the error is (up to four rounds) and the example bracket is SETTLED; Cancel works in the middle of the solution; the order of the unknowns is METIS. **Not done:** the stress map inside a section (the cut is one colour), the several bodies as one, hole and spline as links, the check by a person with a part that was tested in a real way.

### New checks (the tests `analysis_loads.rs`)

| example | by hand | result | error |
|---|---|---|---|
| cantilever 100 x 10 x 10 mm, steel, even pressure 1 MPa on the top, deflection q L^4 / 8EI + shear | 0.7217 mm | 0.7145 (elements 4 mm), 0.7162 (2.5 mm) | -0.99 %, -0.77 % |
| the same, a force of 100 N on the edge of the end (width 5 mm), deflection F L^3 / 3EI | 0.1905 mm | 0.1887 mm | -0.94 % |
| a printed bar 10 x 10 x 40 mm pulled along the axis of printing (10 MPa, the strength across the layers 50 %): safety across / safety along | 0.50 | 0.497 (11.57 / 23.27) | -0.6 % |
| the same bar printed so that the layers lie along the pull: the safety across the layers | far above the safety along | 150.6 against 23.3 | - |
| a force of 100 N at a point of the end with no width | the peak is not believed | the place is listed (a force at a point), the warning is given, the deflection is that of the beam (within 6 %) | - |

### Speed of the solution (the bracket of the examples, the factorisation is 80 % of the time; a computer with a load of 20 on 20 cores, so the times are the times of a busy machine; the computer of the person was not measured)

| elements | unknowns | before (approximate minimum degree, 4 threads): time, memory | after (METIS, threads by the load): time, memory |
|---|---|---|---|
| 10 757 | 55 416 | 9.0 s, 307 MB | 8.4 s, 287 MB |
| 24 282 | 125 415 | 25.7 s, 770 MB | 17.7 s, 673 MB |
| 57 951 | 274 803 | 69.3 s, 2 311 MB | 48.9 s, 1 799 MB |
| 84 756 | 405 327 | 109.9 s, 3 805 MB | 86.0 s, 2 860 MB |

(100 000 elements were not measured: the mesh of 0.95 mm gives 84 756 elements. The time of the mesher, 2.5 s to 19 s, is in the totals.) The cases with 50 000 elements need about 49 s on this computer.

### The bracket: the settling by the error of the elements (the bottom of the plate held, 100 N along +X on the wall, aluminium 6061-T6)

| mesh | elements | the stress that can be believed | the movement |
|---|---|---|---|
| 1.33 mm | 29 988 | 26.05 MPa | 0.1129 mm |
| finer where the error is, round 1 | 37 077 | 29.12 MPa | 0.1134 mm |
| round 2 | 56 719 | 28.89 MPa | 0.1135 mm |
| (the verdict) | | SETTLED: 0.8 % and 0.2 % between the last two | |

Started at 1.1 mm (64 886 elements: 28.69 MPa at (7.4, -18.1, 5.3) mm; the refinement gives 29.43 MPa with 80 944 elements) the check ended with NOT SETTLED (not checked) in 0.5.0-dev because the first mesh took 52 s and the check was limited to 90 s; since D127 the check has five times the time of the first mesh (at least two minutes) or the time that is set, and "Refine further" goes on.
The example `examples/live/bracket.py` (1200 N sideways, the bracket with a rib that the agent makes thicker): with no rib the safety factor is 1.73 (SETTLED), with a rib of 4 mm 4.84 (SETTLED).

### The places that are not believed (D125)

A place is **singular** (the stress of the calculation there grows without limit with every smaller element, so it is not counted in the safety) only when it really is one: the edge where a **held** face ends, a **sharp
inner (re-entrant) edge** (the normals of the two faces differ by more than 30 degrees and the material is on the inside of the corner: a rounded transition is not one, and the edge of a face that is tangent to its neighbour is not
one), and a **force on an edge or at a point with no width**. The end of a **load that is spread over a face is not** a singularity (the stress is finite there). Before 0.5.0 every edge of a loaded or held face was taken for one, with a reach of two elements,
and the whole bend of the bracket was left out of the safety (the result was 8.8 MPa and the safety 31.4 where the bend carries 14.2 MPa and the safety is about 19: dangerously optimistic).

The **reach** of a singular piece (how far from the edge the stress is left out of the number that is believed) is the size of the element, but not more than a quarter of the thickness of the body there (found by three rays from the edge into the body),
and not less than a third of the element. For the **check of the settling** another, wider reach is used (half of the thickness, whatever the elements), so that the number that is followed does not move onto the corner of a support when the mesh is
refined (the nodes one element from a corner of a support keep growing). Both numbers are told: the stress and the safety **without** the singular places (the safety) and **with** them (the peak); when they differ by more than 20 % the panel and the answer
say so and advise a round or a spread of the support or the force. A place is told once, with the kind that matters most (a force with no width, the end of a support, a sharp inner edge), and the places in the view do not cover each other's texts.

| the bracket of the examples, the bottom held, 100 N along +X on the wall | the stress that is believed | where | safety |
|---|---|---|---|
| before (3 mm), the bend left out | 8.8 to 10.1 MPa | the plate far from the bend | 27 to 31 |
| after, 3 mm (10 757 elements) | 14.21 MPa | (6.6, -26.7, 5.8) in the bend | 19.42 |
| after, 1.5 mm (24 282 elements) | 14.55 MPa | (7.1, -13.1, 5.5) in the bend | 18.97 |
| the places that are told (3 mm) | the end of the support at (6.9, -16.7, 0.1): 9.1 MPa; at (6.9, -3.9, 0.1): 8.4 MPa | | |

The test `the_bend_of_the_bracket_is_not_taken_for_a_singular_place` checks the case (the believed stress lies above the bottom of the plate, no place is told twice, no end of a load is told). The settling of the example (the load on the top of the wall, as the
panel does it) is SETTLED at three rounds at most (the limit is three rounds now, not four): 1.33 mm: 26.05, 29.12, 29.26 MPa (0.5 % between the last two); 2 mm: 27.29, 27.15, 28.59, 29.07 MPa.
The hose adapter (PLA, 100 N along +X on the cylinder #25, #4 held, 4.5 mm): the collar is rounded (R 2) and no inner edge is told there; the two places that are told as inner edges are the steps of the upper nipple at z = 70 mm, which are
really sharp (a radius of 0 between the barb and the tube: `build.txt` rounds only the collar); the calculation says the walls (4 mm) are thinner than two elements of 4.5 mm at 63 % of the surface, which is true.

### Thin walls, the size chosen by the program, curved faces (D126)

A body with walls of a millimetre and a half (the tunnel of the aircraft model: 245 x 195 x 78 mm, 159 000 mm3, the 10th smallest part of the thickness is 1.5 mm) could not be calculated: the size that was chosen (a twentieth of the longest side, 12 mm)
made slivers on the walls, 1085 corner nodes of the mesh belonged to no element, their rows of the matrix were empty, and the answer was "the body can move as a whole" for **every** held face (the large flat face as well as the narrow strip of the loft). The
causes and the cures: a node that no element uses is taken out of the mesh; the size that is chosen follows the thickness (the tenth smallest of the thickness found by rays from the surface), within a mesh of about 100 000 elements (the tunnel: 3.2 mm, 95 249
elements, 125 s on a busy computer); a mesh that cannot be solved is made again with elements 0.6 times as large (twice) when the size was chosen by the program; the answer to a failure says how many nodes are held and that a face narrower than the element
needs smaller elements; the warning "the wall is thinner than two elements at N % of the surface" comes from the rays and replaces the one that looked at the box of the body only. A loft with one curved face held and a force on another: the test
`a_support_on_a_curved_face_of_a_loft_holds_the_body_and_a_force_on_a_curved_face_is_carried`. The reaction that the check of the forces prints now takes the load that lies on a held node (the rim of a loaded face that is also held) into account: it was
0.85 % short of the applied force for a body held along the whole side.

### One force on many faces (D127)

A force on several faces is **one** force, the **total**, shared among them by the areas (`Load::ForceMany`); "on each" makes the full force act on every face. A pressure on several faces is one row. The held faces of the same directions are one row.
The faces are marked by Ctrl+click, by a rectangle (the check box "Rectangle takes faces": from left to right what is inside, from right to left also what the rectangle crosses), by "Select similar faces" (the same kind and lie: the same plane normal,
the same axis and radius), and in the MCP and the setup file by `faces:3,5,9-12` and `like:<selector>`. A plate 120 x 40 x 6 with 30 holes: `like` takes 30 faces, a force of 300 N on them is 300 N applied and 300.000 N of the reactions (the check
`one_force_on_thirty_faces_is_one_force_shared_by_their_areas_and_the_reactions_equal_it`), "on each" is 9000 N.

### Threads: where the time goes, and what a thread does (D128)

The factorisation of the library `faer` runs the supernodes one after the other and splits only the dense blocks inside one among the threads; for the blocks of these sizes (the fronts have hundreds of rows) the threads wait for each other more than they work.
Measured on the bracket at 1.5 mm (24 282 elements, 125 415 unknowns) on a computer with a load of 28 on 20 cores (the times of a busy machine; the quiet Ryzen 7 3700X of the person showed the same order: four threads as slow as one, sixteen slower):

| threads | matrix | order (METIS) | analysis of the structure | factorisation | substitution | stress | mesh (Netgen, one thread) |
|---|---|---|---|---|---|---|---|
| 1 | 2.17 s | 0.90 s | 0.32 s | 5.64 s | 0.20 s | 0.12 s | 5.39 s |
| 2 | 1.29 s | 1.13 s | 0.36 s | 8.50 s | 0.20 s | 0.11 s | 5.36 s |
| 4 | 0.66 s | 1.16 s | 0.32 s | 11.72 s | 0.42 s | 0.11 s | 5.78 s |
| 8 | 0.47 s | 1.04 s | 0.25 s | 29.33 s | 0.47 s | 0.11 s | 5.64 s |
| 16 | 0.54 s | 0.79 s | 0.29 s | 65.19 s | 0.54 s | 0.12 s | 5.18 s |

So the **factorisation is given one thread** (the automatic choice is the fastest measured, 1; `ROLIDIUM_FEA_THREADS=n` sets the threads of every stage, which is how the table was made), and the stages that scale are parallel: the matrix is put together by up to eight threads
(by the number of cores, or by the setting "Calculation threads" of the program when it is not "Auto", or by `ROLIDIUM_FEA_THREADS`; the parts are joined in the order of the elements, so the sums are the same). The mesh is made by Netgen on one thread and is the largest part for meshes
under 25 000 elements (5 s of 12 s here), the factorisation the largest above that. Every calculation writes one line to the log (`rolidium.log`): the number of elements, nodes, unknowns and threads and the time of the mesh, the matrix, the order, the analysis of the structure, the factorisation, the
substitution and the stress, for every mesh of the check (for example `mesh 2 of 1.33 mm: analysis: 37077 elements, ... 1 threads; mesh 8.71 s, matrix 0.80 s, ...`), and the report of `analyze` has the same line (`Stages:`).

### Merging bodies that touch (D129)

The merge of the bodies of the router that touch (the clamp of the spindle and the housing: coaxial round faces) was refused with "move one body by 0.01 mm". The kernel failed twice: the exact operation, and the alternatives, which were not tried when the independent
check of the common volume had nothing to give (the bodies share no volume). Now the merge tries a fuzzy value that grows (1e-4, 1e-3, 1e-2, 0.05, 0.1, 0.25 mm) and the gluing of the faces that lie on each other (shift and full, with and without the fuzzy value), **on copies of the shapes**
(a boolean operation with a fuzzy value raises the tolerances of the edges and vertices of its arguments in the shapes themselves, and the body in the document, which shares them, then meshed with gaps: this was found by the test, and is the reason for the copies), takes the first
result whose volume is possible (the sum of the two, up to two thousandths more where the gap between faces is filled; the safety net of the document allows the same), and says so only when nothing helps. The test `the_pairs_of_the_machine_that_touch_are_merged` merges all
100 touching pairs of the router (the file of the demo is opened, not changed) and `the_clamp_of_the_spindle_and_the_housing_are_merged_without_moving_anything` the pair of the report (the fuzzy value 0.05 mm).

### The static test of a beam like a wing (D130, the test `a_load_along_the_span_bends_the_cantilever_as_the_beam_theory_says`)

The cantilever 100 x 10 x 10 mm of steel, 1000 N in all along the span on the top, the tip deflection against the integral of the deflections of the point loads (Euler and Bernoulli, `P s^2 (3 L - s) / 6 E I`):

| distribution | beam theory | result | error |
|---|---|---|---|
| uniform | 0.7143 mm | 0.7149 | +0.08 % |
| linear to zero at the tip | 0.3810 mm | 0.3827 | +0.46 % |
| elliptic | 0.5526 mm | 0.5541 | +0.27 % |
| a table (1 at the root, 0.8 in the middle, 0.1 at the tip) | 0.4810 mm | 0.4824 | +0.28 % |

The total of the load is exactly 1000 N in every case. A virtual gauge on the top at 20 mm from the root, along the beam: 909 microstrain against 914 by `M c / E I` (0.5 %); the ultimate reserve factor is the ultimate strength over 1.5 times the stress that is believed.

### Jobs in the background for the agent (D131)

Any tool of the MCP takes `background`: the answer comes at once, `job_status` tells how far it is (for `analyze`: "Finer mesh, round 2 of 3 (502 places)") and gives the answer at the end as if the tool had been called without `background`, `job_cancel` stops it. No other tool is
carried out while a job runs (the answer says so). The test `an_analysis_runs_in_the_background_and_its_answer_comes_by_job_status` runs an analysis that way and `a_job_is_cancelled` stops one.

### The third round: the refinement against uniform meshes, the threads, the forecast (D134 to D138)

**The bracket** (the bottom held, 100 N along +X on the wall, aluminium 6061-T6; the stress that is believed, in MPa). Uniform meshes: the number before the change took the stress outside a zone that shrank with the elements; after it, outside the wide zone of the singularities (half of the thickness of the wall at least).

| mesh | elements | before the change | after the change | where |
|---|---|---|---|---|
| uniform 3 mm | 10 757 | 14.21 | 14.21 | the bend, (6.6, -26.7, 5.8) |
| uniform 2 mm | 16 565 | 15.41 | 15.41 | the bend |
| uniform 1.5 mm | 24 282 | 14.55 | 14.55 | the bend |
| uniform 1.2 mm | 34 067 | 16.52 | 15.40 | before: next to the held edge, (6.5, -39.5, 0.13) |
| uniform 0.95 mm | 84 756 | 17.22 | 16.08 | the bend, (7.1, -19.1, 5.5) |
| uniform 0.8 mm | 139 556 | 17.37 | 16.20 (the peak of the bend) | |
| uniform 0.65 mm | 230 668 | 17.87 | 16.90 (the peak of the bend) | |
| the check from 3 mm, the rounds | 10 757, 11 870, 14 347, 21 636 | 14.2, 14.2, 16.0, 16.1 (SETTLED) | | before the change (the person's run: 16.1 at (6.9, -21.5, 5.6)) |
| the check from 3 mm, the rounds | 10 757, 12 672, 15 626, 30 804 | | 14.21, 14.66, 15.74, 16.36 (SETTLED, 3.8 %) | **1.7 % from the uniform mesh of 0.95 mm** |

The peak of the bend rises slowly with the mesh (a fillet of 4 mm in a wall of 5 mm, steep through the thickness): 15.40, 16.08, 16.20, 16.90 MPa from 34 000 to 230 000 elements, so a result at 20 000 to 30 000 elements is a few percent below the limit; the check says SETTLED when the last two meshes agree, and the number is not a bound.

**The hose adapter** (PLA, #8 held, 100 N +X on #25, 2.55 mm): 112 887 to 140 372 elements, 3.2 to 3.4 MPa; the safety of the first mesh is above 30 in aluminium (82 in the person's run), so the check was cut short (SETTLED by the reserve; since D179 the rounds no longer depend on the safety); the warning of the thin walls (25 % of the surface under two elements, the thinnest 0.80 mm) says that the automatic size is limited by the time and tells the size.

**Threads** (`rolidium cli analyze-bench`, the bracket, a machine of 20 cores with a load of 25 to 33: the times are those of a busy machine; the numbers of the results are the same on all the threads, 14.55 and 16.72 MPa):

| size | threads | elements | unknowns | mesh | matrix | order | symbolic | factorisation | substitution | stress | peak memory |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1.5 mm | 1 | 24 282 | 125 415 | 4.7 s | 1.1 s | 0.8 s | 0.2 s | 4.5 s | 0.2 s | 0.1 s | 676 MB |
| 1.5 mm | 2 | | | 4.3 s | 0.9 s | 0.8 s | 0.2 s | 3.1 s (1.46x) | 0.2 s | 0.1 s | 708 MB |
| 1.5 mm | 4 | | | 4.6 s | 0.8 s | 0.8 s | 0.2 s | 2.9 s (1.55x) | 0.2 s | 0.2 s | 714 MB |
| 1.5 mm | 8 | | | 4.9 s | 0.8 s | 0.8 s | 0.2 s | 2.6 s (1.73x) | 0.2 s | 0.1 s | 734 MB |
| 1.5 mm | 16 | | | 4.8 s | 0.6 s | 0.8 s | 0.2 s | 3.6 s (1.27x) | 0.2 s | 0.1 s | 767 MB |
| 1.0 mm | 1 | 78 185 | 372 510 | 11.5 s | 3.4 s | 2.8 s | 0.9 s | 45.8 s | 0.9 s | 0.3 s | 2 635 MB |
| 1.0 mm | 2 | | | 12.2 s | 2.7 s | 3.1 s | 1.2 s | 47.3 s (0.97x) | 1.5 s | 0.7 s | 2 741 MB |
| 1.0 mm | 4 | | | 20.9 s | 2.4 s | 2.8 s | 0.9 s | 24.2 s (1.89x) | 2.9 s | 0.6 s | 2 730 MB |
| 1.0 mm | 8 | | | 28.1 s | 9.0 s | 7.2 s | 3.8 s | 34.9 s (1.31x) | 1.0 s | 0.2 s | 2 739 MB |
| 1.0 mm | 16 | | | 13.0 s | 2.2 s | 2.8 s | 0.9 s | 19.6 s (2.34x) | 0.6 s | 0.2 s | 2 828 MB |

Before (the library alone, the same bracket at 1.5 mm, a load of 28): 1 thread 5.6 s, 2 threads 8.5 s, 4 threads 11.7 s, 8 threads 29.3 s, 16 threads 65.2 s. The runs of one size differ among themselves by tens of percent on this machine (the other programs; the stages that run on one thread, the mesh and the order, vary 2 to 3 times between runs of the same size), so the rows say that more threads do not make it slower and that it can be 2 times faster, not by how much; **the targets of 2.5 times at 50 000 elements and of 60 s for the tunnel model were not shown on this machine** (the tunnel: 326 s and 5.7 GB at the peak, 95 249, 103 844 and 138 758 elements, a load of 33; mesh 25 + 77 + 53 s of Netgen on one thread). Where the log has them: one line per mesh, `mesh N of S mm: analysis: ... threads; mesh ..., matrix ..., order ..., symbolic ..., factorisation ..., substitution ..., stress ...` in `rolidium.log` and the line `Stages:` in the answer of `analyze`; with `ROLIDIUM_FEA_DEBUG=1` the work of the top of the tree and of the subtrees too.

**The command for the machine of the person** (it takes some minutes and is best run with nothing else running): `rolidium cli analyze-bench` (in the package of the program: `./rolidium cli analyze-bench`, on Windows `rolidium.exe cli analyze-bench`; `--sizes 1.5,0.95 --threads 1,2,4,8,all --model examples/models/01-bracket.rolidium` are the defaults). It writes the cores (physical and logical), the load before the run and the free memory, the table above, and the file `rolidium-bench-analysis.txt`: send the file.

**The forecast and the memory** (D136): the number of elements is `4.5 V / h^3 + 5000` (fitted to the bracket: 10 757 at 3 mm, 24 282 at 1.5, 84 756 at 0.95, 139 556 at 0.8, 230 668 at 0.65 mm; thin walls give more); the time of the factorisation 4.2 s for 24 000 elements with the exponent 1.65; the memory 120 MB and 34 KB per element (measured 676 MB at 24 282 elements, 2 635 MB at 78 185). The forecast for the bracket at 3 mm: about 13 000 elements; the calculation had 10 757 elements, 4 s, about 350 MB: an estimate within a factor of two, on the safe side.

### The verification suite by RLD-VER-001 (D147, D148; 0.5.0-rc.2)

`rolidium --verify` (or `cargo test --release -p rolidium-cli --test verification -- --include-ignored`) runs the cases of the basis `docs/verification/RLD-VER-001-en.md` and writes `target/verification/report.md`. The reference values are never changed and a tolerance is never widened (the rule of the document: the larger of the tolerance of the level and the rounding of the digits written). The result of the run of this build (the whole report is the file that the command writes):

| level | what it checks | passed | not reproduced | ignored |
|---|---|---|---|---|
| L0 | the formulas of the textbooks (`rolidium_fea::mech`) reproduce the values of the document | 184 | 4 | 0 |
| L1 | the section of a body cut by the kernel (area, second moments; exact B-rep, no facets) | 21 | 0 | 0 |
| L2 | the solver on the solid bars, three meshes of each case | 62 | 4 | 16 (with the reasons) |
| L3 | natural frequencies and buckling | 0 | 0 | 11 (outlook) |

**L2 by the case** (the worst deviation of the values that run; the tolerance is 2 % for a movement, 3 % for a stress, 0.1 % for a sum of reactions): T-01 3 of 3 (0.01 %); B-01 15 of 16 (a shear stress, see below); B-02 14 of 14 (0.58 %); B-03 6 of 9; B-04 15 of 15 that run (0.46 %), the 2 values of the self-weight are ignored; B-05 2 of 2 (0.03 %); P-01 7 of 7 (0.62 %). Ignored: T-02 (the force F2 acts inside the bar: the solver loads faces of the body only), the self-weight of B-04 (a body force), B-06, B-07, B-08 (a simple support: the solver holds whole faces only), and L3.

**What did not come out, and why** (for the next revision of the document, which only the maintainer decides):
* *L0, four values that the document gives with too few digits:* `B-04.4.tau_b` (6.75E+06 against 6.7393E+06, -0.16 % with the rounding of 0.074 %), `B-04.7.uz_B` (-4.646E-02 against -4.6446E-02, +0.03 % with 0.011 %), `P-01.ur_min` and `P-01.ur_max` (7.12E-06 and 7.78E-06 against 7.1111E-06 and 7.7689E-06, -0.12 % and -0.14 % with about 0.07 %). Appendix B of the document says they are within the rounding of the source; by the strict rule they are not. The proposal: a class Z value with the location R (reconstructed) gets the tolerance of 0.2 %, or these four are stated with fewer digits.
* *L2, the shear stress of a torsion of a rectangle and of a circle:* `B-01.Mx.tau_mid` (the program 2025.5 Pa against 1950.0 Pa: +3.9 %; the exact solution of the torsion of a rectangle 2 : 1, Timoshenko and Goodier, gives `M / (0.246 a b^2)` = 2032 Pa, which the program is within 0.3 % of; the 1950 Pa of the source is `M R_T / J` of the beam element), `B-03.rect.Fy_Fz_Mx.tau_xy` (+4.9 %) and `tau_xz` (-15.7 %: the document adds the mean shear `V / A` to the torsional shear for both, but the torsional shear at the middle of the short side is about 0.8 of the one at the middle of the long side), `B-03.circ.Fy_Fz_Mx.tau` (+3.8 %: the shear of a force is not the mean `V / A` but 4/3 of it at the centre of a circle). The proposal: give these four as beam theory for information, or as the exact values, with the point named.
* *Other things for the revision:* the document gives the exact values of `S-07` `I_y` and `I_z` next to the source values (0.1666E-04 and 0.6666E-04 are truncated: the exact ones are used here); `S-07`, `A` = 0.02 and `R_y`, `R_z` have one digit: the tolerance by the digits would be 25 %, so `sig_digits` is 6 in the file; the rounded RHS `S-08` made with the tool Round gives `A` 14.4329 cm2, `I_y` 152.2102 cm4, `I_z` 33.9639 cm4, closer to the source (14.43, 152.21, 33.96) than the recomputation of the document (14.433, 152.23, 34.00): the radii 12 and 6 mm reproduce the source to 0.02 %, and the note of the document may say so; `B-04` case 4 calls `M / (G J)`, a twist per unit of the length, a shear strain; the status of L2 in sections 8.1 and 9 ("once a solver exists") is to be changed; the convergence rule 8.6 says "approaches zero monotonically": the suite does not demand that of a change under 0.1 % (the noise of the recovery of the stress); `VERIFICATION_TESTS.md` names `tests/verification/` and `RLD-VER-001-cs.md`: the repository has the first in `docs/verification/` and not the second.
* *The solver does not do* a load by a moment on a face in the window, a body force, a line support, a load inside a bar: `T-02`, `B-04` (7), `B-06`, `B-07`, `B-08` are the first cases that these would run (a line support and a self-weight are small; a load on an inner section needs a cut of the body at the place).

**A case with a fillet and a known stress concentration** (a candidate for the next revision of the document): a flat bar with a shoulder, in tension, D = 40 mm, d = 20 mm, r = 5 mm, the half thickness 2 mm (a quarter of the bar by the symmetry), 100 MPa on the narrow part, a clamp and a load 50 mm from the shoulder. Peterson's chart of the stepped flat bar in tension (*Peterson's Stress Concentration Factors*, the polynomial in `h / r` and `2h / D`) gives `Kt` = 1.8469, so 184.7 MPa. The program (von Mises at the fillet, uniform meshes, plane recovery): 156.6, 169.6, 170.3, 174.0, 176.6 MPa at 2, 1.5, 1.2, 1.0, 0.8 mm (-15.2, -8.2, -7.8, -5.8, -4.4 %); with the quadratic recovery (an option): 156.6, 177.0, 178.9, 181.6, 183.8 MPa (-15.2, -4.1, -3.1, -1.7, -0.5 %). The test aid is `accuracy_series.rs` (`the_shoulder_fillet_of_a_flat_bar_on_uniform_meshes`). A tolerance of 5 % at a size of a third of the radius would be a fair one for the solver as it is.

**The ready files** of the cases that the panel can express are in `examples/verification/` (the table of what the document gives and what the program gives is in its README).

### The stress that is believed is a peak of the part, the summary and the report (D150, D153; 0.5.0-rc.2)

**Which stress is believed.** Among the nodes outside the places that are left out (1.5 reaches from every singular curve), from the largest stress down: a node that is a peak of the whole field is taken; a node on a slope that rises into a place that is left out is taken only when the rise is that of the part (even over two reaches: a beam towards its held end) and not that of the singularity (most of it in the last reach). The case that showed the fault, the bracket of the examples with the bottom of its plate held and 100 N along +X on the inner face of the wall (aluminium 6061-T6, the size chosen by the program):

| mesh | elements | believed (MPa) | at (mm) | from the end of the support |
|---|---|---|---|---|
| 1 | 10 757 | 14.21 | (6.6, -26.7, 5.8) | 6.0 mm |
| 2 | 12 672 | 14.66 | (7.0, -13.7, 5.5) | 5.6 mm |
| 3 | 15 626 | 15.74 | (6.9, -15.1, 5.6) | 5.7 mm |
| 4 | 30 804 | 16.31 | (7.4, -13.4, 5.3) | 5.4 mm |

The largest stress of all in the last mesh is 16.36 MPa at (7.3, 0.0, 0.0), on the end of the support at the side face; it is not the one that is believed. The safety is 16.92 (it was 16.87 at the corner). The stress of the bend itself still rises with the meshes (the wall is 5 mm, the elements 3 mm): the accuracy line says by how much the last two differ (3.5 %).

**The summary.** Every result starts with the same block: the verdict, the safety against yield, the largest stress that is believed and its place, the largest movement, the accuracy with its estimate, the load at yield and at break, the material; the notes; the warning. `rolidium analyze` prints it before the line `DETAILS`, the tool `analyze` of the MCP answers with it first, the panel shows it at the top of the part *Analysis*.

**The report.** `rolidium analyze setup.txt --report result.pdf` (or `result.md`), the parameter `report` of the tool `analyze`, and the button *Export report (PDF)* of the panel write the report of the result: the head (the file, the date, the version of the program), the warning, two pictures of the stress map with its scale (the isometric view and the view from the front; from the window also the section when it is on), the setup (the material with its values, what is held, the loads with their units and directions, the size of the elements), the summary, the table of the meshes, the places that are left out and the strain gauges. It is in the language of the program (`ROLIDIUM_LANGUAGE=cs` for the command line).

### A library that ends the program, the check of a body, a stress that is still on its way (D154; 0.5.0-rc.2)

The mesh generator runs in a process of its own (the program started with an internal argument). On some valid closed surfaces the library calls `abort` in its mesher of the surface; whether it does depends on the order of the triangles. The run is made again with the triangles in another order (five more orders, always the same ones), then the simpler lattice mesh is used and a note of the result says so. `ROLIDIUM_MESH_IN_PROCESS=1` runs the mesh generator inside the program as before (for a debugger); `ROLIDIUM_FEA_DUMP=<file>` writes the surface that goes to the mesh generator (a line per triangle: the face and the nine coordinates).

Before the first mesh the body is checked: one valid closed solid, with a volume, its surface closed, one piece. The message names the fault; **Repair the body** of the panel merges the faces that lie on one surface and limits the tolerances of the edges.

The log of the program has `analysis: started: body ..., material ..., size ...` before anything is calculated, `analysis: meshing starts: ...` and `analysis: meshing done/failed: ...` round every mesh, and one line per mesh with the times of its stages.

**Settled.** The last two meshes differ by at most 5 % in the stress that is believed and 3 % in the largest movement, **and** the stress is not still on its way: when it went the same way in the round before, the last step must be at most 2 %. The bracket (the bottom of the plate held, 100 N on the wall, aluminium 6061-T6):

| mesh | elements | stress that is believed (MPa) | step |
|---|---|---|---|
| 3 mm | 10 757 | 14.21 | |
| round 1 | 12 672 | 14.66 | +3.2 % |
| round 2 | 15 626 | 15.74 | +7.4 % |
| round 3 | 30 804 | 16.31 | +3.6 %: *not settled* (it was *settled* before this rule) |
| round 4 (Refine further) | 71 915 | 16.81 | +3.1 % |
| round 5 | 114 010 | 17.22 | +2.4 %; the next mesh would be above the 150 000 elements of the check |

Uniform meshes of the same case: 16.02 MPa at 1.0 mm (72 000 elements), 16.20 MPa at 0.8 mm (139 556), 16.47 MPa at 0.7 mm (220 332). The value does not settle inside the 150 000 elements that the check allows; the steps get smaller slowly (the peak sits on the small inner radius of the bend), and the number to read is "about 17 MPa, still rising".

## References (textbooks and papers; no source code of other programs was read)

* O. C. Zienkiewicz, J. Z. Zhu, *A simple error estimator and adaptive procedure for practical engineering analysis*, Int. J. Numer. Methods Eng. 24 (1987), and *The superconvergent patch recovery and a posteriori error estimates*, Int. J. Numer. Methods Eng. 33 (1992).
* P. Labelle, J. R. Shewchuk, *Isosurface stuffing: fast tetrahedral meshes with good dihedral angles*, ACM Trans. Graphics 26 (2007) (weighed and tried, D121).
* Netgen: the documentation and the public header `nglib.h` of the library (J. Schoeberl, *NETGEN, an advancing front 2D/3D-mesh generator based on abstract rules*, Comput. Visual. Sci. 1 (1997)).
* O. C. Zienkiewicz, R. L. Taylor, *The Finite Element Method*, vol. 1 (the isoparametric elements, the tetrahedron with ten nodes, the integration).
* G. Karypis, V. Kumar, *A fast and high quality multilevel scheme for partitioning irregular graphs*, SIAM J. Sci. Comput. 20 (1998) (METIS: the order of the unknowns); A. George, *Nested dissection of a regular finite element mesh*, SIAM J. Numer. Anal. 10 (1973); T. A. Davis, *Direct Methods for Sparse Linear Systems* (SIAM, 2006).
* K.-J. Bathe, *Finite Element Procedures* (the formulation, the solution of the systems, the checks).
* A. F. Hobbacher, *Recommendations for Fatigue Design of Welded Joints and Components* (International Institute of Welding), and E. Niemi, W. Fricke, S. J. Maddox, *Structural Hot-Spot Stress Approach to Fatigue Analysis of Welded Components* (the stress next to a notch is read where the peak of the notch no longer shows: the rule of D150 for the stress that is believed).
* T. J. R. Hughes, *The Finite Element Method: Linear Static and Dynamic Finite Element Analysis* (the elements, the stress at nodes).
* S. P. Timoshenko, J. N. Goodier, *Theory of Elasticity* (the thick-walled cylinder of Lame, the plate with a hole of Kirsch); W. D. Pilkey, D. F. Pilkey, *Peterson's Stress Concentration Factors* (the plate with a hole of a finite width).
* J. Labelle, J. R. Shewchuk, *Isosurface Stuffing: Fast Tetrahedral Meshes with Good Dihedral Angles*, ACM Transactions on Graphics 26 (2007).
* T. Krüger et al., *The Lattice Boltzmann Method: Principles and Practice* (Springer, 2017); S. Succi, *The Lattice Boltzmann Equation for Fluid Dynamics and Beyond*; U. Ghia, K. Ghia, C. Shin, *High-Re solutions for incompressible flow using the
  Navier-Stokes equations and a multigrid method*, Journal of Computational Physics 48 (1982).

### The release candidate: the verdict, the forecast, the faces (D142 to D146)

**What the result says.** Two lines apart: *Accuracy of the calculation* (settled, not settled: the number still changes as the mesh gets finer, not checked) and, by the stress that can be believed against the material, *what happens to the part* (elastic range: it returns to its shape after the load is taken off; yield strength exceeded: it is permanently deformed; ultimate strength exceeded: it probably breaks), the multiples of the load at which it yields and breaks with the forces ("Yield at 19.4 times the load given (1.94 kN), break at 21.8 times (2.18 kN)" for the bracket of the examples with 100 N: a linear scaling) and, over the yield strength, the note that the calculation is linear and the numbers are only a guide. The material is told with its values (the modulus, the yield strength, the ultimate strength). The loads are given in N, kN or MN and in Pa, kPa or MPa.

**The forecast against what happens** (the elements of the first mesh at the size that the program chooses, the model of the tunnel is a private file):

| body | size | forecast | made | times |
|---|---|---|---|---|
| bracket | 3.0 mm | 12 083 | 10 757 | 1.12 |
| flange | 5.0 mm | 11 442 | 10 887 | 1.05 |
| funnel | 1.9 mm | 7 416 | 8 596 | 0.86 |
| turned part | 3.75 mm | 4 884 | 4 165 | 1.17 |
| box with a pocket | 4.0 mm | 4 957 | 6 129 | 0.81 |
| slotted plate | 2.67 mm | 17 343 | 18 700 | 0.93 |
| bent tube | 2.0 mm | 16 978 | 16 850 | 1.01 |
| model of the tunnel (328 faces) | 3.23 mm | 84 963 | 95 249 | 0.89 |

The whole calculation of the bracket: 12 083 elements in the first mesh and 24 166 at the finest forecast, 10 757 and 30 804 made (0.78); 17 s forecast, 27 s measured on a machine with a load of 17 (13 s on a quiet one). The tunnel: 169 926 forecast at the finest, 139 143 made (1.22); 158 s forecast, 252 s and 313 s measured on the busy machine (86 s by the person on a quiet one): the forecast is between, so within twice of both. The tests are in `crates/rolidium-cli/tests/estimate.rs`.

**The memory.** The calculation is refused before it starts when the first mesh (with a third more) does not fit in 90 % of the free memory; the finer meshes stop where the next would not fit in 85 % of what is free then, with the reason in the answer. **The time:** the panel lists every mesh, why the rounds ended, and where the time went: the meshes that are listed, a finer mesh that gave no result, the rest.

**The largest stress that can be believed on the bracket** (16.4 MPa at (7.3, 0.0, 0.0)) lies at the edge of the zone that is left out around the end of the support, where the yellow mark is: the stress rises towards a singular place, so the largest value outside the zone is the value at its edge. The red band of the bend is only a little lower (16.2 MPa at 140 000 elements). The number is a stress at a distance from the singular edge, not a bound.

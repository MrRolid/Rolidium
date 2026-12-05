# Simulation in Rolidium: the design

Simulation is the main direction of the project (decision D95). This page is the design: what is built, in which steps, by which method, how it is checked and what it does not know. The first step, the strength analysis,
has a prototype for the command line since 0.4.2 (`rolidium analyze`, section 6); the window, the wind tunnel and the exchange with OpenFOAM are plans.

**What a result of this page is and is not.** A result is an estimate for one body of one material with ideal connections, linear in the load, under the loads that the person wrote. It is not a proof that a part holds, and it
must not be the only check of a part that people depend on. The methods are those of textbooks (see the list at the end); the numbers of the materials are typical values, not values of the material that the person has.

## 1. Strength analysis (the goal of 0.5)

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

Several load cases and their combinations; natural frequencies (the eigenproblem `K x = w^2 M x` by the same matrices and a mass matrix); a tool of the MCP (`run_analysis`: the faces, the loads and the material by the numbers of
the faces from `describe_model`, the answer with the numbers and the picture, so that an agent can change the model and run it again; the rules of the MCP stay: files under `--root`, nothing is run); contacts, the pre-load
of a bolt, a weight and an acceleration; (done in 0.4.3: Netgen and the recovery over patches, D121).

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

### Speed of the solution (the bracket of the examples, the factorisation is 80 % of the time; a computer with a load of 20 on 20 cores, so the times are the times of a busy machine; gandalf was not measured)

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

Started at 1.1 mm (64 886 elements: 28.69 MPa at (7.4, -18.1, 5.3) mm; the refinement gives 29.43 MPa with 80 944 elements) the check ends with NOT SETTLED (not checked) because the first mesh took 52 s: the check is limited to 90 s.
The example `examples/live/bracket.py` (1200 N sideways, the bracket with a rib that the agent makes thicker): with no rib the safety factor is 1.73 (SETTLED), with a rib of 4 mm 4.84 (SETTLED).

## References (textbooks and papers; no source code of other programs was read)

* O. C. Zienkiewicz, J. Z. Zhu, *A simple error estimator and adaptive procedure for practical engineering analysis*, Int. J. Numer. Methods Eng. 24 (1987), and *The superconvergent patch recovery and a posteriori error estimates*, Int. J. Numer. Methods Eng. 33 (1992).
* P. Labelle, J. R. Shewchuk, *Isosurface stuffing: fast tetrahedral meshes with good dihedral angles*, ACM Trans. Graphics 26 (2007) (weighed and tried, D121).
* Netgen: the documentation and the public header `nglib.h` of the library (J. Schoeberl, *NETGEN, an advancing front 2D/3D-mesh generator based on abstract rules*, Comput. Visual. Sci. 1 (1997)).
* O. C. Zienkiewicz, R. L. Taylor, *The Finite Element Method*, vol. 1 (the isoparametric elements, the tetrahedron with ten nodes, the integration).
* G. Karypis, V. Kumar, *A fast and high quality multilevel scheme for partitioning irregular graphs*, SIAM J. Sci. Comput. 20 (1998) (METIS: the order of the unknowns); A. George, *Nested dissection of a regular finite element mesh*, SIAM J. Numer. Anal. 10 (1973); T. A. Davis, *Direct Methods for Sparse Linear Systems* (SIAM, 2006).
* K.-J. Bathe, *Finite Element Procedures* (the formulation, the solution of the systems, the checks).
* T. J. R. Hughes, *The Finite Element Method: Linear Static and Dynamic Finite Element Analysis* (the elements, the stress at nodes).
* S. P. Timoshenko, J. N. Goodier, *Theory of Elasticity* (the thick-walled cylinder of Lame, the plate with a hole of Kirsch); W. D. Pilkey, D. F. Pilkey, *Peterson's Stress Concentration Factors* (the plate with a hole of a finite width).
* J. Labelle, J. R. Shewchuk, *Isosurface Stuffing: Fast Tetrahedral Meshes with Good Dihedral Angles*, ACM Transactions on Graphics 26 (2007).
* T. Krüger et al., *The Lattice Boltzmann Method: Principles and Practice* (Springer, 2017); S. Succi, *The Lattice Boltzmann Equation for Fluid Dynamics and Beyond*; U. Ghia, K. Ghia, C. Shin, *High-Re solutions for incompressible flow using the
  Navier-Stokes equations and a multigrid method*, Journal of Computational Physics 48 (1982).

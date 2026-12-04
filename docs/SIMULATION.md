# Simulation in Rolidium: the design

Simulation is the main direction of the project (decision D95). This page is the design: what is built, in which steps, by which method, how it is checked and what it does not know. The first step, the strength analysis,
has a prototype for the command line since 0.4.2 (`rolidium analyze`, section 6); the window, the wind tunnel and the exchange with OpenFOAM are plans.

**What a result of this page is and is not.** A result is an estimate for one body of one material with ideal connections, linear in the load, under the loads that the person wrote. It is not a proof that a part holds, and it
must not be the only check of a part that people depend on. The methods are those of textbooks (see the list at the end); the numbers of the materials are typical values, not values of the material that the person has.

## 1. Strength analysis (the goal of 0.5)

### Method

1. **The surface** of the body comes from the kernel (the triangles of the display, every triangle knows the face of the body it belongs to).
2. **The volume mesh:** tetrahedra with a node in the middle of every edge (ten nodes), from a lattice of cubes cut into six tetrahedra, the boundary moved to the surface (D96). The size of the elements is chosen by the person
   (the default is a twentieth of the longest side of the body, and at most a third of the thinnest).
3. **The element:** the quadratic tetrahedron, isoparametric, four points of integration; linear elastic isotropic material with the modulus E and the Poisson number nu (D97). The stiffness matrix of an element is
   `K_e = sum over the points of integration of (w * det J * B^T D B)`.
4. **The supports and the loads:** a face can be held in all three directions or in one or two (the plane of a symmetry); a force in newtons is spread over the area of a face, a pressure in megapascals acts against the outward
   normal of the triangles of a face (the consistent load of the quadratic triangle: the nodes in the middle of the edges get a third of it each). The held degrees of freedom are taken out of the system.
5. **The solution:** the sparse symmetric system `K u = f` by the sparse Cholesky factorisation (the library `faer`, MIT, pure Rust). If the body is not held (a rigid movement is left) the factorisation fails and the program says
   so in words.
6. **The stress:** in every element at its ten nodes (`sigma = D B u`), averaged over the elements that share a node, von Mises `sqrt(1/2((s1-s2)^2+(s2-s3)^2+(s3-s1)^2) + 3(t_yz^2+t_zx^2+t_xy^2))`. The safety factor is the yield
   strength over the largest stress.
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
(found against the value of the theory) at three sizes of the elements. The numbers come from the run of 2026-12-02; the times are of a machine that was loaded by other work (a load of 20 to 60), so the times are
upper bounds. All the cases are in steel S235.

**A cantilever beam**, 100 x 10 x 10 mm, held at one end (a fixed face), 100 N across the other end (spread over the face). Theory (Euler-Bernoulli with the shear of a rectangle, `P L^3 / 3EI + P L / (5/6 G A)`): the deflection of the free end
0.19196 mm, the bending stress at the top fibre in the middle of the beam 30.000 MPa (`M c / I`).

| size of elements | nodes | deflection found | error | stress found | error |
|---|---|---|---|---|---|
| 5 mm | 1 025 | 0.18993 | -1.06 % | 30.415 | +1.38 % |
| 2.5 mm | 6 561 | 0.19046 | -0.78 % | 30.096 | +0.32 % |
| 2 mm | 12 221 | 0.19053 | -0.75 % | 30.059 | +0.20 % |

**A plate with a hole in tension**, a quarter of the plate and half of its thickness (planes of symmetry), width 60, hole of 10 mm, 100 MPa far away. Theory (Peterson: `Kt = 3.00 - 3.13 d/H + 3.66 (d/H)^2 - 1.53 (d/H)^3`
on the stress of the net section): the largest stress is 3.0875 times the stress far away.

| size of elements | nodes | stress found / far away | error |
|---|---|---|---|
| 2.5 mm | 3 634 | 2.7653 | -10.44 % |
| 1.75 mm | 7 163 | 2.8904 | -6.39 % |
| 1.25 mm | 14 103 | 3.0927 | +0.17 % |

**A thick pipe under internal pressure** (the formulas of Lame), inner radius 10, outer 20 mm, a quarter of it and half of its length (planes of symmetry; the end is free). The hoop stress over the pressure: 1.6667 at the inner
surface and 0.6667 at the outer one (the largest of the nodes at the radius).

| size of elements | nodes | inside found | error | outside found | error |
|---|---|---|---|---|---|
| 4 mm | 396 | 1.7662 | +5.97 % | 0.6528 | -2.08 % |
| 2.5 mm | 1 233 | 1.6748 | +0.49 % | 0.6607 | -0.89 % |
| 1.75 mm | 3 505 | 1.7337 | +4.02 % | 0.6843 | +2.64 % |

The beam, which the lattice meshes without distortion, converges steadily. At a curved surface the error is a few per cent, **does not fall steadily** (the quality of the elements at the boundary varies with the size) and at a
coarse mesh is ten per cent (the plate): see "What it does not know".

### Time and size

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
* **Thin walls.** A wall of less than two or three elements is too stiff in bending in the result, and where the lattice cuts a thin wall at an angle some elements on the boundary are left out (the number is told). Choose
  smaller elements.
* **The mesh at a curved surface** is rough (D96): it converges slowly and not steadily, features smaller than an element are lost.
* **Connections** are ideal: bolts, welds, glue and the contact of two bodies are not modelled (every body is analysed alone, and a body that is made of several bodies is not yet taken as one).
* **Linear** material and small movements; no plasticity, no buckling, no fatigue, no creep, no temperature.
* **One material**, isotropic. A printed part is an estimate (above).

## 2. Strength, further (after 0.5)

Several load cases and their combinations; natural frequencies (the eigenproblem `K x = w^2 M x` by the same matrices and a mass matrix); a tool of the MCP (`run_analysis`: the faces, the loads and the material by the numbers of
the faces from `describe_model`, the answer with the numbers and the picture, so that an agent can change the model and run it again; the rules of the MCP stay: files under `--root`, nothing is run); contacts, the pre-load
of a bolt, a weight and an acceleration; a better mesh (the isosurface stuffing of Labelle and Shewchuk, or a library, D96); the stress without the peaks at the supports by the averaging over patches.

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

**State after the step 0.4.2 (D119):** the tool `analyze` of the MCP runs the analysis from a setup given as arguments and checks the settling (two element sizes: the largest stress within 5 % and the largest movement within 3 %, else the answer says NOT SETTLED and what to do); the example `examples/live/bracket.py` strengthens an L-bracket with a rib until the safety factor is 2. **Not done:** the mesher that follows the surface and gets finer at holes, fillets and thin walls (the peak of the bracket at an inner corner still depends on the size), the panel Analysis in the window, the setup in the file. See D119 for the weighing of isosurface stuffing and Netgen.

A panel *Analysis* (the material, the faces to hold and to load by a click, the size, Run with progress and Cancel on a thread of its own), the map on the part in the view with a bar of colours, the deformation with a scale, a
section; the setup saved in the file; a robust mesher; the time; the translations; a tool of the MCP; the list of refusals with a next step. And the check by a person: a part that was tested in a real way, compared with the result.

## References (textbooks and papers; no source code of other programs was read)

* O. C. Zienkiewicz, R. L. Taylor, *The Finite Element Method*, vol. 1 (the isoparametric elements, the tetrahedron with ten nodes, the integration).
* K.-J. Bathe, *Finite Element Procedures* (the formulation, the solution of the systems, the checks).
* T. J. R. Hughes, *The Finite Element Method: Linear Static and Dynamic Finite Element Analysis* (the elements, the stress at nodes).
* S. P. Timoshenko, J. N. Goodier, *Theory of Elasticity* (the thick-walled cylinder of Lame, the plate with a hole of Kirsch); W. D. Pilkey, D. F. Pilkey, *Peterson's Stress Concentration Factors* (the plate with a hole of a finite width).
* J. Labelle, J. R. Shewchuk, *Isosurface Stuffing: Fast Tetrahedral Meshes with Good Dihedral Angles*, ACM Transactions on Graphics 26 (2007).
* T. Krüger et al., *The Lattice Boltzmann Method: Principles and Practice* (Springer, 2017); S. Succi, *The Lattice Boltzmann Equation for Fluid Dynamics and Beyond*; U. Ghia, K. Ghia, C. Shin, *High-Re solutions for incompressible flow using the
  Navier-Stokes equations and a multigrid method*, Journal of Computational Physics 48 (1982).

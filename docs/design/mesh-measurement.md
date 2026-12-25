# Measuring an imported mesh and drawing simple parts again

**State:** a design, no code.

## Why

A part often arrives as a mesh: an STL from the internet, a scan of a broken part. A mesh has no faces, no diameters and no dimensions, and it cannot be changed with the tools for bodies. Today the program can read a mesh, repair it, cut and stretch it, and convert a mesh made of flat and round regions into a body (the conversion of 0.3.2). What is missing is the step before: **reading the sizes out of the mesh**, so that a simple part can be drawn again as a clean body, and seeing **how far the new body is from the mesh**.

## What the person does

1. Opens the mesh and presses *Measure*. The mesh is coloured by regions: flat ones, cylinders, cones, spheres, and "free" (anything else).
2. Clicks a region: the panel shows what it is and its numbers (a plane with its normal and position; a cylinder with its axis, diameter and length, and whether it is a hole or a pin; a cone with its angle; a sphere with its radius), each with the scatter of the fit (how far the points of the mesh are from the fitted surface: the mean and the largest distance).
3. Asks for a distance or an angle between two regions (two planes, a plane and an axis, two axes), as with the Measure tool on bodies.
4. Places a section plane and gets the outline of the mesh there as a sketch (lines and arcs fitted to the cut polyline).
5. Presses *Draw again*: for a part that the program recognises as simple, a new body is built beside the mesh. The **map of deviations** colours the mesh by its distance from the new body.
6. Turns on the **map of the thickness of the walls**: the mesh (or a body) is coloured by the thickness of the wall under every point, the thin places stand out in their own colour, a histogram beside it shows how much of the surface has which thickness, and a click reads the thickness at a point.

## Method

**Regions.** The normal of every triangle and an estimate of the curvature at every vertex (from the normals of the triangles round it) come first. Regions grow from seed triangles over neighbours whose normal (for a plane) or whose distance from the fitted surface (for the others) stays within a tolerance that follows the size and the noise of the mesh. This is the region growing of the literature on reverse engineering; for noisy scans the random-sample fit (try a surface through a few random points, count the points that agree, keep the best) finds the surfaces that region growing breaks up.

**Fits.** A plane: least squares, the normal is the direction of the smallest spread of the points (the eigenvector of the covariance matrix). A sphere: linear least squares for the centre and the radius. A cylinder and a cone have no closed solution: the axis direction is first taken from the normals (the normals of a cylinder lie in one plane, the axis is square to it; those of a cone make a constant angle with the axis), then all the numbers are refined by nonlinear least squares on the distances (Gauss-Newton with the step control of Levenberg and Marquardt). Each fit reports its scatter, and a region whose scatter is above the tolerance is "free". Diameters are rounded for display only when the scatter allows it (a hole of 7.96 mm with a scatter of 0.05 is shown as 7.96, with "about 8" beside it).

**Sections.** The cut of the mesh with a plane is a set of polylines. Each is split at its corners (a jump of the direction) and every piece is fitted by a line or an arc (least squares, the same test of the scatter), else kept as a smooth curve through fewer points. The result is a sketch.

**Drawing a simple part again.** The recognised regions are turned into the operations that the agent's tools already have, in the order in which a person would draw the part: the largest flat region and the outline of the section parallel to it become a sketch and a pull; cylinders that go in become holes (with the diameters and depths that were fitted, counterbores where two coaxial cylinders meet); cylinders between two flat faces at a right angle become rounds; planes at 45 degrees chamfers. A part of revolution (all the axes are one axis) becomes a revolved profile from the section through the axis. The sequence is shown as a list that can be replayed and edited, the same as a script of the agent. A part with "free" regions over more than a small share of its surface is not simple: the program says so and offers the sections and the measures only.

**The map of the thickness of the walls.** From every point of the surface (the vertices of the mesh, or sample points spread by area on a body) a ray goes against the outer normal into the material; the thickness there is the distance to the first exit from the material (the same walk of a grid that the analysis uses, D163). The thin places are coloured with a scale of their own, the histogram is by area (so a fine mesh in one place does not weigh more), and a click reads the value at the point. The same function gives the number "the thinnest wall" of the report of the strength analysis (the thinnest wall by area, D179), so that the map and the report cannot disagree: one function, one rule of what counts as the thinnest.

**The map of deviations.** For every vertex of the mesh the distance to the surface of the new body (the kernel measures a point against a body; the search is narrowed by a grid), signed (outside or inside), drawn with the colour scale of the stress map and with the numbers: the mean, the largest, the share within a tolerance. A click reads the value at a point.

## Tools of the MCP and the loop of the agent

The measurement is given to an agent through four tools of the MCP (0.5.1, D180), so that it can measure a mesh, describe the part and draw it again with the tools of the program:

* `mesh_regions`: the regions with their kind (plane, cylinder, cone, sphere, torus, free), their sizes (normal and position, axis, diameter, length, angle, radius) and the scatter of each fit;
* `mesh_section`: the outline of the mesh in a plane as lines and arcs (and the pieces that are neither, as smooth curves), ready to be a sketch;
* `mesh_measure`: a distance or an angle between two regions (two planes, a plane and an axis, two axes);
* `mesh_deviation`: the distance of the mesh from a body: the mean, the largest, the share within a tolerance, and where the mesh does not fit (the regions and the points).

The agent works in a loop: it **measures** the mesh, **describes** the part in words (what the regions are and how they hang together, which sizes it rounds and why: a hole of 7.96 mm with a scatter of 0.05 drawn as 8 mm), **draws** it with the tools of the program, **compares** the body with the mesh by `mesh_deviation`, and **corrects** what does not fit, or **says** what it cannot draw (free shapes stay with the importer and the simplification of the mesh). Every rounding it makes is in its answer, so that the person can check it.

## Steps

1. Regions and fits with their numbers in the panel and through the tools of the agent (`mesh_regions`, `mesh_measure`).
2. Distances and angles between regions; sections as sketches.
3. The map of deviations between a mesh and any body (`mesh_deviation`); the map of the thickness of the walls.
4. Drawing prismatic parts again (a plate with holes, a bracket), then parts of revolution.

**What is made (R4-2, `rolidium_mesh::measure`; only the tests call it):** the regions with their kind, sizes and scatter, distances and angles between them, the outline of a section as lines, arcs, circles and curves, and the distance of the mesh from a
body. On the meshes of a plate with rounded corners, a counterbore and a countersink (0.3 and 0.05 mm off the surface) the radius of every hole is right to 0.002 mm (0.01 mm with a noise of 0.002 mm), the other radii to 0.02 mm; the axes of two holes are 18 mm apart to 0.02 mm and the plate is
10 mm thick to 0.01 mm. A section through it is four lines and four arcs of 6 mm, and three circles. Balls and rings are found whole. The regions of a mesh with more noise wait for the first cause in [mesh-import.md](mesh-import.md). What is left: the panel, the
tools of the MCP, the maps, and drawing a part again.

## Checks

Meshes made from known bodies (a plate with holes, a stepped shaft, a cone, a ball) at several triangle sizes, with and without added noise: every fitted number against the number of the body, within the scatter that the fit reports. The redrawn body against the original: the volume and the largest deviation. Meshes of real prints from the folder of test meshes for the cases that should be refused as not simple.

## What it will not do

No freeform surfaces fitted to a scan (a face, a car body): those stay meshes. No guessing of design intent beyond the list above (patterns, symmetry and threads are not recognised in the first version). The sizes are the sizes of the mesh: a print that shrank is measured as it is.

## Sources

T. Varady, R. R. Martin, J. Cox, reverse engineering of geometric models: an introduction, Computer-Aided Design 29 (1997); G. Lukacs, R. Martin, D. Marshall, faithful least-squares fitting of spheres, cylinders, cones and tori for reliable segmentation, ECCV 1998; M. A. Fischler, R. C. Bolles, random sample consensus, Communications of the ACM 24 (1981); R. Schnabel, R. Wahl, R. Klein, efficient RANSAC for point-cloud shape detection, Computer Graphics Forum 26 (2007).

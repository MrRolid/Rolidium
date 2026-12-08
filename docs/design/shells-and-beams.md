# Shell and beam elements for thin-walled structures

**State:** a design, no code. First in line after 0.5.0-rc.2: before the natural frequencies and the linear buckling of D132, because those two are wanted most for exactly the thin structures that the solid elements cannot mesh.

## Why

The solver computes the three-dimensional elasticity on tetrahedra with ten nodes. A wall needs at least two such elements through its thickness before bending comes out right (the summary warns below that). The skin of a wing 0.8 mm thick over 600 mm, a sheet-metal bracket, a printed shell of two perimeters, a frame of tubes: at two elements through the wall they need millions of elements, and at an affordable size the result is too stiff and the stress is wrong. A shell element carries the wall with one layer of elements on its middle surface, a beam element carries a slender member with a line of elements; both have the thickness (the section) as a number, not as mesh.

## What the person does

1. Marks a body as **thin-walled** (or the program proposes it: the thickness measured by rays from the surface is below a tenth of the other sizes on most of the body) or as a **frame of members**.
2. Gets the **middle surface** with a thickness (or the axis lines with a section) shown on the body, and may correct the thickness of a region.
3. Sets holds and loads as today, on faces and edges of the body; they are carried over to the middle surface or the axis.
4. Reads the same summary: the stress on the outer and the inner side of the wall (membrane and bending apart), the movement, the safety; the map is drawn on the body, not on an abstract surface.

## Method

**The middle surface.** For a body made by the shell tool or by a skin with a wall (`loft_sections` with `wall`), the middle surface is known: the surface it was made from, moved by half the thickness. For any other body: pairs of faces that are a constant distance apart (two offsets of one surface) are found by measuring the thickness from sample points along the inward normal; each pair gives a patch of the middle surface with its thickness, and the patches are joined where the walls meet (a T joint: the web is extended to the middle surface of the flange). Where no pair is found the body is not thin there, and that region stays solid (see "the join" below).

**The shell element.** A flat triangle with three nodes and six unknowns at each (three movements, three rotations), made of two textbook parts: the membrane part with the drilling rotation of Allman, so that every node has all six unknowns and shells that meet at an angle join without a trick; and the bending part of the Reissner-Mindlin theory with the shear strains interpolated along the edges (the "mixed interpolation of tensorial components" of Bathe and Dvorkin, in its triangular form), which does not lock as the wall gets thin. The stress resultants (membrane forces, bending moments, shear forces) give the stress at the two sides of the wall. A quadratic element with six nodes is the second step, if the convergence on curved skins asks for it.

**The beam element.** The straight element with two nodes and six unknowns at each, of Timoshenko (with shear), with the section properties A, Iy, Iz, J and the shear areas. The section properties come from the section of the body with a plane square to the axis: the function that the verification suite uses (`Solid::section_inertia`) already gives area and second moments; the torsion constant of a general section is the solution of the Saint-Venant warping problem on the section (a small two-dimensional calculation with triangles), the closed formulas for a circle, a tube and a rectangle serve as its check. The axis of a member is the line of the centroids of its sections.

**The join of a shell, a beam and a solid.** One model may hold all three: a thick hub with thin spokes, a skin on solid ribs. At the border the nodes of the shell edge are tied to the solid face (or the beam end to the face it meets) by constraint equations that carry forces and moments: the movement of a point of the solid face equals the movement of the shell node plus its rotation times the offset through the thickness. They enter the system by elimination (the system stays positive definite and the direct solver that is there is used).

**The mesh.** The middle surface is meshed with triangles by the surface mesher that is linked already (it makes a surface mesh before the volume mesh; the volume step is simply left out); the size follows the curvature and the distance to edges as today.

**The check of settling** works as today: finer mesh, the difference of the last two, the places that are left out round a singular edge.

## Steps

1. Beam element, frames drawn as lines with a section from a table or from a body (the smallest step, useful for the frames of machines).
2. Shell element on a middle surface that is known (bodies made by the shell tool and by a skin with a wall).
3. The middle surface of any thin body, with the regions that stay solid, and the join.
4. Natural frequencies and linear buckling on all three kinds of elements (D132, step 2): for shells the geometric stiffness comes from the membrane forces.

## Checks (before any result is shown to a person)

Beam: the cases of the verification document for bars (bending, shear, torsion, the frame). Shell: the patch tests (constant membrane strain, constant bending); the roof under its own weight of Scordelis and Lo; the pinched cylinder with diaphragms; the hemisphere with four point loads; the twisted beam of MacNeal and Harder, each against the published value with the tolerance it allows and with the convergence shown over three meshes. A plate strip compared with the same strip in solid elements at four elements through the wall. All of them become cases of the verification suite (a new level for shells), with the class of each reference stated.

## What it will not do

No layered (composite) walls in the first version; no large deflections (the skin that buckles and carries on needs the nonlinear solver of D132, step 4); no contact between walls; one thickness per patch (a wall that tapers is stepped). A printed wall is taken as a full wall of the given thickness of one uniform material: the layers, the infill and the direction of printing are not modelled.

## Sources

K. J. Bathe, *Finite Element Procedures* (the shell elements with mixed interpolation, the beam); O. C. Zienkiewicz, R. L. Taylor, *The Finite Element Method*, vol. 2 (plates and shells); D. J. Allman, a compatible triangular element including vertex rotations for plane elasticity analysis, Computers and Structures 19 (1984); R. H. MacNeal, R. L. Harder, a proposed standard set of problems to test finite element accuracy, Finite Elements in Analysis and Design 1 (1985); S. P. Timoshenko, J. N. Goodier, *Theory of Elasticity* (torsion of a section).

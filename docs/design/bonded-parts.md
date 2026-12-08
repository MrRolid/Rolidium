# Parts joined firmly for the analysis, at the level of the mesh

**State:** a design, no code.

## Why

The strength analysis takes one body. An assembly is analysed today by merging its parts into one body first, and that is where it fails: parts that touch along freeform faces (ribs and spar caps inside the skin of a wing, tangent to it) have no clean line where the faces cross, and the merge of the geometry kernel gives no closed solid, or takes minutes and then fails. On the frame of a wing the merge of the caps and ribs with the skin failed twice, after 564 to 1 183 s. Since the walls of such bodies are single faces (D160) the same attempt fails in about 20 s instead, but it still fails: a rib made from the section of the inside of a skin and the skin itself are refused by the merge with every tolerance up to 0.25 mm, and a rib grown by the tolerance so that it overlaps the skin merges into a body whose volume is short of the rib (measured 2026-12-09; the result is rejected by the check of the volume). The kernel is the wrong place to join such parts. For the analysis they do not have to be one body: they have to move together where they touch.

## What the person does

Chooses several bodies for one analysis. The program finds the pairs that touch (the collision check does that already: the pairs with their distance), shows each contact area on the bodies, and takes every one as **bonded** (glued, welded) unless the person takes a pair out. A tolerance says how far apart two faces may be and still count as touching (default: a quarter of the element size). The result is one calculation: one map of the stress over all the bodies, the summary per body (each with its own material) and for the whole.

## Method

**Each body is meshed on its own**, with the mesher and the sizes of today. The meshes do not match at the contact: the nodes of one face do not lie on the nodes of the other.

**The tie.** For every pair, one face is the slave and one the master (the finer mesh is the slave). Every slave node within the tolerance of the master surface is projected onto the master triangle it lies over, and its movement is set equal to the movement of that point of the master, which is the interpolation of the six nodes of the triangle with the quadratic shape functions:

    u_slave = sum over the six master nodes of N_i(xi, eta) u_i

These are linear constraint equations between unknowns. They are removed from the system before it is solved (the slave unknowns are expressed by the master ones: K becomes T^T K T, where T holds the weights N_i), so the system stays symmetric and positive definite and the direct solver with its ordering is used as it is. No penalty number has to be chosen and no extra unknowns appear.

This node-to-surface tie is the simple one of the textbooks. It passes forces correctly on the whole, but the stress right at the interface is not smooth when the meshes differ much in size. The better tie couples the two faces in the weak sense, with the integrals of the shape functions over the overlapping pieces of the triangles (the mortar method); it passes the patch test (a constant stress crosses the interface unchanged). The plan is the simple tie first, with the patch test as a measured number in the summary, and the mortar integrals as the second step when that number is not good enough.

**Gaps and overlaps within the tolerance** are ignored: the nodes are tied where they are. A gap larger than the tolerance is not a contact; the pair is listed as "near but not joined", with the distance.

**The stress at the interface** is a place where the result is weaker (two meshes, a possible corner between the parts). It is treated like the edge of a support today: the stress within one element of the border of a contact area is reported apart and is not the number that the safety is taken from, unless the person asks.

**Materials.** Each body has its own; the tie does not care.

## Steps

1. Several bodies in one system with the node-to-surface tie; the summary per body; the patch test number.
2. The contact areas shown and edited in the panel and by the tools of the agent.
3. The mortar tie.
4. A join that carries only some directions (a sliding fit), from the same equations with the tangential part left free. Real contact (parts that may separate) is not this: it needs the nonlinear solver of D132.

## Checks

A bar cut in two and tied (matching and non-matching meshes) against the uncut bar: tension, bending, torsion, with the cases of the verification document. A plate glued on a plate (bending of the pair against the formula for the full thickness). The patch test: a block of two tied halves under uniform tension, the largest deviation of the stress from the uniform value at the interface. The skin with ribs that the kernel cannot merge, against the same model with matching geometry made as one body where that can be made.

## What it will not do

No separation, no sliding with friction, no bolts with preload, no glue layer with its own stiffness. The parts are joined as if they were one piece wherever they touch.

## Sources

O. C. Zienkiewicz, R. L. Taylor, *The Finite Element Method*, vol. 1 (constraints and their elimination); P. Wriggers, *Computational Contact Mechanics* (the node-to-surface and the mortar discretisation); B. I. Wohlmuth, a mortar finite element method using dual spaces for the Lagrange multiplier, SIAM Journal on Numerical Analysis 38 (2000).

# The places of high stress as bodies for a slicer

**State:** a design, no code.

## Why

A printed part is strongest where it is printed solid. Printing all of it solid costs time and material; printing it with a light infill makes it weak exactly where the load goes through. A slicer can print chosen regions differently (more perimeters, full infill) when it is given those regions as separate closed bodies that lie inside the part ("modifier" bodies). The analysis knows where the stress is high. Exporting those places as bodies closes the loop: analyse, export the part and its high-stress regions, slice with the regions set to solid.

## What the person does

After an analysis, *Export the places of high stress*: a threshold as a share of the largest believed stress (default 50 %) or by safety (every place where the safety against yield is below a number, default 4), a margin by which the regions are grown (default 2 mm, so that the solid region reaches a little past the stressed one), the smallest region worth exporting (by volume). The view shows the regions inside the X-rayed part before the file is written. The export writes the part and the regions with one origin, so that they fall into place in the slicer: one 3MF file with the part and each region as an object, or STL files beside the part (`part.stl`, `part-stress-1.stl`, ...).

## Method

**The field.** The stress that the summary believes: the smoothed von Mises stress at the nodes, without the singular places that are left out (the edge of a support, a sharp inner corner, a point force). Those places are added back as regions of their own with a fixed size (they are where a real part does see high stress, only the number is not to be believed), unless the person turns that off.

**The region.** The set of points where the stress is above the threshold is bounded by a level surface of the field and by the surface of the part. On the mesh of tetrahedra the level surface is found element by element (the marching tetrahedra of the textbooks on visualisation, on the tetrahedron split into its eight sub-tetrahedra so that the quadratic field is followed): every tetrahedron is entirely above, entirely below, or cut by a flat piece. The region's border is then the cut pieces plus the triangles of the part's surface whose nodes are above the threshold (cut along the level line where they cross it). The pieces share their vertices by construction, so the result is a closed triangle mesh without gaps.

**Growing by the margin and tidying.** The closed mesh is grown by the margin with the mesh offset that the program has (the distance field on a grid and its level surface), cut back to the inside of the part (the mesh boolean that is linked already, used for the conversion of meshes), and small pieces below the volume limit are dropped. Each connected piece becomes one body. Every exported body is checked: closed, no self-intersection, positive volume.

**What the slicer needs** is only that the regions are closed bodies in the coordinates of the part; they may reach the surface of the part or stay inside. The file says nothing about infill: the person sets that in the slicer. The export note (a small text file, and the comment field of the 3MF) lists the regions with their largest stress, their volume and the threshold.

## Steps

1. The regions by a share of the largest stress, shown in the view, exported as STL beside the part.
2. The threshold by safety, the margin, the 3MF with all objects.
3. The same from the command line (`analyze ... --export-stress`) and as a tool of the agent.

## Checks

A bar in bending: the regions above half of the largest stress are the two outer layers over the stressed length, with the thickness that the linear stress distribution gives (a quarter of the height each), within an element size. A plate with a hole in tension: the regions at the two sides of the hole, symmetric. Every exported mesh passes the mesh check of the program (closed, manifold). The export is opened again by the program's own STL and 3MF readers and compared with what was written.

## What it will not do

It does not choose the infill, the number of perimeters or the direction of printing, and it does not know that a printed part is weaker across its layers: the analysis takes the printed part as a full part of one uniform material, and the regions mark where that calculation sees the load, nothing more. The experimental warning of the analysis goes into the export note.

## Sources

W. E. Lorensen, H. E. Cline, marching cubes: a high resolution 3D surface construction algorithm, Computer Graphics 21 (1987), and its form on tetrahedra (A. Doi, A. Koide, an efficient method of triangulating equi-valued surfaces by using tetrahedral cells, IEICE Transactions E74 (1991)); O. C. Zienkiewicz, J. Z. Zhu, the superconvergent patch recovery, International Journal for Numerical Methods in Engineering 33 (1992) (the smoothed stress that the threshold is applied to).

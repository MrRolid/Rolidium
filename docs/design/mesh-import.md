# What the conversion of a mesh to a body can do today (R4-2)

The state of the conversion before the work on 0.5.1, measured on meshes of our own bodies, and what to mend first. The program is not changed by this step.

## How it was measured

`cargo test --release -p rolidium-doc --test mesh_import_study -- --ignored --nocapture` makes ten bodies (a plate with holes, a counterbore and a countersink; a box with every edge rounded; a stepped shaft with a cone and a cross hole; two
tubes that meet; a rod cut at a slant; an open case with walls of 2 mm; a ball; a ring; a spring; a threaded rod), makes meshes of them in three finenesses (0.3, 0.05 and 0.01 mm off the surface), spoils the middle one (noise of 0.002, 0.01 and 0.05 mm,
a triangle missing, six neighbouring triangles missing on a flat and on a round place, one triangle of twenty turned, every triangle by itself) and converts each with the accuracy of 0.02 mm; the clean meshes and those with a noise of 0.01 mm also with 0.1 mm, and a noise of 0.05 mm with 0.3 mm.
147 conversions were finished on a machine busy with other work; the last ones of the threaded rod and the free-form lump were not (the search takes over ten minutes there).

| Result | What it means | Number |
|---|---|---|
| whole | every face is found, about as many as the body has | 4 |
| nearly | round faces are found, some of them in pieces or as flat strips | 37 |
| triangles | much of the body, or all of it, is flat faces of triangles | 93 |
| refused | with a message that says why (a missing piece that is curved, more than 30 000 faces) | 13 |

Half of the conversions took under 2.6 s, the longest 235 s (a fine spring, refused at the end for its number of faces). No result was invalid. Nearly every vertex of a mesh lies within the accuracy asked for from the body made of it. **Five are not, and no
message says so:** 0.73 mm on the plate (accuracy 0.1), 0.37 mm on the coarse spring, 0.15 and 0.13 mm on the rounded box, 0.06 mm on the case (accuracy 0.02).

Of the meshes as they come from a CAD program, clean or with loose joints, turned triangles or one triangle missing (79), 33 are whole or nearly; of those with noise (54) 7; of those with a piece missing (14) one.

## The causes, by how many cases a cure would save

The cases are those that are triangles or refused today; a case is counted at the first cause that stops it. The causes were read from the log of the conversion for the case, the shaft, the plate and the joint, and are the same for the other runs of the same body; a cure may show the next cause behind it.

| | Cause | Cases | The cure |
|---|---|---|---|
| 1 | **Noise.** Triangles are put together into a flat face only when their normals differ by less than 2 degrees. A noise of 0.01 mm on triangles of 1 mm turns them by more, so nothing flat and nothing round is found | 47 | the angle has to follow the noise and the size of the triangles (the noise can be measured from the mesh); fits through many points instead of through facets. 2 steps, risk medium |
| 2 | **A surface without an edge.** A whole ball or a whole ring is recognised, but a face needs an outline to be made, so it falls back to triangles | 14 | a face over the whole surface, without an outline. Half a step, risk low |
| 3 | **Small rounds along rounds.** In the case the rounds of 1 mm at the bottom run round corners of 2 to 3 mm. The rings and cylinders are found, but in strips, the outlines of neighbouring strips cross and the kernel refuses the solid; its message
names no face, so the whole body falls back | 9 | find the strips of one surface again after the first fit and join them; ask the kernel which face is wrong and give up that one only. 1 to 2 steps, risk medium |
| 4 | **A countersink or a chamfer of one row of triangles.** Two circles lie on a ball as exactly as on a cone. The search finds half of the row as a piece of a ball and leaves the other half as triangles; the kernel refuses the solid or, worse, accepts it:
this is the 0.73 mm above. **Every drilled part with a countersink is hit** | 8 | prefer the cone when it goes further round, as the measurement of a mesh does now (`rolidium_mesh::measure`); compare the normals of the triangles with the surface. Half a step, risk low |
| 5 | **Where two cylinders meet** the edge is neither a line nor a circle nor an ellipse. It is made of arcs that lie up to 0.01 mm off, and on a coarse and on a fine mesh the outline of the face crosses itself | 7 | an edge made as the crossing of the two surfaces (the proposal of R3-6 for the freeform faces is the same work). 1 to 2 steps, risk medium |
| 6 | **Faces along a helix** (springs, threads) have no surface among the five kinds | 7 | none planned: a spring or a thread is measured and drawn again (the exact thread has the faces that would be found) |

A few cases were not looked into (the fine mesh of the rounded box, the coarse one of the slanted rod with 0.1 mm).

A missing piece whose rim is curved is refused on purpose: a surface would have to be invented. That is 11 of the 13 refusals; the message says where and how large it is.

The five silent differences come from the causes 1 (two), 4 and 6, and one is of the fine rounded box. Whatever is done first, **the result has to be compared with the mesh at the end** (`measure::deviation`, a fraction of a second) and a difference larger than the accuracy told.

## The order

1. The comparison at the end, the cone before the ball (4) and the surface without an edge (2): one step together, for 22 cases and for every part with a countersink.
2. The faces of the case (3) and the crossing of two surfaces (5): two to three steps, 16 cases.
3. The noise (1): two steps, 47 cases. It matters for scans; files from CAD programs have none.

# Cuts through threads (R3-3, the fix R3-4)

An analysis of the cuts a person makes through a thread built by the tools of the program: what passes, what is refused and with which message, and what
passes with a wrong volume. Then the cause, and two proposals of a fix. The code of the thread was not changed in this step. One fault was found on the way
and fixed, because it was not in the thread but in every boolean operation (below, "A fault found on the way").

Variant a) of the fix was made in R3-4; the study run again with it is at the end ("Variant a) made").

## How it was measured

The study is `crates/rolidium-doc/tests/thread_cuts.rs` (ignored by default; the commands are at the top of the file).

**The bodies.** Tubes with an outside and an inside thread, made as a person makes them in the window:

* the core and the bore: two circles pulled into a tube;
* the helix: a curve of the program;
* the profile: a polygon in a sketch on a plane through the axis, swept along the helix. The teeth of the outside thread are added to the core, and the grooves
  of the inside thread are cut into the bore.

The profiles reach a tenth of the pitch into the core or into the bore, as the advice of the sweep says (D176). The tubes:

| Tube | Outside thread | Inside thread | Length | Profiles |
|---|---|---|---|---|
| M16x2 / M8x1.25 | M16, pitch 2 | M8, pitch 1.25 | 20 | metric (a flat crest, 3/4 of the pitch wide at the base), a triangle of 60 degrees |
| M24x1.5 / M16x2 | M24, pitch 1.5 | M16, pitch 2 | 20 | metric, triangle |
| M12x1.75 / M5x0.8 | M12, pitch 1.75 | M5, pitch 0.8 | 15 | metric, triangle |
| G1 / G1/2 | G1, pitch 2.309 | G1/2, pitch 1.814 | 40 | the Whitworth profile of pipe threads (55 degrees) |
| M16x2 / M8x1.25 long | as above | as above | 80 | metric, triangle (four times the turns in the way of a cut) |

Every size was also made as a plain tube without a thread (the control), and with the profiles drawn with their base exactly on the core or on the bore
("flush"). The threaded tubes have 115 to 724 faces, are valid, and their largest tolerance is 8e-6 to 7e-5 mm. They took 4 to 18 s to build.

**The cuts.** Each tube gets 22 cuts from the plane of its top face, each on a fresh copy of the document, made by the document (`PullRegion` with `Cut`: the
checks and the other ways of the cut are those of the window):

* **On the axis, through the thread:** circles into the teeth of the inside thread and past its roots, through and a third of the length (the inside thread taken
  away on a length); rings through the teeth of the outside thread and below its roots; a groove in the wall between the threads; the top quarter cut off.
* **Off the axis:** a circle on the crests of the outside thread, on the roots of the inside thread (twice, 90 degrees apart), across the whole wall, and a circle
  0.5 mm off the axis over the whole tube.
* **A rectangle:** a slot 2 mm wide a quarter of the length deep and through (two halves), a flat on the outside thread.
* **On a face of the thread:** a circle of the radius of the bore (the crests of the inside thread) and of its roots, a ring from the core (the roots of the outside
  thread) and from its crests, a ring 0.1 mm inside the crests.
* **A cross hole** through both walls.

**The verdict.** What a cut removed (the difference of the volumes of the kernel) is compared with an independent count: points spread over the tool (about
100 000, stratified, in 8 sets for the scatter σ), tested against the triangles of the body before the cut (a mesh of 0.002 mm). The same points tested against
the bodies after the cut give what was left inside the tool (nothing should be). A cut is:

* **ok** when both differ by less than the largest of 4σ, 0.5 % of the tool, 0.05 mm³ and 2e-5 of the body (the integral of the kernel over a thread);
* **WRONG** otherwise, or when it leaves a body of no volume, or another number of bodies than it must (two halves of a slot through);
* **refused** with the message of the program.

The median difference of the cuts that passed is 0.05 % of what they removed. The largest relative differences are on the rings 0.1 mm inside sharp crests,
which take less than 5 mm³ (up to 16 % there, within 2.5σ of the count).

A cut that is not ok is made again with its radii 0.01 and 0.001 mm larger and smaller (the lines `ALT`).

## A fault found on the way

On the copy of the model of the author (a body with an inside thread, 230 faces) the same cut gave another result when other cuts had been tried before
it in the same document. A ring made alone five times gave the same body five times; in the order of the study, after a few refused cuts, it was refused
("turned inside out").

The cause: a boolean operation of OCCT makes the tolerances of the edges and vertices of its arguments as large as the intersection needs. It does so in the
shapes themselves, and the bodies of the document share them. After the first refused cut the body of the document had a vertex of tolerance 2.3 mm, after
others 18.6 mm, and it was no longer valid. Every later operation on it failed, and a save would have kept it. On a generic tube one failed cut raised the
largest tolerance 2.6 times.

Every boolean operation on bodies now works on copies (DECISIONS.md, R3-3). The tables below are made with the fix. The generic tubes gave the same verdicts
before and after it; their damage was small. On the model most of the failures were this fault.

## The results on the generic tubes

9 threaded tubes, 198 cuts:

| Kind of cut | Cases | ok | Refused correctly | Refused (failure) | WRONG (applied) |
|---|---|---|---|---|---|
| coaxial circle through the inside thread (through, a third) | 18 | 18 | | | |
| coaxial circle past the roots of the inside thread, through | 9 | 9 | | | |
| inside thread taken away on a length | 9 | 9 | | | |
| coaxial ring through the outside thread (crests turned down, 0.1 mm inside the crests) | 18 | 18 | | | |
| outside thread taken away on a length | 9 | 9 | | | |
| coaxial ring round the thread (a groove in the wall) | 9 | 9 | | | |
| circle round everything (the top quarter cut off) | 9 | 9 | | | |
| off-axis circle on the crests of the outside thread | 9 | 9 | | | |
| off-axis circle on the roots of the inside thread (two angles) | 18 | 17 | | 1: "not a closed solid (162 open edges)" | |
| off-axis circle across the wall, and 0.5 mm off the axis over the tube | 18 | 18 | | | |
| rectangle: a slot a quarter deep, a slot through (two halves), a flat | 27 | 27 | | | |
| coaxial circle or ring exactly on a face of the thread | 36 | 16 | 11: "There is nothing to remove here" | 5: "invalid solid" (3), "not a closed solid (60, 3 open edges)" (2) | 4: bodies of no volume |
| cross hole through both walls | 9 | 9 | | | |
| **all** | **198** | **177** | **11** | **6** | **4** |

* **Refused correctly.** A circle of the radius of the bore takes nothing (9), and a ring from the sharp crests of the small triangle and metric thread touches only an edge (2).
* **The failures** are all cuts whose tool lies exactly on a face of the thread:
  * the circle of the radius of the roots of the inside thread (5 of 9);
  * one off-axis circle on those roots, at 90 degrees from where the pieces of the helix meet (M12x1.75 / M5x0.8, triangle).
* **Moved off the face, they pass.** The same tool 0.001 or 0.01 mm larger or smaller passes in all 6 failures with the right volume, in all four directions.
* **WRONG.** A ring from the flat crests of the outside thread outwards should remove nothing. Four times the kernel cut the tube into 2 to 16 bodies, all
  but one of no volume. It was applied, and the program said nothing (M16x2 and M24x1.5 metric, both long tubes). The same ring 0.001 mm inside the crests passes;
  0.001 mm outside, "nothing to remove".
* **No cut through the thread passed with a wrong volume** (the 177 that passed are within the count).
* **The controls** (the same tubes without a thread, 66 cuts) pass, or are refused because the tool misses the tube ("nothing to remove", 15).
* **Flush profiles.** A thread whose profile has its base exactly on the core or on the bore is not made at all, in all six cases tried:
  * the inside thread: "nothing to remove" (M16x2), or "not a closed solid" with 294 and 382 open edges (M24x1.5);
  * the outside thread: "turned inside out" (M12x1.75).
* **The time.** 9 of 10 cuts take under 11 s (0.8 s the fastest). The tools on a face of the thread take longest, up to 39 s on the long tube and on the pipe thread.

## The results on the copy of the model of the author

The model has an inside thread over its whole height, and the outside wall is made of pieces of cylinders whose axes are a hundredth of a millimetre apart (R3-2).
The same 22 cuts at the radii of its thread, with the fix of the copies, and before it in the order of the study (the body damaged from the first refused cut on):

| Cut | Before the fix (in order) | With the fix |
|---|---|---|
| circle into the teeth, through and a third deep | ok, ok | ok, ok |
| circle past the roots, through; the thread taken away on a length | ok, ok | ok, ok |
| a groove in the wall; the top quarter off; off-axis circle on the outside wall | ok | ok |
| off-axis circle on the roots of the inside thread (two angles) | refused: "not a closed solid (23 open edges)", "no body although the bodies do not cover each other" | refused: "not a closed solid" (23 and 6 open edges); 0.001 and 0.01 mm larger or smaller: ok |
| off-axis circle across the wall, through | **WRONG, applied**: 72 mm³ more removed, 68 mm³ left in the tool | ok |
| a slot a quarter deep | **WRONG, applied**: removed 105 of 1076 mm³, 1890 mm³ left in the tool | ok |
| a slot through (two halves) | refused: "not a closed solid (7 open edges)" | ok |
| a flat on the outside wall | refused: "invalid solid", the repair offered | ok |
| circle of the radius of the bore (on the crests of the thread) | refused: "would leave nothing of the body" | ok (12.6 s) |
| circle of the radius of the roots of the inside thread | refused: "turned inside out" | refused: "a face that cuts through itself"; 0.001 and 0.01 mm off: ok |
| rings from the outside wall outwards (three kinds, the same tool) | ok, refused, refused | ok, ok, ok (four lugs cut off; 3.8 mm³ of the wall that is 0.01 mm off stays in the tool) |
| ring 0.1 mm inside the outside wall | refused: "invalid solid" | refused: "invalid solid" (also 0.001 and 0.01 mm off) |
| circle 0.5 mm off the axis over the whole body | refused: "invalid solid" | refused: "invalid solid"; 0.01 mm larger: **WRONG** (332 mm³ left in the tool) |
| the circle of the own sketch of the model and the ring between it and the bore, through and 63 mm deep | | ok, the volumes of the count |

* **With the fix.** The cuts through the thread fail only where the tool lies exactly on the radius of its roots, and they pass 0.001 mm off it. This is the
  same as on the generic tubes.
* **The outside wall.** Two cuts touch the wall whose pieces are a hundredth of a millimetre apart, and they still fail: the ring 0.1 mm inside it and the circle
  0.5 mm off the axis, which reaches that wall. They are the faces of R3-2, not the thread. Repair faces helps neither (it is tried before it is offered).
* **R3-2.** It found the cuts by the own sketch of the model failing. On a fresh copy of the file they pass with the right volumes, also in dev.429. They failed after
  other cuts had damaged the body.
* **Not tested.** The cross hole of the study missed the material of the model at its place (refused "nothing to remove" in 0.1 s), so it was not counted.

## Compared with the helix matrix

`crates/rolidium-kernel/tests/helix_matrix.rs` combines a helix body with a cylinder in every way (merge, cut, intersect) and asks for the same volume of the common
part from all three. Before this step it passed 723 of 1056 cases (rc.1: 813, the cause in the roadmap):

* **Threads** (a trapezoid on the cylinder): 490 of 528 pass. The 38 failures are all on a cone of 4 degrees with the cylinder shorter than the thread, and the
  merge is refused as "would split the body into several pieces".
* **Springs** (a circle): 233 of 528 pass. 295 failures: the common part about 0.5 % below the merge and the cut, and a few refused.

With the fix of the copies the matrix is the same: 723 of 1056, the same 38 trapezoid and 295 spring failures (the matrix makes every case from fresh bodies, so the damage of a refused operation did not reach it).

The matrix does not have the cases that fail in this study: a tool lying exactly on a crest or a root, a thread whose profile is flush with the surface. Both
belong in it when either fix is made.

## The cause

How a thread is made today:

* **The helix** is a line on a cylindrical (or conical) surface, cut into edges of at most half a turn (D30), each with a 3D curve approximated from it.
* **The profile** is swept along the helix by a general pipe shell (`BRepOffsetAPI_MakePipeShell` with a fixed direction to the axis). Every segment of the
  profile becomes a B-spline face approximated to the kernel tolerance. That includes the flat crest of a metric tooth and the segments parallel to the axis,
  whose faces should lie exactly on a cylinder.
* **The tooth** is added to the core, or the groove cut into the bore, by a general boolean operation.

So the crests and roots of a thread are B-spline strips that lie on the cylinder of the crest or the root only within the approximation (about 1e-5 to 1e-4 mm).
A tool whose cylinder is exactly that radius coincides with them within the tolerance of the kernel without being the same surface. The boolean operation then
has to intersect two almost coincident surfaces along a whole helix. That is the case OCCT handles worst:

* an invalid body, a body inside out, open edges;
* strips of no volume cut off (the ring from the crests);
* long calculations (19 to 61 s).

The same happens when the profile is drawn with its base on the core or the bore: its faces meet the cylinder of the body tangentially along a helix, and the
thread is not made at all. A tool a thousandth of a millimetre off the face does not coincide with it, and every such case passed.

The tolerances limited (the attempt of the ALT lines) do not help: the body is not valid with tolerances of 0.001 mm.

## Proposal of a fix

### a) The smallest fix for rc.3

The construction stays approximate. The cuts that a person makes pass, and a wrong result is not applied:

1. **Bodies of no volume.** A cut whose result has bodies of no volume (under 1e-6 of the body) drops them. When it removed nothing it is refused as "nothing to
   remove". This is the only silent wrong result left after the fix of the copies. *A part of a step.*
2. **A tool on a face of a thread.** When a cut, a merge or a pull of a body with faces along a helix fails, it is tried again with the tool 0.001 mm larger. If
   that fails or gives another number of bodies, 0.001 mm smaller. The checks of every cut stay, and the volume of the result must agree with the cut it stands
   for (what the 0.001 mm takes is known: the area of the tool times 0.001). The status line says it ("made 0.001 mm off the face of the thread"). In the study
   this passes all 6 failures of the generic tubes and the 3 of the thread of the model, each on its first try. *Half a step with tests.*
3. **A profile flush with the surface.** The sweep refuses it with the advice to let the profile reach into the body by a tenth of the pitch. Today it gets the
   general advice of a body with a helix ("change a size a little so that faces do not lie on each other"), which does not say which size. *A part of a step.*
4. **Tests.** The failing cases of this study as tests: the circle on the roots, the ring on the crests, the off-axis circle on the roots, a flush profile.
   *A part of a step.*

**Together 1 step** (made in R3-4, below).

* **Files:** nothing changes in them; old threads get the same help as new ones.
* **The helix matrix:** unchanged, because it combines bodies by the kernel and not by the cut of the document. Item 2 could be added to the merge of the kernel too,
  but it would not touch the 38 trapezoid failures (a merge that splits) or the springs.

### b) The exact helix ("Exact helix" in docs/ROADMAP.md)

A thread whose faces are exact where they can be:

* **Crests and roots:** pieces of the real cylinder (or cone), bounded by helical edges whose curves on that surface are exact lines (`Geom2d_Line`). This is
  how the helix itself is made today.
* **Flanks:** a segment of the profile in a plane through the axis, swept along the helix, is a ruled helicoidal surface. OCCT has no class for it, so it stays a
  B-spline surface. It is built as a ruled surface between its two helical edges, so it shares them exactly with the crest and the root.
* **Assembled** into a closed solid directly (sewn), not by a pipe shell, then added to the core or cut into the bore as today.

A tool on the radius of a crest or a root then lies on the same surface as the face of the thread. The kernel recognises such faces as one domain, as it does with
the plain tube.

* **Profiles.** The profiles of a thread are polygons: metric, trapezoid, triangle, Whitworth with a flat crest. A rounded crest (the real Whitworth and the round
  thread) keeps the arc as a B-spline face.
* **Springs.** A circle swept along a helix has no exact surface ("torus-like" in the roadmap is not exact: a pipe round a helix is not a torus) and stays as it is.
* **Work** (in steps: one step is one session of the agent that develops the program, so far 3 to 6 hours, R3-4): the construction and its checks 1 to 2 steps, the
  tests and the matrix extended by the cases of this study half a step, the other functions that meet the new faces 1 step. **3 to 4 steps**, with the risk below. The Thread tool of the roadmap (the window, the standard sizes) is a new function, not for rc.3, and comes on top.
* **The other functions that meet the new faces:**
  * near faces and thin parts must ignore many faces on one cylinder (today they do: a distance of zero is not "near");
  * the recognition of holes must not take the strips of crests for a hole;
  * the map of the wall thickness;
  * the preparation of the surface for the mesher.

**Files:** a file stores the faces of its bodies (B-rep), and a sweep is not kept as a history to be made again. So old files open unchanged, with their old
approximate threads, and keep failing where they fail today. Only a thread made after the change is exact. A person who wants the exact thread in an old model
takes the old one away by a cut on a length (that passes, see the tables) and makes it again. Opening old files carries no risk; the risk is in the functions
above, which meet a new kind of face.

**The helix matrix:**

* **Trapezoid rows:** they pass already, except the 38 on a cone that is shorter than the thread (a merge that splits, not a fault of the faces). Few would change.
* **The cases of this study:** the gain is there, once they are added to the matrix.
* **Springs:** no change, because they stay a general sweep.

### Recommendation

a) for rc.3. It is small, it covers every failure of the study that a person meets with a tool on a face of the thread, and it touches neither the thread nor the
files. b) after rc.3, when a new kind of face can be tested across all functions: it is the first item of 0.5.1 in docs/ROADMAP.md (decided in R3-4).

## Variant a) made (R3-4)

What was made is in DECISIONS.md (R3-4); in short:

* **Bodies of no volume** (under 0.001 mm³ or under a millionth of the body) that a cut or a cut by a merge leaves are dropped. When one piece is left and the tool
  shares no volume with the body, the cut is refused: "There is nothing to remove here: the shape only touches the body (the calculation left only pieces of no
  volume, which were dropped), so nothing was changed".
* **A tool on a face of a thread.** A pull of a sketch region that fails in the calculation while a piece of the border of its region lies on the radius of a crest
  or a root of a thread (a circle on the axis), or touches it (a circle off the axis that reaches it, a line), within 0.0002 mm, is made again with the region
  0.001 mm larger, then 0.001 mm smaller. The thread is found round the main axes through the middle of the body and through the axes of its round faces, so a
  threaded hole off the middle of a plate counts too. The result passes every check of a cut. The status line says, as information: "The tool lay on the radius of a crest or a
  root of the thread of 'Tube' (2.500 mm), where the calculation fails, so it was made larger by 0.001 mm".
* **A flush profile** of a sweep along a helix gets the advice of what to change (the base past the face towards the axis by a tenth of the pitch; 0.001 mm is
  enough) instead of the error of the calculation.

**The generic tubes again** (9 threaded tubes, 198 cuts; the same tubes, cuts and verdicts as above):

| Kind of cut | Cases | ok | ok, the tool moved | Refused correctly | Refused (failure) | WRONG (applied) |
|---|---|---|---|---|---|---|
| coaxial circle through the inside thread (through, a third) | 18 | 18 | | | | |
| coaxial circle past the roots of the inside thread, through | 9 | 9 | | | | |
| inside thread taken away on a length | 9 | 9 | | | | |
| coaxial ring through the outside thread (crests turned down, 0.1 mm inside the crests) | 18 | 18 | | | | |
| outside thread taken away on a length | 9 | 9 | | | | |
| coaxial ring round the thread (a groove in the wall) | 9 | 9 | | | | |
| circle round everything (the top quarter cut off) | 9 | 9 | | | | |
| off-axis circle on the crests of the outside thread | 9 | 9 | | | | |
| off-axis circle on the roots of the inside thread (two angles) | 18 | 17 | 1 | | | |
| off-axis circle across the wall, and 0.5 mm off the axis over the tube | 18 | 18 | | | | |
| rectangle: a slot a quarter deep, a slot through (two halves), a flat | 27 | 27 | | | | |
| coaxial circle or ring exactly on a face of the thread | 36 | 16 | 5 | 15 | | |
| cross hole through both walls | 9 | 9 | | | | |
| **all** | **198** | **177** | **6** | **15** | **0** | **0** |

* **The tool moved (6).** The circle on the roots of the inside thread (5: M24x1.5 / M16x2 metric and triangle, M12x1.75 / M5x0.8 metric, the pipe thread, the
  long metric tube) and the circle off the axis that touches the bore of the sharp M5x0.8 thread. All made with the tool 0.001 mm larger at the first try, with the
  volume of the count (within 0.4 % of what they removed). Before R3-4 they failed: "an invalid solid", "not a closed solid".
* **Refused correctly (15).** The 9 circles of the radius of the bore and the 2 rings from the sharp crests, as before ("nothing to remove": they take nothing), and
  the 4 rings from the flat crests outwards (M16x2 and M24x1.5 metric, the long metric and triangle tubes), which were applied before with 1 to 15 bodies of no volume
  and are now refused with the text of the dropped pieces. The tube stays as it was.
* **The controls** (66 cuts of the tubes without a thread): as before, every one passes or is refused because it misses the tube.
* **Flush profiles** (6 builds): each refused with the advice ("The profile lies with its base exactly on the round face of 'Tube' (3.323 mm from the axis) ...");
  each made when its base is drawn 0.001 mm past the face, with the volume of the thread whose profile reaches a tenth of the pitch into the body (2528.393 and
  2528.393 mm³ for M16x2 / M8x1.25 metric, 4858.626 and 4858.627 mm³ for the triangle of M24x1.5 / M16x2).
* **The time.** A cut made with the tool moved takes the failed cut and the moved one: 3 to 6 s on the short tubes, 26 s on the long one, 57 s on the pipe thread.
  The refusal of a ring on the flat crests took 14 to 104 s in this run (the long tubes); the volume the tool shares with the body is now asked only when what is
  left differs from the body by more than a body of no volume, which brought the long metric tube from 85 to 44 s (measured once).

**The copy of the model of the author** (`cuts_of_a_file`, with 8 GB of memory at most): the three cuts through its thread that failed in R3-3 (the circle of the
radius of the roots, the circle off the axis on the roots at two angles) are made with the tool 0.001 mm larger, with the volume of the count. Still refused, as in
R3-3: the ring 0.1 mm inside the outside wall and the circle 0.5 mm off the axis that reaches that wall ("an invalid solid"); the wall is made of pieces a hundredth
of a millimetre apart (R3-2), which is not the thread, and the moved tool does not touch it. The other 16 cuts pass as before; the cross hole misses the material.

## Variant b) made and tested, not used by the program yet (R4-2)

`Solid::exact_thread(helix, profile)` makes a tooth (or a groove as a body to cut with) from a polygon of radii and heights and carries it round the axis. Nothing in the window, the command line or the MCP calls it; the tests are in
`crates/rolidium-kernel/tests/exact_thread.rs`.

**How it is made.** An edge of the profile parallel to the axis gives real cylinders, one that runs along the cone of the helix real cones, any other edge a ruled B-spline surface between two helices. The edges along the helix are B-splines of the
degree 14 for each half turn (6e-9 of the radius off the true helix, less than 1e-7 mm on a thread of 30 mm), with a straight line as their curve on the cylinder or cone; the two neighbouring faces share them. The faces are put together into a closed body directly, with nothing to sew. A tooth of `n` turns has
two times `n` faces for every edge of the profile, and two ends. Every piece has a surface object of its own: with one object for all, the curve on the surface of a whole turn was written over by the next one, and the faces were inside out.

**What was measured** (a tooth of the pitch 3 on a rod of the radius 8, crests at 9.5):

* the volume of the tooth is that of the formula (Guldin) to one part in a million;
* a tooth whose base lies *exactly* on the core joins it, outside and inside a tube, right and left handed, on a cone, and with the ends cut off flat. The thread of today has to reach 0.03 mm or more into the core for it;
* drills and rods on the radius of the crests and of the roots are cut without moving the tool, a ring that stands on the roots too, and the thread taken off on its roots leaves the plain core.

| | 2 turns | 5 turns | 12 turns |
|---|---|---|---|
| faces of the rod, exact / today | 17 / 19 | 35 / 40 | 77 / 89 |
| time to make it, exact / today | 0.14 / 0.25 s | 0.25 / 0.41 s | 0.54 / 0.93 s |
| 27 cuts with rods of nine radii in three places, exact / today | 27 / 27 | 27 / 27 | 27 / 27 |

The thread of today passes these cuts too, but at 12 turns the ones on the crests take 5 to 10 s, and a rod on the crests leaves a common part larger than the body by 0.002 mm³.

**The helix matrix with both threads** (`ROLIDIUM_MATRIX_THREAD=exact` or `=today`; a thread combined with a plain cylinder, 528 cases):

| | exact | today |
|---|---|---|
| straight threads (264) | 264 | 264 |
| threads on a cone of 4 degrees with a plain cylinder (264) | 160 | 226 |

**On a cone the exact thread is worse.** 50 merges are refused because the ends of the tooth stand free of the cylinder, as with 38 of today; in 54 cases, most of them left-handed, the common part comes out as an invalid solid where the crest or the root leaves
the cylinder at a very small angle. The cause was not looked for. A cone thread on a core with the same cone, as a pipe thread is, joins (the tests; cuts were not tried), but until those cases are understood a thread on a cone has to stay with the way of today.

**What is left before the program uses it:**

* the sweep of a polygon along a helix has to choose it by itself (a closed polygon in a plane through the axis, a helix with a constant pitch and no cone) and fall back to the pipe for the rest: half a step;
* the 54 cases on a cone above: half a step to find the cause;
* a profile with an arc (a rounded crest) is not taken; the arc would be a B-spline face of the same kind as a flank;
* the functions that meet the new faces, listed under b) above, were not tried: near faces, the recognition of holes (a strip of a crest is a piece of a cylinder), the map of the wall, the mesher, and the pull of a cylinder that is a crest: 1 step, the largest risk;
* files: a body is stored with its faces, so old files keep the old thread;
* **springs stay as they are.** A round wire has no exact surface.

## R3-5

* **The help of R3-4 reaches further.** The tool moved by 0.001 mm is used also for the pull of a flat face whose outline lies on the radius of a crest or a root,
  for a cut by Combine whose tool lies so (only those tools are grown), and for several regions or faces pulled at once (only the items on a thread are moved);
  before, only a single region was (DECISIONS.md, R3-5).
* **The study again** with the code of R3-5: the same 198 cuts through threads give 177 ok, 6 ok with the tool moved, 15 refused correctly (11 "the shape does not
  overlap any body", 4 "the shape only touches the body"), none fails and none is wrong; the 66 controls and the 6 flush profiles as above.
* **The copy of the model of the author:** the cuts that fail near its outside wall are not caused by a wall of pieces a hundredth of a millimetre apart, as written
  above. Repair faces puts those pieces on one surface. Without the repair two cuts fail, at the freeform faces next to the wall, whose edges lie 0.01 to 0.04 mm off
  the faces. After the repair five fail: the moved pieces of the wall leave edges of 0.01 mm with their neighbours of another kind, and three rings through the wall
  cross them (likely the cause; the edges are reproduced on a generic body, the failure is not). Both are in the roadmap of rc.3; the thread is not the cause.

## R3-6

* **The sides of the prism of a sketch are right-handed** (DECISIONS.md, R3-6: a region on the round wall of a turned body was refused as turned inside out).
  The kernel cuts the same threads with the other hand of the tool, and the study was made again.
* **The study again** with the code of R3-6: of the same 198 cuts through threads 175 pass, 5 pass with the tool moved, 18 are refused correctly, none fails and
  none is wrong; the 66 controls (51 pass, 15 miss the tube) and the 6 flush profiles as above. The differences from R3-5:
  * the rings from the sharp crests of the triangle threads (M16x2 / M8x1.25, M24x1.5 / M16x2) and of the pipe thread outwards were applied before with 0.006,
    0.007 and 0.026 mm3 taken, while the count of points inside the tool gives 0.000 and the volume the tool shares with the body is below 0.001 mm3 (they
    only touch the crests); now they are refused: "There is nothing to remove here: the shape only touches the body (it shares no volume with it), so nothing
    was changed". The ring from the flat crests of the metric threads gets the same text (the calculation leaves the tube in one piece with its faces split
    instead of pieces of no volume); the long triangle tube still gets the text of the dropped pieces;
  * the circle on the roots of the long metric tube passes without the tool moved (712.468 mm3, the count 712.6), so 5 instead of 6 are moved;
  * the circle 0.5 mm off the axis of the tube M12x1.75 / M5x0.8 metric, a third of its length, came back from the kernel as the tube whole and was refused as
    "the shape does not overlap any body" in the first run of this step; a pull of regions refused so while points of its tool lie in a body is made again
    with the seams of its circles turned, and it passes (344.753 mm3, the count 344.772 +- 0.379); the same circle as a body cut by Combine was applied with
    nothing removed and is now made again with the tool turned by half a turn about its axis (tests).
* **The copy of the model of the author:** see the roadmap of rc.3 and DECISIONS.md, R3-6 (the cuts near the outer wall, measured again).

## What to click through

* **R3-4, the window, the inside thread.** A tube with a thread made in the window (or the fixture of the window test t190), then a circle exactly on the radius of the
  roots of the inside thread on the top, pulled through with Remove. It is made; the status line says "The tool lay on the radius of a crest or a root of the thread
  ... so it was made larger by 0.001 mm" (not red); one Undo brings the tube back.
* **R3-4, the ring on the crests.** A ring from the flat crests of a metric outside thread outwards, pulled through: "There is nothing to remove here: the shape only
  touches the body (it shares no volume with it), so nothing was changed" (R3-6; before: "... the calculation left only pieces of no volume, which were
  dropped ..."); the list of bodies keeps one body.
* **R3-4, a flush profile.** The profile of a thread drawn with its base exactly on the core (or the bore), swept along the helix: the status line says which face
  and what to change; the same profile drawn 0.001 mm (or a tenth of the pitch) past the face makes the thread.
* On the model: try a few cuts that are refused, then one that passes. Before R3-3 the later cuts failed too, and the body was no longer valid. Now the body
  stays as it was after any number of refused cuts.
* On the model: the circle and the ring of its own sketch, through and 63 mm deep, and the slot across the thread: they pass with the volumes they should have.
  A circle exactly on the radius of the roots of its thread is made with the tool 0.001 mm larger.

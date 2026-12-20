# Changelog

All notable changes to Rolidium are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
version numbers follow [Semantic Versioning](https://semver.org/) (before 1.0, a minor version may break things). From 0.2.0 on, releases are numbered in small steps: 0.2.1, 0.2.2 and so on. A build that is not exactly a tagged release says `-dev.<N>` (`0.2.1-dev.57`, N = the number of commits), and the check for a new version counts `0.2.1-dev.57` as lower than `0.2.1` and as lower than `0.2.1-dev.58`.

Versions 0.0.0 to 0.1.13 were internal development versions and were not published; they are summarised so that the history of the
features is visible. 0.2.0 is the first public release.

## [Unreleased] - 0.5.0-rc.3 (fixes only)

- **No defunct processes:** the window and the MCP server collect the end of every process they start (the mesher of a cancelled or refused calculation, a window started by the bridge, a folder opened from the diagnosis); a mesher still running when the program ends is ended and collected. A cancel of a call of the agent no longer leaves the next calculations cancelled at once (R3-1).
- **New bodies are named in the language of the program** (a cylinder is "Zylinder" in German); names in files stay as they are.
- **Numbers of the analysis in the language:** the memory, the first mesh, the refusals, the scale and the list of the meshes have the decimal comma in Czech, German, Spanish and French; the PDF report keeps the decimal point.
- **The list of the meshes** says at how many places a finer mesh is finer; `rolidium analyze` prints the line of the first mesh like the window and the MCP.
- **Window tests:** the name of an axis seen end-on is not drawn (it lay on a field of a distance, t77); t134 waits for an analysis that goes on as a job.
- **Cuts from the plane of a face:** a cut that fails as an invalid or inside-out body is calculated again by the checked ways of a merge, and a cut whose result lost more than its tool holds is refused instead of applied (a body lost most of its volume to such a result) (R3-2).
- **Repair faces** (the menu of a body, `repair_faces` of the MCP): faces of the same kind that nearly coincide (within 0.02 mm, adjustable) are put on one surface; a pull, a cut or a merge that fails on them and would pass after the repair offers it in the status line (R3-2).
- **Delete also ...** after a cut deletes every body that lay wholly inside it, in the step of the cut (tests of three bodies, R3-2).
- **A refused cut no longer damages the body:** a boolean operation made the tolerances of the edges and vertices of the bodies it was given larger in place, so a cut that failed could leave the body invalid (on a model with a thread a vertex 18 mm "wide"), every later cut of it failed, and a save kept it. The operations work on copies (R3-3).
- **A thin part after a cut:** a pull, cut or merge that leaves a part thinner than 0.02 mm between faces that nearly coincide says so in the status line, and offers "Repair faces and repeat" when that removes it (one Undo takes back both; `repair` in a script and the MCP) (R3-3).
- **Cuts through threads:** an analysis of the cuts a person makes through threads made by the program, with the cause of the failures and two proposals of a fix, in docs/design/thread-cuts.md (R3-3).
- **Cuts through threads, variant a) (R3-4):** a cut that leaves bodies of no volume drops them, and when it then removed nothing it is refused as "nothing to remove" and the document stays as it was (they were applied before: a ring on the flat crests of a thread left up to 15 such bodies). A pull of a sketch region that fails with its tool lying on the radius of a crest or a root of a thread is made with the tool 0.001 mm larger (or smaller), checked as every cut, and the status line says by how much and why. A sweep along a helix whose profile lies exactly on the surface of the body says what to change (draw it past the face; 0.001 mm is enough) instead of a general error. The study of the cuts through threads again: 183 of 198 pass with the right volume (6 with the tool moved), 15 are refused correctly, none fails, none is wrong (docs/design/thread-cuts.md).
- **Estimates in steps:** the estimates of work in the roadmap and the designs are written in steps of the agent that develops the program (one session, so far 3 to 6 hours), with the risk, not in days.
- **A round of tests of Pull and of cuts in the window (R3-5):** 69 runs of nine generic scenarios driven by the mouse and the keyboard in the Czech window, each checked by a formula, the triangles of the view, the bodies, one Undo and what the window leaves (`scripts/pull_round/`). Fixed by it: a ring added on the end of a turned tube was refused as "a body turned inside out" (a region that is a whole face is now made as the pull of that face), new sketches are named in the language of the window, and the hint of the status bar no longer runs under the field of the grid.
- **The help for tools on a thread (R3-5):** the tool moved by 0.001 mm when it lies on a crest or a root of a thread now also helps the pull of a flat face, the pull of several regions or faces at once and a cut by Combine.
- **Repair faces (R3-5):** the edges between a moved and an unmoved piece of a repaired wall keep their curves (they got a tolerance of 0.01 mm).
- **Known:** the helix matrix passes fewer cases than in rc.1; the cause is written in the roadmap (the check of a freeform volume by its triangles, D162). The exact helix of a thread (variant b) is planned for 0.5.1.

## [0.5.0-rc.1] - release candidate (2026-12-07)

The release candidate of 0.5.0, to be tried before the release. It contains everything since 0.4.1, including 0.4.2, which was tagged and not published; the notes of the release are `dist/release-notes-0.5.0-rc.1.md`. The numbers of a candidate: `0.5.0-rc.1` is higher than the builds that led to it and lower than `0.5.0` (the `.deb` is `0.5.0~rc.1`), D146.

### Strength analysis: the conditions of the release (D142 to D145)
- **A face of a setup is found again** (the false message "the face is no longer on the body" with 36 connected faces of a wing, the body unchanged): the reference of a face is the middle of the largest triangle of the face and the facing is read back within 45 degrees; every face of every example and all 328 faces of the model of the tunnel are found again (`face_references.rs`).
- **The forecast covers the whole calculation** (the elements of the first mesh counted from the surface and the thickness of the walls: within 1.17 times on the examples and on the model of the tunnel, the finest mesh and the time of all the meshes, the memory); the first mesh must fit or the calculation is refused, the finer rounds stop where the memory is used up. It is worked out on a thread of its own, and the extent of the body from a coarse mesh (a click on a face and the panel no longer wait for the kernel).
- **Reading does not write:** `rolidium-cli exec ... --file` only opens the file; `--save` writes it.
- **Every result carries the warning** *Experimental feature. The result is a rough guide and does not replace the judgment of an expert...* (the panel, the picture of the view, the text of `analyze`, the MCP, the pictures, the documents, all the languages).
- **The result says two things apart:** the accuracy of the calculation (settled, not settled, not checked) and the verdict about the part by the stress that can be believed (elastic range, yield strength exceeded, ultimate strength exceeded), with the multiples of the load and the forces at which the part yields and breaks, and the note that above the yield strength the calculation is linear.
- **Units:** a force in N, kN or MN and a pressure in Pa, kPa or MPa in the window and in the MCP (`force_unit`, `pressure_unit`); the field of the force is wide enough for nine digits; the material is shown with its full name and its values; the panel lists every mesh, why the rounds ended and where the time went; "Select connected faces" takes the same side only (`same_side`); the arrows of a load on many faces are few and spread, with cone heads; a merge of many bodies that is refused names the pairs that have a gap and how big; the largest stress that can be believed says when it lies at the edge of the zone that is left out.
- The documents of the verification (`docs/verification/RLD-VER-001-en.md`, `VERIFICATION_TESTS.md`) are in the repository as they came; the automatic suite by them is for the next version.

## [0.5.0-rc.2] - release candidate (2026-12-13)

The second release candidate of 0.5.0; the notes of the release are `dist/release-notes-0.5.0-rc.2.md`. The plan after it is in [docs/ROADMAP.md](docs/ROADMAP.md): rc.3 takes fixes only, 0.5.1 is the import of meshes, 0.5.3 the look of the view (D180).

### The guard of the memory of the analysis; the safety across the layers decides (D181)
- **A calculation starts when it fits:** the estimate with 15 % added and 1 GB left to the system must fit in the free memory (what the system can give without the swap: `MemAvailable` and the limit of the control group on Linux, the available physical memory on Windows), instead of half of the free memory, which refused calculations that fitted with gigabytes to spare. Only the first mesh decides; the panel has one line "Memory: needs about X, Y free".
- **The rounds of the check** judge every finer round before it is made; one that does not fit ends the rounds with the memory it needs and the memory free, and the result stays (with no finer mesh made it is "not checked").
- **Calculate anyway:** a first mesh that does not fit in the free memory but is below the physical memory can be started with a warning (the panel, the MCP parameter `anyway`); above the physical memory it is not offered.
- **The size offered** after the meshing comes from the real nodes, before the meshing it leaves room for 1.4 times the nodes of the estimate; the estimate no longer jumps down where narrow faces cross the size of the elements and errs high on bodies with faces narrower than the elements.
- **The status line** says that the calculation did not run and why instead of "Calculating ...".
- **A printed part whose joints between the layers are weaker:** the mark in the view, the loads at yield and at break (the break from the strength of the joints), the static test and its reserve factor and the verdict follow the lower safety and say that it is the one across the layers, in the window, the summary, the report, the command line and the MCP.

### The surface for the mesher, the memory, truthful refusals (D179)
- **A body with a thread is meshed:** a surface with triangles far smaller than the elements is made fit for the mesher before the meshing (short edges collapsed, thin triangles flipped or split, the edges and corners of the body kept); faces narrower than the elements get elements of their width.
- **The memory is told from the real nodes** of the mesh before the solution and a calculation that does not fit is not started, with the size that fits; the meshing, the memory, the parts of a mesh that fall apart, a body that the supports do not hold and a system that cannot be solved have their own messages; the loose parts are marked in the view.
- **The same numbers in every material:** the check of the settling no longer stops early for a large safety; both safeties (without and with the left-out places) are told in every material; the safety across the layers is the strength of the joints over the traction on the plane of a layer; the thinnest wall is measured on the surface of the body, and the warning tells the same number as the row.
- The command-line and server programs mesh in a child process and end cleanly with a cancelled mesh.

### Snapping to round edges, near misses, exceptions of the kernel (D177, D178)
- **Circles and arcs at a round edge** take its exact centre and radius (also from another height); a typed radius within 0.02 mm of such an edge becomes its radius.
- **Shapes that nearly lie on a round face** (more than 0.000001 and less than 0.05 mm off) are refused with what nearly touches and by how much, with "Align to the edge"; a sketch tool aligns shapes to the edges; script and MCP: `align`.
- **A cut whose tool holds a whole body** cuts the others and offers "Delete also ..."; in Pull what is nearer the camera wins, and the status line says what a drag pulls.
- **No exception of the native side ends the program:** every call of the bridge that can throw returns its error; a cancelled job of the kernel is given up without holding the window, also in the MCP (every call is a job of its own).
- A stuck cancel of a defeature is given up, a lack of memory on the graphics card lowers the smoothing and the resolution, Select only selects, Remove works through visible bodies.

### Threads, planes and pulls (D174 to D176)
- **A body with a thread costs the window no calls of the kernel** while nothing changes (what the panels ask is kept with the body or asked in the background).
- **The origin and the axes of every sketch plane follow one rule**; the tool Sketch plane offers the planes of faces; one notch of the wheel is one proposal; the grid is labelled along its axes; Ctrl turns the grid off for the moment.
- **Auto, Up to and the mouse pull a region beside a body** the way the volume really goes (a tip beside a pin pulled down along it is a rib); the colour of the preview follows the pull.

### Kinds of join in the Loft: elbows and a live preview (D173)
- **The kind of join of two profiles** takes the place of "Ends: Directly / Tangent": **Directly** (as before), **Arc elbow** (a straight run, a circular arc and a straight run, with the field **Bend radius**: the largest the room allows at first; the faces are exact, a round profile gives cylinders and a part of a torus), **Mitre elbow** (each profile pulled along its axis up to the plane that halves the angle between the axes) and **Smooth transition** (the tangent join of before: axes that pass each other, parallel axes, different profiles). The kind that suits the profiles is chosen first: on one axis Directly, the same profiles whose axes meet the Arc elbow, anything else the Smooth transition. Hollow profiles give hollow elbows with the hole through them.
- **An elbow that does not fit says how many mm are missing** (the radius must be larger than the reach of the profile towards the centre of the bend, and the mitre needs as much room as the smallest arc).
- **A click on the circle of the end of a tube** takes the ring of the end (the flat face with a hole that the edge bounds) as the profile; a full disc only where the face has no hole.
- **The link of a loft keeps the kind and the radius** (a number, also when the largest radius was taken) and is made again with them after a body moves; saved in the file (`elbow`, `radius`).
- **MCP:** `loft_profiles` `join` (direct, arc, mitre, smooth, auto) and `radius`; the answer says the kind, the radius and the volume the join adds.
- **The preview** is worked out in the background whenever the profiles, the kind or the radius change; until the new body is there the last one stays. It goes when the panel closes, when the join cannot be made, when Apply fails and when the document changes (a move of a body ends the tool) (the body of a straight join of before stayed in the view after a failure and a move).

### Add joins what shares a face (D172)
- **A rib on a tube is one body with it:** a region of a sketch drawn on a body, pulled with Add (or New body) by a negative distance, now goes the way it is pulled when it lies beside the body (its inside, a little way in from the plane, is not in the body): a tip of a star outside the end of a tube pulled down along the tube is a rib of the tube. Before, Add turned every distance outwards, so the rib stood above the end of the tube, touching it only along an arc, and stayed a body of its own. A region on the face itself still grows out of the face as before. The preview goes the same way.
- **One place where Add joins:** Pull of a region (one or several at once), Revolve, Loft and Sweep (as commands, over the MCP and as links of the window) join through one merge: the exact merge, whose volume must be that of the two less what they share (0.01 %); when it gives no single solid, what the bodies share is measured, and only faces that lie on each other with a gap below 0.001 mm are merged again with a tolerance just above that gap (the volume again the sum to 0.01 %; nothing grows to fill the gap). The pull of a face of a body and Combine keep their own merge.
- **The status line says what the bodies really share** when they cannot be joined: a face, only an edge, only a point, or nothing (with the distance). The message "only along an edge or at a point" was said whenever the merge fell apart.
- **A loft between the ends of two tubes with Add makes one tube:** the bodies of the other profiles that the loft shares a face with are joined too (one step of Undo); a link keeps their solids, so that a recalculation joins them again.
- `--selftest` without its folder stops with a message (exit 2) instead of opening an empty window that waits for a user.

### Fixes from clicking through the sketch and the pull (D171)
- **One tool lights in the top bar, the one that works:** a tool chosen the quick way from the 3D view (C, R, L and a click on a face) no longer stays behind in the open sketch; Circle and Arc, or Circle, Shapes and Trim, no longer light together, and a chosen Circle draws (it said "Choose a tool first"). Choosing a tool ends the others at once (Trim, Spline, the section Shapes, Offset); leaving or changing the sketch puts the bar in order.
- **One sketch per plane:** a sketch started on a plane or on a face where a visible sketch lies continues in it, and opening a sketch joins the other visible sketches of its plane into it (also with the other normal; each shape as it was, at the same place). The status line says so, one Undo takes the join back. Documents are not changed when they are opened. A sketch on the end of a curve and a sketch a body is made from stay apart.
- **Trim cuts against everything in the plane:** the shapes of all its sketches and the outline of the bodies in it (the exact edges of the face the sketch lies on and of other flat faces in the plane, and the cut of the bodies by the plane). The outline is not trimmed: what cut stays in the sketch as a copy of the outline as it was (saved in the file as `boundary`), it closes the regions of what is left, and a region that only the outline bounds is not offered. A star, a polygon, an ellipse, a slot and the other shapes of several pieces are trimmed piece by piece, and what is left falls apart into the parts that still hold together, each one shape (the smooth pieces stay smooth): the tips of a star on the end of a tube become regions to pull as ribs.
- **Several flat faces, or several regions chosen with Ctrl, are pulled together** from the panel (it says "Faces (2)") and by the arrow, each along its own normal by the same distance, with Add and Cut, in one step of Undo; the same in the MCP with `faces` and `regions`.
- **Grips only on a selected shape:** the points that change the size (quadrants, corners and middles of the sides, the ends of a line) work only where they are drawn, on a selected shape; a drag on a shape that is not selected selects it and moves it.
- **Ctrl+Insert and Shift+Insert** copy and paste wherever Ctrl+C and Ctrl+V do (bodies, shapes, text fields), also on Linux.
- **The name of an export** is the name of the document ("tube.rolidium" offers "tube.stl", "tube.step"); a document never saved offers "model"; a name typed over it is kept.
- **A long body is measured at full speed also while the view meshes:** the volume of a freeform body is checked against a fine mesh, which ran on one thread when a mesh for the view had the threads of the kernel at that moment (ten times as long; the step of the selftest with a sweep along a helix of 40 turns took 170 s in two runs of five, at the commits before as after). The cause in the selftest: the measurement of a heavy sweep that an earlier step cancels went on by itself for over 100 s and held the threads. A measurement that nobody waits for now stops, and the parallel runs of the kernel take turns.
- The tests `sketch_join.rs`, `mcp_pull_together.rs`, the unit tests of the sketch (planes, runs, the outline) and the window tests t151 to t154.

### Sketch: dragging shapes, the section Shapes, new figures, five-digit profiles (D170)
- **A shape is dragged by its outline, and a selected one by its inside**, in a view square to the sketch and at a slant: a circle, a rectangle, a line, an arc, a spline, a shape of several pieces, several selected shapes. A selected shape shows the handle of the move (a cross with arrows) in its middle; the grips of the size (the quadrants of a circle, the ends of a line, the corners and the sides of a rectangle, the middle of an arc) work as before. The arrow of the sketch plane is taken only by its upper half and tip, so at its foot the handle of the move comes first. Before, a simple shape moved only by an unmarked point at its centre, its outline changed its size and its inside started a selection rectangle. One Undo for each drag. The fields of the size of a selected shape stand beside it, so its inside stays free.
- **The section Shapes in the top bar:** the button Shapes (E) shows an icon for each shape (the name and a short description in the tooltip), beside the other buttons or on a row of its own when it does not fit. Nothing is drawn until an icon is chosen; it opens the window of that shape, a click or Enter places it, Esc cancels. The offset of an outline has its own button *Offset* beside *Trim*.
- **New shapes**, each one shape with one region, also as tools of the agent: a regular polygon (3 to 64 sides, the radius of the circumscribed or the inscribed circle, an angle) `sketch_polygon`, a star `sketch_star`, a slot `sketch_slot`, a rounded rectangle `sketch_rounded_rectangle`, an annulus `sketch_annulus` (the ring is its one region with a hole; the inside of the inner circle is not a region, two circles drawn one by one keep both).
- **Wing profiles of the five-digit series** (23012, 23112 …) with the plain and the reflexed mean line by the formulas and tabulated constants of the literature; the field says what the number means (design lift coefficient, place of the largest camber, thickness) and answers a number outside the series with what is allowed.
- The tests `shape_figures.rs`, `mcp_curves.rs` (23012, 23112) and the window tests t145 to t150 (t149 is the case of the report: a circle of 36.878 mm at (10; 0) on the plane XY in a slanted view).

### Sketch: shapes as one, moved, turned and copied; the sketch plane (D168, D169)
- **A shape of several pieces is one shape:** the ellipse, the superellipse, the wing profile, the profile from a file and the offset outline are selected, moved, copied and deleted whole, and the label of the sketch counts one shape (not 80). Documents made before open with the same geometry.
- **Move and turn shapes:** a selected shape is dragged with the mouse, several selected shapes (Ctrl+click, a rectangle) together, snapping to the grid and to the points of other shapes (Shift: freely); a rectangle is dragged by its middle; the arrow keys move the selection by one grid step; M opens dX, dY and an angle about a point (Apply, or Copy for moved copies). The regions follow, bodies already made from the sketch stay; one Undo for each move. MCP: `move_shapes`.
- **Copies in a sketch:** Ctrl+C, Ctrl+V and Ctrl+D for the selected shapes, and Copy, Duplicate and Paste in the menu over a shape, over a region and over a sketch in the tree; the pasted shapes are selected and can be dragged at once. A whole sketch from the tree is duplicated on its plane or pasted onto a marked flat face. One clipboard for bodies and shapes; one Undo for each paste. MCP: `copy_sketch`, `move_shapes` with `copy`.
- **The sketch plane:** an arrow that drags the plane with the live distance next to it (also below its base; in a view at a slant, and with the button *Move sketch plane*, which turns the view), the plane drawn where it cuts bodies as a light surface a little larger than the cut, the cut through the bodies in a strong colour while the plane moves, and snaps to the points and edges of that cut.
- **Small things:** the field of the wing profile takes four digits; the names X+, Y-, Z+ at the seen ends of the coloured axes; a selected flat face or region shows the arrow of the pull from its middle, and a drag on the arrow pulls; docs/PRIVACY.md says what the server keeps of the question about a new version, docs/VERSION-REPLY.md the field `prerelease_released`.

### Fixes from trying dev.400 (D164 to D167)
- **Tangent loft join:** the section is carried along the path with the least turning and the outlines are paired for the least twist, so two tubes square to each other no longer give a twisted, pinched join; equal profiles keep their area, a scaled profile grows along an S curve, the tangent leaves each profile outward from its body. The fields are the straight runs along the axes in mm, filled with the lengths worked out from the profiles (*Default* gives them back); Ruled/Smooth is off for a tangent join; the preview is the body that Apply makes.
- **Shapes, Offset:** a click into an outline of another sketch in the same plane makes its offset (it said "No closed region there"); a circle can be offset.
- **A sketch on a face looking toward +Y or -X** has its x axis to the right and its y axis up as the view shows the face (a wing profile stood on its head there; the profile itself was right).
- **New version:** releases and release candidates (`prerelease` in the answer, offered to candidates and development builds only), the whole version in the notice, *Skip this version* by the exact text, the question without the processor type; docs/VERSION-REPLY.md.
- **Analysis:** where the stress rises toward a place that is left out, the summary tells both safeties and the verdict follows the lower one; a load is changed in its row of the list (size, unit, direction); *Show* next to the row of the walls; the report tells a force on a round edge by its centre and diameter; no PDF page with only a few lines.

### Thin walls and the field of a result (D163)
- **The summary counts the elements through the thinnest wall** and warns below two; the layer *Mesh through the walls* of the result view shows where the mesh is too coarse through the thickness.
- **Export results (CSV, VTK):** the whole field (every node with its place, movement and stress; the grid of the elements) from the panel, from `rolidium analyze --export` and from the tool `analyze` (`export`).
- The test `analysis_walls_export.rs`.

### Parts that only touch (D162)
- **The volume of a body with freeform faces is checked against its triangles:** the integral of the kernel was up to 7 % off for a lofted skin and wrong for what a cut or a merge with such bodies gave, so merges that had worked were refused.
- **A merge with `tolerance` joins parts that touch a freeform face tangentially** (ribs inside the skin of a wing): when the plain merge gives no solid, the tool is made larger by the tolerance so that it reaches into the target. A skin and three ribs: one body in about 100 s instead of a refusal after 10 to 20 minutes.
- The test `mcp_skin_merge.rs`.

### Documents
- README and SIMULATION.md say what kind of calculation the strength analysis is (general three-dimensional elasticity on solid elements) and what it does not have (shell and beam elements, contact, plasticity, large deformations, dynamics; a printed part is a full part of one uniform material).
- **Design notes** in `docs/design/` (no code yet): shell and beam elements for thin-walled structures, parts joined for the analysis at the level of the mesh, measuring an imported mesh and drawing simple parts again, the places of high stress as bodies for a slicer. The roadmap is put in that order.

### Curves and surfaces (D160, D161)
- **A smooth curve of a sketch gives one face** on the body made from it (a spline, a section of a loft, the new shapes); documents made before open unchanged.
- **The Shapes tool of the sketch (E)** and the tools `sketch_ellipse`, `sketch_superellipse`, `sketch_naca`, `sketch_profile_file`, `sketch_offset`: the ellipse, the superellipse, the wing profile of the four-digit series by the formulas of the literature, a profile from your file of coordinates, the offset of an outline or a curve.
- **`loft_sections` with guide curves, round ends and a wall:** a fuselage follows its back and its belly between the sections, closes in a round nose, and can be a skin of a given thickness as one body; one smooth face along it.
- **`offset_body`, `split_body`, `section_sketch`:** a body larger or smaller all round, a body split by a plane, the sections of a body as sketches (a row of ribs or frames in one call).
- The volume of a body with a wall pulled from one curve through many points is measured piece by piece (the plain integral was up to 1.6 % off).
- The tests `smooth_curve.rs`, `mcp_curves.rs`, `mcp_skin.rs`, `mcp_bodytools.rs` and the window test t135.

### The live MCP: the queue, cancel, long calls, batch (D159)
- **A call that the client cancels is not carried out** (it is taken out of the queue; the call that runs is asked to stop, also in the window).
- **A call over the time limit never runs on unseen:** it is stopped, or answered with the number of a job whose answer `job_status` gives; `job_status` says how far the kernel is and about how long it still needs.
- **`queue_status`** and the live panel of the window show what runs and what waits, and for how long.
- **`batch`:** several calls in one, all or nothing, one step of Undo, one drawing of the view.
- **The bridge and the window check that they are the same build**; otherwise the connection is refused with what to do.
- **A picture of a section** is taken from where the whole cut is seen.
- The tests `mcp_queue.rs` and the window test t134.

### Big documents of freeform bodies (D158)
- **A step no longer pays for every face of the document.** On a document of an aeroplane drawn 1:1 (8 bodies, 578 freeform faces) a move of one body took 129 s, a new box 123 s, a save 64 s: what every face is was worked out ten thousand times per step. A solid keeps the answer; the same steps take 0.02 s, 0.01 s and 0.8 s through the server, and under a second with the display in the window (`docs/PERFORMANCE.md`).
- **A body moved as a whole keeps its display** (the triangles are moved, not made again) and is not checked again: the fuselage of 11.5 m moves in 0.8 s in the window.
- **A closed shell of a body of many freeform faces** is put together from the outer shell and the shell of the cavity (not subtracted), its place is checked at corners (not by a common part), and the offset of the kernel may use several threads. The shell of the fuselage itself is still more than ten minutes in the offset of the kernel (it can be cancelled): open.
- The idle window uses no processor on such a document within seconds of the start (it was at work for minutes).

### The diameter of a round face, copies of bodies, the elbow (D155 to D157)
- **The diameter of the outside of a tube can be changed** (it was "The operation produced an invalid solid": the outside of a tube was taken for a hole, because its axis lies in the bore, and the larger diameter cut the whole tube away). A round face moves by a ring between the old and the new radius; a round or a chamfer on its end is made again on the new edge; a round of a corner gets the new radius. A change that cannot be made says why and gives the limit ("The diameter must be larger than the hole of 40 mm inside it"). The same function serves the field of the panel, the pull of a round face and `pull_face`. The tests `diameter.rs` (the volume by the formula, both ways, eleven kinds of faces) and the window test t131.
- **An invalid result says what is wrong with it** where the check of the kernel names it: nothing would be left, the surface is not closed, a face cuts through itself, the body is turned inside out.
- **Copies of bodies:** Ctrl+C and Ctrl+V (several bodies, a whole group, also into another document), Ctrl+D and *Duplicate* in the menu of a body; the copy is marked and the Move tool is on; a copy shares the geometry and the display of the original until one of them changes (a body of 1 600 faces: milliseconds). `duplicate_body` for the agent (a count, a shift, a turn). The tests `mcp_duplicate.rs` and the window test t132.
- **An elbow:** a loft of two profiles with *tangent* ends leaves each profile square to its plane and goes on from the walls of the tubes: an exact part of a torus when one arc is tangent to both axes (two tubes 60/40 mm, 80 mm from where the axes meet: 197 392 mm3), a smooth path with two strengths of the tangents otherwise; profiles with a hole give a hollow elbow; a path that turns too sharply is refused with what to do. `loft_profiles` takes `faces` and `ends tangent`. The link remembers the choice and finds its faces again when a tube changes. The tests `loft_tangent.rs` and `mcp_elbow.rs`.
- A loft of profiles with different numbers of holes says which profile has how many. A sketch that is not on a base plane says where it is in the tree: on a face of a named body, on a base plane moved by a distance, on a plane tilted by an angle.

### The crash inside the analysis, and what the log says (D154)
- **The mesh generator runs in a process of its own.** On a body of 1 728 flat faces made from a triangle mesh the library ended the whole program ("Aborted", exit code 134, nothing in the log): it calls `abort` on that valid surface, depending on the order of the triangles only. The program now goes on: the surface is given again in another order, and when none works the simpler mesh is used and the result says so. A cancel stops the meshing at once. The tests `analysis_process.rs` (the program itself, with a mesh generator that ends its process on purpose; twenty analyses in a row with eight threads) and `analysis_mesh_body.rs` (a cylinder added to a body of a triangle mesh and cut away again).
- **The log:** `analysis: started ...` is written to the disk before anything is calculated; a fault signal leaves `CRASH: signal ...`; what a library writes on the standard error is copied into the log. `session: ended normally` was written seconds after every start: it is written when the program is closed. The next start after a crash shows the path of the log. The window test t130.
- **A body is checked before the analysis** (one valid closed solid in one piece), with a message that says what is wrong, and **Repair the body** in the panel.
- **An out-of-date result** (the body, what is held, the loads or the material changed): the notice is the first line of the summary, the numbers are grey, the report is not written.
- **A PDF report in Japanese is written in English** (its font has no Japanese letters) and the panel says so before the export; no letter of a report is an empty box. The test `report_languages.rs` runs every language of the program.
- **Settled means that the stress has arrived:** a stress that still rises by more than 2 % after a rise in the round before is *not settled*, even inside the limit of 5 % (the bracket of the examples: 14.21, 14.66, 15.74, 16.31 MPa was called settled).
- The window test t29 (two million triangles) waits for the state of the program, not for the clock: a key that was sent before the tool took the keyboard was lost on a loaded machine.

### Fixes from the tests of the candidate (D149 to D152)
- **A step of the agent that fails leaves the document as it was.** A tool run as a job in the background (`background: true`) through the live window left an empty document when it failed, was cancelled or ran out of time, and a file opened afterwards was not shown (D149). The tests `mcp_document_kept.rs` and the window test t127.
- **The stress that is believed is a peak of the part, not a place that is left out** (D150): the bracket held by the bottom of its plate gave its safety on the yellow mark of the end of the support, in the corner at the side face. It gives 16.3 MPa in the bend now (it was 16.4 MPa in the corner). The tests `believed_stress.rs` and the window test t128.
- **`check_collisions` tells an overlap from a touch** for bodies that cut a little into each other, also with spline faces (D151); an overlap whose volume the kernel cannot work out is still reported as an overlap. The test `mcp_collision_splines.rs`.
- **`make_planar_face`: the outline of a spline with dense points is always a face** (D152): ends of pieces within 0.00001 mm are joined, an arc that is as good as straight is a line, and "profile segments do not connect" names the segments and the gap. The tests `profile_join.rs` and `mcp_spline.rs`.
- **`sketch_spline` closes with a sharp corner** when the last point is the first one again (a profile with a sharp trailing edge in one call).

### The result at a glance, and the report (D153)
- **The summary of a result is one block**, in the same order in the panel, in the text of `analyze`, in the answer of the MCP and in the report: the verdict on the part, the safety against yield, the largest stress that is believed and its place, the largest movement, the accuracy with its estimate (how much the last two meshes differ), the load at yield and at break, the material; then the notes (the places that are left out, another material than the body has, a thin wall) and the warning once. The rounds, the times and the long texts are under **Details**.
- **Copy summary** puts the block into the clipboard.
- **Export report (PDF)**: the button of the panel, `rolidium analyze <setup> --report <file.pdf>`, and the parameter `report` of the tool `analyze` (a file under the root directory of the server). A4 pages: the head (file, date, version), the warning, two pictures of the stress map with its scale, the setup, the summary, the table of the meshes, the places that are left out, the strain gauges. In the language of the program, with the letters put into the file. A name that ends with `.md` gives the same as Markdown with its pictures next to it.

### Packages
- The file of the `.deb` is named without a tilde (`rolidium_0.5.0-rc.2_amd64.deb`); the version inside it keeps the rules of Debian (`0.5.0~rc.2`). GitHub turns a tilde of an asset name into a dot, and `SHA256SUMS` then named a file that nobody downloads.

### The verification suite (D147)
- `rolidium --verify [--level L0|L1|L2|L3] [--report <path>]` runs the cases of RLD-VER-001 and writes `target/verification/report.md`; the same cases are the tests `cargo test -p rolidium-cli --test verification`. The reference values are `tests/verification/reference_cases.toml` (203 values, as the document writes them).
- L0 the formulas of the textbooks (`rolidium_fea::mech`), L1 the section of a body cut by the kernel (`Solid::section_inertia`), L2 the solver on the solid bars (T-01, B-01 to B-05, P-01) on three meshes with the convergence rule; what the solver cannot do yet is listed as ignored with the reason, L3 is outlook.
- A moment on a face is a load of the solver (`Load::Moment`). The material **steel E 200 GPa** (the steel of the cases of the document) is in the table. Ready files of the cases: `examples/verification/` (also in the package of the demos), with the table of what the document gives and what the program gives.

### The accuracy in a round, the speed (D148)
- The stress that is believed is taken at least 1.5 reaches of the zone from a singular curve: it is not on the yellow mark of the end of a support any more (the test `believed_stress.rs`). The cause of the series that was not monotone is in D148; a quadratic recovery of the stress is an option (`ROLIDIUM_SPR=quadratic`).
- The matrix is put together without a serial join (78 000 elements, eight threads: 2.25 s to 1.19 s), and the first mesh is kept for the next calculation of the same body and size.
- `Largest movement` of the text of the analysis keeps its digits for a small movement (1.2E-04 mm).

## [0.4.3 development, in the candidate]

### Added
- **3MF in the window:** the Export button of the File block ("Export STL or 3MF") has a format choice, STL or 3MF (one object for each body, the colour of every body and the colour of the faces that have one of their own); a window test (t105) writes a file from the dialog and reads it.
- The scripted tests of the window can reach the buttons of the File block and the widgets of the export dialog.

### Strength analysis: a usable mesh and a panel in the window (D121, D122)
- **The face under the pointer no longer goes out while the pointer moves over it** (A): the caches of the picking (the hierarchies of boxes of the meshes) were cleared when a model had more than 64 bodies, so on a big model none of them was ever ready, the edges that lie behind a surface were taken for visible and picked, and the lit face went out near them; the same limit cleared the boxes of the edges on the screen on every frame for more than 16 bodies. The ray test lets a hair of slack at the shared edges of triangles (a ray through a common edge fell through to the face behind), and the boxes of flat faces are padded. Window tests t106 and t107 move the pointer over a plate with holes, a cylinder, a lofted body and the table of the router and trace every frame.
- **The mesh of the strength analysis is made by Netgen** (the library nglib 6.2.2608, LGPL-2.1, linked statically for Linux and Windows, built by `third_party/netgen/build-netgen.sh`): the surface of the body is meshed with elements that follow the curvature (a third of the radius), the nodes of the boundary lie on the surface, the nodes in the middle of the edges of the boundary are moved to the surface, the quality is measured and told. The stress is recovered over patches (Zienkiewicz and Zhu). A peak at the end of a support or a load and along a sharp inner edge is a singularity and is left out of the settling and of the safety factor, and the result says so. **Results:** the plate with a hole within 0.8 % of the handbook at all three sizes (was -10 % to +6 %), the thick pipe within 0.7 % (was -2 % to +6 %), the beam as before; the peak at the bend of the bracket 50.7, 51.4 and 52.0 MPa at 3.0, 2.2 and 1.6 mm (was 124, 241 and 81 MPa).
- **The check of settling** goes over up to three meshes until the stress that can be believed changes by less than 5 % and the movement by less than 3 %, and lists the meshes.
- **The panel Analysis in the window:** the material, the faces to hold and to load (a force in newtons with a direction, or a pressure), the direction of printing for a printed material, the size of the elements, Calculate on a thread of its own with the progress and Cancel, the map of the stress with a scale and the deformation with a slider, the smallest safety factor with its place, the state of the settling, the warning that a print is an estimate. The setup is saved in the file (`analysis` in `manifest.json`; 0.4.2 ignores it) and is what the MCP tool `analyze` calculates when it is given no arguments.
- Not done in this series: a hole and a spline as links that remember their parameters, the face numbers followed through the history of the kernel, a long operation as a job of the agent with a progress, the merge of many bodies by a tree, the map of the stress on the part in the 3D view.

### Strength analysis: the map on the body, loads in any direction, a faster and settled calculation (D123, D124)
- **The map of the von Mises stress is on the body in the 3D view** with the scale in the view, the deformation (a slider, or a swing between the part as it was and as it is), the stress under the pointer, a ring at the smallest safety, yellow marks at the singular places with the text what makes them singular and what to do; buttons *Result* and *Model*; the section cuts it; `snapshot_view` of the live MCP shows it. The `analyze` of the agent shows its map on the body in the window too.
- **The holds and the loads are in the view:** blue cones on the held faces, arrows of the forces with their size, arrows of a pressure square to the face.
- **Forces on an edge or at a point and in any direction:** an axis, square to the face, a vector or two angles, or the arrow turned with the mouse (Aim); a width of the contact, or the place is left out of the stress that is believed and the answer says so; the same in the MCP (`force`: `point x y z fx fy fz [width w]`, `edge x1 y1 z1 x2 y2 z2 fx fy fz [width w]`). A face can be held in one or two directions only, in the window too.
- **A printed part has two safeties,** along the layers and across them (tension square to the layers with the shear along them), and the answer says which decides.
- **The settling refines the mesh where the error is** (up to four rounds): the example bracket is SETTLED (26.05, 29.12, 28.89 MPa). **Cancel works in the middle of the solution.** The order of the unknowns is the nested dissection of METIS (Apache-2.0, built statically): 58 000 elements in 49 s instead of 69 s on a loaded computer, 25 % less memory. The number of threads follows the load of the machine.
- **MCP `analyze`** gives the place of the smallest safety and a list of the singular places with their kind, their place and the advice.
- **The Hole tool** (key D) and **the Spline tool** (key W in a sketch) in the window.
- Window tests t108 to t113; verification tests of the loads (a cantilever under an even pressure within 1 %, a force on the edge within 1 %, the printed bar).

### Strength analysis and tools: the second test of the person on dev.335 (D125 to D133, 2026-12-05)
- **The bend of the bracket is no longer left out of the safety** (D125): only the real singularities are left out (the edge where a held face ends, a sharp inner edge, a force with no width), with a reach of the element but at most a quarter of the thickness; the end of a load spread over a face is none. The bracket: 14.2 MPa and the safety 19.4 in the bend (it was 8.8 MPa and 31). Both numbers are told, with and without the singular places, and a difference of more than 20 % is said; a place is told once; the texts in the view do not cover each other. The check of the settling follows a wider zone (half of the thickness) so that it does not chase a corner of a support.
- **A support on a curved face of a loft works** (D126): the cause was a mesh with nodes that no element uses (empty rows of the matrix: "the body can move as a whole") on a body with walls of a millimetre and a half and a size of 12 mm. The mesh drops such nodes, the size chosen by the program follows the thin walls (within about 100 000 elements), a mesh that cannot be solved is made again smaller, the answer says how many nodes are held (translated), the warning about thin walls comes from rays. The check of the reactions takes the load on a held rim into account.
- **One force on many faces** (D126): the total, shared by the areas, or "on each"; a pressure and a hold on many faces are one row of the panel; Ctrl+click, a rectangle that takes faces, "Select similar faces", and `faces:3,5,9-12` and `like:<selector>` in the MCP and the setup file. 30 faces: 300 N applied, 300 N of reactions.
- **The threads** (D128): the factorisation of the library does not scale (5.6 s on one thread, 65 s on sixteen for 125 000 unknowns), so it has one thread, the matrix is put together by up to eight threads, the setting "Calculation threads" and `ROLIDIUM_FEA_THREADS` apply, and every calculation writes a line with the time of every stage to the log.
- **A merge of bodies that touch** (D129) tries a fuzzy value of up to 0.25 mm and glued faces, on copies of the shapes (the fuzzy operation had raised the tolerances of the bodies of the document, which then meshed with gaps); the clamp and the housing of the router and all 100 touching pairs of the router merge. The messages that are left say what was tried.
- **The pull of a face as a new body** (the pulled body minus the old one), **the status line says "Added to Body 1"** after a pull that did not make a body of its own, and the button Combine says why it is off ("There is only one body in the document").
- **The progress of the calculation is translated** ("Finer mesh, round 2 of 3"), the rounds are at most three, the time of the check depends on the size of the task or is set, and after NOT SETTLED the button "Refine further" goes on from the meshes that are there; "Recalculate" appears when the model changed; a force goes to a corner by a click; the setup of the agent is the setup of the panel, so its holds and loads are drawn.
- **The map of the stress** is in the cut of the section (the cut is coloured by the stress inside), and the pictures of `snapshot_view` and `render_view` (`result`, no window needed) have the scale, its numbers and the marks.
- **The static test of a wing** (D130): a load along the span (uniform, linear, elliptic, a table; checked against the beam theory within 0.5 %), the ultimate strength of the materials and the reserve factor at 1.5 times the limit load, virtual strain gauges (a click in the view, the MCP `gauges`; 909 against 914 microstrain by the beam theory).
- **Jobs in the background for the agent** (D131): `background` on any tool, `job_status`, `job_cancel`.
- **D in a sketch** does not start the Hole at once when pressed twice, the keys are in the tooltips of the buttons; the first click after a drag that seemed lost was the test (it did not release the mouse button), not the program.
- Further kinds of calculation (the survey, the order and the effort: `docs/SIMULATION.md` section 2, D132). **Not done:** the hole and the spline as links, stable face numbers through the history of the kernel, the merge of many bodies by a tree (D133).
- Window tests t114 to t119 (many faces, the span and the gauge, the recording mode with the analysis, the panels at 125 and 150 %, the D key), `cnc_merge`, `mcp_jobs`, `analysis_picture`.

### Strength analysis and tools: the third test of the person on dev.346 (D134 to D140, 2026-12-06)
- **The stress that is believed does not creep up to the singular place with a finer mesh** (D134): it is the largest stress outside the wide zones of the singularities (half of the thickness of the wall at least, not shrinking with the elements), the same number everywhere (the panel, the scale, the label at the mark, the answer of `analyze`, the pictures). The bracket of the person: 14.21, 15.41, 14.55, 15.40, 16.08 MPa on uniform meshes of 3 to 0.95 mm, and the check from 3 mm ends at 16.36 MPa with 30 804 elements, **1.7 % from the uniform mesh of 0.95 mm (84 756 elements)**; the rounds are stronger (a sixth of the elements, an error of an eighth of the largest). A part with a safety of 30 or more is not made finer for nothing. Lengths in texts are rounded ("2.55 mm", not "2.5465005334390347 mm"). The hypotheses that the new nodes lie on a chord of the round and that the refined elements are bad were measured and are not true (the notes in D134).
- **A parallel factorisation** (D135): our own layer over the dense kernels of `faer` puts the independent subtrees of the elimination tree on the threads and splits the big supernodes at the root by columns; the numbers are the same as with one thread (1e-8); the matrix is built on the threads; the threads are the real cores of the machine. 1.5 to 1.8 times for the factorisation of 125 000 unknowns on a busy machine (the library alone was slower with every thread). **`rolidium cli analyze-bench`** measures the stages, the threads and the memory on a machine and writes `rolidium-bench-analysis.txt`.
- **The forecast and the memory** (D136): the panel and `analyze` say the elements, the time and the memory before the start; a calculation that does not fit in the free memory is not started and the size that fits is offered; the meshes of the earlier rounds keep their numbers only and the memory is given back to the system after a calculation.
- **Faces and loads** (D137): a click takes the face and not an edge near it while the panel is open (one of the two causes of "only 7 faces on the wing"; the other was that the picture lit at most eight selected faces, now 512); **Select connected faces** (the panel, the MCP `connected:<selector>`); the directions "Square to the faces, out" and "in" (one direction, the mean normal weighted by the areas) and by two angles (`normal in|out N`, `angles az el N` in the MCP); the size and the direction of a load are changed in its row; the marked faces are cleared after a hold, force and pressure and the red status goes; a force on a held face asks; the material of the analysis is the one of the body; **a load whose face the change of the body took away stays in the list in red, is not moved to another face, and Calculate and `analyze` name it**; the floating panel of the sizes of a face does not cover the map.
- **A merge of bodies with a gap** (D138): up to 0.05 mm is filled without asking, more is refused with the size of the gap and the window asks ("Merge with a tolerance of 0.25 mm?"; the MCP takes `tolerance`); the tolerance used above 0.01 mm is said in the status line and in the answer. The gap of the rail and the carriage of the demo is real (0.1 mm). The merged bodies are valid, closed (STL at 0.01 mm) and take a round.
- **A job in the background in the live window** (`background`, `job_status`, `job_cancel`): tested with a window (t120); a cancelled analysis says that it was cancelled and not that the time limit passed.
- The picture of the agent has the number of the stress at the mark of the smallest safety.
- Window tests t120 to t122; tests: the threads give the same numbers, the refined result agrees with the uniform fine mesh, connected faces and directions, lost faces, the merges with a tolerance.
- **A merge of six bodies or more is a tree of the groups that touch** (D141; `sequential` for the old way): 77 bodies of the machine in 64 s instead of 104 s, still refused for open edges after merges over gaps (D139).
- Not done: the stable face numbers and the hole and the spline as links (E1, E2), the mesh that is not made again in every round, the preconditioned conjugate gradients, the target of 60 s for the tunnel model (D139).

## [0.4.2] - 2026-12-04

(The series 0.4.x goes on until the goals in `docs/ROADMAP.md` are met, D92. **Simulation is the main direction of the project and the first usable strength analysis is the main novelty of 0.5**, D95.)

### Fixed after the first real use of 0.4.2 in the window (the router of the demos, 338 bodies)
- **A click on an edge took 3 seconds** (D107): the panel of the edge measured the distance of a probe from every other body in the window thread. Now it is asked on a thread of its own and only for the bodies whose boxes contain the point; the edge is chosen at once and no kernel call is left in the frames.
- **"Not closed: 570 open edges" and 8 holes through the Table plate** (D108): the rows of the Selection panel were counted on the display mesh, which has cracks. They are made on a thread of their own from a mesh made for it, the plate is closed with the holes it has. The volume and the mass of a body that is not a valid solid are marked as not reliable. **The result of an operation must be a closed solid:** a surface that cannot be meshed without gaps is refused with the number of open edges (the shell of the aircraft wing with a wall of 0.6 mm was one: valid for the kernel, but two faces without triangles).
- **The check of collisions on the router takes 10 s instead of 98 s** (D109): the pairs are measured on all the threads, each on private copies of the two bodies; a repeated check measures only the pairs of the bodies that changed; the window shows the progress and a Cancel button, lists the overlaps while it runs, folds the touches (302 touches are no fault: bearings, screws in their holes) under their count, and tells bodies of one name apart by their number. A fifth overlap that the old way hid was found.
- **The marks stay after an action of the right-button menu** (D110): Colour, Hide, X-ray and Material are for all the marked bodies, each is one step of Undo. The material of the menu and of the panel is for all the marked bodies in one step.
- **A tone when a long operation is done** (Settings: on or off, the time in seconds, 10 s by default, the volume of the sound settings); one that was cancelled gives none.
- **The panel of a face tells the body it belongs to** (its name, volume and mass) and has the button "Select whole body".
- **Texts** (D111): "Volume" was translated as the volume of the sound in Czech and German in the Selection panel; the technical terms are right in every language; the status line of the Mirror tool and of other tools are translated, and a test finds such a line; counted texts have the forms of their language (Czech has three: 1, 2 to 4, and 5 and more, as in "4 overlaps, 302 touches"); the perpendicular sign of the Mirror panel (an empty box) is replaced and a test checks that every character the window writes is in the fonts.
- **Examples** (D112): the router has no overlap (the five screws have their holes; a test checks it), and the examples of the live MCP are built without overlaps and made again through the window.

### Second round, from the first real use of the live MCP on a drone and an aircraft (D113 to D118)
- **The connection** (D113): while the person has not yet allowed the agent in the window, a call is answered at once ("waiting for the permission") and nothing is carried out; a refusal or an expiry drops the whole series and tells the agent. Nothing is done in part.
- **The camera and the pictures** (D114): `snapshot_view` waits for the camera and shows the **section** and the **X-ray** of single bodies (they were missing in the picture), `render_view` shows them too and can be asked for them; `camera` takes `from` (+x, -x, +y, -y, +z, -z: where the observer stands), `azimuth` and `elevation` turn a view (the azimuth of the live camera was 90 degrees off from the text), a manual camera makes the mode fixed, the reply says where the observer stands; the buttons of the views in the window say it too. `set_xray` takes `transparency` (right-button menu too); the default X-ray is clearer.
- **Numbers in the file** (D115): a body keeps its number after the file is saved and opened (`manifest.json`, see `docs/FILE-FORMAT.md`).
- **Faces by a query** (D116): `+z`, `+z@3`, `-x/largest`, `+z@3/near:10,20,3` wherever a face is wanted; a face that is not there is answered with the flat faces the body has now.
- **Colours** (D117): a merge keeps the colour of every source body on its faces (option in the Combine tool, `target_colors` in the MCP); patterns that add (`circular_pattern` with `add`, with or without `free`) keep the colours of the faces of every copy.
- **Many at once**: `delete_item` takes bodies, sketches, curves and links in one call and one step of Undo; `save_document`, `export_step` and `export_stl` take `bodies`; the window marks several bodies with Ctrl + a click in the list as well as in the view.
- **`loft_sections`**: a loft through rows of points in one call (a fuselage of 11 sections was 33 calls), and `close_to_axis` for `sketch_spline`; the aircraft example is built with it (54 calls became 46).
- **`check_collisions` by meshes** (D118): touch and nearness are decided on the meshes with a tree of boxes, the kernel measures only the volume of a real overlap; modes `mesh`, `exact` and `boxes`. The 11 bodies of the aircraft: 22 s before, 5 s now.
- **A merge of many bodies** (D117): the order is by boxes (the exact distance of lofted bodies took minutes), the time limit of a call counts from the last finished step, the other ways of a failed boolean have 20 s of their own (a refused merge answered after 80 s).
- **Export of STL** makes a mesh with holes again on one thread before a coarser deviation is tried (the parallel mesher can leave a hole between two faces; seen at 0.01 mm).
- **The answers of tools that make a body** begin with "body N 'name' new".
- **The sizes of a small selected body** are one line each, beside the body, not on each other. **The package script** deletes only its own packages in `dist/dev/`. **Windows plays the tones** through the system (winmm; not tried on a real Windows computer).

### Also in this version, from the plan of 0.4.3 and 0.5
- **`export_3mf`** (MCP; not in the window yet): the bodies as objects of a 3MF file with their colours and the colours of single faces, for a multicolour print; the 3MF reader of the program reads the colours too.
- **The shadow** of a measured body (the area seen along X, Y and Z) in the panel of the Measure tool.
- **`analyze`** (MCP): the strength analysis of one body from arguments, with a check of settling (two element sizes) that says NOT SETTLED when the largest stress still changes with the size of the elements (D119); the example `examples/live/bracket.py`.

### Added
- **A prototype of the strength analysis for the command line** (`rolidium analyze <setup.txt>`, D95 to D98, `docs/SIMULATION.md`): a volume mesh of tetrahedra with ten nodes made from the surface of a body, linear
  elasticity, the supports (a fixed face, or a face that only slides) and the loads (a force over a face, a pressure on a face), a sparse Cholesky solution, the stress by von Mises at the nodes, the largest movement and stress
  with their places, the smallest safety factor, the check of the forces, and a picture of the stress map on the deformed part. A table of 13 materials with the source of every row (metals and the materials of 3D printers;
  `rolidium analyze --materials`), the direction of printing with a lower strength across the layers (a second safety factor) and the warning that a printed part is an estimate. New crate `rolidium-fea`; the library `faer`
  (MIT) solves the system. Checked against a cantilever beam (-0.8 % in the deflection and +0.2 % in the stress at the finest mesh), a plate with a hole in tension (+0.2 %, -6 % and -10 % at three sizes) and a thick pipe
  under pressure (+4 % and +3 %); the tables and the limits are in `docs/SIMULATION.md`. Examples in `examples/analysis/`. **Not in the window yet.**
- `docs/ROADMAP.md`: the goals for 0.5 with the strength analysis first, and the plan of the simulations (strength, a virtual wind tunnel, an exchange of files with OpenFOAM); decisions D94 to D98.

- **The live MCP, from the evaluation of three real builds (1 796 calls, a third of them overhead)** (D99 to D106, `docs/MCP.md`, `docs/MCP-LIVE.md`):
  - *Stable numbers* of bodies and links (they do not change when another is deleted; Undo brings a number back); `mass` and `info` print the same numbers.
  - *Short answers*: a call answers with the bodies that are new, changed or gone and the totals, not the whole list; `describe_model` is short by default and gives the faces and edges of one body in parts (`limit`, `offset`). The three examples of `examples/live/` needed 3.2 million characters of answers and need 48 thousand now.
  - *Many at once*: `bodies` for move, rotate, colour and visibility, `renames`, `numbers` for delete, `faces` for the colour of faces and for a pull, `regions` for a pull (N circles cut by one call), `sketches` for a loft, patterns that cut several bodies (`cut N M`) and leave no link and no tool (`free`), a merge of many bodies in one call.
  - *Looking without changing*: `check_collisions` (overlap, touch, near; a quick test with the boxes first), `check_topology` (closed, parts, cavities, holes through), `projected_area` (the shadow in a direction); in the window the header *Check* in the document column with a list of the pairs and outlines, and in the Selection panel the shape and the shadow of a body.
  - *View tools*: `set_xray` for single bodies, `set_section` (a plane across the picture).
  - *Material of the whole document* in one step (window and MCP), the same list of 13 materials as the strength analysis (new crate `rolidium-materials`); *default names* that say what a body is (Box, Plate, Cylinder, Tube ...).
  - *Holes* as one operation (`add_hole`: diameter or M2 to M10 with tap, clearance or counterbore, depth or through, teardrop for a printed horizontal hole, many points) and *smooth curves* in a sketch (`sketch_spline`: a chain of arcs with one tangent at every point, open or closed, with the tangents at the ends).
  - *Links*: a round or a chamfer on a body that a pattern cut holes into keeps the link; `edit_link` changes the second direction of a grid; a body made by a shell (or a copy) is deleted without `unlink`; a mirror takes `name`.
  - *Messages*: a combine that fails says why (not a valid solid, apart by N mm, only touching, overlapping with an unreliable result) and what to try; a merge of many touching bodies takes them in the order in which they touch.

### Fixed
- `move_body` (and a copy) answered with the box of the last body of the document, not of the one that moved; `name` was ignored by `mirror_body` and by a copy; `export_stl` could write a mesh with holes (the mesh is checked now, made again coarser, or the export fails with the number of open edges); the colours of the faces of a merged tool, of a mirror image and of pattern copies were lost; `loft_profiles` used all the sketches of the document (`sketches` names them); `render_view` ended with "Cancelled" (a cancel flag that the window left up); the floating panel Move covered the arrows (it keeps clear of them now); a deleted link renumbered the others.
- **The conversion of a mesh to a solid gave a different result in different runs of the program** for the same file: the patches of one round surface were merged in the order of a hash set (D94). The order is fixed, the
  merged patch is fitted again to all its triangles, and a test converts the same meshes ten times.
- **The round "the largest that fits"** tried the kernel about fifty times and took minutes on a body of many faces; it now limits the radius by how deep the faces are, tries a few times, shows how far it is, can be cancelled,
  writes its time to the log, and leaves no sliver of a wall (a round of nearly the whole depth of a wall left a thin face). 5 s became 0.3 s on a hollow box with posts; the three minutes of the person were not reproduced.
- The window test t39 (a drag of an arrow of the Move tool) failed now and then on a loaded machine: three causes in the test (the press and the moves in one frame, the arrows read while the view was turning, the focus before
  the window was on the screen) are fixed; the window code was not changed.

### Changed
- **MCP, incompatible with 0.4.1:** `describe_model` is short by default (a script that read `faces` or `edges` from it asks for `body=N`), and a call answers with what it changed instead of the list of bodies; the numbers of bodies and links no longer move down after a delete. A single number still stands for a list of one.
- `deny.toml` ignores the advisory RUSTSEC-2024-0436 (the macro crate `paste`, used by `gemm` of `faer`, is no longer maintained); `pin-project-lite` is updated because the version in the lock file was yanked.

## [0.4.1] - 2026-12-02

*This is the release made from the state of 0.4.0 (tag `v0.4.0`, packages in `dist/release-0.4.0/`), which was **not published**: the last published release before 0.4.1 is 0.3.1. Everything in 0.3.2 and in 0.4.0 below is in 0.4.1; the code is that of 0.4.0, only the version, the notes and the references to the version in the guides are new.*

### Tried before the release
- The development packages 0.4.1-dev.260 were tried by the person who uses the program on **Linux on two computers** (a Ryzen with an NVIDIA card through Vulkan, an Intel i7 with an old Radeon HD 6450 through OpenGL, there also the live MCP with Claude Code) and on **Windows** (Intel HD graphics); they work. The live MCP on Windows was **not** tried.

### Known issues (added)
- **Rounding edges in the mode "the largest that passes"** can be slow (up to minutes) on a complex body that links work on.

## [0.4.0] - 2026-12-01

*This version was made (tag `v0.4.0`, packages in `dist/release-0.4.0/`) but **not published**: the last published release before 0.4.1 is 0.3.1. Everything below is in 0.4.1.*

### Added
- **The live MCP** (D86): `rolidium mcp --live` hands the steps of an AI agent (Claude Code, Claude Desktop) to the Rolidium window over a local channel (a Unix socket, a named pipe on Windows; no port, no network), so that the model grows in the window. The menu **Video**, item **Live MCP**, in the View block (and `rolidium --live`) shows the state and the exact commands for Claude Code and Claude Desktop with Copy buttons; the window asks "Allow / Refuse" when it was not switched on; **AGENT CONNECTED** with **Disconnect** is always shown. Every step of the agent is a step of Undo; the view can be turned meanwhile; a step made while the person edits is made again on the new state. `docs/MCP-LIVE.md` is the guide for a beginner (what MCP is, Claude Code on Linux Mint and Windows, registration, a first test, recording, safety, troubleshooting).
- **New tools:** `add_cylinder`, `add_cone`, `set_color` (bodies), `set_face_color`, `set_visible`, and for the live window `camera`, `camera_mode` (follow, orbit, fixed), `set_caption`, `set_pace`, `set_xray`, `snapshot_view` (a picture of the live view, returned to the agent) and `save_document` (with the history). Errors say what is wrong and what to try.
- **The live view:** a new or changed body is outlined, a failed step is shown with a red frame and its message, the correction that follows is the next step; a caption and a counter in the corners; the camera follows the build, orbits or stays; the pace (0 to 5 s) between steps.
- **The recording mode** (F10, `--record`; D87): only the view, 1920 x 1080 or 1080 x 1920, a gradient background and a soft shadow (off on software drawing), a small logo with the version, the grid optional, a sequence of PNG pictures as an option.
- **Replay the build** (D88): the history of the document (steps, failures, Undo, Redo) is played from the empty scene, with the mistakes and the corrections or only the finished build; the history is saved in the file (`docs/FILE-FORMAT.md`; 0.3.2 opens such a file and keeps the history without using it).
- **The electronics box** `examples/live-maker-box.rolidium` (and `examples/live/maker_box.py`): a hollow box with rounded edges, four posts with holes for M3 screws, a USB-C opening, a lid with a collar and a clearance of 0.2 mm, a honeycomb of ventilation holes, engraved letters, screws; built through the live MCP with three mistakes and their corrections (D93).
- Examples `examples/live-chassis.rolidium` and `examples/live-aircraft.rolidium` with their history, and the scripts `examples/live/*.py` that build them through the live MCP (with a mistake and its correction on purpose); `scripts/mcpclient.py`, a scripted MCP client; window test t83.

### Fixed (found in the first real use of the live MCP, D93)
- **The buttons Copy gave nothing, and nothing could be pasted** on a real computer: the clipboard of the window library was not built in (the feature `clipboard` of `eframe` was off), on X11 and on Wayland. It is on now. The Live MCP panel also has **Save to a file** (the commands go to `rolidium-live-mcp.txt` in the home folder) and names `rolidium mcp-config`. Window test t88 reads the clipboard with another program.
- **The window was left in a sketch with the tool Circle** after a build by an agent, with the fields at the cursor: the tool of the person ends when an agent connects and before and after each step; the recording mode and the replay draw no helper labels at the cursor (t87).
- **Bodies held by links** (D89): a body that a shell, a text, a pattern or a mirror works on takes material (merge, cut, extrude a sketch, revolve, sweep) and is moved or turned **with its links** (the tools of a row of holes go with it); the other edits still ask, and now say how to go on: the window *Remove the link and continue* with what is lost, the MCP *call `unlink` with link=N*. The material added by hand is saved in the file. Tests in the document, the MCP and the window (t89).
- **Regions of a sketch changed their numbers** when another region was used: `list_regions`, `pull_region`, `revolve_region` and `sweep_along_path` use **stable labels** in the MCP; a label that is gone is answered with the regions there are (D90).
- **The replay** showed the caption of a step before the picture of it was on the screen (the caption waits for the picture); **the colours of single faces** are in the replay and in the saved history; **the colours of single faces stayed** where they were when a body was moved or turned (they are found again by where the face is: now they move with the body, and a copy has them too); the headless picture (`render_view`) draws them.
- **The gradient and the shadow of the recording mode are in the snapshots and in the sequence of pictures** (the same formula on the processor).
- **The channel of the live MCP**: a second window says in its panel which file the first one listens on and how to switch; a socket left by a killed window is taken over; a window that could not listen looks again every two seconds.
- **The log** has a line when the program ends properly; the report of a problem does not call the next start "started again after" a crash when the line is there.
- Translations of the new texts and of the titles of the steps in the five languages; a test looks for texts that skip the translation in the windows of the live MCP.

### Changed
- The version of `main` is 0.4.0. In the live mode one call of a tool is **one step of Undo**, however many commands it is made of (a body and its name). `rolidium mcp-config` also prints the commands for the live window.

### Known issues
- **The named pipe of Windows** (the channel of the live MCP there) is compiled and checked by clippy but was **not run** (there was no Windows machine); the Unix socket of Linux was run by a scripted client against the window (t83).
- The gradient background and the shadow of the recording mode are drawn by the blit of the scene, so they are not in the pictures of `snapshot_view` and of the PNG sequence; they turn themselves off on software drawing. The mesh tools (`import_stl` ...) of the MCP table are not carried to the live window. The history keeps the bodies of every step and the colours of single faces (not sketches or links), so a replay shows the model, it does not rebuild it. The frame rate on software drawing at 1280 x 720 was measured on a loaded machine only (about 12 frames per second, D87).

## [0.3.2] - 2026-12-01

*This version was made (tag `v0.3.2`, packages in `dist/release-0.3.2/`) but **not published**: the last published release before 0.4.0 is 0.3.1. Everything below is in 0.4.0, and so in 0.4.1.*

### Added
- **A mesh becomes a solid with round surfaces.** The conversion recognises cylinders, cones, spheres and tori as well as planes; boundaries between faces are real lines, circles and ellipses. A hole's diameter and a round's radius can be changed on the converted solid and a wall with rounds next to it can be pulled. Tested there and back on a box with rounded edges, a plate with holes, a counterbore, a countersink and a chamfer, a boss with a cone and a round, and a container with magnet holes (faces by kind, radii, volume and deviation compared); 0.04 to 0.3 s where the flat conversion took 2 to 10 s. If the kernel refuses the result, fewer kinds of surfaces are tried, and at the last the flat conversion. D65, `docs/MESH.md`.
- **Cutting and joining meshes** (Manifold, vendored and linked statically; D66): Combine for meshes and solids in any combination, a sketch pulled in Cut mode cuts through a mesh, Add and Auto join. In the background, Esc stops it, one step of Undo.
- **Small flat holes of a mesh are patched** before a cut, a join and a conversion, and the status line says how many; a hole with a curved rim is left and the operation is refused with the reason.
- **Simplify the mesh**: a share or a number of triangles, sharp edges and the rims of holes kept, the result shown next to the original with the same view, the deviation, one step of Undo (D67).
- **Stretch across a plane** for meshes and solids: the part beyond the plane moves and the gap is filled with the cross-section; rounds, holes and pockets keep their size; a preview for meshes; one step of Undo (D68).
- Window tests t48 (a round mesh becomes a cylinder), t49 (simplify with a preview), t50 (stretch a mesh and a solid), t51 (cut and join a mesh with a solid), and the tests of the library crates; `mesh_roundtrip` there and back, `mesh_boolean`, `mesh_simplify_stretch`, `stretch` and `from_surfaces` of the kernel.

- **Pull works on round faces**: the diameter of a hole or a pin and the size of a round change by dragging or typing a number, with a preview and "Up to"; at zero the hole, pin or round is gone; also on solids converted from STL and (hole, pin) on meshes. **Several faces and regions are pulled at once** (Ctrl or Shift + click, then drag or type); the circles drawn together by the right button and the holes of a pattern stay selected for it. D71.
- **Selection by a rectangle** in the Select tool (a drag from an empty place; left to right takes what is inside, right to left, a dashed rectangle, also what it touches; Ctrl adds) for bodies and for the shapes of a sketch. D72.
- **Snapping in a sketch**: crossings of lines, arcs and circles, quadrants, the nearest point of a curve, the perpendicular and the tangent from the last point; each with its own mark and label, in a fixed order of priority; Shift turns snapping off; the handles of a dragged shape snap too. D73.
- **The Pattern tool as a wizard** (what to repeat; Along a line or a curve / Round a point / On a face), a **pattern along any curve** (a link; count or pitch, free ends, closed curves, the pieces turn with the tangent), **Pick a point** and a suggested axis for the circular pattern; the mirror is no longer a choice of the pattern panel. D74.
- **Stretch across a plane**: a preview for solids; the plane by a click on a flat face is tested.
- **A conversion of a mesh that fails fails fast**: an organic model is told so in a few seconds (the cat of 493 772 triangles: 2.2 s instead of 87 s), a solid of more than 30 000 faces is refused at once, a part with details as small as the accuracy (body-edc.stl, 30 848 triangles) is made (wires were put together by `BRepBuilderAPI_MakeWire`, which replaced edges by copies; the flat route also tries a finer accuracy), parts that touch along an edge are separated and a solid is made of each piece (LPcatBP.stl), the window shows what the conversion is doing; the check offers *Separate the parts that touch*. D70.
- The pieces of the right button: up to 100 pieces inside a circle, with a field **Pieces** in the diameter box (Tab, type the number).
- The files that were imported (STL, 3MF) are in the list of the recent files; a click imports them again.
- Window tests t52 to t59; `pull_fixes`, `path_pattern`, `mesh_conversion_rules`, `pinches` and the unit tests of `snapcurves`.
- **Shell (O)**: a body made hollow: click the faces that disappear (Ctrl or Shift adds; none makes a closed hollow body), the wall thickness, inwards, outwards or both ways, a live preview, Enter; **thicken single walls**; a link whose thickness and openings are changed later in its panel. Text, holes and pins that are thinner than the wall are taken off for the shell and put back (a text engraved 0.6 mm into a 2 mm wall stays). Works on solids, also those converted from STL; for a mesh the status line says to convert it first. `docs/SHELL_AND_TEXT.md`, D75.
- **Text (G)**: text raised from a flat face of a body or engraved into it, on a flat wall of a mesh (Manifold) or into a sketch: the words, four bundled fonts (Liberation Sans, Liberation Serif, Hack, DejaVu Sans; licences in `THIRD-PARTY-LICENSES`), height of the capitals, bold, italic, alignment, turn, letter spacing, depth; Czech and other accented letters; the holes of letters stay holes; on a body it is a link that is changed later (also under a shell). New crate `rolidium-text`. Script words `shell` and `text`.
- **A sketch pattern wizard**: T and B work in a sketch; what to repeat (a click, Ctrl, Shift, a rectangle), the three ways, the guide; "all the shapes" is a choice in the panel. **S in a sketch** chooses shapes and stays in the sketch. **Ctrl + click on a body** adds it to the chosen bodies. D76.
- **A pattern along a curve keeps the curve** (a curve, a chain of a sketch, edges of a body): the pieces move when it changes. **A hole of a mesh is closed by pulling it to nothing**, a pin is taken off (Manifold). The hole that is moved and Pick a point snap to crossings, quadrants and end points. D77.
- Window tests t60 (the sketch wizard, no stale preview), t61 (Ctrl + click on bodies), t62 (shell), t63 (text); tests `shell` of the kernel, `shell_text` of the document, `rolidium-text`.
- **The pattern along a curve puts the pieces on the curve itself** (a line over its whole length, an arc only on the arc, the perimeter of a rectangle or a polygon as one chain, a circle); the chain or only the one shape that was clicked; a piece at the start and at the end, free distances at the ends, turning with the tangent; the same in a sketch and in 3D; with an arc as the guide "round a point" spreads the pieces over the arc, not the whole circle. Window tests t64 (sketch) and t65 (3D).
- **Text is quick**: the outlines are the curves of the font (a smooth run of curves is one B-spline, so a side of a letter is one face), one compound and one boolean, no unifying: 90 letters at 17 mm engraved 1 mm took 97 s and made a body of 10 909 faces; now they take 3 to 4 s and make 859 faces (the same volume within 1 %). The calculation runs in the background with the progress overlay and Cancel.
- **The window stays quick for bodies of many faces**: what the kernel needed seconds for on the window thread (the edges a round also treats, the rounds a body has, its box and volume) is worked out on threads; the pick of edges looks at boxes on the screen that are made once for a view, and nothing is picked while the view is turned. Median work of the window 23.6 ms to 6.1 ms and of the pointer 18.4 ms to 0.4 ms on a body of 5 839 faces (debug build, busy machine). Window test t67; `ROLIDIUM_FRAME_LOG` names the dearest native calls.
- **X-ray (Q) and Section (Y)**: every body half transparent with all its edges; a section by a plane (X, Y, Z or a flat face, a slider and a typed position, the other side) that cuts only the picture and fills the cut with colour; with every tool; the Shell turns a section on by itself to show the walls; `render ... xray section x 20 [flip]` in the script. Window test t66.
- **Shell, clearer**: a click on a wall opens it at once; "Removed walls: N"; a closed hollow body is a choice; the inner and the outer edges can be rounded with a radius; **Round**: the size can be typed before an edge is clicked (field in the Edges block), the field next to the edge says Radius or Distance (t68); a text is laid out to read from left to right in the view.
- **A fault inside Open CASCADE ends the call, not the program** (Linux): the signal is turned into an error and the program says to save and restart; before every heavy operation the log has a line with its name and parameters (the summary of the report shows the last ones); a stress test of the shell found a real fault (a round as big as the wall) and it is avoided. D78.
- **Shell**: *Open (without the wall I clicked) | Closed hollow* at the top of the panel, *Keep the wall*; no section for an open shell, a section parallel to the clicked wall for a closed one and while the walls are thickened; the walls round close holes are pipes that become one wall where they meet, the largest wall that works is told; rounds of the inner and the outer edges with *The largest that fits*; an outward shell with an opening can be rounded. D79.
- **Round**: the largest radius that works is offered as a button (*Use X mm*) and as a mode (*The largest that fits*).
- **Section and X-ray**: what a tool turned on is given back when the tool ends, a new or an opened file has neither, the curves and regions of sketches are not cut, a label in the view says that a section is on; **X-ray of one body** and **colours of bodies and faces** (right button menu of a body, saved in the file, D80); a sketch started from the 3D view turns the view square to its plane.
- **Up to** takes every selected face to the target, each by its own distance, in one step of Undo; a refusal names the face.
- **Trim (Z)** in a sketch: a click or a drag removes the pieces between the nearest crossings; rectangles fall apart into their sides.
- **Labels in the view** (hints, names of snaps, distances) have a dark box with a border so that they can be read on a light face.
- **Messages of the kernel and the document are translated** in all languages (a test finds one without a translation), a click without a drag makes no shape and says nothing.
- **The F12 panel no longer counts the wait for the frame rate ceiling as work** (D81); the pattern along an arc counts a shape that stands on the curve as one of the pieces.
- Window tests t69 to t74; `crash`, `shell_holes`, `pull_each`, `colors` tests, the trim tests of `rolidium-sketch`.

### Fixed
- A preview of a pattern of sketch shapes stayed on the screen after Ctrl+Z and after a new document until the next zoom; every temporary drawing is made again when what it depends on changes.
- A pull of a wall next to rounds that could not be made again after the pull ended with "The round could not be made cleanly"; the wall is now moved without the rounds and the notice says so.
- A region of a sketch on a plane that belongs to no body, pulled inwards in Auto, did nothing ("nothing to add"): it now cuts a pocket of that depth; in Cut a pull that goes away from the body is turned round (the circle on the base plane above a mesh now cuts it).

- **Shell, the preview (D82):** while the preview of a shell is shown the body it is made from is **not drawn** (it was drawn under the preview, and its top wall, tinted by the selection, lay over the opening as orange and blue stripes); the wall that is taken away is **outlined**, not filled, and so is the wall under the pointer (the one a click takes away). A click or the pointer picks only what is **seen**: a wall that the result has not got is not under the pointer, and nothing behind the part a section cuts away is picked (that was the flicker of the walls in the closed hollow body with the section: the pointer jumped between the original and the preview, which lie in the same place). The remarks that need no reaction ("the walls round 8 holes are pipes", "8 holes were taken off and put back") go to the log only.
- **A tool ends and its drawings go (D83):** a new or an opened document, an import, Undo, Redo and Esc end the tool that is on and take away its preview, its profile and its path and its panel, in one place (`end_tools`). A sweep that was left open drew its old preview over the new document and over an imported body.
- **Sweep along a path that lies in the plane of the profile** (a chord of the profile itself, for one) is refused with a message before anything is calculated or drawn.
- **Trim:** a cut at the start angle of a circle is a cut like any other (a line through the centre divides the circle into two halves; before, the whole circle was offered), the end of a shape that lies on a curve (also by a hair outside it) and a tangent divide it like a crossing.
- **Labels beside the cursor do not lie on each other:** a label that would cover another one or a field is drawn under it. The names of the steps of Undo and the texts that say a command was done ("Colour", "Hole diameter"...) are translated, and the test of the untranslated texts looks for them.

- **The open shell stayed closed (D84):** after Apply the closed body was drawn for as long as the command took, and in one case for good: dropping the preview asked for the display meshes of the document as they were before the command, and the answer, which came after the result, put the closed body back over the open shell (the document was right, the picture was not). A request for meshes is not made while a command runs, an answer for an older document is not shown, the preview stays until the result is drawn, and Apply with a document that is still busy keeps the panel. The probe says the volume of the mesh that is drawn; window tests t78 and t79.
- **Shell, any wall that leaves a cavity (D84):** Open Cascade answered a wall above 4 mm of a box with close holes with the body unchanged (valid, so it was shown as a shell); that is a failure now and the way with the holes taken off is tried, with the walls round the holes also for a wall that grows outwards and both ways. The largest wall is told only when no cavity is left. A box with eight holes: walls from 0.5 mm to 13.8 mm inwards (the limit of the holes), any wall outwards and both ways; the body of the file of the person who tested: walls from 0.5 mm to 58 mm (closed: 59.5 mm, open: about 69 mm), where 8 mm was the limit.
- **A document of more than six meshes found the walls and holes of its meshes over and over:** the list of the regions kept six, so every new one pushed another out and the search never ended (found by the test of the private STL files, which now has seven); the list keeps every mesh the document has, and drops the one nothing else holds.
- **A panel closed with its cross comes back:** the panel of the sizes of a face (Pull) closed with its cross shows again when a tool is chosen (key, button, another tool and back) and when a face is selected again; window test t80.
- **A mesh that does not convert whole keeps its round faces (D85):** the default accuracy of the conversion is 0.05 mm (the points of that mesh lie up to 0.046 mm from the surfaces they belong to, so 0.02 mm found hardly any cylinder), and a face the kernel does not make as the mesh says is made of flat faces while the rest of the part keeps its round faces (the conversion is tried again, up to five times). A turned part of 60 626 triangles: 2 105 faces instead of 11 773 (229 round ones instead of 102), 34 s instead of 52 s; a part of small details (30 848 triangles): 1 642 faces instead of 10 564, 13.6 s instead of 45.6 s, a pull 6.4 s instead of 22 s. **Not reached:** tens of faces for the turned part (it has about 240 small cylinders in a grip and a thread), seconds, and a pull under a second (on that part a pull takes more than a minute now, where the flat body needed 21 s); one small mesh (3 492 triangles) came out with more faces at 0.05 mm than at 0.02 mm. The table is in D85.
- **A long calculation is cancelled in under a second:** Cancel and Esc on a pull of a wall of a converted part (2 105 faces) used to leave "Cancelling…" for minutes, because the removal of faces (Defeaturing), the hollowing of a body, the sewing and the sections did not look at the cancel flag; they do now, and the integral of the volume, which cannot be stopped, runs on a thread of its own and a cancelled call does not wait for it. The cancelled pull of the converted turned part ends 0.0 s after the request (it took more than 180 s), the document is as it was. Window test t81.
- **Texts in English in the Czech window:** a message with numbers could lose to a more general pattern of the translation file ("{}: {} mm" took "Deviation from the original: largest … mm, mean … mm"); the pattern with the most fixed text wins now. The messages that are put together from parts are translated in every language (the number of triangles that is not possible when simplifying a mesh, "no way worked within … s; the last one said: …" with the reason of the kernel inside it, the reading of 3MF files, the patching of holes), and the test of the translations looks for every `format!` text of the libraries and for the messages of the mesh library too (the mesh library was not looked at before).
- **A body made by a link had an empty box before its name** in the list of bodies (the chain character is in none of the fonts of the program); it is an arrow now, and a test checks that the marks of the lists exist in the fonts.
- **After a fault of the kernel was caught** the window offers to save a copy of the document in a new file (`name-recovered.rolidium` next to the document, never over an existing file; the original is not touched, and the document keeps its own file name). Window test t82.

### Known issues
- **Converting an STL file to a solid is experimental.** A part with many small round details (a turned part with a knurled ring and a thread is about 2 000 faces) converts in tens of seconds, and a pull or a hole on such a solid can take a minute or more (it can be cancelled). **Tip:** simplify a big mesh to 10 to 15 % of its triangles (*Simplify the mesh*) before converting it; the conversion is then quick and the solid is usable.
- **On Windows the program does not yet turn a fault inside the kernel into an error** (Linux does, see above); a crash of the kernel ends the program there. Save often (autosave is on).
- Tori with a small major radius (the round at the bottom of a pocket whose corner radius is about the round's radius) stay flat strips after a conversion; the rest of the part is real faces.
- A cut through a mesh of 500 000 triangles takes about 3 s on a busy machine (the library runs on one core: the parallel build with oneTBB was looked at and not made).
- A stretch by a negative distance needs the cross-section to be the same along the removed layer; the preview of a stretch of a solid is made for bodies of up to 150 faces.
- The rounds and pockets (other than round holes and pins) are not taken off for a shell: a shell that is stopped by them fails with the reason. A text sits on flat faces only; kerning, SVG import and fonts of the system are not there.
- A pull of a wall next to rounds that cannot be taken out is done as a plain pull (the rounds are not followed) and the notice says so; the exact sequence of the report (a round, then Up to twice on 5inchCase.stl) was not reproduced: a sweep of pulls after a round shows refusals of other kinds (the body would split, an invalid solid) that are not mended.
- (A mesh of small details now has its round faces, see D85.) A mesh made of small details used to become flat faces only: the round routes failed (sewing leaves open edges; 366 flat faces next to arcs of 0.4 to 1 mm get an area that differs from the mesh). The cause is narrowed down (`ROLIDIUM_DEBUG_SURFACES` lists the faces), not mended.

### Changed
- A sketch drawn on a wall of a mesh and pulled in mode Auto or Add is **joined to the mesh** (before it made a solid of its own); in mode Cut it is cut out of the mesh. Combine of a mesh with a solid no longer refuses; a merge of bodies that touch nothing says so.
- The Combine panel shows the names of meshes; the Selection panel of a mesh has the two new panels (Simplify the mesh, Stretch across a plane) above *Convert to a solid*.
- The version of `main` is 0.3.2; the notes of the unpublished 0.3.0 are in 0.3.1.

## [0.3.1] - 2026-11-26

### Changed
- **Pattern (`T`) and Mirror (`B`) by two clicks.** The tabs and the Pick buttons are gone. First the object (marked before and then the key, or the key and then a click; Ctrl+click adds bodies; a body, a group, a hole or a pin, a mesh), then one click that decides the kind: a circle, an arc, a round edge or a round or conical face means **round its centre** (6 pieces over 360 degrees), a straight line, edge or auxiliary axis means **a row along it** (3 pieces), a flat face means the **corners** (a hole or a pin) or a **grid** (anything else). For the Mirror tool a flat face, a straight edge, an axis or a line is the plane. The preview and the numbers start with the second click; **Enter** or a click on nothing applies, **Esc** cancels. The text at the cursor says what to click and what a click would do. A kind switch is in the panel; X, Y, Z (YZ, XZ, XY) start a pattern or a mirror when there is nothing to click; the direction as numbers and *Second piece here* are under *More*.

### Added
- **The right button multiplies a circle while it is drawn**, inside a closed shape (a face of a body, a rectangle or a polygon of the sketch) when the distances to the walls are shown: the diameter box says *Right button: more pieces*. Inside a rectangle or polygon a right click shows the same circle in all the corners with the same distances from the two nearest walls; inside a circle every right click adds a piece (2 to 10, evenly round the centre), Shift + right click takes one away. The left click draws them all as one step of Ctrl+Z, Esc draws nothing. Outside a closed shape the right button stops the drawing as before. Also in the quick sketch on a wall. (`AddEntities`; D64.)
- Window tests t43 to t47 (pattern round a pin in both orders, a row along a line, a grid, the right button inside a rectangle, a circle and in a quick sketch, mirror by two clicks).

### Fixed
- A right click while a shape is drawn in a sketch no longer opens the menu of the body under the pointer, which swallowed the next click.

## [0.3.0] - 2026-11-26 (not published; its content came out in 0.3.1)

The release contains everything planned for 0.2.2 (0.2.2 was not published). 0.3.0 itself was not published either: everything below was released in 0.3.1. Release notes for users (since 0.2.1): `dist/release-notes-0.3.1.md`.

### Added
- Holes and pins are things to repeat: click the round face of a hole (a counterbore, a countersink or a chamfer round the same axis belong to it) or of a pin with the Pattern (`T`) or Mirror (`B`) tool, and a row, a circle of copies or a mirror image is cut out of (or fused into) the same body; a hidden tool body is made from the round faces, the result is one link and one step of Undo. Also in `rolidium cli` and MCP: `repeat-feature`.
- Row: the direction can be typed as numbers (dx, dy, dz) as well as picked, and **Second piece here** takes the direction and the spacing from a click on the place of the second piece (`linear-pattern ... to x y z` in the script language).
- Pattern round an axis: the axis can be a round edge (its centre and normal); the copies can keep the orientation of the original (`keep`).
- Mirror: a straight edge gives the plane through its middle square to the edge; mirror of a hole into the same body.
- Into the corners of a face: a hole is copied into the four corners of a flat rectangular face with the distances from the two nearest edges that it has, or into a grid (columns x rows and a margin).
- The status line says in one sentence what to click next in the Pattern and Mirror tools. A short guide is in `docs/PATTERNS.md`.

- **Auxiliary axes** in a sketch: the tool `X` (a new shape, drawn dash-dotted) makes a line that forms no region and no part of a profile or a path; the switch "Auxiliary axis" in the right column turns a selected line into an axis and back. In the Pattern (`T`) and Mirror (`B`) tools a click on an axis or on any line of a sketch (no button) is the direction of a row, the axis of a circular pattern or the mirror plane (the plane through the line, square to the sketch); a click on a circle of a sketch is an axis square to it. In the sketch the panel of patterns and mirror takes a line or an axis ("From a line", "Mirror line"); a revolve can use an axis as its axis. `rolidium cli`: `axis x1 y1 x2 y2` (MCP `sketch_axis`) and `plane-of S N`, `axis-of S N`, `direction-of S N` in place of a plane, an axis and a direction.
- **Live distances to the two nearest straight edges** (also typed): while the centre of a circle is placed in a sketch, while a hole or a pin is dragged along its face (Select tool, drag the round face), and while the second piece of a row is placed, two dimensions to the two nearest straight edges or lines (the nearest, and the nearest that is not parallel to it) are drawn on the model. Typing a number (Tab switches the field, Enter confirms, Esc cancels) puts the place where the numbers say; the pointer snaps to equal distance from both edges and to the middle of an edge, with a mark. A selected circle of a sketch or a selected hole or pin shows the same two distances as fields in the right column; Enter moves it.
- A hole or a pin can be **moved** (`MoveFeature`; by dragging, by the fields, or `rolidium cli move-feature <face> dx dy dz` / `move-feature <face> edges d1 d2`, MCP `move_feature`): the hole is filled and cut out again at the new place, a hole that would leave the body is refused.
- **Into the corners (or a grid) follows the rectangle**: the link remembers the distances of the hole to the nearest edges and the rectangle (a flat face of the plate, or a rectangle of a sketch: pick it with a click). Pulling a side of the plate (also the one the original hole is near: the original moves too) or changing the rectangle of the sketch makes the pieces again with the same distances; the link stays and no question about removing it comes. The distances and the corners or the grid can be changed in the panel of the link. The tab "Into a face" is always in the Pattern tool, and the status line says to click the round face of a hole first.
- A click on the dot of the arrow of a row turns it to the next direction (X, Y, Z, -X, -Y, -Z); the dot still drags the spacing, and it is also there for a hole or a pin.
- Scripted window tests (`scripts/gui-tests.sh`, `scripts/gui_tests/`): the real window is driven with synthetic mouse and keyboard events in a virtual X server and what the program says about itself is read from a probe file (`ROLIDIUM_PROBE`, only when the variable is set); each test saves screenshots into `target/gui-shots/`.
- The usual number of pieces follows the kind: 3 in a row, 6 round an axis.

- **Drawing in a sketch in both ways**: click and click (as before), or press at the first point, drag and release at the last. A movement of less than 4 physical pixels between the press and the release is a click, however long the button is held. Line, auxiliary axis, rectangle, circle and arc; the live distances to the edges work in both ways; the status line names both. The program no longer relies on the click of the window library (it is lost when the button is held longer than 0.8 s), and after every press, release and key one more frame is drawn, so that the status line and the panels (drawn before the model area) never lag behind a click when the pointer does not move (report Y2Y5-DPKA, Windows 11, scale 2,25).
- **Shapes of a sketch are dragged with the mouse** (Select tool, also in the sketch mode with no drawing tool): a circle or an arc by its centre (it moves) or its rim (the radius, a diameter can be typed), a line by its middle (it moves) or an end, a rectangle by a corner or a side. While a point moves the live distances to the nearest edges are shown and can be typed over (Tab, Enter, Esc); a drag is one command, one Undo takes it back, and a loft, a sweep or a pattern into the corners of the rectangle that uses the shape is made again.
- A hole or a pin stays selected after it was moved (by dragging, by the fields or by typed numbers), so it can be dragged or changed in the panel at once.
- Window tests t12 to t17: the scale of the interface 1.0, 1.5, 2.25 and 3.0 (the window of 1280 x 800 points, 2880 x 1800 pixels at 2.25), drawing by click and by drag, a frame after every click and the first click into a window that was never focused, dragging of shapes with Undo, the corners that follow a dragged rectangle, and the selection after a move of a hole.

- **A click is made for the place it was made at.** What is under the pointer is found on the processor (the nearest triangle, through the box hierarchy of each mesh) at every press, release, click, double click and start of a drag (at the place where the button went down), and on every frame when the shown meshes are under 300 000 triangles. Before, the click used the read-back of the graphics card, which answers for the place the pointer was a few frames ago: a click made at once after a move was skipped or hit the old place (more often with a big window, a high interface scale or a slow drawing). Window tests t18 make 50 fast clicks at the scales 1.0 and 2.25 and in a window of 2880 x 1800: none is lost, none takes another place (with `ROLIDIUM_ASYNC_PICK=1`, the old behaviour, they fail).

- **Meshes: the third round** (tests of 0.3.0-dev.158, D63). **A mesh can be made a solid** (a B-rep body, so that every tool works on it): the button **Convert to solid** in the Selection panel of a mesh (accuracy 0.02 mm, "Round the sizes", "Keep the original mesh, hidden"; in the background, Esc stops it, one step of Undo, a failure leaves the mesh and says why) and the choice **Import as: mesh / solid** in the import dialog, with advice from the share of the surface that is flat (a solid for technical parts, a mesh for organic and big ones, with an estimate of the time). The triangles are grouped into flat faces within the accuracy, every face gets its outline and holes from the vertices of the mesh, and the faces share their edges, so they close into a valid solid of the volume of the mesh (a face that is not flat enough is made of its triangles; a mesh with loose joints is mended on a copy; holes and edges of more than two faces are refused with a sentence). The panel of the solid says the faces by kind, what is not a flat piece, the largest deviation, the volume against the mesh and the time. **Not done:** round surfaces are not fitted with cylinders, cones, spheres and tori, so holes and fillets come out as flat strips (no change of a diameter or a radius on a converted solid), and booleans on meshes (a cut through a mesh) are not there. **Bugs of the second round:** the normal of a wall of a mesh is the mean of the normals of its triangles (area weighted) and never a sign from a fit; every way to pull a wall of a mesh (mouse, a number, Up to, the distance to the opposite wall) goes through one check, which now also refuses a move that pushes the mesh through another part of itself (a floor pushed through the bottom of a tray made overlapping triangles that flickered) and says how far it can go ("The wall can be moved 1 mm down at most"); the diameter of a round face is shown once in the Selection panel; the direction of an axis that points at the viewer (Move and Pull with the mouse) is taken from the longer piece of the axis, not "up". Window tests t39 to t42: the arrows of Move and the pull with the mouse move the body the way the pointer goes from above, below, behind, the side and after a turn of 180 degrees (30 cases, none went the other way), a tray with a floor of 1 mm, the conversion.
- **Meshes: the second round** (user tests of 0.3.0-dev.143, D62). **The facets of a coarse round surface are one surface**: neighbouring flat strips whose normals are square to a common axis, whose edges are parallel to it and whose points lie on a circle (8 to 24 strips round, also finer ones that are still flat; also a part of a circle, a rounded edge) are one round surface with a diameter and an axis, not dozens of narrow walls; the diameter is changed in the panel like that of a hole, the flat end is pulled along the axis. **A pull that cannot be made says so before it is made**: the preview of a wall of a mesh that cannot be moved (a neighbour that is not square, a mesh with holes, a move through the opposite wall, a mesh that would cut through itself) is a red outline without the prism and the reason stands at the cursor. **"Move anyway, the neighbouring walls slant"** in the panel moves a wall whose neighbours slope (a slope, a bevel): the triangles next to it are stretched; the mesh is checked not to cut through itself first. **The check of a mesh in plain words**: what it found ("The mesh has 12 loose joints (points that lie next to each other were not joined)", "8 triangles face inwards", edges of more than two faces with the note that slicers usually cope), a button only for a problem it can repair ("Join the loose joints", "Turn them outwards"), one sentence about what a repair did (no error, also when nothing was to do), "The mesh is fine for printing" when it is; the result and the panel stay (the check can be repeated, the scale works at once, the mesh stays selected after a repair or a scale; before, the panel was dead until the body was clicked again). The same in the import dialog. **The sizes of a selected body**: X, Y and Z of its box are drawn round a body or mesh selected as a body (Select tool; off in the settings); a click on a size opens it for typing: one flat wall at the end is moved (a solid keeps its rounds, a mesh stretches its neighbours; the end at the negative side stays, "Symmetric about the centre" keeps the middle), else the body is scaled in that direction with the warning that circles become ellipses; "Keep the proportions" scales all three directions; several bodies are scaled as a whole (new command `ScaleBodies`, `Solid::scaled`). **A quick sketch from the 3D view**: a drawing tool chosen with no sketch open (button, or `R`, `C`, `A`, `X`, `Shift+L`; `L` is still Loft there) asks for a face (a flat face of a solid, a flat wall of a mesh, the base plane) with a grid on the face under the cursor; one click starts the sketch and puts the first point (the centre of a circle) at the click, the view does not turn (`V` turns it), Esc ends the sketch and the view comes back. The hole of a mesh stays selected after its diameter changed. **Big meshes**: the display of an edit is patched (only the moved vertices and the faces touched are made again) and Undo finds the display it had, also on the graphics card; the numbers are in D62. **3MF import** (geometry only): every object of the build is a mesh, the transforms of the build and of the components and the unit of the file are applied; button and drop. Window tests t33 to t38.
- **Triangle meshes (STL).** New crate `rolidium-mesh`: STL import (binary and ASCII, the vertices are welded) with units (millimetres, inches, a scale of your own), a check (open edges, normals that disagree, non-manifold edges, degenerate triangles, loose pieces, inside out) with the repairs "join vertices" (also across the borders of a grid) and "turn the normals", the recognition of planar walls and round holes or pins (the flat spots of a smooth surface or of a scan are no walls), the pull of a planar wall (the neighbouring walls stretch; refused with the reason when they are not square to it) and the change of the diameter of a hole, move, turn, mirror, scale (also uneven) and repeat, a compact saved form and export as STL. D60 has the comparison with conversion to B-rep; `rolidium cli` and MCP have `import-stl`, `mesh-info`, `mesh-check`, `mesh-repair`, `mesh-regions`, `mesh-pull`, `mesh-hole`, `mesh-undo`, `mesh-redo`, `mesh-scale`, `mesh-move`, `mesh-rotate`, `mesh-mirror`, `mesh-pattern`, `mesh-to-doc`, `export-mesh-stl`, `mesh-save`, `mesh-open`. Examples in `examples/stl/` (CC0), guide in `docs/MESH.md`.
- **A mesh in the window and in the document** (D61). **Import STL** (File block) or **drop** one or several STL files into the window: a dialog with the size, the units (millimetres, inches, a scale of your own), the check and the repairs. A mesh is a body of its own kind (▦ in the list, with its triangles): select, hide, rename, group, delete, Undo. The walls and holes are found in the background with a progress window and Cancel; then the pointer over a wall or a hole lights it, a click selects it and the panel gives the area and the distance to the opposite wall or the diameter. **Pull (P)** a flat wall (live preview, typed distance), the **diameter** of a hole, **Move** (M), **Mirror** (B), **Pattern** (T) and **Scale** (also uneven) of the whole mesh, **a sketch on a flat wall** (what is pulled is a new solid); a round, a chamfer or a join with a solid are refused with a sentence. Mesh and solids export as one STL (or only the selected ones). The mesh is saved in the `.rolidium` file in a compact form: **format version 2** (a file without a mesh stays version 1; a program of 0.2.1 refuses the file with a clear sentence and does not change it), see `docs/FILE-FORMAT.md`. Window tests t19 to t32 (import by drop with units and repairs, walls and holes under the pointer, pull by number and by mouse, hole diameter, save and open, move/mirror/pattern/scale, list, export, a sketch on a wall, Cancel of the search, the refusals, the files of a private test directory) and the speed tests t27 and t29 with meshes of 2 million triangles; the self-test has steps for a mesh.
- Version 0.3.0 on `main`: development builds say `0.3.0-dev.N`, the .deb `0.3.0~dev.N.g<hash>`; the order `0.2.1 < 0.2.2 < 0.3.0~dev.N < 0.3.0` is tested against dpkg (D50).

### Fixed
- `rolidium cli render` no longer draws hidden bodies (the tools of holes that a pattern repeats).
- A click that was lost or landed on another body (the picking of the graphics card answered late), a slow click in a sketch, a pull of a wall of a mesh through the opposite part of the mesh (triangles that cross), the normal of a wall of a mesh from one triangle, the direction of a move along an axis that points at the viewer, the diameter shown twice for a round surface of a mesh.

### Not yet
- A pull of a side parallel to the face the corners follow (a change of the thickness of the plate) is refused as a hand edit of a derived body: the tools of the holes would no longer reach through. A circle of a sketch cannot be copied into the corners of a rectangle of a sketch (the shapes of a sketch have no history; use the pattern of the sketch). The distances of a circle in a sketch are measured to straight edges and lines only.

## [0.2.1] - 2026-11-23

### Added
- The frame of the window is profiled by part (`prof.rs`: toolbar, left column, viewport, panels, ticks, native calls on the window thread); the F12 panel shows the three dearest parts and `ROLIDIUM_FRAME_LOG` writes all of them. The profile found that a body with hundreds of swept faces made the window ask the kernel for its bounding box at every frame (about 0.85 s each): the box is now found once, on the worker, and kept with the solid (the work of the window per frame with a cone, a thread of 40 turns and a sweep link: 2.4 ms, before about 840 ms in the same scene).
- The base mesh of a thin wire follows the size of the part on the screen, not the radius of the wire: a thread of 40 turns has 44 000 triangles instead of 263 000 (0.7 s instead of 1.8 s), 100 turns 34 000 instead of 658 000 (1.2 s instead of 5.0 s); the finer mesh comes when the camera comes close.
- A helix made on a cylindrical or conical face remembers the height of the face (`AddCurveOnFace`, saved in the file as `limit_height`): in the Selection panel the turns change the pitch (a "Calculate" switch as in the tool), the height stays, radius and cone angle are those of the face, and nothing can leave the face. A free helix is limited only by the general limit of turns.
- A sweep that is expected to take more than 5 s asks when Apply is pressed (a dialog with the estimated time and the faces and the buttons Create and Cancel); the estimate follows the length of the path and, weakly, the radius of the wire.
- The end faces of a loft follow their profile: selecting one shows its diameter (the circle of the sketch) and changes it, pulling it (`P`) moves the sketch along the normal, moving it (`M`) moves the sketch in any direction (a slanting frustum), and each is one step of Undo; the link is not asked about. A loft of two coaxial circles is a real cone or cylinder, and of similar polygons has flat sides. A cone, frustum or cylinder (also from a STEP file or without the link) changes the diameter of an end (the other end keeps its diameter, or with "Keep the angle" follows) and is extended or shortened with its angle when an end is pulled. See D56.
- The paths of curves and the preview of a helix are calculated on other threads; a sweep that is expected to take more than 5 s (an estimate from the length of the path and the size of the profile, no longer a number of turns) asks for confirmation. The memory guard also works on Windows.
- Rounds and chamfers are recognised from the geometry (also in a body read from a STEP file), and the face next to them moves with them: a pull (`P`), a move (`M`), the field "Distance to the opposite face" and a negative pull (shrinking) take the rounds and chamfers of the face along with the same radius, without a prism growing out of the face and without extra edges; if the rounds do not fit the new shape nothing changes and the status line says why. The size of a round or chamfer can be changed, or set to 0 to make the edge sharp again, for any number of edges (also rounds made one after another at a corner, and all twelve edges of a cube); a check box "Whole chain" changes all touching rounds of the same size. A chamfer is recognised by a heuristic (a narrow strip between two faces); see D55.
- A test of the scale of the STL export: `examples/scale-check/cube-20.txt` (CC0) makes a cube of 20 mm for `rolidium cli`, `scripts/stl-scale-check.sh` (also in `--selftest` and `cargo test -p rolidium-cli --test stl_scale`) reads the binary and ASCII file back with its own parser and prints the expected and the measured bounding box (20 x 20 x 20 mm to 0.001 mm).
- Patterns (`T`, `rolidium cli linear-pattern` and `circular-pattern`, MCP the same): a body repeated along a line (a direction from an axis, an edge or a face, count and spacing or count and total length, an optional second direction for a grid) or around an axis (an axis, an edge or the axis of a round face; count and angle, or a full circle). The result is new bodies, an addition to a body or a cut out of a body. A translucent preview with the number of pieces, a handle in the view for the spacing, and pieces that overlap or lie outside are shown in red with a message.
- Mirror (`B`, `mirror`): a body by a base plane, the plane of a sketch or a flat face (with an offset), the body itself or with the original kept, merged with the original into one body, or as a live mirror. Mirror and patterns of the shapes of a sketch (`sketch-pattern`, `sketch-mirror`).
- Links: a pattern or a live mirror is an object of the document that remembers its source, parameters and bodies. It is listed in the right column and its numbers can be changed (a live preview, one step of Undo). Editing the source recalculates the pieces (only the pieces that depend on it); a hand edit of a derived body asks whether to remove the link first; "Remove the link" keeps the bodies, "Delete with its bodies" removes them; a failed recalculation keeps the last good result and says why. Links are saved in the `.rolidium` file (`docs/FILE-FORMAT.md`; older files open unchanged).
- Groups of bodies in the right column: made from the marked bodies (Ctrl+G), nested, renamed (F2 or a double click), moved by dragging, shown and hidden together, a click marks all their bodies; saved in the file. In `rolidium cli` and MCP: `group`, `ungroup`, `move-to-group`.
- Builds that are not exactly a tagged release say `-dev.<N>` in the version (the .deb is `0.2.1~dev.<N>.g<hash>`, so every build is higher than the one before and lower than the release); `scripts/package.sh dev` makes packages for testing into `dist/dev/`.
- The helix tool follows a click on a conical face: the axis of the cone, the start on the lower rim of the face, the height of the face, the diameter of the cone there and its angle (a cone narrowing up or down); on a cylindrical face the height of the face as well. The cone angle of a helix may be negative (the cone narrows along the axis).
- Sizes of a selected sketch shape as fields in the right column and in the panel next to the shape: circle (diameter, centre), rectangle (width, height), line (length, angle), arc (radius, angle). A second click on the selected shape (or a double click) puts the cursor into the field next to it; the right column says that a body made from the sketch does not change. The diameter of a hole, a pin or a round face is shown in the Selection panel.
- Settings: a slider "Brightness" moves the grey of the panels and of the model area in both appearances (a button returns it to the default); the light appearance is a light grey and not white, and the model area follows it. Text, icons and the traffic light keep their contrast (WCAG AA) over the whole slider, the grid and the axes are drawn for the lightness of the background.
- A pattern that cuts out of a body takes out all its pieces in one operation (12 holes round a plate: from 1090 ms to a fraction of it, see the table in the report of the development).
- `rolidium cli times`: rows for a circular pattern of 12 holes, for the recalculation of a pattern of 50 pieces after the source changed, and for a mirror with merge.

- Loft (`L`) and Sweep (`W`) are links: the body remembers its profiles (regions of sketches, faces, edge loops) and its path (a curve, a chain of a sketch or edges) and is made again when a source changes: the diameter of a circle of a sketch, a move of a sketch (`MoveSketch`), another helix (`EditCurve`). The sketches the body was made from are kept and hidden (Delete link shows them again). The Selection panel of the body names the sources with buttons to select them and to edit a sketch in the sketch mode; a helix is changed by its numbers in the panel. A selected face of such a body says in one sentence why it has no size of its own and offers the source profile. A hand edit of the body asks as with the other links; saved in the file. `Command::Loft` and `Command::Sweep` of the scripts stay as they were (they consume the sketch).
- The tool Move sketch plane turns the view smoothly into the isometric one while it works, and back square to the plane when it ends (a click or a drag interrupts the turn).
- Settings: the ceiling of the frame rate (by the monitor, 30, 60, 120, unlimited); the diagnostic panel (F12) shows it, the way the frames are handed to the screen, the number of frames drawn and who asked for the last one. The panel lies inside the model area (lower left by default), can be dragged and remembers its place.

### Fixed
- Changing the turns of a helix in the Selection panel did not change the body made along it (a sweep link): the body was made again but its mesh was not, so the old thread stayed on the screen. The edit is made on the worker now and the meshes of every body that changed are made again, whatever the command was.
- Zooming into a body no longer takes faces away: a finer mesh replaces the coarse mesh of a face only when it is complete (it has triangles and covers the area of the coarse one); otherwise the face stays as it was. A circle swept along a helix lost parts of its faces when the zoom went to a coarser tolerance.
- The window no longer draws frames at rest: the read-back of what is under the pointer was started again on every frame and kept the window repainting for as long as the pointer was over the model; the sketch mode and a running pull repainted for ever too.

- A deep zoom into a long curved body (a spring at 100x) could take minutes and tens of gigabytes: the estimate of the triangles started from the deflection the display had asked for, not the one the mesh really had. A pass now makes a face at most 4 times finer than it is (a deep zoom is a few quick passes), and the real deflection is kept for the next estimate.

- Tool Sketch plane (`N`, in the Sketch bar next to Move sketch plane): point at the end of a curve, a vertex, the centre of a round edge or a point of an edge and the plane that would be chosen is shown; the mouse wheel goes through the proposals (at the end of a helix the plane through its axis, the plane square to the curve and the plane square to the axis; then planes parallel to XY, XZ and YZ and a free plane), the status line names the one shown, a click starts a sketch on it (an empty open sketch moves to it). The free plane has three rings round the point that turn it in steps of 1, 5, 10 or 15 degrees and a panel with its angles to XY, XZ and YZ that can be typed; Enter chooses, Esc cancels. A sketch laid on the end of a curve remembers the end: when the curve changes (`EditCurve`: the pitch or the turns of a helix) the sketch moves with it and the sweep made from it is calculated again. The ends of the curves are marked (start green, end orange) while a sweep or this tool is active and for a selected curve.
- Settings: the ceiling "By the monitor", 30 and 60 use the present mode Fifo (every frame waits for the monitor); 120 and Unlimited use the mode without waiting. A change between the two groups takes effect after a restart (the window library does not let the program change the mode of the surface of a running window). The software ceiling keeps a deadline for the next frame instead of a pause after each frame and leaves a little room when the monitor also waits, so 60 no longer drops to 52.
- The diagnostic panel (F12) has a fixed width and a bar: the icon of moving (drag there), the title and a cross that closes it (as F12 does).

### Fixed (2)
- The thread of a thin wire on a big body (a circle of 1 mm swept along a helix on a cone of 40 mm) lost parts of its faces at some zoom and drew dashes: the coarse mesh was made for the size of the whole body, and a finer mesh that failed was asked for again and again (also the high load of the processor). A face is now meshed for its smallest feature (about a tenth of its smallest radius of curvature, with a finer angle, so a circle of the profile has 31 segments and the mesh covers 99 %); the faces of a long sweep keep the deflection they really got, and a face that cannot be made finer is not asked for again. A read-back of the pick that does not finish is given up after a few frames.

### Not yet
- STEP export of groups as an assembly structure: the prebuilt OpenCascade of the packages has no XCAF libraries, so groups are not written to STEP files (the bodies are).

## [0.2.0] - 2026-11-22

### Added
- Packages: a `.deb` for Debian, Ubuntu and Linux Mint (the program in `/usr/bin`, menu entry, icons, the type `application/x-rolidium`, Debian copyright file, the licences of the components in `/usr/share/doc/rolidium`) and an `.AppImage` (also starts without FUSE with `--appimage-extract-and-run`), next to the tar.gz and the Windows zip. `scripts/package.sh` makes all of them, the demos zip and the checksums with one command into `dist/release/`.
- `ROLIDIUM_PRESENTATION=1` leaves the label of software drawing and the name of the graphics card out of the status bar (for pictures of the window; see `docs/UI-STYLE.md`).
- Demo models (`examples/demos`, CC0): ten models from an electronics box to a CNC router with 338 bodies, built by scripts for `rolidium cli`, with a test that checks their bodies, volumes, that no two bodies overlap and that an assembly is one connected piece.
- Names of bodies: free text that is saved in the file, kept by operations (a copy has the same name, a merged body keeps the name of its target), renamed with F2 or a double click in the list (one step of Undo), given with `name "..."` when a body is made in `rolidium cli` and MCP, changed with the `rename` command and written to and read from STEP files.
- `rolidium --bench file.rolidium`: opens the file, times the first frame, turns the view for 5 seconds, prints the time of a frame (median and worst) with the graphics adapter and interface, writes it to the log and exits.
- Pull from a sketch and Revolve have the mode `new` (a body of its own, even where it touches another body) in `rolidium cli` and MCP; `export-step` and `export-stl` write all bodies unless `body N` is given.
- First steps: a new empty document starts in a sketch on the XY plane with the Circle tool; the isometric view is shown for half a second
  at the start, then it turns square to the plane. A guide of short hints leads to the first body (draw, press P, pull, how to turn and
  move the view, drawing on a face); hints can be closed, the guide switched off and run again from the About window; the progress is remembered.
- Fill (`F`, `rolidium cli fill`, MCP `fill_loop`): a closed flat loop of edges of a body, sketch lines or a 3D line becomes a region with
  the exact geometry, and Pull starts with it (closing a hole, a plug).
- Join ends (`J`, `rolidium cli join-ends`, MCP `join_ends`): free ends of lines, arcs and 3D lines closer than a gap are connected from
  the closest pairs (tiny gaps welded), with a live preview and one step of Undo.
- Cut mode of a sketch on a plane takes the volume out of the bodies it overlaps (holes and pockets without a Combine).
- The display follows the zoom: the display mesh is made again in the background (with inertia) so that a circle across the window deviates
  less than half a pixel; a cap of triangles protects big models; STL export, measurement and the kernel are not affected.
- Settings: a new document starts with a sketch, the guide, and the largest gap of Join ends (remembered).
- One program with three modes (window, `cli`, `mcp`) instead of three programs: one copy of the geometry kernel in the package, so the
  package is much smaller. `rolidium mcp-config` prints ready-made commands to connect the MCP server to a client.

- Speed in a big document: an operation, Undo or Redo makes the display meshes only of the bodies that changed (a document of 340 bodies took seconds for every small operation), the graphics card keeps the buffers of the others, and the autosave has a thread of its own. `rolidium cli times` has the stages of a small operation in a big document next to the same operation on the body alone, and a test guards the ratio.
- Several cores: the display meshes of many bodies, the reading of the bodies of a file and the booleans of the kernel use more threads (one per core less one by default; Settings: Auto, 1, 2, 4, 8; the variable `ROLIDIUM_THREADS`, also for `cli` and `mcp`). Bodies that share data in the kernel are never worked on at the same time; a test compares the results for 1, 2, 4 and 8 threads.
- The list of bodies on the right marks the bodies picked in the model and scrolls to the last one.
- The Pull panel has the mode New body for a region of a sketch.

- Web and support forum: the About window links to rolidium.com and rolidium.com/forum (also in the README); the links open in the browser of the system.
- Notice of a new version, **opt-in**: a small card at the first start asks (Yes / No; until the answer the program does not use the network); then once a day, in the background, with a limit of 5 seconds, one GET to
  rolidium.com with the version, the system name and main number and the architecture, nothing else. A newer version is offered with *Download* (the fixed download page in the browser; nothing is downloaded or started) and *Skip this version*. Settings has the switch and the exact text of the question. `cli`, `mcp`, `--selftest`, `--bench`, `--diagnose` and `ROLIDIUM_OFFLINE=1` never do it.
- On Windows the summary of the diagnostics (processor model, physical cores, memory, version of the system) and the question about a new version read the facts with system calls and the registry: no other program is started and no console window can flash up. A fact that cannot be found is "not reported".
- Sending diagnostics, only on request: the panel *Report a bug or an idea* at the bottom of the right column (Bug or Idea, a text up to 1000 characters, an optional e-mail, the diagnostics and a picture of the program's own window attached by default to a bug and not to an idea (the picture is taken with eframe's screenshot request when the row is clicked, before the panel opens, kept in memory, at most 1600 pixels, made smaller if the zip would pass 2 MB; *Take again* hides the panel for it; it shows the model and the body names, which the text now says), an idea needs a text, a bug without text goes only with the diagnostics; *Show what is sent* lists every file, each with a check box (a file switched off is neither sent nor saved, `summary.txt` always goes, the choice is remembered, and has the picture of the window (`window.png`, first); the diagnostics of the panel are made in the background only from what is in memory or read without waiting (no child process, no other graphics interface, no disk walk, no network), every step has a limit and is logged with its length, the whole takes about 2 seconds at most and after 5 seconds the panel offers to send without the diagnostics; the test scenes of all graphics interfaces are only in *About > Save diagnostics* (now with a time limit and Cancel) and `--diagnose`; the field for the text is always visible and only the lower part of the panel scrolls; after a crash the panel opens by itself with a note). Nothing is sent before Send. The diagnostics start with a readable summary (graphics card, driver, interface, software drawing, processor, cores, threads, memory, system, window). The diagnostic files hold no models and no model names (the picture of the window does show what is in the window), the home folder is `~`; the report number is shown. When the server does not answer, the zip can be saved and sent by e-mail. See `docs/PRIVACY.md`.
- The network code is one small crate (`rolidium-net`, `ureq` with rustls, no async runtime). New licence in the list of third-party components: webpki-roots (CDLA-Permissive-2.0). Compared with the build before this change the Linux package is 4.5 MB larger (34.9 MB) and the Windows package 4.5 MB larger (31.7 MB): the Linux program grew by 2.5 MB (it includes everything of this change, the TLS library and the list of root certificates among it) and the router file of its author (3.4 MB) is in the examples.
- `rolidium-cli times machine` and `times open` show where the time of a small operation and of opening a big document goes, and which part runs one thread at a time.
- The self test covers: the list of bodies marking and scrolling to a body picked at the end of a long list, the view staying at a sketch drawn far from the origin when Pull is chosen, and a hole of 6 mm in a plate with a hundred holes in a document of 300 bodies (it fails on the program before the fix).
- The demo 10 (the router) is the model of its author, worked on by hand from the script's base (`10-cnc-router-base`); `scripts/refresh-machine.sh` makes its outputs again.

### Fixed
- The list of bodies on the right could not be scrolled: with hundreds of bodies the rest of the list was cut off.
- A hole in a plate that has many holes stayed a polygon when zoomed in, because the estimate of the triangles made the whole plate look too expensive (it counted every face as growing with 1 / deflection; planes and cylinders grow with its square root).
- The names of bodies were lost in a STEP file for bodies that were wrapped in a compound (found with the author's router: 3 of 338).
- The number of threads can no longer be changed while the program runs (changing it could stop the program with an error of the thread pool of Open CASCADE); Settings says that a new number takes effect at the next start.
- Small holes and screw heads in a big document were drawn as polygons when zoomed in: a body is now refined for the pixel at its own distance and the triangle budget is shared by the size of the bodies on the screen.
- After leaving a sketch the view jumped back to where it was before the sketch (often the origin); it now keeps looking at the sketch.
- `rolidium --bench` no longer prints the time of a pick (it measured something else and showed 0.0 ms).
- The Settings and About buttons in the left column were cut off at the bottom (the status bar covered the column); the whole column now fits
  a window 720 px high (checked by the self test at 1280 x 720 and 1920 x 1080).
- Unavailable buttons now have the same white text as the available ones; the unavailability shows in the background, the frame, the dimmed icon and the indicator.
- The messages of rounds, chamfers and other operations were partly shown in English in other languages; a test now checks every message that
  an operation can produce.
- A round or chamfer that does not fit names the largest size that still works and why (for the chamfer with an angle, both distances, and
  what Flip would allow).
- A new volume drawn on a plane that touched or overlapped a body became a separate body, so a later chamfer at the joint only removed material; it now joins the body.
- Windows: the program crashed at every start on a machine whose Intel integrated-graphics Vulkan driver (`igvk64.dll` 31.0.101.2137)
  fails when loaded. `auto` now tries DirectX 12 first with a real graphics card, then Vulkan, then OpenGL, software last, each backend
  in an instance of its own, so Vulkan is not loaded while DirectX 12 works. A marker file guards the start: when a start did not get
  through, the next start skips that backend, remembers it (settings, with adapter and driver) and says so once; `auto` in the settings
  forgets it. If nothing works, a message box says what to do. Every graphics step is logged and flushed to the disk, an unhandled
  exception is logged, and the diagnostics and the render part of the self test examine every backend in a child process with a time limit.

### Changed
- The File block of the left column has a frame, large icons (three sizes by the room available) and the letters STL and STEP are drawn below
  the sheet so that they are readable; the left column is 196 px wide.
- The minimum Rust version for building is 1.89 (file locks of the start-up safeguard).
- The Linux package shrank from 58 to 28 MB and the Windows package from 70 to 25 MB: one copy of the geometry kernel instead of three, and
  symbols are stripped from release builds. On Windows the program is a window program without a console box.
- Public release preparation: licensed under AGPL-3.0-only (LICENSE, SPDX headers in all sources), third-party licences shipped as
  `THIRD-PARTY-LICENSES.txt`, About window with licence, source and issue links, published by Rolid spol. s r.o.
- Documentation for the public: README, BUILDING, CONTRIBUTING, SECURITY, TRADEMARKS, issue forms, this changelog.

## [0.1.13] - 2026-11-19

### Added
- `rolidium-mcp`: an MCP server (JSON-RPC over stdio) so that AI assistants can build, inspect, export and render models without a window;
  files only under `--root`, no network, a time limit per operation, its own software renderer.
- Whole-body highlight in Move and Combine, double click takes a body, smooth (tangent) edges drawn faintly, cycling through
  candidates when picking a sweep path.

### Changed
- The traffic-light indication of button availability is the only style (the greyed-out variant is removed); the view cannot zoom
  closer than 20 mm.

### Fixed
- Combine could lose a swept body (a spring merged with the cylinder it winds on). Every boolean result is now verified against an
  independent volume calculation, other ways are tried, and a result that does not add up is refused with the model unchanged.
  Helix paths are built in pieces of at most half a turn.

## [0.1.12] - 2026-11-19

### Added
- The view turns square to the sketch plane (animated, can be switched off) and back after the sketch; the same animation for the view
  buttons, Fit all and Plan view.
- Traffic-light indication of whether a button can be used now (the greyed-out style stays as a setting).
- Sketch is the main button and becomes "Finish sketch"; a hint in an empty document.
- Measure: Ctrl+click takes a point (middle of an edge, centre of a circle).
- `rolidium-cli times` and stage timings in the log.

### Changed
- Faster volume, display mesh and validity check.

## [0.1.11] - 2026-11-19

### Added
- Measure tool (E): distances with X, Y, Z parts, angles, parallel faces, cylinder axes, with dimension lines in the view.
- Mass and material of a body in the Selection panel; CLI `measure`, `material`, `mass`.
- Long calculations can be cancelled (Cancel button or Esc); the model stays exactly as it was.

### Fixed
- The tangent sketch plane on a curved face when Sketch was started without a selection.
- A click near the outline of a region picks the region in region tools.

## [0.1.10] - 2026-11-19

### Added
- 3D line with snapping to 3D points, axis locks, typed lengths and corner radius.
- Helix tool (axis from a cylindrical face, an edge, a line or a point; pitch, height or turns, handedness, start and cone angle).
- Sweep tool (paths: curves, sketch chains, edge chains; Add / Cut / New body; sharp or rounded corners; checked results).
- CLI `curve`, `helix`, `curves`, `sweep`; examples: bent tube, spring, M10 thread.
- Shortcut letters on the toolbar buttons; plane names and a hover preview of the sketch plane; tangent plane on a curved face.
- Properties in the Selection panel (click copies a value).

### Fixed
- The normal of faces with a left-handed placement (a sketch on a slanted chamfer face pulled the wrong way).

## [0.1.9] - 2026-11-19

### Added
- Dark theme (Dark / Light / Follow the system), toolbar above the view, draggable panels with a leader line.
- German, Spanish, French and Japanese interface (machine translated), Noto Sans JP fallback font.
- Graphics diagnostics: backend choice, `--diagnose` and About > Save diagnostics, off-screen scene check in `--selftest`.
- Rounds and chamfers on whole smooth edge chains, with every result checked.

### Changed
- The grid reaches the horizon with coarser levels; shader changes against missing grid, axes and sketches on some Windows drivers.
- New application icon.

## [0.1.8] - 2026-11-18

### Added
- Move sketch plane (drag, typed distance, up to a vertex or face); loft from profiles selected beforehand.
- New file dialog: places, mounted disks and network volumes, folder tree, sortable columns, typed path with completion, filter.
- Application icon, desktop entry, Windows icon; example scripts with volume checks in the tests.
- Windows build (cross-compiled with mingw-w64).

## [0.1.7] - 2026-11-18

### Added
- Loft tool: sketch regions or flat faces, ruled or smooth, New body / Add / Cut, translucent preview; CLI `loft`.

### Fixed
- Angled chamfer preview, sketch plane offset for planes that already hold a sketch.

## [0.1.6] - 2026-11-18

### Added
- Combine tool: merge, cut, intersect, keep tools, split into pieces.
- Arc tool (three points, typed radius, tangent continuation), regions with arcs.
- Sketch plane offset; angled chamfer (distance and angle, flip); About window with the Support development section.

## [0.1.5] - 2026-11-18

### Added
- Sketch snapping to 3D features with dotted guides and reference distances; context menu; hide and show; rename.
- Move tool with arrows and rings, copy; base planes XY / XZ / YZ; Revolve.
- Rounds next to existing rounds.

## [0.1.4] - 2026-11-18

### Added
- `.rolidium` file format, New / Open / Save / Save As, recent files, autosave and recovery after a crash, atomic saving.
- STEP import and export.
- Rounds and chamfers of inner (concave) edges.

## [0.1.3] - 2026-11-18

### Added
- A region pulled beside a body becomes a new body; multiple selection with Ctrl and Shift; tangent chains highlighted.

### Changed
- Grid lines fade out when they get too dense; Shift (not Alt) switches snapping off while dragging.

## [0.1.2] - 2026-11-18

### Added
- Editing finished rounds and chamfers (new size, or back to the sharp edge).
- Face panel with Move by, distance to the opposite face, mode and Up to; snapping while dragging; grid control.
- Translations as text files (Czech first), Settings window, error tone, icons.

## [0.1.1] - 2026-11-18

### Added
- Version and build hash in the status bar and `--version`; STL export dialog with fineness presets and a size estimate.
- Edge hover and selection, Round and Chamfer with a background preview; size panel for sketch shapes and holes; icons and help cards.

## [0.0.0] - 2026-11-18

### Added
- Workspace on Rust, Open CASCADE 8.0.1 (own C++ bridge, statically linked), egui and wgpu.
- Viewport with orbit, pan and zoom, grid and axes, ID-buffer picking; Pull tool with preview and typed distance; undo and redo.
- Headless CLI with STL export and off-screen rendering; benchmarks and tests.
- Sketch mode: lines, rectangles, circles, typed dimensions, snapping, automatic region detection, Pull from sketch regions.

[0.2.0]: https://github.com/MrRolid/Rolidium/releases/tag/v0.2.0

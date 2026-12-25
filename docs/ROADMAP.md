# Roadmap

What is planned, in rough order and without dates. What is already done is in the [changelog](../CHANGELOG.md); decisions and their
reasons are in [DECISIONS.md](DECISIONS.md).

## The order after the night step of 0.5.0-rc.2 (2026-12-09)

Done in that step: the crash inside the analysis and its log (D154), the diameter of a round face, copies and the elbow (D155 to D157), big documents of freeform bodies (D158), the queue of the live MCP (D159), curves and skins (D160, D161), the merge of parts that only touch and the volume of freeform bodies (D162), the elements through the wall and the export of the field (D163). What follows, in this order:

1. **Shell and beam elements** for thin-walled structures ([design](design/shells-and-beams.md)): first in line, before the natural frequencies and the buckling of D132, which are wanted most for exactly those structures.
2. **Parts joined for the analysis at the level of the mesh** ([design](design/bonded-parts.md)): the way for assemblies that the kernel cannot merge. The merge of a skin with the ribs that touch it from inside works with a tolerance since D162 (the tool is grown by the tolerance), at about half a minute for a rib and with ribs that are thicker by the tolerance; an assembly of several materials, or of many parts, needs the join of the meshes.
3. **Holds and loads that are missing:** a support on an edge, a body force and the own weight, a load in a section inside the body, a moment in the panel; the unit "kg (weight)". They unlock the ignored cases of level L2 (T-02, B-04 case 7, B-06, B-07, B-08) and belong with the revision 1.1 of RLD-VER-001.
4. **The accuracy in a round and at a support:** the element size by the curvature (at most a third of the radius), the choice of the smoothing of the stress, an estimate of the error that covers the real error, the stress at the edge of a support by extrapolation, and the fixed table of reference cases in every report.
5. **Threads in the meshing** and local refinement instead of a new mesh in every round.
6. **Natural frequencies and linear buckling**, then the rest of D132.
7. **Measuring an imported mesh** and drawing simple parts again ([design](design/mesh-measurement.md)); **the places of high stress as bodies for a slicer** ([design](design/high-stress-export.md)).

Still open from the night step: the shell of a long fuselage of the old kind (hundreds of faces) takes more than ten minutes in the offset of the kernel; the guides of a skin are a tool of the agent and of scripts only, not of the Loft tool of the window; a wall of a skin is measured in the plane of a section, not square to the skin.

## After 0.5.0-rc.2 (the verification suite is in; what is left before 0.5.0)

The suite of RLD-VER-001 (D147), the accuracy in a round (D148), the fixes from the tests of the candidate (the document after a failed job, the stress that is believed, collisions and profiles of spline bodies: D149 to D152) and the summary of a result with its report as a PDF (D153) are done in 0.5.0-rc.2. Still open from that step: the letters of Japanese in the report (the font of the report has none), a picture of the section in a report made without the window, and the long merges of spline bodies that fail after many minutes (the document is safe now, the cause of the failure of the merge itself was not looked for). Left, in this order: a case with a fillet and a known stress concentration for the next revision of RLD-VER-001 (a flat bar with a shoulder fillet in tension, Peterson's `Kt`, D148); a simple (line) support, a load by the weight and a load on an inner section, which the cases T-02, B-04 (7), B-06, B-07 and B-08 need; the decision between the plane and the quadratic recovery of the stress; the threads of Netgen through its task manager (D148); a real Windows machine for the analysis and the live MCP. Then the list below.

## First after the release candidate 0.5.0-rc.1

In this order (D142 to D146 say what the candidate does and does not do):

1. **The verification suite by RLD-VER-001** (`docs/verification/RLD-VER-001-en.md`, `docs/verification/VERIFICATION_TESTS.md`, published with the candidate): the automatic tests of the strength analysis against the cases of the document, with the accuracy that it states. The candidate only publishes the base.
2. **The analysis of the accuracy in a round (a fillet):** the peak of the bend of the bracket grows slowly with the mesh (15.4 to 16.9 MPa from 34 000 to 230 000 elements); what the number at 20 000 to 30 000 elements is worth, and whether the stress of a round is to be read at a distance from the surface; the largest stress that can be believed lies at the edge of the zone that is left out around a singular place, so it depends a little on the width of that zone (D144).
3. **Local refinement of the mesh:** the mesher (Netgen) has no local refinement, so every round of the check meshes the body again (30 to 77 s for 100 000 elements); a refinement of the elements that are there would make the rounds cost a fraction of that.
4. **Threads in the meshing:** the mesher runs on one thread, 25 to 50 % of the time of a big calculation; a parallel mesh of the pieces of a body.
5. **Lasting numbers of the faces** (through the history of the kernel, D139), then the hole and the spline as links that remember their parameters.

## Next

* **A tool for elbows** (the Loft makes an arc elbow, a mitre elbow and a smooth join between two profiles, D157, D173): an elbow of its own with a radius and an angle from one end of a tube, and an elbow of segments (welded pieces) with their number.

Questions that are open and that the people who use the program can answer are in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md).

The theme of the next releases (0.2.1 and following, numbered in small steps): **Rolidium for 3D printing.** In rough order:

1. **Repeat along a line and around a circle, and groups of bodies.** *(Done in the 0.2.1 development, see the changelog. Left over: groups in STEP files as an assembly structure, because the prebuilt OpenCascade has no XCAF libraries; a live mirror is only for a separate mirror image, a merged mirror is made once; patterns and mirrors of sketch shapes are copies, not links.)* A pattern of a body or a feature (holes, screws, carriages) along a line or
   around a circle with a count and a distance or an angle, in the window and in the command-line and MCP modes. Groups of bodies that move, rotate
   about a chosen point, copy and hide together, and that can be listed in the document tree. Today the demos copy every body one by one and rotate only about the
   centre of a body (found while building the demo models, see `examples/demos/README.md`).
   Also **mirroring**:
   * Mirror a body by a base plane, the plane of a sketch or a chosen flat face, with a choice to keep the original and to merge the mirror image with it.
   * Mirror in a sketch by a line.
   * *Live mirror*: the mirror remembers the plane and the pair of bodies, and an edit of one side is carried over to the other. The principle is the same as for the joints with a screw (D47), without a history of the
     model. When the carrying over does not work, a message says why and offers to remove the mirror.
2. **Checks before printing.** Walls that are too thin for the nozzle diameter, overhangs, and a recommended orientation of the part.
3. **Printer profile and fasteners.** Nozzle, clearance and tolerance. A test part for measuring the clearance of the printer. Holes and threads M3 to M12 with clearance for screws and nuts, and pockets for nuts, as fasteners:
   * A library of standard screws and nuts (M3 to M12); a screw is placed into a body along its axis.
   * A screw and its hole make a *joint* that remembers its parameters: the size, the length, the type of the hole and the clearance. The joint is listed among the bodies, and its parameters can be changed after
     it was made; the hole is recalculated. A change of the printer profile recalculates all joints of the document.
   * Types of the hole: a modelled thread with clearance, a hole for a self-tapping screw, a hole for a heat-set insert, a pocket for a nut with a through hole, and a through hole with a countersink.
   * Recalculation: when a joint is made, the removed material is stored; when the joint changes, it is given back and the new hole is cut. If the body was changed by hand at the place of the hole in the meantime and the
     recalculation does not work, a message says why and offers to remove the joint and make it again.
4. **Printing through slicers.** Rolidium does not get a slicer of its own (D43).
   * *Export 3MF*: with units, several bodies at once, their names, and colours. **Done in the MCP and in the export dialog (0.4.2, D120): every body is an object with its colour and the colours of its faces; read back by the reader of the program in a test.**
   * *Open in a slicer*: the program finds an installed PrusaSlicer, OrcaSlicer, Cura or Bambu Studio and hands the model over as a 3MF placed on the bed, and reads the print time
     and the filament use back from the slicer. An estimate of the mass and of the print time in the status bar.
   * *Print from Rolidium*: the slicer is called from the command line with the user's profile, and the G-code is sent to the printer through OctoPrint, Moonraker or PrusaLink.
     Before printing there is a confirmation with a preview and a warning not to leave the printer unattended. Bambu Lab printers only through the step of opening in a slicer.
   * Slicers run as separate programs; their code is not taken into Rolidium.
5. **Templates.** An electronics box, Gridfinity (boxes and a baseplate for the size of a drawer), tube elbows and couplings, hinges, clips.
6. **STL import and editing.** Select a part of a mesh with a brush, delete it, separate it, fill holes, and turn simple shapes (a cylinder, a box, a cone) into a real solid. The plan for recognising faces is in
   the design notes below (*STL import*).
   * **An image as a backdrop in a sketch**: a photo or a scanned drawing placed on a plane, its scale set from a known dimension (two points and the length between them), with transparency, and tracing over it with the sketch tools.
   * **A section of an STL mesh or of a scan on a plane as a sketch**: the cut of the mesh by a plane becomes lines in a sketch that can be pulled or measured.
7. **A check of the STL scale.** STL has no units and is always taken as millimetres; an automatic test exports a cube of 20 mm and checks that it is 20 mm.

8. **Mesh tools for 3D printing** (0.3.2 and following):
   * **Simplify a mesh.** *(Done in the 0.3.2 development: target as a share or a number of triangles, sharp edges and the rims of holes kept, a preview next to the original, the deviation; see `docs/MESH.md`.)*
   * **Stretch across a plane**, for meshes and solids. *(Done in the 0.3.2 development; see `docs/MESH.md`.)*
   * **Shell and thickening of walls, with a temporary removal of small features** (text, holes, pockets, rounds) and their return after the shell is made, and a **check of thin walls**.
     Test for the specification: a box with a text sunk into it whose letters have a stem of 1 mm, and a shell of 2 mm, must go through (the text is taken off, the shell is made, the text is put back).
   * **Text and a logo on a body.** Letters engraved into or embossed on a flat face, also a logo from an SVG file (moved here from *Then*; the shell above needs it).
   * **A simplified conversion of organic meshes into patches** (a coarse set of flat or smooth faces) as a choice at the import.
   * **Conversion of a big mesh in two steps (a tip from a user, to be made into a feature in the next version).** Simplify a big mesh to 10 to 15 % of its triangles first, and the conversion to a solid is then
     quick and the solid is usable (a pull and a hole in seconds, not minutes). To do: offer it in the import and conversion dialog (a share with the estimate of the deviation), say it in the message when a
     conversion is slow or refused, and measure on the private files which share keeps the round faces and the sharp edges. The rest of the conversion work (tens of faces instead of thousands, short pulls) moves to
     the next version too.

## Order of work after the test of 0.3.2 (dev.189)

Estimates (in steps since R3-4: one step is one session of the agent that develops the program, so far 3 to 6 hours): **small** is a part of a step, **medium** one step, **large** several steps. The inspiration came from looking at how other programs of this kind are used (a picture of one was sent for it); what
is written here is described from the point of view of the person drawing, nothing is taken from their code or documents (clean room).

### Next, the highest priority

* **Drawing curves in a sketch** (large, in steps of medium size):
  * a spline through points and a spline by control points, an arc by three points, a tangent arc, an ellipse, a regular polygon, a slot;
  * a round and a chamfer of a corner in the sketch, trim and extend, an offset of a curve, a mirror and a pattern in the sketch.
  They make the sketch a place where a part is drawn, not only a place for the circle and the rectangle; the pull, the sweep and the loft already take any closed shape.
* **Shell and thickening of walls**: **done** in 0.3.2 (`SHELL_AND_TEXT.md`, D75); the box with the text sunk into it and the shell of 2 mm is a test. Still to do: take rounds and pockets off for a shell too, thicken walls that are not flat.
* **Text**: **done** for flat faces of bodies and meshes and for sketches. Still to do (medium): a **logo from an SVG file** as shapes of a sketch (paths as lines and arcs, curves approximated; `usvg` is in the program already),
  the **conversion of a text into shapes of a sketch**, text on a curved face, kerning, a font file of the person.
* **Two levels of the program, Easy and All** (medium): in *Easy* big icons and the basic tools only (select, pull, move, combine, line, rectangle, circle, arc, pattern, mirror, round, measure, import and export,
  views), in *All* smaller icons and every tool. The switch is on the right of the top bar as a two-part switch with both labels (*Easy* / *All*, translated in the language files); the active part is filled, so it is
  always visible what is on and what a click does.

### Next, small

* **Transparency of bodies and display modes** (small): faces with edges, faces only, wireframe, X-ray.
* **A search for commands by name** (small).
* **Named views** (small): save the current view, return to it.
* **Construction planes, axes and points in 3D** (small to medium).
* **A Hole tool** (small to medium): diameter, depth and a countersink or counterbore by the standard from M2 to M10 with one click on a face.
* **Tabs for several open documents** (medium).

### Next, from before

* **A simplified conversion of organic meshes into patches** (a coarse set of flat or smooth faces) as a choice (large). Today an organic model says *Organic model, it stays a mesh*.
* From the list of what was not finished in 0.3.1: **extended snapping** (fractions of a curve, angles on a circle; small to medium), **the key `L` for a line everywhere** (today `L` is Loft in the 3D view; small),
  **a quick sketch on a base plane turned to the view** (small), **a round wall of a mesh as the centre of a circular pattern** (small).

### Then, medium

* A cut by the view (a section through the body shown on the screen); a check of collisions of bodies; named parameters and variants through scripts; a library of standard parts (screws, nuts, threaded inserts);
  sculpting brushes for meshes (push out, push in, smooth, flatten, drag, groove, symmetric about an axis); removal of a region and filling of holes by hand; a local refinement of the mesh under the brush.

### Later, large

* Assemblies with mates; sheet-metal parts (bend, flange, unfold); weldments (profiles along lines); surface modelling; a conversion of free shapes into smooth surfaces.

### We will not do

* A **timeline of the history** of the model. Rolidium is a direct modeller (D69): the model is what is on the screen, an edit is made on the faces, and Undo goes back. The rounds and the patterns that must follow an
  edit are links, not steps of a history.

## Then

* **Sculpting brushes for meshes**: push out, push in, smooth, flatten, drag, groove, and symmetric about an axis. Removing a region and filling holes by hand, and a local refinement of the mesh under the brush.
* **Exact helix geometry and a Thread tool.** Bodies swept along a helix (springs, threads) are built today by a general sweep, and
  combining them with a cylinder can be refused by the volume check in some cases (typically when a spring sticks out through the end
  faces of the cylinder, see D30). The plan is to build springs and threads from exact surfaces so that they combine reliably and the
  display mesh is fast, and to keep rounds and chamfers in the history after a fallback combine. Then a Thread tool: metric ISO threads
  (M3 to M24) on a cylindrical face, external and internal, with clearance for 3D printing, modelled and cosmetic. Also **tapered pipe threads** (R according to ISO 7 and NPT) with the taper 1:16 (half angle about 1.79 degrees), external on a cone and internal in a conical hole; the helix on a conical face (it follows the cone) is the base of it. The test matrix is
  `crates/rolidium-kernel/tests/helix_matrix.rs` (ignored by default, run it with `--ignored`).
* **Permanent dimensions.** Today measurements are temporary (the Measure tool). Permanent dimensions are built from the same elements
  (`MElem` in `app/measuretool.rs`), stored in the document and shown in the 3D view. See the design notes below.
* **Units, inches included.** Lengths shown and typed in the chosen unit; the file stays in millimetres.
* **Sketch: corner fillet and trim.** Round the corner between two sketch lines with an arc of a given radius, and trim a line at another
  line or shape. General sketch tools, not only for sweep paths.
* **Pulling cylindrical and conical faces, a draft of a face by an angle, and removing a face with healing.** Pull works on flat faces today; on a curved face it says
  that it works only on flat ones. The next step is to pull a cylindrical or conical face, which changes the diameter of a hole or a shaft
  (the radius grows or shrinks, a cone keeps its angle), to tilt a face by a given angle (draft), so that walls can be made sloping
  for casting and printing, and to remove a face and let the neighbours close the gap. All of it reuses the dimension panel that already changes the diameter of a hole.
* **A generator of gears.**
* **An AI panel in the window**, with the user's own key for the API of an AI service: no server of ours and no credits. The MCP server stays for advanced use.
  A later step lets it drive the document of a running window (a local socket, the same table of commands), so the user watches the model change live and can undo
  what the assistant did. Needs the document to be shared with the window thread and a rule for who may change it at a given moment.
* **More of the kernel on several cores.** Meshing and reading a file use several threads, but the facts about the faces (one native call per face) and the validity check of each body still
  wait for one lock of the kernel, which is about 60 % of opening the router (D40, `docs/PERFORMANCE.md`). The next step is to find out which of those calls are safe to run for different
  bodies at the same time and to take the lock off them, and to run the checks of touching and overlapping bodies on several threads.
* **Distribution.** The Windows program through the Microsoft Store (an MSIX package; the signing and the updates are done by the Store, see D46), later a signed Windows zip, Linux packages from a repository and a
  Flatpak, and a build for macOS. Today there are the zip, the tar.gz, the `.deb` and the `.AppImage`.

## Later

* **Free shapes as smooth surfaces**: remesh a mesh into quadrilaterals and convert it to B-spline surfaces.
* **A paid part for custom printing**: a price from the print time and the filament, an offer as a PDF, a record of the filament.
* **Assemblies with joints**, a check of collisions and the range of movement.
* **Digitising a physical part with a touch probe on the CNC machine** (with the CAM): the points the probe touches are read from the machine and turned into a sketch (or a point cloud) in the model.
* **A puzzle made from a model.**
* **2D sections and laser output** (DXF, SVG).
* **Drawings**: 2D views and sections with dimensions, exported to PDF, SVG and DXF.
* **CAM for CNC machines**: 2.5D toolpaths first, then 3D (see the CAM plan below). The program has no CAM today.

## Smaller improvements

* Faster pull and validity check on parts with about 200 faces (about 110 ms now, see D29): check only the faces that changed and unify
  only around the new geometry.
* A true face offset when pulling a planar face: sloping neighbours are not extended today (D3).
* Highlight the edges of the hovered or selected face.
* Share vertices on face boundaries in the display mesh to remove one-pixel cracks in the ID buffer.
* Zoom to selection; a precision modifier for dragging (the distance resolution is the pixel size at the current zoom).
* Grid: a user-set reach (far plane) as a setting.
* When pulling a face up to the plane of a neighbouring face, a choice between merging the faces (today's behaviour) and keeping the
  outline as an edge for further work.
* The axes of a sketch on a face of a turned body follow the edges of the face instead of the axes of the document (R3-6, to decide for 0.5.1 or later). Today
  the first axis of the plane follows the rule of D175 (the world X, or the projection of X or Y), so a rectangle drawn on the top of a box turned about Z runs
  askew to its edges and is clipped by them (the round of R3-5 checks that rule). Proposal: on a face with straight edges the first axis along its longest
  straight edge (or along the edge nearest to the world X), on a round face along the axis of the body, and the rule of D175 only where the face has no
  straight edge; the grid and the axes of the sketch go with it. The axes of a sketch saved in a file do not change. Risks: low for the drawing, medium for
  the scripts and the MCP that give points in the coordinates of a plane made on a face (they would change for turned bodies, so the rule must be the same in the
  command line, the MCP and the window, and said in the answer that opens the sketch). **1 step.**
* A name of a body that is also an English word of the translation file is translated in the messages (R3-6: the body "Cylinder" of a file made by the
  command line is shown with the Czech word for "cylindrical" in the message of Repair faces, the translation of the face kind; a new body in the Czech window is named in Czech and is not
  affected). The values put into a message that are names should not be translated: the names in quotes left as they are. **Under 1 step**, risk low.
* Blend features are edited as a whole; per-face editing and variable radii are missing. Rounds and chamfers cannot be limited to the
  selected edge, because OCCT follows edges that continue tangentially (D13).
* Cancelling: file opening, saving and the validity check of a result are not interruptible (D27).
* Mirror the prebuilt OCCT archive under the project's own release, or build it in CI (it is hosted on a third-party release now).
* `egui_kittest` UI tests once its API is checked against egui 0.37 (the UI smoke test drives the real window instead).
* A native audio back end for the error tone if the command-line players turn out to be unreliable.

## Design notes

**Permanent dimensions.**
* A permanent dimension must survive editing. Faces and edges are identified by index plus the kernel history today; dimensions need a
  stable reference (a history link, with the picked point as a fallback) and a visible "reference lost" state when the geometry disappears.
* Add an `annotations` collection to the document and the file format (the preservation of unknown content helps), a precision setting
  and screen-space labels that stay readable. The same dimensions feed the drawings.
* Annotations must carry 3D points and directions, not only screen positions, so that they can be projected into drawings.

**Units.**
* One place that converts (a `Units` setting with a factor and a label, used by every field, tooltip, status bar text, dimension label and
  export dialog), parsing of typed values with an optional unit suffix ("2in", "5 mm"), and rounding that suits the unit. Angles do not change.
* Never format a length with a hard-coded "mm" in new code; keep every stored value in millimetres, so a model looks the same whatever unit
  its author chose. Grid steps need unit-aware presets (1/16 in, 1/8 in, 1 in). The CLI keeps millimetres unless told otherwise.

**Text on a body.**
* Load a font and read the glyph outlines (a TrueType parser crate, MIT/Apache licence), turn the Bezier outlines into closed sketch loops,
  then reuse region detection (it handles holes, so the inside of an "O" works) and Pull in or out.
* The sketch knows only lines, rectangles, circles and arcs. Prepare a curve entity (a Bezier or a polyline with a tolerance) in the sketch
  crate, and keep the text itself (string, font, size, position) as a feature of the body next to rounds and chamfers (`Body::features`), so
  it can be edited later.
* Start with flat faces; wrapping text on a cylinder needs a projection onto the surface.

**Exact helix.** The helix is a 2D line on a cylindrical or conical surface. A circular profile swept along it should be built as exact
torus-like and cylindrical surfaces instead of a general pipe shell. Cutting the path into pieces of at most half a turn (D30) stays as
the fallback. The threads (a polygon profile) are the first item of [0.5.1](#051-the-import-of-meshes) (R3-4); a pipe round a helix is not a torus
([design/thread-cuts.md](design/thread-cuts.md)), so a spring stays a general sweep.

**STL import.** A mesh is split into regions by normal and curvature (region growing), planes, cylinders, cones and spheres are fitted,
the faces are sewn into a shell and made a solid (`BRepBuilderAPI_Sewing`). Heuristic and the hardest item: expect a tolerance panel and a
report of what could not be recognised.

**2D sections and laser.** Section a body with a plane, take the outline wires, offset them for the kerf and write DXF or SVG.
`rolidium-path2d` already holds 2D paths; `rolidium-cam` is the intended home.

**Drawings.** Projection with hidden-line removal (`HLRBRep_Algo`; check that the toolkit is in the static archive), section views by
cutting the body with a plane first, a sheet object (paper size, frame, title block, scale) that holds views, hidden edges dashed.
Output: SVG is plain text, DXF is a simple writer for lines, arcs and circles, PDF through a small writer crate (MIT/Apache) or an own
minimal writer. The sheet is its own document layer that references bodies; `rolidium-path2d` is the common 2D geometry.

**CAM architecture.** Toolpaths are not part of the model; they belong in a separate document layer that references bodies.

## CAM plan (draft)

Nothing here is done, and it is not decided which parts will be in the open core and which in commercial modules.

**Control systems and formats**
* Supported control systems: only **GRBL**, **LinuxCNC** and **Mach3/Mach4**.
* Other control systems are served through an export of the toolpaths in a neutral format (tool position data in APT notation), which
  other postprocessors can read.
* Toolpaths are computed in a neutral format. Postprocessors are kept separate, as readable text definitions, so that they can be checked
  and adjusted without changing the program.

**Automatic safety checks before export**
* No rapid move inside the material.
* No gouging into the model.
* No collision of the tool holder.
* Every move inside the travel range of the machine.
* Cutting depth checked against the flute length of the tool.
* Every program explicitly sets its units and absolute mode.

**Simulator**
* A simulator that reads the **finished G-code text** (not the internal toolpaths) and shows the material removal.
* The same simulator serves as a test bench for long-running random testing of the toolpath and postprocessor code.
* Its results are cross-checked against the real interpreters of the supported control systems.

**Test program and production program**
* Both are generated from the same toolpaths.
* The test program has limited feed rates and the spindle off; it is meant only for a run without material.
* The program can prove that the two differ only in speeds.

**Program catalogue**
* The G-code, the source model and PDF documents are kept together.
* An automatically generated setup sheet: tools, zero point, stock, workholding.
* A fingerprint of every file and a verification status per concrete machine: generated, passed simulation, dry run done, first part
  measured, released.
* Editing the G-code by hand resets the status to unverified.
* The header of every program carries the Rolidium version and a fingerprint of the settings it was generated with.

## Goals for 0.5

The series 0.4.x goes on until these are met (D92). **The main novelty of 0.5 is the first usable strength analysis** (D95): simulation is the main direction of the project from here on, and the version 0.5 is the one that
brings it to the window. Each goal is a test that can be run, not a feeling:

1. **The first usable strength analysis (the main goal).** In the window, a person chooses a body, a material (a table with the modulus, the Poisson number, the yield strength and the density, with the source of the numbers),
   the faces that are held and the forces or pressures on faces, and gets in under a minute (for a part of up to 50 000 elements on the computer of the person) the map of the von Mises stress on the deformed part, the largest
   stress and movement and the smallest safety factor. It is checked against the cases that can be worked out by hand (a cantilever beam, a plate with a hole, a thick pipe under pressure) to within a few per cent at the finest of
   three meshes (the table is in `docs/SIMULATION.md`), and the text of the result says what it does not know. For a part for 3D printing the direction of printing can be chosen, the strength across the layers is lower, and the
   result is called an estimate where the part has a filling and layers. The prototype for the command line is there since 0.4.2 (`rolidium analyze`).
2. **A beginner builds a part from the guide.** A person who has never used a 3D program builds a plate with holes and a hollow box with a lid from `docs/GUIDE` in 30 minutes, without asking anybody (tried with at least three people).
3. **No stop that has no way out.** Every refusal of the program says what to do next and does it with one click (the way out of a body held by a link is an example, D89); a list of the refusals is checked by a test that
   every message has a next step.
4. **Reliability.** 100 scripted scenarios (the demos, the examples, the scenarios of the live MCP) run without a crash or a wrong result on Linux and on Windows, and a fault inside the kernel never loses work (also on Windows).
5. **The live MCP on Windows** has been tried by a person on a real machine (the named pipe), and a recording made with it has been published.
6. **Speed on an old computer.** A model of 100 bodies turns at 30 frames a second and a pull of a face takes under a second on the old computer of the person (4 cores, a passive Radeon).
7. **Sketches that hold.** Dimensions and constraints in a sketch (equal, parallel, tangent, symmetric) so that a dimension can be changed later, and a sketch that follows the face it was drawn on.
8. **Files.** What is saved is opened by every later 0.4.x and by 0.5; STEP round trip keeps names and colours.
9. **Translations** are complete in all five languages for every window of the program, checked by the test, and read by a native speaker for Czech and German.

## Machines and shapes (from the evaluation of the live MCP)

- **Joints with a move of the axes**: a model of a machine whose axes move (the travel of a gantry, a slide, a hinge), so that the travel can be checked in the model against the collisions (`check_collisions`) and the limits. A joint is a link of two bodies with
  an axis and a range; moving it moves the bodies after it. Needs the stable numbers (D99) and a record of the axes in the file.
- **A sweep along a path with a profile that changes** (a duct, a channel with a cross-section that changes along its length): today a loft through many sections (a smooth loft of `sketch_spline` sections is the way); a sweep with a profile given at several
  places of the path and the rule between them.
- **The state after 0.4.2:** `loft_sections` (a loft from rows of points in one call), `close_to_axis`, faces by a query, bulk delete/save/export, a merge of many lofted bodies in one call, the collision check by meshes, the tool `analyze` of the MCP with the check of settling (D119), `export_3mf`, the shadow in the Measure tool. **Still open from this list:** the spline tool and the Hole tool in the window with their parameters kept as a link (D104, D105), the numbers of faces followed through the history of the kernel, the mesher for the strength analysis (D119) and the panel Analysis.
- A spline in a sketch that keeps its points (D104), the tool in the window with the tangents at the ends and the move of the points; a hole as a feature that keeps its parameters (D105), with the panel in the window; bodies of several parts (D101).

## Simulation

Simulation is the main direction of the project (D95). The order is the order of the work; the design, the method, the checks and the limits are in [SIMULATION.md](SIMULATION.md).

1. **Strength analysis (the goal of 0.5).** Linear statics, a volume mesh of tetrahedra, a fixed support and a force or a pressure on faces, materials with the modulus of elasticity, the Poisson number, the yield strength and the
   density (metals and the usual materials for 3D printing, with rough values and where they come from), the map of the von Mises stress, the enlarged deformation, the smallest safety factor. For 3D printing: the direction of
   printing with a lower strength in the direction Z, and a clear warning that a print with a filling and layers is not a solid piece of the material and the result is an estimate.
2. **Strength, further.** Several load cases, natural frequencies, a tool of the MCP so that an agent can run the calculation, read the result and change the model (the rule of the MCP stays: files under `--root`, nothing is run).
   Contacts, bolt pre-load and sliding supports in the window; a mesh that follows the small features (the isosurface stuffing or a library, D96); the stress without the singularities at supports.
3. **A virtual wind tunnel.** A rough calculation of the flow of air and of water by the lattice Boltzmann method on the graphics card through wgpu: streamlines, the pressure on the surface, the comparison of the drag of
   variants. It is marked as a rough one everywhere. Uses: cooling in a 3D printer, the keel and the rudder of a boat, covers, drones. The surface of the water with waves comes later.
4. **An exchange with OpenFOAM** that the person starts on their own: an export of the flow task (the surface, the dictionaries of the case) and a read of the result for display. Only an exchange of files: no linking of code, nothing
   is shipped with the program.

## A network channel for the live MCP (possible, not planned)

Not built (D91). If it is ever made, these are the rules: off by default; listen only on a chosen address, never `0.0.0.0` or `::`; a whitelist of addresses; a long random key from the window; a question *Allow / Refuse* for
an address that is new; the header `Origin` checked; one agent at a time; everything in the log; the rules of the MCP unchanged (files only under `--root`, no commands, no network from the program); outside the home
network only through a VPN or an SSH tunnel.

## The next series after 0.5.0 (the plan, D132, D133)

1. **Stable face numbers** through the history of the kernel (D133) and, on them, the **hole** and the **spline** as links with parameters that can be changed in the window and by the MCP (amends D105); the points of a spline can be moved after it is made. 4 to 5 steps.
2. **Natural frequencies and linear buckling** (docs/SIMULATION.md 2.1): one eigen solver over the factorisation that is there; the mode shapes drawn as the swing of the result; the checks are the cantilever beam, the Euler column and the plate of Timoshenko and Gere. 3 to 5 steps.
3. **Shell elements** for thin-walled structures (the skin of a wing): the middle surface of a thin body, MITC triangles, the join of a shell and a solid; the checks are the roof of Scordelis and Lo, the pinched cylinder and the hemisphere of MacNeal and Harder. 4 to 8 steps.
4. **A nonlinear solver** (the total Lagrangian formulation with Newton and load steps): the large deflections of a wing tip, then the plasticity up to failure (J2, a hardening curve), then the static contact (a bolt in a hole, a snap fit, a press fit). 10 to 20 steps.
5. **Explicit dynamics with contact** (a drop test of a print), the materials that depend on the rate of strain, the erosion of elements (an impact on a laminated glass). 12 to 25 steps; the results are qualitative and say so.
6. **The mesh that is not made again in every round** and a faster mesh: Netgen makes the whole mesh again for every round of the check (25 to 77 s of 326 s for the tunnel model on a busy machine); a local refinement of a mesh that exists, or a mesh with a size field made once, would cut the time to a half. The parallel factorisation by the subtrees is done (D135); the preconditioned conjugate gradients for the largest sizes were not compared.
7. **The merge of many bodies** (77 bodies took 104 s and were refused after tolerances up to 0.25 mm: D139) by a tree of the groups that touch, **the faces of the analysis in the setup of the MCP by the numbers that last**, and a 100 000 element calculation on a faster computer with the table of the threads.

## 0.5.0-rc.3: fixes only (closed, published 2026-12-23)

Only fixes of faults went into rc.3, no new functions (D180). What stayed open is under [0.5.0: what the release waits for](#050-what-the-release-waits-for) and [0.5.1](#051-the-import-of-meshes). The step R3-1 (DECISIONS.md) took the small things of rc.2 that do not concern Pull and cuts:

- [x] A cut whose sketch lies in the plane of a face of the body (a circle on the top face cut downwards) fails with "a body turned inside out". The start of the tool on the face is not the cause: 300 generic cuts from the plane of the top face (a cylinder, a block, a tube, a blind and a stepped hole; to a length, up to a face, through; Remove and Auto; on a free plane and on the body) give the same as the same cut started 1 mm above, and the cylinder cut at half its height by a larger circle is divided into two bodies of the right volumes. The failures on the model of the author come from its faces: walls whose axes are a hundredth of a millimetre apart, and the faces of its thread. A cut that fails as an invalid or inside-out body is calculated again by the checked ways of the merge (D174), and a cut whose result lost more than its tool holds is refused instead of applied (a model lost nine tenths of its volume to a tool that held half of it). The start above the face was not made: it would change nothing on the generic bodies and not cure the cases of the model (R3-2).
- [x] Bodies left whole on the path of a cut: the offer "Delete also ..." names every such body, and the button deletes them all in the step of the cut, one Undo brings back the cut and the bodies (the document and the window already did so; tests of three bodies inside and one cut in part, R3-2).
- [x] Faces of one body that nearly coincide (two faces of radius 22.5 with axes 0.0099 mm apart): "Repair faces" in the menu of a body (a tolerance, 0.02 mm by default) and `repair_faces` of the MCP put faces of the same kind (plane, cylinder, cone, sphere) that lie within the tolerance on one surface; the body stays valid and its volume changes only by what the move takes. A pull, a cut or a merge that fails and would pass after the repair offers it in the status line (`repair` in a script). On the model of the author a circle of the radius of its outside through the body takes the wall cleanly after the repair (four lugs instead of a crescent a hundredth of a millimetre thick) (R3-2).
- [x] The names of new bodies in the language of the interface (Ring, Cylinder, Extrusion): the window names a new body in its language (a cylinder is "Zylinder" in German), the command line and the server keep English names, and a name a body has (given, or in a file) does not change (R3-1).
- [x] Numbers in the messages of the analysis formatted by the language (a decimal comma in Czech): the lines of the memory and of the first mesh, the refusals, the summary, the list of the meshes, the marks and the scale of the view, the hint of the pointer; a point of three numbers is written "(1,5; 2,0; 3,0)" in Czech, German, Spanish and French. The answers of the MCP and the command line keep the decimal point, and so does the report (a document with tables of numbers) (R3-1).
- [x] The line of the first mesh in the output of `rolidium analyze` (the same line as the MCP: the elements, the nodes, the memory by the nodes and the forecast) (R3-1).
- [x] The list of computed meshes says how many places were refined in each round ("2. 3.00 mm, finer at 222 places, 3330 elements, ...") (R3-1).
- [x] The results of a round of tests of Pull and of cuts: made by the agent in the window (R3-5), in Czech, with the mouse and the keyboard on the program from the
  package, 69 runs of nine generic scenarios (a circle cut through a cylinder, from a plane above it up to the bottom, a rectangle over an edge, a boss added and pulled
  back, two boxes cut at once, a ring on the end of a tube, a rounded top pulled, a circle on a chamfer, a star cut and added; Auto and a mode chosen, a number, Up to
  and through, the body at the origin and moved and turned, operations one after another and after Select) and the copy of the model of the author; each run checked
  by the volume of a formula, the volume of the triangles, the bodies, the validity, one Undo and what the window leaves. Found and fixed: a ring added on the end
  of a turned tube was refused as turned inside out (S6, the next item), new sketches had English names in the window, and the hint of the status bar ran under the
  field of the grid in Czech. The pictures and the overview are made by `scripts/pull_round/` (DECISIONS.md, R3-5).
- [x] A region whose outer border lies on the round outer wall of a body turned about an axis off the main axes, added on its end (a ring D50/42 or a disc D50 on
  the end of a tube D50/40 turned about X and Z), was refused as "a body turned inside out"; the same with arcs, and a merge by Combine of two bodies sharing a
  round wall. *Cause (R3-6):* not the turn: the side of the prism of a sketch circle was a cylinder of a left-handed frame, which the kernel merged wrongly with
  the right-handed wall of a turned body (and with the operands the other way round even on a body not turned), and with right-handed sides the merge still
  failed when the seam of the tool lay in a window of under 90 degrees behind the seam of the wall. The sides are right-handed now; a failed merge is made
  again with a body of left-handed faces (a file made before, a mirror image) put on right-handed surfaces, with the operands of a merge the other way round,
  with a tool whose faces lie round one axis turned by half a turn about it (its seams on the other side), and a pull of regions with the seams of its
  circles on the other side (also a pull refused as "nothing to remove" while its region lies in a body, and a cut by Combine that removed nothing, with
  the tool turned: a circle off the axis of a threaded tube was refused so, and applied with nothing removed by Combine, with right-handed sides). The tube spun about its axis by every 30 degrees before each turn (288 cases, also a disc with a hole off its centre) passes
  whole. A matrix of 162 pulls (six turns, two tubes and a pin, discs,
  rings, halves bounded by arcs, Add, Remove and Auto) and 24 merges and cuts by Combine: before 32 and 6 refused, now none, each volume by its formula
  (`round_wall_off_axes.rs`, `left_handed_sides.rs`; DECISIONS.md, R3-6).
- [x] The round of R3-5 completed (R3-6): Up to and a cut through for S4 (a hole along the box), S6 (the ring D50/42 off the bore), S7 (the rounded top down to
  the top of a box beside it; a cut through makes no sense there) and S8 (square to the chamfer up to the bottom edge and through the bottom), at the origin and
  moved and turned; the ring and the disc on the outer wall of the turned tube (S6), a pin with a collar of its diameter added and removed (S11, Auto and by hand),
  and a distance of the other sign in Add (S6l). 16 runs in the Czech window of this step, all pass (`scripts/pull_round/cases.py`, `NEW_R36`; the overview
  `dist/dev/r3-6-prehled.png`). Combine is not driven by the round; it is covered by the tests of the document.
- [x] Numbers in the language in every message of the window, not only in the analysis (the repair of faces wrote "0.0099 mm" in Czech): the values of every
  translated text and the numbers of the panels, the labels of the view and the dialogs have the decimal comma in Czech, German, Spanish and French; two tests
  guard it (R3-6).
- [x] The sign in a mode chosen by hand is still dropped, and the status line says so ("In the mode Add the sign is not used: added 15 mm", R3-6).
- [x] The selftest printed 176 or 174 passed lines for the same 171 checks (two checks printed again while the view turned); they are printed once now (R3-6).
- *Moved to 0.5.1 (R3-7), the state and the proposal stay here:* cuts near the outer wall of the model of the author after Repair faces. *State after R3-6:* measured again on copies with the code of this step (22 cuts of
  the study each, 8 GB of memory at most): without the repair 16 pass, 3 pass with the tool moved, the cross hole is refused correctly and the same two fail; after
  the repair the same: 16, 3, 1 and the same two ("The operation produced an invalid solid"). The three rings from the thread outwards through the wall, which
  failed after the repair, pass with the start (the seam) of the circles of the tool on the other side (the retry of R3-6, seen in the journal of the kernel), so
  their cause was where the seam of the tool lay against the repaired wall, not proven to be the edges of 0.01 mm below; they remove 841.2 mm3 after the repair and
  856.7 before it (the repair moved the pieces of the wall by up to 0.0099 mm), both "ok" by the verdict of the study. Left: the two cuts at the freeform band (below).
  *As found in R3-5:* without the repair two of its cuts fail (a ring 0.1 mm inside the wall and a circle
  0.5 mm off the axis that reaches the wall), after it five (also three rings from the thread outwards through the wall, which pass without the repair; the repair
  of dev.431 does the same, so not a regression of R3-5). *Causes (R3-5):* the wall itself is made one surface by the repair (no near faces are left).
  * The two cuts: the freeform faces of a transition next to the wall meet it along edges whose curves lie a few hundredths of a millimetre off the faces
    (tolerances of the edges 0.01 to 0.04 mm, in the file before any cut and in its oldest copy); a cut that crosses that band fails there, and Repair faces does
    not touch freeform faces.
  * The three rings (R3-5, likely; R3-6: they pass with the seam of the tool turned): Repair faces moves a piece of the wall by up to 0.0099 mm, and the edges between that piece and its neighbours of another kind
    (planes, smaller cylinders, tori) keep their place on the neighbour while their curve lies on the moved surface, so they get a tolerance of the move (12
    edges of 0.01 mm on the model, none before the repair); the rings cross them. On a generic wall with a flat along the axis the edges are reproduced (two of
    0.0104 mm, a test of today's state in `near_faces.rs`), the failure of the ring is not: the ring passes there, so the link is likely, not proven. Found on the way and fixed: the edges between a moved and an unmoved piece of the same wall got such a tolerance
    too; they keep their curve now (a test of a generic wall of two pieces).

  *Proposal:* Repair faces makes the edges of a moved face again as the intersection of the moved surface with the neighbour (a line or a circle for planes and
  cylinders along the axis, a general curve for a torus or a freeform face) and its vertices as the intersection of the three surfaces, checked as today (valid,
  closed, the volume) and the edges no worse than before; the same intersection would rebuild the loose edges of the freeform band, as an offer in the menu of a
  body. **1 to 2 steps**, risk medium (an intersection that has no branch near the old edge must leave that edge as it is, so the rebuild can be partial; the
  shape of the bodies of persons changes by up to the tolerance).
- [x] A round that never ended and could not be cancelled, and a window that could not be closed meanwhile (R3-6b). *Cause:* before a round is made, the rounds next to its edge
  are taken out and made again afterwards; a big round wall with many cuts in it was taken for such a round, and the kernel (`BRepAlgoAPI_Defeaturing`) ran without an end while
  it held its lock, so the window waited for it at the next move of the pointer. A face with more than 32 edges is a wall now, and taking a round out has a limit of 20 s. The heavy
  calls of the kernel started from the window run in a helper process that a cancel ends (`remote.rs`); the window waits at most 0.8 s for the lock of the kernel in any case and does without the answer; a
  round or a chamfer that does not end within 5 minutes ends with a message; the end of the program waits for nothing (2.5 s at most), and a signal writes the unsaved work first.
- [x] The search of the largest radius, chamfer or wall says which try runs, and a cancel ends it between and in the tries (R3-6b).
- [x] The display meshes made again in every frame (R3-6b). *Cause:* a face that cannot be made finer kept the note that it still has to be made finer, so every frame asked again.
- [x] The helper process on Windows (R3-7): the Windows program ran under Wine: `--selftest`, an operation that never returns cancelled, the window closed during one, an analysis, and
  the same after a start without standard handles (a double click); no process is left. *A real Windows computer: under 0.5.0.*
- [x] A helper process that does not start, says nothing, is another program or ends in the middle of a calculation (R3-7): a greeting with the version, else everything in the window.
- [x] The guard of the memory during an analysis, the autosave before "Calculate anyway", a real limit of 8 GB (R3-7). *Found on the way:* a cancelled factorisation went on to its end.
- [x] The decimal comma in the fields for numbers (R3-7): one field for all panels, guarded by a test of the source.
- [x] A mesh with 75 % of a face (`cancel_mesh.rs`, R3-6b). *Cause (R3-7):* not a cancel: the mesher gives such a face back also when nobody cancels, at some finenesses. Found by its
  triangles and made again; the test does not depend on the clock and passed 50 times under load.
- [x] The window tests t53, t154 and t173 on a busy machine (R3-7).

- [x] A slow merge that lost the smaller body was applied, and a quick click of Trim was lost in a slow frame (both found by the tests of R3-7 on a busy machine, both older than rc.3).
- [x] The button "Save to a file" of the Live MCP panel jumped when "Copied" went away, and a click missed it (R3-8, R3-9).

*Moved to 0.5.1 (R3-7):* the two cuts at the freeform band and the other items of [the list there](#051-the-import-of-meshes).

## 0.5.0: what the release waits for

Nothing new is added; the release candidate becomes 0.5.0 when these are done (the first three moved from rc.3):

- [ ] **A real Windows computer.** The Windows program ran only under Wine, drawn by software: the list of what to try is [TESTING-WINDOWS.md](TESTING-WINDOWS.md) (DirectX 12 on a real card, a start by a double click, an antivirus and the helper process, the consoles, the sounds, the named pipe of the live MCP, the analysis).
- [ ] **The guard of the memory of the analysis on real computers with 16 and 32 GB**, with part of the memory in the swap and with "Calculate anyway". It was tried in a group of processes with a real limit of 8 GB and with simulated amounts.
- [ ] **The flicker of the window after maximising:** not seen again since it was reported, and its cause is not known. A maximised window on a real graphics card is to be watched for it.
- [x] **The estimate that a slow boolean is compared with** (R4-1): the error of its meshes is measured against the exact volume of the bodies, a body whose mesh is too coarse gets a finer one, and it is made beside the
  operation. A cylinder less a thin coil of 60 turns passes 10 times of 10, at rest and under load. The check adds 4 to 15 % to three large
  operations (it was 100 to 430 %).
- [x] **No paths of the building machine in the programs** (R4-1): the paths are taken out when `scripts/package.sh` builds, and it ends with an error when the home folder or the name of the account is in any package. The
  releases up to 0.5.0-rc.3 hold them and are not changed.

## 0.5.1: the import of meshes

Moved from rc.3 (R3-7), all of them faults or limits that are known and written down:

- [ ] **Two cuts at a transition with freeform faces** (R3-6): a cut that crosses edges lying 0.01 to 0.04 mm off their faces fails with "invalid solid", with and without Repair faces. The
  proposal is under 0.5.0-rc.3: the edges made again as the intersections of the surfaces. **1 to 2 steps**, risk medium.
- [x] (R4-2: one part of an interrupted *rim* deeper than the cut stays refused) **A round of an edge that a cut interrupts** (R3-6b): the parts of the edge are rounded one by one today, and the round beside a cut may fail. **1 to 2 steps**, risk medium.
- [x] (R4-2) **A big wall told from a round by something better than 32 edges** (R3-6b): the count is a rule of thumb; the share of the wall in the body or its angle would say more. **Half a step**, risk low.
- [ ] **The calls that stay in the process of the window** (the display meshes, sewing, the section of the view, the recognition of rounds): they can be cancelled and the window goes on, but
  the thread of a call that never returns computes until the program ends. None was seen to do so. **1 to 2 steps**, risk medium.
- [x] (R4-2) **The helper process also for the MCP server and the command line**, which compute in their own process. **1 step**, risk low.
- [x] (R4-2: 801 of 1056 cases, 723 before, 813 in rc.1) **The 90 cases of the helix matrix** that pass in rc.1 and not in rc.2 (the check of a freeform volume by its triangles, D162).
- [ ] **The volumes of coils and threads joined with a cylinder** (measured in R3-8, 1056 cases of the helix matrix through the checked boolean): in 238 cases the merge, the cut and the common part are
  all taken although the volume they say the two bodies share differs (by at most 0.43 % of the cylinder); 16 operations are refused only when they are slow (more than 1.5 s) and 36 only when they are quick.
  No other volume is applied in one of the two ways only. The cure is the exact helix below; the springs stay a general sweep, so for them the checks are to be looked at. **1 to 2 steps**, risk medium.
- [x] (R4-2) **The fixed paths of the window tests in `/tmp`** (`/tmp/rolidium-tNN.sock`, `/tmp/hover-trace-*.jsonl`, `/tmp/big-*.stl`): they are to be in the folder of the run, so that two runs do not meet and nothing
  stays behind. **Under half a step**, risk low.
- [x] (R4-2) **The numbers of the PDF report in the language** of the report (they have a point today). **Under half a step**, risk low.
- [ ] **The axes of a sketch on a face along its edges** (R3-6; the proposal is under [the smaller items](#smaller-improvements)). **1 step.**
- [x] (R4-2) **The time of the other ways of a boolean** (20 s) ends them by the flag of the cancel, which the whole process shares (seen in R3-7: two tests of one test program): what the window calculates beside
  the operation, a display mesh for example, may see it too and has to be asked for again. A flag of its own for the operation. **Half a step**, risk low.
- [x] (R4-2) **The first point of a sketch started from the 3D view** (seen in R3-7): when a frame takes a good part of a second, the point is placed a few millimetres beside the click, because the
  view has begun to turn (t37 in the debug build on an overloaded machine; right in the packages). **Under half a step**, risk low.
- [x] (R4-2) **A curve behind a body is chosen through it** (seen in R3-7): a click on the end of a threaded tube takes the hidden helix instead of the face, so the face cannot be held in the analysis
  until the curve is hidden or deleted. **Under half a step**, risk low.

- [ ] **A shell whose first result has gaps when it is meshed** is refused at the end of the command, after the other ways of the shell were passed over (R4-2, the same in rc.3): an L of 40 mm with a round of 1 mm at an outer edge, wall 2 mm, open below. The round made after the shell works. `shell_sanity` should look at the gaps. **Half a step**, risk low.
- [ ] **The cavity of a cone past its tip** (R4-2, the same in rc.3): a closed shell whose wall leaves the inner cone shorter than the body gives a second small cone behind the tip, so the wall is thinner there and the volume of the cavity too large (a cone 7 to 2.02 mm, 18.5 high, wall 4: 26.4 mm³ instead of 22.0). **Half a step**, risk low.
- [ ] **What the random sequences left** (R4-2): a closed shell of a disc whose chamfer is wider than the wall is refused although it could be made (the message names a wall that works); a round beside rounds or a pull of
  their face can take 40 s to 5 minutes before it is refused (a shell of 1.5 mm once took 207 s), because the rounds are taken out and made again in several ways (an end of the search as soon as the first way says why would do). **1 step**, risk medium.

- [ ] **The exact helix of a thread** (variant b) of [design/thread-cuts.md](design/thread-cuts.md)): the crests and the roots of a thread made by the program become
  pieces of the real cylinder (or cone) bounded by helical edges that are exact lines on it, the flanks ruled surfaces between those edges, sewn into a closed solid and
  added to the core or cut into the bore as today. A tool on the radius of a crest or a root then lies on the same surface as the face of the thread, and the cut needs
  no tool moved by 0.001 mm (R3-4). Springs (a circle along a helix) and rounded crests stay as they are. **Estimate: 3 to 4 steps** (the construction and its checks 1
  to 2, the tests and the helix matrix extended by the cases of the study half a step, the functions that meet the new faces 1). **Risks:**
  * medium: the functions that meet a new kind of face (near faces and thin parts, the recognition of holes, which must not take the strips of crests for a hole, the
    map of the wall thickness, the preparation of the surface for the mesher) may fail where the tests do not reach;
  * files: none for opening them (a file keeps the faces of its bodies, not the history of the sweep), but old threads stay approximate and keep the help of R3-4; an
    exact thread in an old model means cutting the old one away on a length and making it again;
  * the helix matrix changes little (its trapezoid failures are a merge that splits, the springs stay a general sweep): the gain is measured only on the cases of the
    study added to it;
  * the Thread tool of the roadmap (the window, the standard sizes) is a new function on top of it.

**What is prepared (R4-2, the program does not use it yet):**

* `Solid::exact_thread`: the exact thread is made, joined and cut in the tests; straight threads pass all 264 cases of the helix matrix. Left: the 54 cases on a cone, the choice of it by the sweep, and the functions that meet the new faces
  ([design/thread-cuts.md](design/thread-cuts.md)). **2 steps** of the 3 to 4 above.
* `rolidium_mesh::measure`: the regions, distances, angles, sections and deviations of a mesh ([design/mesh-measurement.md](design/mesh-measurement.md)). Left: the panel and the tools of the MCP below. **1 to 2 steps**, risk low.
* The import measured on 147 meshes of our own bodies ([design/mesh-import.md](design/mesh-import.md)). First: the result compared with the mesh at the end, a cone preferred to a ball for a countersink, a ball and a ring without an edge
  (**1 step**, 22 cases); then the small rounds of a case and the crossing of two cylinders (**2 to 3 steps**, 16 cases); then the noise of scans (**2 steps**, 47 cases).

0.5.1-rc.1 is a round of tests of the import of STL and 3MF and of the conversion to a body, aimed at the shapes that fail today (see [After 0.3.2](#after-032): cylinders, spheres and tori are found, but the faces do not sew); 0.5.1 brings the improved importer (D180).

With it comes the measurement of a mesh by [design/mesh-measurement.md](design/mesh-measurement.md) and four tools of the MCP, so that an agent can measure a mesh, describe the part and draw it again with the tools of the program:

* `mesh_regions`: the regions of the mesh with their kind, their sizes and the scatter of the fit;
* `mesh_section`: the outline of the mesh in a plane as lines and arcs;
* `mesh_measure`: a distance or an angle between regions;
* `mesh_deviation`: the distance of the mesh from a body: the mean, the largest, the share within a tolerance and where it does not fit.

The agent says which sizes it rounds and why; free shapes stay with the importer and the simplification of the mesh. The families of simulations of [The next series after 0.5.0](#the-next-series-after-050-the-plan-d132-d133) follow from 0.5.2, one family per version, 0.5.3 excepted.

## 0.5.3: the look of the view

From textbook methods only (the Cook-Torrance model with the GGX distribution, light from a surrounding environment, filmic tone mapping); no code or assets taken from other programs, no downloaded environment pictures: the environment is generated in code.

1. A realistic look of the view as the default, with a switch to today's technical look (flat shading, strong edges) in the toolbar and in Settings: a highlight from the main light, a soft light from a generated environment (lighter sky above, darker ground below), tone mapping that rolls off bright highlights instead of clipping them, a slight brightening at grazing angles. Edges stay visible but lighter. The highlight must never drown the colour of a selection, the hints of snapping or text in the view. No shadows and no ambient occlusion in the working view. It keeps to the guard of the memory of the graphics card (D177): a few MB more, and the fall back to a smaller resolution keeps working.
2. Material presets for the look: matte PLA, glossier PETG, steel, aluminium; a body with a material from the strength analysis takes its look from it.
3. A picture for presentation (a button and a tool of the MCP): a resolution above the window, smoothing by supersampling, a soft shadow on a ground plane, ambient occlusion, an optional transparent background, saved as PNG. It is drawn once, so it costs only at that moment. No path tracing.

## After 0.3.2

* **Meshes made of small details (body-edc.stl)** become flat faces only: the cylinders, spheres and tori are found, but the faces do not sew together (113 edges stay open at the tolerance 0.05); the case is kept for after the release.
* **A container with a round bottom** (cylinders r = 1 next to the torus of the bottom cut off) was not reproduced without the file.
* **Rounds:** *Merge* (where the rounds of close edges overlap, fill the narrow gap and round it as one shape) and *Up to* for a round (the radius so that the round reaches a clicked edge or face, e.g. a full round of the top of a wall).
* **Colours** of bodies and faces in STEP and 3MF export.
* **A fault inside the kernel on Windows** and in the threads of Open CASCADE's own pool is not turned into an error yet (see D78).
* **Trim** removes the pieces of one drag as several steps of Undo; one step for the whole drag.

## Done

What is finished is listed in the [changelog](../CHANGELOG.md). Items that were on this page before:

* **Notice of a new version** (0.2.0). With the consent of the person (a small card at the first start, a switch in Settings), the program asks rolidium.com at most once a day, in the background, whether a newer
  version exists. The question carries the version of the program, the name and main number of the system and the architecture, and nothing else. The notice offers *Download* (the fixed download page, opened in the
  browser: the program downloads and starts nothing) and *Skip this version*. `rolidium cli`, `rolidium mcp`, `--selftest`, `--bench`, `--diagnose` and `ROLIDIUM_OFFLINE=1` never do it. See [PRIVACY.md](PRIVACY.md).
* **Sending diagnostics** (0.2.0), only when the person asks: they see what is sent (every file with a check box, the picture of the window first), can add a note and an e-mail, and nothing leaves before they confirm.
* **Packages for Linux** (0.2.0): a `.deb`, an `.AppImage` and the tar.gz, made by `scripts/package.sh` together with the Windows zip.

## State after the step 0.4.3 (development)

Done: the strength analysis has a mesher that follows the surface (Netgen, D121), the recovery of the stress over patches, a check of settling over three meshes, the panel Analysis in the window with the setup in the file (D122) and a verification table (the beam, the plate with a hole, the thick pipe, the bracket). Also done (0.5 step, D123, D124): the map of the stress on the part in the 3D view, forces on an edge or at a point and in any direction, holds in one or two directions, the safety across the layers, the refinement by the error of the elements, a faster solution (METIS) that Cancel can stop, the Hole tool and the Spline tool in the window. Open: a hole and a spline as links that remember their parameters, the face numbers through the history of the kernel, a long operation of the MCP as a background job, the merge of many bodies by a tree, the stress map inside a section, the check against a real part.

## The graphics processor (an intention, D140)

The linear static analysis stays on the processor (double precision, memory, and most of the time is the mesh). The graphics processor through `wgpu` is for the virtual wind tunnel (the lattice Boltzmann method) and for the explicit dynamics of an impact; an iterative solver in mixed precision on it is a possible later experiment, to be measured, not a plan. No code for it yet.

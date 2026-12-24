<p align="center"><img src="assets/appicon/png/rolidium-128.png" alt="Rolidium logo" width="96"></p>

# Rolidium

**Direct-modeling 3D CAD for mechanical parts, with a built-in static strength analysis (experimental) and a live MCP server for AI agents. For Linux and Windows.**

* **Direct modeling:** push and pull the faces of the part instead of editing a feature tree.
* **Strength analysis (experimental):** hold some faces, load others, and the program shows the stress on the body and says whether the part holds, with what safety and how accurate that number is. [More below](#strength-analysis-experimental).
* **Live MCP for AI agents:** an assistant builds and measures the model in the running window while you watch. [docs/MCP-LIVE.md](docs/MCP-LIVE.md)

Release candidate with the strength analysis: [0.5.0-rc.3](https://github.com/MrRolid/Rolidium/releases/tag/v0.5.0-rc.3).

Rolidium is a direct modeling CAD: you push and pull faces instead of editing a feature history.
Today it models parts, reads STEP, STL and 3MF, and exports STL, 3MF and STEP (3D printing, input for manufacturing); CAM for CNC machines (toolpaths for milling) and output for laser cutting will come later.
Written in Rust on the Open CASCADE geometry kernel, with an egui/wgpu interface. Free and open source under the AGPL-3.0.

Web: [rolidium.com](https://rolidium.com) · Support forum: [rolidium.com/forum](https://rolidium.com/forum) · Download: [rolidium.com/download](https://rolidium.com/download)

> **Status: alpha.** Rolidium is under active development and not ready for production work. Expect missing features, rough
> edges and changes to the file format. Keep copies of important models (STEP export is a good archive format).

| A part | The stress on a part |
| --- | --- |
| ![A flange modelled in Rolidium](docs/images/02-flange.png) | ![The map of the von Mises stress on the L-bracket of the examples under a load of 100 N, with its scale and the mark of the smallest safety factor](docs/images/analysis-stress-map.png) |
| A flange modelled in Rolidium. | The strength analysis (experimental): the stress on a loaded bracket. |

## Download and install

Packages for Linux and Windows and their SHA-256 checksums (`SHA256SUMS`) are on the [releases page](https://github.com/MrRolid/Rolidium/releases) and on [rolidium.com/download](https://rolidium.com/download).
Check the download against the checksums: `sha256sum -c SHA256SUMS` (Linux), `certutil -hashfile <file> SHA256` (Windows).

**Debian, Ubuntu, Linux Mint (the `.deb`)**

    sudo apt install ./rolidium_0.5.0-rc.3_amd64.deb

This puts `rolidium` (and the links `rolidium-cli` and `rolidium-mcp`) into `/usr/bin`, adds a menu entry with its icons and makes `.rolidium`
files open in Rolidium. Remove it with `sudo apt remove rolidium`. In Cinnamon (Linux Mint) the icon in the menu may appear only after the panel is restarted (Alt+F2, `r`, Enter) or after you log in again.

**Any Linux (the `.AppImage`)**

    chmod +x Rolidium-0.5.0-rc.3-x86_64.AppImage
    ./Rolidium-0.5.0-rc.3-x86_64.AppImage

Without FUSE (some containers and minimal systems): `./Rolidium-0.5.0-rc.3-x86_64.AppImage --appimage-extract-and-run`. The AppImage uses the libraries
of the system like the other Linux packages; nothing is installed.

**Any Linux (the `.tar.gz`)**

    tar xzf rolidium-0.5.0-rc.3-linux-x86_64.tar.gz
    cd rolidium-0.5.0-rc.3
    ./rolidium
    ./install-desktop-entry.sh      # optional: a menu entry and the icon for the current user, no root needed

**Windows**

Unpack `rolidium-0.5.0-rc.3-windows-x86_64.zip` into a folder you choose and start `rolidium.exe`. There is no installer and nothing is written
outside the folder, except the settings (`%APPDATA%\rolidium`) and the log and autosave (`%LOCALAPPDATA%\rolidium`).

**Minimum requirements**

* Windows 10 or 11, 64-bit.
* Linux x86-64 with **glibc 2.35 or newer** and libstdc++ 12 or newer: Ubuntu 22.04 and later, Debian 12 and later, Linux Mint 21 and later, Fedora 36 and later. Older systems (Debian 11, Ubuntu 20.04, RHEL 9) do not run it.
* A graphics card with DirectX 12 (Windows), Vulkan or OpenGL 3.3 (Linux), and its driver. Without one, Rolidium draws by software, which works but is slow.
* Free memory on the graphics card for the view: about 100 MB at 1920 x 1080 with smoothing (4x anti-aliasing) and 40 MB without it; about 170 MB at
  2560 x 1440 with smoothing and 60 MB without it; plus the model. When the card has too little, Rolidium lowers the smoothing and then the resolution of the
  drawing by itself and says so in the status line (Settings choose them and try the chosen quality again).
* Memory: a small model needs little; a document with hundreds of bodies needs hundreds of MB (the router demo: about 400 MB). The strength analysis needs memory by
  the nodes of its mesh: measured about 0.5 GB for 28,000 nodes, 3.3 GB for 130,000 and 5.6 GB for 220,000; estimated about 10 GB for 330,000 and 32 GB
  for 750,000 (the factor of the matrix grows faster than the nodes). A calculation starts when its need with 15 % added and 1 GB left to the system fits in
  the free memory (the swap is not counted): 16 GB free are enough for about 390,000 nodes, 32 GB for about 660,000. Otherwise the size of the elements that
  fits is offered, and a calculation below the physical memory can be started anyway (the machine may then slow down much).

**A new, unsigned program.** Rolidium is new and its Windows program is not signed with a certificate. Windows SmartScreen may say "Windows protected your PC"
(choose *More info*, then *Run anyway*), and some antivirus programs may block or quarantine `rolidium.exe` as unknown. It is a false alarm: the
program is open source, you can check the download against the SHA-256 checksums, and you can build it yourself ([BUILDING.md](BUILDING.md)). Add the folder of
Rolidium (or the file) to the exceptions of your antivirus (in Windows Security: *Virus & threat protection* > *Manage settings* > *Exclusions* > *Add or remove exclusions*).
If your antivirus vendor lets you report a false positive, please do; the details for that are in the release.

To build the program yourself, see [BUILDING.md](BUILDING.md).

## What it looks like

![Rolidium window with a flange](docs/images/window-model.png)

| Helix with a live preview | Sketch plane named in the view |
| --- | --- |
| ![Helix tool](docs/images/window-helix.png) | ![Moving the sketch plane](docs/images/window-sketch-plane.png) |

![Measure tool: the angle between two faces](docs/images/window-measure.png)

## Example parts

Ten bigger models, from an electronics box to a gantry CNC router with 338 bodies, are in [`examples/demos`](examples/demos/) (public domain, CC0 1.0, while the rest of the repository is AGPL-3.0-only).

Every part below is built by a short script for the headless tool, see [`examples/`](examples). The scripts run in the test suite
and check the volume of the result, so they stay correct.

| | | |
| --- | --- | --- |
| ![Bracket](docs/images/01-bracket.png) | ![Flange](docs/images/02-flange.png) | ![Funnel](docs/images/03-funnel.png) |
| L-bracket with holes and rounded bends | Flange with bolt circle, hub and chamfer | Funnel: ruled loft between two rings |
| ![Turned part](docs/images/04-turned-part.png) | ![Box with pocket](docs/images/05-box-with-pocket.png) | ![Slotted plate](docs/images/06-slotted-plate.png) |
| Turned part: revolved profile with a groove | Box with chamfered edges and a pocket | Plate with a slot made of arcs, rounded corners, holes |
| ![Bent tube](docs/images/07-bent-tube.png) | ![Spring](docs/images/08-spring.png) | ![M10 thread](docs/images/09-thread-m10.png) |
| Hollow tube swept along a line, an arc and a line | Spring: a circle swept along a helix | External thread M10 x 1.5: a V profile swept along a helix and cut from a cylinder |

## Features

Everything listed here works today.

**Modelling**
* Pull and push faces and sketch regions with the mouse or a typed distance; add, cut or automatic mode; pull *up to* a vertex, edge or face.
* Move and rotate bodies, also as a copy.
* Patterns along a line or around an axis, mirror, and groups of bodies. A pattern or a live mirror is a *link*: change the source and the pieces follow, change the numbers of the link at any time.
* Combine bodies: merge, cut, intersect. Every result is checked against an independent volume calculation, and a result that does not add up is refused.
* A new volume that touches or overlaps a body joins it (a body of its own only when it touches nothing); cut mode takes it out of the bodies it overlaps.
* **Fill** (`F`): the closed flat loop an edge belongs to (the edge of a hole, the inner circle of a pipe), or sketch lines or a 3D line, becomes
  a region with the exact geometry (a circle stays a circle) and Pull starts with it: close a hole or make a plug.
* **Join ends** (`J`): connects open lines, arcs and 3D lines whose ends are closer than a chosen gap, from the closest pairs; tiny gaps are
  welded, larger ones get a line; live dashed preview, one step of Undo.
* Revolve a profile about an axis.
* Loft between two or more profiles (sketch regions, flat faces or circular edges), ruled or smooth, with rings and holes; a ruled loft between coaxial circles is a real cone.
* Shapes in a sketch (`E` opens their section in the top bar, one icon each): an ellipse, a superellipse, a wing profile of the four-digit or the five-digit series, a profile from your file of coordinates, a regular polygon, a star, a slot, a rounded rectangle, an annulus; *Offset* beside *Trim* offsets an outline; a smooth curve of a sketch gives ONE face on the body made from it.
* Shapes in an open sketch are dragged by their outline or, when selected, by their inside or by the handle of the move in their middle; the grips at the quadrants, ends and corners change the size.
* A skin through sections with guide curves, round ends and a wall (a fuselage, a wing), the offset of a body, a body split by a plane, the sections of a body as sketches (ribs, frames): tools of the agent and of scripts.
* An elbow between two tubes: a loft of two profiles with *tangent* ends leaves each profile square to its plane and goes on from the walls of the tubes (an exact part of a torus when one arc fits, a smooth path otherwise; profiles with a hole give a hollow elbow).
* The diameter of a round face is changed in the panel, by a pull or by the agent: the outside or the bore of a tube, a hole, a pin, a round of a corner, also with a chamfer or a round on its end; a change that cannot be made says why and gives the limit.
* Copies of bodies: Ctrl+C / Ctrl+V (also between documents), Ctrl+D, *Duplicate* in the menu of a body, `duplicate_body` for the agent.
* Sweep a profile along a path: a 3D line, a helix, a chain of sketch lines and arcs or a chain of edges; hollow profiles (pipes), sharp or rounded corners,
  Add / Cut / New body. Threads and springs come from a helix; results are checked and a self-intersecting sweep is refused.
* 3D lines (points that snap to vertices, edge midpoints, circle centres and points of sketches; X, Y, Z locks, typed length, corner radius) and helices
  (axis from a cylindrical face, a straight edge or a point; pitch, height or turns, handedness, start and cone angle) as curves of the document.
* Round and chamfer edges (also symmetric or with an angle and a side), whole smooth chains (also the pieces of a loft outline), concave edges;
  every result is checked and a damaged one is refused with a clear message that names the largest size that still works; change the size later or bring the sharp edge back.
* Measure: pick two elements (vertex, sketch or curve point, edge, face); distance with its X, Y, Z parts, angles, the distance of parallel faces or cylinder axes,
  with dimension lines in the view. Ctrl+click takes a point (middle of an edge, centre of a circle).
* Mass of a body for a chosen material (steel, aluminium, brass, copper, PLA, PETG, ABS or your own density).
* Long calculations run in the background and can be cancelled with the Cancel button or Esc; the model stays exactly as it was.

**Sketching**
* Line, rectangle, circle and arc (including arcs that continue a line or arc tangentially), with typed dimensions.
* Snapping to the grid, endpoints, midpoints, centres, extensions, perpendiculars and 3D points of the model, with guides that show why.
* Sketch on a base plane, on a flat face, on the plane tangent to a curved face, or on a plane moved along its normal (drag, type a distance or pull it *up to* a vertex or face).
* Closed regions are found automatically, including regions with holes.
* The view turns square to the sketch plane and back (animated; can be switched off); the plane is named in the view (XY, XZ, YZ with its offset, or Face).

**Files**
* Native `.rolidium` documents (a zip archive; format described in [`docs/FILE-FORMAT.md`](docs/FILE-FORMAT.md)) with atomic saving,
  automatic recovery after a crash and recent files.
* STEP import and export, binary or ASCII STL export with fineness presets and a live size estimate. STL has no units: Rolidium always writes it in millimetres (a test checks that a cube of 20 mm is 20 mm in the file: run `scripts/stl-scale-check.sh`, it prints the expected and the measured box).
* STL and 3MF import as a mesh that can be edited and converted to a solid (planes, cylinders, cones, spheres and tori are recognised; not every mesh can be converted), 3MF export; see [docs/MESH.md](docs/MESH.md).
* A built-in file dialog with places, mounted disks, a folder tree, sortable columns, a typed path with completion and a filter.

**Interface**
* The Selection panel shows volume, surface area, mass and size of a body, area and diameter of faces, length and radius of edges (sums for several); a click copies a value.
* Undo and redo of everything, a document tree, hide and show, rename, delete. **Every body has a name** (free text, shown in the list and in the Selection panel; rename it with `F2` or a double click, one step of Undo). The name is saved in the file, kept by operations (a copy has the same name, a merged body keeps the name of its target), given with `name "..."` in `rolidium cli` and MCP, and written to and read from STEP files. The list of bodies scrolls, and follows what you pick in the model.
* **Smooth display.** A circle or a hole stays round when you zoom in: the faces in view are meshed again in the background for the pixel at their own distance, with a budget of triangles shared by the bodies in view (a hole of 6 mm in a plate of a document of 300 bodies is within half a pixel of the exact circle).
* **Fast in big documents.** An operation, Undo or Redo costs what the changed bodies cost, not what the document costs: the router demo (338 bodies) moves a screw in about 25 ms and pulls a face of a small body in about 60 ms (measured under load, see [docs/PERFORMANCE.md](docs/PERFORMANCE.md)). The meshes of the bodies, the reading of a file and the booleans use several cores (below).
* **Demo models:** ten models from an electronics box to a CNC router with 338 bodies in [`examples/demos`](examples/demos/) (public domain, CC0 1.0).
* Buttons show with a traffic light whether they can be used now and why not; Sketch is the main button (it becomes "Finish sketch").
* Dark (default) or light appearance, or follow the system; a toolbar above the view and floating panels you can drag away from the model.
* Interface in English, Czech, German, Spanish, French and Japanese; more languages by adding a text file. Icons and a help card for every tool.
* Graphics: a real graphics card is preferred over software drawing, the backend (auto, dx12, vulkan, gl) can be chosen in Settings or with `--backend`,
  and *About > Save diagnostics* (or `rolidium --diagnose`) writes a zip with the adapters, the log and test pictures for a bug report (no personal paths).

**Headless and AI assistants**
* `rolidium cli` (also available as `rolidium-cli` on Linux) runs scripts without a window: build parts, save them, export STL and STEP and render pictures.
* `rolidium mcp` is an MCP server, so that an AI assistant (Claude Code, Claude Desktop, ...) can build, inspect and export models and get pictures of them
  without a window; see [docs/MCP.md](docs/MCP.md). Files only under a directory given at start, no network, a time limit per operation. `rolidium mcp-config` prints ready-made commands that connect it to a client.
* **Live MCP (0.4.2):** `rolidium mcp --live` hands the steps of the agent to the running window over a local channel (no port, no network), so that you watch the model grow, with captions, the outlines of what changed, the mistakes and their corrections; a recording mode (F10) for videos and *Replay the build*. The guide for a beginner is [docs/MCP-LIVE.md](docs/MCP-LIVE.md).

## Strength analysis (experimental)

> **Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property.** The program says this with every result.

Select a body, hold some faces, load some faces, press **Calculate**: the window shows the stress on the body, says whether the part returns to its shape, is deformed for good or breaks, and how accurate the number is. It is in the window (the panel *Analysis*), in `rolidium cli analyze` and in the MCP (`analyze`), with the same numbers. It first came in the release candidate [0.5.0-rc.1](https://github.com/MrRolid/Rolidium/releases/tag/v0.5.0-rc.1).

| The map of the von Mises stress | The summary of the result at the top of the panel |
| --- | --- |
| ![The L-bracket of the examples under a load of 100 N: the map of the stress with its scale, the mark of the smallest safety factor and the yellow marks of the places where the stress cannot be believed](docs/images/analysis-stress-map.png) | ![The summary of the result in the panel of the analysis: the verdict "The part holds" in large green letters, the safety against yield, the largest stress that is believed and its place, the largest movement, the accuracy of the calculation, the load at yield and at break, the material, the notes, the warning, and the buttons Copy summary and Export report (PDF)](docs/images/analysis-panel-verdict.png) |
| The bracket with 100 N on the top of the wall, the plate held. | The part holds; it yields at 8.9 times the load. The block can be copied and exported as a report (PDF). |

| The stress inside the body, on a section | Holds and loads on faces |
| --- | --- |
| ![The same bracket cut by a section plane: the cut surface is coloured by the stress inside the body](docs/images/analysis-section.png) | ![The plate of the bracket held (blue cones) and a force on two faces of the upright wall (an arrow with its size)](docs/images/analysis-loads-faces.png) |
| The cut shows the stress inside the body. | A face is held (blue cones); one force of 100 N is shared by the two marked faces. |

**What it does.** Linear static analysis on a mesh of tetrahedra with ten nodes (Netgen, linked statically), one material from a table of 14 (metals and the plastics of 3D printers, and the steel of the verification cases) or your own numbers, ideal connections. The solver computes the general three-dimensional elasticity on solid elements, so it is not limited to bars and beams: any shape that can be meshed with tetrahedra (a bracket, a housing, a hub, a thick plate) is calculated the same way, and the verification cases on bars are only the ones with exact answers. **What it does not have:** shell and beam elements (a thin wall or a slender member has to be meshed through its thickness, at least two elements, which makes thin-walled structures expensive or out of reach), contact between parts, plasticity, large deformations and dynamics. A printed part is taken as a full part of one uniform material: the layers, the infill and the direction of printing are not modelled.
* **Holds:** a face that does not move, or one that holds some directions only (a symmetry, a guide).
* **Loads:** a force on a face, on many faces (one total shared by the areas, or on each), on an edge or at a point, in an axis, square to the faces, or turned with the mouse; a pressure; the total force of a wing or a beam spread **along the span**. Forces in N, kN or MN, pressures in Pa, kPa or MPa. *Select connected faces* takes a whole skin made of strips.
* **The result at a glance:** one block at the top of the panel, always in the same order: the **verdict on the part** (it holds, it is deformed for good, it probably breaks), the safety against yield, the largest stress that is believed and where it is, the largest movement, **the accuracy of the calculation** with its estimate (settled or not, and by how much the last two meshes differ), the load and the force at which the part yields and breaks, the material with its values; then the notes and the warning. The stress is shown on the body and on a section. Where the theory gives an infinite stress (the end of a support, a force with no width, a sharp inner corner) the place is marked and left out of the number that is believed; that number is a peak of the part itself.
* **Thin walls and the raw numbers:** the summary counts the elements through the thinnest wall (below two the stress there is not to be trusted) and the layer *Mesh through the walls* shows where; *Export results (CSV, VTK)* writes the whole field (every node with its place, movement and stress, and the grid of the elements) for a spreadsheet or a program that draws fields.
* **The report:** *Export report (PDF)* writes the result on A4 pages (the file, the date and the version, the warning, pictures of the stress map with its scale, the setup, the summary, the table of the meshes, the places that are left out, the strain gauges), in the language of the program; a name that ends with `.md` gives Markdown. *Copy summary* puts the block into the clipboard. From the command line: `rolidium analyze setup.txt --report result.pdf`; an agent: the parameter `report` of the tool `analyze`.
* **The check of the accuracy:** the body is calculated on up to three meshes, finer where the error is large, until the stress changes by less than 5 %; the panel lists every mesh.
* A **printed part** has two safeties (along the layers and across them); **virtual strain gauges** read the strain on a face.
* **Before the start** the program says the forecast: the elements, the time and the memory; a calculation that would not fit in the free memory is not started.

**How well it works.** It was checked against solutions that can be worked out by hand and against uniformly fine meshes: a cantilever beam within 1 % (deflection -0.8 %, stress +0.2 %), a cantilever under an even pressure -0.8 %, a force on the edge of the end -0.9 %, a load along the span +0.1 to +0.5 %, a strain gauge -0.5 %, a printed bar across the layers -0.6 %; a plate with a hole and a thick pipe under pressure within 1 % away from the stress concentration, 6 to 10 % at the concentration on a coarse mesh. The bracket of the examples checked against a uniform mesh of 85 000 elements: +1.7 %. In a round **the accuracy is about 5 %**. The numbers and the cases are in [docs/SIMULATION.md](docs/SIMULATION.md); the plan of the verification, with the reference cases and their tolerances, is published in [docs/verification/](docs/verification/). From 0.5.0-rc.2 the program runs it: `rolidium --verify` checks the formulas, the cross sections cut from the geometry of a body and the solver on the solid bars of the document (62 of 66 values of the solver pass; the others, and what the solver cannot do yet, are listed in [docs/SIMULATION.md](docs/SIMULATION.md)), and ready files of the cases are in [`examples/verification/`](examples/verification/).

**Main limits.** Linear statics only: no plasticity, no contact, no large deflection, no buckling, no vibration, no shells. Over the yield strength the numbers are only a guide. A printed material is an estimate. A big task takes minutes (the mesh is made again in every round; the mesher uses one thread). On Windows the analysis was tried under Wine only. The full list is in [docs/SIMULATION.md](docs/SIMULATION.md) and in the notes of the release.

## First steps

A new document starts in a sketch on the XY plane with the Circle tool. At the start of the program you first see the isometric view with
the grid and the axes for half a second, then the view turns square to the plane (a click or a drag stops the turn). A short guide shows
hints next to the place they are about: click for the centre of a circle and again for its size (or type it), press `P` to pull the shape into
space, grab it and drag or type a height and press `Enter`, and, once you have a body, how to turn (right or middle mouse button), move
(the same with `Shift`) and zoom (mouse wheel) the view and that any flat face can be drawn on (select it, press `K`). Every hint can be closed,
and "Do not show the guide again" switches the guide off. Settings can turn off the sketch at the start of a new document and the guide; the
About window has "Run the guide again". Opening a file, restoring after a crash, `--demo` and the `cli` and `mcp` modes do not start it.

## Known limitations

* **Alpha software.** Features are missing, and the file format may still change.
* **Graphics without a proper driver.** On Windows with only the built-in software adapter ("Microsoft Basic Render Driver", i.e. no
  graphics-card driver installed), the grid and sketches may not be drawn. Install the driver of your graphics card. The window was
  verified on real Windows with an AMD Radeon RX 580 (an earlier build). On Linux, software rendering through Mesa works, just slowly.
* **Graphics drivers on Windows.** With `auto`, Rolidium uses DirectX 12 first (with a real graphics card), then Vulkan, then OpenGL, and
  software drawing last; Vulkan is not even loaded while DirectX 12 works. The reason: older Vulkan drivers of Intel integrated graphics
  (seen with `igvk64.dll` 31.0.101.2137) crashed the program at start. If a start does not get through, the next start skips that backend,
  remembers it in the settings and says so once; choosing `auto` in the settings (or starting with `--backend auto`) forgets it. A
  backend can be chosen by hand with `--backend dx12|vulkan|gl`. The log (About > Save diagnostics, or `rolidium.log`) names the last
  graphics step. This was tested only with a simulated crash on Linux and under Wine, not on a machine with the crashing driver.
* **Machine translations.** The German, Spanish, French and Japanese texts are machine translations waiting for a review by native
  speakers. Corrections are welcome (see [CONTRIBUTING.md](CONTRIBUTING.md)).
* **Operations that are refused.** Rolidium checks every result (valid solid, volume, self-intersection) and refuses an operation whose
  result fails the check, leaving the model unchanged. Combining a body swept along a helix (a spring, a thread) with a cylinder can
  therefore be refused in some cases, typically when the spring sticks out through the end faces of the cylinder. Try a different
  order, a cut instead of a merge, or a slightly different size. An exact construction of threads is planned for 0.5.1 (see the [roadmap](docs/ROADMAP.md)).
* **Windows is tried under Wine, not on a real computer.** The Windows program of 0.5.0-rc.3 is built on Linux. Under Wine its self-test passes, and in the window an operation is cancelled, the window is closed during one
  and an analysis is calculated (drawn by software through Vulkan; the DirectX 12 of Wine does not bring the window up). The command line and the MCP mode over pipes were checked under Wine too. **Not verified on a real
  Windows computer:** this version as a whole, the command-line modes in cmd.exe and PowerShell, the sounds, and the local channel of the live MCP. Reports are welcome.
* **Speed limits.** In a big document the kernel still does some work one call at a time: the facts about the faces and the validity check of a body wait for one lock of the kernel, so opening the router does not
  get faster beyond about 4 threads, and the checks of touching and overlapping bodies (and the slow test of the demos) do not use more than one core. A big document uses a lot of memory (the router: about 400 MB). Measured only
  with software graphics and under load; the numbers on a real graphics card are not measured by me.
* **The new-version notice and the sending of reports need the network.** The server at rolidium.com answers both. Without a connection nothing is shown for the notice, and the report panel offers to save the report
  to a file and to send it by e-mail.
* **The hand-made demo.** The router in `examples/demos/10-cnc-router` was built by a script and then edited by hand; its shapes are the author's. Some bodies of it overlap or touch nothing (the balls of the bearings,
  the nuts, the belt and the pulleys by design; five overlaps of screws with plates), see its README.
* **No CAM yet.** Toolpaths and G-code are planned (see the [roadmap](docs/ROADMAP.md)), but not part of this version.
* No permanent dimensions, constraints or drawings yet.
* Units: millimetres only for now.

## Measuring the speed on your computer

`rolidium --bench model.rolidium` opens the file in the window, times the first frame, turns the view for 5 seconds and prints the time of a frame (median and worst) with the name of the graphics adapter and the interface (Vulkan, Metal, DX12 or OpenGL); the result is also written to `rolidium.log`. After that it makes small changes to a small body of the document (a move, a pull, a rename, a selection, Undo and Redo) and prints how long each took from the confirmation to the frame that shows the result. The demo models in `examples/demos` are good files to try (the CNC router has 338 bodies).

`rolidium cli times` prints a table of the times of the main operations with their stages, and `rolidium cli times machine` the stages of a small operation in a big document (the router if its file is found, else a synthetic document of 340 bodies) next to the same operation on the body alone.

**Threads.** The calculations use one thread per core less one (at least one). Settings has the choice Auto, 1, 2, 4 and 8, and the environment variable `ROLIDIUM_THREADS` (a number, or `auto`) overrides it; it also applies to `rolidium cli` and `rolidium mcp`. The number is decided when the program starts: **a change in Settings takes effect the next time you start Rolidium** (Settings says so). More threads speed up opening files and making the display meshes (the router opens in 7.5 s with one thread and in 4.3 s with four or more); they do not speed up the checks of touching bodies or the STEP export, which still run one at a time.

## Headless use

`rolidium cli run script.txt` runs one command per line. A small example (a plate with a hole and a rounded edge):

```text
box 60 40 8
sketch top
circle 30 20 12
pull-region 0 -8 cut        # through hole, diameter 12
round 3 near 0 0 8          # round the edge that passes closest to this point
info                        # bodies, faces, volume
export-stl plate.stl
render plate.png 1200 900 iso
save plate.rolidium
```

See [`examples/`](examples) for larger parts and `rolidium cli help` or [`crates/rolidium-cli/src/spec.rs`](crates/rolidium-cli/src/spec.rs)
for the full list of commands.

Useful options of the application: `rolidium file.rolidium` opens a document, `rolidium --version` prints the version,
`rolidium --backend vulkan|gl|dx12` picks the graphics backend, `rolidium --diagnose` writes the diagnostics zip, `rolidium --help` lists the rest.

### Test your computer

One command tests the program on your computer (graphics, the helper process, the analysis, the memory, the MCP server, a window that is maximised; at most 20 minutes, windows open and close by themselves)
and writes one zip without personal data, to be attached to a report of a bug. Linux, after the installation of the `.deb`:

```sh
rolidium --selftest ~/rolidium-zkouska --computer
```

Windows, in PowerShell in the folder of `rolidium.exe` (the line waits for the end):

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8; .\rolidium.exe --selftest "$PWD\zkouska" --computer | Out-Host
```

More in [docs/TESTING-WINDOWS.md](docs/TESTING-WINDOWS.md).

## The network

Rolidium works without the network. Two optional functions connect to `rolidium.com`: a question once a day whether a newer version exists (only after you said yes; it sends the version and the system name and main
number, nothing else, no identifier of the installation; it can be switched off in Settings; the pre-releases are offered only to pre-release and development builds) and the sending of a report of a bug or an idea (only when you press Send in the panel at the bottom of the right column; the diagnostics and a picture of the program's own window are attached by default to a bug and not to an idea, and you can see and switch off every file first; the picture shows what is visible in the window, including the model). `rolidium cli`, `rolidium mcp`, `--selftest`, `--bench` and `--diagnose` never use
the network, and `ROLIDIUM_OFFLINE=1` switches all of it off. Details: [docs/PRIVACY.md](docs/PRIVACY.md).

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `S` `P` `M` `I` `L` `W` | Select, Pull, Move, Combine, Loft, Sweep |
| `T` `B` `Ctrl+G` | Pattern, Mirror, group the marked bodies |
| `Ctrl+C` `Ctrl+V` | Copy the marked bodies and paste them (also into another document that is opened afterwards); the copies are marked and the Move tool is on |
| `Ctrl+D` | Duplicate the marked bodies in one step (also *Duplicate* in the menu of a body) |
| `Ctrl+C` `Ctrl+V` `Ctrl+D` (shapes) | Copy, paste and duplicate the selected shapes of a sketch (also a whole sketch chosen in the tree); the pasted shapes are selected and can be dragged at once |
| Arrow keys (shapes) | Move the selected shapes by one grid step |
| `M` (shapes) | Move and turn the selected shapes by numbers: dX, dY and an angle about a point |
| `H` | Helix |
| `E` | Measure |
| `F` | Fill (a closed loop of edges or lines becomes a region) |
| `J` | Join ends (connect open lines that almost meet) |
| `K` | Sketch (on the selected flat face, or choose a base plane) |
| `L` `R` `C` `A` (in a sketch) | Line, rectangle, circle, arc |
| `W` `E` (in a sketch) | Spline through points; shapes by formula (ellipse, superellipse, wing profile, offset) |
| `V` / `D` (in a sketch) | Plan view / leave the sketch and go back to 3D |
| `X` `Y` `Z` (3D line) | Lock the next segment to an axis; type a length and press `Enter` |
| `U` | Pull *up to* a vertex, edge or face |
| `Enter` / `Esc` | Confirm / cancel (`Esc` also cancels a long calculation) |
| `Delete` | Delete the selection |
| `F2` | Rename the selected body (also a double click on its name in the list) |
| `Ctrl`+click, `Shift`+click | Add to or remove from the selection |
| `Shift` while dragging | Switch snapping off |
| `Ctrl` held while drawing in a sketch | Switch the grid off (points, centres and guides still snap) |
| `Ctrl+Z`, `Ctrl+Y` (`Ctrl+Shift+Z`) | Undo, redo |
| `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S` | New, open, save, save as |
| File dialog: `Ctrl+L`, `Backspace`, arrows, typing | Type a path, go up, move, jump to a name |

## Translations

The interface texts live in plain text files, one per language (`assets/lang/*.txt`, English is built in). A new language is a copy of
one of them with the right-hand sides translated; files placed in `lang/` next to the program or in `~/.config/rolidium/lang/` are picked
up too. Corrections of the existing translations are very welcome as issues.

## Roadmap

A rough order, with no dates. Details and design notes are in [`docs/ROADMAP.md`](docs/ROADMAP.md).

**Next**
* 0.5.0: the release, when the open points of the release candidates are closed (real Windows computers, the memory of the analysis on more machines).
* 0.5.1: a better import of meshes (more of them become a solid), measuring a mesh, exact threads.

**Then**
* More kinds of simulation, one family per version.
* A Thread tool (metric threads on cylindrical faces), a draft of a face by a given angle.
* Permanent dimensions, units (inches), corner fillets in sketches.

**Later**
* 2D sections and laser cutting output.
* Drawings: 2D views and sections with dimensions, exported to PDF, SVG and DXF.
* CAM: 2.5D toolpaths first, then 3D, with safety checks and a G-code simulator.

## Feedback

Questions and help: the support forum at [rolidium.com/forum](https://rolidium.com/forum) (the web is [rolidium.com](https://rolidium.com)). Bug reports and ideas are welcome there and in
[GitHub Issues](https://github.com/MrRolid/Rolidium/issues). For graphics problems and crashes please attach the zip from *About > Save diagnostics*, or use the panel *Report a bug or an idea* at the bottom of the right column
(you see what is sent first; see [docs/PRIVACY.md](docs/PRIVACY.md)) and mention the report number you get. Security problems: see [SECURITY.md](SECURITY.md).

Code contributions from outside are not accepted for now; [CONTRIBUTING.md](CONTRIBUTING.md) explains why.

## Licence

Rolidium is free software licensed under the **GNU Affero General Public License, version 3 only** (AGPL-3.0-only); see [LICENSE](LICENSE). The demo models in `examples/demos` (models, scripts, descriptions and pictures) are under **CC0 1.0** (see `examples/demos/LICENSE`).

* **Commercial licence**: if the AGPL does not suit you (for example to build Rolidium into a closed product), a commercial licence is
  available. Write to connect@rolid.com.
* **Your files are yours**: the models, exports and other files you create with Rolidium (and, later, generated G-code) belong to you.
  The licence of the program does not apply to them.
* **Third-party components**: the licences of the libraries, the Open CASCADE geometry kernel and the fonts are in
  `THIRD-PARTY-LICENSES.txt`, shipped with the program, and in [`assets/legal/`](assets/legal).
* Rolidium makes use of facilities provided by the Open CASCADE Technology software.
* The name Rolidium and the logo are not covered by the AGPL; see [TRADEMARKS.md](TRADEMARKS.md).

Developed by Martin Vorel.
Published by Rolid spol. s r.o., connect@rolid.com.

## The project model

The core of Rolidium is open source under AGPL-3.0-only and is published by Rolid spol. s r.o. Some advanced functions (for example
advanced CAM strategies, a laser module and the movement of bodies with collisions) are planned as separate commercial modules. Why the
project keeps a single copyright holder is explained in [CONTRIBUTING.md](CONTRIBUTING.md).

## More documentation

* [BUILDING.md](BUILDING.md): building from source, Open CASCADE, the Windows cross-build
* [CONTRIBUTING.md](CONTRIBUTING.md): ideas, bug reports and code contributions
* [SECURITY.md](SECURITY.md): reporting vulnerabilities
* [TRADEMARKS.md](TRADEMARKS.md): the name and the logo
* [docs/MCP.md](docs/MCP.md): the MCP server for AI assistants
* [docs/SIMULATION.md](docs/SIMULATION.md): simulation, the main direction: the strength analysis (an **experimental** feature: *the result is a rough guide and does not replace the judgment of an expert; do not use it to design things whose failure could endanger health, life or property*; in the window and as `rolidium analyze`), the plans for the wind tunnel
* [docs/verification/](docs/verification/): the plan of the verification of the analysis (RLD-VER-001) and the list of its tests
* [docs/FILE-FORMAT.md](docs/FILE-FORMAT.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/ROADMAP.md](docs/ROADMAP.md),
  [docs/DECISIONS.md](docs/DECISIONS.md)
* [CHANGELOG.md](CHANGELOG.md)

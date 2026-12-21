# Rolidium as an MCP server

> **Watch an agent build in the window:** the live mode (`rolidium mcp --live`) and its beginner's guide are in [MCP-LIVE.md](MCP-LIVE.md).

`rolidium mcp` lets an AI client (Claude Code, Claude Desktop or any other client of the Model Context Protocol) build, inspect and
export a model **without a window**. It is part of the public core of Rolidium and is in both packages (Linux and Windows).

## One program, three modes

The package holds a single program, `rolidium`, with three modes: the window (default), `rolidium cli ...` (scripts, benchmarks) and
`rolidium mcp ...` (this server). A copy or a link named `rolidium-cli` or `rolidium-mcp` behaves like the mode of that name (the Linux package
contains such links). The MCP mode starts before anything else of the program and never prints anything but protocol messages to
standard output, which is what a client needs. On Windows the program is a window program; the command-line modes attach to the console
they were started from, and when a client starts the server with pipes, the pipes are used as they are.

All modes share the **table of commands** (`crates/rolidium-cli/src/spec.rs`), which is the single source of
truth: every row gives the script word of `rolidium cli`, the name of the MCP tool, a description written for a language model, the
parameters with type, unit and range, and how the parameters are written in a script line. A tool call is turned into such a line and run
by the very same `Runner::run_line` that runs scripts, and the JSON schema of every tool is generated from its row. A test checks that
every row has a handler, that every script command is in the table, and that the example lines run.

## What it speaks

JSON-RPC 2.0 over standard input and output, one message per line (the stdio transport of the specification), written by hand
(no library: the protocol is small and this keeps the licence check trivial). The server answers both eras of the protocol that
exist at the time of writing: the revision with the `initialize` handshake (2025-11-25 and older, the server answers with the version
the client asked for, or 2025-11-25) and the revision 2026-07-28 with `server/discover` and the version in the `_meta` of every request
(results then carry `resultType: "complete"`; an unknown version gets error -32022 with the list of supported ones). It handles `ping`,
`tools/list` and `tools/call`; a tool that fails returns `isError: true` with an explanation, an unknown tool or bad request is a JSON-RPC error
(-32602, -32601, -32700). Batches are not supported. Every tool has an input schema and annotations (`readOnlyHint`, ...). Pictures come back as
`image` content (base64 PNG).

## Starting it and adding it to a client

    rolidium mcp --root /home/me/models [--timeout 30]

* `--root DIR` — the only directory the server reads files from and writes files to. A path is joined to it; `..`, absolute paths
  elsewhere and symbolic links pointing out are refused. Without `--root` all file tools are refused.
* `--timeout SECONDS` — the time limit of one operation (default 30, the same as the limit of the window in Settings; an analysis has at least 120 s). A slower one is cancelled (the cancellable calculation of the
  kernel), the model stays unchanged and the answer says so.

The server holds **one document in memory** for as long as it runs; the state stays between calls. There is no network access and no
command is ever run. Limits: a message line up to 8 MB, a file to open up to 200 MB, numbers inside the ranges in the schemas,
pictures up to 2048 x 2048.

The easy way: run `rolidium mcp-config` (add `--root DIR` to choose the folder). It prints ready-made commands for Claude Code and a JSON
configuration for other clients, with the real absolute path of the program where you unpacked it, so nothing has to be filled in.

Claude Code:

    claude mcp add rolidium -- /path/to/rolidium mcp --root /home/me/models

or in a project file `.mcp.json` / in the settings of Claude Desktop:

```json
{
  "mcpServers": {
    "rolidium": {
      "command": "/path/to/rolidium",
      "args": ["mcp", "--root", "/home/me/models"]
    }
  }
}
```

On Windows use `"command": "C:\\path\\to\\rolidium.exe"` (the same arguments).

## Threads

The server uses one thread per core less one for the calculations that can share the work (at least one). `ROLIDIUM_THREADS=2` (a number, or `auto`) changes that, for `rolidium mcp` and `rolidium cli` alike.

## The tools

The tools from `add_cylinder` on (colours, hiding, and the camera, caption, pace, X-ray and snapshot of the live window) are new in 0.4.1; the camera tools do nothing without a live window (they say so), and in the live mode `save_document` is done by the window and keeps the history of the build. See [MCP-LIVE.md](MCP-LIVE.md).

| Tool | What it does |
| --- | --- |
| `new_document` | Start an empty document |
| `open_document` | Open a .rolidium file (a path under the root directory of the server) |
| `save_document` | Save the document as a .rolidium file under the root directory |
| `import_stl` | Import an STL file (binary or ASCII) as a mesh, with units (mm, `inch`, `scale k`); answers with the size and the check of the mesh |
| `mesh_info` | Triangles, size and volume of a mesh |
| `mesh_to_document` | Makes a mesh a body of the document (saved in the .rolidium file, exported with the solids) |
| `mesh_check` | Holes, normals that disagree, edges of more than two triangles, degenerate triangles, loose pieces |
| `mesh_repair` | Join duplicate vertices and turn the triangles so that neighbours agree about the outside |
| `mesh_regions` | Planar walls and round holes or pins of a mesh, numbered |
| `mesh_pull` | Pull a planar wall of a mesh along its normal; the neighbouring walls stretch (refused with the reason when it cannot be clean) |
| `mesh_hole` | Change the diameter of a round hole or pin of a mesh |
| `mesh_undo` | Undo the last mesh_pull or mesh_hole |
| `mesh_redo` | Redo what mesh_undo took back |
| `mesh_scale` | Scale a mesh by different factors in x, y and z |
| `mesh_move` | Move a mesh |
| `mesh_rotate` | Turn a mesh about x, y or z |
| `mesh_mirror` | Mirror a mesh in the plane of x, y or z |
| `mesh_pattern` | Repeat a mesh along a line (one mesh of count pieces) |
| `export_mesh_stl` | Write a mesh as an STL file |
| `mesh_save` | Save a mesh in the compact form of Rolidium |
| `mesh_open` | Open a mesh saved with mesh_save |
| `export_stl` | Write a body as a binary STL file (for 3D printing) |
| `export_step` | Write a body as a STEP file (for other CAD programs) |
| `import_step` | Add the solids of a STEP file as new bodies |
| `add_box` | Add a box (a body) with one corner at the origin and the opposite corner at (x, y, z) |
| `rename_body` | Change the name of a body (free text, may repeat) |
| `start_sketch` | Choose where the next sketch shapes (line, rect, circle, arc) are drawn: a base plane (xy, xz or yz, optionally moved along … |
| `sketch_line` | Draw a straight line in the current sketch |
| `sketch_axis` | Draw an auxiliary axis (dash-dotted, no region); `plane-of S N`, `axis-of S N`, `direction-of S N` use it in a mirror or a pattern |
| `move_feature` | Move a hole or a pin of a body by a shift, or to given distances from the two nearest edges |
| `sketch_rectangle` | Draw an axis-aligned rectangle in the current sketch from one corner to the opposite one (a closed region) |
| `sketch_circle` | Draw a circle in the current sketch (a closed region) |
| `sketch_arc` | Draw a circular arc in the current sketch through three points: start, a point on the arc, end |
| `list_regions` | List the closed regions of the current sketch: a label, area in mm2, the centre, the size and the holes. The label stays with its region when others are used (D90) |
| `pull_region` | Extrude a closed region (by its label from `list_regions`) of the current sketch along the normal of its plane by a distance (mm). Add joins the bodies the new volume shares a face with or overlaps; when it cannot, the answer says what they share (a face, only an edge, only a point, nothing). A region of a sketch on a body pulled with `add` or `new` by a negative distance goes along the body when it lies beside it (a rib along a tube), otherwise it grows out of the face. A pull that fails with the border of the region exactly on the radius of a crest or a root of a thread is made with the region 0.001 mm larger (or smaller), and the answer says so; bodies of no volume a cut would leave are dropped, and a cut that then removes nothing is refused as nothing to remove (R3-4). The same help is given to several regions pulled at once, to `pull_face` and to a cut by `combine_bodies` (R3-5). A cut that leaves the body in one piece but shares no volume with it is refused as only touching; when `add`, `new` or `cut` took a distance without its sign (a region of a sketch on a face pulled out of the body by a negative distance), the answer says so (R3-6) |
| `pull_face` | Push or pull a flat face of a body along its normal by a distance (mm): positive grows the body outwards, negative cuts into it. A pull that fails with the outline of the face on the radius of a crest or a root of a thread is made with the prism of the face 0.001 mm larger (or smaller), and the answer says so (R3-5) |
| `round_edges` | Round (fillet) edges with a radius in mm |
| `fill_loop` | Fill: make a region of the closed flat loop of edges an edge belongs to (the edge of a hole, the inner circle of a pipe); pull the region with `pull_region` to close the hole or make a plug |
| `join_ends` | Join ends: connect the free ends of open lines and arcs (or 3D lines) that are closer than a largest gap; tiny gaps are welded, larger ones get a line |
| `chamfer_edges` | Chamfer (bevel) edges: cut the corner by a distance in mm, or with an angle (a second distance = distance times tan(angle)) |
| `combine_bodies` | Combine bodies: merge (union) the tools into the target, cut (subtract) the tools from the target, or intersect (keep the … |
| `move_body` | Move a body by a vector (mm), or move a copy of it |
| `duplicate_body` | Copies of a body (or of `bodies`): `count` copies in a row, copy k moved by k times `dx dy dz` and turned by k times `angle` about `axis` through `pivot`; each copy is a body of its own with the material, the colours, the visibility and a numbered name ("Tube (2)"); one step of Undo |
| `batch` | Several calls in one: `calls` is a list of {"tool", "args"} carried out in order; all or nothing (a failing step leaves the model as it was before the batch and the answer names the step), one step of Undo, and in the live window the view is drawn once, after the last step |
| `queue_status` | The call that runs (its tool, for how long) and the calls that wait behind it, each with its waiting time; answered at once, also while a long call runs |
| `rotate_body` | Rotate a body about an axis parallel to X, Y or Z through the centre of its bounding box (or through a given pivot), by an … |
| `delete_item` | Delete a body, a sketch or a curve by its number (as listed by describe_model) |
| `add_3d_line` | Add a 3D line (a path, not a body) through points x y z; with a radius the corners are rounded |
| `add_helix` | Add a helix (a path, not a body): a spiral about an axis, for springs and threads |
| `sweep_along_path` | Sweep a closed region of the current sketch along a path: a 3D line / helix from add_3d_line / add_helix (curve number), or a … |
| `loft_profiles` | Join the first closed region of every sketch, in the order the sketches were made, into one body (ruled = straight between … |
| | `loft_profiles` with `faces` ("<body> <face> <body> <face>": flat faces of bodies, the ring ends of two tubes) and `ends tangent` makes an **elbow**: the join leaves each profile square to its plane; two equal profiles whose axes meet are joined by an exact arc (a part of a torus), others by a smooth path; `start` and `end` scale the straight runs along the axes worked out from the profiles (1: the gentlest bend; the answer gives the runs in mm). The section is carried along the path without turning and the outlines are paired for the least twist (D164) |
| | `loft_profiles` `join` (D173) chooses the kind of join of two profiles: `direct` (default), `arc` (an elbow of a straight run, an exact arc and a straight run, for the same profiles whose axes meet; `radius` in mm, default the largest the room allows), `mitre` (each profile pulled to the plane that halves the angle between the axes), `smooth` (the tangent join: axes that pass each other, parallel axes, different profiles) or `auto` (what the window offers). An elbow that does not fit says how many mm are missing; the answer gives the kind, the radius and the volume the join adds |
| `revolve_region` | Revolve a closed region of the current sketch about an axis through the origin parallel to X, Y or Z (in the coordinates of … |
| `measure` | Measure the distance (and angle, parallel-face distance, axes distance where they apply) between two elements of a body |
| `set_material` | Set the material of a body, which decides its mass: steel, aluminium, brass, copper, PLA, PETG, ABS, or a density in g/cm3 |
| `mass` | Report the mass (g) of every body from its volume and material |
| `linear_pattern` | Make a pattern of a body along a straight line (a link): the body and copies at a spacing, also as a grid, or added to or cut out of another body (a row of holes from one cylinder) |
| `repeat_feature` | Repeat a hole or a pin of a body in the same body: a row (also with the second piece at a point), round an axis, a mirror, into the four corners or a grid of a flat rectangular face (a link; a hidden tool body is made from the round faces) |
| `circular_pattern` | Make a pattern of a body round an axis (a link): copies turned by an angle one after another, or spread evenly round the whole circle |
| `mirror_body` | Mirror a body in a plane: in place, keeping the original, merged with it into one symmetric body, or as a live link that follows the original |
| `shell_body` | Make a body hollow (a link): wall thickness, the flat faces that are taken away (x+, x-, y+, y-, z+, z-), inwards, outwards or both ways; text, holes and pins thinner than the wall are taken off and put back |
| `add_text` | Put text on a flat face of a body (a link): the words, the place, the normal, the height of the capitals, the depth, raised or engraved, one of four bundled fonts, bold, italic, alignment |
| `list_links` | List the links (patterns and mirrors) with their parameters, source bodies and the bodies they made |
| `edit_link` | Change a link (number of pieces, spacing, angle, mirror plane, name) and calculate it again |
| `unlink` | Remove a link; the bodies it made stay as ordinary bodies |
| `delete_link` | Remove a link and what it made |
| `group_bodies` | Put bodies into a new group (groups nest, and are hidden, shown and renamed as a whole) |
| `list_groups` | List the groups with their bodies |
| `move_to_group` | Move bodies into a group, or out of every group |
| `ungroup` | Dissolve a group: its bodies and groups go one level up |
| `sketch_pattern` | Repeat the shapes of the current sketch along a line or round a point (the new shapes make regions that can be pulled together) |
| `sketch_mirror` | Mirror the shapes of the current sketch in a line |
| `check_collisions` | Find the bodies that collide, without changing anything: pairs with `overlap` (volume shared), `touch` or `near` (gap below a clearance); a quick test of boxes first, then the pairs are measured on all the threads (the router of the demos, 338 bodies, in about 10 s on 8 threads); a repeated call measures only the pairs of the bodies that changed (`measured_pairs`, `reused_pairs`) |
| `check_topology` | The shape of a body: closed, parts, cavities, holes that go right through it (the genus) |
| `projected_area` | The area of the shadow of bodies on a plane square to a direction (frontal area, plan area) |
| `add_hole` | Holes in a flat face in one step, at many points: a diameter or a screw size M2 to M10 (tap drill, clearance hole or counterbore for the head), a depth or through, a teardrop point for a printed horizontal hole |
| `sketch_spline` | A smooth curve through points in the current sketch (open or closed, with the tangents at the ends): a chain of arcs that meet with one tangent at every point |
| `sketch_ellipse` | An ellipse: the half axes, the centre, an angle. One smooth closed curve (a body pulled from it has one face round it) |
| `sketch_superellipse` | \|x/rx\|^e + \|y/ry\|^e = 1: the exponent 2 is the ellipse, 2.5 the section of a fuselage, 4 and more a rectangle with round corners |
| `sketch_naca` | A wing profile of the four-digit or the five-digit series by the formulas and the tabulated constants of the literature: `code` (2412; 23012 with a plain, 23112 with a reflexed mean line) or `thickness`, `camber`, `camber_position` in %, the chord, the number of points, a trailing edge that is a point or has the thickness of the classic formula |
| `sketch_profile_file` | A profile from your file of coordinates (rows of x y; one run from the trailing edge over the nose and back, or two blocks), scaled to the chord |
| `sketch_polygon` | A regular polygon of 3 to 64 `sides`: `radius` of the circumscribed circle, or with `inscribed` of the inscribed one; the centre, an angle. ONE shape, one region |
| `sketch_star` | A star of 3 to 64 `tips`: the radii `outer` and `inner`, the centre, an angle. ONE shape, one region |
| `sketch_slot` | A slot (a long hole): `length` (the distance of the centres of the round ends) and `width`, the centre, an angle. ONE shape, one region |
| `sketch_rounded_rectangle` | A rectangle `width` × `height` with round corners of `radius` (0 to half the shorter side), the centre, an angle. ONE shape, one region |
| `sketch_annulus` | Two circles about a centre, the diameters `outer` and `inner`: ONE shape; the ring is one region with a hole, the inside of the inner circle is not a region (two circles drawn one by one keep both regions) |
| `sketch_offset` | The offset of the outline of a region (positive outwards) or of the open curve drawn last: arcs stay arcs, lines lines, a corner that opens is rounded |
| `move_shapes` | Moves and turns shapes of a sketch (`shapes`: their numbers in `shape_list` of `describe`, default all): `dx`, `dy`, `angle` about `pivot` (default the middle of the shapes); with `copy` the moved copies are added and the shapes stay. A shape of several pieces moves whole; bodies already made from the sketch do not change; one step of Undo |
| `copy_sketch` | A copy of a whole sketch: on its own plane (with `dx`, `dy`, `angle`), or with `here` on the current plane (after `sketch xz 10`, for example); the copy is the current sketch; one step of Undo |
| `offset_body` | A body larger or smaller by the same distance all round (a new body, or `replace`) |
| `repair_faces` | Faces of a body that nearly coincide (within `tolerance`, 0.02 mm) put on one surface; `repair` in a pull or a merge does it when the operation fails on them, or when it is made but leaves a part thinner than 0.02 mm between them (the operation is then made again without it, in one step) |
| `split_body` | A body split by a plane (an axis and a place, or a point and a normal) into two bodies |
| `section_sketch` | The section of a body with a plane as a sketch, also a row of them (`count` and `step`, or `positions`): the ribs of a wing, the frames of a fuselage |
| `set_section` | Cut the picture of the live window with a plane (the model is not changed) |
| `undo` | Undo the last change of the model |
| `redo` | Redo the change that was undone |
| `describe_model` | Describe the whole model with the numbers and ids other tools refer to: bodies (number, volume, mass, bounding box, faces with … |
| `select_geometry` | Find faces or edges of a body by a query and return their ids and geometry, for example the highest face looking up (`kind … |
| `add_cylinder` | Add a cylinder (a body): radius and height, standing on the XY plane at the origin unless `at` and `axis` say otherwise |
| `add_cone` | Add a cone or a truncated cone (a body): the radius at the base, the radius at the top (0 for a point), the height, placed like add_cylinder (`at` = centre of the base, `axis` = direction) |
| `set_color` | Colour a whole body |
| `set_face_color` | Colour one face of a body (a different colour from the rest of the body), or take its colour away with `none` |
| `set_visible` | Hide or show a body (it stays in the document, is not drawn and is not exported to the picture) |
| `camera` | Move the camera of the live window (it does nothing without one): `view` a standard view (iso, top, bottom, front, back, left, right, overview = the whole model), or `azimuth` and `elevation` in degrees, and/or `focus` = the number of a body to look at closely |
| `camera_mode` | How the live camera behaves between your commands: `follow` (it moves to what you just changed and then back to the whole model), `orbit` (it slowly circles the model) or `fixed` (it stays where it is) |
| `set_caption` | Show a caption of the current step in the corner of the live view, for example `Rear axle` or `The cut did not work: trying a smaller radius` |
| `set_pace` | The shortest time between two steps in the live window, so that the audience can follow (0 to 5 seconds, default 1) |
| `set_xray` | Turn the X-ray view of the live window on or off (every body half transparent, to show what is inside) |
| `snapshot_view` | Return a picture of the live window as the audience sees it now (the present camera, colours, X-ray), to check your work |
| `render_view` | Draw the model to a PNG picture and return it as an image |

Units are millimetres and degrees; Z is up. Bodies and links are numbered from 1 and keep their numbers (D99); sketches and curves are numbered from 1 by their place (as `describe_model` lists them), faces and edges
by the ids `describe_model` and `select_geometry` return. A circle is given by its **diameter**.

Sketch coordinates: on `xy` the sketch x is X and y is Y; on `xz` x is X and y is Z (the plane looks along -Y, so material is pulled
towards -Y with a positive distance); on `yz` x is Y and y is Z. For a sketch on a face, `start_sketch` answers with where the sketch point (0, 0)
is and where the sketch x and y axes point in the model, so the next coordinates can be computed. On a face that is not level, x points to the right and y up the face as
the face is seen from outside with Z up (the face toward +Y: x is -X, y is Z; toward -X: x is -Y); on a level face x is X.

`describe_model` returns bodies (volume, mass, bounding box, faces with kind, area, centre and normal or axis, edges with length, ends, centre of
circles and the faces they join), sketches (with their regions) and curves. `select_geometry` finds faces or edges by a query, for example the
highest face looking up (`kind face`, `normal +z`, `extreme +z`), the edges of a face (`kind edge`, `of_face 3`) or all cylindrical faces.
`render_view` draws a PNG with the built-in software renderer (so it works on a machine without a graphics card): standard or custom
view, size, and optionally highlighted faces and edges labelled with their ids (F12, E5).

## New in 0.4.2: numbers, short answers, many at once

These changes come from the evaluation of three large builds made through the live MCP (1 796 calls, a third of them overhead).

**Stable numbers (D99).** A body (and a link) keeps its number until the document is closed: deleting body 3 does not change the numbers of the bodies after it, a number that
was given is never given again, and Undo brings a body back with its old number. A new or an opened document is numbered 1, 2, 3 ... in its order, so a script that counts from 1 works
as before; what changed is only that the numbers of the later bodies no longer move down after a delete (a script that deleted body 1 and then used "body 1" for the next one now gets
an error that lists the bodies there are: `there is no body 1; the bodies are: 2 'Plate', 3 'Lid'`). Sketches and curves are still numbered by their place. `mass`, `describe_model`, `list_links` and every
answer use the same numbers.

**Short answers.** A call that changes the model answers with what it changed, not with the whole list: `Changed: body 4 'Cylinder' new (volume ..., faces, box ...); body 2 'Plate' changed (...). Deleted: body 3. Now 5 bodies, 1 sketches, 0 curves.`
`describe_model` is short by default (number, name, volume, mass, box, size, counts); `body=N` gives the faces and edges of one body, in parts (`limit`, `offset`), `detail=summary` the faces of small
bodies and `detail=full` those of all bodies, in parts.

**Many at once.** `move_body`, `rotate_body`, `set_color`, `set_visible` take `bodies` (a list of numbers) instead of `body`; `rename_body` takes `renames` (a list of `{body, name}`);
`delete_item` takes `numbers`; `set_face_color` takes `faces` (a list of face ids of the body); `loft_profiles` takes `sketches` (and `regions`): only those sketches are used up. `combine_bodies` merges
many tools in one call, whatever the order of the list, as long as each of them touches the target or a tool before it. `move_body` with `copy` and `name` names the copy, and the answer gives the box of
the body that moved (not of the last body of the document). `mirror_body` takes `name` too.

**Looking without changing.** `check_collisions` (pairs of bodies with `overlap`, `touch` or `near`; the answer says how many pairs were measured, how many were taken from the last call and on how many threads; only an overlap is a fault, a touch is how a screw sits in its hole), `check_topology` (closed, parts, cavities, holes through), `projected_area` (the shadow of the bodies in a direction).

**Holes and curves.** `add_hole` makes the tools and cuts them in one step: `points` (x y z for each hole, projected onto the flat `face`, default the top), `diameter` or `thread` (M2, M2.5, M3, M4, M5, M6, M8, M10) with `fit` (`tap`: the tap drill of the coarse thread, `clearance`: the clearance hole of the medium series,
`counterbore`: the clearance hole and a recess for the head of a socket screw), `depth` or `through`, `teardrop` (a point at the top of a hole whose axis is horizontal, so that it prints without support). The sizes (mm): M2 tap 1.6, clearance 2.4, head 3.8 x 2; M2.5 2.05, 2.9, 4.5 x 2.5; M3 2.5, 3.4, 5.5 x 3; M4 3.3, 4.5, 7 x 4; M5 4.2, 5.5, 8.5 x 5;
M6 5.0, 6.6, 10 x 6; M8 6.8, 9.0, 13 x 8; M10 8.5, 11.0, 16 x 10 (ISO 261/262 coarse thread, ISO 273 medium, ISO 4762 heads; the counterbore is the head and 0.5 mm more). No thread is modelled. To change a hole later: `pull_face` on its wall (the diameter), on
its bottom (the depth), `move_feature` (the place). `sketch_spline` draws a smooth curve in the current sketch (D104): `points` (x y for each), `closed`, `start_tangent` and `end_tangent` for an open curve; a closed one is a region (`pull_region`, `revolve_region`, a profile of `loft_profiles` and `sweep_along_path`).
`set_xray` takes `bodies` (the X-ray of single bodies) and `set_section` cuts the picture of the live window with a plane.

**Files.** `export_stl` never writes a mesh with holes: the mesh of each body is checked (no edge that only one triangle has); when it has holes it is made again with a coarser deviation
(twice, four times, eight times, at most 0.5 mm), which the answer tells, and when that does not help the call fails with the number of open edges. (Rolidium does not write 3MF files; it only reads them.)

**The second round of 0.4.2 (D113 to D118).**
- *The connection.* While the person has not yet allowed the agent in the window, a call is answered at once ("Waiting for the permission ...") and nothing is carried out; a refusal drops the whole series (D113).
- *The camera.* `camera` takes `view` or `from` (+x, -x, +y, -y, +z, -z: the side where the observer stands) and `azimuth` / `elevation` that turn it; the reply says where the observer stands, and the camera mode becomes fixed. `snapshot_view` waits for the camera and shows the section, the X-ray
  and its transparency like the window. `render_view` takes `from`, `section_axis`, `section_position`, `section_flip` and `xray` (and uses the section and the X-ray of the window). `set_xray` takes `transparency` (0 solid, 1 invisible, 0.8 by default) (D114).
- *Faces by a query.* Wherever a face is wanted: `+z`, `+z@3` (at 3 mm along z), `-x/largest`, `+z@3/near:10,20,3`, also `/smallest`, `/highest`, `/lowest`. A face that is not there is answered with the flat faces the body has now (D116).
- *Many at once.* `delete_item` takes `bodies`, `sketches`, `curves` and `links` in one call and one step of Undo; `save_document`, `export_step` and `export_stl` take `bodies` (only those are written).
- *Merging.* `combine_bodies` merge keeps the colour of every source body on its faces (`target_colors` turns it off); many tools are merged one after another in the order in which they touch, the time limit counts from the last finished step; patterns that add keep the colours of the pieces (D117).
- *Lofts from rows of points.* `loft_sections`: `axis` and `sections` (a list of `{at, points, closed | close_to_axis}`), the sections are splines through the points, one call makes the body (a fuselage of 11 sections was 33 calls). `sketch_spline` takes `close_to_axis` (an open curve whose ends lie on the plane of symmetry is closed by a line).
- *Answers.* A tool that makes a body answers "body N 'name' new (...)" first.
- *Collisions.* `check_collisions` decides by meshes with a tree of boxes; `mode` mesh (default), exact (the kernel, slow for lofted bodies) or boxes (only the boxes) (D118).
- *Numbers in the file.* A body keeps its number after save and open (D115).
- *3MF.* `export_3mf` writes the bodies (all the visible ones, or `bodies`) as objects of a 3MF file with their names, colours and the colours of single faces (`basematerials`, per-triangle `pid`/`p1`; units mm; the vertices at one place are joined), for the multicolour print of a slicer; a test writes a file and reads it with Rolidium's own reader.
- *Strength analysis.* `analyze` (a prototype, D95 to D98 and D119): `material`, `fix` (faces by a selector), `force` / `pressure`, `size`, `print`; the answer gives the largest stress and movement and where, the smallest safety factor, the check of the forces, **and whether the result is settled** (the body is solved at two element sizes; 5 % for the stress and 3 % for the movement), and a picture of the stress map. `examples/live/bracket.py`: an L-bracket that the agent strengthens with a rib until the safety factor is 2.

## Errors

Every failure leaves the model unchanged and says what to try, for example: *"The radius of 50 mm does not fit these edges … What to try: A radius or chamfer of
this size does not fit those edges. Try a smaller value (for example half of it)."* Combine checks its own result: the volume of a merge must be at
least the larger input and at most the sum, of a cut at most the target, of an intersection at most the smaller body, and the result is compared with
an independent calculation (see `docs/DECISIONS.md` D30). A failing combine says why: the body is not a valid solid, the bodies are apart (how many millimetres), they only touch and share no volume, or they overlap but the result is not reliable (a numerical tolerance), each with what to try. A face on a face is not a failure: two boxes side by side, a box on a plate or a cylinder that fits a hole exactly are merged.

## A sample session

An angle bracket with a hole, from an empty document to an STL file and a picture
(`tools/call` arguments only; the answers are abridged):

    start_sketch {"on": "xz"}
    sketch_line {"x1": 0, "y1": 0, "x2": 60, "y2": 0}        … six lines draw the L profile (0,0) (60,0) (60,6) (6,6) (6,40) (0,40)
    pull_region {"region": 0, "distance": 30}                  -> volume 16920.000 mm3, 1 body
    select_geometry {"kind": "face", "normal": "+z"}           -> the face with id 2 is the top of the base (centre z = 6)
    start_sketch {"on": "#2"}                                  -> sketch point (0, 0) is at (0, 0, 6), x axis = (1, 0, 0), y axis = (0, 1, 0)
    sketch_circle {"cx": 30, "cy": -15, "diameter": 8}
    pull_region {"region": 0, "distance": -6, "mode": "cut"}   -> volume 16618.407 mm3 (the hole removed 301.593 mm3)
    round_edges {"size": 2, "edges": [1]}
    render_view {"view": "iso", "highlight_faces": [2]}        -> an image
    export_stl {"path": "bracket.stl"}                         -> wrote bracket.stl (384 triangles)

![The bracket as the server draws it](images/mcp-bracket.png)

## Later

Connecting the server to a **running window**, so that the user sees the changes live, is planned (see `docs/ROADMAP.md`).

## `analyze` in 0.4.3

The mesh is made by Netgen (a graded mesh that follows the curvature, the quality of it is in the answer), the stress is recovered over patches, and the check of settling goes over up to three meshes until the stress that can be believed changes by less than 5 % and the movement by less than 3 %; the stress at the end of a support or a load and at a sharp inner edge is a singularity and is left out of it (the answer says so). With no `material`, no `fix` and no `force` or `pressure` the tool calculates the setup that the panel Analysis of the window saved in the document. The answer names the place of the smallest safety and lists the singular places (the end of a support or a load, a sharp inner edge, a force on an edge or at a point) with their place and what to do about them; a force can be put on a point or a straight edge: `force: "point x y z fx fy fz [width w]"` or `"edge x1 y1 z1 x2 y2 z2 fx fy fz [width w]"` (without a width the place is left out of the stress that is believed and the answer says so); a printed part (`print`) has the safety along and across the layers and the answer says which decides. In the live window the map of the stress is on the body in the view after every call. Example: `examples/live/bracket.py` (the bracket without a rib: safety 1.73, SETTLED; with a rib of 4 mm: 4.84, SETTLED).

## New in 0.5.0: jobs in the background, the faces of a load, the load along the span, the gauges

* **`background`** on any tool (D131): the answer comes at once ("Started ... in the background"), `job_status` says how far it is (for `analyze`: "Finer mesh, round 2 of 3 (502 places)") and, when it is done, gives the answer of the tool exactly as if it had been called without `background`; `job_cancel` stops it. No other tool is carried out while a job runs: the call is answered with the name of the job and how long it has run. It is for what takes minutes (`analyze` on a fine mesh, `combine_bodies` of many bodies, `check_collisions`, big imports). The server without a window only; the time limit of a job is an hour.
* **`analyze`: several faces.** In `fix`, `force` and `pressure` an item may name many faces with `faces:3,5,9-12` (the numbers) or `like:<selector>` (that face and all the faces of the same kind and lie: the same plane normal, the same axis and radius, so `like:#6` takes all the holes of one size). A force on several faces is ONE force, the TOTAL, shared among the faces by their areas; `each` after the three numbers makes it act in full on every face (`force: "faces:3,5 0 0 -100 each"`).
* **`analyze`: the load along the span** (`span`): `<face> axis y elliptic fx fy fz` is the TOTAL force of a wing or a beam spread along the span of the faces (the skin that carries it); the shapes are `uniform`, `linear <tip/root>`, `elliptic`, `table <pos:value,...>`; the sum of the load is exactly the total.
* **`analyze`: strain gauges** (`gauges`): `x y z dx dy dz; ...` (the direction is optional): the answer gives the strain in microstrain along the direction, the stress and the movement at each point, as a gauge glued there would read at the limit load.
* **`analyze`: the answer** says the yield safety at the limit load and the **reserve factor at the ultimate load** (1.5 times the limit load: the ultimate strength of the material over 1.5 times the stress), both safeties (without and with the singular places) and, when they differ by more than 20 %, that they do; where the stress that is believed rises toward a place that is left out, the summary row of the safety has both and the verdict follows the lower one (D167); the stages of the calculation (`Stages:` with the times and the threads). **`check_seconds`** is the time that the check of the settling may take (the default is five times what the first mesh took, at least two minutes).
* **`render_view` with `result: true`** draws the map of the stress of the last `analyze` with the scale and the marks, without a window or a graphics card; `snapshot_view` of a window that shows a result has the scale, the numbers and the marks in the picture.
* **The setup of the agent is the setup of the panel:** after `analyze` the window shows the holds and the loads that the agent set (the faces it named, the places and edges of its forces) and "Recalculate" calculates them again.
* **The threads:** the setting "Calculation threads" of the program (0: automatic) and the variable `ROLIDIUM_FEA_THREADS` set the threads of the stages of the analysis that scale (the matrix); the factorisation has one thread because more are slower (D128). The log (`rolidium.log`) has a line with the time of every stage for every calculation.

## `analyze` and the faces, the directions, the tolerance (0.5.0, the third round, D134 to D138)

* **`connected:<selector>`** in `fix`, `force`, `pressure` and `span`: that face and all the faces that join it smoothly (by less than 20 degrees along most of the common edge), up to the sharp edges: the 40 strips of a wing skin with one selector (`force: "connected:#24 normal out 1000"`).
* **The direction of a force**: `<face> fx fy fz` (a vector, in newtons), `<face> normal out N` or `normal in N` (square to the faces: ONE direction, the mean of the normals of the faces weighted by their areas, out of the part or into it; the size is the total, or on each with `each` at the end), `<face> angles azimuth elevation N` (degrees: the azimuth from +X in the plane XY, the elevation from that plane). The answer's text lists the applied force and the reaction, which are equal and opposite.
* **A face given by the window** (a point and the way the face faces) that is not on the body any more after the body was changed makes `analyze` refuse the setup with the name of the face ("A face of the setup is no longer on the body ... Mark the face again"); it is never turned to another face.
* **The forecast** is the first line of the answer ("Forecast before the start: About 14 558 elements, about 7 s, about 615 MB of memory ... the machine has 20 physical cores and 21.6 GB of free memory"). A calculation that needs more than 90 % of the free memory (with a third more for a refined mesh) is not started: the answer says how much is needed and which `size` fits.
* **The rounds do not depend on the material** (D179): the check is no longer cut short when the safety is large, so the same body gives the same meshes, stress and thinnest wall in every material.
* **The stress that is believed** is the largest stress outside the wide zones of the singularities (half of the thickness of the wall at least); the safety, the label and the picture use that number.

## `combine_bodies` with a gap, and jobs in the live window (0.5.0, D138)

* `tolerance` (mm, default 0): the largest gap or overlap that a **merge** may fill. Up to 0.05 mm is filled without asking. A merge of bodies that do not touch exactly is refused with "The bodies 'A' and 'B' do not touch exactly: the gap is about 0.10 mm ... Merge with a tolerance of 0.25 mm? (the tool combine_bodies takes `tolerance: 0.25`)", and the same call with `tolerance: 0.25` merges them. The answer says "Merged with a tolerance of 0.20 mm" when a tolerance above 0.01 mm was used. The tolerances tried are 0.0001, 0.001, 0.01, 0.05, 0.1, 0.25, 0.5 and 1 mm and the glue of faces; a merge over a gap leaves the edges of the result with the tolerance that closed the gap.
* `background: true`, `job_status` and `job_cancel` work **in the live window too** (the test t120: the answer comes at once, `job_status` says the mesh and the round, the window stays alive, the map of the stress is on the body when the job is done, a cancelled job ends with "The analysis was cancelled").
* A **merge of six bodies or more** is made as a tree of the groups that touch (D141): the pairs first, then the pairs of the pairs; one step of Undo, the model unchanged when it fails; `sequential: true` merges the tools one after another instead. The answer says "a tree merge: N bodies joined in groups that touch".

## `analyze`, the release candidate (0.5.0-rc.1, D142 to D145)

* **The warning is in every answer:** the first line of the text of `analyze` (and the picture of the stress map) says *Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property.*
* **The verdict is in lines of its own, after the warning:** `Accuracy of the calculation: settled | not settled (the number still changes as the mesh gets finer) | not checked (no finer mesh was made to compare)`; then, by the stress that can be believed against the table of the material, `Elastic range: ...`, `Yield strength exceeded: the part is permanently deformed` or `Ultimate strength exceeded: the part probably breaks`; then `Yield at X times the load given (F), break at Y times (G)` (a linear scaling of the stress; F and G in N, kN or MN) and, over the yield strength, the note that the calculation is linear and the numbers are only a guide. The material is told with its modulus, yield strength and ultimate strength. A refusal of a result is not "the part broke": read the accuracy and the state of the part apart.
* **`force_unit`** (`N`, `kN`, `MN`; default N) and **`pressure_unit`** (`Pa`, `kPa`, `MPa`; default MPa) say the unit of the numbers of `force` and `span`, and of `pressure`: `force: "+x@100 0 0 -12", force_unit: "kN"` is 12000 N. The file and the answer keep newtons and MPa (in a setup file for `rolidium analyze`: `unit force kN`, `unit pressure kPa`).
* **`same_side`** (default true) for the `connected:` selectors: only the faces that face the same side as the first one (the normal turns away by less than 90 degrees); `same_side: false` takes both sides (the lower side of a wing profile too). In a setup file: `faces connected face 5` / `faces connected all face 5`.
* **The answer says the forecast and the end of the rounds:** `ROUNDS:` says why the check ended (one mesh, the meshes agree, too many elements, the memory, the time, a mesh that could not be made, the most rounds) and `TIME:` says the time in all, the time of the meshes, a finer mesh that gave no result, and the rest. A finer round that would not fit in the free memory is not made.
* **A merge of many bodies that is refused** (open edges in the result) leaves the model as it was and names the pairs that have a gap and how big ("The pairs that do not touch exactly (a clearance, or a modelling inaccuracy): 'X rail left' and 'X carriage left 1' 0.100 mm, ..."); merge with `tolerance` at least as large as the gap, or close the gap.
* **Reading does not write:** `rolidium-cli exec --file model.rolidium ...` opens the file and does not save it; `--save` (or a `save` in the script) writes it (D143).

## 0.5.0-rc.2: the document after a failed step, the summary, the report, collisions, splines (D149 to D153)

* **A step that fails changes nothing, and you keep working.** A tool that is refused, cancelled or stopped by the time limit, called directly or with `background: true`, leaves the document exactly as it was before the call; the next call sees it. (In 0.5.0-rc.1 a job that failed in the background of the live window left an empty document, and `open_document` afterwards was not shown.) While a job runs the window keeps its model. When the person changes the model while a job runs, the result of the job is not laid over the change: `job_status` answers with an error that says so, and the job is started again.
* **`analyze` answers with the summary first**, always in this order: `RESULT: <verdict>`, `Safety against yield`, `Largest stress that is believed` with its place, `Largest movement`, `Accuracy of the calculation` (with how much the last two meshes differ), `Yield at ... times the load given, break at ...`, `Material`; then `NOTES:` (the places that are left out, another material than the body has, a thin wall) and the warning once; then `DETAILS` with the forecast, the meshes and everything that was in the answer before.
* **`analyze` with `report`** (`"report": "result.pdf"` or `"result.md"`, a path under the root directory) also writes the report of the result: a PDF on A4 pages, or Markdown with its pictures next to it. The answer names the files in the line `REPORT:`. The report is in the language of the program.
* **The stress that is believed** is a peak of the part outside the places that are left out, never the end of a support (D150).
* **`check_collisions`** reports bodies that cut a little into each other as `overlap` with the volume, in both modes, also for bodies with spline faces. `overlap_mm3: null` with `volume` says that a point lies inside both bodies and the kernel could not work out how much they share.
* **`sketch_spline`**: give the first point again as the last one for a closed shape with one sharp corner there (the trailing edge of a profile). The outline of a profile with many points close together is a region that can be pulled wherever it lies; when pieces of a profile do not meet, the error names the segments and the gap ("segment 3 of 4 starts 0.002 mm from the end of segment 2").

## The queue, a call that is cancelled, a call that runs long (D159)

The server carries one call out at a time, in the order the calls came. The reading goes on meanwhile:

* **A call that the client cancels while it waits** (`notifications/cancelled` with its `requestId`) is taken out of the queue and never carried out; there is no answer for it. A cancel of the call that runs asks the operation to stop: its answer is *cancelled, the model is unchanged*.
* **`queue_status`** is answered at once: what runs, what waits, how long, and how many waiting calls were cancelled.
* **A call that runs longer than the time limit of a call** (`--timeout`, 30 s) is told to stop at the limit, as before. The answer of a cancelled call says after how many seconds it was cancelled; a calculation of the kernel that does not stop within 1 s is given up (the calls after it do not wait for it). When it has not stopped ten seconds later (the kernel does not look at the cancel flag everywhere; an analysis or a job of the window may simply take long), the call is answered with **the number of a job**: *'shell_body' runs longer than the time limit of a call and goes on as job 3*. `job_status` then says how far it is and gives its answer when it is done (the answer is kept until it is asked for); `job_cancel` stops it; the calls made meanwhile wait behind it. A call never runs on without the client knowing.
* **`job_status`** of a job says how far the kernel is and about how long it still needs, when the operation reports its progress: `running: 'combine_bodies' for 40 s; 35 % done, about 74 s left`. Every tool takes `background: true`.
* **`batch`** for a series that belongs together: one call, one drawing of the view, one step of Undo, all or nothing.

**The bridge and the window are one program.** When a client still runs the bridge (`rolidium mcp --live`) of the build before an update, or the window is the older one, the connection is refused with what to do: end the session of the client and start a new one.

**A picture of a section** (`render_view` with `section_axis`, `snapshot_view` with the section of the window on) is taken from where the whole cut is seen: the observer stands on the side that was cut away, the view is fitted to the kept part. `view` or `from` choose another view.

## Curves, skins and sections (D160, D161)

* **One curve, one face.** A smooth curve of a sketch (`sketch_spline`, `sketch_ellipse`, `sketch_superellipse`, `sketch_naca`, `sketch_profile_file`, the sections of `loft_sections`) is kept in the sketch as arcs that continue each other, and a body made from its region takes it as ONE curve: a wing pulled from a profile has one face on its upper and one on its lower side, not eighty. Documents made before keep the faces they have.
* **A wing**: `sketch_naca` on two or three planes (`start_sketch` with an offset), then `loft` through the sketches; or one profile and `pull_region`.
* **A fuselage**: `loft_sections` with whole closed sections of the same number of points (the first point of each at the top), `guide1` the back and `guide2` the belly as x y z points along the body, `nose` and `tail` for round ends. The answer says how far the surface is from each guide (the sections between the given ones are worked out until it is within a quarter of a millimetre). With `wall` the body is a skin of that thickness, as one body.
* **Ribs and frames**: `section_sketch` with `count` and `step` gives a sketch at every place; `sketch_offset` with a negative distance draws the inner outline; `pull_region` makes the rib.
* `offset_body` for an allowance or a clearance all round, `split_body` to cut a body in two.

## The field of a result as a file (D163)

`analyze` with `export: "name.csv"` or `"name.vtk"` (under the root directory) also writes the whole field of the result: a row for every node (place, movement, the six components of the stress, von Mises), or an unstructured grid of the quadratic tetrahedra with the same at the nodes and the estimate of the error at the elements. The answer ends with `FIELD: path (nodes, elements, size)`. The summary has the row *Elements through the thinnest wall*: below two the stress in that wall is not to be trusted, and smaller elements (`size`) are the cure.

## The figures of the Shapes and the five-digit profiles (D170)

`sketch_polygon`, `sketch_star`, `sketch_slot`, `sketch_rounded_rectangle` and `sketch_annulus` draw ONE shape of lines, arcs and circles that bounds one region; the answer gives the area by the formula (polygon n R² sin(2π/n) / 2 with R the radius of the circumscribed circle, star n R r sin(π/n), slot L w + π w² / 4, rounded rectangle w h − (4 − π) r², annulus π / 4 (D² − d²)), and a pull of that region by 1 mm gives a body of that volume. They are not smooth curves: the pieces keep their own faces. `sketch_naca` takes five digits LPQXX too: the design lift coefficient 0.15 L, the largest camber at 5 P % of the chord, Q 0 a plain and Q 1 a reflexed mean line (the cubic mean line of the literature with its tabulated m, k1 and k2/k1, scaled by the lift coefficient), XX the thickness; a number outside the two series is refused with what is allowed.

## Shapes as one, moved, turned and copied (D168)

A smooth curve (an ellipse, a superellipse, a wing profile, a profile from a file) and the outline of `sketch_offset` are ONE shape of the sketch, though the sketch keeps them as arcs and lines: `describe` counts `shapes` so (not the pieces) and lists them in `shape_list` with their kind, middle and number of pieces; `move_shapes` and `delete` take them whole. The numbers that `move_shapes` takes are the numbers `shape` of `shape_list` (from 1). Documents made before open with the same geometry: the runs of smooth arcs that continue each other become the shapes again.

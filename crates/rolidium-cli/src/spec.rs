// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The table of commands: the single source of truth for the script language of `rolidium-cli` and for the tools of the
//! MCP server. Every row gives the script word, the tool name, a description meant for a language model, the parameters
//! (type, unit, range) and how the parameters are written in a script line. The MCP server turns a tool call into such a
//! line and runs it through the very same [`crate::Runner::run_line`] that runs scripts, so the two cannot diverge; the
//! JSON schema of a tool is generated from its row.

use serde_json::{json, Map, Value};

/// What a parameter holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A real number.
    Num,
    /// A non-negative whole number.
    Int,
    /// A word or a text without spaces.
    Text,
    /// A free text (a name): written between quotes, up to 100 characters, no quote or control character.
    Name,
    /// One of the listed words.
    Enum(&'static [&'static str]),
    /// A switch: written as its keyword when true.
    Flag,
    /// A path of a file, resolved under the root of the server.
    Path,
    /// A list of numbers written one after another.
    Nums,
    /// Several words copied into the line as they are (for example `point 1 2 3`).
    Words,
    /// A list of pairs {body, name}.
    Pairs,
    /// The sections of a loft: a list of {at, points, closed | close_to_axis}.
    Sections,
}

#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    /// Meaning for the model, with the unit.
    pub doc: &'static str,
    /// mm, degrees, g/cm3 ... or "".
    pub unit: &'static str,
    pub required: bool,
    /// Keyword written before the value in a script line (`radius 5`); `None`: the value alone, by position.
    pub word: Option<&'static str>,
    /// Allowed range for numbers (inclusive).
    pub range: Option<(f64, f64)>,
    /// For lists: the least and the most items.
    pub items: Option<(usize, usize)>,
}

const fn p(name: &'static str, kind: Kind, doc: &'static str) -> Param {
    Param {
        name,
        kind,
        doc,
        unit: "",
        required: true,
        word: None,
        range: None,
        items: None,
    }
}

impl Param {
    const fn unit(mut self, u: &'static str) -> Self {
        self.unit = u;
        self
    }
    const fn opt(mut self) -> Self {
        self.required = false;
        self
    }
    const fn word(mut self, w: &'static str) -> Self {
        self.word = Some(w);
        self
    }
    const fn range(mut self, lo: f64, hi: f64) -> Self {
        self.range = Some((lo, hi));
        self
    }
    const fn items(mut self, lo: usize, hi: usize) -> Self {
        self.items = Some((lo, hi));
        self
    }
}

/// How a row is carried out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Exec {
    /// A script line run by the runner.
    Line,
    /// The server does it itself (the picture is returned, not written to a file).
    Special,
}

#[derive(Debug, Clone, Copy)]
pub struct Cmd {
    /// The script word.
    pub name: &'static str,
    /// The name of the MCP tool.
    pub tool: &'static str,
    /// Description for the model: what it does, in which units, what to do next.
    pub summary: &'static str,
    pub params: &'static [Param],
    /// The operation changes the model (false: it only reads).
    pub changes: bool,
    /// The operation writes or reads files.
    pub files: bool,
    pub exec: Exec,
    /// A script line that works in a fresh document after the `setup` lines (used by the tests).
    pub example: &'static str,
}

const AXIS: Kind = Kind::Enum(&["x", "y", "z"]);
const MODE: Kind = Kind::Enum(&["auto", "add", "cut"]);
/// The modes of the panel of the window for a shape pulled from a sketch: auto, a new body, add, cut.
const MODE_NEW: Kind = Kind::Enum(&["auto", "new", "add", "cut"]);
const NAME: Param = p(
    "name",
    Kind::Name,
    "Name of the new body (free text, may repeat; the default is 'Body N'). Names are kept by later operations, copies get the same name, a merged body keeps the name of its target.",
)
.opt()
.word("name");
const BODY: Param = p(
    "body",
    Kind::Int,
    "Number of the body (1, 2, ... as listed by describe_model). Default: the first body.",
)
.opt()
.word("body")
.range(1.0, 100000.0);

/// A list of bodies for the commands that work on several at once (`bodies 1 2 3`); it replaces `body`.
const BODIES: Param = p(
    "bodies",
    Kind::Nums,
    "Numbers of several bodies to work on at once (instead of body). The numbers are stable: they do not change when another body is deleted.",
)
.opt()
.word("bodies")
.items(1, 500);

const fn c(
    name: &'static str,
    tool: &'static str,
    summary: &'static str,
    params: &'static [Param],
    changes: bool,
    example: &'static str,
) -> Cmd {
    Cmd {
        name,
        tool,
        summary,
        params,
        changes,
        files: false,
        exec: Exec::Line,
        example,
    }
}

const fn files(mut cmd: Cmd) -> Cmd {
    cmd.files = true;
    cmd
}

const MESH: Param = p(
    "mesh",
    Kind::Int,
    "Number of the mesh (1, 2, ... in the order of import). Default: the last one.",
)
.opt()
.word("mesh")
.range(1.0, 100000.0);

const COORD: (f64, f64) = (-1.0e6, 1.0e6);

pub static COMMANDS: &[Cmd] = &[
    c(
        "new",
        "new_document",
        "Start an empty document. Everything not saved is dropped.",
        &[],
        true,
        "new",
    ),
    files(c(
        "open",
        "open_document",
        "Open a .rolidium file (a path under the root directory of the server). Replaces the current document.",
        &[p("path", Kind::Path, "File to open, for example part.rolidium")],
        true,
        "",
    )),
    files(c(
        "save",
        "save_document",
        "Save the document as a .rolidium file under the root directory. Without a path the file it was opened from or last saved to is used. With `bodies` (a list of body numbers) only those bodies are written, to the file you name (the document in the window and its file name stay as they are): save a part of a model, for example {\"path\":\"wing.rolidium\",\"bodies\":[6,7]}.",
        &[p("path", Kind::Path, "File to write, for example part.rolidium").opt(), BODIES],
        false,
        "",
    )),
    files(c(
        "import-stl",
        "import_stl",
        "Import a triangle mesh from an STL file (binary or ASCII) as a MESH, not as a solid: it is not converted to B-rep (a mesh can be checked, repaired, moved, turned, mirrored, scaled, repeated and exported, and a planar wall or a round hole can be edited with mesh_pull and mesh_hole). STL has no units: the numbers are millimetres, or `inch`, or `scale k` (one unit of the file is k mm). The answer gives the number of triangles, the size and the check of the mesh (holes, normals that disagree, edges of more than two triangles).",
        &[
            p("path", Kind::Path, "The STL file"),
            p("inch", Kind::Flag, "The numbers of the file are inches").opt().word("inch"),
            p("scale", Kind::Num, "One unit of the file is this many mm").opt().word("scale").range(1.0e-6, 1.0e6),
            p("weld", Kind::Flag, "Join vertices closer than 0.0001 mm").opt().word("weld"),
        ],
        false,
        "",
    )),
    c("mesh-info", "mesh_info", "Number of triangles, size and volume of a mesh.", &[MESH], false, ""),
    c("mesh-to-doc", "mesh_to_document", "Make a mesh a body of the document: it is then saved in the .rolidium file, listed by info, and exported with the other bodies by export_stl. Later edits of the mesh in this script do not change the body: add it when it is as it should be.", &[MESH], true, ""),
    c("mesh-check", "mesh_check", "Check a mesh: number of triangles, open edges (holes), edges where the normals disagree, edges of more than two triangles, degenerate triangles, loose pieces, a mesh turned inside out.", &[MESH], false, ""),
    c("mesh-repair", "mesh_repair", "Repair a mesh: join duplicate vertices, turn the triangles so that neighbours agree about the outside (a piece that is inside out is turned too). Holes are not filled.", &[MESH], false, ""),
    c("mesh-regions", "mesh_regions", "Find the planar walls (#1, #2, ...) and the round holes and pins of a mesh and list them (normal, area, diameter, axis). The numbers are used by mesh_pull and mesh_hole; after an edit the list is made again.", &[MESH], false, ""),
    c(
        "mesh-pull",
        "mesh_pull",
        "Pull a planar wall of a mesh along its normal by a distance (out is positive). The neighbouring walls stretch, so a box stays a box; refused with the reason when a neighbour is not square to the wall, the mesh is not closed, or the move would turn a wall over. One step of mesh_undo.",
        &[
            p("wall", Kind::Int, "Number of the wall from mesh_regions").range(1.0, 1.0e7),
            p("distance", Kind::Num, "Distance").unit("mm").range(-1.0e5, 1.0e5),
            MESH,
        ],
        false,
        "",
    ),
    c(
        "mesh-hole",
        "mesh_hole",
        "Change the diameter of a round hole or pin of a mesh (its vertices move radially). Refused with the reason when it is not round enough or the neighbouring triangles would be turned over. One step of mesh_undo.",
        &[
            p("hole", Kind::Int, "Number of the hole or pin from mesh_regions").range(1.0, 1.0e7),
            p("diameter", Kind::Num, "The new diameter").unit("mm").range(0.001, 1.0e5),
            MESH,
        ],
        false,
        "",
    ),
    c("mesh-undo", "mesh_undo", "Undo the last mesh_pull or mesh_hole (the vertices that were moved are put back; the mesh is not copied).", &[MESH], false, ""),
    c("mesh-redo", "mesh_redo", "Redo what mesh_undo took back.", &[MESH], false, ""),
    c(
        "mesh-scale",
        "mesh_scale",
        "Scale a mesh about the corner of its box by different factors in x, y and z (a negative factor mirrors).",
        &[
            p("sx", Kind::Num, "Factor along x").range(-1.0e4, 1.0e4),
            p("sy", Kind::Num, "Factor along y").range(-1.0e4, 1.0e4),
            p("sz", Kind::Num, "Factor along z").range(-1.0e4, 1.0e4),
            MESH,
        ],
        false,
        "",
    ),
    c(
        "mesh-move",
        "mesh_move",
        "Move a mesh by a shift in x, y and z (millimetres).",
        &[
            p("dx", Kind::Num, "Shift along x").unit("mm").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Shift along y").unit("mm").range(COORD.0, COORD.1),
            p("dz", Kind::Num, "Shift along z").unit("mm").range(COORD.0, COORD.1),
            MESH,
        ],
        false,
        "",
    ),
    c(
        "mesh-rotate",
        "mesh_rotate",
        "Turn a mesh about an axis through the origin parallel to x, y or z.",
        &[
            p("axis", AXIS, "x, y or z"),
            p("angle", Kind::Num, "Angle").unit("degrees").range(-360.0, 360.0),
            MESH,
        ],
        false,
        "",
    ),
    c(
        "mesh-mirror",
        "mesh_mirror",
        "Mirror a mesh in the plane of x, y or z through the origin (the triangles are turned so that the outside stays outside).",
        &[p("plane", AXIS, "x, y or z"), MESH],
        false,
        "",
    ),
    c(
        "mesh-pattern",
        "mesh_pattern",
        "Repeat a mesh along a line: the mesh and count - 1 copies one step apart, as one mesh (at most 1000 pieces).",
        &[
            p("count", Kind::Int, "Number of pieces, the original included").range(1.0, 1000.0),
            p("dx", Kind::Num, "Step along x").unit("mm").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Step along y").unit("mm").range(COORD.0, COORD.1),
            p("dz", Kind::Num, "Step along z").unit("mm").range(COORD.0, COORD.1),
            MESH,
        ],
        false,
        "",
    ),
    files(c(
        "export-mesh-stl",
        "export_mesh_stl",
        "Write a mesh as an STL file (binary, or text with `ascii`). Units are mm.",
        &[
            p("path", Kind::Path, "File to write"),
            p("ascii", Kind::Flag, "Write text STL").opt().word("ascii"),
            MESH,
        ],
        false,
        "",
    )),
    files(c(
        "mesh-save",
        "mesh_save",
        "Save a mesh in the compact form of Rolidium (deflated coordinate planes: a good deal smaller than the binary STL).",
        &[p("path", Kind::Path, "File to write"), MESH],
        false,
        "",
    )),
    files(c(
        "mesh-open",
        "mesh_open",
        "Open a mesh saved with mesh_save as a new mesh.",
        &[p("path", Kind::Path, "The file")],
        false,
        "",
    )),
    files(c(
        "export-stl",
        "export_stl",
        "Write a body as a binary STL file (for 3D printing). Units are mm. Without `body` or `bodies` all the bodies go into one file; with `bodies` (a list of numbers) only those.",
        &[
            p("path", Kind::Path, "File to write, for example part.stl"),
            p("deviation", Kind::Num, "Largest distance of the triangles from the true surface")
                .unit("mm")
                .opt()
                .word("--deviation")
                .range(0.001, 10.0),
            p("angle", Kind::Num, "Largest angle between neighbouring triangles")
                .unit("degrees")
                .opt()
                .word("--angle")
                .range(1.0, 90.0),
            p("ascii", Kind::Flag, "Write text STL instead of binary").opt().word("--ascii"),
            BODY,
            BODIES,
        ],
        false,
        "",
    )),
    files(c(
        "export-3mf",
        "export_3mf",
        "Write the bodies as a 3MF file (the format of the 3MF Consortium that slicers read; units mm): every body is an object of its own with its name, its colour and the colours of the faces that have a colour of their own, so a multicolour print can be set up in the slicer. Without `body` or `bodies` all the visible bodies go into one file; with `bodies` (a list of numbers) only those. A body whose mesh has holes is refused (a coarser deviation is tried first and told).",
        &[
            p("path", Kind::Path, "File to write, for example part.3mf"),
            p("deviation", Kind::Num, "Largest distance of the triangles from the true surface (default 0.02)")
                .unit("mm")
                .opt()
                .word("--deviation")
                .range(0.001, 10.0),
            p("angle", Kind::Num, "Largest angle between neighbouring triangles (default 10)")
                .unit("degrees")
                .opt()
                .word("--angle")
                .range(1.0, 90.0),
            BODY,
            BODIES,
        ],
        false,
        "",
    )),
    files(c(
        "export-step",
        "export_step",
        "Write a body as a STEP file (for other CAD programs). Without `body` or `bodies` all the bodies go into one file; with `bodies` (a list of numbers) only those.",
        &[p("path", Kind::Path, "File to write, for example part.step"), BODY, BODIES],
        false,
        "",
    )),
    files(c(
        "import-step",
        "import_step",
        "Add the solids of a STEP file as new bodies.",
        &[p("path", Kind::Path, "STEP file to read")],
        true,
        "",
    )),
    c(
        "box",
        "add_box",
        "Add a box (a body) with one corner at the origin and the opposite corner at (x, y, z). Units mm.",
        &[
            p("x", Kind::Num, "Size along X").unit("mm").range(0.001, 1.0e5),
            p("y", Kind::Num, "Size along Y").unit("mm").range(0.001, 1.0e5),
            p("z", Kind::Num, "Size along Z").unit("mm").range(0.001, 1.0e5),
            NAME,
        ],
        true,
        "box 10 20 30",
    ),
    c(
        "rename",
        "rename_body",
        "Change the name of a body (free text, may repeat). The name is saved in the file and written to STEP files. `renames` renames many bodies in one step: a list of {body, name}; bodies keep their number.",
        &[
            p("name", Kind::Name, "The new name (or use renames)").opt(),
            BODY,
            BODIES,
            p("renames", Kind::Pairs, "A list of {body: number, name: text} (instead of name)").opt().word("pairs"),
        ],
        true,
        "",
    ),
    c(
        "sketch",
        "start_sketch",
        "Choose where the next sketch shapes (line, rect, circle, arc) are drawn: a base plane (xy, xz or yz, optionally moved along its normal) or a flat face of a body \
(top, bottom, front, back, left, right = the highest planar face looking that way, or #N for the face with id N from describe_model; the numbers of faces change after every operation, so also a face query: the outward normal +x -x +y -y +z -z, with a position and a choice: `+z@3` the face looking up at z = 3, `-x/largest` the largest one looking to -x, `+z@3/near:10,20,3` the one nearest the point; the message of a miss lists the flat faces the body has now). \
Shapes drawn afterwards belong to one sketch until the next start_sketch. Plane coordinates: on xy the sketch x is X and y is Y; on xz x is X and y is Z; on yz x is Y and y is Z. \
Besides the plane of a face (plane = face), a face gives the plane square to it through its axis (plane = square: the line square to the face through the centre of its round outline, else through its centre; \
angle 0 is the plane along the main axis nearest to the face, 90 the one turned by 90 degrees round the axis) and a cylindrical face the plane through its axis (plane = axis, turned by angle round it, 0 along the nearest main axis). \
Whatever the plane, the sketch point (0, 0) is the world origin projected square onto the plane, and on planes parallel to xy, xz and yz the sketch axes are the main axes (on other planes the first axis is the projection of the X or Y axis nearer to the plane); the answer says where the origin and the axes are.",
        &[
            p("on", Kind::Text, "xy, xz, yz, top, bottom, front, back, left, right, #N (face id) or a face query: +z, +z@3, -x/largest, +z/near:x,y,z (the numbers of faces change after every operation; a query does not)"),
            p("offset", Kind::Num, "Distance of the plane from the base plane along its normal (only for xy, xz, yz)")
                .unit("mm")
                .opt()
                .range(-1.0e5, 1.0e5),
            p("plane", Kind::Enum(&["face", "square", "axis"]), "With a face: face = its plane (the default for a flat face), square = the plane square to it through its axis, axis = the plane through the axis of a cylindrical face")
                .opt()
                .word("plane"),
            p("angle", Kind::Num, "With plane square or axis: the turn of the plane round the axis from the main axis nearest to the face")
                .unit("deg")
                .opt()
                .range(-360.0, 360.0)
                .word("angle"),
            BODY,
        ],
        false,
        "sketch xy",
    ),
    c(
        "line",
        "sketch_line",
        "Draw a straight line in the current sketch. Coordinates are in the plane of the sketch, in mm. Lines that close a loop make a region that can be pulled.",
        &[
            p("x1", Kind::Num, "Start x").unit("mm").range(COORD.0, COORD.1),
            p("y1", Kind::Num, "Start y").unit("mm").range(COORD.0, COORD.1),
            p("x2", Kind::Num, "End x").unit("mm").range(COORD.0, COORD.1),
            p("y2", Kind::Num, "End y").unit("mm").range(COORD.0, COORD.1),
        ],
        true,
        "line 0 0 10 0",
    ),
    c(
        "axis",
        "sketch_axis",
        "Draw an auxiliary axis in the current sketch: a dash-dotted line that makes no region and no path. It is the axis of a mirror or a circular pattern: in a pattern or a mirror command write `plane-of S N`, `axis-of S N` or `direction-of S N` (sketch S, shape N, as in describe_model) instead of a plane, an axis or a direction. In 3D the plane of a mirror goes through the axis square to the sketch.",
        &[
            p("x1", Kind::Num, "Start x").unit("mm").range(COORD.0, COORD.1),
            p("y1", Kind::Num, "Start y").unit("mm").range(COORD.0, COORD.1),
            p("x2", Kind::Num, "End x").unit("mm").range(COORD.0, COORD.1),
            p("y2", Kind::Num, "End y").unit("mm").range(COORD.0, COORD.1),
        ],
        true,
        "axis 0 0 10 0",
    ),
    c(
        "rect",
        "sketch_rectangle",
        "Draw an axis-aligned rectangle in the current sketch from one corner to the opposite one (a closed region).",
        &[
            p("x1", Kind::Num, "First corner x").unit("mm").range(COORD.0, COORD.1),
            p("y1", Kind::Num, "First corner y").unit("mm").range(COORD.0, COORD.1),
            p("x2", Kind::Num, "Opposite corner x").unit("mm").range(COORD.0, COORD.1),
            p("y2", Kind::Num, "Opposite corner y").unit("mm").range(COORD.0, COORD.1),
        ],
        true,
        "rect 0 0 10 5",
    ),
    c(
        "circle",
        "sketch_circle",
        "Draw a circle in the current sketch (a closed region). The size is the DIAMETER, not the radius.",
        &[
            p("cx", Kind::Num, "Centre x").unit("mm").range(COORD.0, COORD.1),
            p("cy", Kind::Num, "Centre y").unit("mm").range(COORD.0, COORD.1),
            p("diameter", Kind::Num, "Diameter").unit("mm").range(0.001, 1.0e5),
        ],
        true,
        "circle 0 0 10",
    ),
    c(
        "arc",
        "sketch_arc",
        "Draw a circular arc in the current sketch through three points: start, a point on the arc, end. The points must not lie on one line.",
        &[
            p("x1", Kind::Num, "Start x").unit("mm").range(COORD.0, COORD.1),
            p("y1", Kind::Num, "Start y").unit("mm").range(COORD.0, COORD.1),
            p("xm", Kind::Num, "Point on the arc x").unit("mm").range(COORD.0, COORD.1),
            p("ym", Kind::Num, "Point on the arc y").unit("mm").range(COORD.0, COORD.1),
            p("x2", Kind::Num, "End x").unit("mm").range(COORD.0, COORD.1),
            p("y2", Kind::Num, "End y").unit("mm").range(COORD.0, COORD.1),
        ],
        true,
        "arc 0 0 5 5 10 0",
    ),
    c(
        "regions",
        "list_regions",
        "List the closed regions of the current sketch: a label, area in mm2, the centre, the size and the holes. The label is what pull_region, sweep_along_path and revolve_region take. A label stays with its region: when you use one region (its shapes go) or draw another shape, the labels of the other regions do not change, and a label is never given to another region. A new region gets the next free label. If you give a label that no longer exists, the error lists the regions there are now.",
        &[],
        false,
        "",
    ),
    c(
        "pull-region",
        "pull_region",
        "Extrude a closed region of the current sketch along the normal of its plane by a distance (mm). A positive distance goes along the normal, a negative one against it. \
Mode auto removes material only where the volume reaches into a body; where it does not (a tip beside a body pulled down along it) it joins the body it shares a face with, or makes a new body. Add joins, cut removes material from the bodies the region passes through (use it for holes and pockets); a cut that divides a body leaves its parts as separate bodies (the largest keeps the body, its links and loads) and the answer names them. \
Add joins the bodies the new volume shares a face with or overlaps; when it cannot, the answer says what they share (a face, only an edge, only a point, nothing). A region of a sketch on a body pulled with add or new by a negative distance goes along the body when it lies beside it (a tip outside the end of a tube pulled down is a rib of the tube), otherwise it grows out of the face. \
`regions` (a list of labels, instead of `region`) pulls several regions by the same distance in ONE step: N circles drawn in one sketch are cut as an irregular grid of holes with one call.",
        &[
            p("region", Kind::Int, "Region label from list_regions (stays the same when other regions are used); or use regions").opt().range(0.0, 10000.0),
            p("distance", Kind::Num, "Extrusion distance, may be negative").unit("mm").range(-1.0e5, 1.0e5),
            p("mode", MODE_NEW, "auto, new, add or cut").opt(),
            p("regions", Kind::Nums, "Labels of several regions to pull together (instead of region)").opt().word("regions").items(1, 1000),
            NAME,
            p("align", Kind::Flag, "A circle or arc of the region (or the plane of the sketch) that lies more than 0.000001 and less than 0.05 mm off a face of a body is refused with how far off it is (faces that nearly touch make the result unreliable); with align it is moved onto the exact centre, radius or plane first, in the same step").opt().word("align"),
            p("delete_swallowed", Kind::Flag, "A cut is made on the bodies it goes through; a body lying wholly inside it is left as it is and named in the answer (swallowed); with delete_swallowed such bodies are deleted in the same step").opt().word("delete-swallowed"),
            p("repair", Kind::Flag, "When the operation fails and a body it works on has faces that nearly coincide (within 0.02 mm), they are repaired as repair_faces does and the operation is made again, in one step; without it the error says so. Also when the operation is made but leaves a part thinner than 0.02 mm between such faces (a sliver along a wall 0.01 mm off): the faces are repaired and the operation made again without it, in one step").opt().word("repair"),
        ],
        true,
        "",
    ),
    c(
        "pull",
        "pull_face",
        "Push or pull a flat face of a body along its normal by a distance (mm): positive grows the body outwards, negative cuts into it. \
Mode auto lets the program decide, add forces adding material, cut forces removing it. `faces` (a list of face ids, instead of `face`) pulls several faces of the body by the same distance in one step.",
        &[
            p("face", Kind::Text, "top, bottom, front, back, left, right, #N (face id from describe_model) or a face query: +z, +z@3, -x/largest, +z/near:x,y,z; or use faces").opt(),
            p("distance", Kind::Num, "Distance along the outward normal").unit("mm").range(-1.0e5, 1.0e5),
            p("mode", MODE, "auto, add or cut").opt(),
            BODY,
            p("faces", Kind::Nums, "Ids of several faces of the body (instead of face)").opt().word("faces").items(1, 1000),
        ],
        true,
        "",
    ),
    c(
        "round",
        "round_edges",
        "Round (fillet) edges with a radius in mm. Give the edge ids from describe_model or select_geometry (edges), or a point near the edge. \
Edges that continue each other smoothly are rounded together. A radius too large for the edge is refused: try a smaller one.",
        &[
            p("size", Kind::Num, "Radius").unit("mm").range(0.001, 1.0e4),
            p("edges", Kind::Nums, "Edge ids").opt().word("edges").items(1, 200),
            p("near", Kind::Nums, "A point x y z near the edge (instead of edges)").opt().word("near").items(3, 3),
            BODY,
        ],
        true,
        "",
    ),
    c(
        "chamfer",
        "chamfer_edges",
        "Chamfer (bevel) edges: cut the corner by a distance in mm, or with an angle (a second distance = distance times tan(angle)). \
Give the edge ids from describe_model or select_geometry, or a point near the edge.",
        &[
            p("size", Kind::Num, "Chamfer distance").unit("mm").range(0.001, 1.0e4),
            p("edges", Kind::Nums, "Edge ids").opt().word("edges").items(1, 200),
            p("near", Kind::Nums, "A point x y z near the edge (instead of edges)").opt().word("near").items(3, 3),
            p("angle", Kind::Num, "Angle of an unequal chamfer, between 1 and 89 degrees")
                .unit("degrees")
                .opt()
                .word("angle")
                .range(1.0, 89.0),
            p("flip", Kind::Flag, "Measure the distance on the other face").opt().word("flip"),
            BODY,
        ],
        true,
        "",
    ),
    c(
        "fill",
        "fill_loop",
        "Fill: find the closed flat loop of edges that the given edge belongs to (the edge of a hole, the inner circle of a pipe) and make a sketch region of it on the loop's plane, with the exact geometry (a circle stays a circle). \
The region becomes region 0 of the current sketch: pull it with pull_region (a negative distance goes into the body and fills the hole, a positive one makes a plug on top). \
Several edges can be given when they form the loop together. Refused with a reason when the edges are not closed or not flat.",
        &[
            p("edges", Kind::Nums, "Edge ids of the loop (one is enough when it is unambiguous)").opt().word("edges").items(1, 200),
            p("near", Kind::Nums, "A point x y z on or near the edge (instead of edges)").opt().word("near").items(3, 3),
            BODY,
        ],
        true,
        "",
    ),
    c(
        "join-ends",
        "join_ends",
        "Join ends: connect open lines and arcs of the current sketch (or 3D lines) whose free ends are closer than the largest gap, from the closest pairs; \
each end is used at most once. Gaps below 0.01 mm are welded (both ends move to their middle), larger ones get a short line. \
Without `lines` the whole sketch is used. The reply says how many gaps were joined and how many ends stayed free; a closed shape then has a region (list_regions).",
        &[
            p("max_gap", Kind::Num, "The largest gap to bridge").unit("mm").range(0.001, 1.0e4),
            p("lines", Kind::Nums, "Only these lines of the current sketch (numbers from 1 in drawing order)").opt().word("lines").items(1, 1000),
            p("curves", Kind::Flag, "Join 3D lines instead of the lines of a sketch").opt().word("curves"),
        ],
        true,
        "",
    ),
    c(
        "combine",
        "combine_bodies",
        "Combine bodies: merge (union) the tools into the target, cut (subtract) the tools from the target, or intersect (keep the common part). \
Bodies are numbered from 1 as in describe_model. Refused with an explanation when the bodies do not overlap or the result is impossible; the model is then unchanged. A merge keeps the colour of every source body on the faces that come from it (a body of the colour of the target adds nothing); `target_colors` turns that off. Merging many bodies at once is done step by step inside, in the order in which they touch.",
        &[
            p("op", Kind::Enum(&["merge", "cut", "intersect"]), "merge, cut or intersect"),
            p("target", Kind::Int, "Body number of the target").range(1.0, 100000.0),
            p("tools", Kind::Nums, "Body numbers of the tools").items(1, 100),
            p("keep", Kind::Flag, "Keep the tool bodies (cut and intersect)").opt().word("keep"),
            p("target_colors", Kind::Flag, "A merge gives every face the colour of the target (otherwise each source body keeps its colour on the faces that come from it)").opt().word("target_colors"),
            p("sequential", Kind::Flag, "A merge of six bodies or more is made as a tree of the groups that touch (the pairs first, then the pairs of the pairs); `sequential` merges the tools one after another into the target instead").opt().word("sequential"),
            p("tolerance", Kind::Num, "The largest gap or overlap that a merge may fill, in mm. Without it a merge fills gaps up to 0.05 mm only; bodies with a larger gap (a clearance of 0.1 mm between a rail and its carriage) are refused with the size of the gap, and the same call with `tolerance` of that size merges them. Parts that only touch a freeform face (a rib inside the skin of a wing) are merged with `tolerance` too: the tool is then made larger by the tolerance all round, so that it reaches into the target. The answer says when a tolerance above 0.01 mm was used").opt().word("tolerance").unit("mm").range(0.0, 5.0),
            p("align", Kind::Flag, "Round faces of a tool that lie more than 0.000001 and less than 0.05 mm off round faces of the target (axis or radius) are refused with how far off they are; with align the simpler body is moved onto the other one and its radius set to it first, in the same step").opt().word("align"),
            p("repair", Kind::Flag, "When the operation fails and a body it works on has faces that nearly coincide (within 0.02 mm), they are repaired as repair_faces does and the operation is made again, in one step; without it the error says so. Also when the operation is made but leaves a part thinner than 0.02 mm between such faces (a sliver along a wall 0.01 mm off): the faces are repaired and the operation made again without it, in one step").opt().word("repair"),
        ],
        true,
        "",
    ),
    c(
        "move",
        "move_body",
        "Move a body by a vector (mm), or move a copy of it (the copy is named with `name`). With `bodies` (a list) all of them move together by the same vector, in one step. The answer gives the box of each body that moved.",
        &[
            p("dx", Kind::Num, "Shift along X").unit("mm").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Shift along Y").unit("mm").range(COORD.0, COORD.1),
            p("dz", Kind::Num, "Shift along Z").unit("mm").range(COORD.0, COORD.1),
            p("copy", Kind::Flag, "Leave the original and move a copy").opt().word("copy"),
            BODY,
            BODIES,
            NAME,
        ],
        true,
        "",
    ),
    c(
        "rotate",
        "rotate_body",
        "Rotate a body about an axis parallel to X, Y or Z through the centre of its bounding box (or through a given pivot), by an angle in degrees (right-hand rule).",
        &[
            p("axis", AXIS, "x, y or z"),
            p("angle", Kind::Num, "Angle").unit("degrees").range(-3600.0, 3600.0),
            p("pivot", Kind::Nums, "Pivot point x y z (default: the centre of the body)").opt().word("pivot").items(3, 3),
            p("copy", Kind::Flag, "Leave the original and rotate a copy").opt().word("copy"),
            BODY,
            BODIES,
            NAME,
        ],
        true,
        "",
    ),
    c(
        "duplicate",
        "duplicate_body",
        "Make copies of a body (or of several: `bodies`): each copy is a body of its own with the shape, the material, the colours and the visibility of the original and a numbered name (\"Tube (2)\"); a later change of the original does not change the copy. With `count` several copies are made in a row: copy k is moved by k times the shift `dx dy dz` and turned by k times `angle` degrees about `axis` (through `pivot`, default the centre of the original). Without a shift and an angle the copies stay where the original is (move them afterwards). One step of Undo. The answer gives the number and the box of each copy.",
        &[
            p("count", Kind::Num, "How many copies (default 1)").opt().word("count").range(1.0, 500.0),
            p("dx", Kind::Num, "Shift of each copy along X against the one before").unit("mm").opt().word("dx").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Shift along Y").unit("mm").opt().word("dy").range(COORD.0, COORD.1),
            p("dz", Kind::Num, "Shift along Z").unit("mm").opt().word("dz").range(COORD.0, COORD.1),
            p("axis", AXIS, "Axis of the turn: x, y or z").opt().word("axis"),
            p("angle", Kind::Num, "Turn of each copy against the one before").unit("degrees").opt().word("angle").range(-3600.0, 3600.0),
            p("pivot", Kind::Nums, "A point of the axis of the turn: x y z (default: the centre of the original)").opt().word("pivot").items(3, 3),
            BODY,
            BODIES,
        ],
        true,
        "box 20 10 5\nduplicate count 3 dx 30",
    ),
    c(
        "delete",
        "delete_item",
        "Delete bodies, sketches, curves and links by their numbers (as listed by describe_model), in one step of Undo. One kind: `what` and `number` or `numbers`. Several kinds at once: `bodies`, `sketches`, `curves`, `links` (lists of numbers), for example {\"bodies\":[3,5,7],\"sketches\":[1,2],\"links\":[4]}. The step is all or nothing: a number that does not exist refuses all of it. The numbers of bodies and links do not change when another is deleted. Deleting a link deletes the bodies it made.",
        &[
            p("what", Kind::Enum(&["body", "sketch", "curve", "link"]), "body, sketch, curve or link (with number or numbers)").opt(),
            p("number", Kind::Int, "Its number, from 1 (or use numbers)").opt().range(1.0, 100000.0),
            p("numbers", Kind::Nums, "Several numbers to delete in one step (instead of number)").opt().items(1, 1000),
            p("bodies", Kind::Nums, "Numbers of bodies to delete").opt().word("bodies").items(1, 1000),
            p("sketches", Kind::Nums, "Numbers of sketches to delete").opt().word("sketches").items(1, 1000),
            p("curves", Kind::Nums, "Numbers of curves to delete").opt().word("curves").items(1, 1000),
            p("links", Kind::Nums, "Numbers of links to delete").opt().word("links").items(1, 1000),
        ],
        true,
        "",
    ),
    c(
        "curve",
        "add_3d_line",
        "Add a 3D line (a path, not a body) through points x y z; with a radius the corners are rounded. Use it as the path of sweep_along_path.",
        &[
            p("radius", Kind::Num, "Corner rounding radius (0: sharp corners)").unit("mm").opt().word("radius").range(0.0, 1.0e5),
            p("points", Kind::Nums, "Flat list x1 y1 z1 x2 y2 z2 ... (at least two points)").unit("mm").items(6, 3000),
        ],
        true,
        "curve 0 0 0 10 0 0 10 10 0",
    ),
    c(
        "helix",
        "add_helix",
        "Add a helix (a path, not a body): a spiral about an axis, for springs and threads. Give the radius or diameter, the pitch (rise per turn) and the number of turns or the total height. \
The helix starts at the +X side of its axis at the origin (move it with at). Use it as the path of sweep_along_path.",
        &[
            p("radius", Kind::Num, "Radius of the helix").unit("mm").opt().word("radius").range(0.001, 1.0e5),
            p("diameter", Kind::Num, "Diameter (instead of radius)").unit("mm").opt().word("diameter").range(0.002, 2.0e5),
            p("pitch", Kind::Num, "Rise per turn").unit("mm").word("pitch").range(0.001, 1.0e5),
            p("turns", Kind::Num, "Number of turns (may be fractional)").opt().word("turns").range(0.01, 1000.0),
            p("height", Kind::Num, "Total height (instead of turns)").unit("mm").opt().word("height").range(0.001, 1.0e6),
            p("left", Kind::Flag, "Left-handed").opt().word("left"),
            p("start", Kind::Num, "Start angle").unit("degrees").opt().word("start").range(-3600.0, 3600.0),
            p("cone", Kind::Num, "Half-angle of a conical helix").unit("degrees").opt().word("cone").range(-80.0, 80.0),
            p("at", Kind::Nums, "Origin x y z").unit("mm").opt().word("at").items(3, 3),
            p("axis", Kind::Nums, "Axis direction x y z (default 0 0 1)").opt().word("axis").items(3, 3),
        ],
        true,
        "helix radius 10 pitch 5 turns 3",
    ),
    c(
        "sweep",
        "sweep_along_path",
        "Sweep a closed region of the current sketch along a path: a 3D line / helix from add_3d_line / add_helix (curve number), or a chain of shapes of another sketch. \
The profile should sit at the start of the path and be perpendicular to it. Result: a new body (new), added to a body (add), or removed from one (cut). \
Fails with an explanation when the swept body would cut through itself (profile wider than the pitch, path bent too sharply).",
        &[
            p("region", Kind::Int, "Region label of the profile in the current sketch (from list_regions)").range(0.0, 10000.0),
            p("curve", Kind::Int, "Curve number (from describe_model) used as the path").opt().word("curve").range(1.0, 100000.0),
            p("chain", Kind::Nums, "Alternative path: sketch number and shape number of a sketch chain").opt().word("chain").items(2, 2),
            p("mode", Kind::Enum(&["auto", "new", "add", "cut"]), "auto, new, add or cut").opt(),
            p("rounded", Kind::Flag, "Round the corners of the path").opt().word("rounded"),
            NAME,
        ],
        true,
        "",
    ),
    c(
        "loft",
        "loft_profiles",
        "Join closed regions of sketches into one body (ruled = straight between profiles, smooth = a smooth surface). `sketches` names the sketches that are the profiles, in order (numbers from 1 as in describe_model), \
and `regions` which region of each (default the first); only those sketches are used up. Without `sketches` every sketch of the document is a profile, in the order they were made. \
`faces` takes flat faces of bodies as the profiles instead (a body number and a face for each: the ring ends of two tubes). `ends tangent` joins TWO profiles so that the join leaves each of them square to its plane \
and continues the walls of the body whose face it is: an ELBOW between two tubes (the direct join of the same faces is a skew cone). Two equal profiles whose axes meet at the same distance from both are joined \
by an exact arc (a part of a torus, one face per wall); any other pair by a smooth path along which the sections do not turn about the path (a rotation minimizing frame) and the points of the two \
outlines are paired for the least twist; profiles that are the same shape grown or shrunk change size along an S curve, so the join stays tangent at both ends. A tangent join is always smooth (`kind` does not \
change it). `start` and `end` are the strengths of the tangents: 1 = the natural length, which is worked out from how far apart the profiles are and the angle of their axes (the gentlest bend); 2 = twice as \
long a straight run along the axis before the turn. The answer says the lengths in mm. A region of a sketch that lies on a face of a body is left along the outward normal of that face. \
A path that would turn too sharply for the profiles is refused with the radius it has and what the profiles need. \
`join` chooses the kind of join of TWO profiles (D173): direct (default), arc (an elbow of a straight run, an exact circular arc and a straight run: the same profiles whose axes meet; `radius` is the bend \
radius in mm, default the largest the room allows = the distance of the nearer profile from where the axes meet / tan(half the angle of the turn); it must be larger than the reach of the profile towards \
the centre of the bend), mitre (each profile pulled along its axis to the plane that halves the angle between the axes), smooth (the tangent join above: axes that pass each other, parallel axes, \
different profiles) or auto (what the window offers: on one axis direct, the same profiles whose axes meet arc, anything else smooth). An elbow that does not fit says how many mm are missing. \
The answer says the kind used, the radius and the volume the join adds.",
        &[
            p("kind", Kind::Enum(&["ruled", "smooth"]), "ruled or smooth"),
            p("mode", Kind::Enum(&["new", "add", "cut"]), "new, add or cut").opt(),
            p("sketches", Kind::Nums, "The sketches to join, in order (at least two)").opt().word("sketches").items(2, 200),
            p("regions", Kind::Nums, "The region (label from list_regions) of each of the sketches; default 0 for each").opt().word("regions").items(2, 200),
            p("faces", Kind::Words, "Flat faces of bodies as the profiles: <body number> <face> for each, the face as top, bottom, #N or a query like +x@80").opt().word("faces"),
            p("ends", Kind::Enum(&["direct", "tangent"]), "How the two ends are joined: direct (default) or tangent (two profiles)").opt().word("ends"),
            p("join", Kind::Enum(&["direct", "arc", "mitre", "smooth", "auto"]), "The kind of join of two profiles: direct (default), arc, mitre, smooth or auto").opt().word("join"),
            p("radius", Kind::Num, "The bend radius of an arc elbow in mm (default the largest the room allows)").opt().word("radius").range(0.001, 1.0e6),
            p("start", Kind::Num, "Strength of the tangent at the first profile (default 1)").opt().word("start").range(0.01, 20.0),
            p("end", Kind::Num, "Strength of the tangent at the second profile (default 1)").opt().word("end").range(0.01, 20.0),
            NAME,
        ],
        true,
        "",
    ),
    c(
        "revolve",
        "revolve_region",
        "Revolve a closed region of the current sketch about an axis through the origin parallel to X, Y or Z (in the coordinates of the model, not of the sketch) by an angle. \
The axis must not pass through the region. Instead of x, y or z write `axis-of S N`: the line or the auxiliary axis N of the sketch S (as in describe_model) is the axis.",
        &[
            p("region", Kind::Int, "Region label in the current sketch (from list_regions)").range(0.0, 10000.0),
            p("axis", AXIS, "x, y or z"),
            p("angle", Kind::Num, "Angle (360 for a full turn)").unit("degrees").range(0.1, 360.0),
            p("mode", MODE_NEW, "auto, new, add or cut").opt(),
            NAME,
        ],
        true,
        "",
    ),
    c(
        "measure",
        "measure",
        "Measure the distance (and angle, parallel-face distance, axes distance where they apply) between two elements of a body. Each element is written as one of: \
`point X Y Z`, `face top` / `face #N`, `edge #N` (ids from describe_model).",
        &[
            p("a", Kind::Words, "First element, for example `face top` or `edge #4` or `point 0 0 0`"),
            p("b", Kind::Words, "Second element"),
            BODY,
        ],
        false,
        "",
    ),
    c(
        "material",
        "set_material",
        "Set the material, which decides the mass (and later the strength analysis): a name of the list (steel S235, steel S355, stainless 304, aluminium 6061-T6, aluminium 7075-T6, brass, copper, titanium Ti-6Al-4V, PLA, PETG, ABS, nylon PA12, TPU; `steel` and `aluminium` for the first of their kind) \
or a density in g/cm3. For one body (`body`), several (`bodies`), or with `document` for the whole document at once: every body and every body made later has it (the default of a new document is steel).",
        &[
            p("material", Kind::Name, "A material name from the list (for example PLA, brass, steel S235) or a density in g/cm3"),
            p("document", Kind::Flag, "For the whole document: every body and every new body").opt().word("document"),
            BODY,
            BODIES,
        ],
        true,
        "",
    ),
    c(
        "mass",
        "mass",
        "Report the mass (g) of every body from its volume and material.",
        &[],
        false,
        "",
    ),
    c(
        "linear-pattern",
        "linear_pattern",
        "Make a pattern of a body along a straight line: the body and (count - 1) copies, each `spacing` mm further along the direction. The pattern is a link: change it later with edit_link (count, spacing), remove it with delete_link, or turn it into ordinary bodies with unlink. \
With `add` or `cut` (the number of another body) the pieces are fused into that body or cut out of it (a row of holes in a plate from one cylinder); the source body is then hidden as a tool. With `total` the spacing is the whole length from the first piece to the last. `second` adds a second direction (a grid): count spacing dx dy dz [total].",
        &[
            p("count", Kind::Int, "Number of pieces along the direction, the original included").range(1.0, 1000.0),
            p("spacing", Kind::Num, "Distance between two pieces (or the whole length with total)").unit("mm").range(COORD.0, COORD.1),
            p("dx", Kind::Num, "Direction, X part").range(-1.0e6, 1.0e6),
            p("dy", Kind::Num, "Direction, Y part").range(-1.0e6, 1.0e6),
            p("dz", Kind::Num, "Direction, Z part").range(-1.0e6, 1.0e6),
            p("total", Kind::Flag, "The spacing is the whole length").opt().word("total"),
            p("from", Kind::Nums, "Numbers of the source bodies (default: the first body)").opt().word("from").items(1, 100),
            p("second", Kind::Words, "A second direction for a grid: count spacing dx dy dz [total]").opt().word("second"),
            p("to", Kind::Nums, "The second piece lies at this point x y z: the spacing and the direction are read from it (type any spacing and direction, e.g. 0 1 0 0)").opt().word("to").items(3, 3),
            p("add", Kind::Int, "Number of the body the pieces are added to").opt().word("add").range(1.0, 100000.0),
            p("cut", Kind::Nums, "Numbers of the bodies the pieces are cut out of (one or many: the same pattern cuts all of them)").opt().word("cut").items(1, 100),
            p("free", Kind::Flag, "With add or cut: no link is kept and the source (tool) body is deleted when the pieces are cut or added: nothing is left to unlink or delete").opt().word("free"),
            NAME,
        ],
        true,
        "box 10 10 10\nlinear-pattern 3 20 1 0 0",
    ),
    c(
        "circular-pattern",
        "circular_pattern",
        "Make a pattern of a body round an axis: the body and (count - 1) copies turned by `angle` degrees one after another, or spread evenly round the whole circle (`full`). \
The axis has a direction (ax ay az) and passes through the origin, or through the point given with `through`. A link like linear_pattern; with add or cut it works on another body (a bolt circle of holes in a flange from one cylinder).",
        &[
            p("count", Kind::Int, "Number of pieces, the original included").range(1.0, 1000.0),
            p("angle", Kind::Words, "The angle between two pieces in degrees, or the word full for the whole circle"),
            p("ax", Kind::Num, "Axis direction, X part").range(-1.0e6, 1.0e6),
            p("ay", Kind::Num, "Axis direction, Y part").range(-1.0e6, 1.0e6),
            p("az", Kind::Num, "Axis direction, Z part").range(-1.0e6, 1.0e6),
            p("through", Kind::Nums, "A point of the axis x y z (default: the origin)").opt().word("through").items(3, 3),
            p("keep", Kind::Flag, "The pieces keep the orientation of the original (they are carried round the axis, not turned)").opt().word("keep"),
            p("from", Kind::Nums, "Numbers of the source bodies (default: the first body)").opt().word("from").items(1, 100),
            p("add", Kind::Int, "Number of the body the pieces are added to").opt().word("add").range(1.0, 100000.0),
            p("cut", Kind::Nums, "Numbers of the bodies the pieces are cut out of (one or many: the same pattern cuts all of them)").opt().word("cut").items(1, 100),
            p("free", Kind::Flag, "With add or cut: no link is kept and the source (tool) body is deleted when the pieces are cut or added: nothing is left to unlink or delete").opt().word("free"),
            NAME,
        ],
        true,
        "box 10 10 10\ncircular-pattern 4 full 0 0 1 through 50 50 0",
    ),
    c(
        "repeat-feature",
        "repeat_feature",
        "Repeat a hole or a pin of a body in the same body. `face` is the cylindrical face of the hole (#N, see describe_model); a counterbore, a countersink or a chamfer round the same axis belong to the hole. \
`how` is one of: `linear count spacing dx dy dz [total] [second count spacing dx dy dz [total]] [to x y z]` (with `to` the second piece lies at that point), `circular count angle|full ax ay az [through x y z] [keep]`, `mirror x|y|z|normal nx ny nz [at d | through x y z]`, \
`corners <face>` (a copy in each corner of that flat rectangular face, with the distances from the two nearest edges that the hole has), `grid columns rows margin <face>` (columns x rows pieces from the hole to the margin from the far edges). \
A hole is cut out of the body again at every place, a pin is fused into it. The result is a link (edit_link, delete_link, unlink); a hidden tool body is made from the faces of the feature. If the feature cannot be read, the answer says what to click.",
        &[
            p("face", Kind::Text, "The face of the hole or the pin: #N (face id from describe_model)"),
            p("how", Kind::Words, "linear ..., circular ..., mirror ..., corners <face> or grid columns rows margin <face>"),
            BODY,
        ],
        true,
        "",
    ),
    c(
        "move-feature",
        "move_feature",
        "Move a hole or a pin of a body: `face` is its cylindrical face (#N), `dx dy dz` the shift in mm. With `edges d1 d2` the hole is put so that its distances to the two nearest straight edges of the face it opens in are d1 and d2 (the numbers are for the edges in the order they are nearest now). The hole is filled and cut out again at the new place; a hole that would leave the body is refused.",
        &[
            p("face", Kind::Text, "The face of the hole or the pin: #N (face id from describe_model)"),
            p("shift", Kind::Words, "dx dy dz, or: edges d1 d2"),
            BODY,
        ],
        true,
        "",
    ),
    c(
        "mirror",
        "mirror_body",
        "Mirror a body in a plane: `x`, `y` or `z` is the plane of that coordinate (through the origin, or moved by `at` mm, or through the point given with `through`), or give `normal nx ny nz`. \
Without a flag the body itself is mirrored. `keep` leaves the original and adds the mirror image as a new body. `merge` fuses the image with the original into one symmetric body (the body must touch the plane). \
`live` makes a link: the image follows when the original is changed, also when it is cut into, moved or has material added, so a repair of the original is not made twice (edit_link, delete_link, unlink); use it whenever the mirror image must keep up with the original; a merged body cannot be live, because an edit of one half could not be carried to the other reliably.",
        &[
            p("plane", Kind::Words, "x, y or z (the plane of that coordinate), or: normal nx ny nz"),
            p("at", Kind::Num, "Offset of the plane along its normal").unit("mm").opt().word("at").range(COORD.0, COORD.1),
            p("through", Kind::Nums, "A point of the plane x y z").opt().word("through").items(3, 3),
            p("from", Kind::Nums, "Numbers of the bodies (default: the first body)").opt().word("from").items(1, 100),
            p("keep", Kind::Flag, "Keep the original; the image is a new body").opt().word("keep"),
            p("merge", Kind::Flag, "Fuse the image with the original into one body").opt().word("merge"),
            p("live", Kind::Flag, "A link: the image follows the original").opt().word("live"),
            NAME,
        ],
        true,
        "box 10 10 10\nmove 15 0 0\nmirror x keep",
    ),
    c(
        "shell",
        "shell_body",
        "Make a body hollow (a link: change the numbers later with edit-link, remove it with delete-link). `thickness` is the wall in mm; `open` lists the flat faces that are taken away by the direction they face (x+, x-, y+, y-, z+, z-; none makes a closed hollow body). The walls grow inwards (the outside stays), `outwards` or `both` ways. Text, holes and pins that are thinner than the wall are taken off for the shell and put back.",
        &[
            p("thickness", Kind::Num, "The wall thickness").unit("mm").range(0.01, 1000.0),
            p("open", Kind::Words, "The faces that are taken away: x+ x- y+ y- z+ z-").opt().word("open"),
            p("outwards", Kind::Flag, "The walls grow outwards").opt().word("outwards"),
            p("both", Kind::Flag, "Half of the wall on each side of the surface").opt().word("both"),
            p("round", Kind::Flag, "Round the corners that stick out").opt().word("round"),
            p("from", Kind::Nums, "Number of the body (default: the first body)").opt().word("from").items(1, 1),
            NAME,
        ],
        true,
        "box 40 30 20\nshell 2 open z+",
    ),
    c(
        "text",
        "add_text",
        "Put text on a flat face of a body (a link: edit-link changes the words, height and depth). `at` is where the text starts (its middle or end for centre and right alignment) on the face, `normal` the outward direction of the face (default 0 0 1). Raised letters stand `depth` mm out of the face, `engrave` cuts them into it. The letters are an outline of a bundled font (sans, serif, mono, wide); capitals are `height` mm high; Czech and other accented letters work.",
        &[
            p("text", Kind::Name, "The words (several lines with the character 7 are not supported here)"),
            p("at", Kind::Nums, "The place on the face x y z").word("at").items(3, 3),
            p("normal", Kind::Nums, "The outward normal of the face nx ny nz").opt().word("normal").items(3, 3),
            p("height", Kind::Num, "Height of the capital letters").unit("mm").opt().word("height").range(0.1, 1000.0),
            p("depth", Kind::Num, "How far the letters stand out of the face, or go into it").unit("mm").opt().word("depth").range(0.01, 1000.0),
            p("engrave", Kind::Flag, "Cut the letters into the body instead of raising them").opt().word("engrave"),
            p("font", Kind::Enum(&["sans", "serif", "mono", "wide"]), "The font").opt().word("font"),
            p("bold", Kind::Flag, "Bold").opt().word("bold"),
            p("italic", Kind::Flag, "Italic").opt().word("italic"),
            p("align", Kind::Enum(&["left", "centre", "right"]), "Alignment about the place").opt().word("align"),
            p("turn", Kind::Num, "Turn of the text about the place").unit("degrees").opt().word("turn").range(-360.0, 360.0),
            p("spacing", Kind::Num, "Extra distance after every letter").unit("mm").opt().word("spacing").range(-50.0, 50.0),
            p("from", Kind::Nums, "Number of the body (default: the first body)").opt().word("from").items(1, 1),
        ],
        true,
        "box 60 30 10\ntext \"Rolidium\" at 5 10 10 height 5 depth 1",
    ),
    c(
        "links",
        "list_links",
        "List the links (patterns and mirrors) with their numbers, parameters, source bodies and the bodies they made. Bodies made by a link cannot be edited by hand: unlink first.",
        &[],
        false,
        "box 10 10 10\nlinear-pattern 2 20 1 0 0\nlinks",
    ),
    c(
        "edit-link",
        "edit_link",
        "Change a link and calculate it again: the number of pieces, the spacing (or `total`), the angle (or `full`) of a pattern (`second_count` and `second_spacing` for the second direction of a grid), the point of a mirror plane, the wall of a shell (`thickness`), or the name. The bodies the link made keep their numbers where they can.",
        &[
            p("link", Kind::Int, "Number of the link, from 1 (see links)").range(1.0, 100000.0),
            p("count", Kind::Int, "New number of pieces").opt().word("count").range(1.0, 1000.0),
            p("spacing", Kind::Num, "New spacing").unit("mm").opt().word("spacing").range(COORD.0, COORD.1),
            p("angle", Kind::Num, "New angle between pieces").unit("degrees").opt().word("angle").range(-3600.0, 3600.0),
            p("full", Kind::Flag, "Spread the pieces round the whole circle").opt().word("full"),
            p("total", Kind::Flag, "The spacing is the whole length").opt().word("total"),
            p("second_count", Kind::Int, "New number of pieces in the second direction of a grid").opt().word("second_count").range(1.0, 1000.0),
            p("second_spacing", Kind::Num, "New spacing in the second direction of a grid").unit("mm").opt().word("second_spacing").range(COORD.0, COORD.1),
            p("thickness", Kind::Num, "New wall thickness (a shell)").unit("mm").opt().word("thickness").range(0.01, 1000.0),
            NAME,
        ],
        true,
        "box 10 10 10\nlinear-pattern 2 20 1 0 0\nedit-link 1 count 4",
    ),
    c(
        "unlink",
        "unlink",
        "Remove a link; the bodies it made stay as ordinary bodies that can be edited.",
        &[p("link", Kind::Int, "Number of the link, from 1").range(1.0, 100000.0)],
        true,
        "box 10 10 10\nlinear-pattern 2 20 1 0 0\nunlink 1",
    ),
    c(
        "delete-link",
        "delete_link",
        "Remove a link and what it made: the copies go, and a body that the pattern added to or cut from gets its old shape back.",
        &[p("link", Kind::Int, "Number of the link, from 1").range(1.0, 100000.0)],
        true,
        "box 10 10 10\nlinear-pattern 2 20 1 0 0\ndelete-link 1",
    ),
    c(
        "group",
        "group_bodies",
        "Put bodies into a new group (the group appears in the list of bodies; it can be hidden, shown and renamed as a whole, and groups can be nested with `in`).",
        &[
            p("bodies", Kind::Nums, "Numbers of the bodies").items(1, 1000),
            p("in", Kind::Int, "Number of a group to put the new group in").opt().word("in").range(1.0, 100000.0),
            NAME,
        ],
        true,
        "box 10 10 10\ngroup 1",
    ),
    c("groups", "list_groups", "List the groups with their bodies.", &[], false, "box 10 10 10\ngroup 1\ngroups"),
    c(
        "move-to-group",
        "move_to_group",
        "Move bodies into a group (or out of every group with `none`).",
        &[
            p("group", Kind::Text, "Number of the group, from 1, or none"),
            p("bodies", Kind::Nums, "Numbers of the bodies").items(1, 1000),
        ],
        true,
        "box 10 10 10\ngroup 1\nmove-to-group none 1",
    ),
    c(
        "ungroup",
        "ungroup",
        "Dissolve a group: its bodies and groups go one level up.",
        &[p("group", Kind::Int, "Number of the group, from 1").range(1.0, 100000.0)],
        true,
        "box 10 10 10\ngroup 1\nungroup 1",
    ),
    c(
        "sketch-pattern",
        "sketch_pattern",
        "Repeat all the shapes of the current sketch: `linear count spacing dx dy [total] [second count spacing dx dy]` along a line (a second direction makes a grid), or `circular count angle|full cx cy` round a point. The new shapes make regions, which can be pulled together.",
        &[p("pattern", Kind::Words, "linear count spacing dx dy [total] [second count spacing dx dy] | circular count angle|full cx cy")],
        true,
        "sketch xy\ncircle 0 0 4\nsketch-pattern linear 3 10 1 0",
    ),
    c(
        "sketch-mirror",
        "sketch_mirror",
        "Mirror all the shapes of the current sketch in the line through (ax, ay) and (bx, by); with `keep` the originals stay.",
        &[
            p("ax", Kind::Num, "First point of the line, X").unit("mm").range(COORD.0, COORD.1),
            p("ay", Kind::Num, "First point of the line, Y").unit("mm").range(COORD.0, COORD.1),
            p("bx", Kind::Num, "Second point of the line, X").unit("mm").range(COORD.0, COORD.1),
            p("by", Kind::Num, "Second point of the line, Y").unit("mm").range(COORD.0, COORD.1),
            p("keep", Kind::Flag, "Keep the originals").opt().word("keep"),
        ],
        true,
        "sketch xy\ncircle 10 0 4\nsketch-mirror 0 0 0 1 keep",
    ),
    c(
        "collisions",
        "check_collisions",
        "Find the bodies that collide, without changing anything. Returns the pairs (by body number) with kind `overlap` (they share volume: overlap_mm3), `touch` (they meet with faces or edges and share none) and, with `clearance`, `near` (the gap is closer than the clearance: distance_mm). \
A quick test with the boxes of the bodies comes first, so an assembly of hundreds of bodies is checked in a moment; only the pairs whose boxes meet are measured: by default by the meshes of the bodies (a tree of boxes over the triangles: touch and nearness to within the deviation of the mesh, 0.01 to 0.1 mm) and the exact kernel only for the volume of an overlap, so even lofted bodies take seconds, not minutes. `mode` exact measures everything by the kernel, `boxes` only compares boxes (the fastest, every pair listed is a pair whose boxes meet). Without `bodies` all the bodies are checked against each other; with `bodies` only those.",
        &[
            p("clearance", Kind::Num, "Also report the pairs that are closer than this (default 0: only overlaps and touching)").unit("mm").opt().word("clearance").range(0.0, 1.0e4),
            p("limit", Kind::Int, "Most pairs listed (default 100, overlaps first)").opt().word("limit").range(1.0, 5000.0),
            p("time_limit", Kind::Num, "Seconds the exact measuring may take (default 60); a result that is cut short says how many pairs were not measured").unit("s").opt().word("time_limit").range(1.0, 3600.0),
            p("mode", Kind::Enum(&["mesh", "exact", "boxes"]), "mesh (default): the meshes of the bodies with a tree of boxes decide touch and nearness (to within the deviation of the mesh, 0.01 to 0.1 mm) and the kernel measures only the volume of an overlap; exact: the kernel measures every pair (slow for lofted bodies); boxes: only the boxes are compared, the pairs whose boxes meet are listed as boxes_meet").opt().word("mode"),
            BODIES,
        ],
        false,
        "box 10 10 10\nbox 10 10 10\nmove 5 0 0 body 2",
    ),
    c(
        "topology",
        "check_topology",
        "The shape of a body from its surface: closed or not, how many parts and cavities (empty spaces inside), and how many holes go right through it (the genus). Use it to check that a channel is open from end to end (through_holes) or that a body is one piece.",
        &[BODY, BODIES],
        false,
        "box 10 10 10",
    ),
    c(
        "projected-area",
        "projected_area",
        "The area of the shadow of bodies on a plane square to a direction (the frontal area of a model in a wind tunnel, the plan area with z): looking along `direction` (x, y, z, +x, -x ... or three numbers dx dy dz). A hole that you can see through does not count. Without `bodies` all visible bodies are projected together.",
        &[
            p("direction", Kind::Words, "x, y, z (also +x -x +y -y +z -z) or dx dy dz"),
            p("rows", Kind::Int, "Scan lines (default 4000; the error is about the size of the shadow divided by this)").opt().word("rows").range(50.0, 20000.0),
            BODIES,
        ],
        false,
        "box 10 20 30\nprojected-area x",
    ),
    c(
        "hole",
        "add_hole",
        "Make holes in a flat face of a body in one step: at the points given (x y z each, projected onto the face), with a `diameter`, or a screw size `thread` M2 to M10 with a `fit`: tap (the hole the thread is cut in: the tap drill of the coarse thread), clearance (the screw goes through: ISO 273 medium) or counterbore (clearance and a recess for a socket head). \
`depth` in mm or `through`. `teardrop` gives a hole whose axis is horizontal a point at the top (two lines at 45 degrees), so that it can be printed without support; it does nothing on a face that lies flat. No thread is modelled: the hole has the size a thread is cut in or a screw goes through. \
To change a hole later: `pull_face` on its round wall changes the diameter, `pull_face` on its bottom the depth, `move_feature` the place; to make the same hole again at other places call add_hole with more points.",
        &[
            p("points", Kind::Nums, "The places of the holes: x y z for each (projected onto the face)").word("points").items(3, 3000),
            p("face", Kind::Text, "The flat face the holes start in: top, bottom, front, back, left, right, #N or a face query +z@3/largest (default top)").opt().word("face"),
            p("diameter", Kind::Num, "Diameter of the hole (or use thread)").unit("mm").opt().word("diameter").range(0.1, 1000.0),
            p("thread", Kind::Enum(&["M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10"]), "Screw size (instead of diameter)").opt().word("thread"),
            p("fit", Kind::Enum(&["tap", "clearance", "counterbore"]), "With thread: tap (default for a blind hole), clearance (default with through) or counterbore").opt().word("fit"),
            p("depth", Kind::Num, "Depth of the hole (or use through)").unit("mm").opt().word("depth").range(0.01, 1.0e5),
            p("through", Kind::Flag, "The hole goes right through the body").opt().word("through"),
            p("teardrop", Kind::Flag, "A point at the top for a horizontal hole that is printed").opt().word("teardrop"),
            BODY,
        ],
        true,
        "box 40 30 20\nhole points 10 10 20 30 20 20 depth 5 diameter 4",
    ),
    c(
        "spline",
        "sketch_spline",
        "Draw a smooth curve through points in the current sketch, in one call: `points` x y for each, `closed` to join the last point to the first smoothly (a closed shape is a region that can be pulled, revolved or used as a profile of a loft or a sweep). \
A closed shape with ONE sharp corner (a wing profile with a sharp trailing edge): give the point of the corner first and again as the last point; the curve is smooth everywhere else and closes at that point with a corner, with or without `closed` (`start_tangent` and `end_tangent` may set the two directions there). \
The curve is made of circular arcs that meet with the same tangent at every point (no corner where the points are), so a cross-section of a fuselage or a canopy through 8 to 16 points is smooth and convex where the points are. The direction at a point is taken from its neighbours; for an open curve \
`start_tangent` and `end_tangent` (a direction x y in the plane of the sketch) set how the curve leaves the first and arrives at the last point. Fewer points that follow the shape well are better than many that zigzag.",
        &[
            p("points", Kind::Nums, "x y for each point, in the order along the curve").word("points").items(4, 2000),
            p("closed", Kind::Flag, "Join the last point to the first smoothly (at least three points). When the last point is the first one again, the curve closes there with a sharp corner instead").opt().word("closed"),
            p("close_to_axis", Kind::Flag, "An open curve whose two ends lie on the plane of symmetry (the half of a symmetric section, for example the half of a fuselage): a straight line between the ends closes the shape, ready to be mirrored or lofted").opt().word("close_to_axis"),
            p("start_tangent", Kind::Nums, "Direction x y of the curve at the first point (open curve)").opt().word("start_tangent").items(2, 2),
            p("end_tangent", Kind::Nums, "Direction x y of the curve at the last point (open curve)").opt().word("end_tangent").items(2, 2),
        ],
        true,
        "sketch xy\nspline points 0 0 10 8 25 10 40 0 closed",
    ),
    c(
        "ellipse",
        "sketch_ellipse",
        "Draw an ellipse in the current sketch: the half axes `rx` (along x) and `ry`, the centre and an angle that turns it. One smooth closed curve: a body pulled from it has ONE face round it.",
        &[
            p("rx", Kind::Num, "Half axis along x").unit("mm").word("rx").range(0.001, 1.0e5),
            p("ry", Kind::Num, "Half axis along y").unit("mm").word("ry").range(0.001, 1.0e5),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn of the axes, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\nellipse rx 30 ry 12",
    ),
    c(
        "superellipse",
        "sketch_superellipse",
        "Draw a superellipse |x/rx|^e + |y/ry|^e = 1 in the current sketch: `exponent` 2 is the ellipse, 2.5 the rounded shape of a table top or of a fuselage section, 4 and more a rectangle with round corners, below 2 a shape pointed on its axes. One smooth closed curve.",
        &[
            p("rx", Kind::Num, "Half axis along x").unit("mm").word("rx").range(0.001, 1.0e5),
            p("ry", Kind::Num, "Half axis along y").unit("mm").word("ry").range(0.001, 1.0e5),
            p("exponent", Kind::Num, "The exponent e, 1.2 to 20").word("exponent").range(1.2, 20.0),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn of the axes, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\nsuperellipse rx 30 ry 20 exponent 2.5",
    ),
    c(
        "naca",
        "sketch_naca",
        "Draw a wing profile of the four-digit or the five-digit series in the current sketch, by the formulas and the tabulated constants of the literature: `code` (2412: camber 2 %, at 40 % of the chord, thickness 12 %; 23012: design lift coefficient 0.3, largest camber at 15 % of the chord, a plain mean line, thickness 12 %; 23112 the same with a reflexed mean line) or `thickness`, `camber` and `camber_position` in % of the chord (they need not be whole numbers). The nose is at `at` (default 0 0), the chord runs along x (turn it with `angle`), `points` is the number of points on each side (cosine spacing, default 40). The trailing edge is closed to a point unless `open_trailing_edge` is given (then it has the small thickness of the classic formula and a short line closes it). A smooth curve round the nose: a wing pulled or lofted from it has ONE face on its upper and ONE on its lower side (parted at the nose, so that the wing can be shelled). The region can be pulled, lofted (a wing through several profiles) or swept.",
        &[
            p("code", Kind::Text, "Four digits (2412, 0012) or five digits LPQXX (23012, 23112)").opt().word("code"),
            p("thickness", Kind::Num, "Largest thickness (instead of code)").unit("%").opt().word("thickness").range(1.0, 40.0),
            p("camber", Kind::Num, "Largest camber (default 0)").unit("%").opt().word("camber").range(0.0, 9.5),
            p("camber_position", Kind::Num, "Where the largest camber is along the chord (default 40)").unit("%").opt().word("camber_position").range(10.0, 90.0),
            p("chord", Kind::Num, "Length of the chord").unit("mm").word("chord").range(0.01, 1.0e5),
            p("points", Kind::Int, "Points on each side, 10 to 200 (default 40)").opt().word("points").range(10.0, 200.0),
            p("at", Kind::Nums, "Where the nose is, x y (default 0 0)").opt().word("at").items(2, 2),
            p("angle", Kind::Num, "Turn of the chord, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
            p("open_trailing_edge", Kind::Flag, "Keep the thickness of the trailing edge of the classic formula").opt().word("open_trailing_edge"),
        ],
        true,
        "sketch xz\nnaca code 2412 chord 200",
    ),
    c(
        "polygon",
        "sketch_polygon",
        "Draw a regular polygon in the current sketch: `sides` (3 to 64) and `radius`, the radius of the circumscribed circle (the corners lie on it) or, with `inscribed`, of the inscribed circle (it touches the middles of the sides; across the flats of a hexagon is twice it). The first corner lies on the x axis (with `inscribed` the middle of the first side), `angle` turns it. ONE shape, one region.",
        &[
            p("sides", Kind::Int, "Number of sides, 3 to 64").word("sides").range(3.0, 64.0),
            p("radius", Kind::Num, "Radius of the circumscribed circle (or of the inscribed one with `inscribed`)").unit("mm").word("radius").range(0.001, 1.0e5),
            p("inscribed", Kind::Flag, "The radius is the one of the inscribed circle").opt().word("inscribed"),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\npolygon sides 6 radius 10 inscribed",
    ),
    c(
        "star",
        "sketch_star",
        "Draw a star in the current sketch: `tips` (3 to 64), the tips on the circle of the radius `outer`, the inner corners on the circle `inner` (smaller). The first tip lies on the x axis, `angle` turns it. ONE shape, one region.",
        &[
            p("tips", Kind::Int, "Number of tips, 3 to 64").word("tips").range(3.0, 64.0),
            p("outer", Kind::Num, "Radius of the tips").unit("mm").word("outer").range(0.001, 1.0e5),
            p("inner", Kind::Num, "Radius of the inner corners (smaller than outer)").unit("mm").word("inner").range(0.001, 1.0e5),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\nstar tips 5 outer 20 inner 8",
    ),
    c(
        "slot",
        "sketch_slot",
        "Draw a slot (a long hole) in the current sketch: two half circles of the diameter `width` whose centres are `length` apart, joined by two straight sides. The slot lies along x about `center`, `angle` turns it. ONE shape, one region.",
        &[
            p("length", Kind::Num, "Distance of the centres of the round ends").unit("mm").word("length").range(0.001, 1.0e5),
            p("width", Kind::Num, "Width (the diameter of the ends)").unit("mm").word("width").range(0.001, 1.0e5),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\nslot length 40 width 10",
    ),
    c(
        "rounded-rect",
        "sketch_rounded_rectangle",
        "Draw a rectangle with round corners in the current sketch: `width` along x, `height`, the radius of the corners `radius` (0 to half the shorter side), about `center`, `angle` turns it. ONE shape, one region.",
        &[
            p("width", Kind::Num, "Width").unit("mm").word("width").range(0.001, 1.0e5),
            p("height", Kind::Num, "Height").unit("mm").word("height").range(0.001, 1.0e5),
            p("radius", Kind::Num, "Radius of the corners").unit("mm").word("radius").range(0.0, 1.0e5),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
            p("angle", Kind::Num, "Turn, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "sketch xy\nrounded-rect width 60 height 40 radius 8",
    ),
    c(
        "annulus",
        "sketch_annulus",
        "Draw an annulus in the current sketch: two circles about `center` with the diameters `outer` and `inner` (smaller), ONE shape. The ring between them is one region with a hole (pulled, it is a tube); the inside of the inner circle is its hole, not a region.",
        &[
            p("outer", Kind::Num, "Outer diameter").unit("mm").word("outer").range(0.001, 1.0e5),
            p("inner", Kind::Num, "Inner diameter (smaller)").unit("mm").word("inner").range(0.001, 1.0e5),
            p("center", Kind::Nums, "Centre x y (default 0 0)").opt().word("center").items(2, 2),
        ],
        true,
        "sketch xy\nannulus outer 40 inner 20",
    ),
    files(c(
        "profile-file",
        "sketch_profile_file",
        "Draw a profile from YOUR file of coordinates in the current sketch: a text file with rows of x y (a title row is skipped), either one run from the trailing edge over the nose and back, or two blocks (upper and lower side) after a row with the two counts. The chord of the file is scaled to `chord`, the nose comes to `at`. A trailing edge that is a point closes with a corner, one with a thickness is closed by a line.",
        &[
            p("path", Kind::Path, "The file of coordinates (under the root directory of the server)"),
            p("chord", Kind::Num, "Length of the chord").unit("mm").word("chord").range(0.01, 1.0e5),
            p("at", Kind::Nums, "Where the nose is, x y (default 0 0)").opt().word("at").items(2, 2),
            p("angle", Kind::Num, "Turn of the chord, counter-clockwise").unit("deg").opt().word("angle").range(-360.0, 360.0),
        ],
        true,
        "",
    )),
    c(
        "offset",
        "sketch_offset",
        "Draw the offset of an outline or of a curve in the current sketch: a curve that keeps the same distance from it. For a closed region (`region`, a label of list_regions; not needed when the sketch has one region) a positive `distance` makes the outline larger and a negative one smaller (the wall of a section: the outline and its offset inwards make a ring that can be pulled). With `curve` the open curve drawn last is taken; a positive distance is to the left of the direction in which it was drawn. Arcs stay arcs with another radius, lines stay lines, a corner that opens is rounded, a corner that closes is cut. Refused in words when the distance is larger than the curve allows (a radius or a piece would shrink to nothing).",
        &[
            p("distance", Kind::Num, "The distance; for a region positive outwards").unit("mm").word("distance").range(-1.0e4, 1.0e4),
            p("region", Kind::Int, "Label of the region (list_regions)").opt().word("region").range(0.0, 100000.0),
            p("curve", Kind::Flag, "Take the open curve drawn last instead of a region").opt().word("curve"),
        ],
        true,
        "sketch xy\nellipse rx 30 ry 12\noffset distance -2",
    ),
    c(
        "move-shapes",
        "move_shapes",
        "Move and turn shapes of a sketch, or put in moved and turned copies of them (`copy`). A shape of several pieces (an ellipse, a superellipse, a wing profile, a profile from a file, a spline, an offset outline) is ONE shape; `shapes` are the numbers of the shapes as `shapes` of a sketch in describe_model lists them (without: all the shapes). \
Every point goes to pivot + turn(angle) (point - pivot) + (dx, dy), in the coordinates of the sketch; `pivot` is the middle of the box round the chosen shapes unless given. The regions of the sketch are found again; bodies already made from the sketch stay as they are. One step of Undo.",
        &[
            p("sketch", Kind::Int, "The number of the sketch (describe_model); without: the current sketch").opt().word("sketch").range(1.0, 100000.0),
            p("shapes", Kind::Nums, "The numbers of the shapes in the sketch (without: all)").opt().word("shapes").items(1, 10000),
            p("dx", Kind::Num, "Move along the x axis of the sketch").unit("mm").opt().word("dx").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Move along the y axis of the sketch").unit("mm").opt().word("dy").range(COORD.0, COORD.1),
            p("angle", Kind::Num, "Turn about the pivot, counter-clockwise").unit("deg").opt().word("angle").range(-3600.0, 3600.0),
            p("pivot", Kind::Nums, "The point the shapes turn about, x y (sketch coordinates)").opt().word("pivot").items(2, 2),
            p("copy", Kind::Flag, "Put in copies (the shapes stay where they are)").opt().word("copy"),
        ],
        true,
        "sketch xy\nellipse rx 30 ry 12\nrect 50 -5 70 5\nmove-shapes shapes 1 dx 10 dy 5 angle 30\nmove-shapes shapes 2 dx 0 dy 30 copy",
    ),
    c(
        "copy-sketch",
        "copy_sketch",
        "Copy a whole sketch (all its shapes, each shape of several pieces as one) into a new sketch: on its own plane, or with `here` on the plane chosen by the last start_sketch (a base plane or a flat face). \
`dx`, `dy`, `angle` and `pivot` move and turn the copy in the coordinates of the sketch. The copy is the current sketch afterwards. One step of Undo.",
        &[
            p("sketch", Kind::Int, "The number of the sketch to copy (describe_model); without: the current sketch").opt().word("sketch").range(1.0, 100000.0),
            p("here", Kind::Flag, "Onto the plane of the last start_sketch instead of the plane of the sketch").opt().word("here"),
            p("dx", Kind::Num, "Move along the x axis of the sketch").unit("mm").opt().word("dx").range(COORD.0, COORD.1),
            p("dy", Kind::Num, "Move along the y axis of the sketch").unit("mm").opt().word("dy").range(COORD.0, COORD.1),
            p("angle", Kind::Num, "Turn about the pivot, counter-clockwise").unit("deg").opt().word("angle").range(-3600.0, 3600.0),
            p("pivot", Kind::Nums, "The point the copy turns about, x y (sketch coordinates)").opt().word("pivot").items(2, 2),
        ],
        true,
        "sketch xy\nellipse rx 30 ry 12\nsketch xy 20\ncopy-sketch sketch 1 here dx 5",
    ),
    c(
        "offset-body",
        "offset_body",
        "The offset of a body: a new body that is larger (positive `distance`) or smaller (negative) by the same distance all round, every face moved along its normal. Edges that open are rounded (the true offset); with `sharp` the moved faces meet in an edge again. The body itself stays unless `replace` is given. Uses: the allowance for machining, a mould round a part, the clearance of a part that has to fit into another (cut the offset out of the other body with combine_bodies).",
        &[
            p("distance", Kind::Num, "The distance, positive outwards").unit("mm").word("distance").range(-1000.0, 1000.0),
            p("sharp", Kind::Flag, "Keep sharp edges instead of rounding the ones that open").opt().word("sharp"),
            p("replace", Kind::Flag, "Replace the body by its offset").opt().word("replace"),
            BODY,
        ],
        true,
        "box 40 30 20\noffset-body distance 2",
    ),
    c(
        "repair-faces",
        "repair_faces",
        "Repair faces of a body that nearly coincide: faces of the same kind (plane, cylinder, cone, sphere) whose surfaces are at most `tolerance` apart (two cylinders of one wall whose axes are 0.01 mm apart, left by a circle drawn a little off) are put on one surface, the one most of the body shares. Pulls, cuts and merges over such faces often fail or leave slivers; after the repair they work. The result is checked to be a valid closed solid whose volume changed only by what the move of the faces takes; the answer gives the faces moved, the largest move and the change of the volume. A body with nothing to repair is refused. One step of Undo.",
        &[
            p("tolerance", Kind::Num, "How far apart faces may be to be put on one surface (default 0.02)").unit("mm").opt().word("tolerance").range(0.0001, 1.0),
            BODY,
            BODIES,
        ],
        true,
        "",
    ),
    c(
        "split-body",
        "split_body",
        "Split a body by a plane into two bodies (more when a side falls into pieces): the plane is square to `axis` at `position`, or goes through `point` square to `normal`. The parts are named after the body, A on the side of the normal (or of the positive axis) and B on the other; the body itself is gone (one step of Undo brings it back). Refused when the plane does not go through the body.",
        &[
            p("axis", Kind::Enum(&["x", "y", "z"]), "The plane is square to this axis").opt().word("axis"),
            p("position", Kind::Num, "Where along the axis the plane is (default 0)").unit("mm").opt().word("position").range(COORD.0, COORD.1),
            p("point", Kind::Nums, "A point of the plane, x y z (with normal)").opt().word("point").items(3, 3),
            p("normal", Kind::Nums, "The normal of the plane, x y z (instead of axis)").opt().word("normal").items(3, 3),
            BODY,
        ],
        true,
        "box 40 30 20\nsplit-body axis x position 15",
    ),
    c(
        "section-sketch",
        "section_sketch",
        "The section of a body with a plane, as a SKETCH: the outline where the plane square to `axis` at `position` cuts the body, drawn on that plane (lines stay lines, arcs arcs, a freeform outline becomes a smooth curve). With `count` and `step` (or `positions`) a row of sections in one call: the ribs of a wing, the frames of a fuselage. Each section is its own sketch with closed regions that can be pulled (a rib: pull the region by the thickness), offset (sketch_offset) or lofted; the last one is the current sketch. The body is not changed.",
        &[
            p("axis", Kind::Enum(&["x", "y", "z"]), "The sections are square to this axis").word("axis"),
            p("position", Kind::Num, "Where along the axis the (first) section is").unit("mm").opt().word("position").range(COORD.0, COORD.1),
            p("count", Kind::Int, "How many sections (default 1)").opt().word("count").range(1.0, 200.0),
            p("step", Kind::Num, "The distance from one section to the next").unit("mm").opt().word("step").range(-1.0e5, 1.0e5),
            p("positions", Kind::Nums, "The places of the sections (instead of position, count and step)").opt().word("positions").items(1, 200),
            BODY,
        ],
        true,
        "box 40 30 20\nsection-sketch axis x position 10 count 3 step 10",
    ),
    c(
        "loft-sections",
        "loft_sections",
        "Make a body by a loft through sections that are given as rows of points, in ONE call (a fuselage of 11 sections is one call instead of 33). `axis` is the direction the sections are spread along (x, y or z): every section lies in the plane square to that axis at its place `at` (mm). \
A section's `points` are x y of each point in the coordinates of that plane (axis x: x is Y and y is Z; axis y: x is X and y is Z; axis z: x is X and y is Y), and the curve through them is smooth (the same as sketch_spline). A section is a closed curve (default), an open curve with `close_to_axis` true (the two ends lie on the plane of symmetry and a straight line between them closes the shape: draw half a fuselage and mirror it with mirror_body merge), or an open curve (closed: false) that cannot be lofted. \
With `guide1`..`guide4`, `nose`, `tail` or `wall` the body is a skin through the rows of points with ONE smooth face along it (three faces with flat ends): guide curves lead a line of points between the sections (the answer says how far the surface is from each guide), `nose` and `tail` close the body in a round end, `wall` makes a thin-walled skin as one body. \
All sections need the same number of points for a clean loft (the first point of each lies at the same place of the outline, for example the top). `kind` smooth (default) gives a smooth surface, ruled straight pieces between the sections. The sections are used up as a sketch is; the answer names the new body. \
Example, a body from three round sections: {\"axis\":\"x\",\"sections\":[{\"at\":0,\"points\":[0,5,5,0,0,-5,-5,0]},{\"at\":50,\"points\":[0,10,10,0,0,-10,-10,0]},{\"at\":100,\"points\":[0,4,4,0,0,-4,-4,0]}]}. A half fuselage: sections with `close_to_axis` true and the points from the top (on the plane of symmetry) over the side to the bottom (on it).",
        &[
            p("axis", Kind::Enum(&["x", "y", "z"]), "The sections are spread along this axis"),
            p("sections", Kind::Sections, "The sections in order along the axis: {at, points, closed | close_to_axis}").word("sections"),
            p("kind", Kind::Enum(&["smooth", "ruled"]), "smooth (default) or ruled").opt().word("kind"),
            p("mode", Kind::Enum(&["new", "add", "cut"]), "new (default), add or cut").opt().word("mode"),
            p("guide1", Kind::Nums, "A guide curve: x y z (model coordinates) for each of its points, along the axis. The line of section points nearest to it is led along it between the sections too (the back of a fuselage seen from the side). Needs whole closed sections with the same number of points").opt().word("guide1").items(6, 3000),
            p("guide2", Kind::Nums, "A second guide curve (the belly)").opt().word("guide2").items(6, 3000),
            p("guide3", Kind::Nums, "A third guide curve (a side)").opt().word("guide3").items(6, 3000),
            p("guide4", Kind::Nums, "A fourth guide curve").opt().word("guide4").items(6, 3000),
            p("nose", Kind::Num, "A round end before the first section, of this length (instead of a flat end)").unit("mm").opt().word("nose").range(0.001, 1.0e5),
            p("tail", Kind::Num, "A round end after the last section, of this length").unit("mm").opt().word("tail").range(0.001, 1.0e5),
            p("wall", Kind::Num, "Make a skin instead of a full body: the thickness of the wall, positive inwards from the sections, negative outwards. One body; open at flat ends, closed at round ends").unit("mm").opt().word("wall").range(-1000.0, 1000.0),
            NAME,
        ],
        true,
        "",
    ),
    c("undo", "undo", "Undo the last change of the model.", &[], true, ""),
    c("redo", "redo", "Redo the change that was undone.", &[], true, ""),
    c(
        "describe",
        "describe_model",
        "Describe the model with the numbers other tools refer to. The default is SHORT: every body with its number, name, volume, mass, box and the counts of faces and edges (about 150 characters a body), the sketches (the regions of the current one) and the curves. \
With `body` that one body is described in full: faces (id, kind, area, centre, normal or axis) and edges (id, kind, length, ends, the faces they join), in parts of `limit` items (`offset` says where a part begins; the answer says how to get the next). \
`detail` summary also lists the faces of small bodies, full those of all bodies (in parts). Every other tool already answers with what it changed, so call this only when you need numbers, not after each step. Body numbers do not change when another body is deleted.",
        &[
            BODY,
            p("detail", Kind::Enum(&["short", "summary", "full"]), "short (default): no faces; summary: faces of small bodies; full: faces and edges of all bodies").opt(),
            p("offset", Kind::Int, "Where the part of the lists of faces and edges begins (0)").opt().word("offset").range(0.0, 1.0e7),
            p("limit", Kind::Int, "How many faces and edges at most in a part (default 100)").opt().word("limit").range(1.0, 2000.0),
        ],
        false,
        "describe",
    ),
    c(
        "select",
        "select_geometry",
        "Find faces or edges of a body by a query and return their ids and geometry, for example the highest face looking up (`kind face`, `normal +z`, `extreme +z`) \
or the edges of a face (`kind edge`, `of_face 3`) or all cylindrical faces (`kind face`, `surface cylinder`). Filters combine.",
        &[
            p("kind", Kind::Enum(&["face", "edge"]), "face or edge"),
            p("normal", Kind::Text, "Planar faces looking this way: +x -x +y -y +z -z").opt().word("normal"),
            p("surface", Kind::Enum(&["plane", "cylinder", "cone", "sphere", "torus", "other"]), "Kind of surface (faces)")
                .opt()
                .word("surface"),
            p("extreme", Kind::Text, "Only the item farthest along this direction: +x -x +y -y +z -z").opt().word("extreme"),
            p("of_face", Kind::Int, "Only the edges of this face id").opt().word("of_face").range(0.0, 1.0e7),
            p("edge_kind", Kind::Enum(&["line", "circle", "other"]), "Kind of edge (edges)").opt().word("edge_kind"),
            p("min_area", Kind::Num, "Only faces at least this large").unit("mm2").opt().word("min_area").range(0.0, 1.0e12),
            p("limit", Kind::Int, "Most items returned (default 50)").opt().word("limit").range(1.0, 1000.0),
            BODY,
        ],
        false,
        "",
    ),
    c(
        "cylinder",
        "add_cylinder",
        "Add a cylinder (a body): radius and height, standing on the XY plane at the origin unless `at` and `axis` say otherwise. `at` is the centre of the base circle, `axis` the direction it extends in (x, y or z). Example: a wheel hub lying along Y: radius 30, height 20, at 0 -10 0, axis y.",
        &[
            p("radius", Kind::Num, "Radius").unit("mm").range(0.001, 1.0e5),
            p("height", Kind::Num, "Height along the axis").unit("mm").range(0.001, 1.0e5),
            p("at", Kind::Nums, "Centre of the base circle: x y z (default 0 0 0)").unit("mm").opt().word("at").items(3, 3),
            p("axis", Kind::Enum(&["x", "y", "z"]), "Direction the cylinder extends in (default z)").opt().word("axis"),
            NAME,
        ],
        true,
        "cylinder 10 30 at 5 5 0 axis z",
    ),
    c(
        "cone",
        "add_cone",
        "Add a cone or a truncated cone (a body): the radius at the base, the radius at the top (0 for a point), the height, placed like add_cylinder (`at` = centre of the base, `axis` = direction).",
        &[
            p("radius1", Kind::Num, "Radius at the base").unit("mm").range(0.0, 1.0e5),
            p("radius2", Kind::Num, "Radius at the top (0 makes a point)").unit("mm").range(0.0, 1.0e5),
            p("height", Kind::Num, "Height along the axis").unit("mm").range(0.001, 1.0e5),
            p("at", Kind::Nums, "Centre of the base circle: x y z (default 0 0 0)").unit("mm").opt().word("at").items(3, 3),
            p("axis", Kind::Enum(&["x", "y", "z"]), "Direction the cone extends in (default z)").opt().word("axis"),
            NAME,
        ],
        true,
        "cone 10 4 20 at 0 0 0 axis z",
    ),
    c(
        "color",
        "set_color",
        "Colour a whole body. A name (red, green, blue, yellow, orange, grey, lightgrey, steel, darksteel, aluminium, brass, copper, black, rubber, white, purple, brown, pink, cyan), `#rrggbb`, or three numbers `200,30,30` (0 to 255, or 0 to 1). The colour is saved in the file and shown in the window. A face with a colour of its own (set_face_color) keeps it.",
        &[p("color", Kind::Text, "A colour name, #rrggbb or r,g,b"), BODY, BODIES],
        true,
        "",
    ),
    c(
        "face-color",
        "set_face_color",
        "Colour one face of a body (a different colour from the rest of the body), or take its colour away with `none`. The face is given as #N (the id of describe_model) or top, bottom, front, back, left, right (the highest planar face looking that way). \
`faces` colours many faces of the body in one step (a list of face ids). The colours of faces stay when the body is shelled, cut, merged or patterned.",
        &[
            p("face", Kind::Text, "#N, a face query (+z, +z@3, -x/largest, +z/near:x,y,z) or top, bottom, front, back, left, right (or use faces)").opt(),
            p("color", Kind::Text, "A colour name, #rrggbb, r,g,b or none"),
            BODY,
            p("faces", Kind::Nums, "Ids of several faces (instead of face)").opt().word("faces").items(1, 2000),
        ],
        true,
        "",
    ),
    c(
        "visible",
        "set_visible",
        "Hide or show a body (it stays in the document, is not drawn and is not exported to the picture). Hide the helper bodies of cuts, show them again later.",
        &[p("state", Kind::Enum(&["show", "hide"]), "show or hide"), BODY, BODIES],
        true,
        "",
    ),
    c(
        "camera",
        "camera",
        "Move the camera of the live window (it does nothing without one). Say where the observer stands with `view` (a standard view) or `from` (+x, -x, +y, -y, +z, -z: the side of the model where the observer stands, looking at it), then `azimuth` and `elevation` (degrees) turn that view: azimuth turns the observer counter-clockwise seen from above, elevation lifts it. Without `view` or `from`, azimuth and elevation are the place of the observer: azimuth 0 is on the -y side (the front), 90 on the +x side, elevation 0 is level with the model. `focus` = the number of a body to look at closely (it keeps the direction). The move is animated, and `snapshot_view` waits for it to end. A manual camera call switches camera_mode to fixed (follow and orbit would move the view away again). The reply names the direction.\n\
Where the observer stands: top = +z (above, X to the right, Y up); bottom = -z; front = -y (looking along +y, X to the right); back = +y (looking along -y, X to the left); left = -x (looking along +x, so the +x end of a model that lies along X, such as an aircraft with its nose at +x, is far away and you see it from behind, or from the front when the nose is at -x: it is NOT a side view of such a model); right = +x (looking along -x); iso = the front, a little from +x, above; overview = the whole model in the present direction. For the side of a model that lies along X use front or back (`from` -y or +y); for one that lies along Y use left or right (`from` -x or +x). Examples: {\"view\":\"front\",\"azimuth\":35,\"elevation\":20}, {\"from\":\"+x\"}, {\"azimuth\":180,\"elevation\":0}.",
        &[
            p("view", Kind::Enum(&["iso", "top", "bottom", "front", "back", "left", "right", "overview"]), "A standard view (where the observer stands: see the description)").opt(),
            p("from", Kind::Enum(&["+x", "-x", "+y", "-y", "+z", "-z"]), "The side of the model where the observer stands").opt(),
            p("azimuth", Kind::Num, "With a view: turn it about Z; without: the place of the observer (0 = on the -y side, 90 = +x)").unit("degrees").opt().word("azimuth").range(-360.0, 360.0),
            p("elevation", Kind::Num, "With a view: lift it; without: the height of the observer above the model's level (0 = level)").unit("degrees").opt().word("elevation").range(-89.0, 89.0),
            p("focus", Kind::Int, "Number of a body to zoom on").opt().word("focus").range(1.0, 100000.0),
        ],
        false,
        "",
    ),
    c(
        "camera-mode",
        "camera_mode",
        "How the live camera behaves between your commands: `follow` (it moves to what you just changed and then back to the whole model), `orbit` (it slowly circles the model) or `fixed` (it stays where it is). The user's mouse always wins.",
        &[p("mode", Kind::Enum(&["follow", "orbit", "fixed"]), "follow, orbit or fixed")],
        false,
        "",
    ),
    c(
        "caption",
        "set_caption",
        "Show a caption of the current step in the corner of the live view, for example `Rear axle` or `The cut did not work: trying a smaller radius`. Use it to tell the audience what you are doing, also when you correct a mistake. An empty text clears it. Without a live window it does nothing.",
        &[p("text", Kind::Name, "The caption (up to 100 characters)")],
        false,
        "",
    ),
    c(
        "pace",
        "set_pace",
        "The shortest time between two steps in the live window, so that the audience can follow (0 to 5 seconds, default 1). Your calls are queued and none is lost.",
        &[p("seconds", Kind::Num, "Seconds between steps").unit("s").range(0.0, 5.0)],
        false,
        "",
    ),
    c(
        "xray",
        "set_xray",
        "Turn the X-ray view of the live window on or off (every body half transparent, to show what is inside). With `bodies` (a list of body numbers) only those bodies are half transparent and the rest stay solid: use it for a cockpit canopy, a propeller or the housing of a motor. `off` without `bodies` also takes away the X-ray of single bodies. `transparency` (0 solid .. 1 invisible, 0.8 by default) sets how clear the X-rayed bodies are for the whole window: use 0.9 for a propeller or a canopy inside which you want to see, 0.5 for a faint hint. snapshot_view and render_view show the same X-ray as the window. Example: {\"state\":\"on\",\"bodies\":[13],\"transparency\":0.85}.",
        &[
            p("state", Kind::Enum(&["on", "off"]), "on or off"),
            p("bodies", Kind::Nums, "Numbers of the bodies that are half transparent (the X-ray of single bodies)").opt().word("bodies").items(1, 500),
            p("transparency", Kind::Num, "How clear the X-ray is: 0 solid, 1 invisible (default 0.8)").opt().word("transparency").range(0.0, 0.95),
        ],
        false,
        "",
    ),
    c(
        "section",
        "set_section",
        "Cut the picture of the live window with a plane (the model is not changed): `axis` x, y or z is the direction square to the plane, `position` is where along it (mm, default the middle of the model), `flip` shows the other side. The cut is coloured (orange). Use it to check an inside (a channel, a seat, a wall) without X-ray. `state` off takes it away. The section is in the live view, in snapshot_view and in render_view (also the render_view of a window without a section can ask for one with section_axis). It cuts the picture of the closed solids: the inside that shows through the cut is the colour of the cut. Example: {\"state\":\"on\",\"axis\":\"y\",\"position\":0}.",
        &[
            p("state", Kind::Enum(&["on", "off"]), "on or off"),
            p("axis", Kind::Enum(&["x", "y", "z"]), "The plane is square to this axis").opt(),
            p("position", Kind::Num, "Where along the axis the plane is").unit("mm").opt().word("position").range(COORD.0, COORD.1),
            p("flip", Kind::Flag, "Show the other side").opt().word("flip"),
        ],
        false,
        "",
    ),
    Cmd {
        name: "batch",
        tool: "batch",
        summary: "Several tool calls in ONE call: `calls` is a list of {\"tool\": name, \"args\": {...}} carried out in order. In the live window the view is drawn again once, after the last one (a series of single calls draws it after each), and the whole batch is one step of Undo. When a step fails nothing of the batch is kept: the model is as it was before it, and the answer says which step failed and why. Use it for a series that belongs together (a sketch, its shapes and the pull; twenty holes; a body and its name and colour). Not inside a batch: batch, job_status, job_cancel, queue_status, and `background`.",
        params: &[],
        changes: true,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "queue-status",
        tool: "queue_status",
        summary: "What the server is doing now: the call that runs (its tool and for how long) and the calls that wait behind it, in order, each with how long it has waited. Answered at once, also while a long call runs. A call that the client cancels while it waits is taken out of the queue and never carried out.",
        params: &[],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "job-status",
        tool: "job_status",
        summary: "The state of the job that was started in the background (a tool called with `background` true): how long it has been running and how far it is (for `analyze`: the mesh and the round of the check of the settling), and when it is done its answer, as if the tool had been called without `background`. Answers `no job` when none runs.",
        params: &[],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "job-cancel",
        tool: "job_cancel",
        summary: "Stops the job that runs in the background (the model stays as it was before the job started; the answer of the job is `cancelled`).",
        params: &[],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "analyze",
        tool: "analyze",
        summary: "Strength analysis of one body (a prototype, D95 to D98, docs/SIMULATION.md): linear elasticity on a mesh of tetrahedra with ten nodes, one material, ideal connections: an ESTIMATE. Give the `material` (a name of the table: steel S235, aluminium 6061-T6, PLA, PETG ...), what is held (`fix`: faces by a selector, `-z@0`, `#5`, or `-x/largest`, several separated by `;`, each with the directions that are held, `-x x y`, default all), and the load (`force`: `<face> fx fy fz` in newtons spread over the face, several separated by `;`; `pressure`: `<face> MPa`). \
Answers with the largest stress (von Mises) and movement and where they are, the smallest safety factor (yield strength / largest stress), the check of the forces, **and whether the result is settled**: the body is solved on up to three meshes (elements of `size` mm, 1.5 times smaller, and again) until the largest stress that can be believed changes by less than 5 % and the movement by less than 3 % (the stress at the end of a support or at a sharp inner edge grows without limit as the elements get smaller and is left out: the answer says so), else it says NOT SETTLED: then do not trust the stress, make `size` smaller, round the corner, or read the safety away from the peak. A picture of the stress map on the deformed part comes with the answer. \
`print` (the direction of printing and the strength across the layers as a part of the strength along them, for example \"z 0.5\") adds a second safety factor for a printed part; a printed part is an estimate that a real print may not reach: test one. Use it in a loop: analyze, change the model (a rib, a thicker wall, a round), analyze again, until the safety factor is enough (2 or more for a part that carries a load). Example: {\"material\":\"aluminium 6061-T6\",\"fix\":\"-z@0\",\"force\":\"+x@2.5 200 0 0\"}.",
        params: &[
            BODY,
            p("material", Kind::Name, "A material of the table (steel S235, aluminium 6061-T6, PLA, ...) or custom E=3500 nu=0.36 yield=50 density=1.24e-9. With no material, no fix and no force or pressure the setup saved in the document by the panel Analysis of the window is used").opt(),
            p("fix", Kind::Name, "The faces that are held: selectors (#N, -z@0, -x/largest) with optional directions, separated by ;. Several faces in one item: `faces:3,5,9-12` (the numbers) or `like:<selector>` (that face and all the faces of the same kind and lie: the same plane normal, the same axis and radius) or `connected:<selector>` (that face and all the faces that join it smoothly, up to the sharp edges: a wing of many strips)").opt(),
            p("force", Kind::Name, "<face> fx fy fz in newtons, or <face> normal in|out N (square to the faces: ONE direction, the mean of their normals weighted by the areas), or <face> angles azimuth elevation N (degrees), several separated by ;. On several faces (`faces:3,5,9-12` or `like:<selector>` instead of the face) it is ONE force, the TOTAL, shared among the faces by their areas; `each` after fz makes it act in full on every face. A force on a point or a straight edge: `point x y z fx fy fz [width w]` or `edge x1 y1 z1 x2 y2 z2 fx fy fz [width w]` (w: the width of the contact in mm; without it the force is spread over the elements next to the place and the place is left out of the stress that is believed, and the answer says so)").opt(),
            p("pressure", Kind::Name, "<face> MPa (presses on the face), several separated by ;. `faces:3,5,9-12` or `like:<selector>` for several faces").opt(),
            p("same_side", Kind::Flag, "For `connected:` selectors: true (default) takes only the faces that face the same side as the first one (the normal turns away by less than 90 degrees: the upper surface of a wing, not the lower one); false takes the faces on both sides").opt(),
            p("force_unit", Kind::Name, "The unit of the numbers of `force` and `span`: N (default), kN or MN. The file and the answer keep newtons: 12 kN is the same as 12000 N").opt(),
            p("pressure_unit", Kind::Name, "The unit of the numbers of `pressure`: MPa (default), kPa or Pa").opt(),
            p("span", Kind::Name, "The TOTAL force of a wing or a beam along the span, several separated by ;: `<face> axis y elliptic fx fy fz`. The shape: `uniform`, `linear <tip/root>` (the intensity at the tip over the one at the root), `elliptic`, or `table <pos:value,pos:value,...>` (the position along the axis in mm and the relative intensity, joined by straight lines). The faces are those of the skin that carries the load (`faces:3,5,9-12` or `like:<selector>` for many); the force is shared among strips across the span by the shape and inside a strip by the area, and its sum is exactly the total").opt(),
            p("gauges", Kind::Name, "Virtual strain gauges, several separated by ;: `x y z` or `x y z dx dy dz` (the direction in which the strain is read). The answer gives the strain in microstrain along the direction, the stress and the movement at the point (the readings of a real gauge glued there)").opt(),
            p("size", Kind::Num, "Size of the elements (default a twentieth of the longest side)").unit("mm").opt().range(0.05, 1.0e4),
            p("print", Kind::Name, "A printed part: the direction of printing (x, y, z) and the strength across the layers as a part of the strength along them, for example z 0.5").opt(),
            p("quick", Kind::Flag, "Solve once, without the check of settling").opt(),
            p("anyway", Kind::Flag, "Calculate the first mesh even when it does not fit in the free memory (the estimate with 15 % added and 1 GB left to the system), as long as it is below the physical memory of the machine; the machine may slow down much or the system may end the program. Only when an answer said that the calculation was not started for the memory and offers it").opt(),
            p("check_seconds", Kind::Num, "The time that the check of the settling may take, in seconds (default: five times what the first mesh took, at least 120)").unit("s").opt().range(1.0, 100000.0),
            p("image", Kind::Flag, "Return the picture of the stress map (default true; send false to skip it)").opt(),
            p("export", Kind::Path, "Also write the whole field of the result as a file under the root directory: name.csv (a row for every node: its place, its movement, the six components of the stress, the von Mises stress) or name.vtk (an unstructured grid of the quadratic tetrahedra with the same at the nodes and the estimate of the error at the elements), for a spreadsheet or a program that draws fields").opt(),
            p("report", Kind::Path, "Also write the report of the result as a file under the root directory: a PDF on A4 pages (name.pdf), or Markdown with its pictures next to it (name.md). The head with the file, the date and the version, the warning, two pictures of the stress map with its scale, the setup, the summary, the table of the meshes, the places that are left out and the strain gauges, in the language of the program. The answer names the files in a line that starts with `REPORT:`").opt(),
        ],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "render",
        tool: "render_view",
        summary: "Draw the model to a PNG picture and return it as an image. Works without a window or a graphics card. \
View: iso, top, bottom, front, back, left, right (the observer stands on +z, -z, -y, +y, -x, +x, and iso is the front from a little +x, above), or `from` (+x, -x, +y, -y, +z, -z: the side where the observer stands), or custom with azimuth and elevation (0 = on the -y side). azimuth and elevation also turn a named view or `from`. The camera frames the whole model. The section and the X-ray of the live window are in the picture (or ask for them: section_axis, section_position, section_flip, xray). \
Optionally highlight faces and edges (orange) and label them with their ids (F12 = face 12, E5 = edge 5), which helps to check what a later operation will refer to. Sketch lines are drawn yellow, 3D lines violet.",
        params: &[
            p("view", Kind::Enum(&["iso", "top", "bottom", "front", "back", "left", "right", "custom"]), "Direction of view (default iso)").opt(),
            p("from", Kind::Enum(&["+x", "-x", "+y", "-y", "+z", "-z"]), "The side of the model where the observer stands (instead of view)").opt(),
            p("section_axis", Kind::Enum(&["x", "y", "z"]), "Cut the picture with a plane square to this axis").opt(),
            p("section_position", Kind::Num, "Where along that axis the plane is (default the middle of the model)").unit("mm").opt().range(COORD.0, COORD.1),
            p("section_flip", Kind::Flag, "Show the other side of the section").opt(),
            p("xray", Kind::Flag, "Draw every body half transparent").opt(),
            p("azimuth", Kind::Num, "Custom view: turn about Z (0 = looking from -Y, positive turns the camera to the right); with a view or from: turns that view")
                .unit("degrees")
                .opt()
                .range(-360.0, 360.0),
            p("elevation", Kind::Num, "Custom view: height of the camera above the XY plane")
                .unit("degrees")
                .opt()
                .range(-89.0, 89.0),
            p("width", Kind::Int, "Picture width in pixels (default 800)").opt().range(64.0, 2048.0),
            p("height", Kind::Int, "Picture height in pixels (default 600)").opt().range(64.0, 2048.0),
            p("highlight_faces", Kind::Nums, "Face ids to highlight and label").opt().items(1, 200),
            p("highlight_edges", Kind::Nums, "Edge ids to highlight and label").opt().items(1, 200),
            p("body", Kind::Int, "Number of the body the highlighted ids belong to (default 1)").opt().range(1.0, 100000.0),
            p("result", Kind::Flag, "Draw the map of the stress of the last `analyze` on the deformed part, with its scale, its numbers and the marks of the smallest safety and of the singular places, instead of the model (works without a window)").opt(),
            p("path", Kind::Path, "Also save the PNG here (under the root directory)").opt(),
        ],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
    Cmd {
        name: "snapshot",
        tool: "snapshot_view",
        summary: "Return a picture of the live window as the audience sees it now (the present camera, colours, X-ray), to check your work. Without a live window it draws the model like render_view in the isometric view.",
        params: &[
            p("width", Kind::Int, "Picture width in pixels (default 960)").opt().range(64.0, 2048.0),
            p("height", Kind::Int, "Picture height in pixels (default 540)").opt().range(64.0, 2048.0),
        ],
        changes: false,
        files: false,
        exec: Exec::Special,
        example: "",
    },
];

pub fn find_by_name(name: &str) -> Option<&'static Cmd> {
    COMMANDS.iter().find(|c| c.name == name)
}

pub fn find_by_tool(tool: &str) -> Option<&'static Cmd> {
    COMMANDS.iter().find(|c| c.tool == tool)
}

fn kind_schema(p: &Param) -> Value {
    let mut o = Map::new();
    let mut desc = p.doc.to_string();
    if !p.unit.is_empty() {
        desc.push_str(&format!(" [{}]", p.unit));
    }
    match p.kind {
        Kind::Num => {
            o.insert("type".into(), json!("number"));
        }
        Kind::Int => {
            o.insert("type".into(), json!("integer"));
        }
        Kind::Text | Kind::Name | Kind::Path | Kind::Words => {
            o.insert("type".into(), json!("string"));
        }
        Kind::Flag => {
            o.insert("type".into(), json!("boolean"));
        }
        Kind::Enum(values) => {
            o.insert("type".into(), json!("string"));
            o.insert("enum".into(), json!(values));
        }
        Kind::Pairs => {
            o.insert("type".into(), json!("array"));
            o.insert(
                "items".into(),
                json!({"type": "object", "properties": {"body": {"type": "integer", "minimum": 1}, "name": {"type": "string"}},
                       "required": ["body", "name"], "additionalProperties": false}),
            );
            o.insert("minItems".into(), json!(1));
            o.insert("maxItems".into(), json!(500));
        }
        Kind::Sections => {
            o.insert("type".into(), json!("array"));
            o.insert(
                "items".into(),
                json!({"type": "object",
                       "properties": {
                           "at": {"type": "number", "description": "Where the section lies along the axis (mm)"},
                           "points": {"type": "array", "items": {"type": "number"}, "minItems": 6, "maxItems": 2000, "description": "x y for each point, in the coordinates of the plane of the section (axis x: x is Y and y is Z; axis y: x is X and y is Z; axis z: x is X and y is Y)"},
                           "closed": {"type": "boolean", "description": "The curve joins its last point to the first (default true unless close_to_axis)"},
                           "close_to_axis": {"type": "boolean", "description": "An open curve closed by a straight line between its ends, which lie on the plane of symmetry"}},
                       "required": ["at", "points"], "additionalProperties": false}),
            );
            o.insert("minItems".into(), json!(2));
            o.insert("maxItems".into(), json!(200));
        }
        Kind::Nums => {
            o.insert("type".into(), json!("array"));
            o.insert("items".into(), json!({"type": "number"}));
            if let Some((lo, hi)) = p.items {
                o.insert("minItems".into(), json!(lo));
                o.insert("maxItems".into(), json!(hi));
            }
        }
    }
    if let Some((lo, hi)) = p.range {
        if matches!(p.kind, Kind::Num | Kind::Int) {
            o.insert("minimum".into(), json!(lo));
            o.insert("maximum".into(), json!(hi));
        }
    }
    o.insert("description".into(), json!(desc));
    Value::Object(o)
}

/// The JSON schema of the arguments of a tool.
pub fn input_schema(cmd: &Cmd) -> Value {
    let mut props = Map::new();
    let mut required = Vec::new();
    for p in cmd.params {
        props.insert(p.name.into(), kind_schema(p));
        if p.required {
            required.push(p.name);
        }
    }
    // every tool can run as a job in the background (the answer is at once, `job_status` gives the progress and the result); the tools of the jobs themselves cannot
    if cmd.name == "batch" {
        props.insert(
            "calls".into(),
            json!({"type": "array", "minItems": 1, "maxItems": 500, "description": "The calls, carried out in order", "items": {"type": "object", "properties": {"tool": {"type": "string", "description": "The name of the tool"}, "args": {"type": "object", "description": "Its arguments"}}, "required": ["tool"]}}),
        );
        required.push("calls");
    }
    if !matches!(cmd.name, "job-status" | "job-cancel" | "queue-status" | "batch") {
        props.insert(
            "background".into(),
            json!({"type": "boolean", "description": "Run it as a job in the background: the answer comes at once, call job_status to see how far it is and to get the result (job_cancel stops it). Use it for what takes minutes (analyze, combine_bodies of many bodies, check_collisions, big imports). No other tool is carried out while a job runs."}),
        );
    }
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

/// A short usage line of the script syntax, for the documentation and for error messages.
pub fn usage(cmd: &Cmd) -> String {
    let mut s = cmd.name.to_string();
    for p in cmd.params {
        let body = match p.kind {
            Kind::Flag => p.word.unwrap_or(p.name).to_string(),
            Kind::Nums | Kind::Pairs | Kind::Sections => format!(
                "{}<{}...>",
                p.word.map(|w| format!("{w} ")).unwrap_or_default(),
                p.name
            ),
            _ => format!(
                "{}<{}>",
                p.word.map(|w| format!("{w} ")).unwrap_or_default(),
                p.name
            ),
        };
        if p.required {
            s.push_str(&format!(" {body}"));
        } else {
            s.push_str(&format!(" [{body}]"));
        }
    }
    s
}

pub(crate) fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn arg_num(v: &Value, name: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("'{name}' must be a number"))
}

/// Checks the arguments against the row and writes them as a script line. `resolve` turns a path into the checked path.
pub fn to_line(
    cmd: &Cmd,
    args: &Value,
    resolve: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Result<String, String> {
    let empty = Map::new();
    let obj = match args {
        Value::Null => &empty,
        Value::Object(o) => o,
        _ => return Err("the arguments must be an object".into()),
    };
    for k in obj.keys() {
        if !cmd.params.iter().any(|p| p.name == k) {
            let names: Vec<&str> = cmd.params.iter().map(|p| p.name).collect();
            return Err(format!(
                "unknown argument '{k}' for {}; the arguments are: {}",
                cmd.tool,
                names.join(", ")
            ));
        }
    }
    let mut words: Vec<String> = vec![cmd.name.to_string()];
    for p in cmd.params {
        let Some(v) = obj.get(p.name).filter(|v| !v.is_null()) else {
            if p.required {
                return Err(format!("the argument '{}' is missing ({})", p.name, p.doc));
            }
            continue;
        };
        let range_check = |x: f64| -> Result<(), String> {
            if let Some((lo, hi)) = p.range {
                if x < lo || x > hi {
                    return Err(format!(
                        "'{}' = {} is outside the allowed range {} to {}{}",
                        p.name,
                        fmt_num(x),
                        fmt_num(lo),
                        fmt_num(hi),
                        if p.unit.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", p.unit)
                        }
                    ));
                }
            }
            Ok(())
        };
        match p.kind {
            Kind::Num => {
                let x = arg_num(v, p.name)?;
                range_check(x)?;
                words.extend(p.word.map(String::from));
                words.push(fmt_num(x));
            }
            Kind::Int => {
                let x = v
                    .as_u64()
                    .or_else(|| {
                        v.as_f64()
                            .filter(|f| f.fract() == 0.0 && *f >= 0.0)
                            .map(|f| f as u64)
                    })
                    .ok_or_else(|| format!("'{}' must be a whole number", p.name))?;
                range_check(x as f64)?;
                words.extend(p.word.map(String::from));
                words.push(x.to_string());
            }
            Kind::Flag => {
                if v.as_bool()
                    .ok_or_else(|| format!("'{}' must be true or false", p.name))?
                {
                    words.push(p.word.unwrap_or(p.name).to_string());
                }
            }
            Kind::Name => {
                let s = v.as_str().ok_or_else(|| format!("'{}' must be a text", p.name))?;
                if s.trim().is_empty()
                    || s.chars().count() > 100
                    || s.chars().any(|c| c.is_control() || c == '"')
                {
                    return Err(format!(
                        "'{}' must be a text of 1 to 100 characters without quotes",
                        p.name
                    ));
                }
                words.extend(p.word.map(String::from));
                words.push(format!("\"{s}\""));
            }
            Kind::Text => {
                let s = v.as_str().ok_or_else(|| format!("'{}' must be a text", p.name))?;
                check_word(s, p.name)?;
                words.extend(p.word.map(String::from));
                words.push(s.to_string());
            }
            Kind::Enum(values) => {
                let s = v.as_str().ok_or_else(|| format!("'{}' must be a text", p.name))?;
                if !values.contains(&s) {
                    return Err(format!("'{}' must be one of: {}", p.name, values.join(", ")));
                }
                words.extend(p.word.map(String::from));
                words.push(s.to_string());
            }
            Kind::Path => {
                let s = v.as_str().ok_or_else(|| format!("'{}' must be a text", p.name))?;
                let resolved = resolve(s)?;
                words.extend(p.word.map(String::from));
                words.push(format!("\"{resolved}\""));
            }
            Kind::Words => {
                let s = v.as_str().ok_or_else(|| format!("'{}' must be a text", p.name))?;
                if s.chars().any(|c| c.is_control() || c == '"' || c == '#') {
                    return Err(format!("'{}' contains characters that are not allowed", p.name));
                }
                words.extend(p.word.map(String::from));
                words.push(s.to_string());
            }
            Kind::Pairs => {
                let arr = v
                    .as_array()
                    .ok_or_else(|| format!("'{}' must be a list of {{body, name}}", p.name))?;
                if arr.is_empty() || arr.len() > 500 {
                    return Err(format!("'{}' needs 1 to 500 items", p.name));
                }
                words.extend(p.word.map(String::from));
                for x in arr {
                    let n = x
                        .get("body")
                        .and_then(Value::as_u64)
                        .ok_or_else(|| format!("every item of '{}' needs a whole number 'body'", p.name))?;
                    let name = x
                        .get("name")
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("every item of '{}' needs a text 'name'", p.name))?;
                    if name.trim().is_empty()
                        || name.chars().count() > 100
                        || name.chars().any(|c| c.is_control() || c == '"')
                    {
                        return Err(format!(
                            "a name in '{}' must be a text of 1 to 100 characters without quotes",
                            p.name
                        ));
                    }
                    words.push(n.to_string());
                    words.push(format!("\"{name}\""));
                }
            }
            Kind::Sections => {
                let arr = v
                    .as_array()
                    .ok_or_else(|| format!("'{}' must be a list of {{at, points}}", p.name))?;
                if arr.len() < 2 || arr.len() > 200 {
                    return Err(format!("'{}' needs 2 to 200 sections", p.name));
                }
                words.extend(p.word.map(String::from));
                for (i, x) in arr.iter().enumerate() {
                    let at = x
                        .get("at")
                        .and_then(Value::as_f64)
                        .filter(|a| a.is_finite() && a.abs() <= 1.0e6)
                        .ok_or_else(|| {
                            format!("section {} needs a number 'at' (its place along the axis)", i + 1)
                        })?;
                    let pts = x.get("points").and_then(Value::as_array).ok_or_else(|| {
                        format!("section {} needs a list 'points' (x y for every point)", i + 1)
                    })?;
                    if pts.len() < 6 || pts.len() % 2 != 0 || pts.len() > 2000 {
                        return Err(format!("section {}: 'points' needs x y for at least three points (an even number of numbers, at most 1000 points)", i + 1));
                    }
                    let flag = |k: &str| x.get(k).and_then(Value::as_bool);
                    let mode = match (flag("closed"), flag("close_to_axis")) {
                        (Some(true), Some(true)) => {
                            return Err(format!(
                                "section {}: closed and close_to_axis cannot both be true",
                                i + 1
                            ))
                        }
                        (_, Some(true)) => "chord",
                        (Some(false), _) => "open",
                        _ => "closed",
                    };
                    words.push("section".into());
                    words.push(format!("{at}"));
                    words.push(mode.into());
                    words.push(pts.len().to_string());
                    for n in pts {
                        let f = n
                            .as_f64()
                            .filter(|f| f.is_finite() && f.abs() <= 1.0e6)
                            .ok_or_else(|| format!("section {}: a point is not a number", i + 1))?;
                        words.push(format!("{f}"));
                    }
                }
            }
            Kind::Nums => {
                // a single number stands for a list of one (so that `cut: 2` of the time before the lists still works)
                let single;
                let arr: &Vec<Value> = match v {
                    Value::Array(a) => a,
                    Value::Number(_) => {
                        single = vec![v.clone()];
                        &single
                    }
                    _ => return Err(format!("'{}' must be a list of numbers", p.name)),
                };
                if let Some((lo, hi)) = p.items {
                    if arr.len() < lo || arr.len() > hi {
                        return Err(format!(
                            "'{}' needs {} to {} numbers, got {}",
                            p.name,
                            lo,
                            hi,
                            arr.len()
                        ));
                    }
                }
                words.extend(p.word.map(String::from));
                for x in arr {
                    let n = arg_num(x, p.name)?;
                    if n.abs() > 1.0e6 {
                        return Err(format!("'{}' has a value outside +-1000000", p.name));
                    }
                    words.push(fmt_num(n));
                }
            }
        }
    }
    Ok(words.join(" "))
}

fn check_word(s: &str, name: &str) -> Result<(), String> {
    if s.is_empty()
        || s.len() > 64
        || s.chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '#' && !s.starts_with('#'))
    {
        return Err(format!("'{name}' is not a valid word"));
    }
    Ok(())
}

/// The script commands the runner handles besides the rows of the table (kept for the old scenario scripts).
pub const SCRIPT_ONLY: &[&str] = &["curves", "features", "edit-feature", "info"];

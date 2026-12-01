#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An electronics box with a lid, built through the live MCP with the same calls that an AI agent makes (mcpclient.py next to this file): inside 70 x 50 x 30 mm, walls of 2 mm, the four
vertical edges rounded R4, four posts with holes for M3 screws, a USB-C opening and a hole for a light in the front wall, a lid of 3 mm with a collar that fits inside the box with a clearance of 0.2 mm,
a honeycomb of ventilation holes and the engraved words MAKER BOX in the lid, four screws. Dark grey, orange and white. At the end the lid hangs above the box. Three mistakes are made on
purpose and corrected, so that the replay of the build shows them: a round that is too big, a wall that is too thick, and a region of a sketch that was used already. Usage, with the window open and
the Live MCP on (or started by the first call):

    python3 examples/live/maker_box.py /path/to/rolidium /path/to/models-folder [pace-seconds]

The model is saved as maker-box.rolidium in the folder, with the history of the build (open it and press "Replay the build"). All the geometry is general: no make or model of a product is meant."""
import json, math, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mcpclient import Mcp

binary, root = sys.argv[1], sys.argv[2]
pace = float(sys.argv[3]) if len(sys.argv) > 3 else 0.6
shots = os.environ.get("SHOTS")
a = Mcp(binary, root, live=os.environ.get("LIVE", "1") != "0")


def say(text):
    a.ok("set_caption", text=text)


def snap(name):
    """A picture for the check of the model (only when SHOTS is set): from the isometric view of the whole model, then the camera goes back to following."""
    if shots:
        a.ok("camera_mode", mode="fixed")
        a.ok("camera", view="iso")
        a.ok("camera", view="overview")
        time.sleep(1.3)
        _, _, png = a.call("snapshot_view", width=1280, height=720)
        if png:
            open(os.path.join(shots, name + ".png"), "wb").write(png)
        a.ok("camera_mode", mode="follow")


_QUIET = {"describe_model", "set_caption", "set_pace", "camera", "camera_mode", "snapshot_view", "save_document", "set_xray", "list_regions", "list_links"}
_cache = [None, None]


def bodies():
    """The bodies of the document (describe_model, asked again only after a call that changed something)."""
    changes = sum(1 for t in a.log if t[0] not in _QUIET and not t[3])
    if _cache[0] != changes:
        _cache[1] = json.loads(a.ok("describe_model"))["bodies"]
        _cache[0] = changes
    return _cache[1]


def n(name, last=False):
    found = [b["number"] for b in bodies() if b["name"] == name]
    if not found:
        raise RuntimeError(f"no body named {name}: {[b['name'] for b in bodies()]}")
    return found[-1] if last else found[0]


def body(name):
    return [b for b in bodies() if b["name"] == name][0]


def color(name, c):
    a.ok("set_color", color=c, body=n(name))


def vertical_edges(b):
    """The edges of a body that run along Z."""
    return [
        e["id"]
        for e in b["edges"]
        if e["kind"] == "line" and abs(e["start"][0] - e["end"][0]) < 1e-6 and abs(e["start"][1] - e["end"][1]) < 1e-6
    ]


a.ok("set_pace", seconds=pace)
a.ok("camera_mode", mode="follow")
W, D, H = 74, 54, 32          # outside of the box: 70 x 50 inside, floor and walls of 2 mm
POSTS = [(8, 8), (66, 8), (8, 46), (66, 46)]
LID_Z = 32                    # the lid sits on the box; at the end it is lifted

# ---- 1. the box
say("The box: 74 x 54 x 32 mm outside, so 70 x 50 inside with walls of 2 mm")
a.ok("add_box", x=W, y=D, z=H, name="Box")
color("Box", "#3b3f46")
say("Round the four vertical edges with R 30")
text, err, _ = a.call("round_edges", size=30, edges=vertical_edges(body("Box")), body=n("Box"))
assert err, "a round bigger than half of the box must fail"
say("30 mm is more than half of the box is wide: R 4")
a.ok("round_edges", size=4, edges=vertical_edges(body("Box")), body=n("Box"))
snap("01-box")
say("Hollow it out: walls of 20 mm, open at the top")
text, err, _ = a.call("shell_body", thickness=20, open="z+")
assert err, "a wall of 20 mm does not fit in a box 54 mm wide"
say("20 mm is too thick (the program says how much fits): walls of 2 mm")
a.ok("shell_body", thickness=2, open="z+")
snap("02-shell")

# ---- 2. posts and holes for M3 screws: a grid of four, added to the box; a grid of four holes
say("Four posts for M3 screws: a cylinder and a grid of 2 x 2 added to the box")
a.ok("add_cylinder", radius=3.5, height=30, at=[POSTS[0][0], POSTS[0][1], 1], name="Post")
a.ok("linear_pattern", count=2, spacing=66 - 8, dx=1, dy=0, dz=0, second="2 38 0 1 0", add=n("Box"), **{"from": [n("Post")]})
say("A hole of 2.6 mm in each post, 12 mm deep from the top, for a self-tapping M3 screw")
a.ok("add_cylinder", radius=1.3, height=13, at=[POSTS[0][0], POSTS[0][1], 20], name="M3 hole")
a.ok("linear_pattern", count=2, spacing=58, dx=1, dy=0, dz=0, second="2 38 0 1 0", cut=n("Box"), **{"from": [n("M3 hole")]})
snap("03-posts")

# ---- 3. the front wall: a USB-C opening and two holes for lights, from one sketch of three shapes
say("A sketch on the front wall: the USB-C opening 9 x 3.2 mm and two round holes of 3 mm for lights")
a.ok("start_sketch", on="xz")
a.ok("sketch_rectangle", x1=15.5, y1=9.4, x2=24.5, y2=12.6)
a.ok("sketch_circle", cx=52, cy=11, diameter=3)
a.ok("sketch_circle", cx=60, cy=11, diameter=3)
a.ok("list_regions")
say("Cut the USB-C opening through the wall (region 0)")
a.ok("pull_region", region=0, distance=3, mode="cut")
say("The second light is region 2: its label did not change when region 0 was used")
a.ok("pull_region", region=2, distance=3, mode="cut")
say("Region 0 again, for the first light? It was used already")
text, err, _ = a.call("pull_region", region=0, distance=3, mode="cut")
assert err and "There is no region 0" in text and "region 1:" in text, "the label of a used region is gone, and the answer lists the regions there are"
say("The answer lists the regions that are left: the first light is region 1")
a.ok("pull_region", region=1, distance=3, mode="cut")
snap("04-front")

# ---- 4. the lid: a plate of 3 mm, the same corners, a collar that fits inside
say("The lid: a plate of 74 x 54 x 3 mm on top of the box, rounded like the box")
a.ok("add_box", x=W, y=D, z=3, name="Lid")
a.ok("move_body", dx=0, dy=0, dz=LID_Z, body=n("Lid"))
a.ok("round_edges", size=4, edges=vertical_edges(body("Lid")), body=n("Lid"))
color("Lid", "orange")
say("The collar: 69.6 x 49.6 mm (0.2 mm clearance all round), a ring of 1.6 mm, 3 mm deep")
a.ok("add_box", x=69.6, y=49.6, z=3, name="Collar")
a.ok("move_body", dx=2.2, dy=2.2, dz=LID_Z - 3, body=n("Collar"))
a.ok("round_edges", size=1.8, edges=vertical_edges(body("Collar")), body=n("Collar"))
a.ok("add_box", x=66.4, y=46.4, z=3, name="Collar hollow")
a.ok("move_body", dx=3.8, dy=3.8, dz=LID_Z - 3, body=n("Collar hollow"))
a.ok("round_edges", size=1.0, edges=vertical_edges(body("Collar hollow")), body=n("Collar hollow"))
a.ok("combine_bodies", op="cut", target=n("Collar"), tools=[n("Collar hollow")])
a.ok("combine_bodies", op="merge", target=n("Lid"), tools=[n("Collar")])
snap("05-lid")

# ---- 5. holes for the screws, the honeycomb, the words
say("Four holes of 3.4 mm for the screws above the posts: a cylinder, a grid of 2 x 2, cut from the lid")
a.ok("add_cylinder", radius=1.7, height=6, at=[POSTS[0][0], POSTS[0][1], LID_Z - 1], name="Screw hole")
a.ok("linear_pattern", count=2, spacing=58, dx=1, dy=0, dz=0, second="2 38 0 1 0", cut=n("Lid"), **{"from": [n("Screw hole")]})
say("Ventilation: a hexagon of 7 mm in a sketch on the lid")
HX, HY, R = 46.0, 17.0, 3.5
a.ok("start_sketch", on="xy", offset=LID_Z - 1)
pts = [(HX + R * math.cos(math.radians(60 * i)), HY + R * math.sin(math.radians(60 * i))) for i in range(7)]
for (x1, y1), (x2, y2) in zip(pts[:-1], pts[1:]):
    a.ok("sketch_line", x1=round(x1, 4), y1=round(y1, 4), x2=round(x2, 4), y2=round(y2, 4))
a.ok("pull_region", region=0, distance=5, mode="new", name="Vent A")
say("Honeycomb: the hexagon in a grid of 2 x 3 and a second grid shifted by half a step")
PX, PY = 13.1, 7.56
a.ok("linear_pattern", count=2, spacing=PX, dx=1, dy=0, dz=0, second=f"3 {PY} 0 1 0", cut=n("Lid"), **{"from": [n("Vent A")]})
a.ok("move_body", dx=PX / 2, dy=PY / 2, dz=0, copy=True, body=n("Vent A"))
a.ok("rename_body", name="Vent B", body=len(bodies()))
a.ok("linear_pattern", count=2, spacing=PX, dx=1, dy=0, dz=0, second=f"3 {PY} 0 1 0", cut=n("Lid"), **{"from": [n("Vent B")]})
snap("06-vents")
say("The words MAKER BOX, engraved 0.8 mm deep into the top of the lid")
a.ok("add_text", text="MAKER BOX", at=[6, 25, LID_Z + 3], normal=[0, 0, 1], height=4, depth=0.8, engrave=True, font="sans", bold=True, **{"from": [n("Lid")]})
snap("07-text")

# ---- 6. white letters, four white screws
say("The letters white: the bottom of each cut-in letter")
floor_z = LID_Z + 3 - 0.8
found = json.loads(a.ok("select_geometry", kind="face", normal="+z", limit=200, body=n("Lid")))
faces = found["faces"] if isinstance(found, dict) and "faces" in found else found
letters = [f for f in faces if abs(f["center"][2] - floor_z) < 1e-3]
assert letters, f"no letter faces found: {str(found)[:300]}"
for f in letters:
    a.ok("set_face_color", face=f"#{f['id']}", color="white", body=n("Lid"))
say("Four screws M3 x 10: a shank and a head, joined, and a grid of 2 x 2 above the lid")
a.ok("add_cylinder", radius=1.4, height=10, at=[POSTS[0][0], POSTS[0][1], LID_Z + 3 + 6], name="Screw")
a.ok("add_cylinder", radius=2.8, height=2, at=[POSTS[0][0], POSTS[0][1], LID_Z + 3 + 16], name="Screw head")
a.ok("combine_bodies", op="merge", target=n("Screw"), tools=[n("Screw head")])
color("Screw", "white")
a.ok("linear_pattern", count=2, spacing=58, dx=1, dy=0, dz=0, second="2 38 0 1 0", **{"from": [n("Screw")]})
snap("08-assembled")

# ---- 7. the lid is lifted off the box
say("The lid goes up 40 mm, the screws with it: the box is open")
a.ok("move_body", dx=0, dy=0, dz=40, body=n("Lid"))
a.ok("move_body", dx=0, dy=0, dz=40, body=n("Screw"))
a.ok("camera", view="iso")
say("The box with its lid lifted: the camera circles it")
a.ok("camera_mode", mode="orbit")
snap("09-done")
print("bodies:", len(bodies()), [b["name"] for b in bodies()])
print(a.ok("save_document", path="maker-box.rolidium"))
a.close()

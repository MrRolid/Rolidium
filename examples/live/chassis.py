#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The chassis of a small model car, built through the live MCP with the same calls that an AI agent makes (mcpclient.py next to this file): a ladder frame, axles, trailing arms,
coil springs from a helix, shock absorbers, hubs, rims and tyres. Three mistakes are made on purpose and corrected, so that the replay of the build shows them: the cross members of a
pattern are combined by hand (the program says to unlink the pattern), the tyres are rounded with a radius that is too big, and a spring is swept with a region that does not exist. Usage, with the window open and the Live MCP on (or started by
the first call):

    python3 examples/live/chassis.py /path/to/rolidium /path/to/models-folder [pace-seconds]

The model is saved as chassis.rolidium in the folder, with the history of the build (open it and press "Replay the build").
All the geometry is general: a ladder frame, round parts and a spring; no make or model of a vehicle is meant."""
import json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mcpclient import Mcp, stats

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


def n(name, last=False):
    """The number of the (first, or last) body with this name, from what the answers of the calls told (no describe_model: the description of a spring takes a second)."""
    return a.number(name, last)


def named(*prefixes):
    """The numbers of the bodies whose name begins with one of the words (a mirror image is called 'Hub mirror')."""
    return sorted(num for num, name in a.bodies_named().items() if name.startswith(prefixes))


def color(name, c, last=False):
    a.ok("set_color", color=c, body=n(name, last))


a.ok("set_pace", seconds=pace)
a.ok("camera_mode", mode="follow")
WB, TRACK, ZC = 260, 190, 40          # wheelbase, track, height of the axles
FX = 50                                # x of the front axle; the rear axle is WB behind it
RAIL_Y, RAIL_Z = 70, 62                # the rails: y = +-70, z from 62 to 82

# ---- 1. the frame
say("Ladder frame: two rails")
a.ok("add_box", x=360, y=12, z=20, name="Rail")
a.ok("move_body", dx=0, dy=-RAIL_Y - 6, dz=RAIL_Z, body=n("Rail"))
a.ok("mirror_body", plane="y", keep=True, **{"from": [n("Rail")]})
snap("01-rails")
say("Three cross members between the rails")
a.ok("add_box", x=12, y=2 * RAIL_Y - 4, z=14, name="Cross member")
a.ok("move_body", dx=8, dy=-(RAIL_Y - 2), dz=RAIL_Z + 3, body=n("Cross member"))
a.ok("linear_pattern", count=3, spacing=166, dx=1, dy=0, dz=0, **{"from": [n("Cross member")]})
# a mistake that the program explains: the cross members came from a pattern, a link, and a body of a link cannot be edited by hand
say("Join the cross members and the rails into one frame")
text, err, _ = a.call("combine_bodies", op="merge", target=1, tools=[3, 4, 5])
assert err and "link" in text, "a body made by a pattern is not combined by hand"
say("The cross members belong to the pattern: unlink it, they stay as they are")
a.ok("unlink", link=1)
a.ok("combine_bodies", op="merge", target=1, tools=[3, 4, 5])
a.ok("combine_bodies", op="merge", target=1, tools=[2])
a.ok("rename_body", name="Frame", body=1)
color("Frame", "orange")
snap("02-frame")

# ---- 2. axles
say("Front and rear axles, steel rods of 12 mm")
for nm, x in (("Front axle", FX), ("Rear axle", FX + WB)):
    a.ok("add_cylinder", radius=6, height=TRACK, at=[x, -TRACK / 2, ZC], axis="y", name=nm)
a.ok("set_color", color="steel", bodies=[n("Front axle"), n("Rear axle")])
snap("03-axles")

# ---- 3. trailing arms: an arm and the post that carries it to the frame, joined
say("A trailing arm with its post: two boxes, joined")
a.ok("add_box", x=90, y=10, z=8, name="Arm")
a.ok("move_body", dx=FX, dy=RAIL_Y - 5, dz=ZC - 4, body=n("Arm"))
a.ok("add_box", x=10, y=10, z=RAIL_Z - ZC, name="Post")
a.ok("move_body", dx=FX + 80, dy=RAIL_Y - 5, dz=ZC + 4, body=n("Post"))
a.ok("combine_bodies", op="merge", target=n("Arm"), tools=[n("Post")])
a.ok("rename_body", name="Trailing arm", body=n("Arm"))
color("Trailing arm", "darksteel")
say("The arm is cut by the frame and by the axle: no two bodies may share volume")
a.ok("combine_bodies", op="cut", target=n("Trailing arm"), tools=[n("Frame")], keep=True)
a.ok("combine_bodies", op="cut", target=n("Trailing arm"), tools=[n("Front axle")], keep=True)
say("The other side by mirror, the rear axle by a pattern")
a.ok("mirror_body", plane="y", keep=True, **{"from": [n("Trailing arm")]})
arms = named("Trailing arm")
a.ok("linear_pattern", count=2, spacing=WB, dx=1, dy=0, dz=0, **{"from": arms})
snap("04-arms")

# ---- 4. springs and shock absorbers
say("A coil spring: a helix and a round wire swept along it")
a.ok("add_helix", radius=14, pitch=9, turns=6)
a.ok("start_sketch", on="xz")
a.ok("sketch_circle", cx=14, cy=0, diameter=3)
# a mistake: the region of the profile is number 0, the agent says 1
text, err, _ = a.call("sweep_along_path", region=1, curve=1, mode="new", name="Spring")
assert err, "a region that is not there must fail"
say("The wire is region 0 of the sketch: sweeping again")
a.ok("sweep_along_path", region=0, curve=1, mode="new", name="Spring")
color("Spring", "yellow")
a.ok("move_body", dx=FX, dy=-40, dz=ZC + 7.5, body=n("Spring"))
say("A shock absorber inside the spring")
a.ok("add_cylinder", radius=5, height=30, at=[FX, -40, ZC + 6], axis="z", name="Shock absorber")
a.ok("add_cylinder", radius=2.5, height=34, at=[FX, -40, ZC + 36], axis="z", name="Shock rod")
color("Shock absorber", "grey")
color("Shock rod", "lightgrey")
say("The same at the other three wheels: mirror, then copies moved back by the wheelbase")
parts = [n("Spring"), n("Shock absorber"), n("Shock rod")]
a.ok("mirror_body", plane="y", keep=True, **{"from": parts})
# a pattern of a spring would be a link that checks the pieces against each other; plain copies of the six parts, moved back by the wheelbase, are what is needed
a.ok("move_body", dx=WB, dy=0, dz=0, copy=True, bodies=named("Spring", "Shock absorber", "Shock rod"))
snap("05-springs")

# ---- 5. wheels
say("Hub, rim and tyre of the left front wheel")
WY = TRACK / 2
a.ok("add_cylinder", radius=12, height=44, at=[FX, WY - 14, ZC], axis="y", name="Hub")
color("Hub", "darksteel")
a.ok("add_cylinder", radius=28, height=34, at=[FX, WY - 12, ZC], axis="y", name="Rim")
color("Rim", "lightgrey")
a.ok("add_cylinder", radius=40, height=30, at=[FX, WY - 10, ZC], axis="y", name="Tyre")
color("Tyre", "rubber")
tyre = json.loads(a.ok("describe_model", body=n("Tyre")))["bodies"][0]
circle_edges = [e["id"] for e in tyre["edges"] if e["kind"] == "circle"]
say("Round the edges of the tyre with a radius of 20 mm")
text, err, _ = a.call("round_edges", size=20, edges=circle_edges, body=n("Tyre"))
assert err, "a round bigger than half the width of the tyre must fail"
say("20 mm is more than half the tyre is wide: 8 mm it is")
a.ok("round_edges", size=8, edges=circle_edges, body=n("Tyre"))
say("The tyre is cut by the rim, the rim by the hub, the hub by the axle: no overlap")
a.ok("combine_bodies", op="cut", target=n("Tyre"), tools=[n("Rim")], keep=True)
a.ok("combine_bodies", op="cut", target=n("Rim"), tools=[n("Hub")], keep=True)
a.ok("combine_bodies", op="cut", target=n("Hub"), tools=[n("Front axle")], keep=True)
snap("06-wheel")
say("The other three wheels: mirror to the other side, then a pattern along the car")
wheel = [n("Hub"), n("Rim"), n("Tyre")]
a.ok("mirror_body", plane="y", keep=True, **{"from": wheel})
all_wheel = named("Hub", "Rim", "Tyre")
a.ok("linear_pattern", count=2, spacing=WB, dx=1, dy=0, dz=0, **{"from": all_wheel})
snap("07-wheels")

left = json.loads(a.ok("check_collisions"))
names = {b["number"]: b["name"] for b in json.loads(a.ok("describe_model"))["bodies"]}
assert left["overlapping"] == 0, "no two bodies of the model share volume: " + str([(names[p["a"]], names[p["b"]], p.get("overlap_mm3")) for p in left["pairs"] if p["kind"] == "overlap"])
say("The chassis is done: the camera circles it")
a.ok("camera_mode", mode="orbit")
snap("08-done")
print("bodies:", len(a.bodies_named()))
print(a.ok("save_document", path="chassis.rolidium"))
print("STATS", json.dumps(stats(a)))
a.close()

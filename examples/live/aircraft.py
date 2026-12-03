#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A part of a model aircraft, built through the live MCP with the same calls that an AI agent makes (mcpclient.py next to this file): a wing (a symmetric aerofoil pulled along the span)
with a spar and ribs, and an engine nacelle with a three-bladed propeller. Two mistakes are made on purpose and corrected, so that the replay of the build shows them: the wall of the
shell of the wing is too thick (the program says what the largest wall is), and a row of ribs goes the wrong way and is taken back with Undo. Usage, with the window open and the Live MCP on:

    python3 examples/live/aircraft.py /path/to/rolidium /path/to/models-folder [pace-seconds]

The model is saved as aircraft.rolidium in the folder, with the history of the build. All the geometry is general (a symmetric aerofoil NACA 0012 by its formula); no make or model of an
aircraft is meant."""
import json, math, os, re, sys, time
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
    """The number of the body with this name, from what the answers of the calls told (no describe_model)."""
    return a.number(name, last)


def color(name, c, last=False):
    a.ok("set_color", color=c, body=n(name, last))


a.ok("set_pace", seconds=pace)
a.ok("camera_mode", mode="follow")
CHORD, SPAN, T = 160.0, 300.0, 0.12


def airfoil(k=10, scale=1.0):
    """The outline of a symmetric aerofoil (NACA 00xx) as two sides: the upper side from the leading edge to the trailing edge, and the lower side from the leading edge to the trailing edge."""
    xs = [0.5 * (1 - math.cos(math.pi * i / k)) for i in range(k + 1)]
    yt = lambda x: 5 * T * (0.2969 * math.sqrt(x) - 0.1260 * x - 0.3516 * x ** 2 + 0.2843 * x ** 3 - 0.1036 * x ** 4)
    up = [(round(x * CHORD * scale, 3), round(yt(x) * CHORD * scale, 3)) for x in xs]
    # the trailing edge is closed with a straight line of 3 mm (a sharper edge would not leave room for a wall)
    up[-1] = (round(CHORD * scale, 3), 1.5)
    lo = [(x, -y) for (x, y) in up]
    return up, lo


def largest_in(text):
    return re.findall(r"about ([0-9]+\.?[0-9]*) mm", text)


def draw_airfoil(offset, scale=1.0, shift=0.0):
    """Three calls: the upper side and the lower side, each a smooth curve from the leading edge (it leaves straight up, and straight down) to the trailing edge, and the line that closes the edge.
    A rib is drawn a little smaller than the skin (`scale`): a face that lies exactly on the face of another body is a boolean that fails."""
    up, lo = airfoil(scale=scale)
    up = [(round(x + shift, 3), y) for x, y in up]
    lo = [(round(x + shift, 3), y) for x, y in lo]
    flat = lambda pts: [c for p in pts for c in p]
    slope = lambda pts: [pts[-1][0] - pts[-2][0], pts[-1][1] - pts[-2][1]]
    a.ok("start_sketch", on="xz", offset=offset)
    a.ok("sketch_spline", points=flat(up), start_tangent=[0, 1], end_tangent=slope(up))
    a.ok("sketch_spline", points=flat(lo), start_tangent=[0, -1], end_tangent=slope(lo))
    a.ok("sketch_line", x1=up[-1][0], y1=1.5, x2=up[-1][0], y2=-1.5)


# ---- the wing
say("The wing: a symmetric aerofoil, 160 mm chord, 12 % thick")
draw_airfoil(0)
a.ok("pull_region", region=0, distance=SPAN, mode="new", name="Wing skin")
color("Wing skin", "white")
snap("01-wing")
bb = json.loads(a.ok("describe_model", body=n("Wing skin"), limit=1))["bodies"][0]["bbox"]
y0, y1 = bb["min"][1], bb["max"][1]
print("wing y from", y0, "to", y1)

# ---- the wing skin becomes a shell
say("The skin of the wing is hollow: a shell with 20 mm walls")
text, err, _ = a.call("shell_body", thickness=20, open="y+ y-", **{"from": [n("Wing skin")]})
assert err and largest_in(text), "a wall of 20 mm cannot be made in a wing 19 mm thick, and the program says what fits"
largest = [float(x) for x in re.findall(r"about ([0-9]+\.?[0-9]*) mm", text)]
wall = round(0.5 * largest[0], 1) if largest else 1.0
say(f"The program says {largest[0] if largest else 'a thinner wall'} mm is the most that fits: the skin gets {wall} mm")
a.ok("shell_body", thickness=wall, open="y+ y-", **{"from": [n("Wing skin")]})
snap("05-shell")

# ---- the spar
say("The main spar: a steel rod through the wing at a quarter of the chord")
a.ok("add_cylinder", radius=4.5, height=SPAN - 12, at=[CHORD * 0.27, y0 + 6, 0], axis="y", name="Main spar")
color("Main spar", "steel")
snap("02-spar")

# ---- ribs: the same aerofoil, 3 mm thick, in a row along the span
say("A rib: the same aerofoil a little smaller, 3 mm thick")
draw_airfoil(-(y0 + 12), scale=0.85, shift=10.0)
a.ok("pull_region", region=0, distance=3, mode="new", name="Rib")
color("Rib", "orange")
say("The spar goes through the rib: the rib gets its hole (no two bodies may share volume)")
a.ok("combine_bodies", op="cut", target=n("Rib"), tools=[n("Main spar")], keep=True)
say("Six ribs in a row along the span")
a.ok("linear_pattern", count=6, spacing=(SPAN - 24) / 5, dx=1, dy=0, dz=0, **{"from": [n("Rib")]})
snap("03-ribs-wrong")
say("That row goes along the chord, not along the span: Undo")
a.ok("undo")
say("Along the span, the Y direction")
a.ok("linear_pattern", count=6, spacing=(SPAN - 24) / 5, dx=0, dy=1, dz=0, **{"from": [n("Rib")]})
snap("04-ribs")

# ---- the nacelle
say("The nacelle: a profile of a streamlined body, revolved about the X axis")
profile = [(0, 0), (4, 6), (14, 10.5), (40, 13.5), (90, 14), (125, 12), (145, 6), (150, 0)]
a.ok("start_sketch", on="xy")
a.ok("sketch_spline", points=[c for p in profile for c in p], start_tangent=[0, 1], end_tangent=[0, -1])
a.ok("sketch_line", x1=150, y1=0, x2=0, y2=0)
a.ok("revolve_region", region=0, axis="x", angle=360, name="Nacelle")
a.ok("move_body", dx=-122, dy=y0 + 85, dz=-3, body=n("Nacelle"))
color("Nacelle", "red")
a.ok("combine_bodies", op="cut", target=n("Nacelle"), tools=[n("Wing skin")], keep=True)
# the tail of the nacelle inside the hollow wing is left as a piece of its own (a cut that splits a body makes a new body of the piece): it is not wanted
for num, name in sorted(a.bodies_named().items()):
    if name.startswith("Body "):
        a.ok("delete_item", what="body", number=num)
snap("06-nacelle")

# ---- the propeller
say("The spinner and three blades")
NX, NY, NZ = -122, y0 + 85, -3
a.ok("add_cone", radius1=0, radius2=9, height=18, at=[NX - 18, NY, NZ], axis="x", name="Spinner")
color("Spinner", "darksteel")
a.ok("add_box", x=3, y=10, z=56, name="Blade")
a.ok("move_body", dx=NX - 12, dy=NY - 5, dz=NZ + 6, body=n("Blade"))
color("Blade", "black")
a.ok("circular_pattern", count=3, angle="full", ax=1, ay=0, az=0, through=[NX - 12, NY, NZ], **{"from": [n("Blade")]})
snap("07-propeller")

left = json.loads(a.ok("check_collisions"))
names = {b["number"]: b["name"] for b in json.loads(a.ok("describe_model"))["bodies"]}
assert left["overlapping"] == 0, "no two bodies of the model share volume: " + str([(names[p["a"]], names[p["b"]], p.get("overlap_mm3")) for p in left["pairs"] if p["kind"] == "overlap"])
say("The part is done: X-ray shows the spar and the ribs inside the wing")
a.ok("set_xray", state="on")
a.ok("camera_mode", mode="orbit")
snap("08-done")
print(a.ok("save_document", path="aircraft.rolidium"))
print("STATS", json.dumps(stats(a)))
a.close()

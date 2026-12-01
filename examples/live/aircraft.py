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


_QUIET = {"describe_model", "set_caption", "set_pace", "camera", "camera_mode", "snapshot_view", "save_document", "set_xray"}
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


def color(name, c, last=False):
    a.ok("set_color", color=c, body=n(name, last))


a.ok("set_pace", seconds=pace)
a.ok("camera_mode", mode="follow")
CHORD, SPAN, T = 160.0, 300.0, 0.12


def airfoil(k=14):
    """The outline of a symmetric aerofoil (NACA 00xx): the upper side from the leading edge to the trailing edge, then the lower side back."""
    xs = [0.5 * (1 - math.cos(math.pi * i / k)) for i in range(k + 1)]
    yt = lambda x: 5 * T * (0.2969 * math.sqrt(x) - 0.1260 * x - 0.3516 * x ** 2 + 0.2843 * x ** 3 - 0.1036 * x ** 4)
    up = [(x * CHORD, yt(x) * CHORD) for x in xs]
    # the trailing edge is closed with a straight line of 3 mm (a sharper edge would not leave room for a wall), the lower side comes back
    up[-1] = (CHORD, 1.5)
    lo = [(x * CHORD, -yt(x) * CHORD) for x in reversed(xs)]
    lo[0] = (CHORD, -1.5)
    return up + lo


def largest_in(text):
    return re.findall(r"about ([0-9]+\.?[0-9]*) mm", text)


def draw_airfoil(offset):
    pts = airfoil()
    a.ok("start_sketch", on="xz", offset=offset)
    for (x1, y1), (x2, y2) in zip(pts, pts[1:] + pts[:1]):
        if abs(x1 - x2) + abs(y1 - y2) > 1e-6:
            a.ok("sketch_line", x1=round(x1, 3), y1=round(y1, 3), x2=round(x2, 3), y2=round(y2, 3))


# ---- the wing
say("The wing: a symmetric aerofoil, 160 mm chord, 12 % thick")
draw_airfoil(0)
a.ok("pull_region", region=0, distance=SPAN, mode="new", name="Wing skin")
color("Wing skin", "white")
snap("01-wing")
bb = bodies()[0]["bbox"]
y0, y1 = bb["min"][1], bb["max"][1]
print("wing y from", y0, "to", y1)

# ---- the spar
say("The main spar: a steel rod through the wing at a quarter of the chord")
a.ok("add_cylinder", radius=4.5, height=SPAN - 12, at=[CHORD * 0.27, y0 + 6, 0], axis="y", name="Main spar")
color("Main spar", "steel")
snap("02-spar")

# ---- ribs: the same aerofoil, 3 mm thick, in a row along the span
say("A rib: the same aerofoil, 3 mm thick")
draw_airfoil(-(y0 + 8))
a.ok("pull_region", region=0, distance=3, mode="new", name="Rib")
color("Rib", "orange")
say("Six ribs in a row along the span")
a.ok("linear_pattern", count=6, spacing=(SPAN - 24) / 5, dx=1, dy=0, dz=0, **{"from": [n("Rib")]})
snap("03-ribs-wrong")
say("That row goes along the chord, not along the span: Undo")
a.ok("undo")
say("Along the span, the Y direction")
a.ok("linear_pattern", count=6, spacing=(SPAN - 24) / 5, dx=0, dy=1, dz=0, **{"from": [n("Rib")]})
snap("04-ribs")

# ---- the wing skin becomes a shell
say("The skin of the wing is hollow: a shell with 20 mm walls")
text, err, _ = a.call("shell_body", thickness=20, open="y+ y-", **{"from": [n("Wing skin")]})
assert err and largest_in(text), "a wall of 20 mm cannot be made in a wing 19 mm thick, and the program says what fits"
largest = [float(x) for x in re.findall(r"about ([0-9]+\.?[0-9]*) mm", text)]
wall = round(0.8 * largest[0], 1) if largest else 1.0
say(f"The program says {largest[0] if largest else 'a thinner wall'} mm is the most that fits: the skin gets {wall} mm")
a.ok("shell_body", thickness=wall, open="y+ y-", **{"from": [n("Wing skin")]})
snap("05-shell")

# ---- the nacelle
say("The nacelle: a profile of a streamlined body, revolved about the X axis")
profile = [(0, 0), (4, 6), (14, 10.5), (40, 13.5), (90, 14), (125, 12), (145, 6), (150, 0)]
a.ok("start_sketch", on="xy")
for (x1, y1), (x2, y2) in zip(profile, profile[1:] + profile[:1]):
    a.ok("sketch_line", x1=x1, y1=y1, x2=x2, y2=y2)
a.ok("revolve_region", region=0, axis="x", angle=360)
nac = bodies()[-1]["number"]
a.ok("rename_body", name="Nacelle", body=nac)
a.ok("move_body", dx=-122, dy=y0 + 85, dz=-3, body=n("Nacelle"))
color("Nacelle", "red")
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

say("The part is done: X-ray shows the spar and the ribs inside the wing")
a.ok("set_xray", state="on")
a.ok("camera_mode", mode="orbit")
snap("08-done")
print(a.ok("save_document", path="aircraft.rolidium"))
a.close()

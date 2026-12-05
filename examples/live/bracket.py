#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An L-bracket that the agent strengthens until the analysis says it is strong enough, through the live MCP with the same calls that an AI agent makes (mcpclient.py next to this file):
a plate with a wall, held by the bottom of the plate and loaded sideways on the wall; `analyze` gives the stress, the movement, the smallest safety factor and whether the result is settled; the agent
adds a rib (a gusset of a triangle, pulled to its thickness) that is thicker each time, and calls `analyze` again, until the safety factor is 2 or more. With the window open the map of the von Mises stress is on the body in the view after every `analyze` (the scale, the mark of the smallest safety, the yellow marks of the singular places). Usage, with the window open and the Live MCP on
(or started by the first call; `LIVE=0` runs it without a window):

    python3 examples/live/bracket.py /path/to/rolidium /path/to/models-folder [pace-seconds]

The model is saved as bracket.rolidium in the folder, with the history of the build. The analysis is an estimate (a prototype, docs/SIMULATION.md). All the geometry is general: a bracket."""
import json, os, re, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mcpclient import Mcp, stats

binary, root = sys.argv[1], sys.argv[2]
pace = float(sys.argv[3]) if len(sys.argv) > 3 else 0.6
shots = os.environ.get("SHOTS")
a = Mcp(binary, root, live=os.environ.get("LIVE", "1") != "0")


def say(text):
    a.ok("set_caption", text=text)


def n(name, last=False):
    return a.number(name, last)


def safety(text):
    m = re.search(r"Smallest safety factor[^:]*: ([0-9.]+)", text)
    return float(m.group(1)) if m else 0.0


a.ok("set_pace", seconds=pace)
a.ok("camera_mode", mode="follow")
W, D, T, H = 60.0, 40.0, 4.0, 40.0   # the plate 60 x 40 x 4, the wall 4 mm thick and 40 mm high

say("The bracket: a plate of 60 x 40 mm and a wall of 40 mm, both 4 mm thick")
a.ok("add_box", x=W, y=D, z=T, name="Bracket")
a.ok("add_box", x=T, y=D, z=H + T, name="Wall")
a.ok("combine_bodies", op="merge", target=n("Bracket"), tools=[n("Wall")])
a.ok("set_color", color="aluminium", body=n("Bracket"))

SETUP = dict(material="aluminium 6061-T6", fix="-z@0", force=f"+x@{T} -1200 0 0", size=3)
rib = 0.0
for attempt in range(5):
    say(f"Analysis: 1200 N sideways on the wall, held by the bottom of the plate (rib {rib:g} mm)")
    text, err, png = a.call("analyze", **SETUP)
    if err:
        raise RuntimeError(text)
    s = safety(text)
    settled = "SETTLED" in text and "NOT SETTLED" not in text
    peak = re.search(r"Largest von Mises stress: ([0-9.]+) MPa", text)
    print(f"rib {rib:g} mm: safety factor {s}, peak stress {peak.group(1) if peak else '?'} MPa, settled: {settled}", flush=True)
    if shots and png:
        open(os.path.join(shots, f"bracket-{attempt}.png"), "wb").write(png)
    if os.environ.get("LIVE", "1") != "0":
        # the map of the stress is on the body in the view (with its scale and the marks): the audience has time to read it; the picture of the view is saved too
        time.sleep(max(pace, 2.0))
        if shots:
            snap, serr, spng = a.call("snapshot_view")
            if spng and not serr:
                open(os.path.join(shots, f"bracket-view-{attempt}.png"), "wb").write(spng)
    if s >= 2.0:
        break
    rib += 4.0
    say(f"The safety factor is {s:g}, not enough: a rib of {rib:g} mm between the plate and the wall")
    # a triangle in the plane XZ (sketch x is X, sketch y is Z): from the corner of the plate and the wall up the wall and out along the plate
    a.ok("start_sketch", on="xz", offset=-(D / 2 - rib / 2))
    a.ok("sketch_line", x1=T, y1=T, x2=T, y2=H * 0.8, )
    a.ok("sketch_line", x1=T, y1=H * 0.8, x2=W * 0.8, y2=T)
    a.ok("sketch_line", x1=W * 0.8, y1=T, x2=T, y2=T)
    a.ok("pull_region", region=0, distance=rib, mode="new", name=f"Rib {rib:g}")
    a.ok("combine_bodies", op="merge", target=n("Bracket"), tools=[n(f"Rib {rib:g}")])
say(f"Strong enough: the safety factor is {s:g} with a rib of {rib:g} mm")
print(a.ok("save_document", path="bracket.rolidium"))
print("STATS", json.dumps(stats(a)))
a.close()

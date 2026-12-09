#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The sketch plane in the view: a half transparent surface a little larger than the bodies it cuts, its cut through the bodies drawn in a strong colour, an arrow that drags the
plane with the live distance (also below its base: a negative number), the field Offset takes a negative number, and the drawing snaps to the points of the cut."""
# FIXTURE: box 100 60 20; cylinder 8 40 at 75 30 0
# POINTS: top=30,30,20;quad=83,30,20;void=230,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the bodies are shown", 60)
for name in ("axis_label_X+", "axis_label_Y+", "axis_label_Z+"):
    check(name in p["widgets"], f"the axis has its name {name}: {[w for w in p['widgets'] if w.startswith('axis_label')]}")
shot("01-the-names-of-the-axes")

click(*screen(p, "top"))
key("k")
p = settle(1.0)
check(p["extra"]["sketch_plane"] is not None and close(p["extra"]["sketch_plane"]["origin"][2], 20, 0.001), f"a sketch on the top face: {p['extra']['sketch_plane']}")
ps = wait_for(lambda q: q["plane_section"]["exact"] > 0, "the exact cut of the plane", 20)["plane_section"]
check(ps["segments"] > 0 and ps["quad"] is not None, f"the plane cuts the cylinder: {ps}")
quad = ps["quad"]
xs = [c[0] for c in quad]
check(67 - 10 < min(xs) < 67 and 83 < max(xs) < 83 + 10, f"the surface of the plane is a little larger than the cut of the cylinder: {quad}")
shot("02-the-plane-the-cut-and-the-arrow")

# the drawing snaps to a point of the cut (the quadrant of the circle of the cylinder)
key("l")
settle(0.3)
x, y = screen(p, "quad")
move(x + 3, y + 2)
p = settle(0.5)
s = p["extra"]["snap"]
pl = p["extra"]["sketch_plane"]
if s:
    w = [pl["origin"][k] + pl["x_dir"][k] * s["x"] + pl["y_dir"][k] * s["y"] for k in range(3)]
else:
    w = None
check(w is not None and close(w[0], 83, 0.01) and close(w[1], 30, 0.01), f"the pointer snaps to the cut of the cylinder: {s} -> {w}")
key("Escape")
p = settle(0.3)
check(p["extra"]["sketch_plane"] is not None, "Esc ended the line, the sketch stays")

# Move sketch plane: the view turns, the arrow drags the plane below its base, the distance is live and negative
click(*screen(p, "tb_sketch_plane"))
p = settle(1.5)
check("plane_arrow" in p["widgets"], "the arrow of the plane is shown")
x, y = screen(p, "plane_arrow")
release = drag(x, y, x, y + 70)
time.sleep(0.5)
q = probe()
z_live = q["extra"]["sketch_plane"]["origin"][2]
check(z_live < 20 - 1, f"the plane follows the arrow while it is dragged: {q['extra']['sketch_plane']['origin']}")
check(q["plane_section"]["segments"] > 0, f"the cut is drawn live: {q['plane_section']}")
shot("03-the-plane-is-dragged")
release()
p = settle(0.8)
z = p["extra"]["sketch_plane"]["origin"][2]
check(z < 20 - 1 and abs(z - round(z)) < 0.01, f"the plane stays where the drag left it (on the grid): {z}")
p = wait_for(lambda q: q["plane_section"]["exact"] >= 5, "the exact cut of the box and of the cylinder", 20)
xs = [c[0] for c in p["plane_section"]["quad"]]
check(-30 < min(xs) < 0 and 100 < max(xs) < 130, f"the surface now takes in the box too: {p['plane_section']['quad']}")
shot("04-the-cut-through-both-bodies")

# the field Offset takes a negative number
x, y = screen(p, "sketch_offset")
click(x, y)
settle(0.2)
key("a", ctrl=True)
type_text("-5")
key("Return")
p = settle(0.8)
check(close(p["extra"]["sketch_plane"]["origin"][2], 15, 0.001), f"the offset -5 put the plane 5 mm below the top: {p['extra']['sketch_plane']['origin']}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The origin of a sketch plane (D175): a cylinder in the middle of the document, the tool Sketch plane (N) at a point of its round top edge, the plane square to the edge
chosen with a click. The sketch origin (and the point 0,0 of its grid) lies on the axis of the cylinder, where the origin of the document falls, not at the clicked point."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: rim=6.5,-15.706,100;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the cylinder is shown", 60)
key("n")
settle(0.3)
move(*screen(probe(), "rim"))
p = settle(0.6)
pa = p["extra"]["plane_at"]
check(pa is not None and pa["name"] == "Plane square to the edge", f"at the round edge: the plane square to the edge: {pa}")
shot("01-at-the-round-edge")
click(*screen(p, "rim"))
p = settle(0.8)
sp = p["extra"]["sketch_plane"]
check(sp is not None, "a sketch is open")
o = sp["origin"]
check(abs(o[0]) < 1e-3 and abs(o[1]) < 1e-3, f"the sketch origin (the point 0,0 of the grid) is on the axis of the cylinder: {o}")
check(math.hypot(o[0] - 6.5, o[1] + 15.706) > 10.0, f"not at the clicked point: {o}")
check(abs(sp["normal"][2]) < 1e-3, f"the plane stands upright, square to the edge: {sp}")
shot("02-the-origin-on-the-axis")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A circle drawn with the mouse at the round edge of a pin whose axis is off the grid (3.37, 7.21; radius 12.5) gets the exact centre and radius of the edge (D178:
a centre fitted to the points of the mesh was up to 0.01 mm off, and faces that nearly touch made the next pull unreliable). On the top face of the pin the centre
snaps to its axis ("center") and the radius to the edge ("edge radius") when the pointer is a little off it; Ctrl turns off the grid only, the radius still snaps.
On the base plane, 20 mm above the pin, the centre of its top edge projected from that height is the exact axis too, and the radius snaps to the edge."""
# FIXTURE: cylinder 12.5 30 at 3.37 7.21 -50 name Pin
# POINTS: top=8,10,-20;nearc=3.9,7.6,-20;rim=15.85,7.21,-20;axis_top=3.37,7.21,-20;rim0=15.85,7.21,0
from guitest import *

AX, AY, R = 3.37, 7.21, 12.5


def exact_circle(c, what):
    check(abs(c["c2"][0] - AX) < 1e-9 and abs(c["c2"][1] - AY) < 1e-9, f"{what}: the centre is exactly on the axis: {c}")
    check(abs(c["r"] - R) < 1e-9, f"{what}: the radius is exactly the radius of the edge: {c}")


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
click(*screen(p, "top"))
settle(0.4)
key("k")
settle(0.8)
key("c")
settle(0.3)
move(*screen(probe(), "nearc"))
p = settle(0.6)
sn, ex = p["extra"]["snap"], p["extra"]["snap_exact"]
check(sn is not None and sn["label"] == "center", f"near the centre the cursor snaps to it: {sn}")
check(ex is not None and abs(ex[0] - AX) < 1e-9 and abs(ex[1] - AY) < 1e-9, f"exactly on the axis: {ex}")
click(*screen(p, "nearc"))
settle(0.4)
# 0.02 mm outside the edge, Ctrl held: the grid is off, the radius of the edge still snaps
c = keycode("Control_L")
xtst.XTestFakeKeyEvent(D, c, 1, 0)
sync(0.1)
move(*screen(probe(), "rim"))
p = settle(0.6)
sn, ex = p["extra"]["snap"], p["extra"]["snap_exact"]
check(sn is not None and sn["label"] == "edge radius", f"near the edge the radius snaps to it: {sn}")
check(ex is not None and abs(math.hypot(ex[0] - AX, ex[1] - AY) - R) < 1e-9, f"the point is exactly on the edge: {ex}")
shot("01-edge-radius")
button(1, True)
button(1, False)
sync(0.2)
xtst.XTestFakeKeyEvent(D, c, 0, 0)
sync(0.1)
p = wait_for(lambda q: q["sketches"] and q["sketches"][0]["circles"], "the circle is drawn", 20)
exact_circle(p["sketches"][0]["circles"][0], "on the top face")

# the base plane, 20 mm above the pin: the edge of its top projected gives the exact axis and the radius
key("Escape")
settle(0.3)
key("k")  # leaves the sketch on the top
p = wait_for(lambda q: q["extra"]["sketch_plane"] is None, "the sketch is left", 10)
key("Escape")
settle(0.3)
key("Escape")
settle(0.3)
key("k")
settle(0.5)
key("Return")
p = settle(1.5)
sp = p["extra"]["sketch_plane"]
check(sp is not None and sp["origin"][2] == 0.0, f"a sketch on the base plane: {sp}")
key("c")
settle(0.3)
move(*screen(probe(), "axis_top"))
p = settle(0.6)
sn, ex = p["extra"]["snap"], p["extra"]["snap_exact"]
check(sn is not None and sn["label"] == "center", f"the centre of the edge 20 mm below snaps: {sn}")
check(ex is not None and abs(ex[0] - AX) < 1e-9 and abs(ex[1] - AY) < 1e-9, f"exactly on the axis also from another height: {ex}")
shot("02-centre-from-above")
click(*screen(p, "axis_top"))
settle(0.4)
move(*screen(probe(), "rim0"))
p = settle(0.6)
sn = p["extra"]["snap"]
check(sn is not None and sn["label"] == "edge radius", f"the radius of the edge of the same axis snaps: {sn}")
click(*screen(p, "rim0"))
p = wait_for(lambda q: len(q["sketches"]) == 2 and q["sketches"][1]["circles"], "the second circle is drawn", 20)
exact_circle(p["sketches"][1]["circles"][0], "on the base plane")
finish()

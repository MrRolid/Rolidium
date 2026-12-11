#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Snapping in a sketch (D175): a sketch on the top of a pin whose centre is off the grid (3.37, 7.21). The circle tool near the centre snaps to it ("center") although
it is not on the grid, and the circle has its centre exactly on the axis of the pin. A line from a point of the grid: the cursor straight below the centre and level
with the start shows both guides at once and snaps to their crossing (off the grid). Ctrl held: the point is no longer on the grid. Shots of the purple hints on the
light face and on the dark background."""
# FIXTURE: cylinder 25 30 at 3.37 7.21 0 name Pin
# POINTS: top=12,14,30;nearc=3.9,7.6,30;edge=11.5,13.1,30;s=-15,-6,30;cross=3.37,-6,30;free=8.3,-3.7,30;outside=-32,28,30;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
click(*screen(p, "top"))
settle(0.4)
key("k")
p = settle(0.8)
sp = p["extra"]["sketch_plane"]
check(sp is not None and sp["origin"] == [0.0, 0.0, 30.0] and sp["x_dir"] == [1.0, 0.0, 0.0], f"a sketch on the top, origin above the origin of the document: {sp}")
key("c")
settle(0.3)
move(*screen(probe(), "nearc"))
p = settle(0.6)
sn, ex = p["extra"]["snap"], p["extra"]["snap_exact"]
check(sn is not None and sn["label"] == "center", f"near the centre of the pin the cursor snaps to it: {sn}")
check(ex is not None and abs(ex[0] - 3.37) < 1e-6 and abs(ex[1] - 7.21) < 1e-6, f"exactly on the axis, off the grid: {ex}")
shot("01-centre-on-the-light-face")
click(*screen(p, "nearc"))
settle(0.4)
click(*screen(probe(), "edge"))
p = wait_for(lambda q: q["sketches"] and q["sketches"][0]["circles"], "the circle is drawn", 20)
c3 = p["sketches"][0]["circles"][0]["c3"]
check(abs(c3[0] - 3.37) < 1e-6 and abs(c3[1] - 7.21) < 1e-6 and abs(c3[2] - 30.0) < 1e-6, f"the circle has its centre on the axis of the pin: {c3}")

key("l")
settle(0.3)
click(*screen(probe(), "s"))
settle(0.4)
move(*screen(probe(), "cross"))
p = settle(0.6)
g, ex = p["extra"]["guides"], p["extra"]["snap_exact"]
check(g is not None and len(g) == 2, f"two guides at once (below the centre and level with the start): {g}")
check(ex is not None and abs(ex[0] - 3.37) < 1e-6 and abs(ex[1] + 6.0) < 1e-6, f"the cursor at their crossing, off the grid: {ex} ({p['extra']['snap']})")
shot("02-two-guides")

# Ctrl held: no grid (the line is stopped first: while drawing a line the point may be parallel to another one)
key("Escape")
settle(0.3)
move(*screen(probe(), "free"))
p = settle(0.5)
check(p["extra"]["snap"]["label"] == "grid", f"without Ctrl the point is on the grid: {p['extra']['snap']}")
c = keycode("Control_L")
xtst.XTestFakeKeyEvent(D, c, 1, 0)
sync(0.1)
x, y = screen(probe(), "free")
move(x + 1, y)
p = settle(0.5)
sn, ex = p["extra"]["snap"], p["extra"]["snap_exact"]
off_grid = ex is not None and min(abs(ex[0] - round(ex[0])), abs(ex[1] - round(ex[1]))) > 1e-3
check(sn is not None and sn["label"] != "grid" and off_grid, f"with Ctrl held the point is not on the grid: {sn} {ex}")
check("Ctrl" in p.get("hint", ""), f"the status line names the key: '{p.get('hint')}'")
xtst.XTestFakeKeyEvent(D, c, 0, 0)
sync(0.1)

# with Ctrl held the centre still snaps, and a click puts the centre of a circle off the grid
key("c")
settle(0.3)
xtst.XTestFakeKeyEvent(D, c, 1, 0)
sync(0.1)
move(*screen(probe(), "nearc"))
p = settle(0.5)
check(p["extra"]["snap"] and p["extra"]["snap"]["label"] == "center", f"with Ctrl held the centre of the pin still snaps: {p['extra']['snap']}")
x, y = screen(p, "free")
move(x + 1, y)
p = settle(0.5)
held = p["extra"]["snap_exact"]
button(1, True)
button(1, False)
sync(0.2)
xtst.XTestFakeKeyEvent(D, c, 0, 0)
sync(0.1)
settle(0.3)
click(*screen(probe(), "top"))
p = wait_for(lambda q: q["sketches"] and len(q["sketches"][0]["circles"]) == 2, "the second circle is drawn", 20)
c2 = p["sketches"][0]["circles"][1]["c2"]
check(held and abs(c2[0] - held[0]) < 1e-6 and abs(c2[1] - held[1]) < 1e-6, f"the circle has its centre where Ctrl put it: {c2} (shown {held})")
check(min(abs(c2[0] - round(c2[0])), abs(c2[1] - round(c2[1]))) > 1e-3, f"off the grid: {c2}")
key("Escape")
settle(0.3)
move(*screen(probe(), "outside"))
settle(0.5)
shot("03-hint-on-the-dark-background")
finish()

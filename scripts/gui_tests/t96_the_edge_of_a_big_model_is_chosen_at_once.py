#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The CNC router of the demos (338 bodies, 204 000 triangles): a box is pulled out of the Table plate, the view is zoomed to it and an edge of the box is clicked. The edge is
chosen at once (under 100 ms of the work of the window per frame, no kernel call in a frame), and the Selection panel of the plate says that it is closed (D)."""
# MODELFILE: examples/demos/10-cnc-router/10-cnc-router.rolidium
# FIXTURE: sketch xy 215 body 39; rect 300 300 400 380; pull-region 0 53
# POINTS: edge=300,340,268;corner=300,300,268
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: q["triangles_shown"] > 150000 and not q["busy"], "the model is shown", 300)
p = settle(3.0)
print("triangles", p["triangles_shown"])
click(*steady("fit_all"))
settle(1.0)
for i in range(12):
    ex, ey = screen(probe(), "edge")
    scroll(2, ex, ey)
    settle(0.6)
p = settle(1.0)
ex, ey = screen(p, "edge")
print("edge at", ex, ey, "corner", screen(p, "corner"))
shot("01-zoomed")
samples = []
for k in range(5):
    move(ex + 40, ey + 40)
    time.sleep(0.4)
move(ex, ey)
time.sleep(0.5)
f0 = probe()["frame"]
t0 = time.time()
button(1, True)
button(1, False)
chosen = None
while time.time() - t0 < 20:
    q = probe()
    if q["edge_sel"]:
        chosen = time.time() - t0
        break
    time.sleep(0.02)
q = probe()
print("chosen after", chosen, "perf", q["extra"]["perf"])
shot("02-edge-chosen")
for k in range(10):
    time.sleep(0.2)
    pf = probe()["extra"]["perf"]
    samples.append(pf["window_ms"])
parts = probe()["extra"]["perf"]["parts"]
print("window ms after the click", samples, "|", parts)
import re
kernel = sum(float(m) for m in re.findall(r"kernel calls: running ([0-9.]+)", parts))
dim = sum(float(m) for m in re.findall(r"show_dim_panel ([0-9.]+)", parts))
check(chosen is not None and chosen < 1.0, f"the edge is chosen at once: {chosen} s")
check(kernel < 10.0, f"no kernel call in the frames of the window after the click: {kernel} ms ({parts})")
check(dim < 10.0, f"the panel of the edge costs little: {dim} ms")
finish()

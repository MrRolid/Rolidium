#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""With the panel Analysis open, a click on a face of a big model marks the face at once and the program answers the next click at once (under 150 ms from the click to the mark, and the work of a frame
after it small). Measured on the bent tube of the examples (66 000 triangles); with GUI_MODELFILE it can be measured on any other model."""
# MODELFILE: examples/models/07-bent-tube.rolidium
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 300)
p = settle(2.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
# find a place of the model that is a face: a grid of clicks over the view until one marks a face
cx = cy = None
for gy in range(120, 700, 36):
    for gx in range(230, 740, 36):
        click(gx, gy)
        settle(0.3)
        if probe()["selection"]:
            cx, cy = gx, gy
            break
    if cx is not None:
        break
check(cx is not None, "a click on the model marks a face")
key("Escape")
settle(0.4)
for _ in range(3):
    scroll(2, cx, cy)
    settle(0.4)
settle(1.0)
print("click points around", cx, cy)
# a face, its connected faces and a force on them: the clicks after that are the ones that were slow
move(cx, cy)
time.sleep(0.5)
button(1, True)
button(1, False)
settle(0.8)
print("selection after the first click", probe()["selection"])
check(len(probe()["selection"]) >= 1, "the first click marks a face")
click(*screen(probe(), "analysis_connected"))
settle(1.0)
print("connected faces", len(probe()["selection"]))
check(len(probe()["selection"]) >= 1, "the connected faces are marked")
click(*screen(probe(), "analysis_force"))
settle(1.0)
print("loads", probe()["analysis"]["loads"], "selection", len(probe()["selection"]))
worst = []
for k, (dx, dy) in enumerate([(0, 0), (30, 10), (-30, 15), (15, -25), (-10, -20), (40, 30)]):
    move(cx + dx, cy + dy)
    time.sleep(0.5)
    probe()  # the longest frame since the last reading is read and reset by the probe
    time.sleep(0.2)
    probe()
    button(1, True)
    button(1, False)
    time.sleep(1.0)
    q = probe()
    pf = q["extra"]["perf"]
    print("  selection", q["selection"][:5], "edges", q["edge_sel"][:3])
    worst.append(pf["worst_frame_ms"])
    print(f"click {k}: longest frame work after the click {pf['worst_frame_ms']} ms, parts {pf['parts']}, worst kernel {pf['worst_kernel']}")
shot("01-marked")
check(max(worst) < 100.0, f"the longest frame after a click is under 100 ms: {worst}")
finish()

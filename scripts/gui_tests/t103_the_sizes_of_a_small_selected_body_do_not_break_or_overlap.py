#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The sizes of a small selected body (a screw of 8.5 x 8.5 x 28.7 mm in a model 800 mm long) are three labels that are read as they are: one line each ("28.7 mm" is not broken into
"28." "7" "mm"), the labels do not lie on each other, and they stand beside the body, not in a narrow frame on it (0.4.2, the real window)."""
# FIXTURE: box 800 400 100; box 8.5 8.5 28.7; move 400 200 100 body 2
# POINTS: screw=404,204,128
# SCREEN: 1400x900
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*steady("fit_all"))
p = settle(1.0)
key("s")
settle(0.3)
ids = [b["id"] for b in p["bodies"]]
click(*screen(p, f"body_row_{ids[1]}"))
p = settle(0.8)
shot("01-small-body-selected")
rects = {n: p["widgets"].get(f"body_dim_{n}") for n in "xyz"}
check(all(rects.values()), f"the three sizes are shown: {rects}")
dims = p["extra"]["body_dims"]
check(close(dims[2], 28.7, 0.01) and close(dims[0], 8.5, 0.01), f"the sizes are those of the screw: {dims}")

rc = p["extra"]["body_dim_rects"]
check(all(r is not None for r in rc), f"the rectangles of the labels are known: {rc}")
for n, r in zip("xyz", rc):
    # one line of text: about 20 points high, and wide enough for "28.7 mm"
    check(r[3] < 30 and r[2] > 40, f"the label {n} is one line: {r[2]:.0f} x {r[3]:.0f}")
def overlap(a, b):
    return not (a[0] + a[2] <= b[0] or b[0] + b[2] <= a[0] or a[1] + a[3] <= b[1] or b[1] + b[3] <= a[1])
for i in range(3):
    for j in range(i + 1, 3):
        check(not overlap(rc[i], rc[j]), f"the labels {'xyz'[i]} and {'xyz'[j]} do not lie on each other: {rc[i]} {rc[j]}")
finish()

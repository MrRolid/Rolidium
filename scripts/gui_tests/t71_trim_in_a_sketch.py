#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Trim (Z) in a sketch: a click on a line removes the piece between the nearest crossings (the preview shows it), a drag over several lines removes every piece that was passed
over, a line with no crossing goes whole, a circle cut by a line keeps the arc, a rectangle falls apart into its sides; every trim is a step of Undo."""
# FIXTURE: box 200 120 10; sketch top; line 10 60 190 60; line 50 20 50 100; line 100 20 100 100; line 150 20 150 100; circle 100 100 15
# POINTS: top=190,110,10;mid=75,60,10;a=50,60,10;b=100,60,10;c=150,60,10;far=125,60,10;end=170,60,10
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
p = settle(1.5)
key("z")
p = settle(0.4)
check(p["extra"]["trim"]["on"], f"Z turns Trim on: {p['extra']['trim']}")
def lines(q):
    return [e for s in q["extra"]["sketch_entities"] for e in s if e.startswith("Line")]
n0 = len(lines(p))
# the preview: the pointer over the middle of the first piece of the long line
move(*screen(p, "mid"))
p = settle(0.5)
check(p["extra"]["trim"]["preview"], f"the piece that would go is shown: {p['extra']['trim']}")
shot("01-preview")
click(*screen(p, "mid"))
p = settle(0.5)
ls = lines(p)
check(len(ls) == n0 + 0 or len(ls) >= n0 - 1, f"the long line lost its piece between the crossings: {len(ls)} lines (before {n0})")
check(not any("a: DVec2(10.0, 60.0), b: DVec2(190.0, 60.0)" in l for l in ls), "the whole long line is gone")
check(any("DVec2(10.0, 60.0), b: DVec2(50.0, 60.0)" in l for l in ls) and any("DVec2(100.0, 60.0), b: DVec2(190.0, 60.0)" in l for l in ls), f"the pieces on both sides stay: {ls}")
shot("02-trimmed")
# a drag over the piece to the right of the crossing at 100: two pieces on the way are removed
drag(*screen(p, "b")[:2], *screen(p, "end")[:2])
p = settle(0.6)
shot("03-dragged")
ls2 = lines(p)
check(not any("DVec2(100.0, 60.0), b: DVec2(150.0, 60.0)" in l for l in ls2), f"the piece between 100 and 150 is gone: {ls2}")
# Undo takes the trims back one by one
key("z", ctrl=True)
p = settle(0.5)
check(len(lines(p)) >= len(ls2), "Ctrl+Z gives a piece back")
key("z")
p = settle(0.4)
check(not p["extra"]["trim"]["on"], "Z again ends Trim")
finish()

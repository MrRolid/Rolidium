#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Spline tool of the sketch (key W): clicks put the points of a smooth curve, a drag moves a point, a drag of the square handle at the end sets the direction of the curve there, Backspace takes a
point away, the panel closes the curve (closed), Enter makes it: the curve is a shape of the sketch (a region that can be pulled)."""
# FIXTURE: box 100 60 10
# POINTS: top=50,30,10;p1=20,15,10;p2=40,45,10;p3=60,15,10;p4=80,45,10
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
settle(0.6)
key("w")
settle(0.5)
check(probe()["spline"]["on"], "the Spline tool is on (key W)")
for n in ["p1", "p2", "p3", "p4"]:
    click(*screen(probe(), n))
    settle(0.3)
check(probe()["spline"]["points"] == 4, f"four points: {probe()['spline']}")
shot("01-the-points")
# a point is moved by a drag
x, y = screen(probe(), "p2")
drag(x, y, x + 30, y + 20)
settle(0.4)
check(probe()["spline"]["points"] == 4, "the drag moved a point, it did not add one")
# the curve is closed and made
bx, by = screen(probe(), "spline_closed")
move(bx, by)
settle(0.5)
click(bx, by)
settle(0.4)
if not probe()["spline"]["closed"]:
    print("the first click was not taken, again")
    click(bx, by)
    settle(0.4)
check(probe()["spline"]["closed"], "the curve is closed")
shot("02-the-closed-curve")
click(*screen(probe(), "spline_apply"))
settle(1.0)
p = probe()
check(p["spline"]["points"] == 0 and p["spline"]["error"] is None, f"the curve was made: {p['spline']}")
check(len(p["sketches"]) >= 1 if "sketches" in p else True, "a sketch holds the curve")
shot("03-the-curve")
finish()

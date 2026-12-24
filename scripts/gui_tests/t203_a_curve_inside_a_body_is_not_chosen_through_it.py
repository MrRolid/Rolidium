#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A curve inside a body is not taken through it (R4-2): a click on the wall of a cylinder with a helix inside takes the wall, as the setup of the analysis needs. With the body
see-through (Q) the same click takes the curve; a curve beside the body is taken as before."""
# FIXTURE: cylinder 20 30; helix radius 12 pitch 10 height 25 at 0 0 2; helix radius 5 pitch 10 height 25 at 32 0 2
# POINTS: inside=0,-12,9.5;beside=32,-5,9.5
from guitest import *

time.sleep(1.0)
focus_app_window()
click(*steady("fit_all"))
settle(1.0)
names = lambda q: (q["curve_sel"], q["selection"])
x, y = steady("inside")
click(x, y)
p = settle(0.6)
print("in the body:", names(p))
check(p["selection"] and not p["curve_sel"], f"the wall is chosen, not the curve in it: {names(p)}")
shot("t203-wall")
key("Escape")
settle(0.5)
key("Escape")
settle(0.5)
key("q")
settle(0.8)
x, y = steady("inside")
click(x, y)
p = settle(0.6)
print("see-through:", names(p))
check(p["curve_sel"] is not None, f"through a body that is see-through the curve is chosen: {names(p)}")
key("Escape")
key("q")
settle(0.8)
x, y = steady("beside")
click(x, y)
p = settle(0.6)
check(p["curve_sel"] is not None, f"a curve beside the body is chosen: {names(p)}")
finish()

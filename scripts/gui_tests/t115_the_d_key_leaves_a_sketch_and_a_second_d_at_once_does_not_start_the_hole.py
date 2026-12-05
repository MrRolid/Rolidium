#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""D leaves a sketch and starts the Hole tool in the 3D view (D125): pressing D twice at once in a sketch leaves the sketch and does NOT start the Hole tool (it is the same tap twice); D pressed later does. The tooltips of the
buttons of the Hole and the Spline name the keys."""
# FIXTURE: box 100 60 10
# POINTS: top=50,30,10;hole_button=0,0,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
settle(0.8)
check(probe().get("sketching") is not None, f"a sketch is open: {probe().get('sketching')}")
key("d")
time.sleep(0.15)
key("d")
settle(0.8)
p = probe()
check(not p["hole"]["active"] and p.get("sketching") is None, f"the first D left the sketch and a second D at once does not start the Hole tool: {p['hole']}")
shot("01-left-the-sketch")
time.sleep(1.0)
key("d")
settle(0.6)
check(probe()["hole"]["active"], "D later starts the Hole tool in the 3D view")
shot("02-the-hole-tool")
finish()

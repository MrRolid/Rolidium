#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The panels of the analysis, of the Hole tool and of the Spline tool at the scale of the interface 125 % (what Windows does on many screens, D125): the widgets stay on the screen (the panel of the document column scrolls, the
panels of the tools keep to the view), nothing is cut off at the right edge."""
# FIXTURE: box 100 60 10
# POINTS: top=50,30,10;a=30,20,10;b=70,40,10
# SCALE: 1.25
# SCREEN: 1920x1080
from guitest import *

W, H = 1920, 1080
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the box is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "top"))
settle(0.6)
scroll(-12, 1060, 420)
settle(0.6)
shot("01-the-panel-analysis")
p = probe()
names = [n for n in p["widgets"] if n.startswith("analysis_")]
check(len(names) >= 8, f"the widgets of the analysis are there: {len(names)}")
bad = [n for n in names if not (10 <= screen(p, n)[0] <= W - 10)]
check(not bad, f"the widgets of the analysis are inside the screen sideways: {bad}")
# the Hole tool (nothing is marked, the floating panel of the face is not in the way)
key("Escape")
settle(0.4)
click(*steady("fit_all"))
settle(0.8)
key("d")
settle(0.8)
click(*screen(probe(), "a"))
settle(0.4)
click(*screen(probe(), "b"))
settle(0.6)
shot("02-the-hole-panel")
p = probe()
names = [n for n in p["widgets"] if n.startswith("hole_")]
check("hole_apply" in names, f"the panel of the Hole tool is there: {names}")
bad = [n for n in names if not (10 <= screen(p, n)[0] <= W - 10 and 10 <= screen(p, n)[1] <= H - 10)]
check(not bad, f"the widgets of the Hole tool are on the screen: {bad}")
key("Escape")
settle(0.5)
key("Escape")
settle(0.5)
# the Spline tool in a sketch
click(*screen(probe(), "top"))
key("k")
settle(0.8)
key("w")
settle(0.5)
for n in ["a", "b"]:
    click(*screen(probe(), n))
    settle(0.3)
shot("03-the-spline-panel")
p = probe()
names = [n for n in p["widgets"] if n.startswith("spline_")]
check("spline_apply" in names, f"the panel of the Spline tool is there: {names}")
bad = [n for n in names if not (10 <= screen(p, n)[0] <= W - 10 and 10 <= screen(p, n)[1] <= H - 10)]
check(not bad, f"the widgets of the Spline tool are on the screen: {bad}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Hole tool (key D): two clicks on the top of a box put two rings there, the panel takes a screw size (M4, counterbore, through), a click on a ring takes that hole away, Apply makes the holes in one step
(one step of Undo), and the holes are where the rings were."""
# FIXTURE: box 40 30 20
# POINTS: a=10,10,20;b=30,20,20;c=20,15,20
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the box is shown", 120)
settle(1.0)
key("d")
settle(0.6)
check(probe()["hole"]["active"], "the Hole tool is on (key D)")
click(*screen(probe(), "a"))
settle(0.5)
click(*screen(probe(), "b"))
settle(0.5)
click(*screen(probe(), "c"))
settle(0.5)
check(probe()["hole"]["points"] == 3, f"three rings: {probe()['hole']}")
click(*screen(probe(), "c"))
settle(0.5)
check(probe()["hole"]["points"] == 2, f"a click on a ring takes it away: {probe()['hole']}")
click(*screen(probe(), "hole_screw_mode"))
settle(0.3)
click(*screen(probe(), "hole_fit_2"))
settle(0.5)
shot("01-the-rings-and-the-panel")
before = len(probe()["bodies"])
click(*screen(probe(), "hole_apply"))
p = wait_for(lambda q: not q["hole"]["running"] and not q["hole"]["active"], "the holes are made", 60)
p = settle(1.0)
print("hole:", p["hole"])
check(has_hole_at(p, 10, 10) and has_hole_at(p, 30, 20), f"holes at the two places: {holes_of(p)}")
shot("02-the-holes")
key("z", ctrl=True)
settle(1.0)
p = probe()
check(not holes_of(p), f"one step of Undo takes both holes away: {holes_of(p)}")
finish()

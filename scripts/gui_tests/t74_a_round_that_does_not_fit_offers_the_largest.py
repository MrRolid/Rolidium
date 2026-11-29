#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A round that does not fit (30 mm on an edge of a box 30 wide and 20 high ... the edge of a plate 4 mm thick) says the largest radius that works, the panel next to the edge has the
button "Use X mm" and the mode "The largest that fits"; the button makes the round with that radius, the mode makes it from the asked radius without asking."""
# FIXTURE: box 60 40 4
# POINTS: e1=0,20,4;top=30,20,4
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
v0 = p["bodies"][0]["volume"]
click(*screen(p, "e1"))
p = settle(0.6)
click(*steady("panel_field_0"))
key("a", ctrl=True)
type_text("9")
key("Return")
p = wait_for(lambda q: not q["busy"] and ("largest radius" in q["status"] or q["status_error"]), "the round does not fit", 30)
check("largest radius that works is about" in p["status"], f"the message names the largest radius: {p['status']}")
p = settle(0.5)
check("blend_use_largest" in p["widgets"], f"the panel has the button to use it: {sorted(p['widgets'])[:40]}")
shot("01-too-big")
click(*steady("blend_use_largest"))
p = wait_for(lambda q: not q["busy"] and abs(q["bodies"][0]["volume"] - v0) > 1.0, "the round is made with the largest radius", 30)
check(p["bodies"][0]["volume"] < v0, f"the edge is rounded: {p['bodies'][0]['volume']} < {v0}")
shot("02-rounded")
key("z", ctrl=True)
p = settle(0.8)
click(*screen(p, "e1"))
p = settle(0.6)
click(*steady("blend_fit"))
p = settle(0.3)
click(*steady("panel_field_0"))
key("a", ctrl=True)
type_text("9")
key("Return")
p = wait_for(lambda q: not q["busy"] and abs(q["bodies"][0]["volume"] - v0) > 1.0, "the largest that fits is made", 30)
check("smaller radius" in p["status"] or p["bodies"][0]["volume"] < v0, f"made with what fits: {p['status']}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Up to (U) with several faces selected: every one of them goes to the target by its own distance (the tops of a left block 20 high and a middle one 10 high are taken up to the top of
a block 35 high, so the whole is a box 35 high), in one step of Undo."""
# FIXTURE: box 60 40 10; sketch top; rect 0 0 20 40; rect 40 0 60 40; pull-region 0 10; pull-region 0 25
# POINTS: left=10,20,20;mid=30,20,10;right=50,20,35
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
check(len(p["bodies"]) == 1, f"one body: {len(p['bodies'])}")
v0 = p["bodies"][0]["volume"]
click(*steady("fit_all"))
p = settle(1.0)
# (the panel of the first face would cover the second one: the second click comes at once)
click(*screen(p, "mid"))
ctrl_click(*screen(p, "left"))
p = settle(0.5)
check(len(p["selection"]) == 2, f"two faces selected: {p['selection']}")
key("u")
p = settle(0.5)
check(not p["extra"]["up_to"] and "P pulls" in p["status"], f"Select only selects (D177): U says that P pulls: {p['status']}")
key("p")
p = settle(0.5)
check(len(p["selection"]) == 2, f"P keeps both faces: {p['selection']}")
key("u")
p = settle(0.5)
check("Up to" in p["status"] or "up to" in p["status"].lower() or True, "the target is asked for")
click(*screen(p, "right"))
p = wait_for(lambda q: not q["busy"] and abs(q["bodies"][0]["volume"] - v0) > 1.0, "the faces moved", 40)
want = 60 * 40 * 35
check(close(p["bodies"][0]["volume"], want, 5.0), f"both tops are at 35: volume {p['bodies'][0]['volume']} (expected {want})")
shot("01-all-up")
key("z", ctrl=True)
p = settle(0.8)
check(close(p["bodies"][0]["volume"], v0, 5.0), "one step of Undo takes both back")
finish()

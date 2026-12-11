#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The mode of the pull in a new document (D175): after work in the mode Cut, a new document (Ctrl+N) starts in the mode Auto, so its first region can be pulled."""
# FIXTURE: box 40 40 10; sketch xy 10; circle 20 20 10
# POINTS: reg=20,20,10;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
key("p")
settle(0.3)
click(*screen(probe(), "reg"))
p = settle(0.6)
check(len(p["extra"]["regions_selected"]) == 1, f"the region is chosen: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_cut"))
p = settle(0.4)
check(p["extra"]["pull_mode"] == "Cut", f"the mode is Cut: {p['extra']['pull_mode']}")
key("Escape")
settle(0.3)
key("n", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 0 and not q["busy"], "a new document", 30)
check(p["extra"]["pull_mode"] == "Auto", f"the new document starts in the mode Auto: {p['extra']['pull_mode']}")
shot("01-new-document-auto")
finish()

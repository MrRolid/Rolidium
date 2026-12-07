#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A ready file of the verification cases (examples/verification, RLD-VER-001): the cantilever bar of B-05 opens with its setup (one held face, one load of 200 N, the material of the document), Calculate
runs it, and the movement of the end is the 1.2857 mm of the document (the largest movement of the result, within 2 %). The panel and the map of the stress are saved as pictures."""
# MODELFILE: examples/verification/B-05-cantilever-bar-F.rolidium
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the bar is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
a = probe()["analysis"]
check(a["fixed"] == 1 and a["loads"] == 1, f"the setup of the file is in the panel: {a['fixed']} held, {a['loads']} loads")
shot("01-the-setup-of-the-file")
for _ in range(3):
    scroll(-15, 1060, 420)
    settle(0.5)
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 300)
settle(1.5)
a = probe()["analysis"]
check(a["error"] is None and a["view_active"], f"the result is shown: {a['error']}")
check(a["movement"] is not None and abs(a["movement"] / 1.2857 - 1.0) < 0.02, f"the movement of the end is the one of the document (1.2857 mm): {a['movement']}")
shot("02-the-result")
finish()

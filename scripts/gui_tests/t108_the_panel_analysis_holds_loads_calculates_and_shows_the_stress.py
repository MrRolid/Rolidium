#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The panel Analysis of the document column: the L-bracket of the examples. The top of the plate is marked and held, the top of the wall is marked and loaded with 100 N along +X, the size of the elements is 3 mm, and
Calculate runs the analysis on its thread; the panel shows the map of the stress (a picture), the largest stress, the safety factor and whether the result is settled."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
shot("00-the-panel-opened")
click(*screen(probe(), "plate"))
settle(0.6)
click(*screen(probe(), "analysis_hold"))
settle(0.6)
p = probe()
check(p["analysis"]["fixed"] == 1, f"one face is held: {p['analysis']}")
click(*screen(p, "wall"))
settle(0.6)
click(*screen(probe(), "analysis_force"))
settle(0.6)
p = probe()
check(p["analysis"]["loads"] == 1, f"one load: {p['analysis']}")
# the size of the elements
click(*screen(p, "analysis_size"))
type_text("3")
settle(0.4)
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: q["analysis"]["running"], "the calculation starts", 20)
shot("01-calculating")
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
p = settle(1.0)
a = p["analysis"]
print("analysis:", a)
check(a["error"] is None, f"no error: {a['error']}")
check(a["has_image"], "the map of the stress is shown")
check(a["levels"] >= 2, f"two meshes at least: {a['levels']}")
check(a["peak"] is not None and 5 < a["peak"] < 200, f"the largest stress is a number of the order of tens of MPa: {a['peak']}")
check(a["movement"] is not None and 0.02 < a["movement"] < 1.0, f"the movement is a fraction of a millimetre: {a['movement']}")
check(a["settled"] in (True, False) and a["safety"] and a["safety"] > 1, f"the state of the settling and the safety factor: {a}")
shot("02-the-result")
finish()

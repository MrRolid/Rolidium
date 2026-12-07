#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The pictures of the strength analysis for the README (docs/images): the L-bracket of the examples, the top of the plate held, 100 N on the top of the wall, elements of 3 mm. The test calculates, and it
saves the window with the map of the stress, the panel with the verdict, the accuracy and the warning, and the section with the stress inside the body (target/gui-shots/*readme*)."""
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


def down():
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
click(*screen(probe(), "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
p = probe()
click(*screen(p, "analysis_size"))
type_text("3")
settle(0.4)
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
settle(1.5)
a = probe()["analysis"]
check(a["error"] is None and a["view_active"], f"the result is shown: {a['error']}")
shot("01-readme-map")
# the panel has come to the summary of the result by itself
a = probe()["analysis"]
check(a["summary_rect"] is not None and a["summary"], "the summary of the result is in the panel")
shot("02-readme-panel")
key("y")
settle(1.5)
check(probe()["analysis"]["cap"], "the section is coloured")
shot("03-readme-section")
finish()

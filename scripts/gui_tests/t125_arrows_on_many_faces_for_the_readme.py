#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The picture of the loads on many faces for the README: the L-bracket of the examples, the top of the plate held, the top and the inner face of the upright wall marked together (Ctrl+click), and one force of 100 N
along +X on them is shown by arrows (target/gui-shots/*readme*)."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;top=2.5,-20,45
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
click(*screen(probe(), "top"))
settle(0.6)
ctrl_click(300, 450)   # the inner face of the upright wall, as the view is after "fit all"
settle(0.6)
n1 = len(probe()["selection"])
check(n1 == 2, f"the top and the inner face of the wall are marked: {probe()['selection']}")
down()
click(*screen(probe(), "analysis_force"))
settle(1.0)
check(probe()["analysis"]["loads"] == 1, "one force on the faces")
shot("01-readme-arrows")
finish()

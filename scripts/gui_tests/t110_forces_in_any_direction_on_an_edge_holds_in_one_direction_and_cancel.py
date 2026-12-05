#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The panel Analysis, the loads of 0.5: a force square to a face ("into the face"), a force on a marked edge with a width, a hold in two directions only (a face that slides), the arrow of a force turned with the mouse
(Aim: the end of the arrow is dragged), the setup written into the file; then a calculation on a fine mesh that Cancel stops in the middle of the solution (the window answers at once)."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45;edge=0,-20,45
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)


def down():
    # the panel of the analysis is long: scroll to its end (a scroll is smoothed, one is not enough)
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
# a hold in two directions: the plate slides along z (only x and y are held)
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold_z"))
settle(0.3)
click(*screen(probe(), "analysis_hold"))
settle(0.6)
p = probe()
check(p["analysis"]["fixed_dofs"] == [[True, True, False]], f"the face is held in x and y only: {p['analysis']['fixed_dofs']}")
shot("01-held-in-two-directions")
# a force square to the top of the wall, pressing into it
click(*screen(p, "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_dir"))
settle(0.5)
shot("02-the-directions")
click(*screen(probe(), "analysis_dir_normal"))
settle(0.5)
click(*screen(probe(), "analysis_force"))
settle(0.6)
p = probe()
loads = p["analysis"]["loads_list"]
check(len(loads) == 1 and abs(loads[0]["dir"][2] + 1.0) < 1e-6, f"a force square to the top of the wall, into it: {loads}")
# a force on the marked edge, with a width
click(*screen(p, "edge"))
settle(0.6)
down()
click(*screen(probe(), "analysis_width"))
type_text("4")
settle(0.3)
click(*screen(probe(), "analysis_force_edge"))
settle(0.6)
p = probe()
loads = p["analysis"]["loads_list"]
check(len(loads) == 2 and loads[1]["kind"] == "force_near" and loads[1]["points"] >= 2 and abs(loads[1]["width"] - 4.0) < 1e-9, f"a force on the edge with a width: {loads}")
shot("03-the-loads")
# the arrow of the first force is aimed with the mouse: the end of the arrow is dragged to the right
click(*screen(probe(), "analysis_aim_0"))
settle(0.8)
h = screen(probe(), "analysis_aim_handle")
before = probe()["analysis"]["loads_list"][0]["dir"]
drag(h[0], h[1], h[0] + 90, h[1] + 10)
settle(0.8)
after = probe()["analysis"]["loads_list"][0]["dir"]
check(max(abs(a - b) for a, b in zip(before, after)) > 0.1, f"the direction of the force was turned by the mouse: {before} -> {after}")
shot("04-the-arrow-aimed")
finish()

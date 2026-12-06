#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The faces of the analysis (D125): a plate with four holes; a click on the wall of a hole and "Select similar faces" marks the walls of all the holes; ONE force on them is one row of the panel (the total, shared by the
areas), with "on each" it is another row; "Rectangle takes faces" marks the faces in a rectangle dragged in the view; a click on a corner puts the force at the corner."""
# FIXTURE: box 120 40 6; hole diameter 16 points 18 20 6 45 20 6 72 20 6 99 20 6 face top through
# POINTS: wall=18,27.8,3;corner=0,0,6;far=120,40,0
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the plate is shown", 120)
settle(1.0)


def down():
    # the panel of the analysis is long: scroll to its end (a scroll is smoothed, one is not enough)
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


def mark_similar():
    # the marked faces are cleared after a force or a hold (D134): mark the walls of the holes again
    click(*screen(probe(), "wall"))
    settle(0.6)
    down()
    click(*screen(probe(), "analysis_similar"))
    settle(0.8)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "wall"))
settle(0.6)
n0 = len(probe()["selection"])
check(n0 == 1, f"the wall of a hole is marked: {probe()['selection']}")
down()
click(*screen(probe(), "analysis_similar"))
settle(0.8)
n1 = len(probe()["selection"])
check(n1 >= 4, f"the walls of all the holes are marked: {n1}")
shot("01-the-similar-faces")
# ONE force on all of them: one row
click(*screen(probe(), "analysis_force"))
settle(0.6)
loads = probe()["analysis"]["loads_list"]
check(len(loads) == 1 and loads[0]["faces"] == n1 and not loads[0]["each"], f"one force on {n1} faces is one row, the total: {loads}")
check(len(probe()["selection"]) == 0, "the marked faces are cleared after the force")
# "on each" makes the full force act on every face: another row
mark_similar()
down()
click(*screen(probe(), "analysis_each"))
settle(0.3)
click(*screen(probe(), "analysis_force"))
settle(0.6)
loads = probe()["analysis"]["loads_list"]
check(len(loads) == 2 and loads[1]["each"] and loads[1]["faces"] == n1, f"on each: another row: {loads}")
shot("02-the-rows")
# the same faces held: one row
mark_similar()
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
check(len(probe()["analysis"]["fixed_dofs"]) == n1, f"the faces are held: {probe()['analysis']['fixed_dofs']}")
shot("03-held-and-loaded")
# a rectangle takes faces
click(*screen(probe(), "analysis_face_box"))
settle(0.3)
key("Escape")
settle(0.3)
release = drag(215, 150, 840, 640)
settle(0.5)
release()
settle(0.8)
n2 = len(probe()["selection"])
check(n2 >= 6, f"a rectangle round the plate takes its faces: {n2}")
shot("04-the-rectangle")
# the force at a corner (the panel has grown since the first fit: fit the view to the narrower picture again)
click(*steady("fit_all"))
settle(1.0)
scroll(-3, 480, 400)
settle(1.0)
down()
click(*screen(probe(), "analysis_corner"))
settle(0.4)
click(*screen(probe(), "corner"))
settle(0.8)
loads = probe()["analysis"]["loads_list"]
check(len(loads) == 3 and loads[2]["kind"] == "force_near" and loads[2]["points"] == 1, f"a click on a corner puts the force there: {loads}")
shot("05-the-force-at-the-corner")
finish()

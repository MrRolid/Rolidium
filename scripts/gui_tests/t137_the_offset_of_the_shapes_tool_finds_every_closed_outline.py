#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Offset of the Shapes tool. The document has an ellipse in Sketch 1 (one region) on the plane XY moved to the top of a plate; a sketch is started on the top face (a new sketch in the
same plane) and a click into the ellipse with Offset makes its offset into Sketch 1 (it was "No closed region there": the open sketch was the new, empty one). Then an ellipse made by the tool in the open sketch, and a click into it makes its
offset there too."""
# FIXTURE: box 200 120 10; sketch xy 10; ellipse rx 40 ry 20 center 60 40
# POINTS: top=150,100,10;inside=70,45,10;second=150,30,10;second_in=153,31,10
from guitest import *


def field(name, text):
    x, y = screen(probe(), name)
    click(x, y)
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def entities(p):
    return [len(s) for s in p["extra"]["sketch_entities"]]


time.sleep(1.0)
focus_app_window()
p = settle()
n0 = entities(p)
check(len(n0) == 1 and n0[0] > 20, f"the ellipse of Sketch 1: {n0}")
# a sketch on the top face of the plate: a new sketch in the plane of Sketch 1
click(*screen(p, "top"))
settle(0.4)
key("k")
p = settle(1.5)
check(p["sketching"] is not None, f"a sketch is open: {p['sketching']}")
click(*steady("fit_all"))
settle(0.8)
key("e")
p = settle(0.5)
check(p["shape_tool"]["on"], f"the Shapes tool: {p['shape_tool']}")
click(*screen(p, "shape_offset"))
settle(0.3)
field("shape_distance", "-3")
click(*screen(probe(), "inside"))
p = settle(0.8)
check(p["shape_tool"]["error"] is None and sum(entities(p)) == 2 * n0[0], f"the offset of the ellipse of Sketch 1: {entities(p)} ({p['shape_tool']})")
shot("01-the-offset-of-the-ellipse-of-sketch-1")
# an ellipse made by the tool, and its offset outwards
click(*steady("fit_all"))
settle(0.8)
click(*screen(probe(), "shape_ellipse"))
settle(0.3)
field("shape_rx", "20")
field("shape_ry", "10")
click(*screen(probe(), "second"))
settle(0.4)
click(*screen(probe(), "shape_apply"))
p = settle(0.8)
before = sum(entities(p))
check(p["shape_tool"]["error"] is None and before > 2 * n0[0] and abs(p["shape_tool"]["at"][0] - 150) < 1.01, f"the second ellipse is made where it was clicked: {entities(p)} {p['shape_tool']}")
click(*screen(p, "shape_offset"))
settle(0.3)
field("shape_distance", "4")
click(*screen(probe(), "second_in"))
p = settle(0.8)
check(p["shape_tool"]["error"] is None and sum(entities(p)) > before, f"its offset outwards: {entities(p)} ({p['shape_tool']})")
shot("02-the-offset-of-a-new-ellipse")
key("Escape")
finish()

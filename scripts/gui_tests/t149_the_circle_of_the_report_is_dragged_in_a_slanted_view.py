#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D170): a sketch on the plane XY without a body, a slanted view, the Select tool, a circle of the diameter 36.878 at (10; 0). The sketch is
opened by C and a click on the plane in the middle of the circle, so the foot of the arrow of the plane stands inside the circle. The circle is dragged by its outline (away from its four quadrant points, which change its diameter), by its
inside when selected, by the handle of the move and at the foot of the arrow; each drag moves the circle and not the plane, and one Undo takes each back."""
# FIXTURE: sketch xy 0; circle 10 0 36.878
# SETTINGS: auto_turn_view=false
# POINTS: c=10,0,0;out=23.038,13.038,0;out_to=17.038,23.038,0;h_to=4,10,0;inn=14,-8,0;inn_to=8,2,0;foot=0.5,0.5,0;foot_to=-5.5,10.5,0;void=-80,-80,0
from guitest import *

WANT = (-6.0, 10.0)


def circle(p):
    for s in p["sketches"]:
        for m in s["middles"]:
            if abs(m[0] - 10.0) < 30 and abs(m[1]) < 30:
                return m
    return None


def drag_points(a, b):
    p = probe()
    x0, y0 = screen(p, a)
    x1, y1 = screen(p, b)
    release = drag(x0, y0, x1, y1)
    time.sleep(0.4)
    release()
    return settle(0.8)


def undo():
    click(*screen(probe(), "void"))
    settle(0.2)
    key("z", ctrl=True)
    return settle(0.6)


def moved(p, m0, what):
    m = circle(p)
    d = [m[0] - m0[0], m[1] - m0[1]]
    plane = p["extra"]["sketch_plane"]["origin"]
    check(abs(d[0] - WANT[0]) < 0.6 and abs(d[1] - WANT[1]) < 0.6 and abs(plane[2]) < 1e-9, f"{what} moved the circle by {d} (want about {WANT}), the plane stayed at z = {plane[2]}")
    p = undo()
    check(circle(p) == m0, f"one Undo took the circle back after the drag {what}: {circle(p)} was {m0}")
    return p


time.sleep(1.0)
focus_app_window()
p = settle()
# the plane XY is chosen the quick way: C, a click on the plane in the middle of the circle; Esc drops the circle begun there
key("c")
p = settle(0.4)
check(p["extra"]["plane_pick"], "C asks for a plane")
x, y = steady("c")
move(x, y)
p = wait_for(lambda q: q["extra"]["plane_hover"] and q["extra"]["plane_hover"]["face"] == 4294967295, "the plane XY under the cursor shows its grid", 10)
click(x, y)
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the plane XY is open", 10)
check(abs(p["extra"]["sketch_plane"]["origin"][2]) < 1e-9 and abs(p["extra"]["sketch_plane"]["normal"][2]) > 0.99, f"the sketch lies on the plane XY: {p['extra']['sketch_plane']}")
key("Escape")
p = settle(0.5)
check(p["extra"]["sketch_plane"] is not None and not p["drawing"], f"Esc dropped the circle begun, the sketch stays open: {p['sketching']} {p['drawing']}")
key("s")
p = settle(1.0)
m0 = circle(p)
check(m0 is not None and abs(m0[0] - 10.0) < 1e-6 and abs(m0[1]) < 1e-6, f"the circle of the report is there: {p['sketches']}")
cam = p["extra"]["camera"]
check(abs(cam[1]) < 1.4, f"the view is slanted: {cam}")
shot("01-the-circle")

p = drag_points("out", "out_to")
p = moved(p, m0, "by the outline")

click(*screen(p, "out"))
p = settle(0.4)
check(p["shapes_move"]["selected_shapes"] == 1 and "shape_move_handle" in p["widgets"], f"the circle is selected and shows the handle of the move: {p['shapes_move']}")
shot("02-selected")
p = drag_points("inn", "inn_to")
p = moved(p, m0, "by the inside")

click(*screen(p, "out"))
p = settle(0.4)
x0, y0 = screen(p, "shape_move_handle")
x1, y1 = screen(p, "h_to")
release = drag(x0, y0, x1, y1)
time.sleep(0.4)
release()
p = settle(0.8)
p = moved(p, m0, "by the handle of the move")

click(*screen(p, "out"))
p = settle(0.4)
p = drag_points("foot", "foot_to")
p = moved(p, m0, "at the foot of the arrow of the plane")
shot("03-after-the-drags")
finish()

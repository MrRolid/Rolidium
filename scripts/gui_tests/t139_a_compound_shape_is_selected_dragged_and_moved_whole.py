#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An ellipse is one shape of the sketch: a click on it selects all its pieces, the label of the sketch counts one shape, a drag moves it whole (one Undo takes it back),
an arrow key moves it by a step of the grid, Ctrl+click adds a circle and both are dragged together, and M opens the fields dX, dY and the angle about a point."""
# FIXTURE: box 200 120 10; sketch xy 10; ellipse rx 30 ry 15 center 60 60; circle 150 60 20
# POINTS: erim=90,60,10;ctop=150,70,10;void=230,150,10
from guitest import *


def middles(p):
    return p["sketches"][0]["middles"]


def near(a, b, tol=0.01):
    return abs(a[0] - b[0]) <= tol and abs(a[1] - b[1]) <= tol


def undo():
    click(*screen(probe(), "void"))
    key("z", ctrl=True)
    return settle(0.6)


time.sleep(1.0)
focus_app_window()
p = settle()
check(p["sketches"][0]["shapes"] == 2 and p["sketches"][0]["pieces"] > 20, f"the ellipse counts as one shape: {p['sketches'][0]['shapes']} shapes of {p['sketches'][0]['pieces']} pieces")
e0, c0 = middles(p)
check(near(e0, [60, 60]) and near(c0, [150, 60]), f"the middles of the shapes: {middles(p)}")

# 1. a click on the ellipse selects it whole
click(*screen(p, "erim"))
p = settle(0.5)
sm = p["shapes_move"]
check(sm["selected_shapes"] == 1 and sm["selected_pieces"] == p["sketches"][0]["pieces"] - 1, f"one click selects the whole ellipse: {sm}")
shot("01-the-ellipse-is-selected")

# 2. a drag moves it whole; one Undo takes it back
x, y = screen(p, "erim")
release = drag(x, y, x + 60, y - 30)
time.sleep(0.4)
q = probe()
check(q["shapes_move"]["dragging"] is not None, f"the ellipse is dragged whole: {q['shapes_move']}")
shot("02-the-ellipse-is-dragged")
release()
p = settle(0.8)
e1, c1 = middles(p)
check(not near(e1, e0, 1.0) and near(c1, c0), f"the ellipse moved, the circle stays: {middles(p)}")
check(abs(e1[0] - round(e1[0])) < 0.01 and abs(e1[1] - round(e1[1])) < 0.01, f"the move snapped to the grid: {e1}")
check(p["sketches"][0]["shapes"] == 2, f"still two shapes: {p['sketches'][0]}")
p = undo()
check(near(middles(p)[0], e0), f"one Undo took the move back: {middles(p)}")

# 3. an arrow key moves the selection by a step of the grid
click(*screen(p, "erim"))
settle(0.4)
key("Right")
p = settle(0.6)
e2 = middles(p)[0]
d = (e2[0] - e0[0], e2[1] - e0[1])
check((abs(d[0]) > 0.01) != (abs(d[1]) > 0.01) and max(abs(d[0]), abs(d[1])) <= 10.0, f"the arrow moved the ellipse by one step along one axis: {d}")
p = undo()
check(near(middles(p)[0], e0), f"one Undo took the step back: {middles(p)}")

# 4. Ctrl+click adds the circle; a drag moves both by the same distance
click(*screen(p, "erim"))
settle(0.3)
ctrl_click(*screen(p, "ctop"))
p = settle(0.5)
check(p["shapes_move"]["selected_shapes"] == 2, f"Ctrl+click added the circle: {p['shapes_move']}")
x, y = screen(p, "ctop")
release = drag(x, y, x - 40, y + 40)
time.sleep(0.4)
release()
p = settle(0.8)
e3, c3 = middles(p)
de, dc = (e3[0] - e0[0], e3[1] - e0[1]), (c3[0] - c0[0], c3[1] - c0[1])
check(abs(de[0]) + abs(de[1]) > 1 and near(de, dc, 0.001), f"both shapes moved by the same distance: {de} {dc}")
shot("03-both-are-dragged")
p = undo()
check(near(middles(p)[0], e0) and near(middles(p)[1], c0), f"one Undo took both back: {middles(p)}")

# 5. M: the fields of the move; a turn by 90 degrees about the middle and a move
click(*screen(p, "erim"))
settle(0.3)
key("m")
p = settle(0.5)
check(p["shapes_move"]["panel"], f"M opened the fields of the move: {p['shapes_move']}")
shot("04-the-fields-of-the-move")


def field(name, text):
    x, y = screen(probe(), name)
    click(x, y)
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


field("skmove_dx", "10")
field("skmove_angle", "90")
click(*screen(probe(), "skmove_apply"))
p = settle(0.8)
e4 = middles(p)[0]
check(near(e4, [70, 60], 0.05), f"the ellipse turned about its middle and moved 10 mm: {e4}")
click(*screen(probe(), "skmove_copy"))
p = settle(0.8)
check(p["sketches"][0]["shapes"] == 3, f"Copy made a moved copy, the ellipse stays: {p['sketches'][0]}")
shot("05-moved-turned-and-copied")
p = undo()
check(p["sketches"][0]["shapes"] == 2, f"one Undo took the copy back: {p['sketches'][0]}")
p = undo()
check(near(middles(p)[0], e0), f"one more Undo took the move back: {middles(p)}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The same inside an open sketch (K on a face, the view square to it): a click selects the whole ellipse, a drag moves it, an arrow key moves it by a step, Ctrl+C and Ctrl+V
paste a copy into the open sketch, Ctrl+D duplicates, M opens the fields of the move (an arrow key in a field does not move the shapes). A drag of a circle by its centre at the
place of the sketch moves the circle and not the plane (the arrow of the plane is not there while the view is square to it)."""
# FIXTURE: box 200 120 10; sketch top; ellipse rx 30 ry 15 center 60 60; circle 100 60 20
# POINTS: top=190,110,10;erim=90,60,10;ccentre=100,60,10;void=180,15,10
from guitest import *


def sk(p):
    return p["sketches"][0]


def near(a, b, tol=0.01):
    return abs(a[0] - b[0]) <= tol and abs(a[1] - b[1]) <= tol


def undo():
    click(*screen(probe(), "void"))
    key("z", ctrl=True)
    return settle(0.6)


time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
p = settle(1.5)
check(p["extra"]["sketch_plane"] is not None, "the sketch of the top face is open")
key("s")
p = settle(0.3)
e0, c0 = sk(p)["middles"]

# 1. a click selects the whole ellipse; a drag moves it; one Undo
click(*screen(p, "erim"))
p = settle(0.4)
check(p["shapes_move"]["selected_shapes"] == 1 and p["shapes_move"]["selected_pieces"] > 20, f"the whole ellipse is selected in the open sketch: {p['shapes_move']}")
x, y = screen(p, "erim")
release = drag(x, y, x + 40, y - 30)
time.sleep(0.4)
release()
p = settle(0.8)
check(not near(sk(p)["middles"][0], e0, 1.0) and near(sk(p)["middles"][1], c0), f"the ellipse moved in the open sketch: {sk(p)['middles']}")
check(p["extra"]["sketch_plane"] is not None and close(p["extra"]["sketch_plane"]["origin"][2], 10, 0.001), f"the sketch stays open on its plane: {p['extra']['sketch_plane']}")
p = undo()
check(near(sk(p)["middles"][0], e0), f"one Undo took it back: {sk(p)['middles']}")

# 2. an arrow key
click(*screen(p, "erim"))
settle(0.3)
key("Left")
p = settle(0.6)
d = [sk(p)["middles"][0][k] - e0[k] for k in range(2)]
check(abs(abs(d[0]) + abs(d[1]) - 1.0) < 0.01 or 0 < abs(d[0]) + abs(d[1]) <= 10, f"the arrow moved the ellipse by a step: {d}")
p = undo()

# 3. Ctrl+C, Ctrl+V into the open sketch; Ctrl+D
click(*screen(p, "erim"))
settle(0.3)
key("c", ctrl=True)
settle(0.3)
key("v", ctrl=True)
p = settle(0.8)
check(len(p["sketches"]) == 1 and sk(p)["shapes"] == 3 and p["shapes_move"]["selected_shapes"] == 1, f"Ctrl+V pasted into the open sketch, the copy is selected: {p['sketches']}")
p = undo()
check(sk(p)["shapes"] == 2, f"one Undo took the paste back: {sk(p)}")
click(*screen(p, "erim"))
settle(0.3)
key("d", ctrl=True)
p = settle(0.8)
check(p["extra"]["sketch_plane"] is not None and sk(p)["shapes"] == 3, f"Ctrl+D duplicated and the sketch stays open: {sk(p)}")
p = undo()

# 4. M: the fields; an arrow key in a field moves the cursor, not the shapes
click(*screen(p, "erim"))
settle(0.3)
key("m")
p = settle(0.5)
check(p["shapes_move"]["panel"], f"M opened the fields of the move: {p['shapes_move']}")
x, y = screen(p, "skmove_dx")
click(x, y)
settle(0.2)
key("a", ctrl=True)
type_text("10")
key("Left")
key("Right")
p = settle(0.4)
check(near(sk(p)["middles"][0], e0), f"the arrow keys in the field did not move the ellipse: {sk(p)['middles']}")
click(*screen(probe(), "skmove_apply"))
p = settle(0.8)
check(near(sk(p)["middles"][0], [e0[0] + 10, e0[1]], 0.01), f"Apply moved the ellipse by 10 mm: {sk(p)['middles']}")
shot("01-moved-by-the-fields")
p = undo()

# 5. the circle by its centre, which is the place of the sketch: the circle moves, the plane stays
z0 = p["extra"]["sketch_plane"]["origin"][2]
x, y = screen(p, "ccentre")
release = drag(x, y, x + 30, y + 30)
time.sleep(0.4)
release()
p = settle(0.8)
check(close(p["extra"]["sketch_plane"]["origin"][2], z0, 0.001), f"the plane did not move: {p['extra']['sketch_plane']['origin']}")
check(not near(sk(p)["middles"][1], c0, 1.0), f"the circle moved: {sk(p)['middles']}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Copies in a sketch: Ctrl+C and Ctrl+V of a selected ellipse put a copy into the sketch that is selected and is dragged away at once; Ctrl+D duplicates; the menu over a
shape has Copy, Duplicate and Paste; a whole sketch from the tree is duplicated on its plane and pasted onto a marked flat face. One clipboard with the bodies: the last copied
is pasted. Each paste is one Undo."""
# FIXTURE: box 200 120 10; sketch xy 10; ellipse rx 20 ry 10 center 50 60
# POINTS: erim=70,60,10;front=100,0,5;void=230,150,10
from guitest import *


def sk(p, i=0):
    return p["sketches"][i]


def undo():
    click(*screen(probe(), "void"))
    key("z", ctrl=True)
    return settle(0.6)


time.sleep(1.0)
focus_app_window()
p = settle()
check(len(p["sketches"]) == 1 and sk(p)["shapes"] == 1, f"one sketch with one shape: {p['sketches']}")

# 1. Ctrl+C, Ctrl+V: the copy is in the sketch and selected
click(*screen(p, "erim"))
settle(0.3)
key("c", ctrl=True)
p = settle(0.4)
check(p["clip"] and p["clip"]["shapes"] == 1 and p["clip"]["bodies"] == 0, f"Ctrl+C took the shape: {p['clip']}")
key("v", ctrl=True)
p = settle(0.8)
check(sk(p)["shapes"] == 2 and p["shapes_move"]["selected_shapes"] == 1, f"Ctrl+V pasted a copy, which is selected: {sk(p)} {p['shapes_move']}")
m0 = sk(p)["middles"][1]
check(abs(m0[0] - 50) > 0.5 and abs(m0[1] - 60) > 0.5, f"the copy lies beside the original: {sk(p)['middles']}")
shot("01-pasted")
# the pasted copy is dragged away at once
x, y = screen(p, "selected_shape_grip")
release = drag(x, y, x + 50, y + 20)
time.sleep(0.4)
release()
p = settle(0.8)
m1 = sk(p)["middles"][1]
check(abs(m1[0] - m0[0]) + abs(m1[1] - m0[1]) > 2 and sk(p)["middles"][0] == [50, 60], f"the pasted copy was dragged away: {sk(p)['middles']}")
p = undo()
p = undo()
check(sk(p)["shapes"] == 1, f"two Undos took back the drag and the paste: {sk(p)}")

# 2. Ctrl+D duplicates the selected shape
click(*screen(p, "erim"))
settle(0.3)
key("d", ctrl=True)
p = settle(0.8)
check(sk(p)["shapes"] == 2 and p["shapes_move"]["selected_shapes"] == 1, f"Ctrl+D made a copy, selected: {sk(p)}")
p = undo()
check(sk(p)["shapes"] == 1, f"one Undo took the duplicate back: {sk(p)}")

# 3. the menu over the shape
right_click(*screen(p, "erim"))
p = settle(0.5)
for w in ("ctx_copy_shapes", "ctx_duplicate_shapes", "ctx_paste"):
    check(w in p["widgets"], f"the menu of a shape has {w}")
shot("02-the-menu-of-a-shape")
click(*screen(p, "ctx_duplicate_shapes"))
p = settle(0.8)
check(sk(p)["shapes"] == 2, f"Duplicate of the menu made a copy: {sk(p)}")
p = undo()

# 4. the whole sketch from the tree: Duplicate makes a new sketch on its plane
sid = sk(p)["id"]
right_click(*screen(p, f"tree_sketch_{sid}"))
p = settle(0.5)
shot("03-the-menu-of-a-sketch")
click(*screen(p, "tree_sketch_duplicate"))
p = settle(0.8)
check(len(p["sketches"]) == 2 and sk(p, 1)["shapes"] == 1, f"the sketch was duplicated: {p['sketches']}")
p = undo()
check(len(p["sketches"]) == 1, f"one Undo took the new sketch back: {p['sketches']}")

# 5. copy the sketch from the tree, mark the front face, paste: a new sketch on that face
right_click(*screen(p, f"tree_sketch_{sid}"))
p = settle(0.5)
click(*screen(p, "tree_sketch_copy"))
p = settle(0.4)
check(p["clip"] and p["clip"]["sketch"], f"the whole sketch is in the clipboard: {p['clip']}")
click(*screen(p, "front"))
p = settle(0.4)
key("v", ctrl=True)
p = settle(0.8)
check(len(p["sketches"]) == 2 and sk(p, 1)["shapes"] == 1, f"the sketch was pasted as a new sketch: {p['sketches']}")
check(sk(p, 1)["normal"] == [0.0, -1.0, 0.0], f"the new sketch lies on the front face: {sk(p, 1)['normal']}")
shot("04-pasted-on-the-front-face")
p = undo()
check(len(p["sketches"]) == 1, f"one Undo took the pasted sketch back: {p['sketches']}")

# 6. one clipboard: a body copied later is what Ctrl+V puts in
click(*screen(p, "void"))
settle(0.2)
click(*screen(p, "front"))
settle(0.4)
key("c", ctrl=True)
p = settle(0.4)
check(p["clip"] and p["clip"]["bodies"] == 1 and p["clip"]["shapes"] is None, f"the body is now in the clipboard instead of the sketch: {p['clip']}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A right click (no drag) on a body opens a menu: X-ray of this body alone, the colour of the body, the colour of the face under the pointer; the colours are in the document
(one step of Undo each) and in the file; dragging with the right button still turns the view."""
# FIXTURE: box 60 40 30; box 20 20 20
# POINTS: top=30,20,30
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
bid = p["bodies"][0]["id"]
c0 = p["extra"]["colors"][0]["color"]
cam0 = p["extra"]["camera"]
click(*steady("fit_all"))
p = settle(1.0)
# a drag with the right button turns the view and opens no menu
p = probe()
x, y = screen(p, "top")
button(3, False)
move(x, y)
button(3, True)
for i in range(1, 12):
    move(x + 8 * i, y + 3 * i)
    time.sleep(0.03)
button(3, False)
p = settle(0.6)
check("ctx_xray_body" not in p["widgets"], "a drag with the right button opens no menu")
check(p["extra"]["camera"] != cam0, "the drag turned the view")
p = probe()
right_click(*screen(p, "top"))
p = settle(0.6)
check("ctx_xray_body" in p["widgets"], f"the menu of the body is there: {sorted(w for w in p['widgets'] if w.startswith('ctx_'))}")
shot("01-menu")
click(*steady("ctx_xray_body"))
p = settle(0.6)
check(p["extra"]["view"]["xray_bodies"] == [bid], f"X-ray of this body only: {p['extra']['view']['xray_bodies']}")
shot("02-xray-one")
# the colour of the body
right_click(*screen(probe(), "top"))
p = settle(0.5)
click(*steady("ctx_body_colour"))
p = settle(0.4)
click(*steady("ctx_swatch_red"))
p = settle(0.8)
col = p["extra"]["colors"][0]["color"]
check(col != c0 and col[0] > 0.8, f"the body is red now: {col}")
shot("03-red")
# the colour of the face under the pointer
right_click(*screen(probe(), "top"))
p = settle(0.5)
click(*steady("ctx_face_colour"))
p = settle(0.4)
click(*steady("ctx_face_swatch_red"))
p = settle(0.8)
check(p["extra"]["colors"][0]["faces"] == 1, f"one face has a colour of its own: {p['extra']['colors']}")
shot("04-face-colour")
key("z", ctrl=True)
p = settle(0.6)
check(p["extra"]["colors"][0]["faces"] == 0, "Undo takes the colour of the face back")
finish()

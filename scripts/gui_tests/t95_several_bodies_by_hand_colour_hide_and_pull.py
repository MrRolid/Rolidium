#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""By hand what the agent does with a list (0.4.2): Ctrl + a click marks several bodies, the right button on one of them gives the colour to all of them in one step (one Undo) and hides all of them in
one step; Ctrl + a click on faces marks several faces and one drag pulls them together (the Up to of t72 and the pull of t53 are the same thing for faces and regions)."""
# FIXTURE: box 20 20 20; box 20 20 20; move 100 0 0 body 2; box 20 20 20; move 200 0 0 body 3; box 20 20 20; move 300 0 0 body 4
# POINTS: a=10,10,20;b=110,10,20;c=210,10,20;d=310,10,20
# SCREEN: 1400x900
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*steady("fit_all"))
p = settle(1.0)
key("s")
settle(0.3)
sel = lambda q: sorted(set(q["extra"]["body_dims_bodies"]))
ids = [b["id"] for b in p["bodies"]]
# the first body is chosen in the list, the second and the third by Ctrl + a click in the view (the pull of several faces and regions by one drag is t72 and t53)
click(*screen(p, f"body_row_{ids[0]}"))
p = settle(0.5)
ctrl_click(*screen(p, "b"))
ctrl_click(*screen(probe(), "c"))
p = settle(0.6)
check(sel(p) == ids[:3], f"three bodies are marked: {sel(p)}")
# the right button on one of them: the colour for all three
right_click(*screen(p, "b"))
p = settle(0.6)
click(*steady("ctx_body_colour"))
p = settle(0.4)
click(*steady("ctx_swatch_red"))
p = settle(0.8)
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] > 0.8 and cols[i][1] < 0.4 for i in ids[:3]), f"the three marked bodies are red: {[cols[i] for i in ids[:3]]}")
check(cols[ids[3]][0] < 0.8, f"the fourth is not: {cols[ids[3]]}")
shot("01-three-red")
# what is drawn follows the document: the marked bodies are red in the picture, the fourth is not
px = pixel("01-three-red", *screen(p, "b"))
check(px[0] > px[2] + 40, f"the second body is drawn red: {px}")
px4 = pixel("01-three-red", *screen(p, "d"))
check(px4[0] <= px4[2] + 40, f"the fourth body is not drawn red: {px4}")
# one step of Undo takes the colour from all three
key("z", ctrl=True)
p = settle(0.8)
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] < 0.8 for i in ids), "one Ctrl+Z takes the colour from all of them")
key("y", ctrl=True)
p = settle(0.8)
# Hide for all three (Undo and Redo took the marks away: mark them again)
click(*screen(probe(), f"body_row_{ids[0]}"))
settle(0.5)
ctrl_click(*screen(probe(), "b"))
ctrl_click(*screen(probe(), "c"))
p = settle(0.6)
check(sel(p) == ids[:3], f"marked again: {sel(p)}")
right_click(*screen(probe(), "b"))
p = settle(0.6)
click(*steady("ctx_hide_body"))
p = settle(0.8)
vis = {b["id"]: b["visible"] for b in p["bodies"]}
check(not any(vis[i] for i in ids[:3]) and vis[ids[3]], f"the three marked bodies are hidden, the fourth is not: {vis}")
shot("02-hidden")
px = pixel("02-hidden", *screen(p, "b"))
check(not (px[0] > px[2] + 40), f"a hidden body is not drawn: {px}")
key("z", ctrl=True)
p = settle(0.8)
check(all(b["visible"] for b in p["bodies"]), "one Ctrl+Z shows all of them again")
finish()

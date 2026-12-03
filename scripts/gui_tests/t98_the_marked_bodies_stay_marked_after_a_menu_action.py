#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The marks stay (A): three bodies are marked with Ctrl + a click, the right button gives them a colour, and they are still marked, so the next action of the menu (Hide) is for all three of them;
a material from the menu is for all three too. Every action is one step of Undo: two Ctrl+Z take back the hiding and the colour."""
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
click(*screen(p, f"body_row_{ids[0]}"))
p = settle(0.5)
ctrl_click(*screen(p, "b"))
ctrl_click(*screen(probe(), "c"))
p = settle(0.6)
check(sel(p) == ids[:3], f"three bodies are marked: {sel(p)}")
# the colour from the menu
right_click(*screen(p, "b"))
p = settle(0.6)
click(*steady("ctx_body_colour"))
p = settle(0.4)
click(*steady("ctx_swatch_red"))
p = settle(0.8)
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] > 0.8 and cols[i][1] < 0.4 for i in ids[:3]), f"the three bodies are red: {[cols[i] for i in ids[:3]]}")
check(sel(p) == ids[:3], f"the three bodies are still marked after the colour: {sel(p)}")
# the material from the menu: for all three
right_click(*screen(p, "b"))
p = settle(0.6)
click(*steady("ctx_material"))
p = settle(0.5)
shot("01-material-menu")
click(*steady("ctx_material_2"))
p = settle(0.8)
mat = {c["id"]: c["material"] for c in p["extra"]["colors"]}
check(mat[ids[0]] and mat[ids[0]] == mat[ids[1]] == mat[ids[2]] and mat[ids[3]] is None, f"the material is for all three marked bodies and not for the fourth: {mat}")
check(sel(p) == ids[:3], f"still marked after the material: {sel(p)}")
# Hide: for all three, because they are still marked
right_click(*screen(p, "b"))
p = settle(0.6)
click(*steady("ctx_hide_body"))
p = settle(0.8)
vis = {b["id"]: b["visible"] for b in p["bodies"]}
check(not any(vis[i] for i in ids[:3]) and vis[ids[3]], f"all three marked bodies are hidden, the fourth is not: {vis}")
shot("02-hidden")
# three steps of Undo: the hiding, the material and the colour (each action of the menu is one step)
key("z", ctrl=True)
p = settle(0.8)
check(all(b["visible"] for b in p["bodies"]), "the first Ctrl+Z shows the three bodies")
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] > 0.8 and cols[i][1] < 0.4 for i in ids[:3]), "they are still red after one Ctrl+Z")
key("z", ctrl=True)
p = settle(0.8)
check(all(c["material"] is None for c in p["extra"]["colors"]), "the second Ctrl+Z takes the material from all three")
key("z", ctrl=True)
p = settle(0.8)
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] < 0.8 for i in ids[:3]), f"the third Ctrl+Z takes the colour from all three: {[cols[i] for i in ids[:3]]}")
finish()

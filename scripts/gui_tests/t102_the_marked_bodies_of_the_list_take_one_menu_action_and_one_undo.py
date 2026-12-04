#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The list of bodies marks several bodies with Ctrl + a click (as the view does), and the right button menu of a row gives a colour, a material and Hide to all the marked bodies, each action as ONE
step of Undo: three Ctrl+Z bring back the hiding, the material and the colour of all three bodies at once (0.4.2, the real window: each Ctrl+Z used to take back one body)."""
# FIXTURE: box 20 20 20; box 20 20 20; move 100 0 0 body 2; box 20 20 20; move 200 0 0 body 3; box 20 20 20; move 300 0 0 body 4
# POINTS: a=10,10,20;b=110,10,20;c=210,10,20;d=310,10,20
# SCREEN: 1400x900
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
sel = lambda q: sorted(set(q["extra"]["body_dims_bodies"]))
ids = [b["id"] for b in p["bodies"]]
click(*screen(p, f"body_row_{ids[0]}"))
p = settle(0.4)
ctrl_click(*screen(p, f"body_row_{ids[1]}"))
p = settle(0.4)
ctrl_click(*screen(p, f"body_row_{ids[2]}"))
p = settle(0.6)
check(sel(p) == ids[:3], f"three rows are marked by Ctrl + click in the list: {sel(p)}")
shot("01-three-rows-marked")
# a Ctrl + click on a marked row takes its mark away, and again puts it back
ctrl_click(*screen(p, f"body_row_{ids[2]}"))
p = settle(0.4)
check(sel(p) == ids[:2], f"Ctrl + click on a marked row unmarks it: {sel(p)}")
ctrl_click(*screen(p, f"body_row_{ids[2]}"))
p = settle(0.5)
check(sel(p) == ids[:3], f"and marks it again: {sel(p)}")
# the colour from the menu of a row
right_click(*screen(p, f"body_row_{ids[1]}"))
p = settle(0.6)
click(*steady("ctx_body_colour"))
p = settle(0.4)
click(*steady("ctx_swatch_red"))
p = settle(0.8)
cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
check(all(cols[i][0] > 0.8 and cols[i][1] < 0.4 for i in ids[:3]) and cols[ids[3]][0] < 0.8, f"the three bodies are red, the fourth is not: {[cols[i] for i in ids]}")
check(sel(p) == ids[:3], f"still marked: {sel(p)}")
# the material
right_click(*screen(p, f"body_row_{ids[1]}"))
p = settle(0.6)
click(*steady("ctx_material"))
p = settle(0.5)
click(*steady("ctx_material_2"))
p = settle(0.8)
mat = {c["id"]: c["material"] for c in p["extra"]["colors"]}
check(mat[ids[0]] and mat[ids[0]] == mat[ids[1]] == mat[ids[2]] and mat[ids[3]] is None, f"the material is for the three marked bodies: {mat}")
# Hide
right_click(*screen(p, f"body_row_{ids[1]}"))
p = settle(0.6)
click(*steady("tree_hide_body"))
p = settle(0.8)
vis = {b["id"]: b["visible"] for b in p["bodies"]}
check(not any(vis[i] for i in ids[:3]) and vis[ids[3]], f"the three marked bodies are hidden: {vis}")
shot("02-hidden")
# the undo: three steps, each for all three bodies
for what in ("hiding", "material", "colour"):
    key("z", ctrl=True)
    p = settle(0.8)
    if what == "hiding":
        check(all(b["visible"] for b in p["bodies"]), "one Ctrl+Z shows all three bodies")
    elif what == "material":
        check(all(c["material"] is None for c in p["extra"]["colors"]), "the next Ctrl+Z takes the material from all three")
    else:
        cols = {c["id"]: c["color"] for c in p["extra"]["colors"]}
        check(all(cols[i][0] < 0.8 for i in ids[:3]), f"the next Ctrl+Z takes the colour from all three: {[cols[i] for i in ids[:3]]}")
finish()

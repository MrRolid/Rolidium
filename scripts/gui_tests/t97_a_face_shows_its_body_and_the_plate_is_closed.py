#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The CNC router of the demos: a box is pulled out of the Table plate and a face of it is clicked. The panel Selection then names the body the face belongs to, its volume and mass, and
offers "Select whole body" (E). The whole body is a closed solid: the shape rows say so (the display mesh has cracks that are no fault of the body, and the rows are made from a mesh of
their own, D)."""
# MODELFILE: examples/demos/10-cnc-router/10-cnc-router.rolidium
# FIXTURE: sketch xy 215 body 39; rect 300 300 400 380; pull-region 0 53
# POINTS: top=350,340,268
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: q["triangles_shown"] > 150000 and not q["busy"], "the model is shown", 300)
p = settle(3.0)
click(*steady("fit_all"))
settle(1.0)
for i in range(12):
    ex, ey = screen(probe(), "top")
    scroll(2, ex, ey)
    settle(0.6)
p = settle(1.0)
click(*screen(p, "top"))
p = wait_for(lambda q: q["selection"], "a face is chosen", 30)
p = wait_for(lambda q: q["extra"]["props"] and any(r[0] == "Body mass" for r in q["extra"]["props"]), "the rows of the body are listed", 30)
rows = dict((r[0], r[1]) for r in p["extra"]["props"])
print("rows", rows)
check(rows.get("Body") == "Table plate", f"the body of the face is named: {rows.get('Body')}")
check("mm" in rows.get("Body volume", ""), f"its volume is told: {rows.get('Body volume')}")
check("g" in rows.get("Body mass", "") or "kg" in rows.get("Body mass", ""), f"its mass is told: {rows.get('Body mass')}")
check("select_whole_body" in p["widgets"], "the button Select whole body is there")
shot("01-face-chosen")
scroll(-8, 1080, 710)   # the right column scrolls (the pointer is over the Selection panel, not over the list of bodies, which scrolls for itself): the rows of the body are below the area of the face
p = settle(0.5)
shot("01b-rows-of-the-body")
click(*steady("select_whole_body"))
p = wait_for(lambda q: q["extra"]["checks"]["shape"], "the shape of the plate is worked out", 60)
shape = p["extra"]["checks"]["shape"]
print("shape", shape)
check(shape["closed"] and shape["open_edges"] == 0, f"the Table plate is closed: {shape}")
check(not p["selection"], "the face is no longer selected, the body is")
shot("02-whole-body")
finish()

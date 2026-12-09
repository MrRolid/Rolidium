#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""With the view that does not turn by itself, a sketch is seen at a slant and its plane shows the arrow: a drag on it moves the plane below its base (a negative distance)
without turning the view, the cut through the box is drawn while it moves, and Esc during the drag puts the plane back."""
# FIXTURE: box 100 60 20
# POINTS: top=30,30,20;void=230,150,0
# SETTINGS: auto_turn_view=false
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
click(*screen(p, "top"))
key("k")
p = settle(1.0)
check(p["extra"]["sketch_plane"] is not None, "the sketch of the top face is open")
cam0 = p["extra"]["camera"]
check("plane_arrow" in p["widgets"], f"the slanted sketch shows the arrow of its plane: {cam0}")
shot("01-the-arrow-of-the-plane")
x, y = screen(p, "plane_arrow")
release = drag(x, y, x, y + 60)
time.sleep(0.5)
q = probe()
z = q["extra"]["sketch_plane"]["origin"][2]
check(z < 20 - 1, f"the plane follows the arrow below its base: {q['extra']['sketch_plane']['origin']}")
check(q["plane_section"]["segments"] > 0 and q["plane_section"]["quad"] is not None, f"the cut and the surface are drawn while the plane moves: {q['plane_section']}")
shot("02-the-plane-is-dragged")
release()
p = settle(0.8)
check(p["extra"]["camera"] == cam0, f"the view did not turn: {p['extra']['camera']} was {cam0}")
z = p["extra"]["sketch_plane"]["origin"][2]
check(z < 20 - 1 and abs(z - round(z)) < 0.01, f"the plane stays below the top on the grid: {z}")
p = wait_for(lambda q: q["plane_section"]["exact"] >= 4, "the exact cut of the box", 20)

# Esc during a drag puts the plane back
x, y = screen(p, "plane_arrow")
release = drag(x, y, x, y - 40)
time.sleep(0.4)
key("Escape")
time.sleep(0.2)
release()
p = settle(0.6)
check(close(p["extra"]["sketch_plane"]["origin"][2], z, 0.001), f"Esc put the plane back: {p['extra']['sketch_plane']['origin']} (was z = {z})")
finish()

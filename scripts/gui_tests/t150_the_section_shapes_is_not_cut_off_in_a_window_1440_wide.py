#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The section Shapes of the top bar (D170) in a window 1440 wide, near the width where it stops fitting beside the buttons: E opens it beside them or on a row of its
own, and all nine icons lie inside the window."""
# SCREEN: 1480x940
# ARGS: --window-size 1440x900
# FIXTURE: box 240 160 10
# POINTS: top=230,150,10
from guitest import *

ICONS = ["shape_ellipse", "shape_superellipse", "shape_profile", "shape_profile_file", "shape_polygon", "shape_star", "shape_slot", "shape_rounded_rect", "shape_annulus"]

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
p = settle(1.5)
check(p["extra"]["sketch_plane"] is not None, "the sketch of the top face is open")
key("e")
p = settle(0.8)
pos = [p["widgets"].get("tb_" + i) for i in ICONS]
check(all(q is not None for q in pos), f"E opened the section with its nine icons: {pos}")
t = p["widgets"].get("tb_shapes")
row = "beside the buttons" if all(abs(q[1] - t[1]) < 4 for q in pos) else "on a row of its own"
check(all(q[0] + 22 <= 1440 for q in pos), f"all the icons lie inside the window ({row}): {pos}")
shot("01-the-section")
finish()

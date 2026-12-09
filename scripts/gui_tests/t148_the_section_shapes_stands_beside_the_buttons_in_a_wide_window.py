#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The section Shapes of the top bar (D170) in a window 1920 wide (the buttons without their names): E opens it beside the other buttons, on the same row, with nothing chosen; E closes it. Where the buttons show their names and the section does not fit beside them, it has a row of its own."""
# SCREEN: 1960x1040
# ARGS: --window-size 1920x1000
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
check(t is not None and all(abs(q[1] - t[1]) < 4 for q in pos), f"the icons stand on the row of the other buttons: {t} {pos}")
check(all(q[0] > t[0] for q in pos), f"the section follows the other buttons: {t} {pos}")
check(p["shape_tool"]["on"] and p["shape_tool"]["chosen"] is None, f"nothing is chosen: {p['shape_tool']}")
shot("01-the-section-beside-the-buttons")
key("e")
p = settle(0.6)
check(all("tb_" + i not in p["widgets"] for i in ICONS), "E closed the section")
finish()

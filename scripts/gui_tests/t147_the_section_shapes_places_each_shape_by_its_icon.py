#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The section Shapes of the top bar (D170): the button Shapes opens it with an icon for each of the nine shapes (beside the other buttons, or on a row of its own when it does
not fit); nothing is drawn until an icon is chosen. Each icon opens the window of its shape: a polygon, a star, a slot, a rounded rectangle and an annulus are placed by a click
or by Enter, each one shape with one region (the annulus a ring with a hole); Esc cancels a shape before it is placed. The wing profile takes
five digits and says what they mean, and a number outside the series is answered with what is allowed. Offset has its own button beside Trim."""
# FIXTURE: box 240 160 10
# POINTS: top=230,150,10;a=40,40,10;b=110,40,10;c=180,40,10;d=50,110,10;e=130,110,10;f=200,110,10
from guitest import *


def field(name, text):
    x, y = screen(probe(), name)
    click(x, y)
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def sk(p):
    return p["sketches"][0] if p["sketches"] else {"shapes": 0, "regions": 0}


ICONS = ["shape_ellipse", "shape_superellipse", "shape_profile", "shape_profile_file", "shape_polygon", "shape_star", "shape_slot", "shape_rounded_rect", "shape_annulus"]

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
p = settle(1.5)
check(p["extra"]["sketch_plane"] is not None, "the sketch of the top face is open")
check(all("tb_" + i not in p["widgets"] for i in ICONS), "the section is closed before the button Shapes")
o, t = p["widgets"].get("tb_offset"), p["widgets"].get("tb_trim")
check(o is not None and t is not None and o[0] > t[0] and abs(o[1] - t[1]) < 2, f"Offset is a button of its own beside Trim: {o} {t}")
click(*screen(p, "tb_shapes"))
p = settle(0.6)
pos = [p["widgets"].get("tb_" + i) for i in ICONS]
check(all(pos), f"the button Shapes opened the section with the nine icons: {pos}")
bar = p["widgets"]["tb_shapes"]
row_of_own = all(q[1] > bar[1] + 20 for q in pos)
check(row_of_own or all(abs(q[1] - bar[1]) < 2 for q in pos), f"the icons are beside the buttons or on a row of their own: {pos} (the button Shapes at {bar})")
check(all(0 < q[0] < 1280 for q in pos), f"every icon is inside the window: {pos}")
check(not p["shape_tool"]["chosen"], f"nothing is chosen: {p['shape_tool']}")
x, y = screen(p, "tb_shape_star")
move(x, y)
time.sleep(1.2)
shot("01-the-section-shapes-and-the-tooltip-of-the-star")
click(*screen(p, "a"))
p = settle(0.5)
check(sk(p)["shapes"] == 0, f"a click before a shape is chosen draws nothing: {sk(p)}")

# a polygon by a click
click(*screen(probe(), "tb_shape_polygon"))
settle(0.3)
field("shape_sides", "8")
field("shape_radius", "15")
click(*screen(probe(), "a"))
p = settle(0.8)
check(sk(p)["shapes"] == 1 and sk(p)["regions"] == 1 and p["shape_tool"]["error"] is None, f"the polygon is one shape with one region: {sk(p)} {p['shape_tool']}")
check(abs(sk(p)["middles"][0][0] - 40) < 0.01 and abs(sk(p)["middles"][0][1] - 40) < 0.01, f"where it was clicked: {sk(p)['middles']}")
# Esc cancels the chosen shape; the next click draws nothing
key("Escape")
p = settle(0.3)
check(p["shape_tool"]["chosen"] is None and p["shape_tool"]["on"], f"Esc cancelled the shape, the section stays: {p['shape_tool']}")
click(*screen(p, "b"))
p = settle(0.5)
check(sk(p)["shapes"] == 1, f"after Esc a click draws nothing: {sk(p)}")

# a star by Enter (under the pointer)
click(*screen(probe(), "tb_shape_star"))
settle(0.3)
field("shape_tips", "6")
x, y = screen(probe(), "b")
move(x, y)
settle(0.4)
key("Return")
p = settle(0.8)
check(sk(p)["shapes"] == 2 and sk(p)["regions"] == 2, f"Enter placed the star under the pointer: {sk(p)} {p['shape_tool']}")
check(abs(sk(p)["middles"][1][0] - 110) < 1.01 and abs(sk(p)["middles"][1][1] - 40) < 1.01, f"the star is where the pointer was: {sk(p)['middles']}")

# a slot, a rounded rectangle and an annulus
for icon, at in [("tb_shape_slot", "c"), ("tb_shape_rounded_rect", "d"), ("tb_shape_annulus", "e")]:
    click(*screen(probe(), icon))
    settle(0.3)
    click(*screen(probe(), at))
    p = settle(0.8)
check(sk(p)["shapes"] == 5 and p["shape_tool"]["error"] is None, f"the slot, the rounded rectangle and the annulus are three more shapes: {sk(p)} {p['shape_tool']}")
check(sk(p)["regions"] == 5, f"one region each, the annulus its ring with a hole: {sk(p)}")
# the pointer out of the view leaves no place for Enter behind
move(*screen(probe(), "tb_shape_annulus"))
p = settle(0.5)
check(p["shape_tool"]["hover"] is None, f"the pointer on the bar leaves no place under it: {p['shape_tool']}")
shot("02-the-new-shapes")

# the wing profile of five digits
click(*screen(probe(), "tb_shape_profile"))
settle(0.3)
field("shape_code", "23112")
p = settle(0.3)
m = p["shape_tool"]["meaning"]
check("0.30" in m and "15 %" in m and "reflexed" in m and "12 %" in m, f"the meaning of 23112: {m}")
field("shape_code", "26012")
p = settle(0.3)
m = p["shape_tool"]["meaning"]
check("Allowed" in m and "LPQXX" in m, f"a number outside the series is answered with what is allowed: {m}")
shot("03-a-number-outside-the-series")
field("shape_code", "23012")
field("shape_chord", "40")
x, y = screen(probe(), "f")
move(x, y)
settle(0.4)
key("Return")
p = settle(0.8)
check(sk(p)["shapes"] == 6 and "plain" in p["shape_tool"]["meaning"], f"the profile 23012 is placed by Enter in its field: {sk(p)} {p['shape_tool']}")
shot("04-all-the-shapes")
key("Escape")
settle(0.3)
key("e")
p = settle(0.4)
check(not p["shape_tool"]["on"] and all("tb_" + i not in p["widgets"] for i in ICONS), "E closed the section")
key("z", ctrl=True)
p = settle(0.6)
check(sk(p)["shapes"] == 5, f"one Undo took the profile back: {sk(p)}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Shapes of the sketch (key E opens their section, D170): nothing is drawn until a shape is chosen; the ellipse is chosen by its icon, typed and placed by a click; a click
in it with the tool Offset (its own button) makes its offset inwards (a ring); a wing profile of four digits is placed under the pointer by Enter. Each is one smooth curve of
the sketch: the ring pulled into a body has four faces (two walls, two ends)."""
# FIXTURE: box 200 120 10
# POINTS: top=100,60,10;centre=60,60,10;nose=110,30,10;inside=60,60,10
from guitest import *


def field(name, text):
    """Types a number into a field of the panel."""
    x, y = screen(probe(), name)
    click(x, y)
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
key("k")
settle(0.6)
key("e")
p = settle(0.5)
check(p["shape_tool"]["on"] and p["shape_tool"]["chosen"] is None and "tb_shape_ellipse" in p["widgets"], f"E opens the section Shapes and nothing is chosen: {p['shape_tool']}")
click(*screen(p, "centre"))
p = settle(0.5)
check(len(p["extra"]["sketch_entities"]) == 0 or len(p["extra"]["sketch_entities"][0]) == 0, f"a click before a shape is chosen draws nothing: {p['extra']['sketch_entities']}")
click(*screen(p, "tb_shape_ellipse"))
p = settle(0.4)
check(p["shape_tool"]["chosen"] == "Ellipse", f"the icon chose the ellipse: {p['shape_tool']}")
field("shape_rx", "40")
field("shape_ry", "20")
x, y = screen(probe(), "centre")
move(x, y)
settle(0.4)
shot("01-the-ellipse-before-it-is-made")
click(x, y)
p = settle(0.8)
check(abs(p["shape_tool"]["at"][0] - 60) < 1.01 and abs(p["shape_tool"]["at"][1] - 60) < 1.01, f"a click placed the shape: {p['shape_tool']['at']}")
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"]) == 1 and len(p["extra"]["sketch_entities"][0]) > 20, f"the ellipse is in the sketch: {p['shape_tool']}")
n_ellipse = len(p["extra"]["sketch_entities"][0])

# the offset inwards: a click in the region
click(*screen(p, "tb_offset"))
settle(0.3)
field("shape_distance", "-3")
click(*screen(probe(), "inside"))
p = settle(0.8)
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"][0]) == 2 * n_ellipse, f"the offset has as many pieces as the ellipse: {len(p['extra']['sketch_entities'][0])} ({p['shape_tool']})")
shot("02-the-ellipse-and-its-offset")

# a wing profile: Offset closed the section Shapes (one tool is on, D171), E opens it again
check("tb_shape_profile" not in p["widgets"] and p["shape_tool"]["offset"], f"Offset is the one tool on, the section Shapes is closed: {p['shape_tool']}")
key("e")
p = settle(0.5)
check(p["shape_tool"]["on"] and not p["shape_tool"]["offset"], f"E opens the section again and ends the offset: {p['shape_tool']}")
click(*screen(p, "tb_shape_profile"))
settle(0.3)
field("shape_code", "4412")
field("shape_chord", "70")
x, y = screen(probe(), "nose")
move(x, y)
settle(0.4)
shot("03-the-profile-before-it-is-made")
key("Escape")
settle(0.2)
check(probe()["shape_tool"]["chosen"] is None, "Esc cancelled the profile before it was placed")
click(*screen(probe(), "tb_shape_profile"))
settle(0.3)
move(x, y)
settle(0.4)
key("Return")
p = settle(0.8)
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"][0]) > 2 * n_ellipse + 20, f"the profile is in the sketch: {len(p['extra']['sketch_entities'][0])} ({p['shape_tool']})")
wrong = [e for e in p["extra"]["sketch_entities"][0] if not e.startswith("Arc") and not e.startswith("Line")]
check(not wrong, f"the shapes are arcs (and lines): {wrong[:2]}")
key("Escape")
p = settle(0.4)
check(p["shape_tool"]["chosen"] is None and p["shape_tool"]["on"], "Esc ends the shape, the section stays")
key("e")
p = settle(0.4)
check(not p["shape_tool"]["on"] and "tb_shape_ellipse" not in p["widgets"], "E closes the section")
shot("04-the-shapes")
finish()

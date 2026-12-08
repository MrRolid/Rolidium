#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Shapes tool of the sketch (key E): an ellipse is typed, placed by a click and made by Enter; a click in it with Offset makes its offset inwards (a ring); a wing profile
of four digits is made at another place. Each is one smooth curve of the sketch: the ring pulled into a body has four faces (two walls, two ends)."""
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
check(p["shape_tool"]["on"] and p["shape_tool"]["kind"] == "Ellipse", f"the Shapes tool is on (key E): {p['shape_tool']}")
field("shape_rx", "40")
field("shape_ry", "20")
click(*screen(probe(), "centre"))
p = settle(0.4)
check(abs(p["shape_tool"]["at"][0] - 60) < 1.01 and abs(p["shape_tool"]["at"][1] - 60) < 1.01, f"a click places the shape: {p['shape_tool']['at']}")
shot("01-the-ellipse-before-it-is-made")
click(*screen(p, "shape_apply"))
p = settle(0.8)
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"]) == 1 and len(p["extra"]["sketch_entities"][0]) > 20, f"the ellipse is in the sketch: {p['shape_tool']}")
n_ellipse = len(p["extra"]["sketch_entities"][0])

# the offset inwards: a click in the region
click(*screen(p, "shape_offset"))
settle(0.3)
field("shape_distance", "-3")
click(*screen(probe(), "inside"))
p = settle(0.8)
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"][0]) == 2 * n_ellipse, f"the offset has as many pieces as the ellipse: {len(p['extra']['sketch_entities'][0])} ({p['shape_tool']})")
shot("02-the-ellipse-and-its-offset")

# a wing profile
click(*screen(p, "shape_profile"))
settle(0.3)
field("shape_code", "4412")
field("shape_chord", "70")
click(*screen(probe(), "nose"))
settle(0.4)
shot("03-the-profile-before-it-is-made")
key("Return")
p = settle(0.8)
check(p["shape_tool"]["error"] is None and len(p["extra"]["sketch_entities"][0]) > 2 * n_ellipse + 20, f"the profile is in the sketch: {len(p['extra']['sketch_entities'][0])} ({p['shape_tool']})")
wrong = [e for e in p["extra"]["sketch_entities"][0] if not e.startswith("Arc") and not e.startswith("Line")]
check(not wrong, f"the shapes are arcs (and lines): {wrong[:2]}")
key("Escape")
p = settle(0.4)
check(not p["shape_tool"]["on"], "Esc leaves the tool")
shot("04-the-shapes")
finish()

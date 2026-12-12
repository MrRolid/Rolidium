#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""D174: a click on the round side of a pin opens its panel (the diameter). The panel closes as soon as another tool starts and does not cover the model: the plane of a sketch
(button), a sketch (the key K, although the cursor is in the field of the diameter; the face is round, so the sketch asks for its plane). The tool Pull (button) takes the
selected pin over (D177: Select only selects, Pull pulls what is selected): the pin stays selected and its panel stays, now with the pull."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: side=6.5,-15.706,50;top=8,0,100;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
click(*screen(probe(), "fit_all"))
settle(0.5)


def open_panel(what):
    key("s")
    settle(0.3)
    click(*screen(probe(), "side"))
    p = settle(0.6)
    check("dim_close" in p["widgets"], f"{what}: the panel of the pin is open: {p['face']}")
    return p


p = open_panel("the plane of a sketch")
shot("01-the-panel-of-the-pin")
click(*screen(p, "tb_sketch_plane_at"))
p = settle(0.6)
check("dim_close" not in p["widgets"], "the plane of a sketch closes the panel")
shot("02-sketch-plane")
key("Escape")
settle(0.3)
key("Escape")
settle(0.3)

open_panel("a sketch by K")
key("k")
# the face is round: the sketch asks for its plane
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None or q["extra"]["plane_pick"], "K starts a sketch", 10)
p = settle(0.4)
check("dim_close" not in p["widgets"], f"the sketch closes the panel: {p['status']}")
shot("03-sketch")
key("Escape")
settle(0.3)
key("Escape")
p = wait_for(lambda q: q["extra"]["sketch_plane"] is None and not q["extra"]["plane_pick"], "the sketch is left", 10)

open_panel("the tool Pull")
click(*screen(probe(), "tool_pull"))
p = settle(0.6)
check(p["tool"] == "Pull" and len(p["selection"]) == 1, f"the tool Pull keeps the pin selected: {p['tool']} {p['selection']}")
check("dim_close" in p["widgets"], "the panel of the pin stays for the pull")
shot("04-pull")
finish()

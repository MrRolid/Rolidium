#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Several flat faces pulled together (D171): the top and the right side of a box chosen with Ctrl; the panel stays and says "Faces (2)"; 5 mm with Add moves each face out along
its own normal, one Ctrl+Z takes both back; -3 mm with Cut moves both in."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20;right=40,15,10
from guitest import *


def field(name, text):
    click(*screen(probe(), name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def choose_both():
    key("s")
    settle(0.3)
    click(*screen(probe(), "top"))
    settle(0.4)
    ctrl_click(*screen(probe(), "right"))
    p = settle(0.6)
    check(p["panel_title"] is None and "pull_arrow" not in p["widgets"], f"Select only selects (D177): no panel of a pull: {p['panel_title']}")
    key("p")  # P takes both faces over into Pull
    p = settle(0.6)
    check(len(p["selection"]) == 2, f"two faces are selected: {p['selection']}")
    check(p["panel_title"] == "Faces (2)", f"the panel says how many: {p['panel_title']} {p['panel']}")
    return p


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
check(close(p["bodies"][0]["volume"], 24000.0, 0.5), f"a box of 24000 mm3: {p['bodies'][0]['volume']}")
p = choose_both()
check("pull_arrow" in p["widgets"], "the arrow of the pull stands on the faces")
shot("01-two-faces")
click(*screen(p, "pull_mode_add"))
settle(0.3)
field("panel_field_0", "5")
key("Return")
# each face moves out along its own normal and the faces beside it follow: a box of 45 x 30 x 25
want = 45.0 * 30 * 25
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], want, 0.5), f"both faces went out by 5 mm: {want}", 30)
check(len(p["bodies"]) == 1, f"one body of {p['bodies'][0]['volume']} mm3 (status '{p['status']}')")
shot("02-out")
click(*screen(p, "top"))
settle(0.2)
key("Escape")
settle(0.2)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], 24000.0, 0.5), "one Ctrl+Z takes both back", 30)

p = choose_both()
click(*screen(p, "pull_mode_cut"))
settle(0.3)
field("panel_field_0", "-3")
key("Return")
want = 37.0 * 30 * 17
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], want, 0.5), f"both faces went in by 3 mm: {want}", 30)
check(close(p["bodies"][0]["volume"], want, 0.5), f"{p['bodies'][0]['volume']} mm3 (status '{p['status']}')")
shot("03-in")
finish()

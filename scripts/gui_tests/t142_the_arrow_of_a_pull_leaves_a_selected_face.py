#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Pull: a selected flat face shows an arrow from its middle in the direction of the pull; a drag of the arrow pulls the face (the body grows); one Undo takes it back. A selected
region of a sketch shows its arrow too. Select only selects (D177): there the face and the region have no arrow, and P takes the selection over into Pull."""
# FIXTURE: box 100 60 10; sketch xy 10; circle 50 82 20
# POINTS: top=50,30,10;ring=50,82,10;void=230,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
v0 = p["bodies"][0]["volume"]
click(*screen(p, "top"))
p = settle(0.5)
check(p["tool"] == "Select" and p["face"] is not None and "pull_arrow" not in p["widgets"], f"in Select the selected top face has no arrow: {p['face']} {p['tool']}")
check("P pulls" in p["hint"], f"the status line says that P pulls: {p['hint']}")
key("p")
p = settle(0.5)
check(p["face"] is not None and "pull_arrow" in p["widgets"], f"P keeps the face, and in Pull it shows the arrow of the pull: {p['face']}")
shot("01-the-arrow-of-the-top-face")
ax, ay = screen(p, "pull_arrow")
release = drag(ax, ay, ax, ay - 60)
time.sleep(0.5)
q = probe()
check(q["tool"] == "Pull", f"the drag of the arrow is a pull: {q['tool']}")
shot("02-the-arrow-is-dragged")
release()
p = wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] > v0 + 1, "the pull makes the box higher", 30)
check(p["bodies"][0]["volume"] > v0 + 1, f"the box grew: {v0} -> {p['bodies'][0]['volume']}")
click(*screen(p, "void"))
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo takes the pull back", 30)

# a region of a sketch: no arrow in Select, the arrow after P
key("s")
settle(0.3)
click(*screen(p, "ring"))
p = settle(0.5)
check(len(p["extra"]["regions_selected"]) == 1 and "pull_arrow" not in p["widgets"] and "pull_up_to" not in p["widgets"], f"in Select the region has no arrow and no pull: {p['extra']['regions_selected']}")
key("p")
p = settle(0.5)
check(len(p["extra"]["regions_selected"]) == 1 and "pull_arrow" in p["widgets"], f"the selected region shows the arrow in Pull: {p['extra']['regions_selected']}")
shot("03-the-arrow-of-a-region")
finish()

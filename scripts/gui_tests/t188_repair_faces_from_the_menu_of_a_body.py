#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
""""Repair faces" in the menu of a body (R3-2): the column whose lower wall is a cylinder 0.01 mm off the axis of the upper wall and of the bore. Before the
repair, a circle on the axis cut through the upper part leaves a sliver of the lower wall (0.01 mm thick) standing; the repair puts the lower wall on the axis
(the status line says how many faces moved and by how much) and the same cut takes the wall cleanly. A second repair has nothing to do and says so."""
# FIXTURE: cylinder 20 30 at 0.01 0 0; cylinder 17 7 at 0 0 29; cylinder 20 25 at 0 0 35; combine merge 1 2 3; cylinder 8 70 at 0 0 -5; combine cut 1 2; sketch xy 60; circle 0 0 40
# POINTS: in=14,0,60;wall=0,-20,12
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the column is shown", 60)
v0 = p["bodies"][0]["volume"]
want = math.pi * (20 ** 2 - 8 ** 2) * 20


def cut():
    key("p")
    settle(0.3)
    click(*screen(probe(), "in"))
    settle(0.4)
    type_text("-40")
    settle(0.3)
    key("Return")
    return wait_for(lambda q: not q["busy"] and abs(sum(b["volume"] for b in q["bodies"]) - v0) > 1, "the cut", 90)


# before: the sliver of the lower wall stays
p = cut()
left = sum(b["volume"] for b in p["bodies"])
check(left - want > 1, f"before the repair a sliver stays: {left} vs {want}")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], v0, 0.01), "Undo", 30)
key("Escape")
settle(0.3)
# the menu of the body: Repair faces
right_click(*screen(probe(), "wall"))
p = settle(0.6)
click(*steady("ctx_repair_faces"))
p = wait_for(lambda q: not q["busy"] and "repaired" in q["status"], "the repair", 60)
check("0.0100 mm" in p["status"], f"the status line says how far the faces moved: {p['status']}")
check(not p["status_error"], "a repair that was made is no error (no red, no tone)")
check(close(p["bodies"][0]["volume"], v0, 0.01), "the volume is about the same")
shot("01-repaired")
p = cut()
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 0.01), f"after the repair the cut takes the wall cleanly: {[b['volume'] for b in p['bodies']]}")
shot("02-cut")
# a second repair: nothing to do
right_click(*screen(probe(), "wall"))
settle(0.6)
click(*steady("ctx_repair_faces"))
p = wait_for(lambda q: not q["busy"] and "Nothing to repair" in q["status"], "nothing to repair", 60)
finish()

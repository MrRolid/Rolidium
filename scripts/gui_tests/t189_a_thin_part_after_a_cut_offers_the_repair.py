#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A cut that passes but leaves a thin part along faces that nearly coincide says so and offers "Repair faces and repeat" in the status line (R3-3). The column:
its lower wall is a cylinder whose axis is 0.01 mm off the axis of the upper wall and of the bore; a circle of the radius of the wall on the axis, cut 40 mm
down, leaves a sliver 0.01 mm thick. The button repairs the faces and makes the cut again in its place: one Undo goes back to the column as it was."""
# FIXTURE: cylinder 20 30 at 0.01 0 0; cylinder 17 7 at 0 0 29; cylinder 20 25 at 0 0 35; combine merge 1 2 3; cylinder 8 70 at 0 0 -5; combine cut 1 2; sketch xy 60; circle 0 0 40
# POINTS: in=14,0,60
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the column is shown", 60)
v0 = p["bodies"][0]["volume"]
key("p")
settle(0.3)
click(*screen(probe(), "in"))
settle(0.4)
type_text("-40")
settle(0.3)
key("Return")
p = wait_for(lambda q: not q["busy"] and "status_action" in q["widgets"], "the cut and the offer", 90)
check("0.0100 mm thin" in p["status"] and "nearly coincide" in p["status"], f"the status line says the thin part: {p['status']}")
want = math.pi * (20 ** 2 - 8 ** 2) * 20
check(p["bodies"][0]["volume"] - want > 1.0, "the cut was made and the sliver is there")
shot("01-thin-part")
p = settle(0.4)
click(*screen(p, "status_action"))
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], want, 0.01), "repaired and cut again", 90)
check("were repaired" in p["status"], f"the status line says what the repair did: {p['status']}")
check("status_action" not in p["widgets"], "no offer after the repair")
shot("02-repaired-and-cut")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo goes back to the column", 30)
finish()

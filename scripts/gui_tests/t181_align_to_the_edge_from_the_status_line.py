#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A circle 0.011 mm off the axis of a cylinder, on its top, pulled up: the pull is not made blindly (faces that nearly touch make the calculation unreliable); the
status line says how far off the circle is and offers "Align to the edge". The button aligns the circle and makes the pull: one body of the right volume, and
one Undo takes back both (D178)."""
# FIXTURE: cylinder 10 20; sketch xy 20; circle 0.011 0 20
# POINTS: in=3,2,20
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the cylinder is shown", 60)
v0 = p["bodies"][0]["volume"]
key("p")
settle(0.3)
click(*screen(probe(), "in"))
settle(0.4)
type_text("10")
settle(0.3)
key("Return")
p = wait_for(lambda q: not q["busy"] and "status_action" in q["widgets"], "the refusal with its button", 30)
check("0.0110 mm off its axis" in p["status"], f"the status line says how far off: {p['status']}")
check(close(p["bodies"][0]["volume"], v0, 0.01), "nothing was made")
shot("01-offer")
p = settle(0.4)
click(*screen(p, "status_action"))
want = math.pi * 100 * 30
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], want, 0.01), "aligned and pulled into one body", 30)
check("aligned" in p["status"] or "Added" in p["status"], f"the status line: {p['status']}")
shot("02-aligned")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo takes back both", 30)
c = p["sketches"][0]["circles"][0]
check(abs(c["c2"][0] - 0.011) < 1e-9, f"the circle is back where it was drawn: {c}")
finish()

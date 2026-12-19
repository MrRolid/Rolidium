#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A cut that fails on faces of a body that nearly coincide offers "Repair faces" in the status line (R3-2). The column: its lower wall is a cylinder whose axis
is 0.01 mm off the axis of the upper wall and of the bore. The generic column makes the kernel leave a sliver rather than fail, so the test switch makes a cut of a
body with such faces fail (as the cuts of a model of the author did); the offer, the repair and the cut made after it are the real ones. One Undo takes back both."""
# FIXTURE: cylinder 20 30 at 0.01 0 0; cylinder 17 7 at 0 0 29; cylinder 20 25 at 0 0 35; combine merge 1 2 3; cylinder 8 70 at 0 0 -5; combine cut 1 2; sketch xy 60; circle 0 0 40
# POINTS: in=14,0,60
# ENV: ROLIDIUM_TEST_NEAR_FACES_FAIL=1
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
p = wait_for(lambda q: not q["busy"] and "status_action" in q["widgets"], "the failure and the offer", 90)
check("nearly coincide" in p["status"] and "Repair faces" in p["status"], f"the status line offers the repair: {p['status']}")
check(close(p["bodies"][0]["volume"], v0, 0.01), "nothing was made")
shot("01-offer")
p = settle(0.4)
click(*screen(p, "status_action"))
want = math.pi * (20 ** 2 - 8 ** 2) * 20
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], want, 0.01), "repaired and cut", 90)
check("were repaired" in p["status"], f"the status line says what the repair did: {p['status']}")
shot("02-repaired-and-cut")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo takes back both", 30)
finish()

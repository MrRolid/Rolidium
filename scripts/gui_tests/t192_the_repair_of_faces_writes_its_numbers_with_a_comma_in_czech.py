#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The numbers of the messages in the language of the window (R3-6): t187 in Czech. The message of Repair faces wrote "0.0099 mm" and "-3.379 mm3" in the
Czech window; the move and the change of the volume are written with the decimal comma now, and no number of the status line has a decimal point. The offer,
the repair and the cut made after it are the real ones (the test switch makes the first cut fail, as in t187)."""
# FIXTURE: cylinder 20 30 at 0.01 0 0; cylinder 17 7 at 0 0 29; cylinder 20 25 at 0 0 35; combine merge 1 2 3; cylinder 8 70 at 0 0 -5; combine cut 1 2; sketch xy 60; circle 0 0 40
# POINTS: in=14,0,60
# ENV: ROLIDIUM_TEST_NEAR_FACES_FAIL=1
# SETTINGS: language=cs
from guitest import *
import re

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
check(close(p["bodies"][0]["volume"], v0, 0.01), "nothing was made")
shot("01-offer")
p = settle(0.4)
click(*screen(p, "status_action"))
want = math.pi * (20 ** 2 - 8 ** 2) * 20
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], want, 0.01), "repaired and cut", 90)
status = p["status"]
print("status:", status)
# "... (posunuto nejvy\u0161e o 0,0100 mm), objem se zm\u011bnil o -0,123 mm3": decimal commas, no decimal point between digits
check(re.search(r"\d,\d+ mm", status) is not None, f"the move is written with a decimal comma: {status}")
check(re.search(r"-?\d,\d+ mm3", status) is not None, f"the change of the volume is written with a decimal comma: {status}")
check(re.search(r"\d\.\d", status) is None, f"no number has a decimal point: {status}")
shot("02-repaired-and-cut")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo takes back both", 30)
finish()

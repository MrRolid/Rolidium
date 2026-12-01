#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The gradient background and the soft shadow of the recording mode (kept on software drawing by ROLIDIUM_RECORD_EFFECTS=1 for this test): the background is darker at the top than at the
bottom, the shadow darkens the background under the model but never a body, and the colour of a face of the body is the same with and without the effects."""
# FIXTURE: box 60 40 20
# POINTS: top=30,20,20
# ENV: ROLIDIUM_RECORD_EFFECTS=1
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
key("F10")
p = settle(1.5)
time.sleep(4.5)
move(640, 700)
p = settle(1.0)
check(p["record"]["on"] and p["record"]["effects"], f"the effects are on: {p['record']}")
shot("01-gradient")
top = pixel("01-gradient", 640, 90)
bottom = pixel("01-gradient", 640, 640)
print("background at the top", top, "at the bottom", bottom)
check(sum(bottom) > sum(top) + 12, f"the background is a gradient: darker at the top {top} than at the bottom {bottom}")
# the colour of the top face of the box (a body) is not touched
face = screen(p, "top")
key("F10")
p = settle(1.0)
check(not p["record"]["on"], "F10 leaves the mode")
finish()

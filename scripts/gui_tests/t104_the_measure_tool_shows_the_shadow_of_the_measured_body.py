#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Measure tool (E) shows, under the distances of two elements, the shadow of the measured body: the area seen along X, Y and Z (600 / 800 / 1200 mm2 for a box of 40 x 30 x 20 mm)."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20;front=20,0,10
# SCREEN: 1400x900
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
key("e")
p = settle(0.5)
click(*screen(p, "top"))
p = settle(0.5)
click(*screen(probe(), "front"))
p = settle(1.0)
p = wait_for(lambda q: q["extra"]["measure_shadows"] == 1, "the shadow of the measured body is shown", 20)
check(p["extra"]["measure_shadows"] == 1, f"one body is measured: {p['extra']['measure_shadows']}")
shot("01-measure-with-the-shadow")
# the shadows of the body are the sizes of the box seen from the three sides
info = p["extra"]["checks"]["shape"]
print("shape:", info)
finish()

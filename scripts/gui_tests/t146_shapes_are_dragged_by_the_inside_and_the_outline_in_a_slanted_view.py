#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The same as t145 with the sketch seen at a slant (the view does not turn to the sketch): the shapes move by the distance of the drag in the plane, the arrow of the
plane does not take the press at its foot, and the grips of the size still work (D170)."""
# FIXTURE: box 200 120 10; sketch top; circle 100 60 40; rect 130 40 170 80; ellipse rx 25 ry 12 center 45 60
# POINTS: top=190,110,10;void=195,5,10;c_in=100,52,10;c_in_to=94,62,10;c_out=114.142,74.142,10;c_out_to=108.142,84.142,10;cq=120,60,10;cq_to=125,60,10;r_in=162,48,10;r_in_to=156,58,10;r_out=137,40,10;r_out_to=131,50,10;rc=170,80,10;rc_to=175,85,10;e_in=38,62,10;e_in_to=32,72,10;e_out=62.678,68.485,10;e_out_to=56.678,78.485,10
# SETTINGS: auto_turn_view=false
from guitest import *

time.sleep(1.0)
focus_app_window()
shape_drag_checks("slanted")
finish()

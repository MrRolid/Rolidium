#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Two tubes 60/40 mm on one axis with a gap of 5 mm between their ends (D172). With the Loft tool the two ends facing each other are clicked (the view turned so that each is
seen); the direct join with Add makes one tube of the two: one body of the ring times the whole length (105 mm), from 0 to 105. One Ctrl+Z gives the two tubes back."""
# FIXTURE: cylinder 30 50 name A; hole points 0 0 50 diameter 40 through body 1; cylinder 30 50 at 0 0 55 name B; hole points 0 0 105 diameter 40 through body 2
# POINTS: a0=-21.651,-12.500,50;b0=-21.651,-12.500,55;a1=-17.678,-17.678,50;b1=-17.678,-17.678,55;a2=-12.500,-21.651,50;b2=-12.500,-21.651,55;a3=-6.470,-24.148,50;b3=-6.470,-24.148,55;a4=0.000,-25.000,50;b4=0.000,-25.000,55;a5=6.470,-24.148,50;b5=6.470,-24.148,55;a6=12.500,-21.651,50;b6=12.500,-21.651,55;a7=17.678,-17.678,50;b7=17.678,-17.678,55;a8=21.651,-12.500,50;b8=21.651,-12.500,55;a9=24.148,-6.470,50;b9=24.148,-6.470,55;a10=25.000,0.000,50;b10=25.000,0.000,55;a11=24.148,6.470,50;b11=24.148,6.470,55;a12=21.651,12.500,50;b12=21.651,12.500,55
from guitest import *

RING = math.pi / 4 * (60.0 ** 2 - 40.0 ** 2)

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*steady("fit_all"))
settle(0.8)
key("l")
p = settle(0.5)
check(p["tool"] == "Loft", f"the Loft tool: {p['tool']}")
# a little above the gap: the end of the lower tube is seen
middle_drag(640, 400, 640, 335)
settle(0.6)
x, y = hover_normal([f"a{k}" for k in range(13)], [0.0, 0.0, 1.0])
click(x, y)
settle(0.6)
check(probe()["extra"]["tool_state"]["loft"] == 1, "the end of the lower tube is the first profile")
# a little below the gap: the end of the upper tube is seen
middle_drag(640, 400, 640, 335)
settle(0.8)
x, y = hover_normal([f"b{k}" for k in range(13)], [0.0, 0.0, -1.0])
click(x, y)
settle(0.6)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None, "the body of the join is in the preview", 60)
t = p["extra"]["tool_state"]
check(t["loft"] == 2 and not t["loft_tangent"], f"two profiles, the direct join: {t}")
check(abs(t["loft_shown"] - RING * 5.0) < 1e-4 * RING * 5.0, f"the preview is the ring 5 mm long: {t['loft_shown']}")
click(*screen(p, "loft_mode_add"))
settle(0.5)
click(*screen(probe(), "loft_apply"))
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1, "the two tubes and the join are one body", 60)
b = p["bodies"][0]
want = RING * 105.0
check(abs(b["volume"] - want) < 1e-4 * want, f"one tube of 105 mm: {b['volume']} against {want:.1f} (status '{p['status']}')")
check(abs(b["bbox"][2]) < 1e-3 and abs(b["bbox"][5] - 105.0) < 1e-3, f"from 0 to 105: {b['bbox']}")
key("Escape")
settle(0.3)
click(*steady("fit_all"))
settle(1.0)
shot("01-one-tube")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 2, "one Ctrl+Z gives the two tubes back", 30)
finish()

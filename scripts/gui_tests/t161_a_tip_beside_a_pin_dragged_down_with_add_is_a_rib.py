#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D174): a pin (a full cylinder 34 x 100) with a star of six tips (diameters 50 and 28) on its top, trimmed against the outline of the top. The tool Pull,
a click on one tip, the mode Add and a drag of the arrow DOWN along the pin with the mouse: the preview is blue (it adds), and the result is a rib that shares the round face of the
pin, one body with it, as deep as the drag showed."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: top=8,0,100;c=0,0,100;t0=15.007,5.433,100;t2=15.007,-5.433,100;t4=2.798,15.713,100;t6=12.208,10.280,100;t8=-12.208,10.280,100;t10=-2.798,15.713,100;t12=-15.007,-5.433,100;t14=-15.007,5.433,100;t16=-2.798,-15.713,100;t18=-12.208,-10.280,100;t20=12.208,-10.280,100;t22=2.798,-15.713,100;r0=21,0,100;void=150,150,0
from guitest import *
from pin_star import make_tips, tip_area, drag_tip_down

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
v0 = p["bodies"][0]["volume"]
make_tips()
key("p")
settle(0.3)
click(*screen(probe(), "r0"))
p = settle(0.6)
check(len(p["extra"]["regions_selected"]) == 1 and "pull_arrow" in p["widgets"], f"the tip is chosen and shows its arrow: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_add"))
settle(0.3)
d = drag_tip_down("01-dragged-down")
p = wait_for(lambda q: not q["busy"] and sum(x["volume"] for x in q["bodies"]) > v0 + 1.0, "the rib is made", 60)
b = p["bodies"][0]
want = v0 + tip_area() * abs(d)
check(len(p["bodies"]) == 1, f"one body of the pin and the rib: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
check(close(b["volume"], want, 1e-4 * want), f"the rib is the tip times the {abs(d)} mm of the drag: {b['volume']} against {want:.3f}")
check(b["bbox"][5] < 100.0 + 1e-3 and b["bbox"][2] > -1e-3, f"the rib runs down along the pin, not up: {b['bbox']}")
check(not p["status_error"], f"no error: {p['status']}")
shot("02-the-rib")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(sum(x["volume"] for x in q["bodies"]), v0, 0.5), "one Ctrl+Z takes the rib back", 30)
check(p["sketches"] and p["sketches"][0]["regions"] == 6, f"the tip is in the sketch again: {p['sketches']}")
finish()

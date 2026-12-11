#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D174): a tip beside a pin pulled down along the pin with the mouse in the mode Auto (the default): Auto removes only where the volume reaches into the
body; the tip does not, so it adds a rib, one body with the pin, and no word of nothing to remove."""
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
check(p["extra"]["pull_mode"] == "Auto", f"the mode is Auto: {p['extra']['pull_mode']}")
d = drag_tip_down("01-dragged-down-in-auto")
p = wait_for(lambda q: not q["busy"] and (sum(x["volume"] for x in q["bodies"]) > v0 + 1.0 or q["status_error"]), "the rib is made", 60)
want = v0 + tip_area() * abs(d)
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 1e-4 * want), f"one body of the pin and a rib {abs(d)} mm deep: {[x['volume'] for x in p['bodies']]} against {want:.3f} (status '{p['status']}')")
check("nothing to remove" not in p["status"] and not p["status_error"], f"no word of nothing to remove: {p['status']}")
shot("02-the-rib-in-auto")
finish()

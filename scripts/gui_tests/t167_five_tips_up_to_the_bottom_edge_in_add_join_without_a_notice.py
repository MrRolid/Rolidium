#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Five regions at once (D175): the pin with a star of six tips on its top, five tips chosen with Ctrl, the mode Add and "Up to" the bottom edge of the pin: one body of
the pin and five ribs down to its bottom, and the status line says no error (no join with a tolerance, no red text)."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: top=8,0,100;c=0,0,100;t0=15.007,5.433,100;t2=15.007,-5.433,100;t4=2.798,15.713,100;t6=12.208,10.280,100;t8=-12.208,10.280,100;t10=-2.798,15.713,100;t12=-15.007,-5.433,100;t14=-15.007,5.433,100;t16=-2.798,-15.713,100;t18=-12.208,-10.280,100;t20=12.208,-10.280,100;t22=2.798,-15.713,100;r0=21,0,100;r60=10.5,18.187,100;r120=-10.5,18.187,100;r180=-21,0,100;r240=-10.5,-18.187,100;bottom_edge=6.5,-15.706,0;void=150,150,0
from guitest import *
from pin_star import make_tips, tip_area

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
v0 = p["bodies"][0]["volume"]
make_tips()
click(*screen(probe(), "fit_all"))
settle(0.6)
key("p")
settle(0.3)
click(*screen(probe(), "r0"))
settle(0.4)
for r in ["r60", "r120", "r180", "r240"]:
    ctrl_click(*screen(probe(), r))
    settle(0.4)
p = settle(0.4)
check(len(p["extra"]["regions_selected"]) == 5, f"five tips are chosen: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_add"))
p = settle(0.3)
click(*screen(p, "pull_up_to"))
p = settle(0.4)
check(p["extra"]["up_to"], "Up to waits for the target")
shot("01-five-tips-up-to")
click(*screen(p, "bottom_edge"))
p = settle(1.0)
p = wait_for(lambda q: not q["busy"] and abs(sum(x["volume"] for x in q["bodies"]) - v0) > 1.0, "the ribs are made", 90)
want = v0 + 5 * tip_area() * 100.0
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 1e-4 * want), f"one body of the pin and five ribs, {want:.2f} mm3: {[x['volume'] for x in p['bodies']]}")
check(not p["status_error"], f"no error in the status line: '{p['status']}'")
check("tolerance" not in p["status"], f"no join with a tolerance: '{p['status']}'")
shot("02-five-ribs")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D174): a tip beside a pin, the mode Add, the button Up to (lit while it waits, the status line asks for the target) and a click on the bottom edge
of the pin: a rib down to the bottom of the pin, one body with the volume of the pin and the tip times 100 mm. Then another tip in Auto up to a point of the round side at
half height: a rib down to 50 mm, still one body, and no word of nothing to remove. Then a third tip in Add up to a vertex at the bottom (where the side of the first rib
meets the round side of the pin): a rib down to the bottom."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: top=8,0,100;c=0,0,100;t0=15.007,5.433,100;t2=15.007,-5.433,100;t4=2.798,15.713,100;t6=12.208,10.280,100;t8=-12.208,10.280,100;t10=-2.798,15.713,100;t12=-15.007,-5.433,100;t14=-15.007,5.433,100;t16=-2.798,-15.713,100;t18=-12.208,-10.280,100;t20=12.208,-10.280,100;t22=2.798,-15.713,100;r0=21,0,100;r1=-10.5,18.187,100;r2=-10.5,-18.187,100;bottom_edge=6.5,-15.706,0;seam=17,0,0;side=6.5,-15.706,50;corner=16.334,-4.711,0;void=150,150,0
from guitest import *
from pin_star import make_tips, tip_area

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
v0 = p["bodies"][0]["volume"]
make_tips()
# the whole pin in the view: its bottom edge is clicked
click(*screen(probe(), "fit_all"))
settle(0.6)
key("p")
settle(0.3)
rib = tip_area() * 100.0


def up_to(region, mode, target, n, what):
    click(*screen(probe(), region))
    p = settle(0.6)
    check(len(p["extra"]["regions_selected"]) == 1, f"{what}: the tip is chosen: {p['extra']['regions_selected']}")
    click(*screen(p, f"pull_mode_{mode}"))
    p = settle(0.3)
    check("pull_up_to_lit" not in p["widgets"], f"{what}: Up to is not lit before the click")
    click(*screen(p, "pull_up_to"))
    p = settle(0.4)
    check(p["extra"]["up_to"] and "pull_up_to_lit" in p["widgets"], f"{what}: Up to waits for the target and is lit")
    check(p["status"].startswith("Up to: click"), f"{what}: the status line asks for the target: {p['status']}")
    shot(f"{n}-up-to-waits-{mode}")
    click(*screen(p, target))
    p = settle(1.0)
    p = wait_for(lambda q: not q["busy"] and abs(sum(x["volume"] for x in q["bodies"]) - v0) > 1.0, f"{what}: the rib is made", 60)
    check("pull_up_to_lit" not in p["widgets"] and not p["extra"]["up_to"], f"{what}: Up to is out after the target")
    return p


p = up_to("r0", "add", "bottom_edge", "01", "Add up to the bottom edge")
want = v0 + rib
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 1e-4 * want), f"Add up to the bottom edge: one body of {want:.2f} mm3: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
check(abs(p["bodies"][0]["bbox"][2]) < 1e-3 and abs(p["bodies"][0]["bbox"][5] - 100.0) < 1e-3, f"from the bottom to the top: {p['bodies'][0]['bbox']}")
check(p["sketches"] and p["sketches"][0]["regions"] == 5, f"the tip is used: {p['sketches']}")
shot("02-rib-to-the-bottom-edge")

v1 = p["bodies"][0]["volume"]
p = up_to("r1", "auto", "side", "03", "Auto up to a point on the side at half height")
# a point of the round side: the rib goes down to its height (50 mm)
want = v1 + tip_area() * 50.0
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 1e-3 * want), f"Auto up to a point at 50 mm: one body of {want:.2f}: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
check("nothing to remove" not in p["status"], f"no word of nothing to remove: {p['status']}")
shot("04-rib-to-half-height")

v2 = p["bodies"][0]["volume"]
p = up_to("r2", "add", "corner", "05", "Add up to a vertex at the bottom")
want = v2 + rib
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], want, 1e-4 * want), f"Add up to a vertex at the bottom: one body of {want:.2f}: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
shot("06-rib-to-a-vertex")
finish()

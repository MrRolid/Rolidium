#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""D174: a pin 34 x 100, a sketch on a plane at 40 mm with a circle larger than the pin. The tool Pull, a click on the ring outside the pin, the mode Cut and a drag of the arrow up
with the mouse: the slice is cut out and the pin falls into two bodies (the sum of the volumes is the pin less the slice); the status line says into how many; one Ctrl+Z
gives the whole pin back."""
# FIXTURE: cylinder 17 100 name Pin; sketch xy 40; circle 0 0 60
# POINTS: ring=9,-25,40;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
v0 = p["bodies"][0]["volume"]
click(*screen(p, "fit_all"))
settle(0.5)
key("p")
settle(0.3)
click(*screen(probe(), "ring"))
p = settle(0.6)
check(len(p["extra"]["regions_selected"]) == 1 and "pull_arrow" in p["widgets"], f"the ring is chosen: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_cut"))
p = settle(0.3)
ax, ay = screen(p, "pull_arrow")
release = drag(ax, ay, ax, ay - 40, steps=16)
time.sleep(0.6)
q = probe()
d = q["extra"]["pull_distance"]
check(d is not None and 1.0 < abs(d) < 55.0, f"the drag is a cut of a slice: {d}")
shot("01-the-slice")
release()
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 2, "the pin falls into two bodies", 60)
slice_ = math.pi * 17 * 17 * abs(d)
total = sum(x["volume"] for x in p["bodies"])
check(len(p["bodies"]) == 2 and close(total, v0 - slice_, 1e-4 * v0), f"two bodies, the pin less a slice of {abs(d)} mm: {[x['volume'] for x in p['bodies']]} against {v0 - slice_:.3f}")
check("divided" in p["status"] and "2" in p["status"] and not p["status_error"], f"the status line says into how many: {p['status']}")
check(any(x["name"] == "Pin" for x in p["bodies"]), f"the larger part is still the pin: {[x['name'] for x in p['bodies']]}")
shot("02-two-bodies")
key("Escape")
settle(0.3)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1, "one Ctrl+Z", 30)
check(close(p["bodies"][0]["volume"], v0, 0.5), f"the whole pin is back: {p['bodies'][0]['volume']}")
finish()

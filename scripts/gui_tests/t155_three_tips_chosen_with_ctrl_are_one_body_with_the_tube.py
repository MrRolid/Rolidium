#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Three ribs at once (D172): a tube 34/30 mm, 100 mm long, with a star of six tips (diameters 50 and 28) on its end, trimmed against the outline of the tube. Three tips chosen
with Ctrl and pulled down along the tube by 100 mm with Add are one body with the tube (the volume of the tube and three tips times 100, from the bottom of the tube to its end);
one Ctrl+Z takes all three back."""
# FIXTURE: cylinder 17 100 name Tube; hole points 0 0 100 diameter 30 through
# POINTS: top=16,0,100;c=0,0,100;t0=15.007,5.433,100;t1=12.902,6.577,100;t2=15.007,-5.433,100;t3=12.902,-6.577,100;t4=2.798,15.713,100;t5=0.755,14.462,100;t6=12.208,10.280,100;t7=12.147,7.885,100;t8=-12.208,10.280,100;t9=-12.147,7.885,100;t10=-2.798,15.713,100;t11=-0.755,14.462,100;t12=-15.007,-5.433,100;t13=-12.902,-6.577,100;t14=-15.007,5.433,100;t15=-12.902,6.577,100;t16=-2.798,-15.713,100;t17=-0.755,-14.462,100;t18=-12.208,-10.280,100;t19=-12.147,-7.885,100;t20=12.208,-10.280,100;t21=12.147,-7.885,100;t22=2.798,-15.713,100;t23=0.755,-14.462,100;r0=21,0,100;r1=-10.5,18.187,100;r2=-10.5,-18.187,100
from guitest import *


def field(name, text):
    click(*screen(probe(), name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def tip_area(ro=25.0, ri=14.0, n=6, rc=17.0):
    """The area of one tip outside the circle of radius rc: the triangle of the tip and the two crossings, less the segment of the disc beyond their chord."""
    tip = (ro, 0.0)
    a = math.pi / n
    c = (ri * math.cos(a), ri * math.sin(a))
    lo, hi = 0.0, 1.0
    for _ in range(80):
        m = (lo + hi) / 2
        p = (tip[0] + m * (c[0] - tip[0]), tip[1] + m * (c[1] - tip[1]))
        if math.hypot(*p) > rc:
            lo = m
        else:
            hi = m
    q = (tip[0] + lo * (c[0] - tip[0]), tip[1] + lo * (c[1] - tip[1]))
    tri = abs(q[1]) * (tip[0] - q[0])
    th = 2 * math.atan2(q[1], q[0])
    seg = rc * rc / 2 * (th - math.sin(th))
    return tri - seg


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube is shown", 60)
v0 = p["bodies"][0]["volume"]
check(close(v0, math.pi * (17 ** 2 - 15 ** 2) * 100, 0.5), f"the tube: {v0}")
# the end of the tube is a ring 2 mm wide: closer, so that a click finds it
scroll(4, *screen(p, "c"))
p = settle(0.8)
click(*screen(p, "top"))
settle(0.4)
key("k")
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the end of the tube is open", 10)
click(*screen(probe(), "tb_shapes"))
settle(0.4)
click(*screen(probe(), "tb_shape_star"))
settle(0.3)
field("shape_tips", "6")
field("shape_outer", "25")
field("shape_inner", "14")
field("shape_angle", "0")
click(*screen(probe(), "c"))
settle(0.8)
key("Escape")
settle(0.3)
key("Escape")
settle(0.3)
click(*screen(probe(), "tb_trim"))
settle(0.4)
for k in range(24):
    click(*screen(probe(), f"t{k}"))
    settle(0.3)
p = settle(0.6)
s = p["sketches"][0]
check(s["regions"] == 6, f"the six tips outside the tube are six regions: {s}")
click(*screen(probe(), "tb_trim"))
settle(0.3)
click(*screen(probe(), "tb_finish"))
p = wait_for(lambda q: q["extra"]["sketch_plane"] is None, "the sketch is left", 10)
shot("01-six-tips")

key("s")
settle(0.3)
click(*screen(probe(), "r0"))
settle(0.4)
ctrl_click(*screen(probe(), "r1"))
settle(0.4)
ctrl_click(*screen(probe(), "r2"))
settle(0.6)
key("p")  # Select only selects (D177): P takes the three regions over into Pull
p = settle(0.6)
check(len(p["extra"]["regions_selected"]) == 3, f"three tips are chosen: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_add"))
settle(0.3)
field("panel_field_0", "-100")
key("Return")
want = v0 + 3 * tip_area() * 100.0
p = wait_for(lambda q: not q["busy"] and sum(x["volume"] for x in q["bodies"]) > v0 + 1.0, "the ribs are made", 60)
b = p["bodies"][0]
check(len(p["bodies"]) == 1 and close(b["volume"], want, 1e-4 * want), f"one body of the tube and three ribs, {want:.1f} mm3: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
check(abs(b["bbox"][2]) < 1e-3 and abs(b["bbox"][5] - 100.0) < 1e-3, f"the ribs run down along the tube: {b['bbox']}")
check("separate" not in p["status"], f"no word of a separate body: {p['status']}")
shot("02-three-ribs")
key("Escape")
settle(0.3)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1 and close(q["bodies"][0]["volume"], v0, 0.5), "one Ctrl+Z takes the three ribs back", 30)
s = p["sketches"][0] if p["sketches"] else {}
check(s.get("regions") == 6, f"the six tips are there again: {s}")
finish()

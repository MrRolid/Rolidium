#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D171, D172): a star of six tips on the end of a tube (60 mm outside, 40 mm bore). Trim cuts the star against the outline of the tube in the plane of
the sketch (the edges of the end face): each click removes the piece of a side of a tip inside the outer outline. The star falls apart into its six tips, the outline that cut
stays in the sketch as a copy (one circle) and is not trimmed; the six tips outside are six regions. One of them pulled down along the tube by 37 mm with Add is a rib of the
tube: one body, with the volume of the tube and of the tip times 37, from the bottom of the tube to its end (the rib shares the round face of the tube; D172: Add goes the way
it is pulled when the region lies beside the body)."""
# FIXTURE: cylinder 30 37 name Tube; hole points 0 0 37 diameter 40 through
# POINTS: top=25,0,37;c=0,0,37;t0=25.425,10.479,37;t1=21.788,16.779,37;t2=3.637,27.258,37;t3=-3.637,27.258,37;t4=-21.788,16.779,37;t5=-25.425,10.479,37;t6=-25.425,-10.479,37;t7=-21.788,-16.779,37;t8=-3.637,-27.258,37;t9=3.637,-27.258,37;t10=21.788,-16.779,37;t11=25.425,-10.479,37;r0=38,0,37;on_outline=0,30,37
from guitest import *


def field(name, text):
    click(*screen(probe(), name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def tip_area(ro=45.0, ri=25.0, n=6, rc=30.0):
    """The area of one tip outside the circle of radius rc: the triangle of the tip and the two crossings, less the segment of the disc beyond their chord."""
    tip = (ro, 0.0)
    a = math.pi / n
    c = (ri * math.cos(a), ri * math.sin(a))
    # the crossing of the side tip-c with the circle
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
click(*screen(p, "top"))
settle(0.4)
key("k")
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the end of the tube is open", 10)
click(*screen(probe(), "tb_shapes"))
settle(0.4)
click(*screen(probe(), "tb_shape_star"))
settle(0.3)
field("shape_tips", "6")
field("shape_outer", "45")
field("shape_inner", "25")
field("shape_angle", "0")
click(*screen(probe(), "c"))
p = settle(0.8)
check(len(p["sketches"]) == 1 and p["sketches"][0]["shapes"] == 1, f"the star is one shape: {p['sketches']}")
key("Escape")
settle(0.3)
key("Escape")
settle(0.3)
shot("01-the-star-on-the-tube")

click(*screen(probe(), "tb_trim"))
p = settle(0.4)
check(p["extra"]["trim"]["on"], "Trim is on")
# the preview over a side of a tip shows the piece up to the outline
move(*screen(p, "t0"))
p = settle(0.5)
check(p["extra"]["trim"]["preview"] is not None, f"the preview shows the piece that would go: {p['extra']['trim']}")
shot("02-the-preview")
for k in range(12):
    click(*screen(probe(), f"t{k}"))
    settle(0.4)
p = settle(0.6)
s = p["sketches"][0]
check(s["outline"] == 1, f"the outer outline that cut stays in the sketch as one copy: {s}")
check(s["regions"] == 6, f"the six tips outside the tube are six regions: {s}")
check(s["shapes"] == 7, f"the star fell apart into six tips (and the outline): {s}")
check("outline" in p["status"], f"the status says the outline is kept: {p['status']}")
# the outline is not trimmed
n0 = s["pieces"]
click(*screen(probe(), "on_outline"))
p = settle(0.5)
check(p["sketches"][0]["pieces"] == n0, f"a click on the outline trims nothing: {p['sketches'][0]}")
shot("03-six-tips")
click(*screen(probe(), "tb_trim"))
settle(0.3)

# leave the sketch; one tip pulled down along the tube is a rib
click(*screen(probe(), "tb_finish"))
p = wait_for(lambda q: q["extra"]["sketch_plane"] is None, "the sketch is left", 10)
key("s")
settle(0.3)
click(*screen(probe(), "r0"))
settle(0.6)
key("p")  # Select only selects (D177): P takes the region over into Pull
p = settle(0.6)
check(len(p["extra"]["regions_selected"]) == 1, f"the tip is selected: {p['extra']['regions_selected']}")
click(*screen(p, "pull_mode_add"))
settle(0.3)
field("panel_field_0", "-37")
key("Return")
want = v0 + tip_area() * 37.0
p = wait_for(lambda q: not q["busy"] and sum(x["volume"] for x in q["bodies"]) > v0 + 1.0, "the rib is made", 30)
b = p["bodies"][0]
check(len(p["bodies"]) == 1 and close(b["volume"], want, 1e-4 * want), f"one body of the tube and the rib, {want:.1f} mm3: {[x['volume'] for x in p['bodies']]} (status '{p['status']}')")
check(abs(b["bbox"][2]) < 1e-3 and abs(b["bbox"][5] - 37.0) < 1e-3, f"the rib runs down along the tube, not above its end: {b['bbox']}")
check("edge" not in p["status"] and "separate" not in p["status"], f"no word of a separate body: {p['status']}")
s = p["sketches"][0] if p["sketches"] else {}
check(s.get("outline") == 1 and s.get("regions") == 5, f"the outline stays in the sketch for the other tips (five regions left): {s}")
shot("04-a-rib")
finish()

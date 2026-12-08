#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report: a tube of four faces, 60 mm outside, a bore of 40 mm, 37 mm high. Its outer face is selected and 100 mm is typed in the field of the diameter of the panel:
the tube is 100 mm outside (it was "The operation produced an invalid solid": the outside of a tube was taken for a hole, because the axis of a tube lies in its bore, and the larger
diameter cut the whole tube away). Then 45 mm: the volume is the one of the formula both times, and the bore stays 40 mm. A diameter of 30 mm is refused with the reason and the limit."""
# FIXTURE: cylinder 30 37 name Tube; hole points 0 0 37 diameter 40 through
# POINTS: s0=30,0,18.5;s1=21.21,-21.21,18.5;s2=0,-30,18.5;s3=-21.21,-21.21,18.5;s4=21.21,21.21,18.5;s5=-30,0,18.5
from guitest import *
import math


def tube(outer):
    return math.pi * ((outer / 2) ** 2 - 20.0 ** 2) * 37.0


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube is shown", 60)
b = p["bodies"][0]
check(b["faces"] == 4 and close(b["volume"], tube(60.0), 1.0), f"a tube of four faces, 60 mm outside and 40 mm inside: {b['faces']} faces, {b['volume']} mm3")
def set_diameter(text):
    click(*screen(probe(), "panel_field_0"))
    key("a", ctrl=True)
    type_text(text)
    key("Return")


def outer_face(diameter):
    """Moves the pointer over the body until the round face under it is the outside of `diameter` mm, clicks it."""
    q = probe()
    vx, vy, vw, vh = q["viewport"]
    for fy in [0.62, 0.56, 0.68, 0.5, 0.74]:
        for fx in [0.5, 0.44, 0.56, 0.38, 0.62, 0.32, 0.68]:
            move(vx + vw * fx, vy + vh * fy)
            time.sleep(0.3)
            h = probe().get("hover")
            if not (h and h["kind"] == "Cylinder"):
                continue
            click(vx + vw * fx, vy + vh * fy)
            q = settle(0.5)
            if q["face"] and q["face"].get("diameter") and close(q["face"]["diameter"], diameter, 0.01):
                return q
            key("Escape")
            settle(0.3)
    check(False, f"the outer face of {diameter} mm was not found under the pointer")
    return probe()


# 60 -> 100 mm
x, y = hover_cylinder(probe(), [f"s{k}" for k in range(6)])
click(x, y)
p = settle(0.6)
check(p["face"] and close(p["face"]["diameter"], 60.0, 0.01), f"the outer face of 60 mm is selected: {p['face']}")
set_diameter("100")
p = wait_for(lambda q: not q["busy"] and (q["status_error"] or abs(q["bodies"][0]["volume"] - tube(100.0)) < 2.0), "the tube is 100 mm outside", 60)
b = p["bodies"][0]
check(not p["status_error"], f"the change to 100 mm is made: {p['status']}")
check(close(b["volume"], tube(100.0), 2.0) and b["faces"] == 4, f"the volume is that of a tube of 100 mm with a bore of 40 mm ({tube(100.0):.0f} mm3): {b['volume']}, {b['faces']} faces")
shot("01-100-mm")
key("Escape")
settle(0.4)
click(*steady("fit_all"))
settle(0.8)

# 100 -> 45 mm
p = outer_face(100.0)
set_diameter("45")
p = wait_for(lambda q: not q["busy"] and (q["status_error"] or abs(q["bodies"][0]["volume"] - tube(45.0)) < 2.0), "the tube is 45 mm outside", 60)
b = p["bodies"][0]
check(not p["status_error"], f"the change to 45 mm is made: {p['status']}")
check(close(b["volume"], tube(45.0), 2.0) and b["faces"] == 4, f"the volume is that of a tube of 45 mm with a bore of 40 mm ({tube(45.0):.0f} mm3): {b['volume']}, {b['faces']} faces")
shot("02-45-mm")

# a diameter inside the bore is refused with the reason and the limit
key("Escape")
settle(0.4)
click(*steady("fit_all"))
settle(0.8)
outer_face(45.0)
set_diameter("30")
p = wait_for(lambda q: not q["busy"] and q["status_error"], "30 mm is refused", 60)
check("40 mm" in p["status"], f"the message says why, with the limit: {p['status']}")
check(close(p["bodies"][0]["volume"], tube(45.0), 2.0), "and the tube is as it was")
shot("03-refused")
# Undo takes the changes back one by one
key("Escape")
settle(0.3)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and abs(q["bodies"][0]["volume"] - tube(100.0)) < 2.0, "Undo: 100 mm again", 30)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and abs(q["bodies"][0]["volume"] - tube(60.0)) < 2.0, "Undo: 60 mm again", 30)
finish()

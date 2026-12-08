#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An elbow with the Loft tool: two tubes 60/40 mm whose axes are square to each other and meet, their ends 80 mm from where they meet. The ring ends of the two tubes are clicked as
the profiles; with "Tangent" the preview follows the arc (with "Directly" it runs straight between the two ends), and Apply makes the elbow: 197 392 mm3 (the ring times a quarter of a
circle of 80 mm, the theorem of Pappus), a body of four faces. A strength of the tangents that leaves no room for the turn is said in the panel."""
# FIXTURE: cylinder 30 120 at -200 0 0 axis x name A; hole points -80 0 0 face +x@-80 diameter 40 through body 1; cylinder 30 120 at 0 80 0 axis y name B; hole points 0 80 0 face -y@-80 diameter 40 through body 2
# POINTS: a0=-80,0,25;a1=-80,-17.7,17.7;a2=-80,-25,0;a3=-80,17.7,17.7;b0=0,80,25;b1=17.7,80,17.7;b2=25,80,0;b3=-17.7,80,17.7
from guitest import *
import math

WANT = math.pi * (30.0 ** 2 - 20.0 ** 2) * (math.pi / 2 * 80.0)

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*steady("fit_all"))
settle(0.8)
key("l")
p = settle(0.5)
check(p["tool"] == "Loft", f"the Loft tool: {p['tool']}")
for names, want in [(["a0", "a1", "a2", "a3"], [1.0, 0.0, 0.0]), (["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])]:
    x, y = hover_normal(names, want)
    click(x, y)
    settle(0.6)
p = probe()
check(p["extra"]["tool_state"]["loft"] == 2, f"the two ring ends are the profiles: {p['extra']['tool_state']}")
direct = p["extra"]["tool_state"]["preview_triangles"]
check(direct > 0 and not p["extra"]["tool_state"]["loft_tangent"], f"the preview of the direct join is drawn: {direct} triangles")
shot("01-the-direct-join")
click(*screen(p, "loft_tangent"))
p = settle(0.8)
t = p["extra"]["tool_state"]
check(t["loft_tangent"] and t["loft_note"] is None and t["preview_triangles"] > direct, f"the preview follows the path of the tangent join: {t}")
shot("02-the-tangent-join")
# a strength that leaves no room for the turn: the panel says why, with what to do
click(*screen(p, "loft_start"))
key("a", ctrl=True)
type_text("9")
p = settle(0.8)
note = p["extra"]["tool_state"]["loft_note"]
print("the note:", note)
key("a", ctrl=True)
type_text("1")
p = settle(0.8)
check(p["extra"]["tool_state"]["loft_note"] is None, f"with the natural strength the path is fine again: {p['extra']['tool_state']['loft_note']}")
click(*screen(p, "loft_apply"))
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "the elbow is made", 60)
b = p["bodies"][2]
check(abs(b["volume"] - WANT) < 1e-3 * WANT and b["faces"] == 4, f"the elbow is the ring turned along the arc of 80 mm ({WANT:.0f} mm3, four faces): {b['volume']}, {b['faces']} faces")
key("Escape")
settle(0.3)
click(*steady("fit_all"))
settle(1.0)
shot("03-the-elbow")
finish()

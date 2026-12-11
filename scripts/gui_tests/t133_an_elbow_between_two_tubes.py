#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An elbow with the Loft tool: two tubes 60/40 mm whose axes are square to each other and meet, their ends 80 mm from where they meet. The ring ends of the two tubes are clicked as
the profiles; the Arc elbow is offered first for them (D173) and its body is the preview; with "Directly" it runs straight between the two ends; with "Smooth transition" the fields of the straight runs along the axes are filled with the
lengths worked out from the profiles (in mm), the preview becomes the body that Apply makes (its volume is that of the result), and Apply makes the elbow: 197 392 mm3 (the ring times a
quarter of a circle of 80 mm, the theorem of Pappus), a body of four faces. Ruled/Smooth cannot be chosen with a join other than the direct one. A run that leaves no room for the turn is said in the
panel; Default gives the worked out lengths back."""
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
# the arc elbow is offered first: the largest radius (80 mm) and its body in the preview
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None, "the body of the arc elbow is in the preview", 60)
t = p["extra"]["tool_state"]
check(t["loft_kind"] == "Arc" and abs(float(t["loft_radius"]) - 80.0) < 0.05, f"the arc elbow of the largest radius is offered: {t}")
check(abs(t["loft_shown"] - WANT) < 1e-3 * WANT, f"the preview is the arc elbow: {t['loft_shown']}")
click(*screen(p, "loft_direct"))
p = settle(0.8)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None and abs(q["extra"]["tool_state"]["loft_shown"] - WANT) > 1.0, "the body of the direct join is in the preview", 60)
t = p["extra"]["tool_state"]
direct = t["loft_shown"]
check(direct > 0 and t["preview_mesh"] and not t["loft_tangent"], f"the preview of the direct join is its body: {t}")
shot("01-the-direct-join")
click(*screen(p, "loft_smooth"))
p = settle(0.8)
t = p["extra"]["tool_state"]
check(t["loft_tangent"] and t["loft_note"] is None, f"the tangent join: {t}")
lengths = [float(v) for v in t["loft_lengths"]]
check(all(v > 10 for v in lengths) and abs(lengths[0] - lengths[1]) < 0.01, f"the straight runs are filled in mm, the same at both ends: {t['loft_lengths']}")
# the preview becomes the body of the join (worked out in the background; until then the last body stays)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None and abs(q["extra"]["tool_state"]["loft_shown"] - WANT) < 1e-3 * WANT, "the body of the join is in the preview", 60)
shown = p["extra"]["tool_state"]["loft_shown"]
check(abs(shown - WANT) < 1e-3 * WANT, f"the preview is the elbow: {shown:.0f} mm3 against {WANT:.0f}")
check(p["extra"]["tool_state"]["preview_mesh"], "the preview is the mesh of the body")
shot("02-the-tangent-join")
# a run that leaves no room for the turn: the panel says why, with what to do; Default gives the worked out lengths back
click(*screen(p, "loft_start"))
key("a", ctrl=True)
type_text("150")
p = settle(1.0)
p = wait_for(lambda q: not q["extra"]["tool_state"]["loft_working"], "the join is worked out", 60)
note = p["extra"]["tool_state"]["loft_note"]
print("the note:", note)
check(note is not None and "Make the tangents" in note, f"a run of 150 mm leaves no room for the turn, the panel says what to do: {note}")
shot("02b-too-long")
click(*screen(probe(), "loft_default"))
p = settle(1.0)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None, "the body of the join is in the preview again", 60)
t = p["extra"]["tool_state"]
check(t["loft_note"] is None and [float(v) for v in t["loft_lengths"]] == lengths, f"Default: the worked out lengths and no note: {t}")
shown = t["loft_shown"]
click(*screen(p, "loft_apply"))
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "the elbow is made", 60)
b = p["bodies"][2]
check(abs(b["volume"] - WANT) < 1e-3 * WANT and b["faces"] == 4, f"the elbow is the ring turned along the arc of 80 mm ({WANT:.0f} mm3, four faces): {b['volume']}, {b['faces']} faces")
check(abs(b["volume"] - shown) < 1e-6 * WANT, f"the result is the preview: {b['volume']} against {shown}")
key("Escape")
settle(0.3)
click(*steady("fit_all"))
settle(1.0)
shot("03-the-elbow")
finish()

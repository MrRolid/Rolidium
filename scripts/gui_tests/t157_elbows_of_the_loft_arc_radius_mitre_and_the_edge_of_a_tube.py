#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The kinds of join of the Loft tool (D173) between two tubes 60/40 mm whose axes are square and meet, their ends 80 mm from where they meet. A click on the outer circle of the
end of the first tube takes the ring of the end (a face with a hole), not a full disc; with the ring of the second tube the Arc elbow is offered with the largest radius (80 mm)
and its body is the preview (197 392 mm3); a radius of 50 mm gives 217 618 mm3, the Mitre elbow 251 327 mm3. Escape closes the panel and nothing of the preview is left. Apply
makes the arc elbow as a new body; the mitre elbow with Add makes one body of the two tubes and the elbow."""
# FIXTURE: cylinder 30 120 at -200 0 0 axis x name A; hole points -80 0 0 face +x@-80 diameter 40 through body 1; cylinder 30 120 at 0 80 0 axis y name B; hole points 0 80 0 face -y@-80 diameter 40 through body 2
# POINTS: a0=-80,0,25;a1=-80,-17.7,17.7;a2=-80,-25,0;a3=-80,17.7,17.7;b0=0,80,25;b1=17.7,80,17.7;b2=25,80,0;b3=-17.7,80,17.7;e0=-80,0,31.2
from guitest import *
import math

S = math.pi / 4 * (60.0 ** 2 - 40.0 ** 2)
ARC80 = S * 80.0 * math.pi / 2
ARC50 = S * (50.0 * math.pi / 2 + 60.0)
MITRE = S * 160.0
TUBES = 2 * S * 120.0


def state():
    return probe()["extra"]["tool_state"]


def shown_near(want):
    return lambda q: q["extra"]["tool_state"]["loft_shown"] is not None and abs(q["extra"]["tool_state"]["loft_shown"] - want) < 1e-3 * want


def pick_rings():
    for names, want in [(["a0", "a1", "a2", "a3"], [1.0, 0.0, 0.0]), (["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])]:
        x, y = hover_normal(names, want)
        click(x, y)
        settle(0.6)


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*steady("fit_all"))
settle(0.8)
key("l")
p = settle(0.5)
check(p["tool"] == "Loft", f"the Loft tool: {p['tool']}")
# just beside the outer circle of the end of the first tube (no face under the pointer, the edge near it): the ring of the end is the profile
click(*screen(p, "e0"))
p = settle(0.6)
t = p["extra"]["tool_state"]
check(t["loft"] == 1 and "Face" in t["loft_profiles"][0], f"a click on the circle takes the ring of the end (a face), not a disc: {t['loft_profiles']}")
x, y = hover_normal(["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])
click(x, y)
p = wait_for(shown_near(ARC80), "the arc elbow of the largest radius is the preview", 60)
t = p["extra"]["tool_state"]
check(t["loft_kind"] == "Arc" and abs(float(t["loft_radius"]) - 80.0) < 0.05 and t["preview_mesh"], f"the arc elbow is offered, 80 mm: {t}")
shot("01-arc-80")
# a radius of 50 mm
click(*screen(p, "loft_radius"))
key("a", ctrl=True)
type_text("50")
p = wait_for(shown_near(ARC50), "the arc of 50 mm is the preview", 60)
check(p["extra"]["tool_state"]["loft_note"] is None, "no note")
shot("02-arc-50")
# the mitre
click(*screen(p, "loft_mitre"))
p = wait_for(shown_near(MITRE), "the mitre elbow is the preview", 60)
check(p["extra"]["tool_state"]["loft_kind"] == "Mitre", "the mitre is chosen")
shot("03-mitre")
# Escape closes the panel: nothing of the preview stays
key("Escape")
p = wait_for(lambda q: not q["extra"]["tool_state"]["preview_mesh"] and not q["extra"]["tool_state"]["preview"], "the preview goes with the panel", 15)
check(p["extra"]["tool_state"]["loft"] == 0 and p["extra"]["tool_state"]["loft_shown"] is None, f"the panel is empty: {p['extra']['tool_state']}")
# the arc elbow as a new body
key("l")
settle(0.5)
pick_rings()
p = wait_for(shown_near(ARC80), "the arc elbow is the preview again", 60)
click(*screen(p, "loft_apply"))
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "the arc elbow is made", 60)
b = p["bodies"][2]
check(abs(b["volume"] - ARC80) < 1e-3 * ARC80 and b["faces"] == 4, f"the elbow: {b['volume']} mm3, {b['faces']} faces")
check(not p["extra"]["tool_state"]["preview_mesh"], "the preview is gone after Apply")
key("Escape")
settle(0.3)
click(*steady("fit_all"))
settle(1.0)
shot("04-arc-made")
key("z", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "Undo takes the elbow back", 30)
# the mitre with Add: one body
key("l")
settle(0.5)
pick_rings()
p = wait_for(shown_near(ARC80), "the arc elbow is offered", 60)
click(*screen(p, "loft_mitre"))
p = wait_for(shown_near(MITRE), "the mitre is the preview", 60)
click(*screen(p, "loft_mode_add"))
settle(0.3)
click(*screen(probe(), "loft_apply"))
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tubes and the mitre elbow are one body", 60)
b = p["bodies"][0]
check(abs(b["volume"] - (TUBES + MITRE)) < 1e-3 * (TUBES + MITRE), f"one body of the tubes and the mitre: {b['volume']} against {TUBES + MITRE:.0f} (status '{p['status']}')")
key("Escape")
settle(0.3)
click(*steady("fit_all"))
settle(1.0)
shot("05-mitre-added")
finish()

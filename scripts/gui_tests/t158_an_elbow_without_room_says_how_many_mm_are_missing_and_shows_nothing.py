#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Two tubes 60/40 mm whose axes are square and meet, their ends only 20 mm from where they meet (D173). The Arc elbow is offered, but it does not fit: the panel says that 10 mm
are missing (and that the mitre needs as much room), and nothing of a join is shown. Apply of the arc fails, says why and leaves no preview. (The direct join of these ends
is refused by the kernel too: it would pass through itself.)"""
# FIXTURE: cylinder 30 120 at -140 0 0 axis x name A; hole points -20 0 0 face +x@-20 diameter 40 through body 1; cylinder 30 120 at 0 20 0 axis y name B; hole points 0 20 0 face -y@-20 diameter 40 through body 2
# POINTS: a0=-20,0,25;a1=-20,-17.7,17.7;a2=-20,-25,0;a3=-20,17.7,17.7;b0=0,20,25;b1=17.7,20,17.7;b2=25,20,0;b3=-17.7,20,17.7
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*steady("fit_all"))
settle(0.8)
scroll(3, 640, 400)
settle(0.6)
key("l")
p = settle(0.5)
for names, want in [(["a0", "a1", "a2", "a3"], [1.0, 0.0, 0.0]), (["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])]:
    x, y = hover_normal(names, want)
    click(x, y)
    settle(0.6)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_note"] is not None and not q["extra"]["tool_state"]["loft_working"], "the panel says why the elbow cannot be made", 60)
t = p["extra"]["tool_state"]
print("the note:", t["loft_note"])
check(t["loft_kind"] == "Arc", f"the arc elbow is offered: {t['loft_kind']}")
check("10 mm are missing" in t["loft_note"] and "mitre" in t["loft_note"], f"the note says how many mm are missing: {t['loft_note']}")
check(not t["preview_mesh"] and not t["preview"] and t["loft_shown"] is None, f"nothing of a join is shown: {t}")
shot("01-no-room")
# Apply fails: still nothing shown, the status says why
click(*screen(p, "loft_apply"))
p = settle(1.0)
t = p["extra"]["tool_state"]
check(len(p["bodies"]) == 2 and not t["preview_mesh"] and not t["preview"], f"Apply makes nothing and shows nothing: {t} ({p['status']})")
check("missing" in p["status"], f"the status says why: {p['status']}")
finish()

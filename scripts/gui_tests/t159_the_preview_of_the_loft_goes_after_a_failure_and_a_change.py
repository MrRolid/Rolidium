#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The preview of the Loft tool does not hang (D173). Two tubes 60/40 mm whose axes are square and meet, their ends 80 mm from where they meet: with Directly the preview is
the straight join; the Arc elbow with a radius of 25 mm (smaller than the 30 mm the tube reaches towards the centre of the bend) cannot be made: the panel says why and nothing
of a join stays in the view, not the straight join of before. Apply fails and shows nothing. With Directly again the preview is back; Apply makes the straight join and
leaves no preview; Undo takes it back. The two ends chosen again with Directly: a change of the document under the open panel (Redo of the join made, which ends the
tool) leaves no preview of before: either nothing or the preview worked out for the document as it is now."""
# FIXTURE: cylinder 30 120 at -200 0 0 axis x name A; hole points -80 0 0 face +x@-80 diameter 40 through body 1; cylinder 30 120 at 0 80 0 axis y name B; hole points 0 80 0 face -y@-80 diameter 40 through body 2
# POINTS: a0=-80,0,25;a1=-80,-17.7,17.7;a2=-80,-25,0;a3=-80,17.7,17.7;b0=0,80,25;b1=17.7,80,17.7;b2=25,80,0;b3=-17.7,80,17.7
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*steady("fit_all"))
settle(0.8)
key("l")
settle(0.5)
for names, want in [(["a0", "a1", "a2", "a3"], [1.0, 0.0, 0.0]), (["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])]:
    x, y = hover_normal(names, want)
    click(x, y)
    settle(0.6)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None, "the arc elbow is the preview", 60)
click(*screen(p, "loft_direct"))
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_kind"] == "Direct" and q["extra"]["tool_state"]["loft_shown"] is not None and q["extra"]["tool_state"]["loft_shown"] < 150000, "the straight join is the preview", 60)
t = p["extra"]["tool_state"]
check(t["preview_mesh"], f"the straight join is shown: {t}")
shot("01-direct")
# the arc of 25 mm: smaller than the reach of the tube towards the centre of the bend
click(*screen(p, "loft_arc"))
p = settle(0.5)
click(*screen(p, "loft_radius"))
key("a", ctrl=True)
type_text("25")
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_note"] is not None and not q["extra"]["tool_state"]["loft_working"], "the panel says why the arc cannot be made", 60)
t = p["extra"]["tool_state"]
print("the note:", t["loft_note"])
check("cut through itself" in t["loft_note"], f"the note: {t['loft_note']}")
check(not t["preview_mesh"] and not t["preview"] and t["loft_shown"] is None, f"nothing of a join stays, not the straight join of before: {t}")
shot("02-failed")
click(*screen(p, "loft_apply"))
p = settle(1.0)
t = p["extra"]["tool_state"]
check(len(p["bodies"]) == 2 and not t["preview_mesh"] and not t["preview"], f"Apply makes nothing and shows nothing: {t} ({p['status']})")
# the straight join again, made: no preview stays
click(*screen(probe(), "loft_direct"))
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None, "the straight join is the preview again", 60)
direct = p["extra"]["tool_state"]["loft_shown"]
click(*screen(p, "loft_apply"))
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "the straight join is made", 60)
t = p["extra"]["tool_state"]
check(not t["preview_mesh"] and not t["preview"] and t["loft"] == 0, f"no preview after Apply: {t}")
key("z", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "Undo takes the straight join back", 30)
# chosen again, then the document changes under the open panel: the preview is worked out for the document as it is now
key("l")
settle(0.5)
for names, want in [(["a0", "a1", "a2", "a3"], [1.0, 0.0, 0.0]), (["b0", "b1", "b2", "b3"], [0.0, -1.0, 0.0])]:
    x, y = hover_normal(names, want)
    click(x, y)
    settle(0.6)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft"] == 2 and q["extra"]["tool_state"]["loft_shown"] is not None, "the preview of the chosen ends", 60)
click(*screen(p, "loft_direct"))
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_shown"] is not None and abs(q["extra"]["tool_state"]["loft_shown"] - direct) < 1e-6 * direct, "the straight join is the preview", 60)
before = p["extra"]["tool_state"]["revision"]
key("y", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "Redo brings the straight join back", 30)
p = wait_for(lambda q: not q["extra"]["tool_state"]["loft_working"] and (not q["extra"]["tool_state"]["preview_mesh"] or q["extra"]["tool_state"]["loft_revision"] == q["extra"]["tool_state"]["revision"]), "no preview of before after Redo", 60)
t = p["extra"]["tool_state"]
check(t["revision"] != before, f"the document changed: {t['revision']} against {before}")
check(not t["preview_mesh"] or t["loft_revision"] == t["revision"], f"the preview is gone or made for the document as it is: {t}")
shot("03-after-redo")
finish()

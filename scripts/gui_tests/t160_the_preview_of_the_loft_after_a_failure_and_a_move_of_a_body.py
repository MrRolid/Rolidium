#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The steps of the report (D173): the Loft panel open with the ends of two tubes, the straight join in the preview, then a join that fails (the Arc elbow of 25 mm, smaller than
the reach of the tube), then the second tube moved 20 mm along its axis (by an agent over the live MCP, with the panel open). The straight join of before must not come back or
stay: the preview is worked out for the moved tube (the arc still fails and shows nothing); with Directly the preview is the longer straight join of the moved tube."""
# FIXTURE: cylinder 30 120 at -200 0 0 axis x name A; hole points -80 0 0 face +x@-80 diameter 40 through body 1; cylinder 30 120 at 0 80 0 axis y name B; hole points 0 80 0 face -y@-80 diameter 40 through body 2
# POINTS: a0=-80,0,25;a1=-80,-17.7,17.7;a2=-80,-25,0;a3=-80,17.7,17.7;b0=0,80,25;b1=17.7,80,17.7;b2=25,80,0;b3=-17.7,80,17.7
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "the two tubes are shown", 60)
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0.0)
p = wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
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
direct = p["extra"]["tool_state"]["loft_shown"]
shot("01-direct")
click(*screen(p, "loft_arc"))
p = settle(0.5)
click(*screen(p, "loft_radius"))
key("a", ctrl=True)
type_text("25")
p = wait_for(lambda q: q["extra"]["tool_state"]["loft_note"] is not None and not q["extra"]["tool_state"]["loft_working"], "the arc of 25 mm fails", 60)
t = p["extra"]["tool_state"]
check(not t["preview_mesh"] and not t["preview"] and t["loft_shown"] is None, f"nothing shown after the failure: {t}")
before = t["revision"]
# the agent moves the second tube 20 mm away along its axis, the panel stays open
agent.ok("move_body", body=2, dx=0.0, dy=20.0, dz=0.0)
p = wait_for(lambda q: q["extra"]["tool_state"]["revision"] != before and not q["busy"], "the tube is moved", 30)
p = wait_for(lambda q: q["extra"]["tool_state"]["loft"] < 2 or (q["extra"]["tool_state"]["loft_revision"] == q["extra"]["tool_state"]["revision"] and not q["extra"]["tool_state"]["loft_working"]), "the preview is worked out for the moved tube", 60)
p = settle(1.0)
t = p["extra"]["tool_state"]
print("after the move:", t)
shot("02-moved")
check(not (t["loft_shown"] is not None and abs(t["loft_shown"] - direct) < 1e-6 * direct), f"the straight join of before does not come back: {t['loft_shown']} against {direct}")
check(not t["preview_mesh"] and not t["preview"], f"the arc still fails and nothing is shown: {t}")
if t["loft"] == 2:
    click(*screen(p, "loft_direct"))
    p = wait_for(lambda q: q["extra"]["tool_state"]["loft_kind"] == "Direct" and q["extra"]["tool_state"]["loft_shown"] is not None and not q["extra"]["tool_state"]["loft_working"], "the straight join of the moved tube", 60)
    shown = p["extra"]["tool_state"]["loft_shown"]
    check(shown > direct * 1.05, f"the preview is the longer join of the moved tube: {shown:.0f} against {direct:.0f} before the move")
    shot("03-direct-after-move")
else:
    print("the move ended the Loft tool")
agent.close()
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The live MCP: the agent builds a small bracket and calls `analyze`; the window shows the map of the stress on the body in the view (the result of the agent, not of the panel), the answer names the place of
the smallest safety and the singular places; when the agent changes the model the old map is out of date (the model is shown, with the note), and the next `analyze` shows the new map."""
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("add_box", x=60, y=40, z=4, name="Bracket")
agent.ok("add_box", x=4, y=40, z=44, name="Wall")
agent.ok("combine_bodies", op="merge", target=1, tools=[2])
agent.ok("camera", view="iso")
text, err, png = agent.call("analyze", material="aluminium 6061-T6", fix="-z@0", force="+x@4 300 0 0", size=4, quick=True)
check(not err and "Smallest safety factor" in text and "Singular places" in text, f"the answer: {text[-700:]}")
settle(1.5)
p = probe()
check(p["analysis"]["view_active"] and p["analysis"]["markers"] >= 2, f"the map is on the body in the view: {p['analysis']}")
shot("01-the-map-of-the-agent")
agent.ok("add_box", x=10, y=10, z=10, name="Another")
settle(1.0)
p = probe()
check(p["analysis"]["stale"] and not p["analysis"]["view_active"], f"the old map is out of date after a change: {p['analysis']}")
shot("02-the-model-changed")
# the setup of the agent is the setup of the panel: the button Recalculate calculates it again on the changed model
click(*screen(probe(), "analysis_header"))
settle(0.8)
# the notice of the out-of-date result, with Recalculate, is the first thing of the summary at the top of the panel Analysis
for _ in range(8):
    p = probe()
    if "analysis_recalc" in p["widgets"] and 60 < screen(p, "analysis_recalc")[1] < 740:
        break
    scroll(-3, 1060, 420)
    settle(0.5)
p = probe()
check(p["analysis"]["fixed_dofs"] and p["analysis"]["loads_list"], f"what the agent set is in the panel: {p['analysis']}")
r = p["analysis"]["summary_rect"]
check(r is not None and r[1] < screen(p, "analysis_recalc")[1] < r[3], "Recalculate is in the block of the summary")
click(*screen(p, "analysis_recalc"))
wait_for(lambda q: q["analysis"]["running"], "the calculation starts", 30)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 300)
settle(1.0)
check(probe()["analysis"]["view_active"] and not probe()["analysis"]["stale"], f"Recalculate shows the new map: {probe()['analysis']}")
shot("03-recalculated")
text, err, png = agent.call("analyze", material="aluminium 6061-T6", fix="-z@0", force="+x@4 300 0 0", size=4, quick=True, body=1)
settle(1.5)
check(probe()["analysis"]["view_active"], "the next analyze shows the map again")
agent.close()
finish()

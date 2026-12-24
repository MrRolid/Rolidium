#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The recording mode (F10) with the agent's analysis (D125): the agent builds the bracket of `examples/live/bracket.py` in the first steps and calls `analyze`; in the view of the recording there is the map of the
stress on the body with the colour scale, the numbers and the marks (the panels are gone), the loads and holds are drawn, and the picture of `snapshot_view` has the scale and the marks in it."""
# SCREEN: 1280x720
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
settle(0.6)
key("F10")
p = settle(1.0)
check(p["record"]["on"], f"the recording mode is on: {p['record']}")
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("add_box", x=60, y=40, z=4, name="Bracket")
agent.ok("add_box", x=4, y=40, z=44, name="Wall")
agent.ok("combine_bodies", op="merge", target=1, tools=[2])
agent.ok("camera", view="iso")
text, err, png = agent.call("analyze", material="aluminium 6061-T6", fix="-z@0", force="+x@4 -1200 0 0", size=3, quick=True)
check(not err and "Smallest safety factor" in text, f"the answer: {text[-300:]}")
settle(2.0)
p = probe()
check(p["analysis"]["view_active"] and p["analysis"]["markers"] >= 2, f"the map is on the body: {p['analysis']}")
shot("01-the-map-in-the-recording")
snap, serr, spng = agent.call("snapshot_view")
check(not serr and spng and len(spng) > 5000, "snapshot_view gives a picture")
path = f"{SHOTS}/t117-snapshot-of-the-recording.png"
open(path, "wb").write(spng)
print("shot", path)
agent.close()
finish()

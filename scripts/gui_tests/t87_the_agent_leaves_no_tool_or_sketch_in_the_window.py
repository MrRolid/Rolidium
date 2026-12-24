#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The first real use of the live MCP left the window in a sketch with the tool Circle and its fields at the cursor. Now: the tool of the person ends when an agent connects; the steps of the
agent (a sketch, a circle, a pull) leave the window in the state Select (no sketch mode, no quick tool); the recording mode and the replay draw no helper labels at the cursor."""
# FIXTURE: box 100 60 5
# POINTS: top=50,30,5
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
p = settle(0.8)
check(p["live"]["status"] == "Waiting", f"Live MCP is on: {p['live']['status']}")
# the person starts a circle by hand: the tool asks for the face, a click on the top starts the sketch
key("c")
p = settle(0.4)
check(p["extra"]["plane_pick"], "the tool Circle waits for the face to draw on")
click(*screen(p, "top"))
p = settle(0.8)
check(p["sketching"] is not None, f"the person is in a sketch with a tool: {p['sketching']}")
move(*[v + 40 for v in screen(p, "top")])
p = settle(0.4)
shot("01-the-person-draws")
# the agent connects: the tool of the person ends (as Esc)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0.2)
p = wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
p = settle(0.6)
check(p["sketching"] is None and p["tool"] == "Select", f"the connection ended the tool and the sketch: sketching {p['sketching']}, tool {p['tool']}")
check(not p["extra"]["plane_pick"] and p["extra"]["quick_tool"] is None, "no quick tool is waiting for a face")
# the agent builds with a sketch and a pull
n0 = len(p["bodies"])
agent.ok("start_sketch", on="top")
agent.ok("sketch_circle", cx=50, cy=30, diameter=20)
agent.ok("pull_region", region=0, distance=15, mode="add")
agent.ok("start_sketch", on="xy", offset=30)
agent.ok("sketch_circle", cx=20, cy=20, diameter=10)
p = settle(1.0)
check(p["sketching"] is None and p["tool"] == "Select", f"after the steps of the agent: sketching {p['sketching']}, tool {p['tool']}")
check(not p["extra"]["plane_pick"] and p["extra"]["quick_tool"] is None and p["entity_sel"] is None, "no tool, no chosen shape")
check(len(p["bodies"]) >= 1 and max(b["volume"] for b in p["bodies"]) > 100 * 60 * 5 + 1000, "the pull of the agent is in the model")
# the mouse is over the model: no fields at the cursor
move(*screen(p, "top"))
p = settle(0.5)
check(p["sketching"] is None, "moving the mouse does not start anything")
shot("02-after-the-agent")
# the recording mode draws no helpers; a tool that is armed does not show its fields there either
agent.close()
p = settle(0.5)
key("c")
p = settle(0.3)
check(p["extra"]["plane_pick"], "the person arms the circle again (the agent is gone)")
key("F10")
p = settle(1.2)
check(p["record"]["on"] and p["helpers_hidden"], f"the recording mode hides the helper labels: {p['record']}")
move(*[v + 20 for v in screen(p, "top")])
p = settle(0.5)
shot("03-recording-no-helpers")
key("F10")
p = settle(0.8)
check(not p["helpers_hidden"], "the helpers are back after the recording mode")
finish()

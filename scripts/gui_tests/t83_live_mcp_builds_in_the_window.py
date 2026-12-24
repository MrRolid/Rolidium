#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The live MCP: the button Live MCP switches it on and shows the state and the commands; a scripted MCP client (`rolidium mcp --live`, the same calls as an agent) connects through
the local channel; its steps appear in the window (counted, captioned, the new body outlined), a failed step is shown with a red frame and its message, the correction that follows
is another step; every step is a step of Undo; the person can still turn the view; a step made while the person edits the model is made again on the new state; Disconnect cuts the agent."""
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
live = lambda q: q["live"]
check(live(p)["listening"], "the window listens for an agent")
check(live(p)["status"] == "Off", f"the state is Off before the button: {live(p)['status']}")
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
shot("01-panel")
check(live(p)["status"] == "Waiting" and live(p)["panel"], f"the button switches it on and shows the panel: {live(p)}")
check("live_copy_code" in p["widgets"] and "live_copy_json" in p["widgets"], "the panel has the Copy buttons for both commands")

agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
tools = {t["name"] for t in agent.tools()}
for want in ("add_cylinder", "set_color", "set_caption", "camera", "snapshot_view", "set_pace"):
    check(want in tools, f"the tool {want} is offered")
agent.ok("set_pace", seconds=0.3)  # the first call connects
p = wait_for(lambda q: live(q)["status"] == "Connected", "the agent is connected", 90)
check("live_disconnect" in p["widgets"], "the indicator with the button Disconnect is shown")
shot("02-connected")
n0 = len(p["bodies"])
out = agent.ok("add_cylinder", radius=12, height=40, at=[30, 30, 5], name="Post")
p = settle(1.2)
check(len(p["bodies"]) == n0 + 1, f"the cylinder is in the window: {len(p['bodies'])} bodies")
check(live(p)["steps"] >= 1 and live(p)["flashes"] >= 1, f"the step is counted and the new body is outlined: {live(p)}")
shot("03-first-step")
agent.ok("set_color", color="steel", body=2)
agent.ok("set_caption", text="Rear axle post")
p = settle(0.6)
check(live(p)["caption"] == "Rear axle post", f"the caption of the agent is shown: {live(p)['caption']}")
# a failing step, then the correction
text, err, _ = agent.call("pull_face", face="#99", distance=5)
p = settle(0.5)
check(err, f"the failing step is an error for the agent: {text[:80]}")
check(live(p)["error_frame"] and live(p)["caption_error"], f"the failed step is shown in the window (red frame, caption): {live(p)}")
shot("04-failed-step")
check(len(p["bodies"]) == n0 + 1, "the failed step changed nothing")
agent.ok("set_caption", text="Trying again with a real face")
agent.ok("describe_model")
agent.ok("pull_face", face="top", distance=10, body=2)
p = settle(1.0)
shot("05-corrected")
check(live(p)["steps"] >= 4, f"the correction is a step after the failure: {live(p)['steps']}")
# a snapshot comes back as a picture
text, err, img = agent.call("snapshot_view", width=640, height=360)
check(not err and img is not None and img[:4] == b"\x89PNG", "the snapshot is a PNG picture")
# the person can turn the view meanwhile
cam_before = p["extra"]["camera"]
orbit(1.0)
p = settle(0.5)
check(p["extra"]["camera"] != cam_before, f"the person turned the view while the agent is connected: {cam_before} -> {p['extra']['camera']}")
# every step is a step of Undo
vol = p["bodies"][1]["volume"]
key("z", ctrl=True)
p = settle(1.0)
check(p["bodies"][1]["volume"] < vol - 100, f"Ctrl+Z takes the agent's pull back: {p['bodies'][1]['volume']} < {vol}")
# the person edits, the agent goes on from the new state
key("y", ctrl=True)
p = settle(0.8)
agent.ok("add_cylinder", radius=5, height=20, at=[80, 30, 5], name="Pin")
p = settle(1.0)
check(len(p["bodies"]) == n0 + 2, f"the agent goes on from the state of the window: {len(p['bodies'])} bodies")
shot("06-two-bodies")
# Disconnect
click(*screen(p, "live_disconnect"))
p = settle(1.0)
check(live(p)["status"] != "Connected", f"Disconnect cuts the agent: {live(p)['status']}")
agent.close()
finish()

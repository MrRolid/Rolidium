#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The live MCP of 0.4.2 in the window: every named view of the tool `camera` ends exactly in that view (a clean side view for left and right, a clean plan for top), `focus` takes the stable
number of a body (after another body was deleted), the X-ray of single bodies and the section of the picture are tools, and a section can be taken away again."""
# FIXTURE: box 100 60 5
# POINTS: top=50,30,5
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import math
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
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)

HALF_PI, PI, MAXP = math.pi / 2, math.pi, 1.5533
want = {
    "top": (-HALF_PI, MAXP),
    "bottom": (-HALF_PI, -MAXP),
    "front": (-HALF_PI, 0.0),
    "back": (HALF_PI, 0.0),
    "left": (PI, 0.0),
    "right": (0.0, 0.0),
    "iso": (-math.pi / 4 * 1.5, 0.6155),
}


def angle_diff(a, b):
    d = (a - b + math.pi) % (2 * math.pi) - math.pi
    return abs(d)


# the views, in an order that makes each one a long turn from the one before
for name in ["left", "right", "top", "left", "back", "bottom", "left", "front", "iso", "left"]:
    agent.ok("camera", view=name)
    time.sleep(1.2)
    p = settle(0.6)
    yaw, pitch = p["extra"]["camera"]
    wy, wp = want[name]
    check(angle_diff(yaw, wy) < 0.02 and abs(pitch - wp) < 0.02, f"the view {name} ends as {name}: yaw {yaw}, pitch {pitch} (want {wy:.3f}, {wp:.3f})")
    # and it stays there (nothing moves the camera afterwards)
    time.sleep(1.0)
    p = probe()
    yaw2, pitch2 = p["extra"]["camera"]
    check(angle_diff(yaw2, yaw) < 0.001 and abs(pitch2 - pitch) < 0.001, f"the view {name} stays: {yaw2}, {pitch2}")
shot("01-left")

# the stable numbers: delete body 1, then the camera focuses on body 3 by its number
agent.ok("add_cylinder", radius=10, height=30, at=[20, 30, 5])
agent.ok("add_cylinder", radius=6, height=30, at=[80, 30, 5])
agent.ok("delete_item", what="body", number=1)
p = settle(1.0)
check(len(p["bodies"]) == 2, f"two bodies are left: {len(p['bodies'])}")
text, err, _ = agent.call("camera", focus=3)
check(not err, f"focus on the body with the number 3 (the second of the two that are left): {text}")
text, err, _ = agent.call("camera", focus=1)
check(err, "focus on the deleted number 1 is an error")

# the X-ray of single bodies
agent.ok("add_box", x=40, y=40, z=40)
p = settle(0.8)
text = agent.ok("set_xray", state="on", bodies=[4])
p = settle(0.6)
check(p["extra"]["view"]["xray_bodies"] != [] and p["extra"]["view"]["xray"] is False, f"only a body is X-rayed: {p['extra']['view']['xray_bodies']}, global {p['extra']['view']['xray']}")
shot("02-xray-one-body")
agent.ok("set_xray", state="off", bodies=[4])
p = settle(0.6)
check(p["extra"]["view"]["xray_bodies"] == [], f"the X-ray of that body is taken away: {p['extra']['view']['xray_bodies']}")

# the section of the picture
text = agent.ok("set_section", state="on", axis="x", position=20)
p = settle(0.8)
sec = p["extra"]["view"]["section"]
check(sec["on"] and sec["axis"] == 0 and abs(sec["pos"] - 20) < 1e-6, f"the section is on: {sec}")
shot("03-section")
agent.ok("set_section", state="off")
p = settle(0.6)
check(not p["extra"]["view"]["section"]["on"], "the section is taken away")
agent.close()
finish()

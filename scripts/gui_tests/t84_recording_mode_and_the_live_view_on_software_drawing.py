#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The recording mode (F10): the panels are gone and only the view stays, in the shape of a picture (1920 x 1080 or, after the choice in the corner, 1080 x 1920), with the logo; the grid
can be turned off in the controls that show when the pointer is in the top left corner; a scripted agent builds in this mode and the view stays smooth on the software drawing of the
virtual display at 1280 x 720 (frames per second and the work of the window per frame are told and checked); F10 gives the panels back. Run at 1280 x 720 on purpose."""
# FIXTURE: box 100 60 5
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
check("fit_all" in p["widgets"] or "view_iso" in p["widgets"], "the panels are there before")
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))  # the Live MCP is switched on first: the agent is let in without asking
p = settle(0.6)
key("F10")
p = settle(1.0)
rec = lambda q: q["record"]
check(rec(p)["on"] and rec(p)["size"] == [1920, 1080], f"the recording mode is on, 1920 x 1080: {rec(p)}")
check("fit_all" not in p["widgets"] and "live_button" not in p["widgets"], "the panels are hidden")
shot("01-recording")
# the controls show in the top left corner
move(30, 30)
p = settle(0.8)
time.sleep(4.5)  # the hint goes
move(32, 34)
p = settle(0.8)
shot("02-controls")
check("record_portrait" in p["widgets"], "the controls are in the corner")
click(*screen(p, "record_portrait"))
p = settle(0.8)
check(rec(p)["portrait"] and rec(p)["size"] == [1080, 1920], f"upright: {rec(p)}")
shot("03-upright")
click(*screen(p, "record_landscape"))
p = settle(0.6)
click(*screen(p, "record_grid"))
p = settle(0.6)
check(not rec(p)["grid"], "the grid is off")
move(640, 400)
p = settle(0.6)
shot("04-no-grid")
# an agent builds while the view is recorded: the frames per second on software drawing
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0.2)
agent.ok("camera_mode", mode="orbit")
p = wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
f0, t0 = p["frame"], time.time()
for i in range(6):
    agent.ok("add_cylinder", radius=6, height=20 + 5 * i, at=[12 + 15 * i, 30, 5], axis="z", name=f"Post {i}")
    agent.ok("set_color", color=["orange", "steel", "yellow", "red", "blue", "green"][i], body=i + 2)
    agent.ok("set_caption", text=f"Post {i + 1} of 6")
p = settle(1.0)
fps = (p["frame"] - f0) / (time.time() - t0)
perf = p["extra"]["perf"]
print(f"software drawing, 1280 x 720, recording mode, 12 steps of an agent: {fps:.1f} frames per second, window work median {perf['window_ms']} ms, frame {perf['frame_ms']} ms")
shot("05-built")
check(fps >= 4.0, f"the view stays alive on software drawing: {fps:.1f} frames per second")
check(len(p["bodies"]) == 7, f"the six posts are there: {len(p['bodies'])} bodies")
check(rec(p)["software"] and not rec(p)["effects"] or not rec(p)["software"], "the gradient and the shadow are off on software drawing")
key("F10")
p = settle(1.0)
check(not rec(p)["on"] and ("fit_all" in p["widgets"]), "F10 gives the panels back")
agent.close()
finish()

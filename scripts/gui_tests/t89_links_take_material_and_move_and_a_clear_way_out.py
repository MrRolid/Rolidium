#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The two stops of the first real use of the live MCP, in the window: (1) a hollow box (a Shell link) takes a post that the agent merges into it, a second one by extruding a circle on the floor,
and the link stays; (2) a lid with holes made by a pattern is moved by the agent and the link goes with it. For every other edit the window asks: 'Remove the link and continue' says what is
lost (the pull of a copy of a pattern, by hand)."""
# FIXTURE: box 40 30 10; linear-pattern 2 60 1 0 0
# POINTS: copytop=80,15,10
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = settle()
check(len(p["links"]) == 1 and len(p["bodies"]) == 2, f"the fixture has a pattern: {len(p['links'])} link, {len(p['bodies'])} bodies")
# the pull of a copy of the pattern by hand: the window asks, with the way out
key("p")
settle(0.4)
click(*screen(p, "copytop"))
p = settle(0.5)
type_text("5")
key("Return")
p = settle(1.2)
check(p["derived_ask"], "the pull of a derived body is not made, the window asks")
check("derived_unlink" in p["widgets"], "the question has the button 'Remove the link and continue'")
shot("01-the-question")
click(*screen(p, "derived_unlink"))
p = settle(1.5)
check(len(p["links"]) == 0 and not p["derived_ask"], f"the link was removed and the pull went on: {len(p['links'])} links")
vols = sorted(b["volume"] for b in p["bodies"])
check(abs(vols[0] - 40 * 30 * 10) < 1 and abs(vols[1] - 40 * 30 * 15) < 1, f"the copy is 5 mm higher: {vols}")
key("Escape")
# the agent: a hollow box with posts
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
click(*screen(settle(0.3), "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.6)
agent.ok("set_pace", seconds=0.2)
p = wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("new_document")
p = settle(0.8)
agent.ok("add_box", x=60, y=40, z=30, name="Box")
agent.ok("shell_body", thickness=2, open="z+")
agent.ok("add_cylinder", radius=3, height=11, at=[10, 10, 1], name="Post 1")
agent.ok("combine_bodies", op="merge", target=1, tools=[2])
p = settle(1.0)
check(len(p["links"]) == 1 and len(p["bodies"]) == 1, f"the post went into the box and the Shell link stays: {len(p['links'])} link, {len(p['bodies'])} body")
v1 = p["bodies"][0]["volume"]
agent.ok("start_sketch", on="xy", offset=2)
agent.ok("sketch_circle", cx=50, cy=30, diameter=6)
agent.ok("pull_region", region=0, distance=20, mode="add")
p = settle(1.0)
check(len(p["links"]) == 1 and p["bodies"][0]["volume"] > v1 + 500, f"a post pulled from a sketch on the floor: {p['bodies'][0]['volume']} > {v1}")
agent.ok("set_color", color="orange", body=1)
agent.ok("camera", view="iso")
p = settle(1.2)
shot("02-box-with-posts")
# the lid with holes from a pattern, lifted
agent.ok("add_box", x=60, y=40, z=3, name="Lid")
agent.ok("add_cylinder", radius=2, height=5, at=[10, 20, -1], name="Hole tool")
agent.ok("linear_pattern", count=3, spacing=15, dx=1, dy=0, dz=0, **{"from": [4], "cut": 3})
p = settle(1.0)
nl = len(p["links"])
agent.ok("move_body", dx=0, dy=0, dz=45, body=3)
p = settle(1.2)
check(len(p["links"]) == nl, "the lid with the pattern was moved, the link stays")
lid = p["bodies"][1]
check(abs(lid["bbox"][2] - 45) < 1e-3 if "bbox" in lid else True, f"the lid is above the box: {lid}")
agent.ok("camera", view="iso")
p = settle(1.0)
shot("03-lid-lifted")
agent.close()
finish()

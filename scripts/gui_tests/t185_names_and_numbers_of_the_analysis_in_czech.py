#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The window in Czech (R3-1): a new body is named in Czech (a cylinder gets the Czech word, not "Cylinder"), the body of the file keeps its name, and the panel Analysis writes its
numbers with the decimal comma and says at how many places each finer mesh is finer."""
# FIXTURE: box 80 14 9
# POINTS: top=40,7,9
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
# SETTINGS: language=cs
from guitest import *
import re
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
CH = os.environ["ROLIDIUM_WORK"] + "/live.sock"
time.sleep(1.0)
focus_app_window()
p = settle()
name0 = p["bodies"][0]["name"]
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": CH})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)

agent.ok("add_cylinder", radius=5, height=20, at=[120, 0, 0])
p = settle(1.0)
names = [b["name"] for b in p["bodies"]]
check(names[0] == name0, f"the body of the file keeps its name: {names}")
check(names[-1] == "V\u00e1lec", f"the new cylinder is named in Czech: {names}")

# a calculation with the check of the settling: the rounds have finer meshes at some places
text = agent.ok("analyze", body=1, material="steel S235", fix="-x", force="+x 0 0 -100", size=3.0, quick=False, image=False)
check(text.startswith("RESULT:"), f"the analysis runs: {text[:200]!r}")
p = settle(1.5)
click(*screen(p, "analysis_header"))
p = settle(1.0)
for _ in range(4):
    scroll(-15, 1100, 420)
    settle(0.4)
p = settle(1.0)
# the list of the meshes is under "Details"
click(*screen(p, "analysis_details"))
p = settle(1.0)
lines = p["analysis"]["panel_lines"]
print("the lines of the panel:", lines)
rows = [l for l in lines if re.match(r"^\d+\. ", l)]
check(len(rows) >= 2, f"the meshes calculated are listed: {rows}")
check(rows and "3,00 mm" in rows[0] and "zjemn\u011bn\u00fdch m\u00edst" not in rows[0], f"the first mesh: the size with the decimal comma, no finer places: {rows[:1]}")
check(len(rows) >= 2 and all(re.search(r"zjemn\u011bn\u00fdch m\u00edst \d+", r) for r in rows[1:]), f"every finer mesh says at how many places it is finer: {rows[1:]}")
check(all(not re.search(r"\d\.\d", r) for r in rows), f"no decimal point in the rows: {rows}")
mem = [l for l in lines if l.startswith("Pam\u011b\u0165: ")]
check(len(mem) == 1 and re.search(r"\d,\d GB", mem[0]) and not re.search(r"\d\.\d", mem[0]), f"the line of the memory has the decimal comma: {mem}")
marks = p["analysis"]["marks"]
print("the marks:", marks)
shot("01-the-panel-in-czech")
agent.close()
finish()

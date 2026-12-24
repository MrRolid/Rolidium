#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The map of the stress is in the picture of `snapshot_view` of the live MCP (the same surface that the window draws, coloured by the von Mises stress, with the arrows of the loads), and a section of the agent
cuts the result like a body; the agent's `analyze` without arguments calculates the setup that the panel holds and answers with the places of the smallest safety and of the singular places."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import re
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)


def down():
    # the panel of the analysis is long: scroll to its end (a scroll is smoothed, one is not enough)
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
click(*screen(probe(), "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
click(*screen(probe(), "analysis_size"))
type_text("3")
settle(0.4)
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
settle(1.0)
check(probe()["analysis"]["view_active"], "the result is shown")
click(*screen(probe(), "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("camera", view="iso")
time.sleep(1.5)
text, err, png = agent.call("snapshot_view", width=800, height=450)
check(not err and png, f"a picture: {text}")
path = f"{SHOTS}/t109-snapshot.png"
open(path, "wb").write(png)
n = int(subprocess.run(["convert", path, "-format", "%k", "info:"], capture_output=True, text=True).stdout or 0)
check(n > 300, f"the picture of the agent has the colours of the stress map: {n}")
print("shot", path)
agent.ok("set_section", state="on", axis="y", position=-20)
time.sleep(1.5)
text, err, png = agent.call("snapshot_view", width=800, height=450)
open(f"{SHOTS}/t109-snapshot-section.png", "wb").write(png)
print("shot", f"{SHOTS}/t109-snapshot-section.png")
text, err, png = agent.call("analyze")
job = re.search(r"goes on as job (\d+)", text)
if job:
    # a loaded machine: the calculation went over the time limit of a call; its answer is kept until job_status asks for it (R3-1)
    print("the analysis went on as job", job.group(1))
    t0 = time.time()
    while time.time() - t0 < 600:
        text, err, _ = agent.call("job_status")
        if not text.startswith("running"):
            break
        time.sleep(2)
check(not err and "Smallest safety factor" in text and "Singular places" in text, f"analyze of the saved setup tells the place of the smallest safety and the singular places: {text[:300]}")
agent.close()
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A long call of the agent runs in the background of the LIVE window (D134): `analyze` with `background: true` answers at once, `job_status` tells how far it is, the window stays alive (its probe answers, the model
stays as it was) and when the job is done the map of the stress is on the body and the text of the result comes with `job_status`."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)
click(*screen(probe(), "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
bodies_before = len(probe()["bodies"])
t0 = time.time()
text, err, _ = agent.call(
    "analyze", background=True, material="aluminium 6061-T6", size=3,
    fix="#1", force="#8 100 0 0", image=False,
)
check(not err and "background" in text, f"the job starts at once: {text[:120]}")
check(time.time() - t0 < 10, f"the answer comes at once, not after the calculation: {time.time() - t0:.1f} s")
# the window stays alive while the job runs
alive = []
done_text = None
for _ in range(120):
    q = probe()
    alive.append(q["busy"] is not None)
    text, err, _ = agent.call("job_status")
    if text.startswith("done"):
        done_text = text
        break
    check("running" in text, f"job_status says that it runs: {text[:100]}")
    time.sleep(1.0)
check(done_text is not None, "the job is done")
check(all(alive) and len(alive) >= 2, f"the window answered while the job ran: {len(alive)} times")
check("Smallest safety factor" in done_text or "safety" in done_text.lower(), f"the text of the result comes with job_status: {done_text[:200]}")
settle(1.5)
q = probe()
check(len(q["bodies"]) == bodies_before, "the model is as it was")
check(q["analysis"]["view_active"] or q["analysis"]["levels"] >= 1, f"the map of the stress is in the window: {q['analysis']}")
text, err, png = agent.call("snapshot_view", width=800, height=450)
check(not err and png, "a picture of the result")
open(f"{SHOTS}/t120-the-result-of-the-job.png", "wb").write(png)
print("shot", f"{SHOTS}/t120-the-result-of-the-job.png")
# a job that is cancelled
text, err, _ = agent.call("analyze", background=True, material="aluminium 6061-T6", size=1.2, fix="#1", force="#8 100 0 0", image=False)
check(not err, f"a second job starts: {text[:80]}")
time.sleep(2.0)
text, err, _ = agent.call("job_cancel")
check(not err, f"cancel: {text[:80]}")
for _ in range(60):
    text, err, _ = agent.call("job_status")
    if not text.startswith("running"):
        break
    time.sleep(1.0)
check(not text.startswith("running"), f"the cancelled job ended: {text[:100]}")
finish()

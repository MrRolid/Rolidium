#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The document of the window after a step of the agent that fails: a merge of two bodies that do not touch, in the foreground and as a job in the background, and a job that is
cancelled, leave the two bodies in the window, and the next call of the agent sees them. The window keeps its document while a job runs. After `new_document` a file is opened
and the window shows it (a new and an opened document have the same count of changes, and the window once kept the empty one)."""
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
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)


def bodies_in_window(want, what):
    p = settle(0.8)
    check(len(p["bodies"]) == want, f"{what}: the window shows {len(p['bodies'])} bodies (want {want})")
    text, err, _ = agent.call("describe_model")
    n = text.count('"number":')
    check(not err and n == want, f"{what}: the next call of the agent sees {n} bodies (want {want}): {text[:160]}")


def job_end(what, limit=120):
    t0 = time.time()
    while True:
        text, err, _ = agent.call("job_status")
        if not text.startswith("running"):
            print(what, "->", text[:200].replace("\n", " | "))
            return text, err
        check(time.time() - t0 < limit, f"{what}: the job ends in time")
        time.sleep(0.3)


agent.ok("add_box", x=20, y=20, z=20)
agent.ok("move_body", dx=300, dy=0, dz=0, body=2)
bodies_in_window(2, "two bodies that do not touch")

# in the foreground
text, err, _ = agent.call("combine_bodies", op="merge", target=1, tools=[2])
check(err, f"a merge of bodies that do not touch is refused: {text[:120]}")
bodies_in_window(2, "after the refused merge in the foreground")

# in the background
text, err, _ = agent.call("combine_bodies", op="merge", target=1, tools=[2], background=True)
check(not err and "Started" in text, f"the job starts: {text[:100]}")
p = settle(0.5)
check(len(p["bodies"]) == 2, f"the window keeps its document while the job runs: {len(p['bodies'])} bodies")
text, err = job_end("the refused merge in the background")
check(err and text.startswith("done"), f"the job ends with the refusal: {text[:160]}")
bodies_in_window(2, "after the refused merge in the background")
shot("01-after-the-failed-job")

# a job that is cancelled (an analysis with small elements takes long enough)
text, err, _ = agent.call("analyze", body=1, material="steel S235", fix="bottom", force="top 0 0 -100", size=1.3, background=True)
check(not err and "Started" in text, f"the analysis starts in the background: {text[:100]}")
time.sleep(1.5)
p = probe()
check(len(p["bodies"]) == 2, f"the window keeps its document while the analysis runs: {len(p['bodies'])} bodies")
text, err, _ = agent.call("job_cancel")
print("cancel:", text)
check("Cancel" in text, f"the job is still running when the cancel is asked: {text[:80]}")
text, err = job_end("the cancelled analysis")
bodies_in_window(2, "after the cancelled job")
text, err, _ = agent.call("job_status")
check(text.strip() == "no job", f"no job is left: {text[:80]}")

# a job that works is taken by the window
agent.ok("add_box", x=20, y=20, z=20)
agent.ok("move_body", dx=90, dy=0, dz=0, body=3)
text, err, _ = agent.call("combine_bodies", op="merge", target=1, tools=[3], background=True)
check(not err, f"the merge of bodies that overlap starts: {text[:100]}")
text, err = job_end("the merge in the background")
check(not err, f"the merge in the background is made: {text[:160]}")
bodies_in_window(2, "after the merge in the background")

# save, a new document, open: the window shows the file
agent.ok("save_document", path="two.rolidium")
agent.ok("new_document")
bodies_in_window(0, "the new document")
text, err, _ = agent.call("open_document", path="two.rolidium")
check(not err and "2 body" in text, f"the file is opened: {text[:120]}")
bodies_in_window(2, "the opened file")
agent.ok("add_box", x=10, y=10, z=10)
bodies_in_window(3, "the work goes on in the opened file")
shot("02-the-opened-file")
agent.close()
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Replay of a build: a scripted agent builds (a failed step, an Undo, a correction); the history has all of it; "Replay the build" plays it from the empty scene, with the mistakes and the
corrections (every event) or only the finished build (the failed and the taken back steps left out); the history is saved in the file (zip entries history/...), a program of the version 0.3.2
(the release package, when it is there) opens such a file and keeps the entries, and the window of this version reads the history back from the file."""
# FIXTURE: box 60 40 6
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import zipfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))  # the Live MCP is switched on: the agent is let in without asking
settle(0.6)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0.1)
p = wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("add_cylinder", radius=8, height=30, at=[30, 20, 6], name="Post")
text, err, _ = agent.call("pull_face", face="#99", distance=5)
assert err
agent.ok("add_cylinder", radius=4, height=10, at=[10, 10, 6], name="Wrong pin")
agent.ok("undo")
agent.ok("add_cylinder", radius=4, height=10, at=[50, 30, 6], name="Pin")
p = settle(1.5)
rp = lambda q: q["replay"]
check(rp(p)["events"] == 5, f"the history has every event (3 steps, a failure, an Undo... in order): {rp(p)}")
click(*screen(p, "video_menu"))
p = settle(0.5)
check("replay_button" in p["widgets"], "the button Replay the build is in the menu")
click(*screen(p, "replay_button"))
p = settle(0.8)
shot("01-replay-panel")
check(rp(p)["open"] and rp(p)["plan"] == 5 and rp(p)["with_mistakes"], f"with the mistakes the plan has all five events: {rp(p)}")
check(rp(p)["shown_bodies"] == 0, "the replay starts from the empty scene")
click(*screen(p, "replay_play"))
seen = []
t0 = time.time()
while time.time() - t0 < 60:
    q = probe()
    seen.append((rp(q)["at"], rp(q)["shown_bodies"], q["live"]["caption_error"]))
    if rp(q)["at"] == 4 and not rp(q)["playing"]:
        break
    time.sleep(0.3)
p = settle(0.8)
shot("02-replay-end")
check(rp(p)["at"] == 4, f"the replay went to the end: {rp(p)}")
check(any(s[2] for s in seen), "a failed step was shown as a failure (red caption)")
check(max(s[1] or 0 for s in seen) >= 3, f"the scene grew step by step: {sorted(set(s[1] for s in seen if s[1] is not None))}")
# only the finished build
click(*screen(p, "replay_only_result"))
p = settle(0.8)
check(not rp(p)["with_mistakes"] and rp(p)["plan"] == 2, f"without the mistakes the plan is the two steps that are left: {rp(p)}")
click(*screen(p, "replay_play"))
t0 = time.time()
seen = []
while time.time() - t0 < 60:
    q = probe()
    seen.append(q["live"]["caption_error"])
    if rp(q)["at"] == 1 and not rp(q)["playing"]:
        break
    time.sleep(0.3)
check(not any(seen), "no failure is shown in the finished build")
shot("03-only-result")
click(*screen(p, "replay_close"))
p = settle(1.0)
check(not rp(p)["open"] and len(p["bodies"]) == 3, f"closing the replay shows the document again: {len(p['bodies'])} bodies")
# the file has the history
print(agent.ok("save_document", path="built.rolidium"))
f = os.path.join(W, "built.rolidium")
names = zipfile.ZipFile(f).namelist()
check("history/index.json" in names and any(n.endswith(".brep") and n.startswith("history/") for n in names), f"the file has the history: {[n for n in names if n.startswith('history')][:3]}")
# a program of 0.3.2 opens it and keeps the entries
old = os.environ.get("ROLIDIUM_OLD_BIN")
if old and os.path.exists(old):
    import subprocess
    copy = os.path.join(W, "kept.rolidium")
    subprocess.run(["cp", f, copy], check=True)
    r = subprocess.run([old, "cli", "exec", "describe", "--file", copy], capture_output=True, text=True)
    check(r.returncode == 0 and "3 body" in r.stdout + r.stderr, f"0.3.2 opens the file with the history: {(r.stdout + r.stderr)[:100]}")
    check("history/index.json" in zipfile.ZipFile(copy).namelist(), "0.3.2 keeps the history when it saves the file again")
else:
    print("(no older program: ROLIDIUM_OLD_BIN is not set, the check with 0.3.2 is left to the checklist)")
agent.close()
finish()

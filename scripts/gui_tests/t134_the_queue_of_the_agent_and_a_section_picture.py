#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The live MCP. A bridge of another build of the program is refused with what to do (the window and the bridge are one program). While a long call of the agent runs, the calls
sent behind it wait in the bridge: the window shows what runs and what waits, `queue_status` is answered at once, and a waiting call that the client cancels is never carried out.
A batch is one call of the window. A snapshot with the section on is taken from where the whole cut is seen, while the view of the window stays as it was."""
# FIXTURE: box 80 14 9
# POINTS: top=40,7,9
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import re
import socket
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
CH = os.environ["ROLIDIUM_WORK"] + "/live.sock"
time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)

# a bridge of another build
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(CH)
s.sendall((json.dumps({"hello": "rolidium-mcp", "root": W, "version": "0.4.1", "build": "0.4.1 0000000"}) + "\n").encode())
s.settimeout(20)
answer = json.loads(s.makefile().readline())
s.close()
print("the answer to a bridge of another build:", answer)
check(answer.get("hello") == "refused" and "different builds" in answer.get("why", "") and "start a new one" in answer["why"], "a bridge of another build is refused with what to do")

# a short time limit of a call (5 s and the grace of 10 s): the analysis below always becomes a job, as it does on a busy machine with the usual limit (R3-1: the test failed
# there, because it expected the result of the analysis as the answer of the call)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": CH}, extra=["--timeout", "5"])
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent of this build is connected", 90)


def send(i, tool, **args):
    agent.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {"name": tool, "arguments": args}}) + "\n")
    agent.p.stdin.flush()


def answers(want):
    """Reads answers until all the ids of `want` came; returns them by id."""
    got = {}
    while not all(i in got for i in want):
        m = json.loads(agent.p.stdout.readline())
        got[m.get("id")] = m["result"]["content"][0]["text"]
    return got


# a long call (an analysis with small elements), three calls behind it; the second of them is given up
send(100, "analyze", body=1, material="steel S235", fix="-x", force="+x 0 0 -100", size=0.8, quick=True, image=False)
time.sleep(0.5)
send(101, "add_box", x=5, y=5, z=5, name="First")
send(102, "add_box", x=6, y=6, z=6, name="Never")
send(103, "add_cylinder", radius=3, height=9, name="Last")
p = wait_for(lambda q: len(q["live"]["waiting"]) >= 2 and q["live"]["running_tool"] == "analyze", "the window shows what runs and what waits", 30)
print("the window: running", p["live"]["running_tool"], "waiting", p["live"]["waiting"])
check(p["live"]["waiting"][:1] == ["add_box"], f"the waiting calls are listed in their order: {p['live']['waiting']}")
shot("01-the-queue-in-the-panel")
t0 = time.time()
send(200, "queue_status")
q = answers([200])[200]
check(time.time() - t0 < 2.0 and "running: 'analyze'" in q and "waiting: 3 call(s)" in q, f"queue_status is answered at once: {q!r}")
agent.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 102}}) + "\n")
agent.p.stdin.flush()
got = answers([100, 101, 103])
result = got[100]
job = re.search(r"goes on as job (\d+)", result)
if job:
    # the calls behind the job waited until it ended (they are answered above); its answer is kept until job_status asks for it
    print("the analysis went on as job", job.group(1))
    t0 = time.time()
    while time.time() - t0 < 600:
        result, err, _ = agent.call("job_status")
        if not result.startswith("running"):
            break
        time.sleep(2)
check(job is not None, f"the analysis over the time limit of a call became a job: {got[100][:200]!r}")
# (job_status gives "done: job N 'analyze' took T s" and then the answer of the call)
check(result.startswith("RESULT:") or (job is not None and result.startswith("done: job") and "\nRESULT:" in result), f"the long call is answered: {result[:400]!r}")
check(102 not in got, "there is no answer for the call that was given up")
p = settle(1.0)
names = [b["name"] for b in p["bodies"]]
check("First" in names and "Last" in names and "Never" not in names, f"the call that was given up was never carried out: {names}")

# a batch: one call of the window, one step of Undo
n0 = len(p["bodies"])
nxt = max(b["number"] for b in json.loads(agent.ok("describe_model"))["bodies"]) + 1
steps0 = settle(0.5)["live"]["steps"]
text = agent.ok("batch", calls=[
    {"tool": "add_box", "args": {"x": 10, "y": 10, "z": 10, "name": "A"}},
    {"tool": "move_body", "args": {"dx": 0, "dy": 40, "dz": 0, "body": nxt}},
    {"tool": "add_cylinder", "args": {"radius": 2, "height": 30, "at": [5, 45, 0], "name": "B"}},
])
p = settle(1.0)
check("batch: 3 steps done" in text and len(p["bodies"]) == n0 + 2, f"the batch made its two bodies: {text[:80]!r}")
check(p["live"]["steps"] == steps0 + 1, f"it was one step of the agent in the window: {p['live']['steps'] - steps0}")
text, err, _ = agent.call("batch", calls=[{"tool": "add_box", "args": {"x": 3, "y": 3, "z": 3}}, {"tool": "pull_face", "args": {"body": 99, "face": "top", "distance": 1}}])
p = settle(0.8)
check(err and "Step 2 of 2" in text and len(p["bodies"]) == n0 + 2, f"a batch that fails leaves nothing: {text[:90]!r}")

# a picture of the section: the camera of the window looks from the kept side, the picture shows the whole cut
agent.ok("set_section", state="on", axis="x", position=40)
agent.ok("camera", view="left")
p = settle(1.5)
cam0 = p["extra"]["camera"]
text, err, png = agent.call("snapshot_view", width=800, height=600)
check(not err and "whole cut" in text and png, f"the snapshot says that it shows the cut: {text!r}")
path = os.path.join(os.environ["GUI_SHOTS"], "t134-section-snapshot.png")
open(path, "wb").write(png)
print("the snapshot:", path)
check(settle(0.5)["extra"]["camera"] == cam0, "the view of the window is as the person left it")
shot("02-the-window-with-the-section")
agent.close()
finish()

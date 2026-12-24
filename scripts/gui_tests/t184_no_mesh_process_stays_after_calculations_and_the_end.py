#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The processes of the mesh generator of the window (R3-1): five strength calculations of an agent through the live MCP (two run to the end, two are cancelled while their
mesh is made, one is refused for the memory before it starts) leave the window no child that ended without its end being collected ("<defunct>") and no child running;
the window closed while a mesh is being made ends that mesh process too."""
# FIXTURE: box 80 14 9
# POINTS: top=40,7,9
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
CH = os.environ["ROLIDIUM_WORK"] + "/live.sock"
time.sleep(1.0)
focus_app_window()
p = settle()
app = app_pid()
check(app is not None, f"the process of the window is found: {app}")
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": CH})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)


def workers():
    return [c for c in children_of(app) if "--mesh-worker" in c[2]]


def send(i, tool, **args):
    agent.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {"name": tool, "arguments": args}}) + "\n")
    agent.p.stdin.flush()


def answer(i):
    while True:
        m = json.loads(agent.p.stdout.readline())
        if m.get("id") == i:
            return m["result"]["content"][0]["text"]


seen = False
# (size, quick, cancel after seconds): run, cancelled, refused, cancelled, run with the rounds of the check
plan = [(2.0, True, None), (0.8, True, 2.0), (0.05, True, None), (0.8, True, 4.0), (3.0, False, None)]
for k, (size, quick, cancel) in enumerate(plan):
    i = 300 + k
    send(i, "analyze", body=1, material="steel S235", fix="-x", force="+x 0 0 -100", size=size, quick=quick, image=False)
    if cancel:
        t0 = time.time()
        while time.time() - t0 < cancel:
            seen |= bool(workers())
            time.sleep(0.05)
        agent.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": i}}) + "\n")
        agent.p.stdin.flush()
    text = answer(i)
    print(f"calculation {k + 1}:", text[:120].replace("\n", " "))
    if k == 2:
        check("it was not started" in text, f"calculation 3 is refused for the memory: {text[:200]!r}")
    elif cancel is None:
        check(text.startswith("RESULT:"), f"calculation {k + 1} runs: {text[:200]!r}")
    t0 = time.time()
    while workers() and time.time() - t0 < 10:
        time.sleep(0.1)
    kids = children_of(app)
    check(all(c[1] != "Z" for c in kids), f"after calculation {k + 1} no child of the window is defunct: {kids}")
    check(not workers(), f"after calculation {k + 1} no mesh process runs: {kids}")
check(seen, "the meshes were made in a process of their own")
shot("01-after-five-calculations")

# the window is closed while a mesh is being made: the mesh process ends with it
send(400, "analyze", body=1, material="steel S235", fix="-x", force="+x 0 0 -100", size=0.8, quick=True, image=False)
t0 = time.time()
while not workers() and time.time() - t0 < 30:
    time.sleep(0.05)
running = workers()
check(bool(running), f"a mesh process runs: {children_of(app)}")
close_app_window()
t0 = time.time()
while os.path.exists(f"/proc/{app}") and time.time() - t0 < 30:
    try:
        q = probe()
        if "confirm_discard" in q.get("widgets", {}):
            click(*screen(q, "confirm_discard"))
    except Exception:
        pass
    time.sleep(0.3)
gone = not os.path.exists(f"/proc/{app}") or open(f"/proc/{app}/stat").read().rsplit(") ", 1)[1].split()[0] == "Z"
check(gone, "the window ended")
t0 = time.time()
while any(os.path.exists(f"/proc/{w[0]}") for w in running) and time.time() - t0 < 10:
    time.sleep(0.1)
left = [w for w in running if os.path.exists(f"/proc/{w[0]}")]
check(not left, f"the mesh process ended with the window: {left}")
agent.close()
finish()

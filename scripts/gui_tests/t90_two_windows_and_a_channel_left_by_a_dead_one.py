#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""One channel of the live MCP per user: a second window says clearly which file the first one listens on and how to switch (the panel shows the message and the button Try again); when the first
window is killed (it leaves the socket file behind) the second one looks again every two seconds and takes the old place over by itself."""
# FIXTURE: box 20 20 5
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
import subprocess
import guitest

BIN = os.environ["ROLIDIUM_APP_BIN"]
MODEL = os.environ["ROLIDIUM_MODEL"]
time.sleep(1.0)
focus_app_window()
p = settle()
check(p["live"]["listening"], "the first window listens")
sock = os.environ["ROLIDIUM_WORK"] + "/live.sock"
check(os.path.exists(sock), "the socket file is there")
env = dict(os.environ)
probe2 = os.environ["ROLIDIUM_WORK"] + "/probe2.json"
env["ROLIDIUM_PROBE"] = probe2
app2 = subprocess.Popen([BIN, MODEL], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
probe1 = guitest.PROBE
try:
    guitest.PROBE = probe2
    time.sleep(5.0)
    focus_app_window()
    q = settle(1.0)
    check(not q["live"]["listening"], "the second window does not listen")
    check(q["live"]["host_error"] and "live.sock" in q["live"]["host_error"], f"it knows the name of the channel: {q['live']['host_error']}")
    click(*screen(q, "video_menu"))
    q = settle(0.5)
    click(*screen(q, "live_button"))
    q = settle(0.8)
    check("live_retry" in q["widgets"], "the panel has the button Try again")
    shot("01-second-window-panel")
    # the first window is killed: it leaves the socket file
    victims = []
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                args = open(f"/proc/{d}/cmdline", "rb").read().split(b"\0")[:-1]
            except OSError:
                continue
            if args == [BIN.encode(), MODEL.encode()] and int(d) != app2.pid:
                victims.append(int(d))
    check(len(victims) == 1, f"the first window was found: {victims}")
    os.kill(victims[0], 9)
    time.sleep(1.0)
    check(os.path.exists(sock), "the killed window left the socket file behind")
    # the second window looks again every two seconds and takes the old place over by itself
    q = wait_for(lambda r: r["live"]["listening"] and not r["live"]["host_error"], "the old place was taken over", 12)
    check(q["live"]["listening"] and not q["live"]["host_error"], f"the old place was taken over: {q['live']}")
    shot("02-second-window-listens")
finally:
    app2.kill()
guitest.PROBE = probe1
finish()

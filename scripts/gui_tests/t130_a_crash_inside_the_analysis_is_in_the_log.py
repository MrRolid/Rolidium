#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A library that ends the program inside the strength analysis (the test hook does what the mesh generator did on a body of 1 728 faces: a message on the standard error, then abort). The log
has the line of the start of the analysis (written before anything is calculated), the message of the standard error and the line CRASH with the signal, and it does not say that the session
ended normally. The next start says that the run before it did not end normally and shows the path of the log."""
# MODELFILE: tests/window/bracket-bottom-held.rolidium
# SCREEN: 1600x1000
# ENV: ROLIDIUM_TEST_ABORT_IN_ANALYSIS=1
from guitest import *
import subprocess

W = os.environ["ROLIDIUM_WORK"]
LOG = os.path.join(W, "state", "rolidium", "rolidium.log")
time.sleep(1.0)
focus_app_window()
wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the bracket is shown", 120)
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
for _ in range(3):
    scroll(-15, 1060, 420)
    settle(0.5)
click(*screen(probe(), "analysis_run"))
# the program is gone: the log is what is left
t0 = time.time()
text = ""
while time.time() - t0 < 30:
    text = open(LOG, encoding="utf-8", errors="replace").read() if os.path.exists(LOG) else ""
    if "CRASH: signal" in text:
        break
    time.sleep(0.3)
tail = text[text.rfind("starting:"):] if "starting:" in text else text
print(tail[-1200:])
check("analysis: started: body 1" in tail, "the log has the line of the start of the analysis")
check("stderr: test: a library ends the program inside the analysis" in tail, "the log has what the library wrote on the standard error")
check("CRASH: signal 6 SIGABRT" in tail, "the log has the line of the crash with the signal")
check("session: ended normally" not in tail, "the log does not say that the session ended normally")
check(tail.find("analysis: started") < tail.find("CRASH: signal"), "the start of the analysis is before the crash")

# the program that crashed is gone when its process is (the system may still be writing its core file, and the marker of the session stays locked that long)
marker = os.path.join(W, "state", "rolidium", "session.running")
check(os.path.exists(marker), "the marker of the session is left behind")
pid = open(marker).read().split()[0]
t0 = time.time()
while os.path.exists(f"/proc/{pid}") and time.time() - t0 < 120:
    time.sleep(0.3)
check(not os.path.exists(f"/proc/{pid}"), "the process of the program is gone")

# the next start: the notice with the path of the log
env = dict(os.environ)
env.pop("ROLIDIUM_TEST_ABORT_IN_ANALYSIS", None)
os.remove(os.environ["ROLIDIUM_PROBE"])
app = subprocess.Popen([os.environ["ROLIDIUM_APP_BIN"]], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    t0 = time.time()
    while not os.path.exists(os.environ["ROLIDIUM_PROBE"]) and time.time() - t0 < 40:
        time.sleep(0.25)
    time.sleep(2.0)
    focus_app_window()
    p = wait_for(lambda q: q.get("crash_notice"), "the next start says that the run before it did not end normally", 30)
    check(p["crash_notice"].endswith("rolidium.log"), f"the notice shows the path of the log: {p['crash_notice']}")
    shot("01-the-notice-of-the-next-start")
    text = open(LOG, encoding="utf-8", errors="replace").read()
    check("session: the run before this one did not end normally" in text, "the log of the next start says so too")
    click(*screen(p, "crash_notice_ok"))
    p = settle(0.8)
    check(not p.get("crash_notice"), "OK closes the notice")
finally:
    app.terminate()
    app.wait(timeout=20)
text = open(LOG, encoding="utf-8", errors="replace").read()
last = text.rstrip().splitlines()[-1]
check("session: ended normally" in last, f"a program that is closed (here by the signal of the test) ends properly: {last}")
check(not os.path.exists(os.path.join(W, "state", "rolidium", "session.running")), "and its marker of the session is gone")
finish()

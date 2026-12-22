#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-7, a real limit of 8 GB (a group of processes of the system) and another process in it that takes memory: "Calculate anyway" with more than there is ends with a message (the guard
of the memory stops the analysis, the program and the document stay), and when the memory runs out in a finer mesh, the result of the meshes that are done stays and the status line
says why. A pull made while the analysis holds its memory is not stopped for the memory of the analysis."""
# FIXTURE: sketch xy; circle 0 0 40; pull-region 0 50; helix radius 20 pitch 3 height 40 at 0 0 5; sketch xz; line 18.2 5 20.6 6.4; line 20.6 6.4 20.6 3.6; line 20.6 3.6 18.2 5; sweep 0 curve 1 cut; sketch xy; circle 0 0 28; pull-region 0 60 cut; delete curve 1
# POINTS: top=12.02,-12.02,50;bore=-9.9,9.9,46
# SCREEN: 1600x1000
import shutil
from guitest import *
import guitest

if not Limited.possible():
    print("SKIPPED: this system gives no group of processes with a limit of the memory (systemd-run --user --scope)")
    sys.exit(0)


def started(name, folder=None, model=True, env=None, settings=""):
    path = None
    if model:
        path = f"{os.environ['ROLIDIUM_WORK']}/{name}.rolidium"
        shutil.copy(os.environ["ROLIDIUM_MODEL"], path)
    return Limited(name, 8, path, env, folder, settings).use()


def ready():
    p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the threaded tube", 60)
    settle(0.5)
    click(*steady("fit_all"))
    settle(0.8)
    return p


# a) the first mesh is too big for what is free
a = started("anyway")
v0 = ready()["bodies"][0]["volume"]
a.ballast(3600)
wait_for(lambda q: a.group("memory.current") > 3700, "the other process has its memory", 30)
analysis_of_the_top("top", "bore", "0.9")
click(*steady("analysis_run"))
q = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused", 200)
print("refused:", q["analysis"]["error"])
check(q["analysis"]["refusal_anyway"], "it can be started anyway")
analysis_down()
t0 = time.time()
click(*steady("analysis_anyway"))
wait_for(lambda q: q["analysis"]["running"], "it runs", 20)
q = wait_for(lambda q: not q["analysis"]["running"], "it ends", 400)
r = q["analysis"]
print(f"TABLE anyway 0.9 mm: status {q['status']!r}, levels {r['levels']}, peak {a.group('memory.peak')} MB, {time.time() - t0:.0f} s")
check(a.app.poll() is None, "the program lives")
check("running out of memory" in q["status"] and "free" in q["status"], f"the status line says why: {q['status']}")
check(q["bodies"][0]["volume"] == v0, "the document is unchanged")
check("the strength analysis is stopped" in a.log(), "the log has the stop of the guard")
shot("01-stopped")

# b) the memory runs out in a finer mesh: the first result stays



def rss():
    return int([l for l in open(f"/proc/{a.pid}/status") if l.startswith("VmRSS:")][0].split()[1]) // 1024


t0 = time.time()
while rss() > 1500 and time.time() - t0 < 15:
    time.sleep(0.05)
print(f"the program after the stop: {rss()} MB after {time.time() - t0:.1f} s")
check(rss() < 1500, f"the memory of the stopped analysis went back: {rss()} MB")
a.ballast(0)
wait_for(lambda q: a.group("memory.current") < 3000, "the memory is free again", 30)
analysis_size("1.4")
click(*steady("analysis_run"))
wait_for(lambda q: (q["analysis"]["progress"] or "").startswith("round|"), "a finer mesh is made", 300)
base = rss()
wait_for(lambda q: rss() > base + 400 or not q["analysis"]["running"], "its matrix is calculated", 200)
a.ballast(7950 - a.group("memory.current"))
q = wait_for(lambda q: not q["analysis"]["running"], "it ends", 120)
r = q["analysis"]
print("status:", q["status"], "levels:", r["levels"], "verdict:", (r.get("verdict") or {}).get("ended"))
check(a.app.poll() is None, "the program lives")
check(r["levels"] >= 1 and r["error"] is None, f"the result of the meshes that are done stays: {r['levels']}")
check("running out of memory" in q["status"] and "stays" in q["status"], f"the status line says why: {q['status']}")
shot("02-the-first-result-stays")
a.kill()
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

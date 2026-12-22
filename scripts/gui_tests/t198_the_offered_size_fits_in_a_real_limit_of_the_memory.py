#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-7, a real limit of 8 GB (a group of processes of the system): the strength analysis of a threaded tube with elements that are too small is refused with the numbers (the nodes, the
memory needed and free) and without a start; the size of the elements that the panel offers really goes through within the limit. The numbers go into the table of the report."""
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


a = started("offer")
ready()
analysis_of_the_top("top", "bore", "0.7")
click(*steady("analysis_run"))
q = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused", 200)
e = q["analysis"]["error"]
print("refused:", e)
check("0.7 mm" in e and "elements)" in e and "7." in e and "GB free" in e, "with the size, the elements, the memory needed and free")
check(not q["analysis"]["refusal_anyway"], "more than the limit of the group: it is not offered to start anyway")
offered = q["analysis"]["refusal_size"]
print("peak while refusing:", a.group("memory.peak"), "MB")
check(offered and offered > 0.7, f"a size is offered: {offered}")
shot("01-refused")
analysis_down()
click(*steady("analysis_use_size"))
settle(0.5)
analysis_down()
t0 = time.time()
click(*steady("analysis_run"))
wait_for(lambda q: q["analysis"]["running"], "it runs", 20)
q = wait_for(lambda q: not q["analysis"]["running"], "the calculation with the offered size ends", 600)
r = q["analysis"]
peak = a.group("memory.peak")
print(f"TABLE offered size {offered} mm: levels {r['levels']}, peak {peak} MB, {time.time() - t0:.0f} s, {r.get('verdict')}")
check(r["error"] is None and r["levels"] >= 1, f"the offered size goes through: {r['error']}")
check(peak < 8192 and a.app.poll() is None, f"within the limit: {peak} MB")
for line in a.log().splitlines():
    if "analysis" in line and ("memory" in line or "nodes" in line):
        print("LOG", line[:300])
shot("02-calculated")
a.kill()
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

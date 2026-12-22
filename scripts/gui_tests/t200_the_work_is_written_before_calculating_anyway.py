#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-7: before every "Calculate anyway" the unsaved work is written as an autosave and the calculation starts only then. The program is killed during such a calculation (a real limit of
8 GB): the next start offers the whole work with the last change (the setup of the analysis, which was changed last). When the copy cannot be written, the person is told before anything
starts, and the next press calculates without it."""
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


a = started("killed", settings="autosave_minutes=60\n")
p = ready()
v0 = p["bodies"][0]["volume"]
saves = a.dir + "/data/rolidium"
a.ballast(3600)
wait_for(lambda q: a.group("memory.current") > 3700, "the other process has its memory", 30)
analysis_of_the_top("top", "bore", "0.9")
click(*steady("analysis_run"))
q = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused", 200)

# the copy cannot be written: the folder of the autosaves is not writable
os.makedirs(saves, exist_ok=True)
os.chmod(saves, 0o500)
analysis_down()
click(*steady("analysis_anyway"))
q = wait_for(lambda q: q["analysis"]["error_note"], "the failure is said", 20)
print("not written:", q["status"])
check("could not be written" in q["status"] and not q["analysis"]["running"], "and nothing was started")
shot("01-the-copy-could-not-be-written")
os.chmod(saves, 0o700)
q = settle(0.5)
check("analysis_anyway" in q["widgets"], "the button is still there")
analysis_down()
click(*steady("analysis_anyway"))
wait_for(lambda q: q["analysis"]["running"], "the next press calculates", 20)
check(not os.path.exists(saves + "/autosave.rolidium"), "without the copy, as it was said")
analysis_down()
click(*steady("analysis_cancel"))
wait_for(lambda q: not q["analysis"]["running"], "cancelled", 30)

# the last change: a load is removed and another size is typed; then the copy is written before the start
analysis_size("0.91")
click(*steady("analysis_run"))
q = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused again", 200)
analysis_down()
click(*steady("analysis_anyway"))
q = wait_for(lambda q: q["analysis"]["running"], "it runs", 20)
check(os.path.exists(saves + "/autosave.rolidium"), "the copy was on the disk when the calculation started")
log = a.log()
check("the unsaved work was written before the calculation" in log, "and the log says so")
time.sleep(2.0)
a.kill()
b = started("killed", folder=a.dir, model=False)
wait_for(lambda q: "recovery_restore" in q["widgets"], "the next start offers the unsaved work", 40)
shot("02-offered")
click(*steady("recovery_restore"))
q = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "it is restored", 60)
check(close(q["bodies"][0]["volume"], v0, 0.01), "the body")
if "analysis_hold" not in probe()["widgets"]:
    click(*steady("analysis_header"))
q = settle(1.0)
r = q["analysis"]
print("restored:", r["fixed"], r["loads"], r["size_field"])
check(r["fixed"] == 1 and r["loads"] == 1 and r["size_field"] == "0.91", "the setup of the analysis with the last change")
b.kill()
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

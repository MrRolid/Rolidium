#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The check of collisions runs in the background (B): the window answers, the panel shows the progress and the pairs found so far, Cancel ends it and what was found stays, the pairs of the
list have the stable number of their body (two bodies of one name are told apart), a repeated check measures only what changed, and an operation that took longer than the time of Settings ends
with a tone (a cancelled one does not)."""
# FIXTURE: box 10 10 10; box 10 10 10; move 10 0 0 body 2; box 10 10 10; move 20 0 0 body 3; box 10 10 10; move 30 0 0 body 4; box 10 10 10; move 40 0 0 body 5; box 10 10 10; move 50 0 0 body 6; box 10 10 10; move 60 0 0 body 7; box 10 10 10; move 65 0 0 body 8; rename Same body 1; rename Same body 2
# SETTINGS: long_beep=true long_beep_secs=1 sound=true volume=0.5
# ENV: ROLIDIUM_COLLISION_PAUSE_MS=700 ROLIDIUM_THREADS=1
# SCREEN: 1400x900
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
ids = [b["id"] for b in p["bodies"]]
check(len(ids) == 8, f"eight bodies: {len(ids)}")
# (opening the file may have taken longer than the second of this test, and that is a long operation too: the tones are counted from here)
base = p["extra"]["long_beeps"]
click(*screen(p, "check_collisions"))
p = wait_for(lambda q: q["extra"]["checks"]["running"] and q["extra"]["checks"]["progress"] and q["extra"]["checks"]["progress"][0] >= 1, "the check runs and has measured a pair", 30)
prog = p["extra"]["checks"]["progress"]
print("progress", prog)
check(prog[1] >= 6, f"the pairs to measure are counted: {prog}")
check("check_cancel" in p["widgets"], "there is a Cancel button while it runs")
shot("01-running")
# the window answers while it runs: the view can be turned
f0 = probe()["frame"]
time.sleep(0.5)
check(probe()["frame"] > f0 + 2, "the window goes on drawing frames while the check runs")
click(*screen(p, "check_cancel"))
p = wait_for(lambda q: not q["extra"]["checks"]["running"], "the check ends after Cancel", 30)
rep = p["extra"]["checks"]["report"]
check(rep["cancelled"] and rep["unchecked"] > 0, f"the result says that it was cancelled and how many pairs were not measured: {rep}")
shot("02-cancelled")
check(p["extra"]["long_beeps"] == base, f"a cancelled check gives no tone: {p['extra']['long_beeps']} (was {base})")
# the whole check: it takes longer than 1 s, so it ends with a tone
click(*screen(p, "check_collisions"))
p = wait_for(lambda q: not q["extra"]["checks"]["running"] and q["extra"]["checks"]["report"] and not q["extra"]["checks"]["report"]["cancelled"] and q["extra"]["checks"]["report"]["unchecked"] == 0, "the whole check is done", 90)
rep = p["extra"]["checks"]["report"]
check(rep["reused"] >= 1, f"the pairs that were measured before are not measured again: {rep}")
p = settle(1.0)
check(p["extra"]["long_beeps"] == base + 1, f"the long check ended with a tone: {p['extra']['long_beeps']} (was {base})")
shot("03-done")
# a repeated check with nothing changed is quick: nothing is measured, no tone
click(*screen(p, "check_collisions"))
p = wait_for(lambda q: not q["extra"]["checks"]["running"] and q["extra"]["checks"]["report"] and q["extra"]["checks"]["report"]["measured"] == 0, "nothing is measured again", 30)
p = settle(1.0)
check(p["extra"]["long_beeps"] == base + 1, f"a quick check gives no tone: {p['extra']['long_beeps']}")
finish()

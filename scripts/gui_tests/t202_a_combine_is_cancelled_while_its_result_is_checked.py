#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A cut of two bodies whose result is compared with an estimate (R4-1), made long here: every operation counts as a slow one and the points of the estimate are counted slowly. The window goes on
drawing and answers to the mouse meanwhile; Esc ends the operation in under one second, the status line says that it was cancelled (not that the result is invalid), both bodies stay as they were, and
the next command works."""
# FIXTURE: box 40 30 20; box 20 20 20; move 30 20 10 body 2
# POINTS: first=5,5,20;second=45,35,30
# ENV: ROLIDIUM_SLOW_BOOLEAN_MS=0 ROLIDIUM_TEST_SLOW_ESTIMATE_MS=60000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
before = [b["volume"] for b in p["bodies"]]
check(len(before) == 2, f"two bodies: {before}")
key("i")
settle(0.5)
for name in ("first", "second"):
    x, y = screen(probe(), name)
    move(x, y)
    time.sleep(0.4)
    click(x, y)
    time.sleep(0.4)
p = settle(0.6)
check(p["combine"]["target"] is not None and len(p["combine"]["tools"]) == 1, f"the target and the tool: {p['combine']}")
click(*steady("combine_op_cut"))
settle(0.3)
click(*steady("combine_apply"))
wait_for(lambda q: q["busy"], "the cut runs", 10)
p = wait_for(lambda q: "busy_cancel" in q["widgets"], "the Cancel button is there", 15)
# the cut of two boxes takes a moment: what lasts is the estimate
time.sleep(2.0)
check(probe()["busy"], "the result is still being checked")
f0, t0 = probe()["frame"], time.time()
for i in range(20):
    move(500 + 10 * i, 400)
    time.sleep(0.1)
frames, dt = probe()["frame"] - f0, time.time() - t0
check(frames / dt > 2, f"the window draws meanwhile: {frames} frames in {dt:.1f} s")
shot("01-checking")
t0 = time.time()
key("Escape")
p = wait_for(lambda q: not q["busy"], "the window is free again", 5)
dt = time.time() - t0
shot("02-cancelled")
check(dt < 1.0, f"the window is usable {dt:.2f} s after Esc")
check("Cancelled" in p["status"] and "invalid" not in p["status"], f"the status line says cancelled: {p['status']}")
check("background" not in p["status"], f"the calculation was stopped, not given up: {p['status']}")
check([b["volume"] for b in p["bodies"]] == before, f"the bodies are as they were: {[b['volume'] for b in p['bodies']]}")
finish()

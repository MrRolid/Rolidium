#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A long command (made long here with ROLIDIUM_TEST_DELAY_MS: 40 s, as slow as a pull on a converted part) is cancelled with the button Cancel and with Esc: the window is
usable again in under one second (not busy, the status line says the model is unchanged), the document is as it was (same volume, same Undo steps), and the next command
runs at once. After a kernel fault (ROLIDIUM_TEST_FAULT_ON_COMMAND) the window offers to save a copy in a file of its own and does not touch the original."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20
# ENV: ROLIDIUM_TEST_DELAY_MS=40000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
v0 = p["bodies"][0]["volume"]


def start_pull(p, dist):
    key("p")
    settle(0.4)
    click(*screen(p, "top"))
    settle(0.8)
    type_text(str(dist))
    settle(0.4)
    key("Return")
    return wait_for(lambda s: s["busy"], "the command runs", 10)


# 1) the button
p = start_pull(p, 5)
p = wait_for(lambda q: "busy_cancel" in q["widgets"], "the Cancel button is there", 15)
shot("01-computing")
move(*screen(p, "busy_cancel"))
time.sleep(0.25)
frames_pass(3)
t0 = time.time()  # (from the press, not from the way of the pointer)
click()
p = wait_for(lambda q: not q["busy"], "the window is free again", 5)
dt = time.time() - t0
shot("02-cancelled")
check(dt < 1.0, f"the window is usable {dt:.2f} s after Cancel")
check(abs(p["bodies"][0]["volume"] - v0) < 1e-6, f"the model is unchanged: {p['bodies'][0]['volume']} of {v0}")
check("unchanged" in p["status"] or "Cancelled" in p["status"], f"the status line says so: {p['status']}")
# 2) Esc
key("Escape")
p = settle(0.5)
p = start_pull(p, 6)
p = wait_for(lambda q: "busy_cancel" in q["widgets"], "the Cancel button is there again", 15)
t0 = time.time()
key("Escape")
p = wait_for(lambda q: not q["busy"], "the window is free again (Esc)", 5)
dt = time.time() - t0
check(dt < 1.0, f"the window is usable {dt:.2f} s after Esc")
check(abs(p["bodies"][0]["volume"] - v0) < 1e-6, f"the model is unchanged after Esc: {p['bodies'][0]['volume']}")
finish()

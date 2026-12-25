#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A pull whose calculation does not look at the cancel flag (simulated: the first command sleeps a minute, as a calculation of the kernel on the faces of a thread
ran for minutes): after the limit of Settings (here 2 s) the window offers to cancel it by itself; Cancel gives the calculation up within two seconds, the window
takes input again at once, the model is unchanged and the status line says so; the next pull is made normally (the result of the old calculation, when it ends,
is thrown away). D177."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20
# SETTINGS: op_limit_secs=2
# ENV: ROLIDIUM_TEST_STUCK_MS=60000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
v0 = p["bodies"][0]["volume"]
key("p")
settle(0.4)
click(*screen(probe(), "top"))
p = settle(0.5)
check(len(p["selection"]) == 1, f"the top is selected: {p['selection']}")
type_text("5")
key("Return")
p = wait_for(lambda q: q["busy"], "the pull is being calculated", 10)
check("limit_cancel" not in p["widgets"], "no offer before the limit")
p = wait_for(lambda q: "limit_cancel" in q["widgets"], "the offer to cancel after the limit of 2 s", 10)
check((p["extra"]["busy_secs"] or 0) >= 2.0, f"the offer comes after the limit: {p['extra']['busy_secs']}")
shot("01-offer")
p = settle(0.5)  # the first frame of a window measures it: its place is final in the next one
x, y = screen(p, "limit_cancel")
move(x, y)
time.sleep(0.25)
frames_pass(3)  # (the way of the pointer to the button is not the time of the cancel)
t = time.time()
click()
p = wait_for(lambda q: not q["busy"], "the stuck calculation is given up", 5)
took = time.time() - t
print(f"given up {took:.2f} s after Cancel")
check(took < 2.0, f"Cancel takes effect within two seconds: {took:.2f} s")
check("Cancelled" in p["status"] and "unchanged" in p["status"], f"the status line says the model is unchanged: {p['status']}")
check("thrown away" in p["status"], f"and that the old calculation ends in the background: {p['status']}")
check(len(p["bodies"]) == 1 and close(p["bodies"][0]["volume"], v0, 0.01), f"the model is unchanged: {p['bodies']}")
check("limit_cancel" not in p["widgets"], "the offer is gone")
shot("02-given-up")

# the window takes the next pull at once, on a new thread of calculation
click(*screen(probe(), "top"))
p = settle(0.5)
type_text("5")
key("Return")
p = wait_for(lambda q: not q["busy"] and not close(q["bodies"][0]["volume"], v0, 0.01), "the next pull is made", 30)
check(close(p["bodies"][0]["volume"], 40 * 30 * 25, 0.01), f"the box is 25 high: {p['bodies'][0]['volume']}")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo takes it back", 30)
finish()

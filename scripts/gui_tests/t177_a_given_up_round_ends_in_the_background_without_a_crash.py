#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A round that does not stop at a cancel (simulated: the first round is calculated and then holds its thread, as a round of the kernel ran on for seconds):
Cancel gives it up; when it wakes, its thread goes on with the meshes of the rounded body on a thread that was given up, whose calls of the kernel are all
refused, and ends. The window runs on, the late result is thrown away, the model is unchanged and the next round is made. (The end of the program by an
exception of the native side, "point_in_solid: cancelled", is reproduced by the kernel test abandon_round.rs.) D178."""
# FIXTURE: box 40 30 20
# POINTS: e1=0,0,10;top=20,15,20
# SETTINGS: op_limit_secs=1
# ENV: ROLIDIUM_TEST_STUCK_AFTER_MS=5000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
v0 = p["bodies"][0]["volume"]
click(*screen(p, "e1"))
p = settle(0.6)
check("panel_field_0" in p["widgets"], "the field with the radius is next to the chosen edge")
click(*steady("panel_field_0"))
key("a", ctrl=True)
type_text("5")
key("Return")
p = wait_for(lambda q: "limit_cancel" in q["widgets"], "the offer to cancel after the limit of 1 s", 10)
click(*steady("limit_cancel"))  # the first frame of a window measures it: the button is clicked where it stays
p = wait_for(lambda q: not q["busy"], "the round is given up", 5)
check("thrown away" in p["status"], f"the status line says the old calculation ends in the background: {p['status']}")
check(close(p["bodies"][0]["volume"], v0, 0.01), f"the model is unchanged: {p['bodies']}")
late0 = p["extra"]["late_answers"]
shot("01-given-up")

# the thread that was given up wakes, asks the kernel about the rounded body and ends; the window stays
p = wait_for(lambda q: q["extra"]["late_answers"] > late0, "the given-up round ends by itself and its result is thrown away", 20)
p = settle(1.0)
check(close(p["bodies"][0]["volume"], v0, 0.01), f"the late result did not change the model: {p['bodies']}")

# the next round is made
key("Escape")
settle(0.3)
click(*screen(probe(), "e1"))
p = settle(0.6)
click(*steady("panel_field_0"))
key("a", ctrl=True)
type_text("5")
key("Return")
want = 24000.0 - (1 - 3.141592653589793 / 4) * 25 * 20
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], want, 0.5), "the next round is made", 30)
shot("02-next-round")
finish()

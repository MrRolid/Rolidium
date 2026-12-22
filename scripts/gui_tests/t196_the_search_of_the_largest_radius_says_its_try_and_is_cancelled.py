#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-6b: a round that does not fit looks for the largest radius that does; the box of the calculation says which try runs, and a cancel between or in the tries ends the search as
cancelled (not with a wrong largest radius). Every try is slowed down here."""
# FIXTURE: box 40 30 20
# POINTS: e1=0,0,10
# ENV: ROLIDIUM_TEST_TRY_MS=700
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box", 60)
p = settle()
v0 = p["bodies"][0]["volume"]


def big_round():
    x, y = screen(probe(), "e1")
    move(x, y)
    time.sleep(0.6)
    click(x, y)
    settle(0.4)
    click(*steady("panel_field_0"))
    key("a", ctrl=True)
    type_text("45")
    key("Return")


big_round()
p = wait_for(lambda q: q["extra"]["search_try"] and "busy_try" in q["widgets"], "the box says which try runs", 20)
first = p["extra"]["search_try"]
p = wait_for(lambda q: q["extra"]["search_try"] and q["extra"]["search_try"][0] > first[0], "and goes on with the next one", 10)
check(p["extra"]["search_try"][1] == 15, f"at most 15 tries: {p['extra']['search_try']}")
shot("01-search")
t0 = time.time()
key("Escape")
while time.time() - t0 < 10 and probe()["busy"]:
    time.sleep(0.02)
took = time.time() - t0
p = settle(0.2)
check(took < 2.0, f"the search ended {took:.2f} s after Esc")
check("Cancelled" in p["status"] and "radius" not in p["status"], f"as cancelled: {p['status']}")
check(close(p["bodies"][0]["volume"], v0), "the model is unchanged")
key("Escape")
settle(0.2)
big_round()
p = wait_for(lambda q: not q["busy"] and "largest radius" in q["status"], "the whole search tells the largest radius", 60)
print(p["status"])
finish()

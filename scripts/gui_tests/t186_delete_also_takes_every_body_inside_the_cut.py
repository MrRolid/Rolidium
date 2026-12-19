#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A cut over three small bodies that lie wholly inside it and one body it takes only in part (R3-2): the cut is made on the one, the status line names the three
and "Delete also ..." offers all of them at once. The button deletes the three and only them, and one Undo brings back the cut and the three bodies."""
# FIXTURE: box 30 10 25; move 20 0 0 body 1; box 3 4 4; move 2 2 8 body 2; box 3 4 4; move 7 2 8 body 3; box 3 4 4; move 12 2 8 body 4; sketch xy 20; rect 0 0 30 30
# POINTS: in=5,25,20
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 4 and not q["busy"], "the four bodies are shown", 60)
v0 = sorted(b["volume"] for b in p["bodies"])
names = sorted(b["name"] for b in p["bodies"][1:])
key("p")
settle(0.3)
click(*screen(probe(), "in"))
settle(0.4)
type_text("-15")
settle(0.3)
key("Return")
p = wait_for(lambda q: not q["busy"] and "status_action" in q["widgets"], "the cut and the offer", 60)
check(all(f"'{n}'" in p["status"] for n in names), f"the status line names all three: {p['status']}")
big = max(p["bodies"], key=lambda b: b["volume"])
check(close(big["volume"], 30 * 10 * 25 - 10 * 10 * 15, 0.01), f"the body was cut in part: {big['volume']}")
check(len(p["bodies"]) == 4, "the three bodies inside the cut are still there")
shot("01-offer")
p = settle(0.4)
click(*screen(p, "status_action"))
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1, "the three are deleted", 30)
check(close(p["bodies"][0]["volume"], 30 * 10 * 25 - 10 * 10 * 15, 0.01), "only the body that was cut stays")
shot("02-deleted")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 4, "one Undo", 30)
v = sorted(b["volume"] for b in p["bodies"])
check(all(close(a, b, 0.001) for a, b in zip(v, v0)), f"one Undo brings back the cut and the three bodies: {v} vs {v0}")
finish()

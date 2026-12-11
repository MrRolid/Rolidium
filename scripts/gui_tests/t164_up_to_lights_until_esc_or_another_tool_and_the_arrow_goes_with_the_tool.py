#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""D174: the button Up to of the panel of a region stays lit while it waits for the target, and the status line asks for it; Esc puts it out. After another click on it a change
to the tool Select puts it out too. A region chosen with the tool Pull shows the arrow of the pull and the panel; a change to Select takes both away."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: top=8,0,100;c=0,0,100;t0=15.007,5.433,100;t2=15.007,-5.433,100;t4=2.798,15.713,100;t6=12.208,10.280,100;t8=-12.208,10.280,100;t10=-2.798,15.713,100;t12=-15.007,-5.433,100;t14=-15.007,5.433,100;t16=-2.798,-15.713,100;t18=-12.208,-10.280,100;t20=12.208,-10.280,100;t22=2.798,-15.713,100;r0=21,0,100;void=150,150,0
from guitest import *
from pin_star import make_tips

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the pin is shown", 60)
v0 = p["bodies"][0]["volume"]
make_tips()
key("p")
settle(0.3)
click(*screen(probe(), "r0"))
p = settle(0.6)
check("pull_arrow" in p["widgets"] and "pull_up_to" in p["widgets"], "the tip shows its arrow and its panel")
click(*screen(p, "pull_up_to"))
p = settle(0.4)
check(p["extra"]["up_to"] and "pull_up_to_lit" in p["widgets"], "Up to waits and is lit")
check(p["status"].startswith("Up to: click"), f"the status line asks for the target: {p['status']}")
shot("01-up-to-lit")
time.sleep(1.0)
p = settle(0.3)
check("pull_up_to_lit" in p["widgets"], "it stays lit while it waits")
key("Escape")
p = settle(0.4)
check(not p["extra"]["up_to"] and "pull_up_to_lit" not in p["widgets"], "Esc puts it out")
shot("02-after-esc")
# again, and then another tool
if "pull_up_to" not in p["widgets"]:
    click(*screen(probe(), "r0"))
    p = settle(0.5)
click(*screen(p, "pull_up_to"))
p = settle(0.4)
check(p["extra"]["up_to"] and "pull_up_to_lit" in p["widgets"], "Up to waits again")
click(*screen(p, "tool_select"))
p = settle(0.5)
check(p["tool"] == "Select" and not p["extra"]["up_to"] and "pull_up_to_lit" not in p["widgets"], f"another tool puts it out: {p['tool']} {p['extra']['up_to']}")
check("pull_arrow" not in p["widgets"] and "pull_up_to" not in p["widgets"] and not p["extra"]["regions_selected"], f"the arrow and the panel are gone with the tool: {p['extra']['regions_selected']}")
shot("03-select-takes-the-arrow")
# the key S does the same
key("p")
settle(0.3)
click(*screen(probe(), "r0"))
p = settle(0.5)
check("pull_arrow" in p["widgets"], "the arrow is back")
key("s")
p = settle(0.5)
check(p["tool"] == "Select" and "pull_arrow" not in p["widgets"], f"S takes the arrow away too: {p['tool']}")
check(close(sum(x["volume"] for x in p["bodies"]), v0, 0.5), "nothing was pulled")
finish()

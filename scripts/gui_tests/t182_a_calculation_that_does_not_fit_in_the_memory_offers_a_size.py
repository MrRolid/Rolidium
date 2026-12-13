#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A calculation that does not fit in the free memory (D179): the program is told that 400 MB are free, the bracket of the examples is held and loaded and calculated
with elements of 1.2 mm. The calculation is not started: the panel says why (the memory it needs, the free memory, the size that fits) and offers a button with that
size; the button puts the size into the field and the message goes."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# SCREEN: 1600x1000
# ENV: ROLIDIUM_TEST_FREE_MB=400
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)


def down():
    """The right column scrolls: the panel Analysis is brought into view."""
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
click(*screen(probe(), "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
p = probe()
check(p["analysis"]["fixed"] == 1 and p["analysis"]["loads"] == 1, f"one face held, one load: {p['analysis']}")
click(*screen(p, "analysis_size"))
key("a", ctrl=True)
type_text("1.2")
settle(0.6)
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused", 120)
p = settle(1.0)
a = p["analysis"]
print("analysis:", {k: a[k] for k in ("error", "refusal_size", "size_field", "levels")})
check(a["levels"] == 0, "nothing was calculated")
e = a["error"]
check("of memory" in e and "free" in e and "fit" in e, f"the message says the memory, the free memory and what fits: {e}")
size = a["refusal_size"]
check(size is not None and size > 1.2, f"a larger size is offered: {size}")
shot("01-refused")
down()
click(*screen(probe(), "analysis_use_size"))
p = settle(0.8)
a = p["analysis"]
check(a["error"] is None, f"the message goes: {a['error']}")
check(abs(float(a["size_field"]) - size) <= 0.01 * size, f"the size field has the offered size as it is written: {a['size_field']} against {size}")
shot("02-the-size-taken")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The guard of the memory of the analysis (D181): the program is told that 1500 MB are free of 64 GB, the bracket of the examples is held, loaded and calculated with
elements of 1.2 mm. It does not fit in the free memory (the estimate with 15 % added and 1 GB left to the system), but it is far below the physical memory: the panel
says why with the numbers and offers both the size that fits and "Calculate anyway" with its warning, and the status line says that the calculation did not run (not
"Calculating ..."). "Calculate anyway" calculates the first mesh; the rounds of the check end because a finer mesh would not fit, and the result stays."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# SCREEN: 1600x1000
# ENV: ROLIDIUM_TEST_FREE_MB=1500 ROLIDIUM_TEST_TOTAL_MB=64000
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
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["error"], "the calculation is refused", 180)
p = settle(1.0)
a = p["analysis"]
print("analysis:", {k: a[k] for k in ("error", "refusal_size", "refusal_anyway", "levels")}, "status:", p["status"])
check(a["levels"] == 0, "nothing was calculated")
e = a["error"]
check("of memory" in e and "free" in e and "15 %" in e and "1 GB" in e, f"the message says the memory, the free memory and the rule: {e}")
check(a["refusal_size"] is not None and a["refusal_size"] > 1.2, f"a larger size is offered: {a['refusal_size']}")
check(a["refusal_anyway"], "the calculation can be started anyway")
down()
p = settle(0.8)
check("analysis_use_size" in p["widgets"] and "analysis_anyway" in p["widgets"], f"both buttons are shown: {sorted(w for w in p['widgets'] if w.startswith('analysis'))}")
check("Calculating" not in p["status"] and "not run" in p["status"], f"the status line says that the calculation did not run: {p['status']}")
shot("01-refused-with-both-buttons")
click(*screen(p, "analysis_anyway"))
p = wait_for(lambda q: q["analysis"]["running"], "the calculation runs", 30)
p = wait_for(lambda q: not q["analysis"]["running"], "the calculation ends", 1500)
p = settle(1.0)
a = p["analysis"]
print("analysis:", {k: a.get(k) for k in ("error", "levels", "verdict")}, "status:", p["status"])
check(a["error"] is None and a["levels"] >= 1, f"the first mesh is calculated: {a['error']}")
ended = (a.get("verdict") or {}).get("ended", "")
check("would not fit in the memory" in ended, f"the rounds end for the memory and the result stays: {ended}")
shot("02-calculated-anyway")
finish()

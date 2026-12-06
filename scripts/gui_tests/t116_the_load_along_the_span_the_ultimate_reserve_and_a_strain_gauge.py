#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The static test of a beam like a wing (D125): the end is held, the TOTAL force along the span on the top (elliptic), a strain gauge is glued on the top near the root; the calculation says the yield safety at the limit
load and the reserve factor at 1.5 times it, the gauge reads the strain (microstrain) and the stress, and the arrows of the load and the ring of the gauge are in the view."""
# FIXTURE: box 20 100 10
# POINTS: top=10,60,10;end=10,0,5;gauge_at=10,25,10
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the beam is shown", 120)
settle(1.0)


def down():
    # the panel of the analysis is long: scroll to its end (a scroll is smoothed, one is not enough)
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "end"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
check(len(probe()["analysis"]["fixed_dofs"]) == 1, f"the end is held: {probe()['analysis']['fixed_dofs']}")
# the total force along the span on the top, elliptic, down
click(*screen(probe(), "top"))
settle(0.6)
down()
click(*screen(probe(), "analysis_dir"))
settle(0.4)
click(*screen(probe(), "analysis_dir_5"))
settle(0.4)
click(*screen(probe(), "analysis_span"))
settle(0.6)
loads = probe()["analysis"]["loads_list"]
check(len(loads) == 1 and loads[0]["kind"] == "span" and loads[0]["axis"] == 1 and loads[0]["dir"][2] == -1.0, f"the force along the span, the axis found by itself (y, the long side): {loads}")
shot("01-the-load-along-the-span")
# a strain gauge on the top near the root, reading along the beam (+Y): a click on the part
click(*screen(probe(), "analysis_dir"))
settle(0.4)
click(*screen(probe(), "analysis_dir_2"))
settle(0.4)
click(*screen(probe(), "analysis_gauge"))
settle(0.4)
click(*screen(probe(), "gauge_at"))
settle(0.6)
gauges = probe()["analysis"]["gauges"]
check(len(gauges) == 1 and abs(gauges[0]["at"][2] - 10.0) < 0.5 and gauges[0]["dir"][1] == 1.0, f"a gauge on the top, along the beam: {gauges}")
# the calculation (a coarse mesh, quick to do)
down()
click(*screen(probe(), "analysis_size"))
type_text("2.5")
settle(0.3)
down()
click(*screen(probe(), "analysis_run"))
wait_for(lambda q: q["analysis"]["running"], "the calculation starts", 20)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
p = settle(1.0)
a = p["analysis"]
print("analysis:", a)
check(a["error"] is None and a["has_view"], f"the result: {a}")
check(a["safety_ultimate"] is not None and a["safety"] is not None and a["safety_ultimate"] > 0, f"the reserve factor at the ultimate load: {a['safety_ultimate']}")
# beam theory for the elliptic load of 100 N over the span of 100 mm, the gauge 25 mm from the root, 20 x 10 mm: M = 2140 N mm, 6.42 MPa; the material is the one of the body (steel S235, 210 GPa): 30.6 microstrain
check(len(a["gauge_readings"]) == 1 and abs(abs(a["gauge_readings"][0]["microstrain"]) - 30.57) < 0.05 * 30.57, f"the gauge reads the strain of the beam theory (30.6): {a['gauge_readings']}")
shot("02-the-result-with-the-gauge")
finish()

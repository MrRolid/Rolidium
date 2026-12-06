#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The panel Analysis of the document column: the L-bracket of the examples. The top of the plate is marked and held, the top of the wall is marked and loaded with 100 N along +X (the blue cones and the arrow
with its size are in the view), the size of the elements is 3 mm, and Calculate runs the analysis on its thread; the result is the surface of the body coloured by the von Mises stress in the 3D view (the scale, the mark of the smallest
safety, the yellow marks of the singular places), the panel shows the largest stress, the safety factor and whether the result is settled. The buttons Model and Result switch the view, the swing runs, the section cuts the result."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
def down():
    """The right column scrolls: the panel Analysis is brought into view (it is long: a scroll is smoothed, so three)."""
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*screen(probe(), "analysis_header"))
settle(0.8)
shot("00-the-panel-opened")
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
p = probe()
check(p["analysis"]["fixed"] == 1, f"one face is held: {p['analysis']}")
click(*screen(p, "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
p = probe()
check(p["analysis"]["loads"] == 1, f"one load: {p['analysis']}")
# the size of the elements
click(*screen(p, "analysis_size"))
type_text("3")
settle(0.4)
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: q["analysis"]["running"], "the calculation starts", 20)
shot("01-calculating")
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
p = settle(1.0)
a = p["analysis"]
print("analysis:", a)
check(a["error"] is None, f"no error: {a['error']}")
check(a["has_view"] and a["view_active"], "the map of the stress is on the body in the view")
check(a["markers"] >= 2, f"the marks of the smallest safety and of the singular places: {a['markers']}")
check(a["singular"] >= 1, "the singular places are listed")
check(a["levels"] >= 2, f"two meshes at least: {a['levels']}")
check(a["peak"] is not None and 5 < a["peak"] < 200, f"the largest stress is a number of the order of tens of MPa: {a['peak']}")
check(a["movement"] is not None and 0.02 < a["movement"] < 1.0, f"the movement is a fraction of a millimetre: {a['movement']}")
check(a["settled"] in (True, False) and a["safety"] and a["safety"] > 1, f"the state of the settling and the safety factor: {a}")
v = a["verdict"]
check(v and v["accuracy"].startswith("Accuracy of the calculation: ") and v["state"], f"the verdict has the accuracy and the state of the part: {v}")
check(v["warning"].startswith("Experimental feature."), "the warning is with the result")
check(v["yield_at"] > 1.0 and v["load_n"] > 0, f"the multiples of the load: {v}")
shot("02-the-result")
# the colours of the stress are on the body: a part of the view that is neither grey nor the background has the red-to-blue colours
n = color_count("02-the-result", "560x560+220+80")
check(n > 200, f"the view has many colours (the map of the stress): {n}")
# the value under the pointer
bx, by = screen(p, "plate")
move(bx, by)
settle(0.8)
move(bx + 3, by + 2)
settle(0.8)
p = probe()
check(p["analysis"]["hover_value"] is not None, f"the value of the stress under the pointer: {p['analysis']['hover_value']}")
shot("03-the-value-under-the-pointer")
# the swing
click(*screen(p, "analysis_swing"))
settle(1.0)
check(probe()["analysis"]["swing"], "the swing is on")
click(*screen(probe(), "analysis_swing"))
settle(0.5)
# the model in place of the result and back
click(*screen(probe(), "analysis_show_model"))
settle(0.8)
check(not probe()["analysis"]["view_active"], "the model is shown")
shot("04-the-model")
click(*screen(probe(), "analysis_show_result"))
settle(0.8)
check(probe()["analysis"]["view_active"], "the result is shown again")
# the section cuts the result and the cut shows the stress inside the body (not the flat orange of a cut body)
key("y")
settle(1.5)
p = probe()
check(p["analysis"]["cap"], f"the cut of the section is coloured with the stress: {p['analysis']}")
shot("04b-the-section-with-the-stress")
n = color_count("04b-the-section-with-the-stress", "560x560+220+80")
orange = count_near("04b-the-section-with-the-stress", "560x560+220+80", (242, 158, 64), 1)
check(n > 200 and orange < 600, f"the cut has the colours of the stress ({n} colours), little of the flat orange: {orange} pixels")
key("y")
settle(0.8)
# a calculation on a fine mesh is stopped by Cancel in the middle of the work: the window answers at once and the old result is not lost
down()
click(*screen(probe(), "analysis_size"))
key("a", ctrl=True)
type_text("0.8")
settle(0.4)
down()
click(*screen(probe(), "analysis_run"))
wait_for(lambda q: q["analysis"]["running"], "the long calculation starts", 20)
time.sleep(30)
check(probe()["analysis"]["running"], "it is still working after 30 s")
t0 = time.time()
click(*screen(probe(), "analysis_cancel"))
wait_for(lambda q: not q["analysis"]["running"], "Cancel stops it", 10)
check(time.time() - t0 < 6, f"Cancel answered in {time.time() - t0:.1f} s")
shot("05-cancelled")
finish()

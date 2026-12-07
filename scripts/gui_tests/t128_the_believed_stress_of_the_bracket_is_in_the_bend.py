#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the user (dev.381): the bracket of the examples, the bottom of the plate (face 1) held, 100 N along +X on the inner face of the wall (face 8), aluminium 6061-T6, the size of the
elements chosen by the program. The mark of the smallest safety lay exactly on the yellow mark of the end of the support, in the corner at the side face (7.3, 0.0, 0.0). After Calculate the
mark of the smallest safety is on the inner side of the bend, millimetres away from every yellow mark on the model and well apart from them on the screen, and the stress is the one of the bend.
A yellow mark on the far side of the body (the end of the support under the plate) is drawn small and faint."""
# MODELFILE: tests/window/bracket-bottom-held.rolidium
# SCREEN: 1600x1000
from guitest import *
import math

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the bracket is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
a = probe()["analysis"]
check(a["fixed"] == 1 and a["loads"] == 1 and a["material"] == "aluminium 6061-T6", f"the setup of the file is in the panel: {a['fixed']} held, {a['loads']} loads, {a['material']}")
for _ in range(3):
    scroll(-15, 1060, 420)
    settle(0.5)
click(*screen(probe(), "analysis_run"))
wait_for(lambda q: q["analysis"]["running"] or q["analysis"]["levels"] >= 1, "the calculation starts", 30)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 2, "the calculation with its finer meshes is done", 600)
settle(2.0)
a = probe()["analysis"]
check(a["error"] is None and a["view_active"], f"the result is shown: {a['error']}")
shot("01-the-result")
marks = a["marks"]
safety = [m for m in marks if m["kind"] == "safety"]
yellow = [m for m in marks if m["kind"] == "singular"]
check(len(safety) == 1 and len(yellow) >= 1, f"one mark of the smallest safety and the yellow marks are in the view: {len(safety)}, {len(yellow)}")
s = safety[0]
print("the mark of the smallest safety:", [round(v, 2) for v in s["at"]], "on the screen", [round(v) for v in s["screen"]])
for y in yellow:
    mm = math.dist(s["at"], y["at"])
    px = math.dist(s["screen"], y["screen"])
    print("  a yellow mark:", [round(v, 2) for v in y["at"]], "on the screen", [round(v) for v in y["screen"]], f"-> {mm:.1f} mm, {px:.0f} px")
    check(mm > 3.0, f"the mark of the smallest safety is {mm:.1f} mm from the yellow mark at {[round(v, 1) for v in y['at']]}")
    if y["behind"]:
        # a place on the far side of the plate (the end of the support under the bend) is drawn small and faint: it is told apart from the mark in front of it
        print("    (on the far side of the body: drawn small and faint)")
        check(px > 12.0, f"the mark is not on the faint mark of the far side either: {px:.0f} px apart")
    else:
        check(px > 24.0, f"the two marks do not lie on each other on the screen: {px:.0f} px apart")
x, y_, z = s["at"]
check(4.5 < x < 10.0 and 4.5 < z < 9.0 and -39.0 < y_ < -1.0, f"the mark is on the inner side of the bend, away from the side faces: {[round(v, 1) for v in s['at']]}")
check(a["peak"] is not None and 13.0 < a["peak"] < 19.0, f"the stress that is believed is the stress of the bend: {a['peak']}")
check(a["safety"] is not None and abs(a["safety"] - 276.0 / a["peak"]) < 0.02, f"the safety is the yield strength over it: {a['safety']}")
finish()

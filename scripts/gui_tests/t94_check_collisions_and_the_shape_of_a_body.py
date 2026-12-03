#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The check of collisions (Document column, Check): overlapping, touching and apart bodies are told apart, the list names the pairs, a click on a row marks the two bodies, the check changes
nothing; the panel Selection tells the shape of a body: closed, holes through it, the shadow."""
# FIXTURE: box 40 30 20; box 40 30 20; move 25 0 0 body 2; box 40 30 20; move 65 0 0 body 3; box 20 20 20; move 300 0 0 body 4; cylinder 8 40 at 10 15 -10; combine cut 1 5
# SCREEN: 1400x900
from guitest import *
import math
math_pi = math.pi

time.sleep(1.0)
focus_app_window()
p = settle()
ids = [b["id"] for b in p["bodies"]]
check(len(ids) == 4, f"four bodies: {len(ids)}")
vols = [b["volume"] for b in p["bodies"]]
click(*screen(p, "check_collisions"))
p = wait_for(lambda q: q["extra"]["checks"]["report"] and not q["extra"]["checks"]["running"], "the check is done", 60)
rep = p["extra"]["checks"]["report"]
check(rep["overlap"] == 1 and rep["touch"] == 1 and rep["near"] == 0, f"one overlap and one touch: {rep}")
kinds = {(x["a"], x["b"]): x["kind"] for x in rep["pairs"]}
ov = next(x for x in rep["pairs"] if x["kind"] == "Overlap")
check({ov["a"], ov["b"]} == {ids[0], ids[1]}, f"the bodies 1 and 2 overlap: {ov}")
check(abs(ov["value"] - 9000.0) < 1.0, f"by 15 x 30 x 20 mm = 9000 mm3: {ov['value']}")
tc = next(x for x in rep["pairs"] if x["kind"] == "Touch")
check({tc["a"], tc["b"]} == {ids[1], ids[2]}, f"the bodies 2 and 3 touch: {tc}")
check(rep["fresh"], "the result is about the model as it is")
check([b["volume"] for b in p["bodies"]] == vols, "the check changed nothing in the model")
shot("01-collisions")
# the touches are folded under their count (a touch is no fault); a click on the header opens the list
check("collision-touches-header" in p["widgets"], f"the touches have a header with their count: {list(p['widgets'])}")
check("collision_row_1" not in p["widgets"], "the touching pair is not listed until the header is opened")
click(*screen(p, "collision-touches-header"))
p = settle(0.6)
check("collision_row_1" in p["widgets"], "the touching pair is listed after the header is opened")
shot("01b-touches-open")
# a click on the row of the overlap marks the two bodies
click(*screen(p, "collision_row_0"))
p = settle(0.8)
shot("02-marked")
# the shape of a body: the first has a hole through it
click(*screen(p, f"body_row_{ids[0]}"))
p = wait_for(lambda q: q["extra"]["checks"]["shape"], "the shape is worked out", 30)
shape = p["extra"]["checks"]["shape"]
check(shape and shape["closed"] and shape["through_holes"] == 1 and shape["parts"] == 1, f"the box with a hole is closed with one hole through: {shape}")
check(shape and abs(shape["shadow"][2] - (40 * 30 - math_pi * 64)) < 40 * 30 * 0.02, f"its plan shadow is the box without the hole: {shape and shape['shadow']}")
click(*screen(p, f"body_row_{ids[3]}"))
p = wait_for(lambda q: q["extra"]["checks"]["shape"] and q["extra"]["checks"]["shape"]["through_holes"] == 0, "the shape of the cube is worked out", 30)
shape = p["extra"]["checks"]["shape"]
check(shape and shape["through_holes"] == 0 and abs(shape["shadow"][0] - 400) < 12, f"a cube: no holes, shadow 400 mm2: {shape}")
shot("03-shape")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The loads of the panel Analysis are changed in their rows: the L-bracket of the examples, the plate held, 100 N along +X on the wall, calculated. In the row of the force the size is typed 10 (the unit
N stays): the result is out of date at once, Calculate again, and the largest stress and the movement are a tenth of those of 100 N (the same mesh: linear). Then the unit of the row is set to kN (10 kN)
and the direction to -Y in the row: the list says so and the result is out of date again. The labels of the fields below the list say that they add another load."""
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
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


def calculate():
    down()
    click(*screen(probe(), "analysis_run"))
    wait_for(lambda q: q["analysis"]["running"], "the calculation starts", 20)
    q = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
    return settle(1.0)["analysis"]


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
check(p["analysis"]["loads"] == 1 and abs(p["analysis"]["loads_list"][0]["newtons"] - 100) < 1e-9, f"one load of 100 N: {p['analysis']['loads_list']}")
click(*screen(p, "analysis_size"))
type_text("4")
settle(0.4)
a100 = calculate()
check(a100["error"] is None and a100["peak"] and not a100["stale"], f"the result of 100 N: peak {a100['peak']}, movement {a100['movement']}")
shot("01-100-N")

# the size of the force typed in its row
down()
click(*screen(probe(), "analysis_value_0"))
settle(0.3)
key("a", ctrl=True)
type_text("10")
key("Return")
p = settle(0.6)
loads = p["analysis"]["loads_list"]
check(abs(loads[0]["newtons"] - 10.0) < 1e-9, f"the force is 10 N now: {loads}")
check(p["analysis"]["stale"], "the result of 100 N is out of date at once")
shot("02-10-N-typed")
a10 = calculate()
check(a10["error"] is None and not a10["stale"], f"the new result: {a10['error']}")
# about a tenth (not exactly: with a large safety the meshes are not refined further, a finer mesh would not change the verdict)
r_peak = a10["peak"] / a100["peak"]
r_move = a10["movement"] / a100["movement"]
check(0.08 < r_peak < 0.12 and 0.08 < r_move < 0.12, f"about a tenth of the stress and of the movement: {r_peak:.4f}, {r_move:.4f}")
shot("03-the-result-of-10-N")
# the same as a force of 10 N made new: the load is removed, 10 N is put on the wall again with the fields below the list, calculated
click(*screen(probe(), "analysis_remove_0"))
settle(0.5)
click(*screen(probe(), "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_new_force"))
key("a", ctrl=True)
type_text("10")
settle(0.3)
click(*screen(probe(), "analysis_force"))
p = settle(0.6)
check(p["analysis"]["loads"] == 1 and abs(p["analysis"]["loads_list"][0]["newtons"] - 10.0) < 1e-9, f"a new load of 10 N: {p['analysis']['loads_list']}")
fresh = calculate()
same = lambda a, b: abs(a - b) <= 1e-6 * max(abs(a), abs(b))
check(same(fresh["peak"], a10["peak"]) and same(fresh["movement"], a10["movement"]) and same(fresh["safety"], a10["safety"]),
      f"the result of the changed row is that of 10 N: peak {a10['peak']} / {fresh['peak']}, movement {a10['movement']} / {fresh['movement']}, safety {a10['safety']} / {fresh['safety']}")

# the unit and the direction in the row
down()
click(*screen(probe(), "analysis_unit_0"))
settle(0.4)
click(*screen(probe(), "analysis_unit_0_kN"))
p = settle(0.6)
check(abs(p["analysis"]["loads_list"][0]["newtons"] - 10000.0) < 1e-6, f"10 kN: {p['analysis']['loads_list']}")
click(*screen(p, "analysis_dir_0"))
settle(0.4)
click(*screen(probe(), "analysis_dir_0_-Y"))
p = settle(0.6)
d = p["analysis"]["loads_list"][0]["dir"]
check(abs(d[1] + 1.0) < 1e-9 and abs(d[0]) < 1e-9, f"the direction is -Y: {d}")
check(p["analysis"]["stale"], "the result is out of date again")
shot("04-10-kN-along-minus-Y")
finish()

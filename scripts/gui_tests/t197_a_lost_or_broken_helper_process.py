#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-7: the helper process of the kernel ends in the middle of a round (it is killed by the system here), in the Czech window: the operation ends with a sentence in Czech, the
document is unchanged, and the same round made again gets a new process and works. With another program in the place of the helper (one that ends at once, one that says nothing,
one that says nonsense) the first operation gives the same body, computed in the process of the window, and the log says why there is no helper."""
# FIXTURE: box 40 30 20
# POINTS: e1=0,0,10
import shutil
import signal
import stat
from guitest import *
import guitest


def round_edge():
    x, y = screen(probe(), "e1")
    move(x, y)
    time.sleep(0.6)
    click(x, y)
    settle(0.4)
    click(*steady("panel_field_0"))
    key("a", ctrl=True)
    type_text("3")
    key("Return")


def started(name, env, settings=""):
    model = f"{os.environ['ROLIDIUM_WORK']}/{name}.rolidium"
    shutil.copy(os.environ["ROLIDIUM_MODEL"], model)
    return Launched(name, model, env, settings=settings)


VOLUME = 24000.0 - (9.0 - 9.0 * math.pi / 4.0) * 20.0

# the helper is killed while it computes
a = started("lost", {"ROLIDIUM_TEST_HANG": "helper"}, "language=cs\n").use()
wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box", 60)
check(helper_ready() == "On", "the helper greeted")
settle(0.5)
round_edge()
wait_for(lambda q: q["busy"], "the round computes", 20)
time.sleep(1.0)
busy = [k[0] for k in children_of(a.pid) if cpu_load(k[0], 0.3) > 0.3]
check(len(busy) == 1, f"one helper computes: {busy}")
os.kill(busy[0], signal.SIGKILL)
t0 = time.time()
q = wait_for(lambda q: not q["busy"], "the operation ends", 10)
print(f"ended after {time.time() - t0:.2f} s:", q["status"])
check(q["status"] == czech("The calculation ended unexpectedly: its process crashed or ran out of memory. The model is unchanged; the next operation gets a new process"), f"the status line says it in Czech: {q['status']}")
check(close(q["bodies"][0]["volume"], 24000.0), "the document is unchanged")
shot("01-lost")
key("Escape")
settle(0.2)
key("Escape")
settle(0.3)
n = probe()["extra"]["helper_calls"]
round_edge()
q = wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] < 23990.0, "the round made again works", 40)
check(close(q["bodies"][0]["volume"], VOLUME, 0.5), f"with the right volume: {q['bodies'][0]['volume']}")
check(q["extra"]["helper_calls"] > n, "a new helper computed it")
a.kill()

# other programs in the place of the helper
for name, body, why in (
    ("ends", "exit 3", "ended"),
    ("silent", "exec sleep 60", "no greeting"),
    ("nonsense", "echo this is not a greeting; exec sleep 60", ""),
):
    prog = f"{os.environ['ROLIDIUM_WORK']}/{name}.sh"
    with open(prog, "w") as f:
        f.write("#!/bin/sh\n" + body + "\n")
    os.chmod(prog, os.stat(prog).st_mode | stat.S_IXUSR)
    a = started(name, {"ROLIDIUM_TEST_HELPER": prog})
    guitest.PROBE = a.probe
    time.sleep(1.0)
    focus_app_window()
    wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], f"{name}: the box", 60)
    settle(0.3)
    round_edge()
    q = wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] < 23990.0, f"{name}: the round works", 20)
    check(close(q["bodies"][0]["volume"], VOLUME, 0.5), f"{name}: the same body: {q['bodies'][0]['volume']}")
    state = helper_ready()
    print(f"{name}: {state}")
    check(state.startswith("Failed") and probe()["extra"]["helper_calls"] == 0, f"{name}: there is no helper: {state}")
    check("there is no helper process in this run" in a.log(), f"{name}: the log says why")
    a.kill()
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

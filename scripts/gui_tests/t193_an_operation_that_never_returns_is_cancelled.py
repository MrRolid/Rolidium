#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-6b: every operation started from the window can be cancelled when the kernel never returns from it (simulated: the first operation of every kind of command runs at full load
for ever and looks at nothing). For a round, a chamfer, a pull, a cut, a merge and a shell: the pointer goes over the model and the window keeps drawing, Esc or the button Cancel
ends the operation within 2 s, the log has the request, the model is unchanged, the processor is idle a moment later, and the same operation made again works. At the end no
helper process is left as "defunct"."""
# FIXTURE: box 40 30 20; cylinder 10 20 at 60 10 0; cylinder 10 20 at 70 20 0; sketch xy 20 name S; circle 10 10 6
# POINTS: e1=0,0,10;e2=40,0,10;front=30,0,10;c1=56,6,20;c2=74,24,20;top=30,20,20;reg=10,10,20
# ENV: ROLIDIUM_TEST_HANG=each
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 3 and not q["busy"], "the three bodies", 60)
check(helper_ready() == "On", "the helper process greeted")
pid = app_pid()
LOG = os.environ["XDG_STATE_HOME"] + "/rolidium/rolidium.log"
times = []


def volumes(q):
    return [round(b["volume"], 3) for b in q["bodies"]]


def requests():
    return open(LOG, errors="replace").read().count("cancel: asked for by the user")


def esc_all():
    key("Escape")
    settle(0.2)
    key("Escape")
    settle(0.2)


def edge(name, size, chamfer):
    def go():
        x, y = screen(probe(), name)
        move(x, y)
        time.sleep(0.6)
        click(x, y)
        settle(0.4)
        click(*steady("panel_field_0"))
        key("a", ctrl=True)
        type_text(size)
        key("Return")
    return go


def pull():
    key("p")
    settle(0.3)
    click(*screen(probe(), "front"))
    settle(0.3)
    type_text("5")
    key("Return")


def cut():
    key("p")
    settle(0.3)
    click(*screen(probe(), "reg"))
    settle(0.3)
    type_text("-4")
    key("Return")


def merge():
    key("i")
    settle(0.5)
    for n in ("c1", "c2"):
        x, y = screen(probe(), n)
        move(x, y)
        time.sleep(0.5)
        click(x, y)
        time.sleep(0.4)
    settle(0.5)
    click(*steady("combine_op_merge"))
    settle(0.3)
    click(*steady("combine_apply"))


def shell():
    key("o")
    settle(0.4)
    click(*screen(probe(), "c1"))
    settle(0.8)
    key("Return")


def cancelled(name, go, by_button=False):
    q = settle(0.3)
    # what the window uses at rest (it draws by the processor here)
    rest = cpu_load(pid, 1.5)
    v0, n0, ended0 = volumes(q), requests(), q["extra"]["helpers_ended"]
    go()
    q = wait_for(lambda q: q["busy"] and "busy_cancel" in q["widgets"], f"{name}: it computes", 20)
    # the pointer goes over the model: the window asks the kernel about what is under it and has to stay alive
    f0 = q["frame"]
    v = q["viewport"]
    for i in range(12):
        move(v[0] + 120 + 45 * i, v[1] + 160 + 25 * (i % 7))
    f1 = wait_for(lambda q: q["frame"] > f0 + 5, f"{name}: new frames", 5)["frame"]
    check(f1 > f0 + 5, f"{name}: the window draws while the kernel computes (frames {f0} to {f1})")
    if by_button:
        x, y = steady("busy_cancel")
        t0 = time.time()
        click(x, y)
    else:
        t0 = time.time()
        key("Escape")
    while time.time() - t0 < 10 and probe()["busy"]:
        time.sleep(0.02)
    took = time.time() - t0
    times.append((name, took))
    q = settle(0.2)
    check(took < 2.0, f"{name}: cancelled after {took:.2f} s")
    check("Cancelled" in q["status"], f"{name}: the status line says it: {q['status']}")
    check(requests() == n0 + 1, f"{name}: the request is in the log")
    check(volumes(q) == v0, f"{name}: the model is unchanged")
    check(q["extra"]["helpers_ended"] > ended0, f"{name}: the process that computed was ended")
    # idle within a few seconds
    t1 = time.time()
    while True:
        load = cpu_load(pid, 1.0)
        kids = sum(cpu_load(k[0], 0.3) for k in children_of(pid))
        if (load < rest + 0.4 and kids < 0.1) or time.time() - t1 > 7:
            break
    check(load < rest + 0.4 and kids < 0.1, f"{name}: the processor is as before the operation ({load:.2f} of one, before {rest:.2f}, the helpers {kids:.2f})")
    esc_all()
    # the same once more: now the kernel answers
    go()
    q = wait_for(lambda q: not q["busy"] and volumes(q) != v0, f"{name}: made again, it works", 40)
    print(f"{name}: volumes {v0} -> {volumes(q)}")
    esc_all()
    key("z", ctrl=True)
    wait_for(lambda q: not q["busy"] and volumes(q) == v0, f"{name}: Undo", 40)
    esc_all()


cancelled("round", edge("e1", "3", False))
shot("01-after-a-round")
cancelled("pull of a face", pull, by_button=True)
cancelled("cut", cut)
cancelled("merge", merge, by_button=True)
cancelled("shell", shell)
click(*steady("edge_chamfer"))
settle(0.3)
cancelled("chamfer", edge("e2", "2", True))
kids = children_of(pid)
check(all(k[1] != "Z" for k in kids), f"no defunct process: {kids}")
check(len(kids) <= 3, f"the helpers that wait are few: {kids}")
print("times of the cancels:", ", ".join(f"{n} {t:.2f} s" for n, t in times))
shot("02-end")
finish()

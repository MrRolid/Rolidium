#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-6b: the program can always be closed while an operation of the kernel never returns (simulated). A changed document and a held round, in a helper process and (with
ROLIDIUM_KERNEL_PROCESS=0) in the process of the window with the lock of the kernel held: the cross of the window and Discard, Save, the signals TERM, INT and HUP, and the forced end
by the window manager (XKillClient). The process and its helpers are gone within 5 s, no process is left; after a signal the unsaved work is offered at the next start and is whole."""
# FIXTURE: box 40 30 20
# POINTS: e1=0,-5,10;front=20,0,10
import shutil
import signal
import threading
from guitest import *
import guitest

results = []


def started(name, env, settings=""):
    model = f"{os.environ['ROLIDIUM_WORK']}/{name}.rolidium"
    shutil.copy(os.environ["ROLIDIUM_MODEL"], model)
    e = {"ROLIDIUM_TEST_HANG_AFTER": "1"}
    e.update(env)
    a = Launched(name, model, e, settings=settings).use()
    p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], f"{name}: the box", 60)
    # a change that is in no file: the front face is pulled by 5 mm
    key("p")
    settle(0.3)
    click(*screen(probe(), "front"))
    settle(0.3)
    type_text("5")
    key("Return")
    wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], 28000.0, 0.5), f"{name}: the unsaved change", 40)
    key("Escape")
    settle(0.2)
    key("Escape")
    settle(0.3)
    # the round that never ends (at the edge that the pull moved)
    settle(0.5)
    x, y = screen(probe(), "e1")
    move(x, y)
    time.sleep(0.6)
    click(x, y)
    settle(0.4)
    click(*steady("panel_field_0"))
    key("a", ctrl=True)
    type_text("3")
    key("Return")
    wait_for(lambda q: q["busy"], f"{name}: the round computes", 20)
    time.sleep(1.0)
    # the pointer over the model, as when the window froze
    v = probe()["viewport"]
    for i in range(8):
        move(v[0] + 200 + 50 * i, v[1] + 250)
    a.kids = [k[0] for k in children_of(a.pid)]
    return a, model


def ended(a, name, t0, limit=5.0):
    a.gone(limit + 5)
    took = time.time() - t0
    check(a.app.poll() is not None and took < limit, f"{name}: the process is gone after {took:.2f} s")
    results.append((name, took))
    time.sleep(0.3)
    left = [k for k in a.kids if os.path.exists(f"/proc/{k}")]
    check(not left, f"{name}: no helper process is left: {left}")
    a.kill()


for where, env in (("helper", {"ROLIDIUM_TEST_HANG": "helper"}), ("here", {"ROLIDIUM_TEST_HANG": "here", "ROLIDIUM_KERNEL_PROCESS": "0"})):
    # the cross of the window, then Discard
    name = f"{where}-cross"
    a, model = started(name, env)
    t0 = time.time()
    close_app_window()
    wait_for(lambda q: "confirm_discard" in q["widgets"], f"{name}: the question about the changes", 5)
    t1 = time.time() - t0
    x, y = steady("confirm_discard")
    t0 = time.time() - t1   # the time of the hand between the question and the click is not counted
    click(x, y)
    ended(a, name, t0)

    # the signals
    for s in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP) if where == "helper" else (signal.SIGTERM,):
        name = f"{where}-{s.name}"
        a, model = started(name, env)
        t0 = time.time()
        os.kill(a.pid, s)
        ended(a, name, t0)
        check(a.app.returncode == -s, f"{name}: it ended by the signal: {a.app.returncode}")
        check("the unsaved work was written" in a.log(), f"{name}: the log says that the unsaved work was written")
        if s == signal.SIGTERM:
            # the next start offers the work, and it is whole
            b = Launched(name, None, {}, folder=a.dir).use()
            wait_for(lambda q: "recovery_restore" in q["widgets"], f"{name}: the next start offers the unsaved work", 30)
            click(*steady("recovery_restore"))
            q = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], f"{name}: it is restored", 30)
            check(close(q["bodies"][0]["volume"], 28000.0, 0.5), f"{name}: with the unsaved change: {q['bodies']}")
            b.kill()

    # the forced end by the window manager
    name = f"{where}-xkill"
    a, model = started(name, env)
    t0 = time.time()
    subprocess.run(["xkill", "-id", str(app_window())], stdout=subprocess.DEVNULL, timeout=10)
    ended(a, name, t0)

# a call that holds the lock of the kernel in the process of the window: Esc cancels it, and the offer after the limit of Settings does too; the next operation works
for name, settings in (("here-esc", ""), ("here-offer", "op_limit_secs=6\n")):
    a, model = started(name, {"ROLIDIUM_TEST_HANG": "here", "ROLIDIUM_KERNEL_PROCESS": "0"}, settings)
    if settings:
        wait_for(lambda q: "limit_cancel" in q["widgets"], f"{name}: the offer to cancel comes", 15)
        move(*steady("limit_cancel"))
        time.sleep(0.25)
        frames_pass(3)
        t0 = time.time()  # (from the press, not from the way of the pointer)
        click()
    else:
        t0 = time.time()
        key("Escape")
    while time.time() - t0 < 10 and probe()["busy"]:
        time.sleep(0.02)
    took = time.time() - t0
    results.append((name, took))
    check(took < 2.0, f"{name}: cancelled after {took:.2f} s")
    check("cancel: asked for by the user" in a.log(), f"{name}: the request is in the log")
    key("Escape")
    settle(0.2)
    key("Escape")
    settle(0.3)
    x, y = screen(probe(), "e1")
    move(x, y)
    time.sleep(0.6)
    click(x, y)
    settle(0.4)
    click(*steady("panel_field_0"))
    key("a", ctrl=True)
    type_text("3")
    key("Return")
    wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] < 27990.0, f"{name}: the round made again works", 40)
    a.kill()

# a document without changes: the window closes at once, and the next start offers nothing
model = f"{os.environ['ROLIDIUM_WORK']}/clean.rolidium"
shutil.copy(os.environ["ROLIDIUM_MODEL"], model)
a = Launched("clean", model, {}).use()
wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the clean document", 60)
t0 = time.time()
close_app_window()
a.gone(10)
took = time.time() - t0
results.append(("clean", took))
check(took < 5.0 and a.app.returncode == 0, f"a clean document closes after {took:.2f} s with the code {a.app.returncode}")
b = Launched("clean", None, {}, folder=a.dir).use()
time.sleep(2.0)
q = settle(0.5)
check("recovery_restore" not in q["widgets"], "the next start offers no recovery")
check("crash" not in q["status"].lower(), f"and speaks of no crash: {q['status']}")
b.kill()

# Save in the question: the calculation is cancelled, the document as it is is saved and the window closes
a, model = started("helper-save", {"ROLIDIUM_TEST_HANG": "helper"})
before = open(model, "rb").read()
close_app_window()
wait_for(lambda q: "confirm_save" in q["widgets"], "the question about the changes", 5)
x, y = steady("confirm_save")
t0 = time.time()
click(x, y)
ended(a, "helper-save", t0)
check(open(model, "rb").read() != before, "the changed document was saved")
print("times:", ", ".join(f"{n} {t:.2f} s" for n, t in results))
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

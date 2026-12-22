#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-6b: at rest nothing is made again. A body with a face whose finer mesh is never complete (simulated; a sliver of a freeform face did so): the display meshes, the structure
that finds what is under the pointer and the buffers of the graphics card were made again in every frame, sixty times a second. Now 5 s at rest and 5 s of the pointer moving over the
body make nothing again, on a new document, on a document restored from unsaved work and with the panel of the report open; a zoom makes finer meshes, a few times, and then it is
quiet again. The log has no line that comes in every frame."""
# FIXTURE: box 60 40 10; cylinder 8 30 at 30 20 5; combine merge 1 2; sketch xy -1; circle 10 10 6; pull-region 0 20 cut
# POINTS: top=45,10,10;rim=13,10,10
import collections
import signal
import guitest
from guitest import *

ENV = {"ROLIDIUM_TEST_REFUSED_FACE": "0"}


def quiet(a, what):
    """5 s at rest and 5 s of the pointer moving over the body: nothing is made again."""
    v = probe()["viewport"]
    for name, moving in (("at rest", False), ("the pointer moves over the body", True)):
        time.sleep(1.0)
        q0, n0 = probe(), len(a.log().splitlines())
        t0 = time.time()
        i = 0
        while time.time() - t0 < 5.0:
            if moving:
                move((v[0] + v[2]) / 2 - 150 + (i * 37) % 300, (v[1] + v[3]) / 2 - 80 + (i * 23) % 160)
                i += 1
            else:
                time.sleep(0.2)
        q1 = probe()
        d = {k: q1["extra"][k] - q0["extra"][k] for k in ("remeshes", "meshes_set")}
        lines = a.log().splitlines()[n0:]
        check(d == {"remeshes": 0, "meshes_set": 0}, f"{what}, {name}: nothing is made again: {d}")
        kinds = collections.Counter(" ".join(w for w in l.split()[1:] if not any(c.isdigit() for c in w))[:60] for l in lines)
        check(all(n <= 5 for n in kinds.values()), f"{what}, {name}: no line comes again and again in the log: {dict(kinds)}")


def rest(a, what):
    """Waits until the finer meshes of the first view are made."""
    last, same, t = None, 0, time.time()
    while time.time() - t < 30:
        n = probe()["extra"]["remeshes"]
        same = same + 1 if n == last else 0
        if same >= 4:
            return
        last = n
        time.sleep(1.0)
    check(False, f"{what}: the meshes settle")


a = Launched("new", os.environ["ROLIDIUM_MODEL"], ENV).use()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the body", 60)
rest(a, "a new document")
quiet(a, "a new document")
v = p["viewport"]
n0 = probe()["extra"]["meshes_set"]
zx, zy = screen(probe(), "rim")
scroll(12, zx, zy)
rest(a, "after a zoom")
n1 = probe()["extra"]["meshes_set"]
check(1 <= n1 - n0 <= 8, f"a zoom makes finer meshes, a few times: {n1 - n0}")
quiet(a, "after a zoom")
shot("01-zoomed")

# a change that is not saved, then the end by a signal: the next start restores it
scroll(-12, zx, zy)
settle(0.5)
key("p")
settle(0.3)
click(*screen(probe(), "top"))
settle(0.3)
type_text("2")
key("Return")
wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] > p["bodies"][0]["volume"] + 100, "an unsaved change", 40)
time.sleep(0.5)
os.kill(a.pid, signal.SIGTERM)
check(a.gone(5) is not None, "the program ended by the signal")
a.kill()
b = Launched("new", None, ENV, folder=a.dir).use()
wait_for(lambda q: "recovery_restore" in q["widgets"], "the unsaved work is offered", 30)
click(*steady("recovery_restore"))
wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "it is restored", 40)
rest(b, "a restored document")
quiet(b, "a restored document")
click(*steady("feedback_row"))
rest(b, "with the panel of the report")
quiet(b, "with the panel of the report")
shot("02-restored-with-the-report")
b.kill()
guitest.PROBE = os.environ["ROLIDIUM_PROBE"]
finish()

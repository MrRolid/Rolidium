#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A body with a thread along a helix: with the panel of a pin open (Select, a click on the round side) and with the panel of a pull of a region in each of the four modes, the
window asks the kernel nothing while nothing changes (whether a face is a whole pin, whether a region lies on the material: each was asked in every frame, a tenth of a second
each on such a body, and the window ran at a few frames a second) and its work per frame stays small. A region at the distance 0 says nothing of nothing to remove or to add."""
# FIXTURE: cylinder 10 30 name Tube; helix radius 10 pitch 3 height 21 at 0 0 4; sketch xz 0; line 9.5 3.2 11.2 4; line 11.2 4 9.5 4.8; line 9.5 4.8 9.5 3.2; sweep 0 curve 1 new; combine merge 1 2; cylinder 6 10 at 0 0 30 name Pin; combine merge 1 2; sketch +z@40; circle 0 0 6; sketch +z@30; annulus outer 28 inner 22
# POINTS: pin=0,-6,35;disc=1.2,0.4,40;ring=-9.6,-9.6,30;thread=0,-10.5,15
# SETTINGS: fps_cap=30
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the body with the thread is shown", 120)
click(*screen(p, "fit_all"))
p = settle(1.0)


def frames():
    """50 frames as the hand of the user makes them (small moves of the pointer over an empty part of the view): the most calls of the kernel in one frame and the
    work of the window: the time of the processor for a frame (not the time on the clock, which other programs lengthen, R3-7), the one that a tenth of the frames stay under (a cost of every frame is in it, a burst of the machine is not)."""
    p = settle(2.0)
    x0, y0 = empty_point(p)
    vals = []
    for i in range(50):
        move(x0 + (i * 7) % 60, y0 + (i * 5) % 40)
        time.sleep(0.03)
        vals.append(probe()["extra"]["perf"])
    calls = max(v["kernel_calls_peak"] for v in vals)
    w = sorted(v["window_cpu_ms"] for v in vals)[len(vals) // 10]
    check(w > 0, "the time of the processor is measured")
    return calls, w, vals[-1]["parts"]


def quiet(what):
    """At rest: no call of the kernel in any frame, and the work of the window small. The work is measured once more when a burst of the machine (another process, the
    software drawing of the test display) lifted a whole measurement above the limit: the better of the two counts, the calls of both."""
    calls, w, parts = frames()
    if w >= 5.0:
        print(f"PERF {what}: window {w:.2f} ms, measured again")
        c2, w2, parts = frames()
        calls, w = max(calls, c2), min(w, w2)
    print(f"PERF {what}: kernel calls in a frame at most {calls}, window {w:.2f} ms; parts: {parts}")
    check(calls == 0, f"{what}: no call of the kernel while nothing changes: {calls}")
    check(w < 5.0, f"{what}: the work of the window per frame is small: {w:.2f} ms")
    return probe()


# the panel of the pin
key("s")
settle(0.3)
click(*screen(probe(), "pin"))
p = wait_for(lambda q: "dim_close" in q["widgets"], "the panel of the pin is open", 30)
shot("01-pin-panel")
quiet("the panel of the pin")
key("Escape")
settle(0.5)

# the panel of a pull of a region on the top of the pin, and of a ring beside the body on the plane of its top, in each mode (both sketches are on faces of the body)
for region in ["disc", "ring"]:
    key("p")
    settle(0.4)
    click(*screen(probe(), region))
    p = settle(0.8)
    check(len(p["extra"]["regions_selected"]) == 1, f"{region}: the region is chosen: {p['extra']['regions_selected']}")
    for mode in ["add", "cut", "auto", "new_body"]:
        click(*screen(probe(), f"pull_mode_{mode}"))
        p = quiet(f"a pull of the {region} in the mode {mode}")
        check("nothing to" not in p["status"], f"{region} {mode}: at the distance 0 nothing is said of nothing to remove or add: {p['status']}")
    shot(f"02-{region}")
    key("Escape")
    settle(0.5)
finish()

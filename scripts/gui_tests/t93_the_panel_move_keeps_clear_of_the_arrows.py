#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Move (M): the floating panel Move does not cover the arrows and rings of the manipulator, wherever the body is in the view (it was in the top right corner, over the arrows of a body
that lay there: a press on the arrow was a press on the panel); a panel that the person moved is left where it is."""
# FIXTURE: box 20 20 20; box 20 20 20; move 300 0 0 body 2; box 20 20 20; move 0 300 0 body 3; box 20 20 20; move 300 300 0 body 4
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
vx, vy, vw, vh = p["viewport"]
key("t")  # the plan view: the four boxes lie in the four corners of the view
settle(1.2)


def overlaps(pan, pts, margin=14):
    return [pt for pt in pts if pan[0] - margin <= pt[0] <= pan[2] + margin and pan[1] - margin <= pt[1] <= pan[3] + margin]


for ident in [p["bodies"][i]["id"] for i in range(4)]:
    key("s")
    settle(0.3)
    key("m")
    settle(0.3)
    click(*screen(probe(), f"body_row_{ident}"))
    settle(0.4)
    deadline = time.time() + 8
    q = probe()
    while time.time() < deadline and not (q["extra"]["move_arrows"] and q["extra"]["move_arrows"]["centre"] and q["extra"]["move_panel"]):
        time.sleep(0.2)
        q = probe()
    time.sleep(0.8)
    q = probe()
    a, pan = q["extra"]["move_arrows"], q["extra"]["move_panel"]
    if not a or not a["centre"] or not pan:
        check(False, f"body {ident}: the arrows or the panel are not there: {a} {pan}")
        continue
    pts = [a[k] for k in ("centre", "x", "y", "z") if a.get(k)]
    for k in ("x", "y", "z"):
        if a.get(k):
            for f in (0.25, 0.5, 0.75):
                pts.append([a["centre"][0] + (a[k][0] - a["centre"][0]) * f, a["centre"][1] + (a[k][1] - a["centre"][1]) * f])
    hit = overlaps(pan, pts)
    check(not hit, f"body {ident}: the panel Move {pan} covers none of the arrows ({len(hit)} points under it; centre {a['centre']})")
    shot(f"move-body-{ident}")
key("s")
finish()

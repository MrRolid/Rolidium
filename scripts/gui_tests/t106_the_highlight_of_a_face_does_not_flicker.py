#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The pointer goes over a model one pixel at a time (a plate with two holes, a cylinder and a loft). Every frame writes what is lit (ROLIDIUM_HOVER_TRACE): the lit face may change only
where the pointer goes to another face or to an edge, it must not go out and come back while the pointer stays on one face."""
# FIXTURE: box 60 40 10; hole diameter 6 points 15 10 10 45 30 10 face top through; cylinder 8 30 at 100 20 0; loft-sections z section 0 closed 16 14.0 0.0 9.9 6.36 0.0 9.0 -9.9 6.36 -14.0 0.0 -9.9 -6.36 -0.0 -9.0 9.9 -6.36 section 15 closed 16 9.0 0.0 6.36 4.24 0.0 6.0 -6.36 4.24 -9.0 0.0 -6.36 -4.24 -0.0 -6.0 6.36 -4.24 section 30 closed 16 13.0 0.0 9.19 7.07 0.0 10.0 -9.19 7.07 -13.0 0.0 -9.19 -7.07 -0.0 -10.0 9.19 -7.07; move 150 0 0 body 3
# POINTS: plate=30,20,10;cyl=100,20,15;loft=150,0,15
# ENV: ROLIDIUM_HOVER_TRACE=/tmp/hover-trace-t106.jsonl
from guitest import *
from hovertrace import sweep_and_check, sweep, flickers, compress

TRACE = os.environ["ROLIDIUM_HOVER_TRACE"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 3 and not q["busy"], "the model is shown", 120)
click(*steady("fit_all"))
settle(1.0)
for name, zoom, half, rows in (("plate", 7, 170, (-70, -30, 0, 30, 60)), ("cyl", 8, 120, (-70, -20, 20, 70)), ("loft", 7, 170, (-90, -40, 0, 40, 90))):
    x, y = screen(probe(), name)
    scroll(zoom, x, y)
    settle(1.0)
    x, y = screen(probe(), name)
    shot(f"01-{name}-zoomed")
    for dy in rows:
        rows_, yy = sweep(TRACE, 0, x0=int(x - half), x1=int(x + half), y=int(y + dy))
        fl = flickers(rows_)
        seq = compress(rows_)
        print(f"{name} y={yy}: {len(rows_)} frames; {seq}")
        check(len(rows_) > 20, f"{name} y={yy}: the frames were traced")
        check(not fl, f"{name} y={yy}: the lit face goes out and comes back {len(fl)} times: {fl[:4]}")
    click(*steady("fit_all"))
    settle(1.0)
finish()

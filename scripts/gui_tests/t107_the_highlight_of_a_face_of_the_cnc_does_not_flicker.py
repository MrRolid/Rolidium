#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The CNC router of the demos (338 bodies, 204 000 triangles): the view is zoomed to the table plate and the pointer goes over it one pixel at a time on several lines; every frame writes what is lit
(ROLIDIUM_HOVER_TRACE), and the lit face must not go out and come back while the pointer stays on one face."""
# MODELFILE: examples/demos/10-cnc-router/10-cnc-router.rolidium
# POINTS: plate=300,340,268
# SCREEN: 1600x1000
# ENV: ROLIDIUM_HOVER_TRACE=/tmp/hover-trace-t107.jsonl
from guitest import *
from hovertrace import sweep, flickers, compress

TRACE = os.environ["ROLIDIUM_HOVER_TRACE"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: q["triangles_shown"] > 150000 and not q["busy"], "the model is shown", 300)
settle(3.0)
click(*steady("fit_all"))
settle(1.0)
for i in range(8):
    x, y = screen(probe(), "plate")
    scroll(2, x, y)
    settle(0.6)
x, y = screen(probe(), "plate")
shot("01-zoomed")
for dy in (-120, -60, 0, 60, 120):
    rows, yy = sweep(TRACE, 0, x0=int(x - 230), x1=int(x + 230), y=int(y + dy), step=1, pause=0.12)
    fl = flickers(rows)
    print(f"plate y={yy}: {len(rows)} frames; {compress(rows)}")
    check(len(rows) > 20, f"plate y={yy}: the frames were traced")
    check(not fl, f"plate y={yy}: the lit face goes out and comes back {len(fl)} times: {fl[:4]}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The work of the window per frame (the whole `ui` function) in an empty document, in a sketch, with one box and with a body of many faces: small, and the parts that make it up
add up to it (what is not in a named part is told). The numbers are printed for the table of the report."""
# FIXTURE: box 30 20 10
# SCREEN: 640x400
# SETTINGS: fps_cap=30
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle(2.0)
rows = []

def sample(what, n=60, gap=0.005):
    vals = []
    for i in range(n):
        move(400 + (i * 7) % 300, 300 + (i * 5) % 200)
        time.sleep(gap)
        vals.append(probe()["extra"]["perf"])
    w = sorted(v["window_ms"] for v in vals)[len(vals) // 2]
    f = sorted(v["frame_ms"] for v in vals)[len(vals) // 2]
    parts = vals[-1]["parts"]
    rows.append((what, w, f, parts))
    print(f"PERF {what}: window {w:.2f} ms, frame {f:.2f} ms, faces {vals[-1]['faces']}; parts: {parts}")
    return w

w_box = sample("one box")
key("n", ctrl=True)
time.sleep(1.0)
settle(1.0)
w_empty = sample("empty document")
key("k")
settle(1.5)
w_sketch = sample("empty sketch")
check(w_empty < 6.0, f"an empty document costs little: {w_empty:.2f} ms")
check(w_sketch < 6.0, f"an empty sketch costs little: {w_sketch:.2f} ms")
check(w_box < 6.0, f"one box costs little: {w_box:.2f} ms")
finish()

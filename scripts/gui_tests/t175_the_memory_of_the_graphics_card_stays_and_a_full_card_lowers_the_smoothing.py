#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The memory the program holds on the graphics card (D177): after the start, with a model shown, after the window is made as large as a screen of 2560 x 1440 and
after 20 changes of the selection and of the view. The window does not go black when maximised, the memory does not grow with the changes (only the targets of
the larger view are added), and no graphics error comes. With ROLIDIUM_TEST_GPU_OOM=1 (the test t176) the first targets do not fit (as with a full card): the view is drawn
without smoothing (or with less), the status line says so and the numbers are in the probe. The lines PERF give the numbers of the report."""
# FIXTURE: cylinder 20 40 name Tube; cylinder 8 40 at 0 0 0; combine cut 1 2; cylinder 5 30 at 40 0 0 name Pin
# POINTS: top=14,0,40;side=0,-20,20;pin=40,-5,15
# SCREEN: 2560x1440
# ARGS: --window-size 1280x800
from guitest import *

MIB = 1048576.0
time.sleep(1.0)
focus_app_window()
p = probe()
g0 = p["extra"]["gfx"]
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"] and q["extra"]["gfx"]["gpu_bytes"] > 0, "the model is shown", 120)
p = settle(1.5)
g1 = p["extra"]["gfx"]
print(f"PERF gpu after start: {g0['gpu_bytes'] / MIB:.1f} MiB (targets {g0['target_bytes'] / MIB:.1f})")
print(f"PERF gpu with the model: {g1['gpu_bytes'] / MIB:.1f} MiB (targets {g1['target_bytes'] / MIB:.1f}), view {p['viewport']}")

resize_app_window(2560, 1440)
p = wait_for(lambda q: q["viewport"][2] > 1800, "the window is as large as the screen", 20)
p = settle(1.5)
g2 = p["extra"]["gfx"]
print(f"PERF gpu maximised: {g2['gpu_bytes'] / MIB:.1f} MiB (targets {g2['target_bytes'] / MIB:.1f}), view {p['viewport']}, {g2['samples']} samples at {g2['scale']}")
shot("01-maximised")
check(g2["errors"] == 0, f"no graphics error after the maximise: {g2['errors']}")
check(g2["target_bytes"] > g1["target_bytes"], "the targets of the larger view")
# the picture is not black: the body is drawn
v = p["viewport"]
n = color_count("01-maximised", f"{v[2] // 2}x{v[3] // 2}+{v[0] + v[2] // 4}+{v[1] + v[3] // 4}")
check(n > 20, f"the view is drawn after the maximise: {n} colours")

# 20 changes of the selection and of the view
key("s")
settle(0.3)
for i in range(20):
    click(*screen(probe(), ["top", "side", "pin"][i % 3]))
    if i % 4 == 3:
        # the view: a zoom in or out, and back to the whole model
        q = probe()["viewport"]
        scroll(1 if i % 8 == 3 else -1, q[0] + q[2] // 2, q[1] + q[3] // 2)
        if i % 8 == 7:
            click(*screen(probe(), "fit_all"))
    time.sleep(0.15)
p = settle(1.5)
g3 = p["extra"]["gfx"]
print(f"PERF gpu after 20 changes: {g3['gpu_bytes'] / MIB:.1f} MiB (targets {g3['target_bytes'] / MIB:.1f})")
check(g3["gpu_bytes"] <= g2["gpu_bytes"] * 1.05 + 2 * MIB, f"the memory does not grow with the changes: {g2['gpu_bytes'] / MIB:.1f} -> {g3['gpu_bytes'] / MIB:.1f} MiB")
check(g3["errors"] == 0, f"no graphics error: {g3['errors']}")
finish()

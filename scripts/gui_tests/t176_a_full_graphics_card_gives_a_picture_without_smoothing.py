#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The graphics card has no memory for the targets of the view (simulated: the first creation fails with "Out of Memory", as on a card whose memory was full when the
window was maximised; D177). Before, the view stayed black and every frame wrote errors into the log. Now the view is drawn without smoothing (or with less), the
status line says what was done, no graphics error comes, and Settings bring the chosen quality back with "Try the chosen quality again"."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20
# ENV: ROLIDIUM_TEST_GPU_OOM=1
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"] and q["extra"]["gfx"]["lowered"], "the view is drawn with a lower quality", 60)
g = p["extra"]["gfx"]
print(f"PERF lowered: {g['samples']} samples at {g['scale']}, targets {g['target_bytes'] / 1048576:.1f} MiB")
check(g["samples"] < 4 and g["scale"] == 1.0, f"less smoothing at the full resolution: {g}")
check(g["errors"] == 0, f"no graphics error: {g['errors']}")
check("no memory" in p["status"] and "Settings" in p["status"], f"the status line says what was done: {p['status']}")
shot("01-lowered")
v = p["viewport"]
n = color_count("01-lowered", f"{v[2] // 2}x{v[3] // 2}+{v[0] + v[2] // 4}+{v[1] + v[3] // 4}")
check(n > 10, f"the view is drawn: {n} colours")

# Settings: the full quality again
click(*screen(p, "settings_button"))
p = wait_for(lambda q: "gfx_try_again" in q["widgets"], "Settings offer to try the chosen quality again", 10)
p = settle(0.5)
click(*screen(p, "gfx_try_again"))
p = wait_for(lambda q: not q["extra"]["gfx"]["lowered"], "the chosen quality is back", 10)
g = p["extra"]["gfx"]
check(g["samples"] == 4 and g["scale"] == 1.0, f"4 samples at the full resolution: {g}")
check(g["errors"] == 0, f"no graphics error: {g['errors']}")
finish()

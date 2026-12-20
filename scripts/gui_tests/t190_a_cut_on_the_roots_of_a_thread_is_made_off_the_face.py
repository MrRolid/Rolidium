#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A cut through a thread whose tool lies exactly on the radius of the roots of the thread (R3-4): a tube with a metric outside thread M12x1.75 and an inside thread
M5x0.8 made by sweeps along helices, and a circle of the diameter of the roots of the inside thread (5 mm) on its top, cut through. The calculation fails with the tool
on the faces of the thread; the program makes the cut with the tool 0.001 mm larger and says so in the status line as information. One Undo brings the tube back."""
# FIXTURE: cylinder 5.052785 15 name Tube; cylinder 2.066987 17 at 0 0 -1; combine cut 1 2; helix radius 5.052785 pitch 1.75 turns 6.571429 at 0 0 1.75; sketch xz 0; line 4.877785 0.992714 6.000000 1.640625; line 6.000000 1.640625 6.000000 1.859375; line 6.000000 1.859375 4.877785 2.507286; line 4.877785 2.507286 4.877785 0.992714; sweep 0 curve 1 new; combine merge 1 2; helix radius 2.066987 pitch 0.8 turns 20.750000 at 0 0 -0.8; sketch xz 0; line 1.986987 -1.146188 2.500000 -0.850000; line 2.500000 -0.850000 2.500000 -0.750000; line 2.500000 -0.750000 1.986987 -0.453812; line 1.986987 -0.453812 1.986987 -1.146188; sweep 0 curve 2 cut; sketch xy 15; circle 0 0 5
# POINTS: in=1,0.5,15
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube with the threads is shown", 120)
v0 = p["bodies"][0]["volume"]
click(*screen(p, "fit_all"))
settle(1.0)
key("p")
settle(0.3)
click(*screen(probe(), "in"))
settle(0.4)
type_text("-16")
settle(0.3)
key("Return")
p = wait_for(lambda q: not q["busy"] and q["bodies"] and q["bodies"][0]["volume"] < v0 - 1.0, "the cut", 120)
check("made larger by 0.001 mm" in p["status"] and "thread of 'Tube'" in p["status"], f"the status line says the tool was moved and why: {p['status']}")
check(not p["status_error"], "it is information, not an error")
check(len(p["bodies"]) == 1, "one body")
# the teeth of the inside thread are gone: the tube lost less than the whole circle 0.001 mm larger
check(v0 - p["bodies"][0]["volume"] < math.pi * 2.501 ** 2 * 15, f"the volume of the cut: {v0} -> {p['bodies'][0]['volume']}")
shot("01-cut-off-the-face")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(q["bodies"][0]["volume"], v0, 0.01), "one Undo brings the tube back", 30)
finish()

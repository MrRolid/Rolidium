#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The status bar in Czech at 1280 x 800 (R3-5, the round of tests in the window): the hint of the tool Pull is long in Czech, and with a fixed width of the right
part of the bar it ran under the label of the grid ("Grid (mm):") and the field of the grid. The right part is laid out first now and the hint is cut short where it begins: the end of
the hint lies left of the right part, with the tool Pull chosen, with a face chosen and a distance typed (the bar shows the distance too), and after the
pull with its message in the status line."""
# FIXTURE: box 100 60 40
# POINTS: top=50,30,40
# SETTINGS: language=cs
from guitest import *


def check_bar(what):
    p = settle(0.6)
    hint = screen(p, "status_hint_end")[0]
    right = screen(p, "status_right_start")[0]
    check(hint <= right, f"{what}: the hint ends at {hint}, the right part of the bar starts at {right}")
    return p


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
check_bar("Select")
key("p")
p = check_bar("Pull")
check(len(p["hint"]) > 60, f"the hint of Pull is long in Czech: {p['hint']!r}")
click(*screen(probe(), "top"))
settle(0.5)
type_text("-10")
p = check_bar("a face chosen and -10 typed")
shot("01-typed")
key("Return")
p = wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] < 239999, "the pull", 60)
check_bar("after the pull")
shot("02-after")
finish()

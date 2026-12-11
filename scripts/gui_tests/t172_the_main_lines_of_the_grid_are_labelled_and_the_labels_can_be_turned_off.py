#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The scale of the grid (D175): the main lines along both axes of the grid are labelled with their distance from the origin (10 mm, 20 mm, ... multiples of ten
steps, at most three along each axis), in the 3D view and in a sketch; the labels go when they are turned off in Settings."""
# FIXTURE: box 10 10 10
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)


def labels(q):
    return sorted(w for w in q["widgets"] if w.startswith("grid_label_"))


# a step back from the box, so that more than one main line is in the view
scroll(-4, 640, 400)
p = settle(0.8)
l3 = labels(p)
check(any(w.startswith("grid_label_u") for w in l3) and any(w.startswith("grid_label_v") for w in l3), f"labels along both axes in the 3D view: {l3}")
check(len([w for w in l3 if w.startswith("grid_label_u")]) <= 3 and len([w for w in l3 if w.startswith("grid_label_v")]) <= 3, f"at most three along each axis: {l3}")
shot("01-grid-labels-3d")
key("k")
settle(0.5)
key("Return")
settle(0.8)
scroll(-4, 640, 400)
p = settle(0.8)
check(p["extra"]["sketch_plane"] is not None, "a sketch on XY is open")
ls = labels(p)
check(any(w.startswith("grid_label_u") for w in ls) and any(w.startswith("grid_label_v") for w in ls), f"labels in the sketch too: {ls}")
shot("02-grid-labels-sketch")
key("d")
settle(0.5)
click(*screen(probe(), "settings_button"))
p = settle(0.6)
check("grid_labels_checkbox" in p["widgets"], "Settings has the checkbox of the labels")
conf = os.path.join(os.environ["ROLIDIUM_WORK"], "rolidium", "settings.conf")
click(*screen(p, "grid_labels_checkbox"))
p = settle(0.8)
check("grid_labels=false" in open(conf).read(), "switched off and saved")
check(not labels(p), f"no labels any more: {labels(p)}")
shot("03-labels-off")
finish()

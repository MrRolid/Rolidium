#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Labels beside the cursor in a sketch on a body: the fields of the distances of a circle to the edges (diameter, dx, dy), the name of the snap ("equal distance") and the other
hints do not lie on each other: each label that would is drawn under the one before (the probe gives the rectangles of the last frame)."""
# FIXTURE: box 60 40 20
# POINTS: top=30,20,20;near=10,10,20;mid=30,20,20;edge=30,3,20
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "top"))
p = settle(0.5)
key("k")
p = wait_for(lambda q: q["sketching"] is not None, "a sketch on the top face", 30)
p = settle(1.5)
key("c")
p = settle(0.5)
worst = []


def labels_ok(p, what):
    v = p["extra"]["view_labels"]
    boxes = [("field", r) for r in v["fields"]] + [("label", r) for r in v["labels"]]
    bad = []
    for i, (ka, a) in enumerate(boxes):
        for kb, b in boxes[i + 1:]:
            if ka == "field" and kb == "field":
                continue
            if a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]:
                bad.append((a, b))
    check(not bad, f"{what}: no label lies on another ({len(v['fields'])} fields, {len(v['labels'])} labels): {bad}")
    return len(v["labels"]) + len(v["fields"])


# the pointer near the corner: the distances to two edges and the snap names
for name in ("near", "mid", "edge"):
    x, y = steady(name)
    move(x, y)
    time.sleep(0.5)
    move(x + 2, y + 1)
    p = settle(0.6)
    labels_ok(p, f"circle at {name}")
    shot(f"01-{name}")
# the circle is started and the pointer moves away: the field of the diameter (and of the distances to the edges) beside the cursor, with the name of the snap
x, y = steady("near")
move(x, y)
time.sleep(0.4)
click(x, y)
p = settle(0.5)
x2, y2 = steady("mid")
move(x2, y2)
time.sleep(0.5)
move(x2 + 3, y2 + 2)
p = settle(0.6)
n = labels_ok(p, "a circle being drawn")
check(len(p["extra"]["view_labels"]["fields"]) >= 1, f"the field of the diameter is there: {p['extra']['view_labels']['fields']}")
shot("02-drawing")
key("Tab")
p = settle(0.4)
type_text("12")
p = settle(0.4)
labels_ok(p, "a number typed in a field")
shot("03-typed")
finish()

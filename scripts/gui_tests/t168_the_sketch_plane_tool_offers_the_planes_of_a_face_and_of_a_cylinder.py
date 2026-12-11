#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The tool Sketch plane (N) on faces (D175): a cylinder in the middle of the document. The pointer over the top face shows the plane of the face; one turn of the wheel
the plane square to it through the axis of the cylinder, the next one the same turned by 90 degrees, then the free plane, and the view does not zoom. Over the round side:
the plane through the axis and the point, the tangent plane, the plane square to the axis. A click on the top face starts a sketch in it, its origin above the origin of
the document."""
# FIXTURE: cylinder 17 100 name Pin
# POINTS: top=5,4,100;mid=0,0,100;side=6.5,-15.706,50;void=150,150,0
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the cylinder is shown", 60)
key("n")
settle(0.3)
move(*screen(probe(), "top"))
p = settle(0.6)
pa = p["extra"]["plane_at"]
check(pa is not None and pa["name"] == "Plane of the face" and pa["normal"] == [0.0, 0.0, 1.0], f"over the top face: the plane of the face: {pa}")
check(pa and pa["choice"] == 0 and pa["count"] == 4, f"four proposals there (the face, two through the axis, the free plane): {pa}")
d0 = p["extra"]["camera_distance"]
shot("01-the-plane-of-the-face")

scroll(-1, *screen(p, "top"))
p = settle(0.5)
pa = p["extra"]["plane_at"]
check(pa["name"] == "Plane square to the face through its axis" and abs(pa["normal"][1]) == 1.0, f"one turn: the plane square to the top through the axis, along X: {pa}")
check(abs(pa["through"][0]) < 1e-3 and abs(pa["through"][1]) < 1e-3, f"it goes through the axis of the cylinder: {pa}")
check(abs(p["extra"]["camera_distance"] - d0) < 1e-6, f"the wheel did not zoom: {d0} -> {p['extra']['camera_distance']}")
shot("02-square-through-the-axis")

scroll(-1, *screen(p, "top"))
p = settle(0.5)
pa = p["extra"]["plane_at"]
check(pa["name"] == "Plane square to the face through its axis, turned by 90 degrees" and abs(pa["normal"][0]) == 1.0, f"the next turn: turned by 90 degrees: {pa}")
check(abs(p["extra"]["camera_distance"] - d0) < 1e-6, "still no zoom")
shot("03-turned-by-90-degrees")
scroll(-1, *screen(p, "top"))
p = settle(0.5)
check(p["extra"]["plane_at"]["name"] == "Free plane", f"the last one is the free plane: {p['extra']['plane_at']}")

move(*screen(p, "side"))
p = settle(0.6)
pa = p["extra"]["plane_at"]
rx, ry = 6.5 / 17.0, -15.706 / 17.0
n = pa["normal"] if pa else [9, 9, 9]
check(pa and pa["name"] == "Plane through the axis of the face and the point", f"over the side: the plane through the axis and the point: {pa}")
check(abs(n[2]) < 1e-3 and abs(n[0] * rx + n[1] * ry) < 2e-2 and abs(n[0] * pa["through"][1] - n[1] * pa["through"][0]) > 0.0, f"it holds the axis and the point: normal {n} at {pa and pa['through']}")
t = pa["through"]
check(abs(n[0] * t[0] + n[1] * t[1]) < 1e-2, f"the plane goes through the axis: normal {n}, point {t}")
shot("04-through-the-axis-and-the-point")
scroll(-1, *screen(p, "side"))
p = settle(0.5)
pa = p["extra"]["plane_at"]
n = pa["normal"]
check(pa["name"] == "Plane tangent to the face" and n[0] * rx + n[1] * ry > 0.99, f"the tangent plane there: {pa}")
scroll(-1, *screen(p, "side"))
p = settle(0.5)
pa = p["extra"]["plane_at"]
check(pa["name"] == "Plane square to the axis of the face" and abs(pa["normal"][2]) == 1.0, f"the plane square to the axis there: {pa}")
check(abs(p["extra"]["camera_distance"] - d0) < 1e-6, "no zoom over the side either")

move(*screen(p, "mid"))
p = settle(0.6)
check(p["extra"]["plane_at"]["name"] == "Plane of the face", f"at the centre of the top the face wins over the centre of its round edge: {p['extra']['plane_at']}")
move(*screen(p, "top"))
p = settle(0.6)
check(p["extra"]["plane_at"]["name"] == "Plane of the face", "back on the top: the plane of the face first")
click(*screen(p, "top"))
p = settle(0.8)
sp = p["extra"]["sketch_plane"]
check(sp is not None and sp["normal"] == [0.0, 0.0, 1.0] and sp["origin"] == [0.0, 0.0, 100.0], f"a sketch in the top face, its origin above the origin of the document: {sp}")
check(sp and sp["x_dir"] == [1.0, 0.0, 0.0], f"its axes are X and Y: {sp}")
shot("05-the-sketch-on-the-top")
finish()

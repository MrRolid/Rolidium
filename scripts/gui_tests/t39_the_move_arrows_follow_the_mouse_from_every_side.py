#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Move (M): dragging an arrow outwards on the screen moves the body along the axis in the positive direction, the same way for a solid and for a mesh, in all three
axes, with the camera above, below, behind and at the side, and after the body was turned by 180 degrees."""
# FIXTURE: box 40 30 20; box 10 10 10
from guitest import *
import json

W = os.environ["ROLIDIUM_WORK"]
time.sleep(1.0)
focus_app_window()
write_stl(f"{W}/blk.stl", box_triangles(20, 20, 20, 100, 0, 0, n=2))
p = import_dropped(f"{W}/blk.stl")
mesh_id = p["meshes"][-1]["id"]
box_id = p["bodies"][0]["id"]
vx, vy, vw, vh = p["viewport"]
cx, cy = vx + vw / 2, vy + vh / 2


def centre_of(q, kind, ident):
    bb = (q["meshes"] if kind == "mesh" else q["bodies"])
    b = next(x for x in bb if x["id"] == ident)["bbox"]
    return [(b[i] + b[i + 3]) / 2 for i in range(3)]


def move_panel_box(q):
    """The place of the panel Move (left, top, right, bottom in pixels) from the places of its fields, or None when it is not open."""
    pts = [v for k, v in q["widgets"].items() if k.startswith("move_") and v]
    if not pts:
        return None
    return (min(p[0] for p in pts) - 130, min(p[1] for p in pts) - 70, max(p[0] for p in pts) + 130, max(p[1] for p in pts) + 30)


def stable_arrows(timeout=40.0):
    """The arrows of the Move tool once they have stopped moving on the screen (the view is still turning for a while on a loaded machine; the places read before were from the middle of it,
    and a drag that starts where the arrow was ended in the status bar: t39 failed on a loaded machine for this reason)."""
    last, same, t0 = None, 0, time.time()
    while time.time() - t0 < timeout:
        q = probe()
        arr = q["extra"]["move_arrows"]
        if arr and arr["centre"] and not q["busy"]:
            if last is not None and all(
                abs(a - b) < 0.6
                for k in ("centre", "x", "y", "z")
                if arr.get(k) and last.get(k)
                for a, b in zip(arr[k], last[k])
            ):
                same += 1
                if same >= 3:
                    return q, arr
            else:
                same = 0
            last = arr
        time.sleep(0.15)
    q = probe()
    return q, q["extra"]["move_arrows"]


def try_axes(label, kind, ident, row):
    for ax, name in enumerate("xyz"):
        key("m")
        settle(0.3)
        click(*steady(row))
        q, arr = stable_arrows()
        if not arr or not arr["centre"] or not arr[name]:
            check(False, f"{label} {kind} {name}: no arrow")
            continue
        c, t = arr["centre"], arr[name]
        dx, dy = t[0] - c[0], t[1] - c[1]
        ln = (dx * dx + dy * dy) ** 0.5
        if ln < 40:
            print(f"skip {label} {kind} {name}: the axis points at the viewer ({ln:.0f} px)")
            continue
        ux, uy = dx / ln, dy / ln
        # the panel Move floats in the top right corner of the view; a press on it is a press on the panel, not on the arrow under it (the failures of this test on a loaded machine were all
        # drags that began in that corner), so the drag begins on a part of the arrow that the panel does not cover
        panel = move_panel_box(q)
        x0 = y0 = None
        for f in (0.9, 0.8, 0.7, 0.6, 0.5, 0.4):
            px, py = c[0] + dx * f, c[1] + dy * f
            inside_view = vx + 5 < px < vx + vw - 5 and vy + 5 < py < vy + vh - 45
            covered = panel and panel[0] <= px <= panel[2] and panel[1] <= py <= panel[3]
            if inside_view and not covered and not (panel and panel[0] <= px + ux * 40 <= panel[2] and panel[1] <= py + uy * 40 <= panel[3]):
                x0, y0 = px, py
                break
        if x0 is None:
            print(f"skip {label} {kind} {name}: the arrow is under the panel or outside the view")
            continue
        before = centre_of(q, kind, ident)
        # a drag that the window did not take (the press came while it was busy with the frame before) is made again: the test is about the direction of the move
        for attempt in range(3):
            release = drag(x0, y0, x0 + ux * 40, y0 + uy * 40, steps=10)
            time.sleep(0.3)
            release()
            t_end = time.time() + 6.0
            moved_now = False
            while time.time() < t_end:
                z = probe()
                if not z["busy"] and abs(centre_of(z, kind, ident)[ax] - before[ax]) > 1e-6:
                    moved_now = True
                    break
                time.sleep(0.2)
            if moved_now:
                break
            z = probe()
            print(f"attempt {attempt} of {label} {kind} {name} did not move the body: busy {z['busy']} mesh_job {z['mesh_job']} arrows {z['extra'].get('move_arrows')} drag from ({x0:.0f}, {y0:.0f}) by ({ux * 40:.0f}, {uy * 40:.0f})")
            shot(f"t39-attempt-{label}-{name}-{attempt}")
            settle(0.5)
        q = wait_for(lambda z: not z["busy"] and abs(centre_of(z, kind, ident)[ax] - before[ax]) > 1e-6, f"{label} {kind} {name}: the body moved", 20)
        after = centre_of(q, kind, ident)
        moved = after[ax] - before[ax]
        check(moved > 0, f"{label} {kind} {name}: dragged outwards along the arrow: moved {moved:+.2f} mm along +{name}")
        settle(0.8)
        wait_for(lambda z: not z["busy"] and z["mesh_job"] is None, "the program is idle", 30)
        key("z", ctrl=True)
        wait_for(lambda z: abs(centre_of(z, kind, ident)[ax] - before[ax]) < 1e-3, "Undo", 20)
        key("s")


def look(label):
    q = settle(0.6)
    print("camera", label, q["extra"]["camera"])
    shot(f"cam-{label}")


for label, kind, ident, row in [("box", "body", box_id, f"body_row_{box_id}"), ("mesh", "mesh", mesh_id, f"mesh_row_{mesh_id}")]:
    key("s")
    look("iso")
    try_axes("iso-" + label, kind, ident, row)
    middle_drag(cx, vy + vh * 0.95, cx, vy + vh * 0.05)
    middle_drag(cx, vy + vh * 0.9, cx, vy + vh * 0.3)
    look("below")
    try_axes("below-" + label, kind, ident, row)
    middle_drag(cx - 300, cy, cx + 300, cy)
    look("below-turned")
    try_axes("below-turned-" + label, kind, ident, row)
    middle_drag(cx, vy + vh * 0.05, cx, vy + vh * 0.95)
    look("above-turned")
    try_axes("above-turned-" + label, kind, ident, row)
    middle_drag(cx - 200, cy + 40, cx + 220, cy - 60)
    look("side")
    try_axes("other-" + label, kind, ident, row)
finish()

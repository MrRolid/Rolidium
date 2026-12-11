# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The pin of the report of D174 for window tests: a full cylinder 34 x 100 (fixture `cylinder 17 100 name Pin`) with a star of six tips (diameters 50 and 28) drawn on its top
and trimmed against the outline of the top, done with the mouse as a user does it. The test needs the points top, c and t0, t2, ..., t22 (a point on the piece of each side of a
tip inside the pin)."""
from guitest import *


def field(name, text):
    click(*screen(probe(), name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def tip_area(ro=25.0, ri=14.0, n=6, rc=17.0):
    """The area of one tip outside the circle of radius rc: the triangle of the tip and the two crossings, less the segment of the disc beyond their chord."""
    tip = (ro, 0.0)
    a = math.pi / n
    c = (ri * math.cos(a), ri * math.sin(a))
    lo, hi = 0.0, 1.0
    for _ in range(80):
        m = (lo + hi) / 2
        p = (tip[0] + m * (c[0] - tip[0]), tip[1] + m * (c[1] - tip[1]))
        if math.hypot(*p) > rc:
            lo = m
        else:
            hi = m
    q = (tip[0] + lo * (c[0] - tip[0]), tip[1] + lo * (c[1] - tip[1]))
    tri = abs(q[1]) * (tip[0] - q[0])
    th = 2 * math.atan2(q[1], q[0])
    seg = rc * rc / 2 * (th - math.sin(th))
    return tri - seg


def make_tips():
    """The sketch on the top of the pin with the six tips outside it; the sketch is left at the end."""
    click(*screen(probe(), "top"))
    settle(0.4)
    click(*screen(probe(), "tb_sketch"))
    wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the top of the pin is open", 10)
    click(*screen(probe(), "tb_shapes"))
    settle(0.4)
    click(*screen(probe(), "tb_shape_star"))
    settle(0.3)
    field("shape_tips", "6")
    field("shape_outer", "25")
    field("shape_inner", "14")
    field("shape_angle", "0")
    click(*screen(probe(), "c"))
    settle(0.8)
    key("Escape")
    settle(0.3)
    key("Escape")
    settle(0.3)
    click(*screen(probe(), "tb_trim"))
    settle(0.4)
    for k in range(0, 24, 2):
        click(*screen(probe(), f"t{k}"))
        settle(0.3)
    p = settle(0.6)
    s = p["sketches"][0]
    check(s["regions"] == 6, f"the six tips outside the pin are six regions: {s}")
    click(*screen(probe(), "tb_trim"))
    settle(0.3)
    click(*screen(probe(), "tb_finish"))
    wait_for(lambda q: q["extra"]["sketch_plane"] is None, "the sketch is left", 10)
    shot("00-six-tips")


def drag_tip_down(shot_name, px=160):
    """Drags the arrow of the chosen region down by `px` pixels with the mouse; checks that the pull is on, that its preview adds (blue) and that it goes down. Returns the
    distance the pull showed while it was dragged (mm, negative: down)."""
    p = probe()
    ax, ay = screen(p, "pull_arrow")
    release = drag(ax, ay, ax, ay + px, steps=24)
    time.sleep(0.6)
    q = probe()
    d = q["extra"]["pull_distance"]
    check(q["tool"] == "Pull" and q["extra"]["pull_active"] and d is not None and d < -1.0, f"the drag of the arrow down is a pull down: {q['tool']} {d}")
    c = q["extra"]["preview_color"]
    check(c is not None and c[2] > c[0], f"the preview is blue (it adds): {c}")
    shot(shot_name)
    release()
    return d

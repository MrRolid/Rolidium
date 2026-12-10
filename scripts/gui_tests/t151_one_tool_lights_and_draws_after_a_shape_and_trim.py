#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The case of the report (D171): a sketch begun the quick way (C and a click on the end of a tube), a star placed on it, then Circle, Trim and Circle again. After each step
exactly one tool of the sketch lights in the top bar, the one the program really works with, and a circle is drawn when Circle lights (it was: Circle and Arc lit together,
later Circle, Shapes and Trim, the status said "Choose a tool first" and nothing was drawn). Esc and leaving the sketch put the bar in order too."""
# FIXTURE: cylinder 30 37 name Tube; hole points 0 0 37 diameter 40 through
# POINTS: top=25,0,37;c=0,0,37;c1=26,10,37;c1r=26,14,37;c2=-26,-10,37;c2r=-26,-6,37;void=200,200,37
from guitest import *

TOOLS = {"line", "rect", "circle", "arc", "axis", "shapes", "trim", "offset", "spline", "text", "select"}


def lit(p):
    return [t for t in p["extra"]["toolbar_lit"] if t in TOOLS]


def one_lit(p, want, when):
    got = lit(p)
    check(got == [want], f"{when}: only {want} lights in the bar: {got} (all lit: {p['extra']['toolbar_lit']}, tool {p['sketching']}, quick {p['extra']['quick_tool']})")


def field(name, text):
    click(*screen(probe(), name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)


def shapes(p):
    return sum(s["shapes"] for s in p["sketches"])


def circle_at(centre, rim, when):
    n0 = shapes(probe())
    click(*screen(probe(), centre))
    settle(0.3)
    click(*screen(probe(), rim))
    p = settle(0.6)
    check(shapes(p) == n0 + 1, f"{when}: the circle was drawn ({n0} -> {shapes(p)} shapes; status '{p['status']}')")
    check("Choose a tool first" not in p["status"], f"{when}: no 'choose a tool first': {p['status']}")
    return p


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube is shown", 60)
# the quick way: C, a click on the end of the tube; Esc drops the circle begun there
key("c")
p = settle(0.4)
x, y = steady("top")
click(x, y)
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the end of the tube is open", 10)
key("Escape")
p = settle(0.5)
check(p["extra"]["sketch_plane"] is not None, "Esc dropped the begun circle, the sketch stays open")
shot("01-the-sketch-on-the-end")

# a star from the section Shapes, placed by a click in the middle
click(*screen(probe(), "tb_shapes"))
settle(0.4)
click(*screen(probe(), "tb_shape_star"))
settle(0.3)
field("shape_tips", "6")
field("shape_outer", "45")
field("shape_inner", "25")
click(*screen(probe(), "c"))
p = settle(0.8)
check(shapes(p) == 1, f"the star is placed: {p['sketches']}")
one_lit(p, "shapes", "after the star")
shot("02-the-star")

# Circle: it alone lights and draws
click(*screen(probe(), "tb_circle"))
p = settle(0.4)
one_lit(p, "circle", "Circle after the star")
p = circle_at("c1", "c1r", "Circle after the star")
shot("03-a-circle")

# Trim: it alone lights
click(*screen(probe(), "tb_trim"))
p = settle(0.4)
one_lit(p, "trim", "Trim")
check(p["extra"]["trim"]["on"], "Trim is on")

# Circle again: it alone lights, Trim is off, the circle is drawn
click(*screen(probe(), "tb_circle"))
p = settle(0.4)
one_lit(p, "circle", "Circle after Trim")
check(not p["extra"]["trim"]["on"], "Trim ended when Circle was chosen")
p = circle_at("c2", "c2r", "Circle after Trim")
shot("04-the-second-circle")

# Esc ends the tool: nothing of the sketch lights; the key C chooses Circle again
key("Escape")
p = settle(0.4)
check(len(lit(p)) <= 1, f"after Esc at most one tool lights: {lit(p)}")
key("c")
p = settle(0.4)
one_lit(p, "circle", "the key C")
# leaving the sketch: no tool of the sketch stays lit
key("Escape")
settle(0.3)
key("Escape")
settle(0.3)
key("Escape")
p = settle(0.6)
if p["extra"]["sketch_plane"] is not None:
    click(*screen(probe(), "tb_finish")) if "tb_finish" in probe()["widgets"] else None
    p = settle(0.6)
check(p["extra"]["sketch_plane"] is None, f"the sketch is left: {p['extra']['sketch_plane']}")
check(not [t for t in lit(p) if t not in ("select",)], f"no tool of the sketch lights after leaving it: {lit(p)}")
check(p["extra"]["quick_tool"] is None, f"no quick tool is left behind: {p['extra']['quick_tool']}")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Copies of bodies. A face of the tube is clicked (the body is marked): Ctrl+D makes a copy "Tube (2)" of the same volume, the copy is marked and the Move tool is on, so a typed
distance moves the copy and not the original; one Ctrl+Z takes the move back, one more the copy. Duplicate of the menu over the body does the same. Ctrl+C then Ctrl+V makes a copy too,
and after a new document Ctrl+V puts the body that was copied into the empty document: the clipboard belongs to the program, not to the document."""
# FIXTURE: cylinder 30 37 name Tube; hole points 0 0 37 diameter 40 through
# POINTS: s0=30,0,18.5;s1=21.21,-21.21,18.5;s2=0,-30,18.5;s3=-21.21,-21.21,18.5;s4=21.21,21.21,18.5;s5=-30,0,18.5
from guitest import *
import math

V = math.pi * (30.0 ** 2 - 20.0 ** 2) * 37.0


def names(p):
    return [b["name"] for b in p["bodies"]]


time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube is shown", 60)
x, y = hover_cylinder(probe(), [f"s{k}" for k in range(6)])
click(x, y)
p = settle(0.5)
check(p["face"] is not None, "a face of the tube is selected (the body is marked)")

# Ctrl+D: a copy, marked, with the Move tool on
key("d", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "Ctrl+D makes a copy", 30)
check(names(p) == ["Tube", "Tube (2)"], f"the copy has a numbered name: {names(p)}")
check(close(p["bodies"][1]["volume"], V, 1.0) and p["bodies"][1]["faces"] == 4, f"the copy is the same tube: {p['bodies'][1]}")
copy_id = p["bodies"][1]["id"]
check(p["tool"] == "Move", f"the Move tool is on after the copy: {p['tool']}")
marked = p["extra"]["body_dims_bodies"]
check(marked == [copy_id], f"the copy is marked, not the original: {marked} (the copy is {copy_id})")
shot("01-the-copy-with-the-move-tool")
# the copy lies on the original; the Move tool moves it by the number typed into its field
p = probe()
click(*screen(p, "move_field_0"))
key("a", ctrl=True)
type_text("100")
click(*screen(probe(), "move_apply"))
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 2 and q["bodies"][1]["bbox"][0] > 69.0, "the copy is moved by 100 mm", 30)
check(close(p["bodies"][1]["bbox"][0], 70.0, 0.01) and close(p["bodies"][1]["bbox"][3], 130.0, 0.01), f"the copy moved by 100 mm along X: {p['bodies'][1]['bbox']}")
check(close(p["bodies"][0]["bbox"][0], -30.0, 0.01) and close(p["bodies"][0]["bbox"][3], 30.0, 0.01), f"the original stays where it was: {p['bodies'][0]['bbox']}")
click(*steady("fit_all"))
settle(0.8)
shot("02-the-copy-moved-away")
key("Escape")
settle(0.3)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 2 and q["bodies"][1]["bbox"][0] < -29.0, "Undo takes the move back", 30)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1, "one more Undo takes the copy back in one step", 30)
click(*steady("fit_all"))
settle(0.8)
x, y = hover_cylinder(probe(), [f"s{k}" for k in range(6)])

# Duplicate of the menu over the body
key("s")
settle(0.3)
right_click(x, y)
p = settle(0.6)
check("ctx_duplicate_body" in p["widgets"], "the menu over the body has Duplicate")
click(*screen(p, "ctx_duplicate_body"))
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "Duplicate makes a copy", 30)
check(names(p) == ["Tube", "Tube (2)"] and p["tool"] == "Move", f"a copy with the Move tool: {names(p)}, {p['tool']}")
key("Escape")
settle(0.3)
key("z", ctrl=True)
wait_for(lambda q: not q["busy"] and len(q["bodies"]) == 1, "Undo", 30)

# Ctrl+C, Ctrl+V
key("s")
settle(0.3)
click(x, y)
settle(0.5)
key("c", ctrl=True)
p = settle(0.6)
check("copied" in p["status"], f"Ctrl+C says that the body is copied: {p['status']}")
key("v", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 2 and not q["busy"], "Ctrl+V makes a copy", 30)
check(names(p) == ["Tube", "Tube (2)"] and p["tool"] == "Move", f"a copy with the Move tool: {names(p)}, {p['tool']}")
key("Escape")
settle(0.3)

# a new document: the clipboard of the program is still there
key("n", ctrl=True)
time.sleep(1.0)
p = settle(0.8)
if "confirm_discard" in p["widgets"]:
    click(*steady("confirm_discard"))
    p = settle(0.8)
check(len(p["bodies"]) == 0, f"the new document is empty: {names(p)}")
key("Escape")
settle(0.3)
key("v", ctrl=True)
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "Ctrl+V puts the copied body into the new document", 30)
check(p["bodies"][0]["name"] == "Tube (2)" and close(p["bodies"][0]["volume"], V, 1.0), f"the tube came with its shape: {p['bodies'][0]}")
shot("03-pasted-into-a-new-document")
finish()

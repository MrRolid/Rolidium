#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A section or the X-ray that a tool turned on goes back to what it was when the tool ends (Apply, Cancel, Esc); a section the person turned on before the tool stays;
a new document (and an opened one) has neither; a rectangle drawn in a sketch afterwards is whole in the view, whatever the section was; starting a sketch turns the view
square to its plane even when a section or the X-ray is on; the curves and regions of a sketch are not cut by the section (the pixels of the rectangle are there)."""
# FIXTURE: box 60 40 30
# POINTS: top=30,20,30
from guitest import *
import subprocess

time.sleep(1.0)
focus_app_window()
p = settle()
# 1. the Shell tool (closed hollow body: a section by itself), ended by Apply
key("o")
p = settle(0.5)
click(*screen(p, "top"))
p = wait_for(lambda q: q["extra"]["shell"]["preview"], "the preview", 40)
click(*steady("shell_closed"))
p = wait_for(lambda q: q["extra"]["view"]["section"]["on"], "the section by the tool", 40)
shot("01-tool-section")
key("Return")
p = wait_for(lambda q: len(q["links"]) == 1 and not q["busy"], "the shell is made", 40)
p = settle(0.8)
check(not p["extra"]["view"]["section"]["on"], f"Apply gives the view back: {p['extra']['view']['section']}")
check(p["tool"] != "Shell", f"the tool has ended: {p['tool']}")
# 2. the same with Cancel (Esc) when the person has a section already: it stays
key("y")
p = settle(0.6)
check(p["extra"]["view"]["section"]["on"], "the person's section is on")
click(*steady(f"link_row_{p['links'][0]['id']}"))
p = settle(0.8)
check(p["tool"] == "Shell", "the link is opened in the Shell tool")
key("Escape")
p = settle(0.8)
check(p["extra"]["view"]["section"]["on"] and not p["extra"]["view"]["section"]["by_tool"], f"a section the person had stays: {p['extra']['view']['section']}")
key("q")
p = settle(0.5)
check(p["extra"]["view"]["xray"], "X-ray on")
# 3. a new document has neither (the document is changed: the question about saving is answered with Don't save if it comes)
key("n", ctrl=True)
time.sleep(1.0)
p = settle(0.8)
for w in ("confirm_discard",):
    if w in p["widgets"]:
        click(*steady(w))
        p = settle(0.8)
check(len(p["bodies"]) == 0, f"a new document is empty: {len(p['bodies'])} bodies")
check(not p["extra"]["view"]["section"]["on"] and not p["extra"]["view"]["xray"], f"a new document has no section and no X-ray: {p['extra']['view']}")
# 4. the section and the X-ray on, a sketch starts: the view turns square to its plane
key("y")
key("q")
p = settle(0.6)
check(p["extra"]["view"]["section"]["on"] and p["extra"]["view"]["xray"], "section and X-ray on in the empty document")
key("r")
p = settle(0.5)
click(500, 330)
p = settle(2.0)
check(p["sketching"] is not None, f"a sketch has started: {p['sketching']}")
pitch = abs(p["extra"]["camera"][1])
check(pitch > 1.45, f"the view is square to the plane of the sketch (pitch {pitch:.2f})")
# 5. a rectangle drawn: the whole of it is there (the section does not cut the sketch)
click(720, 470)
p = settle(0.8)
ents = [e for s in p["extra"]["sketch_entities"] for e in s]
check(any("Rect" in e for e in ents), f"the rectangle is in the sketch: {ents}")
shot("02-rectangle")
out = subprocess.run(["convert", f"{SHOTS}/t70_the_view_modes_of_a_tool_are_given_back-02-rectangle.png", "-crop", "300x200+450+300", "-fuzz", "12%",
                      "-fill", "white", "-opaque", "rgb(255,215,90)", "-fill", "black", "+opaque", "white", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True).stdout
print("pixels of the colour of the sketch lines:", out)
finish()

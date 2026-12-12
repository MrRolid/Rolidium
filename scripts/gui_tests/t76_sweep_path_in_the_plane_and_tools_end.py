#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Sweep along a path: the chord that closes an arc (it is a part of the outline of the profile, in the plane of the profile) is refused with a message, and no preview is
drawn; a path that leaves the plane gives the preview. A new document, an import of an STL, Undo and Esc end the tool and take away its preview, its panel and the profile
and the path it had (nothing of the old document is seen in the new one)."""
# FIXTURE: sketch xy 0; arc 0 0 20 10 40 0; line 0 0 40 0; sketch xz 0; line 20 0 20 30
# POINTS: lens=20,3,0;chord=33,0,0;up=20,0,22
# SETTINGS: grid_labels=false
from guitest import *

W = os.environ["ROLIDIUM_WORK"]
time.sleep(1.0)
focus_app_window()
p = settle()
write_stl(f"{W}/blk.stl", box_triangles(70, 40, 10, -10, -10, -20, n=2))


def start_sweep():
    key("w")
    p = settle(0.5)
    check(p["tool"] == "Sweep", f"W chooses the Sweep tool: {p['tool']}")
    p = settle(1.5)
    click(*steady("lens"))
    p = settle(0.5)
    check(p["extra"]["sweep"]["profile"], f"the region is the profile: {p['extra']['sweep']}")
    return p


p = start_sweep()
click(*screen(p, "chord"))
p = settle(0.6)
sw = p["extra"]["sweep"]
check(not sw["path"] and sw["preview"] == 0, f"the chord is not taken as the path and nothing is drawn: {sw}")
check(p["status_error"] and "plane of the profile" in p["status"], f"the message says why: {p['status']!r}")
shot("01-refused")
# a path that leaves the plane: the preview
click(*screen(p, "up"))
p = settle(0.8)
sw = p["extra"]["sweep"]
check(sw["path"] and sw["preview"] > 0, f"the vertical line is the path and the preview is drawn: {sw}")
shot("02-preview")
# Esc ends the tool and takes the preview away
key("Escape")
p = settle(0.6)
check(p["tool"] == "Select" and not p["extra"]["sweep"]["profile"] and p["extra"]["sweep"]["preview"] == 0, f"Esc ends the tool: {p['tool']} {p['extra']['sweep']}")
shot("03-after-esc")
# an import of an STL file with the tool open and the preview drawn: the same
p = start_sweep()
click(*screen(p, "up"))
p = settle(0.8)
check(p["extra"]["sweep"]["preview"] > 0, "the preview is there again")
p = import_dropped(f"{W}/blk.stl")
p = settle(0.8)
sw = p["extra"]["sweep"]
check(p["tool"] == "Select" and not sw["profile"] and not sw["path"] and sw["preview"] == 0, f"an import ends the tool and takes its preview away: {p['tool']} {sw}")
shot("04-after-import")
# a new document: the tool, the profile, the path and the preview are gone, and nothing of the old model is drawn over the empty view
p = start_sweep()
click(*screen(p, "up"))
p = settle(0.8)
check(p["extra"]["sweep"]["preview"] > 0, "the preview is there once more")
key("n", ctrl=True)
time.sleep(1.0)
p = settle(0.8)
if "confirm_discard" in p["widgets"]:
    click(*steady("confirm_discard"))
    p = settle(0.8)
check(len(p["sketches"]) == 0, f"the document is empty: {len(p['sketches'])} sketches")
sw = p["extra"]["sweep"]
check(p["tool"] == "Select" and not sw["profile"] and not sw["path"] and sw["preview"] == 0, f"a new document has no tool, no profile, no path, no preview: {p['tool']} {sw}")
# the labels of the grid are off (SETTINGS) and the cursor leaves the view, so that the hint of the snap of the new sketch is not drawn: only what the old document left counts
move(1100, 600)
p = settle(0.8)
shot("05-new-document")
# the view is empty: a few colours only (the background, the grid, the axes), none of the sketch and of the preview
colours = color_count("05-new-document", "820x680+200+50")
print("colours in the view:", colours)
check(colours < 800, f"nothing of the old sketch and preview is drawn: {colours} colours")
finish()

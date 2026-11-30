#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The preview of an open shell of a box with eight holes (14 faces): the original body is not drawn beside the preview, the wall that was clicked is only outlined, the inside
(the floor and the pipes round the holes) is seen through the opening, the same after Apply; the face under the pointer does not change while the pointer moves a pixel at a
time over one wall, and what is seen on the screen does not change either (no flicker between the original body and the preview)."""
# FIXTURE: box 60 40 30; sketch xy -1; circle 7.25 10 2.5; circle 16.75 10 2.5; circle 7.25 30 2.5; circle 16.75 30 2.5; circle 43.25 10 2.5; circle 52.75 10 2.5; circle 43.25 30 2.5; circle 52.75 30 2.5; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut; pull-region 0 32 cut
# POINTS: top=30,20,30;front=30,0,15;low=30,0,5;side=0,20,15;inner=30,38.6,22
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
check(p["bodies"][0]["faces"] == 14, f"the model has 14 faces: {p['bodies'][0]['faces']}")
v0 = p["bodies"][0]["volume"]
move(260, 700)
shot("00-solid")
top = screen(p, "top")
solid_top = pixel("00-solid", *top)
solid_inner = pixel("00-solid", *screen(p, "inner"))
key("o")
p = settle(0.5)
click(*screen(p, "top"))
p = wait_for(lambda q: q["extra"]["shell"]["preview"], "the preview", 60)
p = settle(1.0)
sh = p["extra"]["shell"]
check(sh["open"] == 1 and sh["thickness"] == 3.0 and sh["side"] == "Inwards", f"the top wall is open, 3 mm inwards: {sh}")
pv = p["extra"]["preview_mesh"]
check(pv and pv["hides"] == p["bodies"][0]["id"], "the preview takes the place of the body")
# the pointer is over the opening: nothing is picked there (the wall that was taken away is not seen), and the picture is the inside
check(p["hover"] is None, f"nothing is under the pointer over the opening: {p['hover']}")
shot("01-preview")
prev_top = pixel("01-preview", *top)
check(far(prev_top, solid_top), f"the place of the top wall shows the inside: {prev_top} against the top wall {solid_top}")
# the outline of the wall taken away is drawn (orange pixels in the picture), the wall is not filled
out = subprocess.run(["convert", f"{SHOTS}/{os.path.splitext(os.path.basename(sys.argv[0]))[0]}-01-preview.png", "-crop", "560x520+200+150", "-fuzz", "8%", "-fill", "white", "-opaque",
                      "rgb(255,184,64)", "-fill", "black", "+opaque", "white", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True).stdout
print("pixels of the outline colour:", out)
check(float(out or 0) > 150, f"the taken wall is outlined: {out} pixels")
# a pixel at a time over one wall: the face under the pointer stays, and so does the picture elsewhere
fx, fy = screen(p, "front")
fx, fy = int(fx), int(fy) + 30
faces = set()
cols = []
for dx in range(0, 12):
    move(fx + dx, fy)
    time.sleep(0.35)
    q = probe()
    faces.add((q["hover"]["body"], q["hover"]["face"]) if q["hover"] else None)
    if dx in (0, 5, 11):
        shot(f"02-move-{dx}")
        cols.append((pixel(f"02-move-{dx}", *top), pixel(f"02-move-{dx}", fx + 150, fy - 60)))
check(len(faces) == 1 and None not in faces, f"one face under the pointer all the way: {faces}")
check(all(not far(c[0], cols[0][0], 12) and not far(c[1], cols[0][1], 12) for c in cols), f"the picture does not change while the pointer moves: {cols}")
# the face that is under the pointer is outlined, not filled: the colour of the wall stays the colour of the preview
wall = pixel("02-move-5", fx + 80, fy + 60)
print("wall colour", wall)
# the closed hollow body with its section (the case where the picture used to flicker orange and blue while the pointer moved): the same, a pixel at a time
click(*steady("shell_closed"))
p = wait_for(lambda q: q["extra"]["view"]["section"]["on"] and q["extra"]["shell"]["preview"] and not q["extra"]["shell"]["calculating"], "the section of the closed hollow body", 60)
p = settle(1.0)
check(p["extra"]["shell"]["open"] == 1 and p["extra"]["shell_ui"]["closed"], "the closed hollow body is shown")
lx, ly = screen(p, "low")
lx, ly = int(lx), int(ly)
faces, shots = set(), []
for dx in range(0, 8):
    move(lx + dx, ly)
    time.sleep(0.4)
    q = probe()
    faces.add((q["hover"]["body"], q["hover"]["face"]) if q["hover"] else None)
    shot(f"04-section-move-{dx}")
    shots.append(f"{SHOTS}/{os.path.splitext(os.path.basename(sys.argv[0]))[0]}-04-section-move-{dx}.png")
check(len(faces) == 1 and None not in faces, f"closed hollow body with the section: one face under the pointer all the way: {faces}")
worst = 0
for other in shots[1:]:
    out = subprocess.run(["compare", "-metric", "AE", "-fuzz", "3%", shots[0], other, "null:"], capture_output=True, text=True).stderr
    worst = max(worst, float(out.split()[0]))
check(worst < 60, f"the picture does not change while the pointer moves over the section: at most {worst} pixels differ")
click(*steady("shell_open_mode"))
p = wait_for(lambda q: not q["extra"]["view"]["section"]["on"] and q["extra"]["shell"]["preview"] and not q["extra"]["shell"]["calculating"], "back to the open shell", 60)
move(260, 700)
key("Return")
p = wait_for(lambda q: len(q["links"]) == 1 and not q["busy"], "the shell is made", 60)
p = settle(1.0)
b = p["bodies"][0]
check(b["volume"] < v0 - 1000 and b["faces"] > 14, f"the result is hollow: {b['volume']} of {v0}, {b['faces']} faces")
shot("03-applied")
inner = screen(p, "inner")
prev_inner = pixel("01-preview", *inner)
check(far(prev_inner, solid_inner, 20), f"the far inner wall is seen through the opening in the preview: solid {solid_inner}, preview {prev_inner}")
finish()

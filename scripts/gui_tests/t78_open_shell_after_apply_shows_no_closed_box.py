#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""An open shell of a big box with nine through holes (pairs of a big and a small hole close together; the shell takes seconds because the holes are taken off and put
back): the picture right after Apply is the picture of the preview (the closed box with its top wall is never seen between the preview and the result), the result has an
opening, and the colour of the pixel at the place of the top wall is the colour of the inside, not of the wall."""
# FIXTURE: box 177 221 121; sketch xy -1; circle 19 19 9; circle 13 40 7.4; circle 43 40 14; circle 134 40 14; circle 164 40 7.4; circle 13 181 7.4; circle 43 181 14; circle 134 181 14; circle 164 181 7.4; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut
# POINTS: top=88,110,121;front=88,0,60;inner=88,200,100
# ENV: ROLIDIUM_TEST_DELAY_MS=3500
from guitest import *

W = os.environ["ROLIDIUM_WORK"]
NAME = os.path.splitext(os.path.basename(sys.argv[0]))[0]
time.sleep(1.0)
focus_app_window()
p = settle()
check(p["bodies"][0]["faces"] == 15, f"the model has 15 faces: {p['bodies'][0]['faces']}")
v0 = p["bodies"][0]["volume"]
move(260, 760)
shot("00-solid")
top = screen(p, "top")
solid_top = pixel("00-solid", *top)
key("o")
p = settle(0.5)
click(*top)
p = wait_for(lambda q: q["extra"]["shell"]["preview"] and not q["extra"]["shell"]["calculating"], "the preview", 90)
p = settle(1.0)
check(p["extra"]["shell"]["open"] == 1, f"the top wall is open: {p['extra']['shell']}")
move(260, 760)
shot("01-preview")
prev_top = pixel("01-preview", *top)
check(far(prev_top, solid_top, 12), f"the preview shows the inside at the place of the top wall: {prev_top} against {solid_top}")
key("Return")
t0 = time.time()
rows = []
for i in range(16):
    path = f"{SHOTS}/{NAME}-02-apply-{i:02d}.png"
    subprocess.run(["import", "-window", "root", path], check=True)
    q = probe()
    rows.append((round(time.time() - t0, 2), pixel(f"02-apply-{i:02d}", *top), len(q["links"]), q["busy"], q["extra"]["preview_mesh"] is not None))
    time.sleep(0.15)
for r in rows:
    print("after Apply", r)
p = settle(1.0)
b = p["bodies"][0]
check(b["volume"] < v0 - 1000 and b["faces"] > 15, f"the result is hollow: {b['volume']} of {v0}, {b['faces']} faces")
shot("03-result")
res_top = pixel("03-result", *top)
check(far(res_top, solid_top, 12), f"the result shows the inside at the place of the top wall: {res_top} against {solid_top}")
closed = [r for r in rows if not far(r[1], solid_top, 12)]
check(not closed, f"no picture between the preview and the result shows the closed top wall: {closed}")
# the command takes 3.5 s here (the test delay): what is seen all that time is the preview, then the result
during = [r for r in rows if r[0] < 3.0]
check(len(during) >= 4 and all(not far(r[1], prev_top, 12) for r in during), f"for the first 3 s the preview is still drawn (the colour of the preview {prev_top}): {during}")
check(far(res_top, prev_top, 12), f"the result is drawn in the end, not the preview: {res_top} against {prev_top}")
finish()

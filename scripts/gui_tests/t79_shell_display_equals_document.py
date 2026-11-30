#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The way the person made the open shell that stayed closed: a thickness that does not fit, then one that does, Apply with the button or with Enter, a change of the thickness
of the link afterwards, again with both. After every step the picture (the volume of the mesh the window draws) is the document (the volume of the solid), the opening is there
(the pixel at the place of the top wall is not the colour of the wall) and nothing between the steps shows the closed box."""
# FIXTURE: box 177 221 121; sketch xy -1; circle 19 19 9; circle 13 40 7.4; circle 43 40 14; circle 134 40 14; circle 164 40 7.4; circle 13 181 7.4; circle 43 181 14; circle 134 181 14; circle 164 181 7.4; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut; pull-region 0 130 cut
# POINTS: top=88,110,121
# ENV: ROLIDIUM_TEST_DELAY_MS=1500
from guitest import *

NAME = os.path.splitext(os.path.basename(sys.argv[0]))[0]
time.sleep(1.0)
focus_app_window()
p = settle()
v0 = p["bodies"][0]["volume"]
move(260, 760)
shot("00-solid")
top = screen(p, "top")
solid_top = pixel("00-solid", *top)


def consistent(p, what):
    b = p["bodies"][0]
    d = [x for x in p["display"] if x["id"] == b["id"]]
    ok = len(d) == 1 and abs(d[0]["volume"] - b["volume"]) < 0.02 * max(b["volume"], 1.0)
    check(ok, f"{what}: the picture is the document: document {b['volume']:.0f} ({b['faces']} faces), the mesh drawn {d and d[0]['volume']:.0f} ({d and d[0]['faces']} faces)")


def set_thickness(v):
    click(*steady("shell_thickness"))
    key("a", ctrl=True)
    type_text(str(v))
    key("Return")


def watch(tag, n=10, gap=0.1):
    """Pictures one after the other: the colour at the place of the top wall (the closed box shows the colour of the wall)."""
    rows = []
    for i in range(n):
        path = f"{SHOTS}/{NAME}-{tag}-{i:02d}.png"
        subprocess.run(["import", "-window", "root", path], check=True)
        q = probe()
        rows.append((pixel(f"{tag}-{i:02d}", *top), q["busy"]))
        time.sleep(gap)
    return rows


def run(tag, thickness_first, with_enter):
    key("o")
    p = settle(0.5)
    click(*top)
    p = wait_for(lambda q: q["extra"]["shell"]["preview"] and not q["extra"]["shell"]["calculating"], "the preview", 90)
    if thickness_first:
        set_thickness(thickness_first)
        p = wait_for(lambda q: q["extra"]["shell"]["error"] and not q["extra"]["shell"]["calculating"], f"the message for {thickness_first} mm", 90)
        check(not p["extra"]["shell"]["preview"], f"no preview while the thickness does not fit: {p['extra']['shell']['error']}")
        shot(f"{tag}-01-error")
    set_thickness(3.6)
    p = wait_for(lambda q: q["extra"]["shell"]["preview"] and q["extra"]["shell"]["thickness"] == 3.6 and not q["extra"]["shell"]["calculating"], "the preview of 3.6 mm", 90)
    p = settle(0.8)
    move(260, 760)
    shot(f"{tag}-02-preview")
    if with_enter:
        key("Return")
    else:
        click(*steady("shell_apply"))
    move(260, 760)
    rows = watch(f"{tag}-03-apply")
    p = wait_for(lambda q: len(q["links"]) == 1 and not q["busy"], "the shell is made", 90)
    p = settle(1.0)
    shot(f"{tag}-04-result")
    consistent(p, f"{tag} after Apply")
    check(p["bodies"][0]["volume"] < v0 - 1000, f"{tag}: the result is hollow: {p['bodies'][0]['volume']:.0f} of {v0:.0f}")
    res = pixel(f"{tag}-04-result", *top)
    check(far(res, solid_top, 12), f"{tag}: the place of the top wall is not the colour of the wall: {res} against {solid_top}")
    closed = [r for r in rows if not far(r[0], solid_top, 12)]
    check(not closed, f"{tag}: no picture after Apply shows the closed top wall: {closed}")
    return p


p = run("a", 95, False)
# the link is opened, the thickness changed after it was finished, with Enter
lid = p["links"][0]["id"]
click(*steady(f"link_row_{lid}"))
p = settle(0.8)
check(p["tool"] == "Shell" and p["extra"]["shell"]["editing"] == lid, "the panel of the link is open")
set_thickness(7)
p = wait_for(lambda q: q["extra"]["shell"]["preview"] and q["extra"]["shell"]["thickness"] == 7.0 and not q["extra"]["shell"]["calculating"], "the preview of 7 mm", 90)
p = settle(0.8)
move(260, 760)
shot("b-02-preview")
key("Return")
rows = watch("b-03-apply")
p = wait_for(lambda q: not q["busy"] and q["extra"]["shell"]["editing"] is None, "the link is changed", 90)
p = settle(1.0)
shot("b-04-result")
consistent(p, "b after the change")
check(len(p["links"]) == 1 and p["bodies"][0]["volume"] > 636717 * 1.5, f"7 mm walls are thicker than 3.6 mm walls: {p['bodies'][0]['volume']}")
res = pixel("b-04-result", *top)
check(far(res, solid_top, 12), f"b: the opening is there: {res} against {solid_top}")
closed = [r for r in rows if not far(r[0], solid_top, 12)]
check(not closed, f"b: no picture after Apply shows the closed top wall: {closed}")
# Undo, then the same again with Enter and with the thickness that does not fit in between
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["links"]) == 1, "Undo of the change", 60)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["links"]) == 0 and q["bodies"][0]["faces"] == 15, "Undo of the shell", 60)
p = settle(0.8)
consistent(p, "c after Undo")
p = run("c", 95, True)
# a tool is chosen while the command still runs (it drops the previews, which asks for the display meshes of the document as it is before the command): the answer is not
# shown after the result (it used to bring the closed box back for good)
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and len(q["links"]) == 0 and q["bodies"][0]["faces"] == 15, "Undo of the shell", 60)
p = settle(0.8)
key("o")
p = settle(0.5)
click(*top)
p = wait_for(lambda q: q["extra"]["shell"]["preview"] and not q["extra"]["shell"]["calculating"], "the preview", 90)
move(260, 760)
key("Return")
time.sleep(0.5)
key("o")
time.sleep(0.3)
key("s")
p = wait_for(lambda q: len(q["links"]) == 1 and not q["busy"], "the shell is made", 90)
p = settle(2.0)
shot("d-04-result")
consistent(p, "d a tool chosen while the command runs")
check(far(pixel("d-04-result", *top), solid_top, 12), f"d: the opening is there: {pixel('d-04-result', *top)}")
finish()

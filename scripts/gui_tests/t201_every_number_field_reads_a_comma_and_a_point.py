#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""R3-7: the fields for numbers of the panels, in the Czech window. In every panel that has them (analysis, hole, shell, text, section, pattern of bodies, pattern in a sketch, repair
of faces, settings) EVERY field that is drawn is typed into with a decimal comma and with a decimal point: both are read, and both are shown with the comma. What cannot be read is
said in the status line and the number stays; Esc says nothing."""
# FIXTURE: box 100 60 10; sketch xy 25; line 30 -20 70 10
# POINTS: top=80,50,10;edge=20,0,10;front=20,0,5;linemid=50,-5,25;cc=30,30,10;cr=45,30,10;l0=10,8,10;l1=90,8,10
# SETTINGS: language=cs
from guitest import *

seen = {}


def fields(q=None):
    """The fields that are drawn and can be used, by the place in the source and the number among those made there."""
    out, count = {}, {}
    for f in (q or probe())["number_fields"]:
        n = count.get(f["at"], 0)
        count[f["at"]] = n + 1
        if f["enabled"]:
            out[(f["at"], n)] = f
    return out


def typed(k, text, end="Return"):
    f = fields().get(k)
    if f is None:
        return None
    click(*f["place"])
    time.sleep(0.15)
    key("a", ctrl=True)
    type_text(text)
    key(end)
    time.sleep(0.25)
    f = fields(settle(0.15)).get(k)
    return f and f["text"]


def number(t):
    return t.split(" ")[0]


def reads(shown, value):
    """The number is shown with the decimal comma and is `value` (some fields show more decimals)."""
    return shown is not None and "." not in shown and close(float(number(shown).rstrip("°").replace(",", ".")), value, 1e-6)


def panel(name, least=1):
    settle(0.6)
    ks = list(fields())
    check(len(ks) >= least, f"{name}: {len(ks)} fields of numbers")
    done = 0
    for k in ks:
        if k in seen:
            continue
        before = fields().get(k)
        if before is None:
            continue
        comma, point = typed(k, "0,6"), typed(k, "0.7")
        if comma is None or point is None:
            print(f"  {name} {k}: the field went away")
            continue
        ok = reads(comma, 0.6) and reads(point, 0.7)
        if not ok:
            # a field of whole numbers, or one with a range that does not hold these
            comma, point = typed(k, "3,0"), typed(k, "4.0")
            ok = reads(comma, 3.0) and reads(point, 4.0)
        check(ok, f"{name} {k}: a comma and a point are read: {before['text']} -> {comma}, {point}")
        seen[k] = name
        done += 1
        # the number that was there is put back, typed as it is shown
        typed(k, number(before["text"]))
    return ks


def leave():
    for _ in range(3):
        key("Escape")
        time.sleep(0.2)
    settle(0.3)


time.sleep(1.0)
focus_app_window()
wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the plate", 60)
settle(0.5)

# the hole; here also what cannot be read
key("d")
settle(0.4)
click(*screen(probe(), "top"))
ks = panel("hole", 1)
k = next(k for k in fields() if k[0].startswith("holetool"))
before = fields()[k]["text"]
for bad in ("abc", "1.2.3", "7,5x"):
    after = typed(k, bad)
    q = probe()
    check(after == before, f"what cannot be read changes nothing: {bad!r}: {before} -> {after}")
    check(q["status"] == czech("“{}” cannot be read as a number: {} stays").replace("{}", bad, 1).replace("{}", before.split(" ")[0], 1), f"and is said: {q['status']}")
shot("01-cannot-be-read")
typed(k, "12,5")
key("s")
leave()

# the shell
key("o")
settle(0.4)
click(*screen(probe(), "top"))
panel("shell", 1)
shot("02-shell")
leave()

# the text
key("g")
settle(0.4)
click(*screen(probe(), "top"))
panel("text", 3)
shot("03-text")
leave()

# the section of the view
key("s")
key("y")
panel("section", 1)
shot("04-section")
key("y")
leave()

# the pattern of bodies: a row, a grid, round an axis
key("t")
settle(0.4)
click(*screen(probe(), "top"))
settle(0.4)
move(*screen(probe(), "linemid"))
time.sleep(0.5)
click(*screen(probe(), "linemid"))
panel("pattern in a row", 2)
for kind in ("kind_grid", "kind_round"):
    if kind in probe()["widgets"]:
        click(*steady(kind))
        panel(f"pattern {kind}", 1)
shot("05-pattern")
leave()

# the analysis
if "analysis_hold" not in probe()["widgets"]:
    click(*steady("analysis_header"))
    settle(0.8)
click(*steady("front"))
settle(0.5)
click(*steady("analysis_hold"))
settle(0.5)
click(*steady("top"))
settle(0.5)
click(*steady("analysis_force"))
settle(0.5)
panel("analysis", 1)
# the row of the load, being changed: the force is typed with its unit
if "analysis_edit_0" in probe()["widgets"]:
    click(*steady("analysis_edit_0"))
    panel("analysis, a changed load", 2)
shot("07-analysis")

click(*steady("analysis_header"))
leave()

# the faces that nearly coincide: the menu of a body
key("s")
right_click(*screen(probe(), "top"))
settle(0.6)
k = next(k for k in fields() if k[0].startswith("app.rs"))
click(*fields()[k]["place"])
settle(0.4)
check(k in fields(), "the menu stays open when its field is clicked")
key("a", ctrl=True)
type_text("0,02")
settle(0.3)
shot("08-repair-faces")
check(reads((fields().get(k) or {}).get("text"), 0.02), f"the tolerance of the repair of faces reads a comma: {fields().get(k)}")
leave()

# the settings (whole numbers)
click(*steady("settings_button"))
panel("settings", 1)
shot("09-settings")
click(*steady("settings_button"))
leave()
click(*screen(probe(), "top"))
settle(0.5)

# the pattern in a sketch
key("k")
settle(1.5)
key("c")
settle(0.3)
click(*screen(probe(), "cc"))
click(*screen(probe(), "cr"))
settle(0.5)
key("Escape")
key("s")
settle(0.3)
click(*screen(probe(), "cr"))
settle(0.3)
key("t")
settle(0.5)
click(*steady("want_point"))
settle(0.4)
click(*steady("l0"))
panel("pattern in a sketch round a point", 1)
shot("06-sketch-pattern")
leave()
leave()

print("fields:", len(seen), sorted({k[0].split(":")[0] for k in seen}))
finish()

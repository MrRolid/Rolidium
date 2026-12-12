#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The export dialog lists the files of its folder when it opens and shows a file just exported when it is opened again (D178: it went back to the folder of the
start of the program and read it once); with the format 3MF chosen it lists the 3MF files, not the STL files."""
# FIXTURE: box 20 20 20
from guitest import *

name = "t180-exported.stl"
out = os.path.join(os.getcwd(), name)
other = os.path.join(os.getcwd(), "t180-other.3mf")
for f in (out, other):
    if os.path.exists(f):
        os.remove(f)
open(other, "w").write("")
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
click(*steady("export_stl"))
p = wait_for(lambda q: q["extra"]["export_listed"], "the dialog lists its folder", 10)
check(name not in p["extra"]["export_listed"], "the file is not there yet")
check("t180-other.3mf" not in p["extra"]["export_listed"], f"STL files only: {p['extra']['export_listed']}")
click(*steady("export_name"))
key("a", ctrl=True)
type_text(name)
settle(0.4)
click(*steady("export_do"))
p = wait_for(lambda q: os.path.exists(out) and not q["busy"], "the file is written", 40)
settle(0.5)
click(*steady("export_stl"))
p = wait_for(lambda q: q["extra"]["export_listed"], "the dialog lists its folder again", 10)
check(name in p["extra"]["export_listed"], f"the file just exported is listed: {p['extra']['export_listed']}")
shot("01-listed")
click(*steady("export_3mf"))
p = wait_for(lambda q: q["extra"]["export_listed"] and "t180-other.3mf" in q["extra"]["export_listed"], "the 3MF files are listed", 10)
check(name not in p["extra"]["export_listed"], f"with 3MF chosen the STL files are not listed: {p['extra']['export_listed']}")
key("Escape")
settle(0.3)
for f in (out, other):
    if os.path.exists(f):
        os.remove(f)
finish()

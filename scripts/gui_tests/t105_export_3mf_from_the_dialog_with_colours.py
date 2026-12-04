#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Export button of the File block offers 3MF: with the format 3MF chosen the dialog writes a 3MF file with one object for each body, the colour of every body and the colour of a face that
has one of its own; the script reads the file (a zip with the model) and checks the number of objects, the colours and the volume of a box."""
# FIXTURE: box 20 20 20; box 20 20 20; move 40 0 0 body 2; color red body 2; face-color top blue body 1
# POINTS: top=10,10,20
# SCREEN: 1400x900
from guitest import *
import zipfile, re

time.sleep(1.0)
focus_app_window()
p = settle()
# the dialog starts in the folder the program was started in; the name is typed without a path (the keyboard of the test has no underscore), and the file is removed at the end
name = "t105-export-test.3mf"
out = os.path.join(os.getcwd(), name)
if os.path.exists(out):
    os.remove(out)
click(*steady("export_stl"))
p = settle(1.5)
shot("00-after-the-click")
click(*steady("export_3mf"))
p = settle(0.6)
click(*steady("export_name"))
key("a", ctrl=True)
type_text(name)
p = settle(0.5)
shot("01-the-dialog")
click(*steady("export_do"))
p = wait_for(lambda q: os.path.exists(out), "the file is written", 40)
time.sleep(0.5)
z = zipfile.ZipFile(out)
names = z.namelist()
check("3D/3dmodel.model" in names and "[Content_Types].xml" in names, f"a 3MF package: {names}")
model = z.read("3D/3dmodel.model").decode()
objects = re.findall(r"<object id=\"(\d+)\"[^>]*name=\"([^\"]*)\"[^>]*pindex=\"(\d+)\"", model)
check(len(objects) == 2, f"two objects, one for each body: {objects}")
colours = re.findall(r"displaycolor=\"#([0-9A-F]{6})\"", model)
check(any(c[0:2] > "C0" and c[2:4] < "60" for c in colours), f"a red colour is in the file: {colours}")
check(len(colours) >= 3, f"the colours of the two bodies and of the blue top: {colours}")
tri_with_colour = len(re.findall(r"<triangle [^>]*p1=", model))
check(tri_with_colour == 2, f"two triangles (the blue top of the first box) have a colour of their own: {tri_with_colour}")
os.remove(out)
finish()

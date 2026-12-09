#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""After a calculation the summary has the row "Elements through the thinnest wall" with a button Show that turns on the layer of the walls. The box "Mesh through the walls" of the result view colours the body by that number (the scale
says "Elements through the wall", the value under the pointer is a number of elements) and goes back to the stress. "Export results (CSV, VTK)" writes the whole field: a grid
file and, with a name that ends with .csv, a row for every node."""
# MODELFILE: tests/window/bracket-bottom-held.rolidium
# SCREEN: 1700x1120
# ARGS: --window-size 1600x1080
# SETTINGS: export_dir=@W@
from guitest import *

W = os.environ["ROLIDIUM_WORK"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the bracket is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
for _ in range(3):
    scroll(-15, 1300, 500)
    settle(0.5)
click(*screen(probe(), "analysis_run"))
wait_for(lambda q: q["analysis"]["running"] or q["analysis"]["levels"] >= 1, "the calculation starts", 30)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 900)
settle(2.5)
a = probe()["analysis"]
check(a["error"] is None and a["view_active"], f"the result is shown: {a['error']}")
row = [l for l in a["summary"] if l.startswith("Elements through the thinnest wall: ")]
check(len(row) == 1, f"the summary has the row of the walls: {row}")
print("the row:", row)
n = float(row[0].split(": ", 1)[1].split(" ")[0].rstrip("+"))
check(0.8 <= n <= 6.0 and "the wall is 5.00 mm thick there" in row[0], f"the wall of the bracket is 5 mm and has one to a few elements through it: {n}")
check(("fewer than two" in row[0]) == (n < 2.0), f"the row warns exactly when there are fewer than two: {row[0]}")
shot("01-the-stress")

# the layer of the walls
click(*screen(probe(), "analysis_show_walls"))
p = settle(1.5)
check(p["analysis"]["show_walls"], "the layer of the walls is on")
shot("02-the-walls")
vx, vy, vw, vh = p["viewport"]
move(vx + vw * 0.45, vy + vh * 0.5)
p = settle(1.0)
hv = p["analysis"]["hover_value"]
print("under the pointer:", hv)
check(hv is None or 0.0 <= hv <= 4.0, f"the value under the pointer is a number of elements (0 to 4): {hv}")
click(*screen(probe(), "analysis_show_walls"))
p = settle(1.0)
check(not p["analysis"]["show_walls"], "and off again: the stress is back")
# the button Show of the row of the summary turns the same layer on
click(*screen(probe(), "analysis_show_walls_row"))
p = settle(1.5)
check(p["analysis"]["show_walls"] and p["analysis"]["view_active"], "the button Show of the row of the walls turns the layer on")
shot("02b-the-walls-from-the-summary")
click(*screen(probe(), "analysis_show_walls"))
p = settle(1.0)
check(not p["analysis"]["show_walls"], "and the box turns it off")

# the export of the field
for name, kind in (("pole.vtk", "vtk"), ("pole.csv", "csv")):
    click(*screen(probe(), "analysis_export_field"))
    settle(1.5)
    key("a", ctrl=True)
    type_text(name)
    settle(0.5)
    key("Return")
    path = os.path.join(W, name)
    t0 = time.time()
    while not os.path.exists(path) and time.time() - t0 < 60:
        time.sleep(0.5)
    settle(1.0)
    check(os.path.exists(path), f"the file {name} is written")
    text = open(path).read()
    if kind == "vtk":
        check(text.startswith("# vtk DataFile Version 3.0") and "DATASET UNSTRUCTURED_GRID" in text and "TENSORS stress_MPa double" in text, "it is a grid file with the stress")
        nodes = int([l for l in text.split("\n") if l.startswith("POINTS ")][0].split(" ")[1])
    else:
        rows = text.strip().split("\n")
        check(rows[0].startswith("node,x_mm,y_mm,z_mm,ux_mm") and len(rows) - 1 == nodes, f"a row for every node: {len(rows) - 1} rows, {nodes} nodes")
shot("03-after-the-export")
finish()

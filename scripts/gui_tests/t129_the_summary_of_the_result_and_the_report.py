#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The summary of a result in the panel Analysis and the report, in Czech: after Calculate the panel shows one framed block with the verdict in large letters, the safety against yield,
the largest stress that is believed and its place, the largest movement, the accuracy with its estimate, the load at yield and at break and the material, in this order, then the notes
and the warning once. In a window 1080 points high the whole block is seen without scrolling. `Copy summary` puts the same lines into the clipboard, `Export report (PDF)` writes a PDF
that holds the summary, the pictures and the Czech letters; its first page is saved as a picture next to the screenshots."""
# MODELFILE: tests/window/bracket-bottom-held.rolidium
# SCREEN: 1700x1120
# ARGS: --window-size 1600x1080
# SETTINGS: language=cs export_dir=@W@
from guitest import *
import subprocess

BIN = os.environ["ROLIDIUM_APP_BIN"]
READ = os.path.join(os.path.dirname(BIN), "examples", "readclip")
W = os.environ["ROLIDIUM_WORK"]


def clip():
    r = subprocess.run([READ], capture_output=True, text=True, timeout=20)
    return r.stdout if r.returncode == 0 else "ERROR " + r.stderr


# the Czech texts of the program
cs = {}
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "lang", "cs.txt"), encoding="utf-8") as f:
    for line in f:
        if " => " in line:
            k, v = line.rstrip("\n").split(" => ", 1)
            cs[k] = v

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the bracket is shown", 120)
settle(1.0)
click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(1.0)
a = probe()["analysis"]
check(a["fixed"] == 1 and a["loads"] == 1, f"the setup of the file is in the panel: {a['fixed']} held, {a['loads']} loads")
check(not a["summary"], "no summary before a calculation")
for _ in range(3):
    scroll(-15, 1300, 500)
    settle(0.5)
click(*screen(probe(), "analysis_run"))
wait_for(lambda q: q["analysis"]["running"] or q["analysis"]["levels"] >= 1, "the calculation starts", 30)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 2, "the calculation with its finer meshes is done", 900)
settle(2.5)
a = probe()["analysis"]
check(a["error"] is None and a["view_active"], f"the result is shown: {a['error']}")
shot("01-the-summary")

# the block: all of it in the window, without scrolling (the panel came to it by itself)
r = a["summary_rect"]
check(r is not None, "the block of the summary is in the panel")
print("the block of the summary:", [round(v) for v in r], "height", round(r[3] - r[1]))
check(r[1] >= 40 and r[3] <= 1080 - 24, f"the whole block is in the window 1080 points high: from {r[1]:.0f} to {r[3]:.0f}")
check(r[2] - r[0] > 250 and r[2] <= 1600, f"and inside its width: {r[0]:.0f} to {r[2]:.0f}")

# its lines, in the order of the block
lines = a["summary"]
for l in lines:
    print("   ", l)
want = [
    cs["RESULT"] + ": " + cs["The part holds"],
    cs["Safety against yield"] + ": ",
    cs["Largest stress that is believed"] + ": ",
    cs["Largest movement"] + ": ",
    cs["Accuracy of the calculation"] + ": ",
    cs["Yield at {} times the load given ({}), break at {} times ({})"].split("{}")[0],
    cs["Material"] + ": aluminium 6061-T6",
    cs["Elements through the thinnest wall"] + ": ",
]
for i, w in enumerate(want):
    check(lines[i].startswith(w), f"line {i + 1} of the summary starts with '{w}': {lines[i][:70]}")
# the stress of the bracket still rises by 3.5 % in the last round, after a rise in the round before: that is not settled (it was called settled inside the limit of 5 %)
check(cs["not settled (the number still changes as the mesh gets finer): the last two meshes differ by {} % in the stress and {} % in the movement"].split("{}")[0] in lines[4], f"the accuracy has its estimate, and the stress that still rises is not settled: {lines[4]}")
# (the window is in Czech: the decimal comma and the coordinates parted by semicolons, R3-1)
check("(7,4; -13,4; 5,3)" in lines[2] or "(7," in lines[2], f"the stress has its place: {lines[2]}")
notes_at = lines.index(cs["NOTES"] + ":")
check(notes_at == 8 and lines[notes_at + 1].startswith("- "), "the notes follow the rows")
warning = cs["Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property."]
check(lines[-1] == warning and sum(1 for l in lines if l == warning) == 1, "the warning is there once, at the end")

# Copy summary
click(*screen(probe(), "analysis_copy_summary"))
settle(0.8)
got = clip().strip().split("\n")
check(got == lines, f"the clipboard holds the lines of the summary: {got[:2]}")

# Export report (PDF): the dialog proposes the name, Enter writes the file
click(*screen(probe(), "analysis_export_report"))
settle(1.5)
shot("02-the-dialog")
# the dialog opens in the folder of the exports (the folder of the test, by the settings); the name it proposes is replaced
target = os.path.join(W, "zprava.pdf")
key("a", ctrl=True)
type_text("zprava.pdf")
settle(0.5)
key("Return")
p = wait_for(lambda q: q["analysis"]["report_note"] is not None, "the report is written", 120)
note = p["analysis"]["report_note"]
print("the note of the export:", note)
check(not note["error"], f"the export worked: {note['text']}")
path = note["text"].split(": ", 1)[1].strip()
check(path == target and os.path.exists(path), f"the file is there: {path}")
data = open(path, "rb").read()
check(data.startswith(b"%PDF-") and data.count(b"/Subtype /Image") == 2, f"it is a PDF with the two pictures: {len(data)} bytes")
text = subprocess.run(["pdftotext", "-layout", path, "-"], capture_output=True, text=True).stdout
def filled(key, *values):
    """The Czech text of a pattern with its values."""
    t = cs[key]
    for v in values:
        t = t.replace("{}", str(v), 1)
    return t


for w in [cs["Strength analysis report"], cs["The part holds"], cs["Safety against yield"], cs["Largest stress that is believed"], filled("face {}: it does not move", 1),
          filled("force {} on face {}, direction ({}, {}, {})", "100 N", 8, 1, 0, 0), cs["Meshes calculated"], "model.rolidium"]:
    check(w in text, f"the report says '{w}'")
# (e, s, c, r and z with a caron, and y, a, i and e with an acute accent)
missing = [hex(c) for c in (0x11b, 0x161, 0x10d, 0x159, 0x17e, 0xfd, 0xe1, 0xed, 0xe9) if chr(c) not in text]
check(not missing, f"the Czech letters are in the text of the report (missing: {missing})")
# the first page as a picture, and the report itself, next to the screenshots
shots = os.environ["GUI_SHOTS"]
subprocess.run(["pdftoppm", "-r", "100", "-png", "-f", "1", "-l", "1", "-singlefile", path, os.path.join(shots, "t129-report-page-1")], check=True)
subprocess.run(["cp", path, os.path.join(shots, "t129-report.pdf")], check=True)
print("the first page of the report:", os.path.join(shots, "t129-report-page-1.png"))
settle(0.5)
shot("03-after-the-export")

# with the section on, the report has the view of the window with the cut as a third picture
move(700, 500)
key("y")
settle(2.0)
check(probe()["analysis"]["cap"], "the section is coloured by the stress inside the body")
click(*screen(probe(), "analysis_export_report"))
settle(1.5)
cut = os.path.join(W, "rez.pdf")
key("a", ctrl=True)
type_text("rez.pdf")
settle(0.5)
key("Return")
p = wait_for(lambda q: q["analysis"]["report_note"] is not None and "rez.pdf" in q["analysis"]["report_note"]["text"], "the report with the section is written", 120)
check(not p["analysis"]["report_note"]["error"], f"the export worked: {p['analysis']['report_note']['text']}")
data = open(cut, "rb").read()
check(data.count(b"/Subtype /Image") == 3, f"the report has three pictures: {data.count(b'/Subtype /Image')}")
text = subprocess.run(["pdftotext", "-layout", cut, "-"], capture_output=True, text=True).stdout
check(cs["The section of the window: the cut is coloured by the stress inside the body"].split(":")[0] in text, "the third picture is the section of the window")
subprocess.run(["pdftoppm", "-r", "100", "-png", "-f", "1", "-l", "1", "-singlefile", cut, os.path.join(shots, "t129-report-with-section-page-1")], check=True)

# an out-of-date result: the material of the panel is changed after the calculation (to the one of the body). The notice is the first thing in the block of the summary, with
# Recalculate next to it, the numbers are grey, and the report is not written
key("y")
settle(1.0)
a = probe()["analysis"]
check(not a["stale"], "the result is up to date before the change")
note_before = a["report_note"]["text"]
click(*screen(probe(), "analysis_material"))
settle(0.8)
click(*screen(probe(), "analysis_material_body"))
p = settle(1.0)
a = p["analysis"]
check(a["stale"], f"the result is out of date after another material was chosen: {a['material']}")
r = a["summary_rect"]
x, y = screen(p, "analysis_recalc")
check(r[1] < y < r[1] + 110 and r[0] < x < r[2], f"the notice with Recalculate is at the top of the block of the summary: y {y:.0f}, the block from {r[1]:.0f}")
shot("04-out-of-date")
x, y = screen(p, "analysis_export_report")
click(x, y)
p = settle(1.2)
check(p["analysis"]["report_note"]["text"] == note_before and not p.get("file_dialog"), "the report of an out-of-date result is not offered (the button is off)")
key("Escape")
# Recalculate makes it up to date again
click(*screen(probe(), "analysis_recalc"))
wait_for(lambda q: q["analysis"]["running"], "the calculation starts again", 30)
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done again", 900)
settle(1.5)
check(not probe()["analysis"]["stale"], "the new result is up to date")
finish()

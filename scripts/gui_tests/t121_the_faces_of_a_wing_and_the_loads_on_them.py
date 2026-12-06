#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The faces of a wing made of 40 strips (D134): Ctrl+click takes the narrow strips (a click near the edge between two strips takes the face), "Select connected faces" takes all the strips of the skin with one
click and no other face, a force square to the faces (out) is ONE force in the direction of the mean normal weighted by the areas, the marked faces are cleared and the status does not stay red; a change of the
size of the force in its row; the faces that are held and loaded are asked about; the material of the analysis is the one of the body."""
# FIXTURE: sketch xz; line 0 0.0 2 0.4708; line 2 0.4708 4 0.9386; line 4 0.9386 6 1.4007; line 6 1.4007 8 1.8541; line 8 1.8541 10 2.2961; line 10 2.2961 12 2.7239; line 12 2.7239 14 3.135; line 14 3.135 16 3.5267; line 16 3.5267 18 3.8967; line 18 3.8967 20 4.2426; line 20 4.2426 22 4.5624; line 22 4.5624 24 4.8541; line 24 4.8541 26 5.1158; line 26 5.1158 28 5.346; line 28 5.346 30 5.5433; line 30 5.5433 32 5.7063; line 32 5.7063 34 5.8342; line 34 5.8342 36 5.9261; line 36 5.9261 38 5.9815; line 38 5.9815 40 6.0; line 40 6.0 42 5.9815; line 42 5.9815 44 5.9261; line 44 5.9261 46 5.8342; line 46 5.8342 48 5.7063; line 48 5.7063 50 5.5433; line 50 5.5433 52 5.346; line 52 5.346 54 5.1158; line 54 5.1158 56 4.8541; line 56 4.8541 58 4.5624; line 58 4.5624 60 4.2426; line 60 4.2426 62 3.8967; line 62 3.8967 64 3.5267; line 64 3.5267 66 3.135; line 66 3.135 68 2.7239; line 68 2.7239 70 2.2961; line 70 2.2961 72 1.8541; line 72 1.8541 74 1.4007; line 74 1.4007 76 0.9386; line 76 0.9386 78 0.4708; line 78 0.4708 80 0.0; line 80 0.0 80 -8; line 80 -8 0 -8; line 0 -8 0 0.0; pull-region 0 30; material steel S235
# POINTS: s1=1,-15,0.2356;s5=9,-15,2.0767;s10=19,-15,4.0728;s20=39,-15,5.9954;s30=59,-15,4.4059;s40=79,-15,0.2356;bottom=40,-15,-8;end=0,-15,-4
# SCREEN: 1600x1000
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the wing is shown", 120)
settle(1.0)


def down():
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
# narrow strips: Ctrl+click takes a face, not an edge
for name in ["s1", "s5", "s10", "s30", "s40"]:
    ctrl_click(*screen(probe(), name))
    settle(0.3)
n = len(probe()["selection"])
check(n == 5, f"five narrow strips are taken by Ctrl+click: {n}")
shot("01-five-strips")
# one click and "Select connected faces": all the 40 strips, not the bottom and not the ends
click(*screen(probe(), "s20"))
settle(0.5)
down()
click(*screen(probe(), "analysis_connected"))
settle(1.0)
sel = probe()["selection"]
check(len(sel) == 40, f"the connected faces are the 40 strips of the skin: {len(sel)}")
shot("02-connected")
# all the forty strips are lit (the picture lit eight faces and no more: the person could not see what was marked)
lit = count_near("02-connected", "620x330+190+290", (79, 130, 224), 25)
check(lit > 30000, f"the forty strips are lit in the view: {lit} pixels of the colour of the selection")
# the direction square to the faces, out
down()
click(*screen(probe(), "analysis_dir"))
settle(0.6)
click(*screen(probe(), "analysis_dir_normal_out"))
settle(0.4)
down()
click(*screen(probe(), "analysis_force"))
settle(0.8)
q = probe()
loads = q["analysis"]["loads_list"]
check(len(loads) == 1 and loads[0]["faces"] == 40 and not loads[0]["each"], f"ONE force on the 40 faces: {loads}")
d = loads[0]["dir"]
check(abs(sum(c * c for c in d) - 1.0) < 1e-6 and d[2] > 0.99 and abs(d[1]) < 1e-6, f"the direction is the mean normal, out of the wing: {d}")
check(len(q["selection"]) == 0, f"the marked faces are cleared after the force: {len(q['selection'])}")
check(not q["status_error"], f"the status is not red: {q['status']}")
shot("03-the-force")
# the size of the force is changed in its row
down()
click(*screen(probe(), "analysis_row_0"))
settle(0.5)
click(*screen(probe(), "analysis_edit_value"))
settle(0.3)
key("a", ctrl=True)
type_text("250")
key("Return")
settle(0.6)
loads = probe()["analysis"]["loads_list"]
check(abs(loads[0]["newtons"] - 250.0) < 1e-6, f"the force is changed in place: {loads[0]}")
shot("04-changed")
# the bottom is held, then marked again for a force: the program asks
click(*screen(probe(), "bottom"))
settle(0.5)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
check(len(probe()["selection"]) == 0, "the marked face is cleared after the hold")
click(*screen(probe(), "bottom"))
settle(0.5)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
check(probe()["analysis"]["held_question"], f"the question about the held face: {probe()['analysis']}")
shot("05-the-question")
click(*screen(probe(), "analysis_held_leave"))
settle(0.6)
check(not probe()["analysis"]["held_question"] and len(probe()["analysis"]["loads_list"]) == 1, "left out: no second force")
# the material is the one of the body
check("S235" in probe()["analysis"]["material"], f"the material of the analysis is the one of the body: {probe()['analysis']['material']}")
finish()

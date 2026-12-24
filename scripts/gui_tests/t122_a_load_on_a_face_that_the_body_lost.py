#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A load on a face that the change of the body took away (D134): the load stays in the list, marked red with the call to mark the face again; it is not turned silently to another face and not dropped; the old result
is out of date; Calculate says which faces are lost; "Use the marked faces" puts the load on the face that is marked now and the calculation goes on. A load whose face is still there stays as it was."""
# MODELFILE: examples/models/01-bracket.rolidium
# POINTS: plate=40,-20,5;wall=2.5,-20,45;cap=2.5,-20,55
# ENV: ROLIDIUM_LIVE_CHANNEL=@W@/live.sock
from guitest import *
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live"))
from mcpclient import Mcp

W = os.environ["ROLIDIUM_WORK"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) >= 1 and not q["busy"], "the model is shown", 120)
settle(1.0)


def down():
    for _ in range(3):
        scroll(-15, 1060, 420)
        settle(0.5)


click(*steady("fit_all"))
settle(1.0)
click(*screen(probe(), "analysis_header"))
settle(0.8)
click(*screen(probe(), "plate"))
settle(0.6)
down()
click(*screen(probe(), "analysis_hold"))
settle(0.6)
click(*screen(probe(), "wall"))
settle(0.6)
down()
click(*screen(probe(), "analysis_force"))
settle(0.6)
click(*screen(probe(), "analysis_size"))
type_text("3")
settle(0.4)
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1, "the calculation is done", 400)
settle(1.0)
check(probe()["analysis"]["view_active"] and not probe()["analysis"]["stale"], "the result is shown and up to date")
check(probe()["analysis"]["lost_faces"] == 0, "no face is lost")
# a cap on the wall: the face of the force is covered
click(*screen(probe(), "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
settle(0.8)
agent = Mcp(BIN, W, live=True, env={"ROLIDIUM_LIVE_CHANNEL": os.environ["ROLIDIUM_WORK"] + "/live.sock"})
agent.ok("set_pace", seconds=0)
wait_for(lambda q: q["live"]["status"] == "Connected", "the agent is connected", 90)
agent.ok("add_box", x=5, y=40, z=10, name="Cap")
agent.ok("move_body", body=2, dx=0, dy=-40, dz=44)
agent.ok("combine_bodies", op="merge", target=1, tools=[2])
settle(2.0)
q = probe()["analysis"]
check(q["stale"], f"the old result is out of date: {q}")
check(q["lost_faces"] == 1, f"the face of the force is lost, the hold is not: {q['lost_faces']}")
check(q["loads"] == 1 and q["fixed"] == 1, "nothing was dropped")
down()
shot("01-the-lost-face")
click(*screen(probe(), "analysis_run"))
settle(1.0)
err = probe()["analysis"]["error"]
check(err and "not on the body any more" in err, f"Calculate says that a face is lost: {err}")
# mark the new top and use it
click(*screen(probe(), "cap"))
settle(0.6)
check(len(probe()["selection"]) == 1, "the new top is marked")
down()
shot("02-before-use-the-marked-faces")
# the result below the list of the loads is long now: scroll back until the button is in the panel
for _ in range(12):
    v = probe()["widgets"].get("analysis_use_marked_0")
    if v and 80 < v[1] < 700:
        break
    scroll(4, 1060, 420)
    settle(0.5)
click(*screen(probe(), "analysis_use_marked_0"))
settle(0.8)
check(probe()["analysis"]["lost_faces"] == 0, f"the load is on the new top: {probe()['analysis']['lost_faces']}")
check(probe()["analysis"]["loads"] == 1, "still one load")
down()
click(*screen(probe(), "analysis_run"))
p = wait_for(lambda q: not q["analysis"]["running"] and q["analysis"]["levels"] >= 1 and not q["analysis"]["stale"], "the calculation on the changed body is done", 400)
check(probe()["analysis"]["view_active"], "the new result is shown")
shot("03-the-new-result")
finish()

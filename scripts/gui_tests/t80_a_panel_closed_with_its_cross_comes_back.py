#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The panel of the sizes of the face (the Pull tool) closed with its cross comes back when the tool is chosen again (the button, the key P) and when a face is selected again
(another face between, Esc between, another tool between, which lets go of the face): it stays closed only for the same selection in the same tool."""
# FIXTURE: box 40 30 20
# POINTS: top=20,15,20;side=0,15,10;front=20,0,10
from guitest import *

time.sleep(1.0)
focus_app_window()
p = settle()
shown = lambda q: "dim_close" in q["widgets"]
PULL, MOVE = (71, 113), (71, 143)


def close_panel(p, what):
    check(shown(p), f"{what}: the panel is shown")
    click(*screen(p, "dim_close"))
    p = settle(0.6)
    check(not shown(p), f"{what}: the cross closes the panel")
    return p


key("p")
p = settle(0.5)
click(*screen(p, "top"))
p = settle(0.8)
shot("01-panel")
p = close_panel(p, "first")
shot("02-closed")
p = settle(0.6)
check(not shown(p), "the closed panel stays closed while nothing changes")
# the key of the tool
key("p")
p = settle(0.6)
check(shown(p), "the key P shows the panel again")
p = close_panel(p, "after the key")
# the button of the tool
click(*PULL)
p = settle(0.6)
check(shown(p), "the button of the tool shows the panel again")
p = close_panel(p, "after the button")
# another tool and back
click(*MOVE)
p = settle(0.5)
click(*PULL)
p = settle(0.6)
check(p["tool"] == "Pull", f"the Pull tool is on: {p['tool']}")
# a change of tool lets go of the faces chosen for a pull (D174): back in Pull nothing is selected and no panel is shown until a face is clicked again
check(not p["selection"] and not shown(p), f"another tool and back lets go of the face: {p['selection']}")
click(*screen(p, "top"))
p = settle(0.6)
check(shown(p), "the face clicked again after another tool shows the panel")
p = close_panel(p, "after another tool")
# another face, and the first one again
click(*screen(p, "side"))
p = settle(0.6)
check(shown(p), "another face shows the panel")
p = close_panel(p, "second face")
click(*screen(p, "top"))
p = settle(0.6)
check(shown(p), "the first face again (the panel of this face was closed before) shows the panel")
p = close_panel(p, "first face again")
# Esc, and the same face selected again
key("Escape")
p = settle(0.5)
key("p")
p = settle(0.5)
click(*screen(p, "top"))
p = settle(0.8)
check(shown(p), "Esc, the tool and the same face again show the panel")
shot("03-again")
finish()

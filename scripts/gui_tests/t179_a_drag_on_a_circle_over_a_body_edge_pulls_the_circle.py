#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""In Pull, what is nearer the camera wins (D178): a sketch 1 mm above a box holds a circle that lies over the left edge of the top of the box. Over that edge (on the
screen) the hint says that a drag pulls the sketch region, and the drag pulls the circle: a cylinder, no round of the edge. A sketch lying on the top face itself, with a
circle over the same edge, too. Away from the sketch, the edge is still rounded by a drag."""
# FIXTURE: box 60 60 20; sketch xy 21; circle 0 12 16; sketch xy 20; circle 0 46 8
# POINTS: e=0,12,20;e2=0,46,20;far=0,30,20;up=0,12,45
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the box is shown", 60)
v0 = p["bodies"][0]["volume"]
key("Escape")
settle(0.3)
key("p")
settle(0.3)
x, y = screen(probe(), "e")
move(x, y)
p = settle(0.6)
check(p["hover_obj"] is None, f"the edge under the sketch is not taken: {p['hover_obj']}")
check("sketch region" in p.get("hint", ""), f"the status line says a drag pulls the sketch region: '{p.get('hint')}'")
shot("01-hover")
xu, yu = screen(p, "up")
up = drag(x, y, x + (xu - x) * 0.4, y + (yu - y) * 0.4)
p = settle(0.4)
check(p["extra"]["pull_active"] and p["extra"]["pull_kind"] == "region", f"the drag pulls the region: {p['extra'].get('pull_kind')}")
up()
p = wait_for(lambda q: not q["busy"] and not q["extra"]["pull_active"], "the pull is made", 30)
total = sum(b["volume"] for b in p["bodies"])
check(total > v0 + 100, f"the cylinder of the circle was added: {[b['volume'] for b in p['bodies']]}")
check(all(b["volume"] >= v0 - 0.5 or b["volume"] < v0 * 0.5 for b in p["bodies"]), f"no round took material from the box: {p['bodies']}")
shot("02-pulled")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(sum(b["volume"] for b in q["bodies"]), v0, 0.5), "Undo", 30)
key("Escape")
settle(0.3)
key("p")
settle(0.3)

# the sketch on the top face: its small circle lies over the same edge, at the same depth
x, y = screen(probe(), "e2")
move(x, y)
p = settle(0.6)
check(p["hover_obj"] is None and "sketch region" in p.get("hint", ""), f"the circle on the face wins over the edge: {p['hover_obj']} '{p.get('hint')}'")
up = drag(x, y, x + (xu - x) * 0.3, y + (yu - y) * 0.3)
p = settle(0.4)
check(p["extra"]["pull_kind"] == "region", f"the drag pulls the region: {p['extra'].get('pull_kind')}")
up()
p = wait_for(lambda q: not q["busy"] and not q["extra"]["pull_active"], "the pull is made", 30)
check(sum(b["volume"] for b in p["bodies"]) > v0 + 10, f"material was added: {[b['volume'] for b in p['bodies']]}")
key("z", ctrl=True)
p = wait_for(lambda q: not q["busy"] and close(sum(b["volume"] for b in q["bodies"]), v0, 0.5), "Undo", 30)
key("Escape")
settle(0.3)
key("p")
settle(0.3)

# away from the sketches the edge is taken
x, y = screen(probe(), "far")
move(x, y)
p = settle(0.6)
check(p["hover_obj"] is not None and "Edge" in p["hover_obj"], f"the edge alone is taken: {p['hover_obj']}")
check("rounds the edge" in p.get("hint", ""), f"the hint says a drag rounds it: '{p.get('hint')}'")
finish()

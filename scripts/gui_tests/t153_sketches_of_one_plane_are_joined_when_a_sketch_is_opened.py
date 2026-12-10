#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""One sketch per plane (D171): two sketches lie in the plane of the end of a tube (made without a body, as a sketch on a plane 37 mm above XY). A sketch started on the
end face continues in the first of them and joins the other into it: the status line says so and one Ctrl+Z takes the join back. The document is not changed by opening it,
only by opening a sketch. Joined, a circle of the one sketch is trimmed where the circle of the other crosses it (it was: no crossings between sketches, the whole circle went)."""
# FIXTURE: cylinder 30 37 name Tube; hole points 0 0 37 diameter 40 through; sketch xy 37; circle 45 0 20; sketch xy 37; circle 55 0 20
# POINTS: top=25,0,37;cut=55,0,37
from guitest import *

time.sleep(1.0)
focus_app_window()
p = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], "the tube is shown", 60)
check(len(p["sketches"]) == 2, f"two sketches are in the document as it was opened: {p['sketches']}")
click(*screen(p, "top"))
settle(0.4)
key("k")
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the end of the tube is open", 10)
p = settle(0.5)
check(len(p["sketches"]) == 1 and p["sketches"][0]["shapes"] == 2, f"the two sketches are one, with both circles: {p['sketches']}")
check("one sketch" in p["status"], f"the status line says so: {p['status']}")
shot("01-joined")
key("z", ctrl=True)
p = settle(0.6)
check(len(p["sketches"]) == 2, f"one Ctrl+Z takes the join back: {p['sketches']}")
# leave and open again: joined again
click(*screen(probe(), "tb_finish"))
p = wait_for(lambda q: q["extra"]["sketch_plane"] is None, "the sketch is left", 10)
click(*screen(p, "top"))
settle(0.4)
key("k")
p = wait_for(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch is open again", 10)
p = settle(0.5)
check(len(p["sketches"]) == 1, f"joined again: {p['sketches']}")
# the piece of the first circle inside the second goes, the rest of it stays (an arc)
click(*screen(probe(), "tb_trim"))
settle(0.3)
click(*screen(probe(), "cut"))
p = settle(0.6)
s = p["sketches"][0]
check(s["shapes"] == 2 and s["pieces"] == 2, f"the first circle is cut where the second crosses it, not removed whole: {s}")
check(s["regions"] >= 1, f"the regions are found again: {s}")
shot("02-trimmed")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The replay of the example `examples/live-maker-box.rolidium` (its history is read from the file): the colours of single faces (the white letters) are in the history and are shown; the caption of
a step is announced only when the picture of the step is on the screen (the state is sent to be drawn first; while it is not there the caption is the one of the step before)."""
# FIXTURE: box 20 20 5
from guitest import *
import subprocess
import guitest

BIN = os.environ["ROLIDIUM_APP_BIN"]
EXAMPLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "examples", "live-maker-box.rolidium")
probe1 = guitest.PROBE
env = dict(os.environ)
probe2 = os.environ["ROLIDIUM_WORK"] + "/probe2.json"
env["ROLIDIUM_PROBE"] = probe2
app2 = subprocess.Popen([BIN, EXAMPLE], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    guitest.PROBE = probe2
    time.sleep(7.0)
    focus_app_window()
    p = settle(1.5)
    rp = lambda q: q["replay"]
    check(rp(p)["events"] > 40, f"the history is read from the file: {rp(p)['events']} events")
    click(*screen(p, "video_menu"))
    p = settle(0.5)
    click(*screen(p, "replay_button"))
    p = settle(0.8)
    click(*screen(p, "replay_only_result"))
    p = settle(0.6)
    click(*screen(p, "replay_play"))
    t0 = time.time()
    caught = 0
    held = True
    last_free = None
    while time.time() - t0 < 120:
        q = probe()
        cap = q["live"]["caption"]
        if rp(q)["waiting"]:
            caught += 1
            if last_free is not None and cap != last_free:
                held = False
        else:
            last_free = cap
        if rp(q)["at"] is not None and rp(q)["at"] == rp(q)["plan"] - 1 and not rp(q)["playing"] and not rp(q)["waiting"]:
            break
        time.sleep(0.04)
    p = settle(1.5)
    shot("01-replay-end")
    check(caught >= 1, f"the picture of a step was waited for at least once while playing: {caught} samples")
    check(held, "while the picture of a step is not on the screen, the caption is still the one of the step before")
    check(rp(p)["shown_face_colors"] and rp(p)["shown_face_colors"] >= 8, f"the colours of single faces (the letters) are in the replay: {rp(p)['shown_face_colors']}")
finally:
    app2.kill()
guitest.PROBE = probe1
finish()

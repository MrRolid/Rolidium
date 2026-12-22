#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The Windows program in a window under Wine (R3-7; started by scripts/wine-tests.sh): the helper process of the kernel greets and computes, an operation that never returns is
cancelled, the window closes during one, a strength analysis runs, and no rolidium.exe is left after it. Everything once from a start with the usual standard handles, once without them
and once with handles that are not valid (a double click in Explorer)."""
import signal

from guitest import *
import guitest

# the frame that Wine draws (no window manager runs)
guitest.OFFSET = (4, 30)
WORK = os.environ["ROLIDIUM_WORK"]
PREFIX = os.environ["WINEPREFIX"]


def left():
    """The processes of the program in this Wine prefix: (number, command line)."""
    out = []
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                cmd = open(f"/proc/{d}/cmdline", "rb").read().replace(b"\0", b" ").decode(errors="replace").strip()
                env = open(f"/proc/{d}/environ", "rb").read()
                state = open(f"/proc/{d}/stat").read().rsplit(") ", 1)[1][0]
            except OSError:
                continue
            if state != "Z" and "rolidium.exe" in cmd.split(" --")[0] and "bare-start" not in cmd and not cmd.startswith(("wine ", "/bin/sh", "bash")) and f"WINEPREFIX={PREFIX}\0".encode() in env + b"\0":
                out.append((int(d), cmd))
    return out


def start(name, how, env):
    e = dict(os.environ)
    guitest.PROBE = f"{WORK}/{name}.json"
    if os.path.exists(guitest.PROBE):
        os.remove(guitest.PROBE)
    e.update(ROLIDIUM_PROBE=guitest.PROBE, **env)
    program, model = os.environ["ROLIDIUM_EXE"], os.environ["ROLIDIUM_MODEL"]
    if how == "usual":
        args = ["wine", program, "--backend", "vulkan", model]
    else:
        args = ["wine", os.environ["BARE_START"], how, f"Z:{program} --backend vulkan Z:{model}".replace("/", "\\")]
    app = subprocess.Popen(args, env=e, stdout=open(f"{WORK}/{name}.log", "w"), stderr=subprocess.STDOUT)
    t0 = time.time()
    while not os.path.exists(guitest.PROBE) and time.time() - t0 < 90:
        time.sleep(0.2)
    focus_app_window()
    q = wait_for(lambda q: len(q["bodies"]) == 1 and not q["busy"], f"{name}: the window with the box is there", 60)
    print(f"{name}: the window after {time.time() - t0:.0f} s")
    settle(1.0)
    shot(name)
    state = helper_ready()
    check(state == "On", f"{name}: the helper process greeted: {state}")
    return app


def round_edge():
    x, y = steady("e1")
    move(x, y)
    time.sleep(0.8)
    click(x, y)
    settle(0.6)
    shot("edge")
    click(*steady("panel_field_0"))
    key("a", ctrl=True)
    type_text("3")
    key("Return")


def close_window(app, name):
    t0 = time.time()
    close_app_window()
    q = wait_for(lambda q: "confirm_discard" in q["widgets"] or not left(), f"{name}: the question about the changes", 8)
    if "confirm_discard" in q["widgets"] and left():
        x, y = steady("confirm_discard")
        t0 = time.time()
        click(x, y)
    while left() and time.time() - t0 < 20:
        time.sleep(0.1)
    took = time.time() - t0
    time.sleep(3.0)  # (nor does one come up or show itself later)
    rest = left()
    check(not rest and took < 6.0, f"{name}: no rolidium.exe is left {took:.1f} s after the window was closed: {rest}")
    try:
        app.wait(15)
    except subprocess.TimeoutExpired:
        check(False, f"{name}: the start has not ended")
        app.kill()


for how in ("usual", "null", "invalid"):
    # an operation that never returns is cancelled, the same one works then, and an analysis
    app = start(f"cancel-{how}", how, {"ROLIDIUM_TEST_HANG": "helper"})
    v0 = probe()["bodies"][0]["volume"]
    round_edge()
    wait_for(lambda q: q["busy"], f"{how}: the round computes", 20)
    time.sleep(1.5)
    t0 = time.time()
    key("Escape")
    while probe()["busy"] and time.time() - t0 < 15:
        time.sleep(0.02)
    took = time.time() - t0
    q = settle(0.3)
    check(took < 3.0 and close(q["bodies"][0]["volume"], v0), f"{how}: cancelled after {took:.2f} s, the body is unchanged ({q['status']})")
    key("Escape")
    settle(0.3)
    key("Escape")
    settle(0.3)
    n = probe()["extra"]["helper_calls"]
    round_edge()
    q = wait_for(lambda q: not q["busy"] and q["bodies"][0]["volume"] < v0 - 10, f"{how}: the round made again works", 60)
    check(close(q["bodies"][0]["volume"], 24000.0 - (9.0 - 9.0 * math.pi / 4.0) * 20.0, 0.5), f"{how}: with the right volume: {q['bodies'][0]['volume']}")
    check(q["extra"]["helper_calls"] > n, f"{how}: computed by the helper ({q['extra']['helper_calls']} calls)")
    key("Escape")
    settle(0.3)
    key("s")
    analysis_of_the_top("top", "front", "4")
    analysis_down()
    click(*steady("analysis_run"))
    wait_for(lambda q: q["analysis"]["running"] or q["analysis"]["levels"], f"{how}: the analysis runs", 20)
    q = wait_for(lambda q: not q["analysis"]["running"], f"{how}: the analysis ends", 240)
    r = q["analysis"]
    check(r["error"] is None and r["levels"] >= 1, f"{how}: the analysis has a result: {r['levels']} meshes, {r['error']}, {(r.get('verdict') or {}).get('accuracy')}")
    shot(f"analysis-{how}")
    close_window(app, f"cancel-{how}")

    # the window is closed while an operation never returns
    app = start(f"close-{how}", how, {"ROLIDIUM_TEST_HANG": "helper"})
    # (a change, so that there is something to ask about: the setup of an analysis is one)
    round_edge()
    wait_for(lambda q: q["busy"], f"{how}: the round computes", 20)
    time.sleep(1.5)
    check(len(left()) >= 2, f"{how}: the program and its helper run: {len(left())}")
    close_window(app, f"close-{how}")
finish()

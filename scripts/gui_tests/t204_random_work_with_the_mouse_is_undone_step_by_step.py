#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Random work with the mouse and the keyboard (R4-2): faces are pulled by a typed distance and by the arrow, edges are rounded, circles are drawn on faces and pulled, tools are switched and
left in the middle, and steps are undone and made again. What is refused changes nothing; every Undo and Redo gives exactly the state that was there; the saved file has the volume of the
window. The same number (ROLIDIUM_RANDOM_SEED) does the same work; ROLIDIUM_RANDOM_ACTIONS says how much of it."""
# FIXTURE: box 40 30 20; cylinder 8 30 at 70 15 0; round 3 edges 0 body 1
import random
import re
import subprocess

from guitest import *

SEED = int(os.environ.get("ROLIDIUM_RANDOM_SEED", "7"))
ACTIONS = int(os.environ.get("ROLIDIUM_RANDOM_ACTIONS", "45"))
g = random.Random(SEED)
W = os.environ["ROLIDIUM_WORK"]


def seen(p):
    """What the document is, as far as the probe tells."""
    return [(b["faces"], round(b["volume"], 3), tuple(round(v, 3) for v in b["bbox"])) for b in p["bodies"]]


def idle(what, seconds=0.35, limit=90.0):
    p = settle(seconds)
    t = time.time()
    while p["busy"]:
        check(time.time() - t < limit, f"{what}: it ends in {limit:.0f} s")
        p = settle(0.3)
    return p


def field(p, name, text):
    if name not in p["widgets"]:
        return False
    click(*screen(p, name))
    settle(0.2)
    key("a", ctrl=True)
    type_text(text)
    settle(0.2)
    return True


def place():
    x, y, w, h = probe()["viewport"]
    return x + w * g.uniform(0.25, 0.75), y + h * g.uniform(0.25, 0.75)


def on_a_face(tries=14):
    for _ in range(tries):
        x, y = place()
        move(x, y)
        time.sleep(0.12)
        h = probe()["hover"]
        if h and h["kind"] == "Plane":
            return x, y
    return None


def pull():
    key("Escape")
    key("p")
    at = on_a_face()
    if not at:
        return "no face there"
    click(*at)
    p = settle(0.4)
    d = g.choice([-6, -3, -1.5, 2, 4.5, 8])
    if g.random() < 0.35 and "pull_arrow" in p["widgets"]:
        x, y = screen(p, "pull_arrow")
        drag(x, y, x + g.randint(-60, 60), y + g.randint(-60, 60))()
        return "the arrow is dragged"
    if field(p, "panel_field_0", str(d)):
        key("Return")
    return f"a pull by {d}"


def round_edge():
    key("Escape")
    key("s")
    for _ in range(14):
        x, y = place()
        move(x, y)
        time.sleep(0.1)
        click(x, y)
        p = settle(0.25)
        if p["edge_sel"]:
            r = g.choice([0.5, 1, 2, 4])
            if field(p, "panel_field_0", str(r)):
                key("Return")
            return f"a round of {r}"
    return "no edge there"


def circle():
    key("Escape")
    key("c")
    at = on_a_face()
    if not at:
        key("Escape")
        return "no face there"
    click(*at)
    settle(1.3)
    x, y, w, h = probe()["viewport"]
    click(x + w / 2 + g.randint(15, 60), y + h / 2 + g.randint(-20, 20))
    settle(0.4)
    key("Escape")
    key("Escape")
    return "a circle on a face"


def leave():
    for _ in range(3):
        key(g.choice(["p", "r", "m", "c", "Escape", "Delete", "Return", "l", "Escape"]))
        if g.random() < 0.5:
            click(*place())
    key("Escape")
    key("Escape")
    return "tools chosen and left"


time.sleep(1.0)
focus_app_window()
p = idle("the start")
states = [seen(p)]
at = 0
made = refused = undone = 0
for k in range(ACTIONS):
    what = g.choices(["pull", "round", "circle", "leave", "undo", "redo", "save"], [7, 4, 2, 2, 4, 2, 1])[0]
    before = seen(probe())
    if what in ("undo", "redo"):
        key("Escape")
        key("Escape")
        settle(0.2)
        n = g.randint(1, 3)
        for _ in range(n):
            extra = probe()["extra"]
            key("z" if what == "undo" else "y", ctrl=True)
            p = idle(what)
            now = seen(p)
            # (a step can be one of a sketch: the bodies stay the same then)
            step = -1 if what == "undo" else 1
            if now != states[at]:
                at += step
                check(0 <= at < len(states) and now == states[at], f"action {k} (seed {SEED}): {what} gives the state that was there: {now} against {states[max(at, 0)] if at < len(states) else None}")
                undone += 1
        continue
    if what == "save":
        key("Escape")
        key("s", ctrl=True)
        p = idle("save", 0.8)
        o = subprocess.run([os.environ["ROLIDIUM_APP_BIN"], "cli", "exec", "info", "--file", os.environ["ROLIDIUM_MODEL"]], capture_output=True, text=True, timeout=60)
        volumes = [float(v) for v in re.findall(r"faces, volume ([0-9.]+)", o.stdout)]
        want = [b["volume"] for b in p["bodies"]]
        check(len(volumes) == len(want) and all(close(a, b, 1e-6 * b + 2e-3) for a, b in zip(volumes, want)), f"action {k} (seed {SEED}): the file has the volumes of the window: {volumes} and {want}")
        continue
    said = {"pull": pull, "round": round_edge, "circle": circle, "leave": leave}[what]()
    p = idle(said)
    now = seen(p)
    print(f"{k}: {what}: {said}: {'changed' if now != before else 'as it was'} | {p['status'][:110]}")
    # (a remark about what was done is in the colour of an error too)
    remark = any(t in p["status"] for t in ("so it stays a separate body", "so the wall was moved without it", "the new one was made alone", "the wall was pulled without following them"))
    if p["status_error"] and not remark:
        refused += 1
        if what in ("pull", "round"):
            check(now == before, f"action {k} (seed {SEED}): what is refused changes nothing: {p['status']}: {before} -> {now}")
    if now != before:
        check(all(b[1] > 0 for b in now), f"action {k} (seed {SEED}): every body has a volume: {now}")
        states = states[: at + 1] + [now]
        at += 1
        made += 1
print(f"seed {SEED}: {made} steps, {refused} refused, {undone} undone or made again")
check(made >= ACTIONS // 6, f"enough was made: {made} of {ACTIONS}")
# all the way back and forth
key("Escape")
key("Escape")
for step in (-1, 1):
    end = 0 if step < 0 else len(states) - 1
    for _ in range(4 * ACTIONS):
        if at == end:
            break
        key("z" if step < 0 else "y", ctrl=True)
        now = seen(idle("the way back" if step < 0 else "the way forth", 0.2))
        if now != states[at]:
            at += step
            check(now == states[at], f"seed {SEED}: step {at} on the way {'back' if step < 0 else 'forth'}: {now} against {states[at]}")
    check(at == end, f"seed {SEED}: {'Undo comes to the start' if step < 0 else 'Redo comes to the end'}: {at} of {end}")
finish()

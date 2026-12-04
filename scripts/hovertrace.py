#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The pointer goes over the model one pixel at a time and the lit face of every frame is read from the file of ROLIDIUM_HOVER_TRACE (see Window::trace_hover): the lit face may
change only where the pointer goes to another face or to an edge."""
import json, os, time
from guitest import *


def read_trace(path):
    rows = []
    try:
        with open(path) as f:
            for line in f:
                try:
                    rows.append(json.loads(line))
                except Exception:
                    pass
    except FileNotFoundError:
        pass
    return rows


def key(r):
    """What the frame shows: the lit face, or the edge or region that takes its place, or nothing."""
    if r["lit"] is not None:
        return ("face", tuple(r["lit"]))
    if r["edge"] is not None:
        return ("edge", r["edge"])
    if r["region"]:
        return ("region",)
    return ("none",)


def flickers(rows):
    """The places where what is lit goes out and the same comes back at the next frames while the pointer stays on that face: [(index, key before, key between)]."""
    out = []
    ks = [key(r) for r in rows]
    # compress runs of equal keys
    runs = []
    for i, k in enumerate(ks):
        if not runs or runs[-1][0] != k:
            runs.append([k, i, i])
        else:
            runs[-1][2] = i
    for j in range(1, len(runs) - 1):
        a, b, c = runs[j - 1], runs[j], runs[j + 1]
        if a[0] == c[0] and a[0][0] == "face" and b[0] != a[0]:
            # the same face on both sides of a short interruption (the pointer is on that face at the frames around it)
            out.append((runs[j][1], a[0], b[0], b[2] - b[1] + 1))
    return out


def compress(rows):
    """The distinct things lit one after another, with the number of frames of each."""
    runs = []
    for r in rows:
        k = key(r)
        if runs and runs[-1][0] == k:
            runs[-1][1] += 1
        else:
            runs.append([k, 1])
    return [(k[0] if k[0] != 'face' else f'face{k[1][1]}' if False else ('f%s' % (k[1],)), n) if k[0] == 'face' else (k[0] if k[0] != 'edge' else k[1], n) for k, n in runs]


def sweep(trace, rows_fraction, x0=None, x1=None, step=1, pause=0.06, y=None):
    """One sweep along a horizontal line of the viewport; returns the frames of the trace written during it."""
    p = probe()
    vx, vy, vw, vh = p["viewport"]
    y = int(vy + vh * rows_fraction) if y is None else y
    xa = int(vx + vw * 0.05) if x0 is None else x0
    xb = int(vx + vw * 0.95) if x1 is None else x1
    move(xa, y)
    time.sleep(0.4)
    n0 = len(read_trace(trace))
    x = xa
    while x <= xb:
        xtst.XTestFakeMotionEvent(D, 0, x, y, 0)
        x11.XFlush(D)
        time.sleep(pause)
        x += step
    time.sleep(0.5)
    rows = read_trace(trace)[n0:]
    return rows, y


def sweep_and_check(trace, fractions, label, **kw):
    for fr in fractions:
        rows, y = sweep(trace, fr, **kw)
        fl = flickers(rows)
        faces = sorted({key(r) for r in rows if key(r)[0] == "face"})
        print(f"{label} line y={y}: {len(rows)} frames, {len(faces)} faces lit, flickers {fl[:6]}")
        check(len(rows) > 20, f"{label} y={y}: the frames were traced")
        check(not fl, f"{label} y={y}: the lit face goes out and comes back {len(fl)} times: {fl[:4]}")

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""One run of the round of Pull and cuts (R3-5) in the real window, driven by the mouse and the keyboard like a person (started by run.py inside Xvfb).
The run (ROUND_CASE, a JSON from cases.py) draws its sketch in the window, makes its operations with the tool Pull and writes what it saw into
ROUND_OUT: for every operation what was under the pointer, the arrow, the mode in the panel, the status line, what stayed on the screen after it, the
volumes against the expected ones and a screenshot; at the end the validity of the bodies and the volume of a fine triangle mesh (the file saved with
Ctrl+S, read by the command line of the same program) and whether one Undo per operation gives back the state before it."""
import json, math, os, struct, subprocess, sys, time

import re
from collections import deque

import cases
from guitest import (probe, settle, click, right_click, move, key, type_text, steady, scroll, focus_app_window, screen, D, x11)

CASE = json.load(open(os.environ["ROUND_CASE"]))
OUT = os.environ["ROUND_OUT"]
SHOTS = os.environ["ROUND_SHOTS"]
BIN = os.environ["ROLIDIUM_APP_BIN"]
MODEL = os.environ["ROLIDIUM_MODEL"]
WORK = os.environ["ROLIDIUM_WORK"]
REL = 2e-6       # the kernel volume against the formula (relative)
MESH_REL = 5e-4  # the volume of the triangle mesh (deviation 0.001 mm) against the formula

res = dict(id=CASE["id"], scenario=CASE["scenario"], variant=CASE.get("variant", ""), ops=[], sketch=[], problems=[], shots=[])


def problem(text):
    res["problems"].append(text)
    print("PROBLEM:", text, flush=True)


def save_result():
    res["verdict"] = "pro\u0161lo" if not res["problems"] else "chyba"
    with open(OUT, "w") as f:
        json.dump(res, f, ensure_ascii=False, indent=1)


def shot(name):
    time.sleep(0.4)
    path = os.path.join(SHOTS, f"{CASE['id']}-{name}.png")
    subprocess.run(["import", "-window", "root", path], check=False)
    res["shots"].append(path)
    return path


def wait(pred, what, timeout=30.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        p = probe()
        if pred(p):
            return p
        time.sleep(0.15)
    problem(f"waited in vain {timeout:.0f} s for: {what}")
    return probe()


def bodies(p):
    return sorted(((b["volume"], b["faces"], tuple(b["bbox"] or ())) for b in p["bodies"] if b["visible"]), key=lambda t: t[0])


def same_bodies(a, b, tol=0.01):
    if len(a) != len(b):
        return False
    for (va, fa, ba), (vb, fb, bb) in zip(a, b):
        if abs(va - vb) > tol + 1e-6 * abs(va) or fa != fb or len(ba) != len(bb) or any(abs(x - y) > 0.01 for x, y in zip(ba, bb)):
            return False
    return True


def leftovers(p):
    """What a finished operation must not leave on the screen."""
    e = p["extra"]
    left = []
    if "pull_arrow" in p["widgets"]:
        left.append("the arrow of the pull")
    if p.get("panel_title"):
        left.append(f"the panel '{p['panel_title']}'")
    if e.get("up_to"):
        left.append("Up to waits")
    if e.get("pull_active"):
        left.append("a pull being dragged")
    if e.get("preview_mesh") or e["tool_state"].get("preview"):
        left.append("a preview")
    return left


def fit_view():
    for _ in range(4):
        d0 = probe()["extra"]["camera_distance"]
        click(*screen(probe(), "fit_all"))
        p = settle(1.0)
        if abs(p["extra"]["camera_distance"] - d0) > 1e-3:
            return
    # it may have been fitted already


def stl_volume(path):
    with open(path, "rb") as f:
        data = f.read()
    n = struct.unpack("<I", data[80:84])[0]
    v = 0.0
    for i in range(n):
        o = 84 + i * 50
        a = struct.unpack("<3f", data[o + 12:o + 24])
        b = struct.unpack("<3f", data[o + 24:o + 36])
        c = struct.unpack("<3f", data[o + 36:o + 48])
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    return v


def draw_sketch():
    for i, s in enumerate(CASE["sketch"]):
        rec = dict(kind=s["kind"])
        if s["kind"] == "sketch_face":
            if s.get("zoom"):
                scroll(4, *screen(probe(), f"s{i}"))
                settle(0.8)
            x, y = screen(probe(), f"s{i}")
            move(x, y)
            time.sleep(0.5)
            q = probe()
            rec["hover"] = q["hover"]
            click(x, y)
            q = settle(0.4)
            rec["selected"] = q["selection"]
            key("k")
            q = settle(0.6)
            if q["extra"]["sketch_plane"] is None:
                # the click took something else than the face (a region of a sketch lying on it): K asks for the face ("Kliknete na plochu, kam kreslit")
                rec["k_asked"] = q["status"] + " | " + str(q["hint"])
                click(x, y)
            p = wait(lambda q: q["extra"]["sketch_plane"] is not None, "the sketch on the face is open", 15)
            rec["plane"] = p["extra"]["sketch_plane"]
            rec["status"] = p["status"]
            if s.get("offset"):
                o0 = p["extra"]["sketch_plane"]["origin"]
                click(*screen(probe(), "sketch_offset"))
                settle(0.2)
                key("a", ctrl=True)
                type_text(s["offset"])
                key("Return")
                p = wait(lambda q: q["extra"]["sketch_plane"] and q["extra"]["sketch_plane"]["origin"] != o0, "the plane of the sketch moved by the offset", 10)
                rec["plane_offset"] = p["extra"]["sketch_plane"]
                n = p["extra"]["sketch_plane"]["normal"]
                o1 = p["extra"]["sketch_plane"]["origin"]
                moved = sum((a - b) * c for a, b, c in zip(o1, o0, n))
                rec["offset_moved"] = round(moved, 4)
                # (the probe gives the plane rounded to 0.001: on a turned body the distance is known to about 0.005)
                if abs(moved - float(s["offset"])) > 0.005:
                    problem(f"the plane of the sketch moved by {moved} instead of {s['offset']}")
        elif s["kind"] == "circle":
            n0 = sum(len(sk["circles"]) for sk in probe()["sketches"])
            key("c")
            settle(0.3)
            x, y = steady(f"s{i}")
            move(x, y)
            p = settle(0.6)
            rec["snap"] = p["extra"]["snap"]
            if s.get("snap") and (not p["extra"]["snap"] or p["extra"]["snap"]["label"] != s["snap"]):
                problem(f"the centre of the circle did not snap to '{s['snap']}': {p['extra']['snap']}")
            click(x, y)
            settle(0.4)
            type_text(s["d"])
            key("Return")
            p = wait(lambda q: sum(len(sk["circles"]) for sk in q["sketches"]) > n0, "the circle is drawn", 10)
            cs = [c for sk in p["sketches"] for c in sk["circles"]]
            rec["circle"] = cs[-1] if cs else None
            if cs and abs(cs[-1]["r"] * 2 - float(s["d"])) > 1e-9:
                problem(f"the circle has the diameter {cs[-1]['r'] * 2}, not {s['d']}")
        elif s["kind"] == "rect":
            key("r")
            settle(0.3)
            x, y = steady(f"s{i}")
            move(x, y)
            p = settle(0.6)
            rec["snap"] = p["extra"]["snap"]
            if s.get("snap") and (not p["extra"]["snap"] or s["snap"] not in p["extra"]["snap"]["label"]):
                problem(f"the corner of the rectangle did not snap to '{s['snap']}': {p['extra']['snap']}")
            click(x, y)
            settle(0.4)
            move(*screen(probe(), f"w{i}"))
            settle(0.3)
            type_text(s["w"])
            key("Tab")
            type_text(s["h"])
            key("Return")
            p = settle(0.6)
            rec["entities"] = p["extra"]["sketch_entities"]
            m = re.findall(r"Rect \{ a: DVec2\(([-0-9.e]+), ([-0-9.e]+)\), b: DVec2\(([-0-9.e]+), ([-0-9.e]+)\) \}", str(rec["entities"]))
            if m:
                DRAWN["rect"] = [float(v) for v in m[-1]]
                DRAWN["plane"] = p["extra"]["sketch_plane"]
        elif s["kind"] == "star":
            click(*screen(probe(), "tb_shapes"))
            settle(0.4)
            click(*screen(probe(), "tb_shape_star"))
            settle(0.3)
            for f, v in (("shape_tips", s["tips"]), ("shape_outer", s["outer"]), ("shape_inner", s["inner"]), ("shape_angle", s["angle"])):
                click(*screen(probe(), f))
                settle(0.2)
                key("a", ctrl=True)
                type_text(v)
                settle(0.2)
            click(*steady(f"s{i}"))
            settle(0.8)
            key("Escape")
            settle(0.3)
            key("Escape")
            p = settle(0.3)
            rec["entities"] = p["extra"]["sketch_entities"]
        res["sketch"].append(rec)
    if CASE["sketch"]:
        shot("0-sketch")


DRAWN = {}


def first_axis(n):
    """The first axis of a sketch plane by the rule of D175 (rolidium_sketch::PlaneDef::from_face), written again here for the check of a rectangle drawn on a
    turned face: on a level plane the world X, else the projection of the world X or Y whichever is longer (X when alike), turned so that the second axis points up."""
    dot = lambda a, b: sum(a[i] * b[i] for i in range(3))
    cross = lambda a, b: (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    if abs(n[2]) > 1 - 1e-9:
        return (1.0, 0.0, 0.0), cross(n, (1.0, 0.0, 0.0))
    px = tuple(e - n[i] * n[0] for i, e in enumerate((1.0, 0.0, 0.0)))
    py = tuple(e - n[i] * n[1] for i, e in enumerate((0.0, 1.0, 0.0)))
    lx, ly = dot(px, px) ** 0.5, dot(py, py) ** 0.5
    x = tuple(c / lx for c in px) if lx >= ly - 1e-9 else tuple(c / ly for c in py)
    y = cross(n, x)
    if y[2] < 0:
        x = tuple(-c for c in x)
        y = cross(n, x)
    return x, y


def clip_poly(subject, clip):
    """Sutherland-Hodgman: the part of the polygon `subject` inside the convex polygon `clip` (both counterclockwise)."""
    out = list(subject)
    for i in range(len(clip)):
        a, b = clip[i], clip[(i + 1) % len(clip)]
        inside = lambda p: (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0
        def cut(p, q):
            d1 = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            d2 = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
            t = d1 / (d1 - d2)
            return (p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1]))
        inp, out = out, []
        for j in range(len(inp)):
            p, q = inp[j], inp[(j + 1) % len(inp)]
            if inside(q):
                if not inside(p):
                    out.append(cut(p, q))
                out.append(q)
            elif inside(p):
                out.append(cut(p, q))
        if not out:
            return []
    return out


def area(poly):
    return abs(sum(poly[i][0] * poly[(i + 1) % len(poly)][1] - poly[(i + 1) % len(poly)][0] * poly[i][1] for i in range(len(poly)))) / 2


def pieces(face, quad, h=0.1):
    """The areas of the pieces of the face (a rectangle) left outside the quad, on a raster of h mm, largest first."""
    xs = [p[0] for p in face]
    ys = [p[1] for p in face]
    x0, y0 = min(xs), min(ys)
    nx, ny = int(round((max(xs) - x0) / h)), int(round((max(ys) - y0) / h))
    inq = lambda x, y: all((quad[(i + 1) % 4][0] - quad[i][0]) * (y - quad[i][1]) - (quad[(i + 1) % 4][1] - quad[i][1]) * (x - quad[i][0]) >= 0 for i in range(4))
    free = [[not inq(x0 + (i + 0.5) * h, y0 + (j + 0.5) * h) for j in range(ny)] for i in range(nx)]
    seen = [[False] * ny for _ in range(nx)]
    out = []
    for i in range(nx):
        for j in range(ny):
            if free[i][j] and not seen[i][j]:
                n, dq = 0, deque([(i, j)])
                seen[i][j] = True
                while dq:
                    a, b = dq.popleft()
                    n += 1
                    for c, d in ((a + 1, b), (a - 1, b), (a, b + 1), (a, b - 1)):
                        if 0 <= c < nx and 0 <= d < ny and free[c][d] and not seen[c][d]:
                            seen[c][d] = True
                            dq.append((c, d))
                out.append(n * h * h)
    return sorted(out, reverse=True)


def rect_quad(c):
    """The rectangle as drawn (DRAWN), in the coordinates of the body at the origin (x, y on its top face), counterclockwise."""
    moved = CASE.get("moved", False)
    n = cases.rotate((0.0, 0.0, 1.0), moved)
    xa, ya = first_axis(n)
    ax, ay, bx, by = DRAWN["rect"]
    top = cases.transform((0.0, 0.0, c["height"]), moved)
    org = tuple(n[i] * sum(n[j] * top[j] for j in range(3)) for i in range(3))
    to3 = lambda u, v: tuple(org[i] + u * xa[i] + v * ya[i] for i in range(3))
    quad = [cases.untransform(to3(u, v), moved)[:2] for u, v in ((ax, ay), (bx, ay), (bx, by), (ax, by))]
    if sum(quad[i][0] * quad[(i + 1) % 4][1] - quad[(i + 1) % 4][0] * quad[i][1] for i in range(4)) < 0:
        quad.reverse()
    return quad


def clip_expect(o, rec):
    """The volumes a cut of the rectangle as drawn leaves (a rectangle drawn on a turned face follows the axes of D175, not the edges of the face): the rectangle
    in the coordinates of the body, clipped to the top face of each body (exact), times the depth; a cut through the whole height leaves the pieces of the face
    outside the rectangle (counted on a raster of 0.1 mm, their volumes scaled to the exact total)."""
    c = o["clip"]
    moved = CASE.get("moved", False)
    n = cases.rotate((0.0, 0.0, 1.0), moved)
    xa, ya = first_axis(n)
    pl = DRAWN.get("plane") or {}
    if pl.get("x_dir") and max(abs(xa[i] - pl["x_dir"][i]) for i in range(3)) > 0.002:
        problem(f"the axes of the sketch plane {pl.get('x_dir')} are not those of D175 {xa}")
    quad = rect_quad(c)
    vols, areas = [], []
    for face in c["faces"]:
        fa = area(face)
        cut = area(clip_poly(face, quad))
        areas.append(round(cut, 6))
        left = (fa - cut) * c["height"] if c["depth"] >= c["height"] else fa * c["height"] - cut * c["depth"]
        if c["depth"] >= c["height"]:
            ps = pieces(face, quad)
            s = sum(ps)
            vols += [left * p / s for p in ps if p * c["height"] > 0.5]
        else:
            vols.append(left)
    rec["clip"] = dict(quad=quad, cut_areas=areas, expect=[round(v, 3) for v in vols])
    return vols


def repair_faces():
    """"Opravit plochy" from the menu of the body under the point "repair" (S10), before the sketch."""
    p = probe()
    v0 = sorted(b["volume"] for b in p["bodies"])
    status0 = p["status"]
    # the menu of the body: a right click on a face of it (on an edge the menu of the edge comes)
    for name in [n for n in ("repair", "repair_1", "repair_2", "repair_3") if n in probe()["points"]]:
        right_click(*steady(name))
        q = settle(0.6)
        if "ctx_repair_faces" in q.get("widgets", {}):
            break
        key("Escape")
        settle(0.4)
    shot("0r-menu")
    click(*steady("ctx_repair_faces"))
    p = wait(lambda q: not q["busy"] and q["status"] != status0, "the repair", 300)
    res["repair"] = dict(status=p["status"], error=p["status_error"], before=v0, after=sorted(b["volume"] for b in p["bodies"]),
                         faces=[b["faces"] for b in p["bodies"]])
    if p["status_error"]:
        problem(f"the repair says an error: {p['status']}")
    shot("0r-repaired")
    key("Escape")
    settle(0.4)


def clip_target(k, o):
    """The point on the screen of the middle of the rectangle as drawn, clipped to the first face (the region is clicked there): the plane of the face is mapped
    to the screen by the four corners of the face (a homography), the middle is the centroid of the clipped polygon."""
    import numpy as np
    c = o["clip"]
    q = probe()
    src = c["faces"][0]
    dst = [screen(q, f"h{k}_{j}") for j in range(len(src))]
    a = []
    b = []
    for (x, y), (u, v) in zip(src, dst):
        a.append([x, y, 1, 0, 0, 0, -u * x, -u * y])
        b.append(u)
        a.append([0, 0, 0, x, y, 1, -v * x, -v * y])
        b.append(v)
    h = np.linalg.lstsq(np.array(a, float), np.array(b, float), rcond=None)[0]
    poly = clip_poly(src, rect_quad(c))
    n = len(poly)
    ar = sum(poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1] for i in range(n)) / 2
    cx = sum((poly[i][0] + poly[(i + 1) % n][0]) * (poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1]) for i in range(n)) / (6 * ar)
    cy = sum((poly[i][1] + poly[(i + 1) % n][1]) * (poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1]) for i in range(n)) / (6 * ar)
    w = h[6] * cx + h[7] * cy + 1
    return (int(round((h[0] * cx + h[1] * cy + h[2]) / w)), int(round((h[3] * cx + h[4] * cy + h[5]) / w))), (cx, cy)


def run_op(k, o):
    rec = dict(k=k, kind=o["kind"], mode=o["mode"], depth=o["depth"], before=o["before"], formula=o["formula"])
    expect = o["expect"] if isinstance(o["expect"], list) else [o["expect"]]
    if o.get("clip") and DRAWN.get("rect"):
        expect = clip_expect(o, rec)
        o = dict(o, count=len(expect), formula="V - A*d, A = the area of the rectangle as drawn (axes of D175) clipped to the top face, d the depth; "
                 "the pieces of a cut through counted on a raster")
    rec["expect"] = expect
    p = probe()
    rec["tool_before"] = p["tool"]
    if k == 0 or o["before"] == "select":
        if o["before"] == "select":
            key("s")
            p = settle(0.4)
            rec["tool_select"] = p["tool"]
            if p["tool"] != "Select":
                problem(f"op {k + 1}: S did not choose Select: {p['tool']}")
        key("p")
        p = settle(0.5)
        if k == 0:
            time.sleep(1.0)
            rec["camera_after_sketch"] = probe()["extra"]["camera_distance"]
    rec["tool"] = p["tool"]
    if p["tool"] != "Pull":
        problem(f"op {k + 1}: the tool is {p['tool']}, not Pull")
    rec["hint_tool"] = p["hint"]
    state0 = bodies(p)
    status0 = p["status"]
    if o.get("view"):
        # the target is hidden in the default view (the floor of a narrow pocket): the view a person turns to
        click(*screen(probe(), f"view_{o['view']}"))
        settle(1.2)
        rec["view"] = o["view"]
    steady(f"t{k}")
    want_n = o.get("normal_world")
    want_a = o.get("area")
    names = [f"t{k}"] + ([f"t{k}_{j}" for j in range(10)] if o["kind"] == "face" else [])
    tries = 0
    for name in names:
        q = probe()
        if name not in q["points"]:
            continue
        x, y = screen(q, name)
        if o.get("clip") and DRAWN.get("rect") and o["kind"] == "region":
            (x, y), mid = clip_target(k, o)
            rec["clip_target"] = [round(mid[0], 3), round(mid[1], 3)]
        move(x, y)
        time.sleep(0.6)
        q = probe()
        rec["hover"] = q["hover"]
        rec["hover_obj"] = q["hover_obj"]
        tries += 1
        # the face of the target: a point round it whose face under the pointer has the normal of the target (an edge near the point wins the pick, and a
        # face deep in a pocket may be hidden by its wall), and after the click the area of the target
        if o["kind"] == "face" and want_n and not (q["hover_obj"] is None and q["hover"] and q["hover"].get("normal")
                                                    and sum(a * b for a, b in zip(q["hover"]["normal"], want_n)) > 0.999):
            continue
        click(x, y)
        p = settle(0.6)
        if o["kind"] == "face" and want_a and not (p["face"] and abs(p["face"]["area"] - want_a) <= 0.005 * want_a):
            rec.setdefault("wrong_faces", []).append(p["face"])
            continue
        break
    else:
        problem(f"op {k + 1}: the target face was not found under the pointer (last {q['hover']})")
        rec["target_tries"] = tries
        key("Escape")
        settle(0.4)
        return rec
    rec["target_tries"] = tries
    e = p["extra"]
    rec["regions_selected"] = e["regions_selected"]
    rec["selection"] = p["selection"]
    rec["arrow"] = "pull_arrow" in p["widgets"]
    rec["panel_title"] = p["panel_title"]
    rec["panel"] = p["panel"]
    rec["mode_shown"] = e["pull_mode"]
    rec["props"] = e.get("props")
    rec["status_selected"] = p["status"]
    if o["kind"] == "region" and not e["regions_selected"]:
        problem(f"op {k + 1}: the click did not choose a region of the sketch (hover {q['hover']} {q['hover_obj']})")
    if o["kind"] == "face" and not p["selection"]:
        problem(f"op {k + 1}: the click did not choose a face (hover {q['hover']})")
    if not rec["arrow"]:
        problem(f"op {k + 1}: no arrow of the pull after the choice")
    if o["mode"] != "auto":
        click(*screen(p, f"pull_mode_{o['mode']}"))
        p = settle(0.4)
        rec["mode_chosen"] = p["extra"]["pull_mode"]
        if p["extra"]["pull_mode"].lower() != o["mode"]:
            problem(f"op {k + 1}: the mode in the panel is {p['extra']['pull_mode']} after a click on {o['mode']}")
    elif e["pull_mode"] != "Auto":
        if k > 0 and CASE["ops"][k - 1]["mode"] != "auto" and o["before"] == "none":
            # the mode chosen for the operation before stays in the tool (the label at the pointer says "[Pridat]"): a person switches back to Auto
            rec["mode_kept"] = e["pull_mode"]
            click(*screen(p, "pull_mode_auto"))
            p = settle(0.4)
            if p["extra"]["pull_mode"] != "Auto":
                problem(f"op {k + 1}: the mode in the panel is {p['extra']['pull_mode']} after a click on Auto")
        else:
            problem(f"op {k + 1}: the mode is {e['pull_mode']}, not Auto")
    shot(f"{k + 1}a-chosen")
    if o["depth"] == "upto":
        # the target (the bottom) is out of the view after the sketch: the whole model into the view first, as a person does
        click(*screen(probe(), "fit_all"))
        settle(1.2)
        key("u")
        p = settle(0.5)
        rec["upto_hint"] = p["hint"]
        if not p["extra"]["up_to"]:
            problem(f"op {k + 1}: U did not start Up to")
        hit = None
        vp = probe()["viewport"]

        def inside(q, name):
            x, y = screen(q, name)
            return vp[0] + 5 < x < vp[0] + vp[2] - 5 and vp[1] + 5 < y < vp[1] + vp[3] - 5
        if not any(inside(probe(), f"u{k}_{j}") for j in range(len(o["upto"]))):
            # the target is off the screen: the whole model into the view, as a person does (Up to keeps waiting)
            rec["upto_fit"] = True
            click(*screen(probe(), "fit_all"))
            settle(1.0)
        for j in range(len(o["upto"])):
            if not inside(probe(), f"u{k}_{j}"):
                continue
            x, y = screen(probe(), f"u{k}_{j}")
            move(x, y)
            time.sleep(0.5)
            q = probe()
            if (q["hover_obj"] or "").startswith("Edge"):
                hit = (x, y, q["hover_obj"])
                break
        rec["upto_target"] = hit and hit[2]
        if not hit:
            problem(f"op {k + 1}: no point of the target edge is under the pointer")
            key("Escape")
            return rec
        click(hit[0], hit[1])
    else:
        type_text(o["depth"])
        p = settle(0.5)
        rec["typed"] = p["extra"]["pull_typed"]
        rec["distance_shown"] = p["extra"]["pull_distance"]
        rec["preview"] = bool(p["extra"]["preview_mesh"] or p["extra"]["preview_triangles"])
        shot(f"{k + 1}b-typed")
        key("Return")
    time.sleep(0.6)
    t0 = time.time()
    p = wait(lambda q: not q["busy"], "the operation ends", 240)
    rec["seconds"] = round(time.time() - t0, 2)
    p = settle(1.2)
    if "status_action" in p["widgets"] and o.get("accept_offer"):
        # the offer of the status line (D178 "Srovnat na hranu"): a person reads it and presses the button
        rec["offer"] = p["status"]
        shot(f"{k + 1}d-offer")
        click(*screen(p, "status_action"))
        time.sleep(0.6)
        p = wait(lambda q: not q["busy"] and q["status"] != rec["offer"], "the offer is made", 240)
        p = settle(1.2)
    rec["status"] = p["status"]
    rec["status_error"] = p["status_error"]
    rec["tool_after"] = p["tool"]
    vols = sorted(b["volume"] for b in p["bodies"] if b["visible"])
    rec["volumes"] = vols
    rec["display_volumes"] = sorted(d["volume"] for d in p["display"])
    rec["left"] = leftovers(p)
    if o["kind"] == "face":
        # the pulled face stays selected so that it can be pulled on (the program says so: "Re-selects the pulled face after a successful face pull")
        rec["face_kept"] = [x for x in rec["left"] if x == "the arrow of the pull" or x.startswith("the panel")]
        rec["left"] = [x for x in rec["left"] if x not in rec["face_kept"]]
    rec["state_before"] = state0
    rec["state_after"] = bodies(p)
    rec["shot"] = shot(f"{k + 1}c-after")
    if p["status_error"]:
        problem(f"op {k + 1}: the status line says an error: {p['status']}")
    if o.get("status_has") and o["status_has"] not in p["status"]:
        problem(f"op {k + 1}: the status line does not say '{o['status_has']}': {p['status']}")
    if len(vols) != o["count"]:
        problem(f"op {k + 1}: {len(vols)} bodies instead of {o['count']}")
    if o.get("clip") and abs(sum(vols) - sum(expect)) > max(0.01, REL * sum(expect)):
        problem(f"op {k + 1}: the total volume {sum(vols):.3f} instead of {sum(expect):.3f} ({o['formula']})")
    for got, want in zip(vols, sorted(expect)):
        if abs(got - want) > (max(0.5, 0.01 * want) if o.get("clip") else max(0.01, REL * want)):
            problem(f"op {k + 1}: the volume {got:.3f} instead of {want:.3f} ({o['formula']})")
    if rec["left"]:
        problem(f"op {k + 1}: left on the screen after the operation: {', '.join(rec['left'])}")
    rec["changed"] = not same_bodies(state0, bodies(p))
    if status0 == p["status"] and not rec["changed"]:
        problem(f"op {k + 1}: nothing changed and the status line says nothing new")
    return rec


def main():
    focus_app_window()
    p = wait(lambda q: len(q["bodies"]) == CASE["bodies"] and not q["busy"], "the bodies are shown", 90)
    res["start_status"] = p["status"]
    res["v0"] = sorted(b["volume"] for b in p["bodies"])
    fit_view()
    res["camera_fitted"] = probe()["extra"]["camera_distance"]
    if CASE.get("repair"):
        repair_faces()
    draw_sketch()
    for k, o in enumerate(CASE["ops"]):
        r = run_op(k, o)
        res["ops"].append(r)
        save_result()
        if r.get("status_error") or "volumes" not in r:
            break
    # the faces made by the cut square to the chamfer (S8): the floor of the pocket faces along the normal of the chamfer
    if CASE.get("floor_normal") and len(res["ops"]) == 1 and res["ops"][0].get("volumes"):
        move(*steady("floor"))
        time.sleep(0.5)
        h = probe()["hover"]
        res["floor_hover"] = h
        want = res["sketch"][0].get("plane", {}).get("normal")
        if h and want and sum(a * b for a, b in zip(h["normal"], want)) < 0.999:
            problem(f"the floor of the cut is not square to the chamfer: its normal {h['normal']}, the chamfer {want}")
    key("Escape")
    settle(0.3)
    # validity and the volume of a fine triangle mesh, from the file the window saves
    key("s", ctrl=True)
    p = wait(lambda q: "Ulo\u017eeno" in q["status"] or "Saved" in q["status"], "the file is saved", 30)
    res["save_status"] = p["status"]
    stl = os.path.join(WORK, "result.stl")
    out = subprocess.run([BIN, "cli", "exec", "info", f"export-stl {stl} --deviation 0.001 --angle 2", "--file", MODEL], capture_output=True, text=True, timeout=300)
    res["info"] = [l for l in out.stdout.splitlines() if l.startswith("body ")]
    res["valid"] = all(l.endswith("valid true") for l in res["info"]) and bool(res["info"])
    if not res["valid"]:
        problem(f"the saved bodies are not all valid: {res['info']} {out.stderr[-300:]}")
    if os.path.exists(stl) and res["ops"] and res["ops"][-1].get("volumes"):
        mv = stl_volume(stl)
        res["mesh_volume"] = round(mv, 3)
        want = sum(res["ops"][-1]["expect"]) if len(res["ops"][-1]["expect"]) > 1 or CASE["ops"][-1]["count"] == 1 else res["ops"][-1]["expect"][0] * CASE["ops"][-1]["count"]
        if len(res["ops"][-1]["expect"]) == 1 and CASE["ops"][-1]["count"] > 1:
            want = res["ops"][-1]["expect"][0] * CASE["ops"][-1]["count"]
        res["mesh_expect"] = round(want, 3)
        if abs(mv - want) > MESH_REL * want:
            problem(f"the volume of the triangle mesh {mv:.3f} differs from the expected {want:.3f} by more than {MESH_REL * 100:.2f} %")
    # one Undo per operation gives back the state before it
    res["undo"] = []
    for r in reversed(res["ops"]):
        if "state_before" not in r or not r.get("changed"):
            continue
        key("z", ctrl=True)
        want = [tuple(x) if isinstance(x, list) else x for x in r["state_before"]]
        q = wait(lambda q: not q["busy"] and same_bodies(bodies(q), want), f"one Undo gives back the state before op {r['k'] + 1}", 30)
        ok = same_bodies(bodies(q), want)
        res["undo"].append(dict(k=r["k"], ok=ok, status=q["status"]))
        if not ok:
            problem(f"Undo after op {r['k'] + 1} gave {bodies(q)}, not {want}")
            break
    shot("9-undone")
    save_result()


try:
    main()
except Exception as ex:  # a failed run is a result too: what happened is written
    import traceback
    problem(f"the run stopped: {ex!r} {traceback.format_exc()[-600:]}")
    try:
        shot("x-stopped")
    except Exception:
        pass
save_result()
print("RESULT", res["id"], res["verdict"], res["problems"], flush=True)

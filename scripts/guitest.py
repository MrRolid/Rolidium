#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Helpers for the scripted window tests (scripts/gui-tests.sh): they drive the real Rolidium window with synthetic X11 mouse and keyboard events
(XTest, inside Xvfb) and read what the program says about itself from the probe file (ROLIDIUM_PROBE, see crates/rolidium-app/src/app/probe.rs):
where points of the model are on the screen, the status line, the bodies with their volumes and holes, the links, the live distances.
Every test saves screenshots into the directory given as GUI_SHOTS (target/gui-shots) and exits with 1 if a check failed."""
import ctypes, json, math, os, subprocess, sys, time

SHOTS = os.environ.get("GUI_SHOTS", "target/gui-shots")
PROBE = os.environ["ROLIDIUM_PROBE"]
os.makedirs(SHOTS, exist_ok=True)
x11 = ctypes.CDLL("libX11.so.6")
xtst = ctypes.CDLL("libXtst.so.6")
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XStringToKeysym.restype = ctypes.c_ulong
dpy = x11.XOpenDisplay(None)
assert dpy, "cannot open display"
D = ctypes.c_void_p(dpy)
_failures = []
_name = os.path.splitext(os.path.basename(sys.argv[0]))[0]


def sync(t=0.12):
    x11.XFlush(D)
    time.sleep(t)


# where the inside of the window begins on the screen (not at the corner when somebody draws a frame round it: Wine)
OFFSET = (0, 0)


def move(x, y):
    xtst.XTestFakeMotionEvent(D, 0, int(x) + OFFSET[0], int(y) + OFFSET[1], 0)
    sync()


def button(n, down):
    xtst.XTestFakeButtonEvent(D, n, 1 if down else 0, 0)
    sync()


def scroll(n, x=None, y=None):
    """The wheel: n steps (positive zooms in at the pointer)."""
    if x is not None:
        move(x, y)
        time.sleep(0.2)
    for _ in range(abs(n)):
        button(4 if n > 0 else 5, True)
        button(4 if n > 0 else 5, False)
        time.sleep(0.05)
    time.sleep(0.3)


def click(x=None, y=None):
    if x is not None:
        move(x, y)
        time.sleep(0.25)  # the program picks what is under the pointer one frame later
        if os.path.exists(PROBE):
            frames_pass(3)  # (on a busy machine a frame may take longer than that)
    button(1, True)
    button(1, False)
    time.sleep(0.25)


def right_click(x=None, y=None, shift=False):
    """A click of the right button (with Shift held when asked)."""
    if x is not None:
        move(x, y)
        time.sleep(0.25)
    sh = keycode("Shift_L")
    if shift:
        xtst.XTestFakeKeyEvent(D, sh, 1, 0)
        sync(0.1)
    button(3, True)
    button(3, False)
    if shift:
        xtst.XTestFakeKeyEvent(D, sh, 0, 0)
    sync(0.1)
    time.sleep(0.25)


def empty_point(p):
    """A place in the model area where there is nothing (near its top left corner)."""
    v = p["viewport"]
    return v[0] + 70, v[1] + 70


def frames_pass(n=2, limit=10.0):
    """Waits until the program drew `n` more frames (what was sent to it before was read by then, however slow the machine is)."""
    f0, t0 = probe()["frame"], time.time()
    while probe()["frame"] < f0 + n and time.time() - t0 < limit:
        time.sleep(0.02)


def ctrl_click(x=None, y=None):
    """A click with Ctrl held, as a hand does it: Ctrl is down before the button and is let go when the program has seen the click. (Pressed and released within one slow frame, Ctrl
    is up again when the program reads the click, and it is a plain click: t53 and t154 on a busy machine.)"""
    if x is not None:
        move(x, y)
        time.sleep(0.25)
        frames_pass()
    c = keycode("Control_L")
    xtst.XTestFakeKeyEvent(D, c, 1, 0)
    sync(0.1)
    frames_pass()
    button(1, True)
    button(1, False)
    frames_pass()
    xtst.XTestFakeKeyEvent(D, c, 0, 0)
    sync(0.1)
    frames_pass()
    time.sleep(0.25)


_presses = 0
_waits = []
_presses_base = None


def set_press_base(v):
    global _presses_base
    _presses_base = v


def fast_click(x, y):
    """The pointer goes to the place and the button is pressed and released at once, with no waiting for anything the program says; then the next two frames are
    waited for (the probe is written at every frame in ROLIDIUM_PROBE_IDLE mode, otherwise a fixed short time passes)."""
    global _presses
    _presses += 1   # the number of presses the program has to have seen when this click is handled
    f0 = None
    try:
        q = json.load(open(PROBE))
        f0 = q["frame"]
        if _presses_base is None:
            set_press_base(q.get("click_total", 0) - (_presses - 1))
    except Exception:
        pass
    xtst.XTestFakeMotionEvent(D, 0, int(x), int(y), 0)
    x11.XFlush(D)
    time.sleep(0.01)   # the motion reaches the window before the button does (10 ms: not a wait for any answer of the program)
    xtst.XTestFakeButtonEvent(D, 1, 1, 0)
    xtst.XTestFakeButtonEvent(D, 1, 0, 0)
    x11.XFlush(D)
    if f0 is None:
        time.sleep(0.15)
        return
    t0 = time.time()
    while time.time() - t0 < 30.0:
        time.sleep(0.004)
        try:
            q = json.load(open(PROBE))
            log = q.get("click_log") or [""]
            want = "press at Some((%s, %s))" % (round(x / q["ppp"]) + 0.0, round(y / q["ppp"]) + 0.0)
            if q["frame"] >= f0 + 3 and log[0].startswith(want):   # the newest press of the program is at the place of this click, and a frame came after it
                time.sleep(0.03)
                _waits.append(time.time() - t0)
                return
        except Exception:
            pass


def keycode(name):
    return x11.XKeysymToKeycode(D, ctypes.c_ulong(x11.XStringToKeysym(name.encode())))


def key(name, ctrl=False, shift=False):
    mods = [keycode(m) for m, on in (("Control_L", ctrl), ("Shift_L", shift)) if on]
    kc = keycode(name)
    for m in mods:
        xtst.XTestFakeKeyEvent(D, m, 1, 0)
    xtst.XTestFakeKeyEvent(D, kc, 1, 0)
    xtst.XTestFakeKeyEvent(D, kc, 0, 0)
    for m in mods:
        xtst.XTestFakeKeyEvent(D, m, 0, 0)
    sync(0.2)


def type_text(text):
    for ch in text:
        key({".": "period", ",": "comma", "-": "minus", " ": "space"}.get(ch, ch))


def drag(x0, y0, x1, y1, steps=14):
    move(x0, y0)
    time.sleep(0.2)
    f0 = probe()["frame"]
    button(1, True)
    # the press has to be seen by a frame of its own before the pointer moves away: a loaded program takes the press and the moves of 0.3 s in one frame, tests the arrow under the
    # pointer where it is by then (not where the press was) and takes the drag for nothing (t39 failed now and then for this reason)
    t_end = time.time() + 3.0
    while time.time() < t_end and probe()["frame"] <= f0:
        time.sleep(0.05)
    time.sleep(0.1)
    for i in range(1, steps + 1):
        move(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps)
    return lambda: button(1, False)


def focus_app_window():
    """No window manager runs in Xvfb, so give the program window the keyboard focus."""
    # the window has to be on the screen before it gets the focus (on a loaded machine it is not after a second: XSetInputFocus then fails with BadMatch and ends the test)
    t_end = time.time() + 90.0
    while time.time() < t_end:
        try:
            with open(PROBE) as f:
                if json.load(f).get("frame", 0) >= 2:
                    break
        except Exception:
            pass
        time.sleep(0.2)
    win = app_window()
    if win:
        x11.XSetInputFocus(D, ctypes.c_ulong(win), 2, 0)
        sync()


class WindowAttributes(ctypes.Structure):
    _fields_ = [("x", ctypes.c_int), ("y", ctypes.c_int), ("width", ctypes.c_int), ("height", ctypes.c_int), ("border", ctypes.c_int), ("depth", ctypes.c_int),
                ("visual", ctypes.c_void_p), ("root", ctypes.c_ulong), ("class_", ctypes.c_int), ("bit_gravity", ctypes.c_int), ("win_gravity", ctypes.c_int),
                ("backing_store", ctypes.c_int), ("planes", ctypes.c_ulong), ("pixel", ctypes.c_ulong), ("save_under", ctypes.c_int), ("colormap", ctypes.c_ulong),
                ("installed", ctypes.c_int), ("map_state", ctypes.c_int), ("rest", ctypes.c_long * 16)]


def app_window():
    """The window of the program: the last child of the root window (no window manager runs in Xvfb)."""
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    root = x11.XDefaultRootWindow(D)
    r, p = ctypes.c_ulong(), ctypes.c_ulong()
    kids = ctypes.POINTER(ctypes.c_ulong)()
    n = ctypes.c_uint()
    x11.XQueryTree(D, ctypes.c_ulong(root), ctypes.byref(r), ctypes.byref(p), ctypes.byref(kids), ctypes.byref(n))
    # (Wine has windows of its own that are not on the screen: the last one that is, and is not a point)
    for i in reversed(range(n.value)):
        a = WindowAttributes()
        if x11.XGetWindowAttributes(D, ctypes.c_ulong(kids[i]), ctypes.byref(a)) and a.map_state == 2 and a.width > 100:
            return kids[i]
    return None


def close_app_window():
    """Asks the window to close, as the close button of a window manager does (WM_DELETE_WINDOW)."""

    class ClientMessage(ctypes.Structure):
        _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int), ("display", ctypes.c_void_p), ("window", ctypes.c_ulong),
                    ("message_type", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long * 5)]

    class Event(ctypes.Union):
        _fields_ = [("xclient", ClientMessage), ("pad", ctypes.c_long * 24)]

    win = app_window()
    x11.XInternAtom.restype = ctypes.c_ulong
    ev = Event()
    ev.xclient.type = 33  # ClientMessage
    ev.xclient.window = win
    ev.xclient.message_type = x11.XInternAtom(D, b"WM_PROTOCOLS", 0)
    ev.xclient.format = 32
    ev.xclient.data[0] = x11.XInternAtom(D, b"WM_DELETE_WINDOW", 0)
    x11.XSendEvent(D, ctypes.c_ulong(win), 0, 0, ctypes.byref(ev))
    x11.XFlush(D)


def app_pid():
    """The number of the process of the program (the window of the test)."""
    out = subprocess.run(["pgrep", "-xf", os.environ["ROLIDIUM_APP_BIN"] + " " + os.environ["ROLIDIUM_MODEL"]], capture_output=True, text=True).stdout.split()
    return int(out[0]) if out else None


def children_of(pid):
    """The children of the process `pid`: (number, state, command line); the state 'Z' is a child that ended and whose end was not collected."""
    out = []
    for d in os.listdir("/proc"):
        if not d.isdigit():
            continue
        try:
            stat = open(f"/proc/{d}/stat").read()
        except OSError:
            continue
        rest = stat.rsplit(") ", 1)[1].split()
        if int(rest[1]) == pid:
            try:
                cmd = open(f"/proc/{d}/cmdline", "rb").read().replace(b"\0", b" ").decode(errors="replace").strip()
            except OSError:
                cmd = ""
            out.append((int(d), rest[0], cmd))
    return out


def resize_app_window(w, h):
    """No window manager runs in Xvfb: a maximised window is the window made as large as the screen (at its top left corner)."""
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    root = x11.XDefaultRootWindow(D)
    r, p = ctypes.c_ulong(), ctypes.c_ulong()
    kids = ctypes.POINTER(ctypes.c_ulong)()
    n = ctypes.c_uint()
    x11.XQueryTree(D, ctypes.c_ulong(root), ctypes.byref(r), ctypes.byref(p), ctypes.byref(kids), ctypes.byref(n))
    if n.value:
        x11.XMoveResizeWindow(D, ctypes.c_ulong(kids[n.value - 1]), 0, 0, ctypes.c_uint(w), ctypes.c_uint(h))
        sync(0.5)


def probe():
    for _ in range(60):
        try:
            with open(PROBE) as f:
                return json.load(f)
        except Exception:
            time.sleep(0.1)
    raise RuntimeError("the program does not write the probe file")


def settle(seconds=0.5):
    """Waits until the program has drawn a few more frames and is not computing."""
    time.sleep(seconds)
    f0 = probe()["frame"]
    for _ in range(100):
        p = probe()
        if p["frame"] > f0 + 1 and not p["busy"]:
            return p
        time.sleep(0.1)
    return probe()


def wait_for(pred, what, timeout=15.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        p = probe()
        v = pred(p)
        if v:
            return p
        time.sleep(0.15)
    check(False, f"waited for: {what}")
    return probe()


def screen(p, name):
    """The position of a named point of the model, or of a widget, as given by the probe."""
    v = p["points"].get(name) or p["widgets"].get(name)
    if not v:
        raise RuntimeError(f"the probe does not know '{name}' (points: {list(p['points'])}, widgets: {list(p['widgets'])})")
    return v


def shot(name):
    time.sleep(0.5)
    path = f"{SHOTS}/{_name}-{name}.png"
    subprocess.run(["import", "-window", "root", path], check=True)
    print("shot", path)


def pixel(name, x, y):
    """The colour (r, g, b) of a pixel of a screenshot made by shot(name)."""
    path = f"{SHOTS}/{_name}-{name}.png"
    out = subprocess.run(["convert", path, "-format", f"%[fx:int(255*p{{{int(x)},{int(y)}}}.r)] %[fx:int(255*p{{{int(x)},{int(y)}}}.g)] %[fx:int(255*p{{{int(x)},{int(y)}}}.b)]", "info:"],
                         capture_output=True, text=True).stdout.split()
    return tuple(int(v) for v in out)


def color_count(name, geometry):
    """How many different colours a part of a screenshot has (a flat wall has few, an inside with pipes has many)."""
    path = f"{SHOTS}/{_name}-{name}.png"
    out = subprocess.run(["convert", path, "-crop", geometry, "+repage", "-format", "%k", "info:"], capture_output=True, text=True).stdout
    return int(out or 0)


def count_near(name, geometry, rgb, fuzz=6):
    """How many pixels of a part of a screenshot are within `fuzz` per cent of the colour `rgb`."""
    path = f"{SHOTS}/{_name}-{name}.png"
    out = subprocess.run(["convert", path, "-crop", geometry, "+repage", "-fuzz", f"{fuzz}%", "-fill", "white", "-opaque", f"rgb({rgb[0]},{rgb[1]},{rgb[2]})",
                          "-fuzz", "0", "-fill", "black", "+opaque", "white", "-colorspace", "Gray", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True).stdout
    try:
        return int(round(float(out)))
    except ValueError:
        return 0


def far(c1, c2, tol=30):
    """Two colours that differ by more than `tol` in a channel."""
    return max(abs(a - b) for a, b in zip(c1, c2)) > tol


def check(cond, msg):
    print(("PASS " if cond else "FAIL ") + msg)
    if not cond:
        _failures.append(msg)


def close(a, b, tol=0.05):
    return abs(a - b) <= tol


def holes_of(p, body=0):
    """The holes of a body as (x, y, z, r), through holes only (a round hole in a face)."""
    return [(h["x"], h["y"], h["z"], h["r"]) for h in p["bodies"][body]["holes"] if h["hole"]]


def has_hole_at(p, x, y, body=0, tol=0.05):
    return any(close(h[0], x, tol) and close(h[1], y, tol) for h in holes_of(p, body))


def first_by(p, f):
    return next((x for x in p["bodies"] if f(x)), None)


def hover_cylinder(p, candidates):
    """Moves the pointer over each candidate point until the program says the face under it is round; returns the point."""
    for name in candidates:
        x, y = screen(probe(), name)
        move(x, y)
        time.sleep(0.35)
        q = probe()
        h = q.get("hover")
        if h and h["kind"] == "Cylinder" and q.get("hover_obj") is None:
            return x, y
    raise RuntimeError("no round face under the candidate points")


def hover_normal(candidates, want):
    """Moves the pointer over each candidate point until the face under it has the normal `want`; returns the screen place."""
    for name in candidates:
        x, y = screen(probe(), name)
        move(x, y)
        time.sleep(0.35)
        h = probe().get("hover")
        if h and h.get("normal") and all(abs(a - b) < 0.02 for a, b in zip(h["normal"], want)):
            return x, y
    raise RuntimeError(f"no face with the normal {want} under the candidate points")


def box_triangles(w, d, h, ox=0.0, oy=0.0, oz=0.0, n=1):
    """The triangles of a box (counter-clockwise seen from outside), every wall divided into n x n squares of two triangles, as triples of (x, y, z)."""
    faces = [((0, 0, 0), (0, d, 0), (w, 0, 0)), ((0, 0, h), (w, 0, 0), (0, d, 0)), ((0, 0, 0), (w, 0, 0), (0, 0, h)),
             ((0, d, 0), (0, 0, h), (w, 0, 0)), ((0, 0, 0), (0, 0, h), (0, d, 0)), ((w, 0, 0), (0, d, 0), (0, 0, h))]
    out = []
    for o, e1, e2 in faces:
        def pt(i, j):
            return tuple(o[k] + e1[k] * i / n + e2[k] * j / n + (ox, oy, oz)[k] for k in range(3))
        for i in range(n):
            for j in range(n):
                out.append((pt(i, j), pt(i + 1, j), pt(i + 1, j + 1)))
                out.append((pt(i, j), pt(i + 1, j + 1), pt(i, j + 1)))
    return out


def write_stl(path, tris, ascii_=False):
    """Writes triangles into a binary (or ASCII) STL file."""
    import struct
    if ascii_:
        with open(path, "w") as f:
            f.write("solid t\n")
            for t in tris:
                f.write("facet normal 0 0 0\n outer loop\n")
                for p in t:
                    f.write("  vertex %r %r %r\n" % tuple(p))
                f.write(" endloop\nendfacet\n")
            f.write("endsolid t\n")
        return
    with open(path, "wb") as f:
        f.write(b"test".ljust(80, b" "))
        f.write(struct.pack("<I", len(tris)))
        for t in tris:
            f.write(struct.pack("<12fH", 0, 0, 0, *[c for p in t for c in p], 0))


def cylinder_triangles(r, h, n, cx=0.0, cy=0.0, oz=0.0):
    """A closed cylinder standing on z = oz (its side made of n flat strips, the ends of fans), outward normals."""
    import math
    b = [(cx + r * math.cos(2 * math.pi * k / n), cy + r * math.sin(2 * math.pi * k / n), oz) for k in range(n)]
    t = [(x, y, oz + h) for x, y, _ in b]
    bc, tc = (cx, cy, oz), (cx, cy, oz + h)
    out = []
    for k in range(n):
        j = (k + 1) % n
        out += [(b[k], b[j], t[j]), (b[k], t[j], t[k]), (bc, b[j], b[k]), (tc, t[k], t[j])]
    return out


def frustum_triangles(bottom, top, h, ox=0.0, oy=0.0, oz=0.0, n=2):
    """A block with a square foot of `bottom` and a square top of `top` (its sides slant), from a box whose points are drawn in towards the middle the higher they are."""
    k = top / bottom

    def mv(p):
        x, y, z = p
        f = 1.0 - (1.0 - k) * z / h
        c = bottom / 2.0
        return (c + (x - c) * f + ox, c + (y - c) * f + oy, z + oz)
    return [tuple(mv(p) for p in tri) for tri in box_triangles(bottom, bottom, h, n=n)]


def quad_triangles(p0, p1, p2, p3, outward, n=2):
    """The quad p0 p1 p2 p3 divided n x n (bilinear), its triangles turned so that they look the way `outward` says."""
    def at(i, j):
        u, v = i / n, j / n
        return tuple((1 - u) * (1 - v) * p0[k] + u * (1 - v) * p1[k] + u * v * p2[k] + (1 - u) * v * p3[k] for k in range(3))
    out = []
    for i in range(n):
        for j in range(n):
            a, b, c, d = at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)
            for t in ((a, b, c), (a, c, d)):
                u = [t[1][k] - t[0][k] for k in range(3)]
                w = [t[2][k] - t[0][k] for k in range(3)]
                nrm = (u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0])
                out.append(t if sum(nrm[k] * outward[k] for k in range(3)) > 0 else (t[0], t[2], t[1]))
    return out


def tray_triangles(ox=0.0, oy=0.0, floor=1.0, w=40.0, d=30.0, h=20.0, wall=5.0):
    """An open tray (a box with a cavity open at the top), the floor `floor` thick, the walls `wall` thick; closed, every wall divided 2 x 2, normals out of the material."""
    def P(x, y, z):
        return (x + ox, y + oy, z)
    iw, id_ = w - wall, d - wall
    t = []
    t += quad_triangles(P(0, 0, 0), P(w, 0, 0), P(w, d, 0), P(0, d, 0), (0, 0, -1))                     # the outer bottom
    t += quad_triangles(P(0, 0, 0), P(w, 0, 0), P(w, 0, h), P(0, 0, h), (0, -1, 0))                     # outer walls
    t += quad_triangles(P(0, d, 0), P(w, d, 0), P(w, d, h), P(0, d, h), (0, 1, 0))
    t += quad_triangles(P(0, 0, 0), P(0, d, 0), P(0, d, h), P(0, 0, h), (-1, 0, 0))
    t += quad_triangles(P(w, 0, 0), P(w, d, 0), P(w, d, h), P(w, 0, h), (1, 0, 0))
    t += quad_triangles(P(0, 0, h), P(w, 0, h), P(iw, wall, h), P(wall, wall, h), (0, 0, 1))              # the rim
    t += quad_triangles(P(w, 0, h), P(w, d, h), P(iw, id_, h), P(iw, wall, h), (0, 0, 1))
    t += quad_triangles(P(w, d, h), P(0, d, h), P(wall, id_, h), P(iw, id_, h), (0, 0, 1))
    t += quad_triangles(P(0, d, h), P(0, 0, h), P(wall, wall, h), P(wall, id_, h), (0, 0, 1))
    t += quad_triangles(P(wall, wall, floor), P(iw, wall, floor), P(iw, id_, floor), P(wall, id_, floor), (0, 0, 1))  # the floor
    t += quad_triangles(P(wall, wall, floor), P(iw, wall, floor), P(iw, wall, h), P(wall, wall, h), (0, 1, 0))      # the walls of the cavity (they look into it)
    t += quad_triangles(P(wall, id_, floor), P(iw, id_, floor), P(iw, id_, h), P(wall, id_, h), (0, -1, 0))
    t += quad_triangles(P(wall, wall, floor), P(wall, id_, floor), P(wall, id_, h), P(wall, wall, h), (1, 0, 0))
    t += quad_triangles(P(iw, wall, floor), P(iw, id_, floor), P(iw, id_, h), P(iw, wall, h), (-1, 0, 0))
    return t


def import_dropped(*paths, units=None):
    """Drops the files into the window, lets the dialog of the import take them as they are and waits for the meshes."""
    n0 = len(probe()["meshes"])
    drop_files(*paths)
    wait_for(lambda q: q["stl_dialog"], "the dialog of the import is open", 60)
    click(*steady("stl_as_mesh"))
    click(*steady("stl_import_ok"))
    return wait_for(lambda q: len(q["meshes"]) >= n0 + len(paths) and q["stl_dialog"] is None, "the meshes were imported", 60)


def drop_files(*paths):
    """The files are put into the window the way the window system does it (the program reads the names from the file named in ROLIDIUM_DROP; a real
    drag and drop of the window system cannot be made by a script, the program handles both with the same code)."""
    target = os.environ["ROLIDIUM_DROP"]
    tmp = target + ".new"
    with open(tmp, "w") as f:
        f.write("\n".join(paths) + "\n")
    os.rename(tmp, target)


def steady(name, timeout=60.0):
    """The screen place of a named point once the view has stopped moving (a turn of the view to a sketch takes a while on a slow machine)."""
    last, same, t0 = None, 0, time.time()
    while time.time() - t0 < timeout:
        q = probe()
        v = q["points"].get(name) or q["widgets"].get(name)
        if v and last and abs(v[0] - last[0]) < 0.6 and abs(v[1] - last[1]) < 0.6:
            same += 1
            if same >= 3:
                return v
        else:
            same = 0
        last = v
        time.sleep(0.4)
    return last


def rss_mb():
    """The resident memory of the program (MB), from /proc."""
    out = subprocess.run(["pgrep", "-xf", os.environ["ROLIDIUM_APP_BIN"] + " " + os.environ["ROLIDIUM_MODEL"]], capture_output=True, text=True).stdout.split()
    if not out:
        return None
    with open(f"/proc/{out[0]}/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                return round(int(line.split()[1]) / 1024)
    return None


def orbit(seconds, x=640, y=400, span=140):
    """Turns the model with the middle button for `seconds`, the pointer going to and fro without a pause; returns (frames the program drew, seconds)."""
    move(x, y)
    time.sleep(0.3)
    f0, t0 = probe()["frame"], time.time()
    xtst.XTestFakeButtonEvent(D, 2, 1, 0)
    k = 0
    while time.time() - t0 < seconds:
        k += 1
        xtst.XTestFakeMotionEvent(D, 0, int(x + span * math.sin(k / 6.0)), int(y + span * 0.3 * math.cos(k / 9.0)), 0)
        x11.XFlush(D)
        time.sleep(0.015)
    xtst.XTestFakeButtonEvent(D, 2, 0, 0)
    x11.XFlush(D)
    q = probe()
    return q["frame"] - f0, time.time() - t0


def middle_drag(x0, y0, x1, y1, steps=24):
    """Turns the view: the middle button goes down at (x0, y0), the pointer moves to (x1, y1) and the button is released."""
    move(x0, y0)
    time.sleep(0.2)
    xtst.XTestFakeButtonEvent(D, 2, 1, 0)
    x11.XFlush(D)
    for i in range(1, steps + 1):
        xtst.XTestFakeMotionEvent(D, 0, int(x0 + (x1 - x0) * i / steps), int(y0 + (y1 - y0) * i / steps), 0)
        x11.XFlush(D)
        time.sleep(0.02)
    xtst.XTestFakeButtonEvent(D, 2, 0, 0)
    x11.XFlush(D)
    time.sleep(0.4)


def big_stl(name):
    """A mesh of about two million triangles in the folder of the test (made by the example make_big of rolidium-mesh, which is built when it is not there)."""
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    path = os.environ["ROLIDIUM_WORK"] + name
    what = ["sphere", "2000000"] if "sphere" in name else ["holes", "32", "32", "320"]
    # (a relative CARGO_TARGET_DIR counts from the root; the lines of cargo go to the log)
    # (HOME of the test is its own folder)
    import pwd
    env = dict(os.environ, HOME=pwd.getpwuid(os.getuid()).pw_dir)
    subprocess.run(["cargo", "run", "-q", "--release", "-p", "rolidium-mesh", "--example", "make_big", "--", *what, path], cwd=root, env=env, check=True, timeout=900)
    return path


def big_mesh_perf(stl, label, edit=False, cancel=False):
    """A mesh of millions of triangles in the window: how long the reading, the import, the display and the search for walls and holes take, whether the window answers
    meanwhile, the frames a second while the model is turned, and the time of a pick under the pointer; the numbers go to GUI_SHOTS/perf-<label>.json."""
    res = {"label": label, "file_mb": round(os.path.getsize(stl) / 1e6, 1)}
    time.sleep(1.0)
    focus_app_window()
    p = settle()
    res["rss_start_mb"] = rss_mb()
    t0 = time.time()
    drop_files(stl)
    p = wait_for(lambda q: q["stl_dialog"], "the dialog of the import is open", 180)
    res["read_and_check_s"] = round(time.time() - t0, 2)
    res["triangles"] = p["stl_dialog"]["items"][0]["triangles"]
    res["check"] = p["stl_dialog"]["items"][0]["check"]
    shot("01-dialog")
    click(*steady("stl_import_ok"))
    t1 = time.time()
    p = wait_for(lambda q: len(q["meshes"]) == 1 and q["meshes"][0]["shown"], "the mesh is shown", 180)
    res["import_to_shown_s"] = round(time.time() - t1, 2)
    res["rss_shown_mb"] = rss_mb()
    # the search for walls and holes runs in the background: the window keeps drawing and the progress and the Cancel button are there
    samples, frames, t2 = [], [], time.time()
    cancel_clicked = None
    while time.time() - t2 < 240:
        q = probe()
        job = q["mesh_job"]
        if job is not None:
            samples.append(job)
            frames.append((time.time(), q["frame"]))
        if cancel and job is not None and job > 0.1 and "mesh_job_cancel" in q["widgets"] and cancel_clicked is None:
            shot("02-progress")
            click(*screen(q, "mesh_job_cancel"))
            cancel_clicked = time.time()
        if q["meshes"] and (q["meshes"][0]["walls"] is not None) and job is None:
            break
        if cancel_clicked and job is None:
            break
        time.sleep(0.1)
    res["regions_s"] = round(time.time() - t2, 2)
    res["progress_samples"] = len(samples)
    res["progress_max"] = max(samples) if samples else None
    if len(frames) > 2:
        res["frames_during_search_per_s"] = round((frames[-1][1] - frames[0][1]) / max(frames[-1][0] - frames[0][0], 1e-6), 1)
    p = settle(0.5)
    res["walls"] = p["meshes"][0]["walls"]
    res["holes"] = len(p["meshes"][0]["holes"] or [])
    res["cancelled"] = bool(cancel_clicked)
    res["status_after_search"] = p["status"]
    res["rss_regions_mb"] = rss_mb()
    shot("03-shown")
    # the frames a second while the model is turned
    n, secs = orbit(6.0)
    res["orbit_frames_per_s"] = round(n / secs, 1)
    settle(0.5)
    shot("04-turned")
    # picks under the pointer: the time of each, and when the hierarchy of boxes is ready
    vx, vy, vw, vh = p["viewport"]
    picks, t3, bvh_at = [], time.time(), None
    for k in range(24):
        fast_click(vx + vw * (0.35 + 0.3 * ((k * 7) % 10) / 10), vy + vh * (0.35 + 0.3 * ((k * 3) % 10) / 10))
        q = probe()
        picks.append((q["pick"]["ms"], q["pick"]["bvh"]))
        if q["pick"]["bvh"] and bvh_at is None:
            bvh_at = time.time() - t1
        time.sleep(0.4 if not q["pick"]["bvh"] else 0.05)
    res["pick_ms_without_bvh"] = [a for a, b in picks if not b][:4]
    res["pick_ms_with_bvh"] = sorted(a for a, b in picks if b)[len([1 for a, b in picks if b]) // 2] if any(b for a, b in picks) else None
    res["bvh_ready_after_import_s"] = round(bvh_at, 1) if bvh_at else None
    res["rss_end_mb"] = rss_mb()
    if edit and p["meshes"][0]["walls"]:
        # a pull of the top wall by 1 mm, typed. Every step waits for what the program says about itself (a frame of two million triangles takes seconds on a loaded machine, and a key or a
        # click that comes before the program is ready for it is lost): the tool is Pull, then the wall is taken by the tool, then the number is in the tool
        def state(pred, seconds):
            t = time.time()
            while time.time() - t < seconds:
                q = probe()
                if pred(q):
                    return q
                time.sleep(0.2)
            return None

        wait_for(lambda q: not q["busy"] and q["mesh_job"] is None, "the program is idle before the pull", 900)
        for _ in range(5):
            # Esc first: a click of the picks before may have left the keyboard in a field of the panel, where the letter would be typed
            key("Escape")
            state(lambda q: False, 1.0)
            key("p")
            if state(lambda q: q["tool"] == "Pull", 60):
                break
        check(probe()["tool"] == "Pull", f"the tool is Pull: {probe()['tool']}")
        taken = None
        for _ in range(5):
            x, y = steady("top")
            click(x, y)
            # the wall is selected in the Pull tool (the pull itself starts with the first digit or with a drag)
            taken = state(lambda q: len(q["selection"]) == 1 and q["tool"] == "Pull" and not q["busy"], 300)
            if taken:
                break
        check(taken is not None, "the top wall is selected in the Pull tool")
        wait_for(lambda q: not q["busy"], "the program is idle", 240)
        # the state of the program says when a key arrived, not the clock: on a loaded machine a frame of two million triangles takes seconds, and a key that is sent before the tool
        # takes the keyboard is lost (the pull then ended with "zero distance")
        typed = None
        for _ in range(6):
            type_text("1")
            t = time.time()
            while time.time() - t < 30 and (typed := probe()["extra"].get("pull_typed")) != "1":
                if typed not in (None, "", "1"):
                    key("BackSpace")   # a key that arrived twice
                time.sleep(0.2)
            if typed == "1":
                break
        check(typed == "1", f"the distance typed is in the tool: {typed!r}")
        stamp0 = probe()["meshes"][0]["stamp"]
        t4 = time.time()
        key("Return")
        # the tool is closed when the pull was taken (a Return that is lost leaves it open: it is sent again)
        t = time.time()
        while time.time() - t < 240:
            q = probe()
            if q["status"].startswith("Pull") or q["status_error"]:
                break
            if q["extra"]["pull_active"] and not q["busy"] and time.time() - t > 20 and int(time.time() - t) % 20 == 0:
                key("Return")
                time.sleep(1.0)
            time.sleep(0.15)
        q = wait_for(lambda q: q["status"].startswith("Pull +") or q["status_error"], "the pull is done", 600)
        check(not q["status_error"], f"the pull was not refused: {q['status']}")
        res["pull_done_s"] = round(time.time() - t4, 2)
        res["pull_status"] = q["status"]
        q = wait_for(lambda q: q["meshes"] and q["meshes"][0]["stamp"] != stamp0, "the new display is there", 600)
        res["pull_display_s"] = round(time.time() - t4, 2)
        q = wait_for(lambda q: q["meshes"] and q["meshes"][0]["walls"] is not None and q["mesh_job"] is None, "the walls are found again", 900)
        res["walls_again_s"] = round(time.time() - t4, 2)
        key("z", ctrl=True)
        t5 = time.time()
        q = wait_for(lambda q: q["status"] == "Undo", "undo", 300)
        res["undo_s"] = round(time.time() - t5, 2)
        q = wait_for(lambda q: q["meshes"] and q["meshes"][0]["stamp"] == stamp0, "the display before the pull is back", 300)
        res["undo_display_s"] = round(time.time() - t5, 2)
        shot("05-after-undo")
    with open(f"{SHOTS}/perf-{label}.json", "w") as f:
        json.dump(res, f, indent=1)
    for k, v in res.items():
        print("PERF", k, v)


def finish():
    if _failures:
        print(f"{len(_failures)} check(s) failed")
        sys.exit(1)
    print("all checks passed")


def _on_error(kind, value, tb):
    """A test that stops with an exception leaves a screenshot and the last probe for the person who reads the log."""
    import traceback
    traceback.print_exception(kind, value, tb)
    try:
        subprocess.run(["import", "-window", "root", f"{SHOTS}/{_name}-FAILED.png"], check=False)
        print("last probe:", json.dumps(probe())[:3000])
    except Exception:
        pass
    sys.exit(2)


sys.excepthook = _on_error


def scale_check(scale):
    """The interface scale (pixels per point): a point placed by a click lies under the pointer, the snaps to the grid and to the corner of the face work, and the
    face and the edge under the pointer are the ones that were aimed at. The model is a plate 100 x 60 x 10 and the program runs with WINIT_X11_SCALE_FACTOR."""
    time.sleep(1.0)
    focus_app_window()
    p = settle()
    check(close(p["ppp"], scale, 0.01), f"the scale of the interface is {scale}: {p['ppp']}")
    # the faces and the edge under the pointer (Select tool): the top face, the front face, an edge
    for name, want in (("top", (0, 0, 1)), ("front", (0, -1, 0))):
        x, y = screen(p, name)
        move(x, y)
        time.sleep(0.5)
        h = probe()["hover"]
        check(h and h["normal"] and all(abs(a - b) < 0.02 for a, b in zip(h["normal"], want)), f"the pointer on '{name}' hovers the face with the normal {want}: {h}")
    x, y = screen(p, "edge")
    move(x, y)
    time.sleep(0.5)
    q = probe()
    check(q["hover_obj"] is not None and "Edge" in q["hover_obj"], f"the pointer on the edge hovers the edge: {q['hover_obj']}")
    shot("01-hover")
    # a sketch on the top face: a circle by two clicks, centre at (30, 20), radius 6 (the grid step is 1 mm)
    fast_click(*screen(p, "top"))   # at once after the move: what is under the pointer must be found for this place, not taken from an older one
    settle(0.4)
    key("k")
    settle(0.4)
    key("c")
    p = settle(0.4)
    check(p["sketching"] == "Circle", f"the Circle tool is on: {p['sketching']}")
    click(*screen(p, "c1"))
    click(*screen(p, "c2"))
    p = settle(0.5)
    c = p["circles"][0] if p["circles"] else None
    check(c is not None and close(c["x"], 30, 0.6) and close(c["y"], 20, 0.6) and close(c["r"], 6, 0.6), f"the circle lies where it was clicked, (30, 20) r 6: {c}")
    # the corner of the face: a click 3 pixels from it snaps to the vertex (Esc first: the panel of the finished circle opens next to it and could cover the corner)
    key("Escape")
    p = settle(0.6)
    cx, cy = screen(p, "corner")
    click(cx + 3, cy - 2)
    click(*screen(p, "c3"))
    p = settle(0.5)
    cs = p["circles"]
    check(len(cs) == 2 and close(cs[1]["x"], 0, 0.01) and close(cs[1]["y"], 0, 0.01), f"the centre snapped to the corner of the face (0, 0): {cs}")
    shot("02-circles")
    finish()


def rapid_clicks(scale):
    """50 clicks at once after a move each, at different places of 20 little bodies and of the background, in a random order, with no waiting for the pick of the
    program: every click takes the body under the place it was made at (or nothing over the background), none is lost."""
    import random
    time.sleep(1.5)
    focus_app_window()
    # the view is quiet when no frame was drawn for 2 seconds (the probe is written at every frame in this mode) and the program has drawn some
    p = probe()
    for _ in range(120):
        time.sleep(2.0)
        q = probe()
        if q["frame"] == p["frame"] and q["frame"] > 5:
            break
        p = q
    check(close(p["ppp"], scale, 0.01), f"the scale of the interface is {scale}: {p['ppp']}")
    bodies = {b["id"]: b["bbox"] for b in p["bodies"]}
    check(len(bodies) == 20, f"20 bodies: {len(bodies)}")
    targets = [(f"p{i}", None) for i in range(20)] + [(f"v{i}", None) for i in range(4)]
    vx, vy, vw, vh = p["viewport"]
    # places of the background, inside the model area (the corners of the view, where no body is)
    for k, (fx, fy) in enumerate(((0.06, 0.08), (0.94, 0.08), (0.06, 0.92), (0.94, 0.92))):
        p["points"][f"v{k}"] = [vx + vw * fx, vy + vh * fy]
    rnd = random.Random(7)
    seq = []
    last = None
    while len(seq) < 50:
        t = rnd.choice(targets)[0]
        if t != last:
            seq.append(t)
            last = t
    wrong, lost = [], []
    for name in seq:
        x, y = screen(p, name)
        fast_click(x, y)
        q = probe()
        sel = q["selection"]
        # the face that was taken opens a panel next to it (Face: Move by, Distance...), which would cover some of the next places: Esc closes it, and the frames that
        # follow are waited for (egui looks for what is under the pointer in the layout of the frame before)
        f_before = probe()["frame"]
        key("Escape")
        for _ in range(400):   # two frames after the key: it must not be handled in the same frame as the next click (which it would then undo)
            time.sleep(0.01)
            if probe()["frame"] >= f_before + 2:
                break
        if name.startswith("v"):
            if sel:
                wrong.append((name, sel))
            continue
        cx, cy = P_XY[name]
        want = next(i for i, bb in bodies.items() if bb[0] - 1e-6 <= cx <= bb[3] + 1e-6 and bb[1] - 1e-6 <= cy <= bb[4] + 1e-6)
        if not sel:
            lost.append(name)
            print("lost", name, "sent", (x, y), "log", q.get("click_log", [])[:3])
        elif sel[0][0] != want:
            wrong.append((name, sel, want))
            print("click", name, "sent", (x, y), "log", q.get("click_log", [])[:2])
    if wrong or lost:
        print("viewport", p["viewport"])
        for w in wrong[:6]:
            print("wrong", w, "at", screen(p, w[0]), "wanted bbox", bodies.get(w[2]) if len(w) > 2 else None, "got bbox", bodies.get(w[1][0][0]))
        print("click log (newest first):", *probe().get("click_log", [])[:30], sep="\n  ")
    print("slowest wait for a click to be handled: %.2f s, mean %.2f s" % (max(_waits or [0]), sum(_waits) / max(1, len(_waits))))
    shot("01-after-50-clicks")
    check(not lost, f"no click was lost: {lost}")
    check(not wrong, f"no click took another place: {wrong}")
    finish()


P_XY = {f"p{j * 5 + i}": (5 + 14 * i, 5 + 14 * j) for j in range(4) for i in range(5)}


# The shapes of an open sketch dragged by the inside and by the outline (D170), the same in a view square to the sketch and in a slanted one (t145, t146). The fixture has
# a circle 100 60 of the diameter 40, a rectangle 130 40 170 80 and an ellipse rx 25 ry 12 about 45 60 in a sketch on the top of a box 10 high (see the POINTS of t145).
def shape_drag_checks(view):
    import re

    def sk(p):
        return p["sketches"][0]

    def mids(p):
        return sk(p)["middles"]

    def radius(p):
        for e in p["extra"]["sketch_entities"][0]:
            m = re.match(r"Circle \{ center: DVec2\([^)]*\), radius: ([0-9.eE+-]+) \}", e)
            if m:
                return float(m.group(1))
        return None

    def undo():
        click(*screen(probe(), "void"))
        settle(0.2)
        key("z", ctrl=True)
        return settle(0.6)

    def drag_points(a, b):
        p = probe()
        x0, y0 = screen(p, a)
        x1, y1 = screen(p, b)
        release = drag(x0, y0, x1, y1)
        time.sleep(0.4)
        release()
        return settle(0.8)

    p = settle()
    click(*screen(p, "top"))
    key("k")
    p = settle(1.5)
    check(p["extra"]["sketch_plane"] is not None and len(sk(p)["middles"]) == 3, f"{view}: the sketch with the three shapes is open: {p['sketches']}")
    key("s")
    p = settle(0.3)
    m0 = mids(p)
    z0 = p["extra"]["sketch_plane"]["origin"][2]
    want = (-6.0, 10.0)
    names = ["circle", "rectangle", "ellipse"]

    def moved_by(p, i):
        m = mids(p)
        d = [m[i][0] - m0[i][0], m[i][1] - m0[i][1]]
        others = all(abs(m[k][0] - m0[k][0]) < 1e-6 and abs(m[k][1] - m0[k][1]) < 1e-6 for k in range(3) if k != i)
        return d, others

    for i, (inside, outline) in enumerate([("c_in", "c_out"), ("r_in", "r_out"), ("e_in", "e_out")]):
        # by the outline (no selection needed)
        p = drag_points(outline, outline + "_to")
        d, others = moved_by(p, i)
        check(abs(d[0] - want[0]) < 0.01 and abs(d[1] - want[1]) < 0.01 and others, f"{view}: the {names[i]} dragged by its outline moved by {d} (want {want}), the others stayed: {others}")
        check(p["shapes_move"]["dragging"] is None and close(p["extra"]["sketch_plane"]["origin"][2], z0, 1e-6), f"{view}: the drag ended and the plane stayed")
        p = undo()
        check(mids(p)[i] == m0[i], f"{view}: one Undo took the {names[i]} back: {mids(p)[i]} was {m0[i]}")
        # by the inside of the selected shape
        click(*screen(p, outline))
        p = settle(0.4)
        check(p["shapes_move"]["selected_shapes"] == 1 and "shape_move_handle" in p["widgets"], f"{view}: the {names[i]} is selected and shows the handle of the move: {p['shapes_move']}")
        shot(f"{view}-01-{names[i]}-selected")
        p = drag_points(inside, inside + "_to")
        d, others = moved_by(p, i)
        check(abs(d[0] - want[0]) < 0.01 and abs(d[1] - want[1]) < 0.01 and others, f"{view}: the {names[i]} dragged by its inside moved by {d} (want {want}), the others stayed: {others} ({p.get('status')}, {p['shapes_move']})")
        p = undo()
        check(mids(p)[i] == m0[i], f"{view}: one Undo took the {names[i]} back: {mids(p)[i]}")

    # the handle of the move in the middle of the selected circle (where the arrow of the plane may start): the circle moves, the plane does not
    click(*screen(probe(), "c_out"))
    p = settle(0.4)
    x0, y0 = screen(p, "shape_move_handle")
    x1, y1 = screen(p, "c_in_to")
    x2, y2 = screen(p, "c_in")
    release = drag(x0, y0, x0 + (x1 - x2), y0 + (y1 - y2))
    time.sleep(0.4)
    release()
    p = settle(0.8)
    d, others = moved_by(p, 0)
    check(abs(d[0] - want[0]) < 0.01 and abs(d[1] - want[1]) < 0.01 and others and close(p["extra"]["sketch_plane"]["origin"][2], z0, 1e-6),
          f"{view}: the handle of the move moved the circle by {d}, not the plane ({p['extra']['sketch_plane']['origin'][2]})")
    p = undo()

    # the grips of the size still work: a quadrant of the circle (the radius), a corner of the rectangle
    click(*screen(p, "c_out"))
    settle(0.4)
    p = drag_points("cq", "cq_to")
    check(close(radius(p) or 0, 25.0, 0.01) and mids(p)[0] == m0[0], f"{view}: the grip on the rim made the radius {radius(p)} (want 25), the centre stayed: {mids(p)[0]}")
    p = undo()
    check(close(radius(p) or 0, 20.0, 1e-6), f"{view}: one Undo took the radius back: {radius(p)}")
    click(*screen(p, "r_out"))
    settle(0.4)
    p = drag_points("rc", "rc_to")
    check(abs(mids(p)[1][0] - 152.5) < 0.01 and abs(mids(p)[1][1] - 62.5) < 0.01, f"{view}: the corner grip made the rectangle larger: its middle {mids(p)[1]} (want [152.5, 62.5])")
    p = undo()
    check(mids(p)[1] == m0[1], f"{view}: one Undo took the rectangle back: {mids(p)[1]}")
    shot(f"{view}-02-after-the-drags")


def czech(text):
    """The Czech text of a message (from the file of the translation: no Czech text stands in the sources)."""
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "lang", "cs.txt"), encoding="utf-8") as f:
        for line in f:
            en, sep, cs = line.rstrip("\n").partition(" => ")
            if sep and en == text:
                return cs
    raise RuntimeError(f"no Czech text for: {text}")


def helper_ready():
    """Waits until it is known whether the helper process of the kernel works: until it greets, everything is calculated in the process of the window (R3-7)."""
    return wait_for(lambda q: q["extra"].get("helper") != "Waiting", "the helper process greeted or was switched off", 15)["extra"].get("helper")


class Launched:
    """A copy of the program of its own, with a folder of its own for the settings, the state and the probe (for the tests that close or end it). From `use` on the helpers of this
    file (probe, click, settle, ...) speak to it; the window of the test itself stays behind it."""

    def __init__(self, name, model=None, env=None, folder=None, settings=""):
        self.dir = folder or os.path.join(os.environ["ROLIDIUM_WORK"], name)
        os.makedirs(self.dir + "/rolidium", exist_ok=True)
        with open(self.dir + "/rolidium/settings.conf", "w") as f:
            f.write("check_updates=no\nsound=false\nlanguage=en\n" + settings)
        self.probe = f"{self.dir}/probe.json"
        if os.path.exists(self.probe):
            os.remove(self.probe)
        e = dict(os.environ)
        e.update(HOME=self.dir, XDG_CONFIG_HOME=self.dir, XDG_STATE_HOME=self.dir + "/state", XDG_DATA_HOME=self.dir + "/data", ROLIDIUM_PROBE=self.probe)
        for k in ("ROLIDIUM_TEST_HANG", "ROLIDIUM_TEST_HELPER", "ROLIDIUM_KERNEL_PROCESS"):
            e.pop(k, None)
        e.update(env or {})
        args = [os.environ["ROLIDIUM_APP_BIN"]] + ([model] if model else [])
        self.app = subprocess.Popen(args, env=e, stdout=open(self.dir + "/app.log", "a"), stderr=subprocess.STDOUT)
        self.pid = self.app.pid

    def use(self):
        global PROBE
        PROBE = self.probe
        time.sleep(1.0)
        focus_app_window()
        helper_ready()
        return self

    def log(self):
        try:
            return open(self.dir + "/state/rolidium/rolidium.log", errors="replace").read()
        except OSError:
            return ""

    def gone(self, limit):
        """The time until the process ended (s), or None when it did not within `limit`."""
        t0 = time.time()
        while time.time() - t0 < limit:
            if self.app.poll() is not None:
                return time.time() - t0
            time.sleep(0.02)
        return None

    def kill(self):
        if self.app.poll() is None:
            self.app.kill()
        self.app.wait()


def cpu_time(pid):
    """The time of the processor that a process and its children used so far (s)."""
    total = 0.0
    for p in [pid] + [c[0] for c in children_of(pid)]:
        try:
            f = open(f"/proc/{p}/stat").read().rsplit(") ", 1)[1].split()
            total += (int(f[11]) + int(f[12])) / 100.0
        except OSError:
            pass
    return total


def cpu_load(pid, seconds=2.0):
    """How many processors a process and its children use (1.0: one at full load), over `seconds`."""
    a = cpu_time(pid)
    time.sleep(seconds)
    return max(0.0, cpu_time(pid) - a) / seconds


# ---- a limit of the memory of a real group of processes (R3-7) ----
BALLAST = '''
import os, sys, time
parent, wanted, block = os.getppid(), sys.argv[1], []
while os.getppid() == parent:
    try:
        n = int(open(wanted).read() or 0) // 50
    except (OSError, ValueError):
        n = 0
    while len(block) < n:
        block.append(bytearray(os.urandom(1024)) * (50 * 1024))
    del block[n:]
    time.sleep(0.05)
'''


class Limited(Launched):
    """The program in a group of processes with a limit of the memory (cgroup, by `systemd-run --user`, no rights needed), without swap, together with a process that takes as much
    memory as the test says (`ballast`)."""

    def __init__(self, name, gigabytes, model=None, env=None, folder=None, settings=""):
        work = os.environ["ROLIDIUM_WORK"]
        self.wanted = f"{work}/{name}-ballast.txt"
        open(self.wanted, "w").write("0")
        open(f"{work}/ballast.py", "w").write(BALLAST)
        run = f"{work}/{name}-limited.sh"
        program = os.environ["ROLIDIUM_APP_BIN"]
        with open(run, "w") as f:
            f.write(f'#!/bin/sh\npython3 "{work}/ballast.py" "{self.wanted}" &\nexec "{program}" "$@"\n')
        os.chmod(run, 0o755)
        start = f"{work}/{name}-scope.sh"
        with open(start, "w") as f:
            f.write(f'#!/bin/sh\nexec systemd-run --user --scope -q -p MemoryMax={gigabytes}G -p MemorySwapMax=0 "{run}" "$@"\n')
        os.chmod(start, 0o755)
        os.environ["ROLIDIUM_APP_BIN"] = start
        try:
            super().__init__(name, model, env, folder, settings)
        finally:
            os.environ["ROLIDIUM_APP_BIN"] = program

    @staticmethod
    def possible():
        return subprocess.run(["systemd-run", "--user", "--scope", "-q", "-p", "MemoryMax=1G", "true"], capture_output=True).returncode == 0

    def ballast(self, mb):
        with open(self.wanted + ".new", "w") as f:
            f.write(str(mb))
        os.replace(self.wanted + ".new", self.wanted)

    def group(self, name):
        """A number of the group of processes (memory.max, memory.current, memory.peak) in MB."""
        path = open(f"/proc/{self.pid}/cgroup").read().strip().split("::", 1)[1]
        return round(int(open(f"/sys/fs/cgroup{path}/{name}").read()) / 1048576)


def analysis_of_the_top(held, loaded, size):
    """Sets up a strength analysis in the panel: the face at the point `held` is held, the one at `loaded` has a force."""
    if "analysis_hold" not in probe()["widgets"]:
        click(*steady("analysis_header"))
        settle(0.8)
    for point, button, count in ((held, "analysis_hold", "fixed"), (loaded, "analysis_force", "loads")):
        for _ in range(4):   # (on a loaded machine the view may still turn when the point is read)
            click(*steady(point))
            settle(0.8)
            analysis_down()
            click(*steady(button))
            settle(0.8)
            if probe()["analysis"][count]:
                break
    check(probe()["analysis"]["fixed"] == 1 and probe()["analysis"]["loads"] == 1, f"one face held, one load: {probe()['analysis']['fixed']}, {probe()['analysis']['loads']}")
    analysis_size(size)


def analysis_down():
    """The right column scrolls: the lower part of the panel Analysis is brought into view."""
    v = probe()["viewport"]
    for _ in range(3):
        scroll(-15, v[0] + v[2] + 60, 420)
        settle(0.4)


def analysis_size(size):
    analysis_down()
    click(*steady("analysis_size"))
    key("a", ctrl=True)
    type_text(size)
    settle(0.6)
    analysis_down()

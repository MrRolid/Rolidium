#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The runs of the round of tests of Pull and cuts in the window (R3-5): every run is a scenario (a body, a sketch drawn in the window and one or two
operations of the tool Pull) in one variant (the mode Auto or chosen by hand; a depth by a number, "Up to" or through; the body at the origin or moved
and turned off the axes; the second operation at once or after the tool Select and back). Each operation carries the volume its result must have,
calculated here from the given sizes, with the formula written out for the report.

Points are given in the coordinates of the body as it is made at the origin; the variant "moved" turns every body by MOVE_ROT about the axes X and Z
through the origin and moves it by MOVE_BY, and the points with it."""
import math

PI = math.pi
# the variant "moved": turned 20 degrees about X, then 30 degrees about Z (through the origin), then moved
MOVE_ROT = (20.0, 30.0)
MOVE_BY = (35.0, -20.0, 25.0)


def transform(p, moved):
    if not moved:
        return tuple(p)
    x, y, z = p
    a = math.radians(MOVE_ROT[0])
    y, z = y * math.cos(a) - z * math.sin(a), y * math.sin(a) + z * math.cos(a)
    b = math.radians(MOVE_ROT[1])
    x, y = x * math.cos(b) - y * math.sin(b), x * math.sin(b) + y * math.cos(b)
    return (x + MOVE_BY[0], y + MOVE_BY[1], z + MOVE_BY[2])


def untransform(p, moved):
    """The inverse of transform: a point of the moved body back in the coordinates of the body at the origin."""
    if not moved:
        return tuple(p)
    x, y, z = (p[i] - MOVE_BY[i] for i in range(3))
    b = -math.radians(MOVE_ROT[1])
    x, y = x * math.cos(b) - y * math.sin(b), x * math.sin(b) + y * math.cos(b)
    a = -math.radians(MOVE_ROT[0])
    y, z = y * math.cos(a) - z * math.sin(a), y * math.sin(a) + z * math.cos(a)
    return (x, y, z)


def rotate(n, moved):
    """A direction (a normal) turned with the body."""
    if not moved or n is None:
        return n
    o = transform((0, 0, 0), True)
    p = transform(n, True)
    return tuple(p[i] - o[i] for i in range(3))


def move_commands(bodies):
    ids = " ".join(str(i + 1) for i in range(bodies))
    return [
        f"rotate x {MOVE_ROT[0]} pivot 0 0 0 bodies {ids}",
        f"rotate z {MOVE_ROT[1]} pivot 0 0 0 bodies {ids}",
        f"move {MOVE_BY[0]} {MOVE_BY[1]} {MOVE_BY[2]} bodies {ids}",
    ]


def ring(r, z, n=24, start=-90.0):
    """Points of a circle of radius r at height z, from the angle `start` round both ways (the candidates for a click on a round edge)."""
    out = []
    for k in range(n):
        step = (k + 1) // 2 * (360.0 / n) * (1 if k % 2 else -1)
        a = math.radians(start + step)
        out.append((r * math.cos(a), r * math.sin(a), z))
    return out


def edge_points(a, b, n=9):
    """Points along the edge a-b (the middle first), the candidates for a click on a straight edge."""
    ts = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.12, 0.88][:n]
    return [tuple(a[i] + (b[i] - a[i]) * t for i in range(3)) for t in ts]


# volumes of the scenarios (mm3)
CYL = PI * 30 ** 2 * 80                        # cylinder D 60 x 80
HOLE15 = PI * 15 ** 2                          # area of the circle D 30
BOX = 100 * 60 * 40
TUBE_A = PI * (25 ** 2 - 20 ** 2)              # area of the ring D 50 / 40
R5 = 5.0
SPANDREL = (1 - PI / 4) * R5 ** 2              # the cross-section a round R 5 takes off the edge
SPANDREL_X = R5 * (10 - 3 * PI) / (12 - 3 * PI)  # its centroid from the corner
ROUND_LOSS = 2 * PI * (30 - SPANDREL_X) * SPANDREL
STAR = 5 * 25 * 10 * math.sin(PI / 5)          # star of 5 tips, radii 25 and 10: n R r sin(pi/n)
CHAMFERED = BOX - 0.5 * 20 * 20 * 100          # box with a chamfer 20 x 45 degrees along the top front edge


def op(target, depth, expect, formula, mode="auto", kind="region", count=1, upto=None, before="none", label="", normal=None, area=None, clip=None, view=None,
       status_has=None):
    """One operation of the tool Pull: `target` the point clicked (a sketch region or a face), `depth` the number typed ("through": a number past the body)
    or "upto" with `upto` the candidate points of the target; `mode` auto, cut or add (clicked in the panel); `before` what is done between the previous
    operation and this one: none (the tool stays), select (S, then P)."""
    return dict(target=target, depth=depth, expect=expect, formula=formula, mode=mode, kind=kind, count=count, upto=upto, before=before, label=label, normal=normal, area=area, clip=clip, view=view,
                status_has=status_has)


def scenario_runs():
    runs = []

    # S1: a cylinder D 60 x 80, a circle D 30 on its top face, cut through
    def s1(var, moved=False, mode="auto", depth="-100", upto=False, seq=None):
        sk = [dict(kind="sketch_face", at=(15, 10, 80)), dict(kind="circle", centre=(0.4, 0.3, 80), snap="center", d="30")]
        through = CYL - HOLE15 * 80
        f_through = "pi*30^2*80 - pi*15^2*80 = 169646.003"
        ops = []
        if seq:
            ops.append(op((8, 0, 80), "-10", CYL - HOLE15 * 10, "pi*30^2*80 - pi*15^2*10", mode=mode))
            ops.append(op((8, 0, 70), "-70", through, f_through + " (the floor of the pocket pulled 70 down to the bottom)", kind="face", before=seq, normal=(0, 0, 1), area=HOLE15))
        elif upto:
            ops.append(op((8, 0, 80), "upto", through, f_through + " (up to the bottom edge)", mode=mode, upto=ring(30, 0)))
        elif depth == "-30":
            ops.append(op((8, 0, 80), "-30", CYL - HOLE15 * 30, "pi*30^2*80 - pi*15^2*30 = 204988.921", mode=mode))
        else:
            ops.append(op((8, 0, 80), depth, through, f_through, mode=mode))
        runs.append(dict(id=f"S1{var}", scenario="S1", fixture=["cylinder 30 80"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[CYL]))

    s1("a")
    s1("b", mode="cut")
    s1("c", upto=True)
    s1("d", depth="-30")
    s1("e", moved=True)
    s1("f", moved=True, mode="cut", upto=True)
    s1("g", seq="none")
    s1("h", seq="select")

    # S2: the same circle on a plane 20 mm above the top face, cut up to the bottom face
    def s2(var, moved=False, mode="auto", depth="upto", seq=None):
        sk = [dict(kind="sketch_face", at=(15, 10, 80), offset="20"), dict(kind="circle", centre=(0.4, 0.3, 100), snap="center", d="30")]
        through = CYL - HOLE15 * 80
        f_through = "pi*30^2*80 - pi*15^2*80 = 169646.003"
        ops = []
        if seq:
            ops.append(op((8, 0, 100), "-30", CYL - HOLE15 * 10, "pi*30^2*80 - pi*15^2*(30-20)", mode=mode))
            ops.append(op((8, 0, 70), "-70", through, f_through + " (the floor pulled to the bottom)", kind="face", before=seq, normal=(0, 0, 1), area=HOLE15))
        elif depth == "upto":
            ops.append(op((8, 0, 100), "upto", through, f_through + " (from 20 mm above, up to the bottom edge)", mode=mode, upto=ring(30, 0)))
        elif depth == "-60":
            ops.append(op((8, 0, 100), "-60", CYL - HOLE15 * 40, "pi*30^2*80 - pi*15^2*(60-20) = 197920.337", mode=mode))
        else:
            ops.append(op((8, 0, 100), depth, through, f_through + " (100 mm down from 20 mm above)", mode=mode))
        runs.append(dict(id=f"S2{var}", scenario="S2", fixture=["cylinder 30 80"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[CYL]))

    s2("a")
    s2("b", mode="cut")
    s2("c", depth="-100")
    s2("d", depth="-60")
    s2("e", moved=True)
    s2("f", moved=True, mode="cut", depth="-100")
    s2("g", seq="none")
    s2("h", seq="select")

    # S3: a box 100 x 60 x 40, a rectangle 80 x 20 from the middle of the front edge over the right edge (x 50..130, y 0..20): 50 x 20 on the body
    # (the floor of the pocket is seen from the default view, from the front)
    def s3(var, moved=False, mode="auto", depth="-10", seq=None):
        sk = [dict(kind="sketch_face", at=(30, 20, 40)), dict(kind="rect", corner=(50, 0, 40), snap="midpoint", toward=(75, 15, 40), w="80", h="20")]
        a = 50 * 20
        ops = []
        if seq:
            ops.append(op((75, 10, 40), "-10", BOX - a * 10, "100*60*40 - (50*20)*10", mode=mode))
            ops.append(op((75, 10, 30), "-10", BOX - a * 20, "100*60*40 - (50*20)*20 = 220000", kind="face", before=seq, normal=(0, 0, 1), area=1000.0))
        elif depth == "upto":
            ops.append(op((75, 10, 40), "upto", BOX - a * 40, "100*60*40 - (50*20)*40 = 200000 (up to the bottom edge)", mode=mode,
                          upto=edge_points((0, 0, 0), (50, 0, 0)), clip=dict(faces=[[(0, 0), (100, 0), (100, 60), (0, 60)]], depth=40, height=40) if moved else None))
        elif depth == "-50":
            ops.append(op((75, 10, 40), "-50", BOX - a * 40, "100*60*40 - (50*20)*40 = 200000 (through)", mode=mode))
        else:
            ops.append(op((75, 10, 40), "-10", BOX - a * 10, "100*60*40 - (50*20)*10 = 230000", mode=mode,
                          clip=dict(faces=[[(0, 0), (100, 0), (100, 60), (0, 60)]], depth=10, height=40) if moved else None))
        runs.append(dict(id=f"S3{var}", scenario="S3", fixture=["box 100 60 40"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[BOX]))

    s3("a")
    s3("b", mode="cut")
    s3("c", depth="upto")
    s3("d", depth="-50")
    s3("e", moved=True)
    s3("f", moved=True, mode="cut", depth="upto")
    s3("g", seq="none")
    s3("h", seq="select")

    # S4: a box, a circle D 20 on its front face, added 20 mm, then the end of the boss pulled back to 5 mm
    def s4(var, moved=False, mode1="auto", mode2="auto", seq="none"):
        sk = [dict(kind="sketch_face", at=(20, 0, 8)), dict(kind="circle", centre=(50, 0, 20), d="20")]
        ops = [
            op((52, 0, 20), "20", BOX + PI * 10 ** 2 * 20, "100*60*40 + pi*10^2*20 = 246283.185", mode=mode1),
            op((52, -20, 20), "-15", BOX + PI * 10 ** 2 * 5, "100*60*40 + pi*10^2*5 = 241570.796 (the end face of the boss pulled back by 15)", kind="face",
               mode=mode2, before=seq, normal=(0, -1, 0), area=PI * 100),
        ]
        runs.append(dict(id=f"S4{var}", scenario="S4", fixture=["box 100 60 40"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[BOX]))

    # R3-6: the circle cut as a hole through the box along Y, up to the top edge of the back face or through by a number
    def s4_hole(var, moved=False, mode="auto", depth="upto"):
        sk = [dict(kind="sketch_face", at=(20, 0, 8)), dict(kind="circle", centre=(50, 0, 20), d="20")]
        f = "100*60*40 - pi*10^2*60 = 221150.444"
        ops = [op((52, 0, 20), depth, BOX - PI * 10 ** 2 * 60, f + (" (up to the top edge of the back face)" if depth == "upto" else " (through)"), mode=mode,
                  upto=edge_points((0, 60, 40), (100, 60, 40)) if depth == "upto" else None)]
        runs.append(dict(id=f"S4{var}", scenario="S4", fixture=["box 100 60 40"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[BOX]))

    s4_hole("h")
    s4_hole("i", mode="cut", depth="-70")
    s4_hole("j", moved=True, mode="cut")
    s4("a")
    s4("b", mode1="add", mode2="cut")
    s4("c", seq="select")
    s4("d", moved=True)
    s4("e", moved=True, mode1="add", mode2="cut", seq="select")
    s4("f", mode1="add")
    s4("g", moved=True, seq="select")

    # S5: two boxes 50 x 60 x 40 side by side with no gap, a rectangle 50 x 30 over both (x 25..75, y 0..30), cut through both
    def s5(var, moved=False, mode="auto", depth="-50", seq=None):
        sk = [dict(kind="sketch_face", at=(10, 40, 40)), dict(kind="rect", corner=(25, 0, 40), snap="midpoint", toward=(40, 15, 40), w="50", h="30")]
        a = 25 * 30
        half = 50 * 60 * 40
        BOTH = [[(0, 0), (50, 0), (50, 60), (0, 60)], [(50, 0), (100, 0), (100, 60), (50, 60)]]
        ops = []
        if seq:
            ops.append(op((35, 15, 40), "-10", [half - a * 10] * 2, "each 50*60*40 - (25*30)*10 = 112500", mode=mode, count=2))
            ops.append(op((35, 15, 30), "-30", [half - a * 40, half - a * 10], "50*60*40 - (25*30)*40 = 90000 and 112500 (the floor in the first box pulled to the bottom)",
                          kind="face", count=2, before=seq, normal=(0, 0, 1), area=750.0))
        elif depth == "upto":
            ops.append(op((35, 15, 40), "upto", [half - a * 40] * 2, "each 50*60*40 - (25*30)*40 = 90000 (up to the bottom edge)", mode=mode, count=2,
                          upto=edge_points((0, 0, 0), (50, 0, 0)), clip=dict(faces=BOTH, depth=40, height=40) if moved else None))
        elif depth == "-10":
            ops.append(op((35, 15, 40), "-10", [half - a * 10] * 2, "each 50*60*40 - (25*30)*10 = 112500", mode=mode, count=2))
        else:
            ops.append(op((35, 15, 40), depth, [half - a * 40] * 2, "each 50*60*40 - (25*30)*40 = 90000 (through both)", mode=mode, count=2,
                          clip=dict(faces=BOTH, depth=40, height=40) if moved else None))
        runs.append(dict(id=f"S5{var}", scenario="S5", fixture=["box 50 60 40", "box 50 60 40", "move 50 0 0 body 2"], bodies=2, moved=moved, sketch=sk, ops=ops,
                         v0=[half, half]))

    s5("a")
    s5("b", mode="cut")
    s5("c", depth="upto")
    s5("d", depth="-10")
    s5("e", moved=True)
    s5("f", moved=True, mode="cut", depth="upto")
    s5("g", seq="none")
    s5("h", seq="select")

    # S6: a tube D 50 / 40, 60 long, a ring (circles D 50 and D 40) on its end, added 10 mm
    def s6(var, moved=False, mode="auto", depth="10", seq=None):
        sk = [dict(kind="sketch_face", at=(22.5, 0, 60), zoom=True), dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="50"),
              dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="40")]
        v0 = TUBE_A * 60
        ops = []
        if seq:
            ops.append(op((0, 22.5, 60), "10", TUBE_A * 70, "pi*(25^2-20^2)*70", mode=mode))
            ops.append(op((0, 22.5, 70), "10", TUBE_A * 80, "pi*(25^2-20^2)*80 = 56548.668 (the new end pulled 10 more)", kind="face", before=seq, normal=(0, 0, 1), area=TUBE_A))
        elif depth == "-10":
            ops.append(op((0, 22.5, 60), "-10", TUBE_A * 50, "pi*(25^2-20^2)*50 = 35342.917", mode=mode))
        else:
            ops.append(op((0, 22.5, 60), depth, TUBE_A * 70, "pi*(25^2-20^2)*70 = 49480.084", mode=mode))
        runs.append(dict(id=f"S6{var}", scenario="S6", fixture=["cylinder 25 60", "hole points 0 0 60 diameter 40 through"], bodies=1, moved=moved, sketch=sk,
                         ops=ops, v0=[v0]))

    # R3-6: regions whose outer circle lies on the outer wall but that are not the whole end (refused on the turned tube in R3-5): a ring D 50 / 42 added and
    # cut up to the bottom edge or through, a disc D 50 added; and a distance of the other sign in the mode Add (the status line says the sign is not used)
    TUBE42 = PI * (25 ** 2 - 21 ** 2)
    def s6_wall(var, moved=False, mode="auto", depth="10", inner="42"):
        sk = [dict(kind="sketch_face", at=(22.5, 0, 60), zoom=True), dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="50")]
        if inner:
            sk.append(dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d=inner))
        v0 = TUBE_A * 60
        target = (0, 23, 60) if inner else (0, 10, 60)
        if depth == "10":
            area = TUBE42 if inner else PI * 625
            f = ("pi*(25^2-20^2)*60 + pi*(25^2-21^2)*10 = 48192.031" if inner else "pi*(25^2-20^2)*60 + pi*25^2*10 = 62046.455")
            ops = [op(target, "10", v0 + area * 10, f, mode=mode)]
        else:
            left = PI * (21 ** 2 - 20 ** 2) * 60
            ops = [op(target, depth, left, "pi*(21^2-20^2)*60 = 7728.317 (the ring D 50 / 42 taken off the whole length: a tube D 42 / 40 is left)", mode=mode,
                      upto=ring(25, 0) if depth == "upto" else None)]
        runs.append(dict(id=f"S6{var}", scenario="S6", fixture=["cylinder 25 60", "hole points 0 0 60 diameter 40 through"], bodies=1, moved=moved, sketch=sk,
                         ops=ops, v0=[v0]))

    s6_wall("h", moved=True)
    s6_wall("i", moved=True, mode="cut", depth="upto")
    s6_wall("j", mode="cut", depth="-70")
    s6_wall("k", moved=True, inner=None)
    s6_sign = dict(id="S6l", scenario="S6", fixture=["cylinder 25 60", "hole points 0 0 60 diameter 40 through"], bodies=1, moved=False,
                   sketch=[dict(kind="sketch_face", at=(22.5, 0, 60), zoom=True), dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="50"),
                           dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="40")],
                   ops=[op((0, 22.5, 60), "-10", TUBE_A * 70, "pi*(25^2-20^2)*70 = 49480.084 (-10 in the mode Add adds 10)", mode="add",
                           status_has="znam\u00e9nko")], v0=[TUBE_A * 60])
    runs.append(s6_sign)
    s6("a")
    s6("b", mode="add")
    s6("c", moved=True)
    s6("d", moved=True, mode="add")
    s6("e", seq="none")
    s6("f", seq="select")
    s6("g", depth="-10")

    # S7: a cylinder D 60 x 80 with its top edge rounded R 5, the top face pulled up 20 mm (the round goes with it)
    def s7(var, moved=False, mode="auto", depth="20", seq=None):
        v0 = CYL - ROUND_LOSS
        f0 = "pi*30^2*80 - 2*pi*(30 - x)*A, A = (1 - pi/4)*5^2, x = 5*(10 - 3*pi)/(12 - 3*pi)"
        ops = []
        if seq:
            ops.append(op((10, 5, 80), "20", v0 + PI * 900 * 20, f0 + " + pi*30^2*20", mode=mode, kind="face", normal=(0, 0, 1), area=PI * 625))
            ops.append(op((10, 5, 100), "10", v0 + PI * 900 * 30, f0 + " + pi*30^2*30", kind="face", before=seq, normal=(0, 0, 1), area=PI * 625))
        elif depth == "-20":
            ops.append(op((10, 5, 80), "-20", v0 - PI * 900 * 20, f0 + " - pi*30^2*20", mode=mode, kind="face", normal=(0, 0, 1), area=PI * 625))
        else:
            ops.append(op((10, 5, 80), depth, v0 + PI * 900 * 20, f0 + " + pi*30^2*20", mode=mode, kind="face", normal=(0, 0, 1), area=PI * 625))
        runs.append(dict(id=f"S7{var}", scenario="S7", fixture=["cylinder 30 80", "round 5 near 30 0 80"], bodies=1, moved=moved, sketch=[], ops=ops, v0=[v0],
                         faces_stay=True))

    # R3-6: the rounded top pulled down up to the top edge of a box 20 x 20 x 50 standing beside the cylinder on the side of -X, where no panel covers it
    # (the round goes with the face)
    def s7_upto(var, moved=False):
        v0 = CYL - ROUND_LOSS
        f0 = "pi*30^2*80 - 2*pi*(30 - x)*A, A = (1 - pi/4)*5^2, x = 5*(10 - 3*pi)/(12 - 3*pi)"
        side = 20 * 20 * 50
        ops = [op((10, 5, 80), "upto", [v0 - PI * 900 * 30, side], f0 + " - pi*30^2*30 (up to the top of the box beside, 50 high), and the box 20*20*50 = 20000",
                  kind="face", normal=(0, 0, 1), area=PI * 625, count=2, upto=edge_points((-60, -10, 50), (-40, -10, 50)))]
        runs.append(dict(id=f"S7{var}", scenario="S7", fixture=["cylinder 30 80", "round 5 near 30 0 80", "box 20 20 50", "move -60 -10 0 body 2"], bodies=2,
                         moved=moved, sketch=[], ops=ops, v0=[v0, side], faces_stay=True))

    s7_upto("h")
    s7_upto("i", moved=True)
    s7("a")
    s7("b", mode="add")
    s7("c", moved=True)
    s7("d", moved=True, mode="add")
    s7("e", depth="-20")
    s7("f", seq="none")
    s7("g", seq="select")

    # S8: a box with a chamfer 20 mm at 45 degrees along its top front edge, a circle D 10 on the chamfer, cut 10 mm square to the chamfer
    def s8(var, moved=False, mode="auto", seq=None, select_first=False):
        sk = [dict(kind="sketch_face", at=(25, 10, 30)), dict(kind="circle", centre=(50, 10, 30), d="10")]
        n_in = (0, 1 / math.sqrt(2), -1 / math.sqrt(2))
        floor10 = tuple(c + 10 * n for c, n in zip((51, 10, 30), n_in))
        ops = []
        f0 = "100*60*40 - 20*20/2*100"
        if seq:
            ops.append(op((51, 10, 30), "-10", CHAMFERED - PI * 25 * 10, f0 + " - pi*5^2*10", mode=mode))
            ops.append(op(floor10, "-5", CHAMFERED - PI * 25 * 15, f0 + " - pi*5^2*15 = 218821.903 (the floor pulled 5 deeper)", kind="face", before=seq,
                          normal=(0, -1 / math.sqrt(2), 1 / math.sqrt(2)), area=PI * 25))
        else:
            ops.append(op((51, 10, 30), "-10", CHAMFERED - PI * 25 * 10, f0 + " - pi*5^2*10 = 219214.602", mode=mode,
                          before="select" if select_first else "none"))
        runs.append(dict(id=f"S8{var}", scenario="S8", fixture=["box 100 60 40", "chamfer 20 near 50 0 40"], bodies=1, moved=moved, sketch=sk, ops=ops,
                         v0=[CHAMFERED], floor_normal=floor10))

    # R3-6: the circle on the chamfer cut square to it up to the bottom front edge (the end plane through that edge, square to the cut: 10*sqrt(2) deep) or
    # through by a number (the hole leaves the box through its bottom, at 45 degrees: the volume of the round hole up to the middle of its slanted end)
    def s8_far(var, moved=False, mode="auto", depth="upto"):
        sk = [dict(kind="sketch_face", at=(25, 10, 30)), dict(kind="circle", centre=(50, 10, 30), d="10")]
        f0 = "100*60*40 - 20*20/2*100"
        if depth == "upto":
            ops = [op((51, 10, 30), "upto", CHAMFERED - PI * 25 * 10 * math.sqrt(2), f0 + " - pi*5^2*10*sqrt(2) = 218889.279 (up to the bottom front edge)",
                      mode=mode, upto=edge_points((0, 0, 0), (100, 0, 0)))]
        else:
            ops = [op((51, 10, 30), depth, CHAMFERED - PI * 25 * 30 * math.sqrt(2), f0 + " - pi*5^2*30*sqrt(2) = 216667.838 (through the bottom)", mode=mode)]
        runs.append(dict(id=f"S8{var}", scenario="S8", fixture=["box 100 60 40", "chamfer 20 near 50 0 40"], bodies=1, moved=moved, sketch=sk, ops=ops,
                         v0=[CHAMFERED]))

    s8_far("h")
    s8_far("i", mode="cut", depth="-60")
    s8_far("j", moved=True)
    s8("a")
    s8("b", mode="cut")
    s8("c", moved=True)
    s8("d", moved=True, mode="cut")
    s8("e", seq="none")
    s8("f", seq="select")
    s8("g", select_first=True)

    # S9: a star of 5 tips (radii 25 and 10) on the top of a box, cut 5 mm, then the floor of the star pulled up 10 mm (5 mm above the top)
    def s9(var, moved=False, mode1="auto", mode2="auto", seq="none", up="10"):
        sk = [dict(kind="sketch_face", at=(15, 10, 40)), dict(kind="star", centre=(50, 30, 40), tips="5", outer="25", inner="10", angle="90")]
        f_star = "5*25*10*sin(pi/5)"
        if up in ("upto", "through"):
            # the star alone, cut to the bottom: up to the bottom front edge, or through by a number
            ops = [op((50, 30, 40), "upto" if up == "upto" else "-50", BOX - STAR * 40, f"100*60*40 - {f_star}*40 = 210610.737", mode=mode1,
                      upto=edge_points((0, 0, 0), (100, 0, 0)) if up == "upto" else None)]
            runs.append(dict(id=f"S9{var}", scenario="S9", fixture=["box 100 60 40"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[BOX]))
            return
        ops = [op((50, 30, 40), "-5", BOX - STAR * 5, f"100*60*40 - {f_star}*5 = 236326.342", mode=mode1)]
        if up == "10":
            ops.append(op((50, 30, 35), "10", BOX + STAR * 5, f"100*60*40 + {f_star}*5 = 243673.658 (the floor 10 up: 5 mm above the top)", kind="face", mode=mode2,
                          before=seq, normal=(0, 0, 1), area=STAR))
        else:
            ops.append(op((50, 30, 35), "5", BOX, "100*60*40 = 240000 (the floor back to the top)", kind="face", mode=mode2, before=seq, normal=(0, 0, 1), area=STAR))
        runs.append(dict(id=f"S9{var}", scenario="S9", fixture=["box 100 60 40"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[BOX]))

    s9("a")
    s9("b", mode1="cut", mode2="add")
    s9("c", moved=True)
    s9("d", moved=True, mode1="cut", mode2="add")
    s9("e", seq="select")
    s9("f", moved=True, seq="select")
    s9("g", up="5")
    s9("h", up="upto")
    s9("i", moved=True, mode1="cut", up="through")
    # S11 (R3-6): a pin D 50 x 60 turned and moved, a circle D 50 on its end (on the round wall), a collar added or removed 10 mm
    PIN = PI * 25 ** 2 * 60

    def s11(var, moved=True, mode="auto", depth="10"):
        sk = [dict(kind="sketch_face", at=(10, 5, 60), zoom=True), dict(kind="circle", centre=(0.3, 0.2, 60), snap="center", d="50")]
        sign = 1 if depth == "10" else -1
        ops = [op((8, 3, 60), depth, PIN + sign * PI * 625 * 10, f"pi*25^2*60 {'+' if sign > 0 else '-'} pi*25^2*10 = {PIN + sign * PI * 6250:.3f}", mode=mode)]
        runs.append(dict(id=f"S11{var}", scenario="S11", fixture=["cylinder 25 60"], bodies=1, moved=moved, sketch=sk, ops=ops, v0=[PIN]))

    s11("a")
    s11("b", mode="add")
    s11("c", mode="cut", depth="-10")
    return runs


RUNS = scenario_runs()
# the runs added in R3-6 (the variants the round of R3-5 did not have, and the cases of the round wall of a turned body)
NEW_R36 = ["S4h", "S4i", "S4j", "S6h", "S6i", "S6j", "S6k", "S6l", "S7h", "S7i", "S8h", "S8i", "S8j", "S11a", "S11b", "S11c"]


def variant_text(r):
    """The variant in words (Czech, for the overview picture and the report)."""
    parts = []
    modes = {o["mode"] for o in r["ops"]}
    parts.append("ru\u010dn\u011b" if modes - {"auto"} else "Auto")
    depths = []
    for o in r["ops"]:
        if o["depth"] == "upto":
            depths.append("A\u017e k")
        else:
            depths.append(o["depth"])
    parts.append(" + ".join(depths))
    parts.append("posunut\u00e9" if r["moved"] else "v po\u010d\u00e1tku")
    if len(r["ops"]) > 1:
        parts.append("po V\u00fdb\u011bru" if r["ops"][-1]["before"] == "select" else "hned po sob\u011b")
    elif r["ops"][0]["before"] == "select":
        parts.append("po V\u00fdb\u011bru")
    return ", ".join(parts)


if __name__ == "__main__":
    for r in RUNS:
        print(r["id"], variant_text(r), [round(o["expect"], 3) if not isinstance(o["expect"], list) else [round(x, 3) for x in o["expect"]] for o in r["ops"]])
    print(len(RUNS), "runs")

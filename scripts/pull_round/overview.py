#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The overview picture of a round (R3-5): every picture of every run, in the order of the runs, each labelled with the run, the picture, the variant and the
verdict (green passed, red an error), made by ImageMagick from the pictures and the results that run.py wrote.

    python3 scripts/pull_round/overview.py --out <the folder of run.py> --png <overview.png> [--skip S10] [--cols 12]
"""
import argparse, json, os, subprocess, tempfile

PASSED = "pro\u0161lo"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--png", required=True)
    ap.add_argument("--skip", nargs="*", default=["S10"])
    ap.add_argument("--cols", type=int, default=12)
    a = ap.parse_args()
    runs = json.load(open(os.path.join(a.out, "vysledky.json")))
    runs = [r for r in runs if r["scenario"] not in a.skip and r["id"] not in a.skip]
    font = "DejaVu-Sans"
    with tempfile.TemporaryDirectory() as tmp:
        tiles = []
        for r in runs:
            ok = r["verdict"] == PASSED
            for s in r["shots"]:
                p = s if os.path.isabs(s) else os.path.join(a.out, s)
                p = os.path.join(a.out, os.path.basename(p))
                if not os.path.exists(p):
                    continue
                name = os.path.basename(p)[len(r["id"]) + 1:-4]
                t = os.path.join(tmp, f"{len(tiles):04d}.png")
                label = f"{r['id']} {name}: {r['verdict']}\n{r['variant']}"
                subprocess.run(["convert", p, "-resize", "320x200", "-background", "#1e1e1e", "-fill", "#7fd27f" if ok else "#ff7a6e", "-font", font,
                                "-pointsize", "12", f"label:{label}", "-gravity", "center", "-append", t], check=True)
                tiles.append(t)
        subprocess.run(["montage", *tiles, "-tile", f"{a.cols}x", "-geometry", "+4+4", "-background", "#111111", "-depth", "8", a.png], check=True)
    print(f"{a.png}: {len(tiles)} pictures of {len(runs)} runs")


if __name__ == "__main__":
    main()

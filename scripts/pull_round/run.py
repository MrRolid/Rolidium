#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The round of tests of Pull and cuts in the real window (R3-5): every run of cases.py starts its own copy of the program in a virtual X server, in Czech,
on a model made by the command line of the same program, and drive.py makes the run with the mouse and the keyboard. The results go into
<out>/vysledky.json and the screenshots into <out>/.

Usage: scripts/pull_round/run.py --bin <rolidium> --out <folder> [S1a S3 ...]   (a scenario name runs all its variants; default: all runs)
       scripts/pull_round/run.py --bin <rolidium> --out <folder> --file <model.rolidium> --plan <plan.json>   (a run on a ready model: the plan, a list of runs as in cases.py, is kept outside the repository)"""
import argparse, json, os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import cases  # noqa: E402


def points_of(run):
    """The named points the driver needs, moved with the body."""
    pts = {}
    for i, s in enumerate(run["sketch"]):
        if s["kind"] == "sketch_face":
            pts[f"s{i}"] = s["at"]
        elif s["kind"] in ("circle", "star"):
            pts[f"s{i}"] = s["centre"]
        elif s["kind"] == "rect":
            pts[f"s{i}"] = s["corner"]
            pts[f"w{i}"] = s["toward"]
    for k, o in enumerate(run["ops"]):
        pts[f"t{k}"] = o["target"]
        if o.get("normal"):
            # more points on the face round the target: the first whose face under the pointer has the normal of the target is clicked
            n = o["normal"]
            a = (1.0, 0.0, 0.0) if abs(n[0]) < 0.9 else (0.0, 1.0, 0.0)
            u = (n[1] * a[2] - n[2] * a[1], n[2] * a[0] - n[0] * a[2], n[0] * a[1] - n[1] * a[0])
            lu = sum(c * c for c in u) ** 0.5
            u = tuple(c / lu for c in u)
            v = (n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0])
            for j, (du, dv) in enumerate([(2, 0), (-2, 0), (0, 2), (0, -2), (4, 0), (-4, 0), (0, 4), (0, -4), (6, 0), (0, 6)]):
                pts[f"t{k}_{j}"] = tuple(o["target"][i] + du * u[i] + dv * v[i] for i in range(3))
        if o.get("clip"):
            # the corners of the first face the rectangle is clipped to: the driver maps the plane of the face to the screen by them (the target of a
            # rectangle drawn on a turned face is known only when it is drawn)
            for j, (x, y) in enumerate(o["clip"]["faces"][0]):
                pts[f"h{k}_{j}"] = (x, y, o["clip"]["height"])
        for j, u in enumerate(o.get("upto") or []):
            pts[f"u{k}_{j}"] = u
    for j, r in enumerate(run.get("repair") or []):
        pts["repair" if j == 0 else f"repair_{j}"] = r
    if run.get("floor_normal"):
        pts["floor"] = run["floor_normal"]
    moved = run.get("moved", False)
    return ";".join(f"{n}=" + ",".join(f"{c:.6f}" for c in cases.transform(p, moved)) for n, p in pts.items())


def one(run, binary, out, results, model=None, memory=None, timeout=900):
    w = tempfile.mkdtemp(prefix=f"r35-{run['id']}-", dir="/tmp")
    mdl = os.path.join(w, "model.rolidium")
    if model:
        shutil.copy(model, mdl)
    cmds = list(run.get("fixture", []))
    if run.get("moved"):
        cmds += cases.move_commands(run["bodies"])
    if cmds:
        r = subprocess.run([binary, "cli", "exec", *cmds, "--file", mdl, "--save"], capture_output=True, text=True, timeout=300)
        if r.returncode != 0:
            print("FIXTURE FAILED", run["id"], r.stdout[-500:], r.stderr[-500:])
            results.append(dict(id=run["id"], scenario=run["scenario"], verdict="chyba", problems=[f"the fixture failed: {r.stderr[-300:]}"], ops=[]))
            return
    os.makedirs(os.path.join(w, "rolidium"), exist_ok=True)
    with open(os.path.join(w, "rolidium", "settings.conf"), "w") as f:
        f.write("check_updates=no\nsound=false\nlanguage=cs\n")
    case_path = os.path.join(w, "case.json")
    run = dict(run, variant=cases.variant_text(run) if "variant" not in run else run["variant"])
    run["ops"] = [dict(o, normal_world=cases.rotate(o.get("normal"), run.get("moved", False))) for o in run["ops"]]
    with open(case_path, "w") as f:
        json.dump(run, f)
    out_json = os.path.join(w, "result.json")
    env = dict(os.environ, HOME=w, XDG_CONFIG_HOME=w, XDG_STATE_HOME=os.path.join(w, "state"), XDG_DATA_HOME=os.path.join(w, "data"),
               ROLIDIUM_APP_BIN=binary, ROLIDIUM_PROBE=os.path.join(w, "probe.json"), ROLIDIUM_PROBE_POINTS=points_of(run), ROLIDIUM_MODEL=mdl,
               ROLIDIUM_WORK=w, ROLIDIUM_NO_SOUND="1", ROUND_CASE=case_path, ROUND_OUT=out_json, ROUND_SHOTS=out, GUI_SHOTS=out,
               PYTHONPATH=os.path.join(ROOT, "scripts"), LANG="cs_CZ.UTF-8")
    app = f"'{binary}' '{mdl}'"
    if memory:
        app = f"systemd-run --user --scope -q -p MemoryMax={memory} {app}"
    script = f"""
      {app} >'{w}/app.log' 2>&1 &
      APP=$!
      for i in $(seq 1 120); do [ -s '{w}/probe.json' ] && break; sleep 0.25; done
      sleep 2
      python3 '{HERE}/drive.py'
      RC=$?
      kill $APP 2>/dev/null; wait $APP 2>/dev/null
      exit $RC
    """
    t0 = time.time()
    try:
        subprocess.run(["timeout", str(timeout), "xvfb-run", "-a", "-s", "-screen 0 1280x800x24", "bash", "-c", script], env=env, timeout=timeout + 30)
    except subprocess.TimeoutExpired:
        pass
    try:
        r = json.load(open(out_json))
    except Exception:
        r = dict(id=run["id"], scenario=run["scenario"], verdict="chyba", problems=["the run left no result (timeout or crash)"], ops=[])
    r["variant"] = run["variant"]
    r["seconds"] = round(time.time() - t0, 1)
    r["app_log_tail"] = open(os.path.join(w, "app.log"), errors="replace").read()[-1500:] if os.path.exists(os.path.join(w, "app.log")) else ""
    results.append(r)
    print(f"== {run['id']} {r['verdict']} ({r['seconds']} s) {r.get('problems')}", flush=True)
    shutil.rmtree(w, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--file")
    ap.add_argument("--plan")
    ap.add_argument("--memory")
    ap.add_argument("--append", action="store_true")
    ap.add_argument("only", nargs="*")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    res_path = os.path.join(a.out, "vysledky.json")
    results = json.load(open(res_path)) if a.append and os.path.exists(res_path) else []
    if a.plan:
        runs = json.load(open(a.plan))
    else:
        runs = [r for r in cases.RUNS if not a.only or r["id"] in a.only or r["scenario"] in a.only]
    for run in runs:
        results = [r for r in results if r["id"] != run["id"]]
        one(run, a.bin, a.out, results, model=a.file, memory=a.memory)
        with open(res_path, "w") as f:
            json.dump(results, f, ensure_ascii=False, indent=1)
    ok = sum(1 for r in results if r["verdict"] == "pro\u0161lo")
    print(f"{ok} of {len(results)} runs passed")


if __name__ == "__main__":
    main()

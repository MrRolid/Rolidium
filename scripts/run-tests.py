#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""Runs the tests of all crates, every test program by itself, and explains their number (R4-2): the tests marked in the source, the tests that the programs know, and what each of
them did have to agree. The sum of R4-1 lacked 13 tests, because the library rolidium_cli and the program rolidium-cli give test programs of one name and the log of the second one
was written over the log of the first.

  cargo test --workspace --no-run 2>&1 | tee build.log
  scripts/run-tests.py build.log <folder for the logs> [--jobs 3] [--limit 3000] [--late smoke,perf] [--only text]

A program of `--late` runs alone after the others (the ones that measure times). The exit code is 0 when nothing failed and the numbers agree."""
import argparse, collections, concurrent.futures, os, re, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LATE = "smoke,helper_process,big_document,perf,mcp_queue,zoom_keeps_faces,rolidium"
MARK = re.compile(r"(?m)^\s*#\[test\]")


def programs(log):
    out = []
    for line in open(log):
        m = re.search(r"Executable (?:unittests )?(\S+) \((\S+)\)", line)
        if not m:
            continue
        exe = m.group(2) if m.group(2).startswith("/") else os.path.join(ROOT, m.group(2))
        crate = re.search(r"crates/([a-z0-9-]+)/", open(exe + ".d").readline()).group(1)
        out.append((crate, m.group(1), exe))
    return out


def names(p, *more):
    crate, _, exe = p
    r = subprocess.run([exe, "--list", *more], cwd=f"{ROOT}/crates/{crate}", capture_output=True, text=True, timeout=120)
    return [x[:-6] for x in r.stdout.splitlines() if x.endswith(": test")]


def run(p, folder, limit):
    crate, target, exe = p
    # the name of the program with its hash: two programs never share a log
    log = os.path.join(folder, f"{crate}--{os.path.basename(exe)}.log")
    start = time.time()
    env = dict(os.environ, CARGO_MANIFEST_DIR=f"{ROOT}/crates/{crate}")
    with open(log, "w") as f:
        try:
            code = subprocess.run([exe], cwd=f"{ROOT}/crates/{crate}", stdout=f, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=env, timeout=limit).returncode
        except subprocess.TimeoutExpired:
            code = "timeout"
    text = open(log, errors="replace").read()
    r = re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", text, re.M)
    failed = sorted(set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. .*FAILED", text, re.M)) | set(re.findall(r"^    (\S+)$", text.rsplit("\nfailures:\n", 1)[-1], re.M) if "\nfailures:\n" in text else []))
    return p, code, tuple(map(int, r[-1])) if r else None, time.time() - start, failed, log


def main():
    a = argparse.ArgumentParser()
    a.add_argument("build_log"), a.add_argument("folder")
    a.add_argument("--jobs", type=int, default=3), a.add_argument("--limit", type=int, default=3000)
    a.add_argument("--late", default=LATE), a.add_argument("--only", default="")
    a = a.parse_args()
    os.makedirs(a.folder, exist_ok=True)
    all_ = programs(a.build_log)
    # the programs without the harness of Rust (helper_process) run their own checks and know no names
    bare = [p for p in all_ if p[1].endswith("helper_process.rs")]
    marked = collections.Counter()
    for d, _, files in os.walk(f"{ROOT}/crates"):
        for f in files:
            if f.endswith(".rs"):
                path = os.path.join(d, f)
                crate = path.split("/crates/")[1].split("/")[0]
                marked[(crate, "src" if "/src/" in path else "tests/" + f)] += len(MARK.findall(open(path).read()))
    known = {p: names(p) for p in all_ if p not in bare}
    known_by = collections.Counter()
    for p, n in known.items():
        known_by[(p[0], "src" if p[1].startswith("src") else p[1])] += len(n)
    problems = [f"{k}: marked in the source {marked[k]}, known to the program {known_by[k]}" for k in sorted(set(marked) | set(known_by)) if marked[k] != known_by[k]]
    todo = [p for p in all_ if a.only in f"{p[0]} {p[1]}"]
    late_names = set(a.late.split(","))
    late = [p for p in todo if re.sub(r"-[0-9a-f]{16}$", "", os.path.basename(p[2])) in late_names]
    done = []
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        for r in pool.map(lambda p: run(p, a.folder, a.limit), [p for p in todo if p not in late]):
            done.append(r)
    done += [run(p, a.folder, a.limit) for p in late]
    total = [0, 0, 0]
    for p, code, result, seconds, failed, log in done:
        if p in bare:
            if code != 0:
                problems.append(f"{p[0]} {p[1]}: code {code}, {log}")
            continue
        if result is None:
            problems.append(f"{p[0]} {p[1]}: no result (code {code}), {len(known[p])} tests are missing, {log}")
            continue
        total = [x + y for x, y in zip(total, result)]
        if sum(result) != len(known[p]):
            problems.append(f"{p[0]} {p[1]}: {sum(result)} results of {len(known[p])} tests")
        if code != 0:
            problems.append(f"{p[0]} {p[1]}: code {code}, failed {failed}, {log}")
    n = sum(len(known[p]) for p in todo if p not in bare)
    print(f"marked in the source {sum(marked.values())}, known to the programs {sum(known_by.values())} in {len(all_)} programs ({len(bare)} without the harness)")
    print(f"passed {total[0]}, failed {total[1]}, ignored {total[2]}: {sum(total)} of {n}")
    for x in problems:
        print("PROBLEM", x)
    sys.exit(1 if problems or total[1] else 0)


if __name__ == "__main__":
    main()

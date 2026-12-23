#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The buttons Copy of the Live MCP panel gave nothing on a real computer (the clipboard of the window library was not built in). Now another program (arboard, as xclip would) reads the clipboard of the
desktop after the click: the command for Claude Code, then the JSON for Claude Desktop; the button 'Save to a file' writes both to the home folder and shows the path.
"Copied" stands for 3 s beside the button that was pressed and moves nothing: in a line of its own it moved 'Save to a file' by 18 points and a click there missed (R3-9)."""
# FIXTURE: box 20 20 5
# ENV: ROLIDIUM_LIVE_CHANNEL=/tmp/rolidium-t88.sock
from guitest import *
import subprocess

BIN = os.environ["ROLIDIUM_APP_BIN"]
READ = os.path.join(os.path.dirname(BIN), "examples", "readclip")
check(os.path.exists(READ), f"the program that reads the clipboard is built: {READ}")


def clip():
    r = subprocess.run([READ], capture_output=True, text=True, timeout=20)
    return r.stdout if r.returncode == 0 else "ERROR " + r.stderr


def confirmed(which, other, before):
    """'Copied' is beside the button that was pressed, not beside the other one, and 'Save to a file' did not move; the same when it is gone."""
    p = settle(0.3)
    w = p["widgets"]
    check(f"live_copied_{which}" in w and f"live_copied_{other}" not in w, f"'Copied' is shown for {which} only: {[k for k in w if k.startswith('live_copied')]}")
    if f"live_copied_{which}" in w:
        (x, y), (bx, by) = w[f"live_copied_{which}"][:2], w[f"live_copy_{which}"][:2]
        check(abs(y - by) < 4 and 0 < x - bx < 120, f"'Copied' is on the line of its button: {x:.0f}, {y:.0f} beside {bx:.0f}, {by:.0f}")
    check(close(w["live_save_file"][0], before[0]) and close(w["live_save_file"][1], before[1]), f"'Save to a file' did not move while 'Copied' is shown: {w['live_save_file']} (before {before})")


def gone(before):
    for _ in range(40):
        p = settle(0.2)
        if not any(k.startswith("live_copied") for k in p["widgets"]):
            break
    check(not any(k.startswith("live_copied") for k in p["widgets"]), "'Copied' is gone after a while")
    at = p["widgets"]["live_save_file"]
    check(close(at[0], before[0]) and close(at[1], before[1]), f"'Save to a file' did not move when 'Copied' went away: {at} (before {before})")
    return p


time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
check("live_copy_code" in p["widgets"], "the panel has the Copy buttons")
place = tuple(steady("live_save_file"))
p = probe()
check(not any(k.startswith("live_copied") for k in p["widgets"]), "nothing is confirmed before a click")
click(*screen(p, "live_copy_code"))
confirmed("code", "json", place)
t = clip()
check(t.startswith("claude mcp add rolidium-live --") and "mcp --live --root" in t, f"the clipboard has the command for Claude Code: {t[:120]!r}")
gone(place)
click(*screen(p, "live_copy_json"))
confirmed("json", "code", place)
shot("00-confirmed")
t = clip()
check('"mcpServers"' in t and '"--live"' in t, f"the clipboard has the JSON for Claude Desktop: {t[:80]!r}")
shot("01-copied")
p = gone(place)
check("live_save_file" in p["widgets"], "the panel has the button Save to a file")
click(*screen(p, "live_save_file"))
p = settle(0.6)
f = os.path.join(os.environ["HOME"], "rolidium-live-mcp.txt")
check(os.path.exists(f), f"the commands are saved in the home folder: {f}")
text = open(f).read()
check("claude mcp add rolidium-live" in text and "mcpServers" in text, "the file has both texts")
shot("02-saved-to-a-file")
finish()

#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""The buttons Copy of the Live MCP panel gave nothing on a real computer (the clipboard of the window library was not built in). Now another program (arboard, as xclip would) reads the clipboard of the
desktop after the click: the command for Claude Code, then the JSON for Claude Desktop; the button 'Save to a file' writes both to the home folder and shows the path."""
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


time.sleep(1.0)
focus_app_window()
p = settle()
click(*screen(p, "video_menu"))
p = settle(0.5)
click(*screen(p, "live_button"))
p = settle(0.8)
check("live_copy_code" in p["widgets"], "the panel has the Copy buttons")
click(*screen(p, "live_copy_code"))
p = settle(0.8)
t = clip()
check(t.startswith("claude mcp add rolidium-live --") and "mcp --live --root" in t, f"the clipboard has the command for Claude Code: {t[:120]!r}")
click(*screen(p, "live_copy_json"))
p = settle(0.8)
t = clip()
check('"mcpServers"' in t and '"--live"' in t, f"the clipboard has the JSON for Claude Desktop: {t[:80]!r}")
shot("01-copied")
check("live_save_file" in p["widgets"], "the panel has the button Save to a file")
click(*screen(p, "live_save_file"))
p = settle(0.6)
f = os.path.join(os.environ["HOME"], "rolidium-live-mcp.txt")
check(os.path.exists(f), f"the commands are saved in the home folder: {f}")
text = open(f).read()
check("claude mcp add rolidium-live" in text and "mcpServers" in text, "the file has both texts")
shot("02-saved-to-a-file")
finish()

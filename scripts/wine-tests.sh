#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# The Windows program under Wine (R3-7): its window with the helper process of the kernel (scripts/wine/window.py), or --selftest. Usage:
#   scripts/wine-tests.sh window|selftest <rolidium.exe> <work folder>
# The Wine prefix is made in the work folder (WINEPREFIX of the caller is used when it is set), so that nothing of the user is touched. Needs wine, xvfb, a Vulkan driver of
# Mesa (lavapipe: --backend vulkan; the automatic choice takes the DirectX 12 of Wine, on which the window does not come up) and x86_64-w64-mingw32-gcc.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WHAT=${1:?window or selftest}; EXE=$(realpath "${2:?rolidium.exe}"); W=${3:?a work folder}
mkdir -p "$W"; W=$(realpath "$W")
export WINEPREFIX=${WINEPREFIX:-$W/prefix} WINEDEBUG=${WINEDEBUG:--all} WINEDLLOVERRIDES="mscoree,mshtml=" ROLIDIUM_NO_SOUND=1 ROLIDIUM_EXE=$EXE ROLIDIUM_WORK=$W
[ -d "$WINEPREFIX/drive_c" ] || timeout 180 wineboot -i >/dev/null 2>&1
end_wine() { wineserver -k 2>/dev/null; timeout 20 wineserver -w 2>/dev/null; }
end_wine   # a server that was started without a display gives no window
trap end_wine EXIT
S="$WINEPREFIX/drive_c/users/$(id -un)/AppData/Roaming/rolidium"
# (the notes of a run before, in the prefix of these tests only)
[ "$WINEPREFIX" = "$W/prefix" ] && rm -rf "$WINEPREFIX/drive_c/users/$(id -un)/AppData/Local/rolidium"
mkdir -p "$S"; printf 'check_updates=no\nsound=false\nlanguage=en\n' > "$S/settings.conf"
case "$WHAT" in
  selftest)
    mkdir -p "$W/selftest"; cd "$W/selftest" || exit 1
    xvfb-run -a -s "-screen 0 1280x800x24" timeout "${LIMIT:-1200}" wine "$EXE" --backend vulkan --selftest . >"$W/selftest.log" 2>&1
    rc=$?
    grep -E "FAIL|WARNING|the kernel|failure" "$W/selftest.log"
    echo "PASS lines: $(grep -c 'selftest: PASS' "$W/selftest.log"), code $rc"; exit $rc ;;
  window)
    export BARE_START=$W/bare-start.exe ROLIDIUM_MODEL=$W/box.rolidium GUI_SHOTS=${GUI_SHOTS:-$W/shots}
    mkdir -p "$GUI_SHOTS"
    x86_64-w64-mingw32-gcc -o "$BARE_START" "$ROOT/scripts/wine/bare-start.c" || exit 1
    rm -f "$ROLIDIUM_MODEL"
    (cd "$W" && timeout 60 wine "$EXE" cli exec "box 40 30 20" --file box.rolidium --save) >"$W/model.log" 2>&1 || { cat "$W/model.log"; exit 1; }
    end_wine
    export ROLIDIUM_PROBE=$W/none.json ROLIDIUM_PROBE_POINTS="e1=0,0,10;top=20,15,20;front=20,0,10"
    PYTHONPATH="$ROOT/scripts" xvfb-run -a -s "-screen 0 1300x860x24" timeout "${LIMIT:-900}" python3 "$ROOT/scripts/wine/window.py" ;;
esac

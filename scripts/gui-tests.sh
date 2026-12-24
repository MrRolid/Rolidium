#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# The scripted window tests: each test in scripts/gui_tests/*.py starts its own copy of the program in a virtual X server (Xvfb), opens a model made
# for it (the `# FIXTURE:` line of the test: commands of `rolidium cli` separated by `;`), drives the window with synthetic mouse and keyboard events,
# reads what the program says (the probe, `# POINTS:` are the points of the model whose screen place the test needs) and saves screenshots into
# target/gui-shots/. Usage: scripts/gui-tests.sh [test-name ...]   (default: all). Needs xvfb, ImageMagick and libXtst.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${ROLIDIUM_BIN:-$ROOT/target/debug/rolidium}
SHOTS=${GUI_SHOTS:-$ROOT/target/gui-shots}
mkdir -p "$SHOTS" "$ROOT/target/tmp"
# the window test t88 reads the clipboard with a program of its own
[ -x "$(dirname "$BIN")/examples/readclip" ] || (cd "$ROOT" && cargo build -q -p rolidium-app --example readclip)
export ROLIDIUM_NO_SOUND=1
if [ $# -gt 0 ]; then TESTS=("$@"); else TESTS=($(cd "$ROOT/scripts/gui_tests" && ls *.py | sed 's/\.py$//')); fi
fail=0
for t in "${TESTS[@]}"; do
  py="$ROOT/scripts/gui_tests/$t.py"
  [ -f "$py" ] || { echo "no test $t"; fail=1; continue; }
  W=$(mktemp -d -p "$ROOT/target/tmp" "gui-${t%%_*}-XXXX")   # short: the path of the channel of the live MCP in it (a socket) may have about 100 characters
  FIXTURE=$(sed -n 's/^# FIXTURE: *//p' "$py" | head -1)
  POINTS=$(sed -n 's/^# POINTS: *//p' "$py" | head -1)
  SCALE=$(sed -n 's/^# SCALE: *//p' "$py" | head -1)        # the scale of the interface (pixels per point), WINIT_X11_SCALE_FACTOR
  SCREEN=$(sed -n 's/^# SCREEN: *//p' "$py" | head -1)      # the size of the virtual screen, default 1280x800
  SETTINGS=$(sed -n 's/^# SETTINGS: *//p' "$py" | head -1)  # more lines of settings.conf, name=value separated by spaces (@W@: the folder of the test)
  EXTRA=$(sed -n 's/^# ENV: *//p' "$py" | head -1)          # more environment variables for the program, NAME=value separated by spaces
  EXTRA=${EXTRA//@W@/$W}                                    # @W@ is the folder of the test, so that two runs do not meet and nothing stays outside it (R4-2)
  APPARGS=$(sed -n 's/^# ARGS: *//p' "$py" | head -1)        # more arguments for the program, for example --window-size 1600x1080
  MODELFILE=$(sed -n 's/^# MODELFILE: *//p' "$py" | head -1)  # a file of the repository (the demos) that the fixture commands are then run on
  MODEL="$W/model.rolidium"
  if [ -n "${GUI_MODELFILE:-}" ]; then
    cp "$GUI_MODELFILE" "$MODEL"   # a ready file instead of the fixture (for measuring on a model that is slow to make)
  elif [ -n "$MODELFILE" ]; then
    cp "$ROOT/$MODELFILE" "$MODEL"
    if [ -n "$FIXTURE" ]; then
      IFS=';' read -ra CMDS <<< "$FIXTURE"
      ARGS=()
      for c in "${CMDS[@]}"; do ARGS+=("$(echo "$c" | sed 's/^ *//; s/ *$//')"); done
      "$BIN" cli exec "${ARGS[@]}" --file "$MODEL" --save >"$W/fixture.log" 2>&1 || { echo "FIXTURE FAILED for $t"; cat "$W/fixture.log"; fail=1; continue; }
    fi
  elif [ -n "$FIXTURE" ]; then
    IFS=';' read -ra CMDS <<< "$FIXTURE"
    ARGS=()
    for c in "${CMDS[@]}"; do ARGS+=("$(echo "$c" | sed 's/^ *//; s/ *$//')"); done
    "$BIN" cli exec "${ARGS[@]}" --file "$MODEL" --save >"$W/fixture.log" 2>&1 || { echo "FIXTURE FAILED for $t"; cat "$W/fixture.log"; fail=1; continue; }
  fi
  echo "== $t"
  mkdir -p "$W/rolidium"; printf 'check_updates=no\nsound=false\nlanguage=en\n' > "$W/rolidium/settings.conf"
  for kv in $SETTINGS; do echo "${kv//@W@/$W}" >> "$W/rolidium/settings.conf"; done   # @W@ is the folder of the test
  # the HOME is empty: no settings, no autosave from other runs
  xvfb-run -a -s "-screen 0 ${SCREEN:-1280x800}x24" bash -c "
    export HOME='$W' XDG_CONFIG_HOME='$W' XDG_STATE_HOME='$W/state' XDG_DATA_HOME='$W/data'
    export ROLIDIUM_APP_BIN='$BIN' ROLIDIUM_PROBE='$W/probe.json' ROLIDIUM_PROBE_POINTS='$POINTS' GUI_SHOTS='$SHOTS' ROLIDIUM_MODEL='$MODEL' ROLIDIUM_WORK='$W' ROLIDIUM_DROP='$W/drop.txt' ROLIDIUM_REAL_HOME='$HOME'
    ${SCALE:+export WINIT_X11_SCALE_FACTOR='$SCALE'}
    ${EXTRA:+export $EXTRA}
    '$BIN' $APPARGS '$MODEL' >'$W/app.log' 2>&1 &
    APP=\$!
    for i in \$(seq 1 80); do [ -s '$W/probe.json' ] && break; sleep 0.25; done
    sleep 3
    PYTHONPATH='$ROOT/scripts' python3 '$py'
    RC=\$?
    kill \$APP 2>/dev/null; wait \$APP 2>/dev/null
    cp '$W/app.log' '$ROOT/target/tmp/last-app.log' 2>/dev/null
    exit \$RC
  " || { echo "TEST FAILED: $t (log: $W/app.log)"; fail=1; }
done
[ $fail -eq 0 ] && echo "ALL WINDOW TESTS PASSED" || echo "SOME WINDOW TESTS FAILED"
exit $fail

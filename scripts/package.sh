#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# Builds all packages from a clean committed state: rolidium-<version>-linux-x86_64.tar.gz, rolidium_<version>_amd64.deb,
# Rolidium-<version>-x86_64.AppImage, rolidium-<version>-windows-x86_64.zip, rolidium-demos-<version>.zip and SHA256SUMS for all of them.
# One command: scripts/package.sh [release|dev]
#   release  into dist/release/ (or the directory in PACKAGE_RELEASE_DIR, for example dist/release-0.3.2), only from a clean checkout of exactly the tag v<version> (the program then reports "<version>"); it refuses otherwise.
#   dev      into dist/dev/, any commit; the files are named <version>-dev.<N>.g<commit> (N = git rev-list --count HEAD; the version inside the .deb is <version>~dev.<N>.g<commit>, lower than the release and higher than the build before; its file is named like the others, without a tilde) and the program reports "<version>-dev.<N> <commit>".
#   (no argument: release when HEAD is exactly the tag, dev otherwise.) dist/release/ is never touched by a dev build.
# Needs the Linux build tools, the Windows cross-build tools (docs/WINDOWS.md), dpkg-deb + fakeroot and appimagetool (BUILDING.md), and the demos
# built by examples/demos/build-all.sh (target/demos). Set ALLOW_DIRTY=1 to package an uncommitted tree.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -n "$(git status --porcelain --untracked-files=no)" ] && [ "${ALLOW_DIRTY:-0}" != 1 ]; then
  echo "the working tree has uncommitted changes: commit first (or ALLOW_DIRTY=1)" >&2; exit 1
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
hash=$(git rev-parse --short=7 HEAD)
count=$(git rev-list --count HEAD)
clean=yes; [ -n "$(git status --porcelain --untracked-files=no)" ] && clean=no
exact=no; [ "$(git describe --exact-match --tags HEAD 2>/dev/null || true)" = "v$version" ] && [ $clean = yes ] && exact=yes
# the version inside the .deb: a release candidate 0.5.0-rc.1 is 0.5.0~rc.1 (lower than 0.5.0, so the release replaces it; a hyphen would start the Debian revision).
# The NAME of the file has no tilde (rolidium_0.5.0-rc.1_amd64.deb): GitHub changes a tilde in the name of a release asset into a dot, and SHA256SUMS must name the files as they are downloaded.
debbase=${version//-rc./~rc.}
mode=${1:-auto}
[ "$mode" = auto ] && { [ $exact = yes ] && mode=release || mode=dev; }
case "$mode" in
  release) [ $exact = yes ] || { echo "release packages are made only from a clean checkout of exactly the tag v$version" >&2; exit 1; }
           OUT=${PACKAGE_RELEASE_DIR:-dist/release}; fver=$version; debver=$debbase ;;
  dev)     OUT=dist/dev; fver="$version-dev.$count.g$hash"; debver="$debbase~dev.$count.g$hash" ;;
  *)       echo "usage: scripts/package.sh [release|dev]" >&2; exit 1 ;;
esac
echo "packaging $version $hash into $OUT (mode $mode)"
export PACKAGE_OUT=$OUT PACKAGE_FVER=$fver
# the paths of this machine stay out of the programs (BUILDING.md)
source scripts/build-paths.sh
build_paths
cargo build --release -p rolidium-app
cargo build --release --target x86_64-pc-windows-gnu -p rolidium-app
rm -rf dist/stage && mkdir -p dist/stage
L=dist/stage/rolidium-$version
W=dist/stage/rolidium-$version-windows
mkdir -p "$L/docs" "$W/docs"
# ---- Linux
cp target/release/rolidium "$L/"
ln -s rolidium "$L/rolidium-cli"
ln -s rolidium "$L/rolidium-mcp"
cp -r assets/lang "$L/lang"; mkdir -p "$L/icons"
cp assets/appicon/png/* assets/appicon/rolidium.svg "$L/icons/"
cp assets/icons-preview.html "$L/"
cp assets/desktop/install-desktop-entry.sh assets/desktop/rolidium.desktop "$L/"
cp LICENSE assets/legal/THIRD-PARTY-LICENSES.txt CHANGELOG.md "$L/"
cp docs/MCP.md docs/MCP-LIVE.md docs/SIMULATION.md "$L/docs/"; cp -r docs/images "$L/docs/images"; cp -r examples "$L/examples"
cat > "$L/README.txt" <<EOF
Rolidium $version ($hash), Alpha. Developed by Martin Vorel, published by Rolid spol. s r.o. (connect@rolid.com). Licence: AGPL-3.0-only (LICENSE).
Third-party licences (Open CASCADE, libraries, fonts): THIRD-PARTY-LICENSES.txt, also reachable from About in the window.
Start:  ./rolidium            (empty document; --demo = a box; or give a .rolidium file).   Version: ./rolidium --version
Menu entry and icon in the panel: ./install-desktop-entry.sh   (undo with --remove).
One program, three modes: ./rolidium (window), ./rolidium cli ... (scripts; link ./rolidium-cli), ./rolidium mcp ... (MCP server for AI assistants; link ./rolidium-mcp).
Connect the MCP server to an AI client: ./rolidium mcp-config   prints ready-made commands with the real path of this folder (docs/MCP.md).
Examples: ./rolidium cli run examples/01-bracket.txt      Times of the main operations: ./rolidium cli times
Live MCP (an AI agent builds in the window while you watch; also recording mode and replay of a build): the button Live MCP in the window, or ./rolidium --live; docs/MCP-LIVE.md
Strength analysis (a prototype for the command line): ./rolidium analyze --example, examples/analysis/, docs/SIMULATION.md
Needs glibc >= 2.35, libstdc++ with GLIBCXX_3.4.30 (Linux Mint 21 or newer) and a Vulkan driver (the cli and mcp modes need none).
Bug reports and ideas: https://github.com/MrRolid/Rolidium/issues  (About > Save diagnostics for graphics problems).
EOF
# ---- Windows
cp target/x86_64-pc-windows-gnu/release/rolidium.exe "$W/"
cp LICENSE assets/legal/THIRD-PARTY-LICENSES.txt CHANGELOG.md "$W/"
cp docs/MCP.md docs/MCP-LIVE.md docs/SIMULATION.md "$W/docs/"; cp scripts/windows-scenario.txt "$W/"; cp -r examples "$W/examples"
cat > "$W/README.txt" <<EOF
Rolidium $version ($hash) for 64-bit Windows, Alpha. Developed by Martin Vorel, published by Rolid spol. s r.o. (connect@rolid.com).
Licence: AGPL-3.0-only (LICENSE). Third-party licences: THIRD-PARTY-LICENSES.txt (also reachable from About in the window).
rolidium.exe is one program with three modes: the window (default), "rolidium.exe cli ..." (scripts, no window) and "rolidium.exe mcp --root C:\\models"
(MCP server for AI assistants, no window and no graphics card needed, see docs\\MCP.md). "rolidium.exe mcp-config" prints ready-made commands that connect the
server to an AI client, with the real path of this folder. The button "Live MCP" in the window (or "rolidium.exe --live") lets an agent build in the window while you watch; see docs\\MCP-LIVE.md.
No extra DLLs are needed. The window needs a GPU driver with Vulkan or DirectX 12.
If something is not drawn: About > Save diagnostics (or "rolidium.exe --diagnose") and send the zip.
Another graphics system: Settings > Graphics backend, or "rolidium.exe --backend vulkan" / "gl" / "dx12".
Settings: %APPDATA%\\rolidium, autosave and log: %LOCALAPPDATA%\\rolidium. The error tone and the tone of a long operation play through the Windows sound system.
Bug reports and ideas: https://github.com/MrRolid/Rolidium/issues
EOF
# (what Python left beside the scripts of the examples holds the paths of this machine)
find "$L" "$W" -name __pycache__ -prune -exec rm -rf {} +
# ---- archives (python: symlinks in the tar, plain files in the zip)
# only the packages and checksums of this script are replaced; other files in the folder (a dev folder may hold the user's own files) stay
mkdir -p "$OUT"
if [ "$mode" = dev ]; then
  find "$OUT" -maxdepth 1 -type f \( -name 'rolidium-*-dev.*' -o -name 'Rolidium-*-dev.*' -o -name 'rolidium_*~dev.*' -o -name 'rolidium_*-dev.*' -o -name SHA256SUMS \) -delete
  rm -rf "$OUT/antivirus"
else
  rm -rf "$OUT" && mkdir -p "$OUT"
fi
python3 - "$version" "$fver" "${OUT#dist/}" <<'PY'
import sys, os, tarfile, zipfile
v, fv, out = sys.argv[1], sys.argv[2], sys.argv[3]
os.chdir("dist")
lin = f"{out}/rolidium-{fv}-linux-x86_64.tar.gz"
def nobody(m):
    # the owner of the files is not the account that builds
    m.uid = m.gid = 0
    m.uname = m.gname = "root"
    return m
with tarfile.open(lin, "w:gz", compresslevel=9) as t:
    t.add(f"stage/rolidium-{v}", arcname=f"rolidium-{v}", filter=nobody)
win = f"{out}/rolidium-{fv}-windows-x86_64.zip"
with zipfile.ZipFile(win, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    root = f"stage/rolidium-{v}-windows"
    for d, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(d, f)
            z.write(p, os.path.join(f"rolidium-{v}", os.path.relpath(p, root)))
for f in (lin, win):
    print(f, os.path.getsize(f))
PY
# ---- the .deb and the AppImage
scripts/package-linux.sh "$L" "$debver" "$OUT" "$fver"
# ---- the demos
scripts/package-demos.sh
# ---- the text for reporting a false alarm to antivirus vendors
scripts/make-antivirus-text.sh
# ---- the home folder and the account of this machine must not be in any package (no checksums are written when they are)
scripts/check-packages.py "$OUT/rolidium-$fver-linux-x86_64.tar.gz" "$OUT/rolidium_${fver}_amd64.deb" "$OUT/Rolidium-$fver-x86_64.AppImage" \
    "$OUT/rolidium-$fver-windows-x86_64.zip" "$OUT/rolidium-demos-$fver.zip"
# ---- checksums of everything
(cd "$OUT" && rm -f SHA256SUMS && sha256sum rolidium-"$fver"-linux-x86_64.tar.gz rolidium_"$fver"_amd64.deb Rolidium-"$fver"-x86_64.AppImage \
    rolidium-"$fver"-windows-x86_64.zip rolidium-demos-"$fver".zip | tee SHA256SUMS)

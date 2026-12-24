#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# Builds the static libraries of the mesh generator Netgen (nglib, LGPL-2.1; D121) for Linux and for Windows (a cross build with mingw-w64) and packs them like the archives of Open CASCADE:
#   $VENDOR/netgen-6_2_2608-r2-x86_64_unknown_linux_gnu.tar.gz and $VENDOR/netgen-6_2_2608-r2-x86_64_pc_windows_gnu.tar.gz   (VENDOR defaults to ~/rolidium-vendor)
# Each holds include/nglib.h, lib/libnglib.a, lib/libngcore.a, lib/libz.a (zlib, which Netgen needs for its .gz files), the text of the licence, the patch and the recipe (the source and the way to build it
# that the LGPL asks us to give with a program that links the library statically). Needs: git, cmake, ninja, g++, curl, and for Windows x86_64-w64-mingw32-g++-posix.
# Usage: third_party/netgen/build-netgen.sh [linux] [windows]     (both by default)
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TAG=v6.2.2608
# r2: the same source and options as the first archives; the messages of the library name its files as netgen/... and not by the folder of the machine it was built on (R4-1)
VER=6_2_2608-r2
VENDOR=${ROLIDIUM_VENDOR_DIR:-$HOME/rolidium-vendor}
WORK=${NETGEN_WORK:-${TMPDIR:-/tmp}/netgen-build}
JOBS=${JOBS:-8}
mkdir -p "$VENDOR" "$WORK"
TARGETS=("$@"); [ ${#TARGETS[@]} -gt 0 ] || TARGETS=(linux windows)
SRC=$WORK/src
if [ ! -d "$SRC" ]; then
  git clone --depth 1 --branch "$TAG" https://github.com/NGSolve/netgen "$SRC"
  # the Windows build needs four small changes of the build files (a mingw build is not what upstream expects)
  git -C "$SRC" apply "$HERE/netgen-mingw.patch"
fi
MAP="-ffile-prefix-map=$SRC=netgen -ffile-prefix-map=$WORK=netgen-build"
COMMON=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DUSE_SUPERBUILD=OFF -DUSE_OCC=OFF -DUSE_PYTHON=OFF -DUSE_GUI=OFF -DUSE_NATIVE_ARCH=OFF -DUSE_MPI=OFF -DUSE_CCACHE=OFF -DBUILD_STUB_FILES=OFF
        -DNGLIB_LIBRARY_TYPE=STATIC -DNGCORE_LIBRARY_TYPE=STATIC -DCMAKE_POSITION_INDEPENDENT_CODE=ON)
pack() { # target-name dir
  local name=netgen-$VER-$1 dir=$2
  rm -rf "$WORK/pack"; mkdir -p "$WORK/pack/$name"
  cp -r "$dir/include" "$dir/lib" "$WORK/pack/$name/"
  cp "$SRC/LICENSE" "$WORK/pack/$name/LICENSE-Netgen-LGPL-2.1.txt"
  cp "$HERE/netgen-mingw.patch" "$HERE/build-netgen.sh" "$WORK/pack/$name/"
  printf 'Netgen %s, https://github.com/NGSolve/netgen (LGPL-2.1), source: git clone --branch %s; build: build-netgen.sh with netgen-mingw.patch. zlib 1.3.1 (zlib licence), https://zlib.net\n' "$TAG" "$TAG" > "$WORK/pack/$name/SOURCE.txt"
  tar -C "$WORK/pack" -czf "$VENDOR/$name.tar.gz" "$name"
  ( cd "$VENDOR" && sha256sum "$name.tar.gz" )
}
for t in "${TARGETS[@]}"; do
  case $t in
  linux)
    B=$WORK/build-linux; D=$WORK/dist-linux
    rm -rf "$B" "$D"; mkdir -p "$B" "$D/include" "$D/lib"
    ( cd "$B" && cmake "$SRC" "${COMMON[@]}" -DCMAKE_CXX_FLAGS="$MAP" && ninja -j"$JOBS" nglib ngcore )
    cp "$B/nglib/libnglib.a" "$B/libsrc/core/libngcore.a" "$D/lib/" 2>/dev/null || find "$B" -name 'libnglib.a' -o -name 'libngcore.a' | xargs -I{} cp {} "$D/lib/"
    cp "$SRC/nglib/nglib.h" "$D/include/"
    cp /usr/lib/x86_64-linux-gnu/libz.a "$D/lib/"
    pack x86_64_unknown_linux_gnu "$D"
    ;;
  windows)
    B=$WORK/build-win; D=$WORK/dist-win; Z=$WORK/zlib
    rm -rf "$B" "$D" "$Z"; mkdir -p "$B" "$D/include" "$D/lib" "$Z"
    TC=$WORK/mingw-toolchain.cmake
    cat > "$TC" <<EOT
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH /usr/x86_64-w64-mingw32 $D)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_SYSTEM_VERSION 10.0)
EOT
    # zlib for mingw (the system has none)
    curl -fsSL https://zlib.net/fossils/zlib-1.3.1.tar.gz -o "$Z/zlib.tgz"
    tar -C "$Z" -xzf "$Z/zlib.tgz"
    ( cd "$Z/zlib-1.3.1" && cmake -S . -B b -G Ninja -DCMAKE_TOOLCHAIN_FILE="$TC" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$D" -DCMAKE_C_FLAGS="$MAP" -DBUILD_SHARED_LIBS=OFF && cmake --build b -j"$JOBS" && cmake --install b )
    [ -f "$D/lib/libz.a" ] || cp "$D/lib/libzlibstatic.a" "$D/lib/libz.a"
    ( cd "$B" && cmake "$SRC" "${COMMON[@]}" -DCMAKE_TOOLCHAIN_FILE="$TC" -DCMAKE_CXX_FLAGS="-fpermissive -DNETGEN_STATIC $MAP" && ninja -j"$JOBS" nglib ngcore )
    find "$B" \( -name 'libnglib.a' -o -name 'libngcore.a' \) -exec cp {} "$D/lib/" \;
    cp "$SRC/nglib/nglib.h" "$D/include/"
    pack x86_64_pc_windows_gnu "$D"
    ;;
  *) echo "unknown target $t"; exit 1;;
  esac
done
echo "BUILT"

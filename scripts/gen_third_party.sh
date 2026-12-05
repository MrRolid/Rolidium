#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# Writes assets/legal/THIRD-PARTY-LICENSES.txt: the licences of OCCT, the fonts and every Rust library.
# Needs `cargo install cargo-about`. Run it again whenever Cargo.lock changes.
set -euo pipefail
cd "$(dirname "$0")/.."
out=assets/legal/THIRD-PARTY-LICENSES.txt
tmp=$(mktemp)
cargo about generate about.hbs -o "$tmp"
{
cat <<'EOF'
THIRD-PARTY LICENCES OF ROLIDIUM
================================

Rolidium is licensed under the GNU Affero General Public License, version 3 only (see the file LICENSE).
Copyright (c) 2026 Rolid spol. s r.o., connect@rolid.com.

The program contains the components below. They keep their own licences, which are reproduced here.
The files you create with the program (models, exports) belong to you.

PART 1. OPEN CASCADE TECHNOLOGY (geometry kernel)
-------------------------------------------------

Rolidium makes use of facilities provided by the Open CASCADE Technology software.

  Version:   8.0.1
  Licence:   GNU Lesser General Public License version 2.1 with the Open CASCADE exception 1.0
  Copyright: Open CASCADE SAS and contributors
  Website:   https://dev.opencascade.org/
  Source:    https://github.com/Open-Cascade-SAS/OCCT  (tag V8_0_1)
  Build:     a prebuilt static build of that source (https://github.com/lzpel/cadrum/releases/tag/occt-8_0_1_rev3)
             is linked into the programs. How to rebuild or replace it with your own build of the same
             source is described in BUILDING.md (variable ROLIDIUM_OCCT_ROOT); with the Rolidium source
             code you can relink the programs against a modified Open CASCADE.

On Windows the programs also contain the GCC C++ runtime (libstdc++, GPL-3.0 with the GCC Runtime Library
Exception) and winpthreads (MIT-style licence), linked statically.

----- Open CASCADE exception -----

EOF
cat assets/legal/OCCT_LGPL_EXCEPTION.txt
printf '\n----- GNU Lesser General Public License, version 2.1 -----\n\n'
cat assets/legal/LICENSE_LGPL_21.txt
cat <<'EOF'


PART 2. MANIFOLD (boolean operations on triangle meshes)
--------------------------------------------------------

The program contains Manifold, a library for boolean operations on triangle meshes, compiled into it (static linking).

  Version:   3.5.5 (git commit 32271a1a999ce721ffaf5ab10e9746ceeb696547)
  Licence:   Apache License, version 2.0
  Copyright: The Manifold Authors
  Website:   https://github.com/elalish/manifold
  Source:    a copy of the release is in third_party/manifold of the Rolidium source code (without the cross-section part
             and without the optional parallel back end); it is built by the crate rolidium-manifold.

Authors of Manifold:

EOF
cat third_party/manifold/AUTHORS
printf '\n\n----- Apache License 2.0 (Manifold) -----\n\n'
cat third_party/manifold/LICENSE
cat <<'EOF'


PART 2A. NETGEN (volume mesh of the strength analysis)
------------------------------------------------------

The program contains the library nglib of the mesh generator Netgen, linked statically, and zlib.

  Version:   Netgen 6.2.2608 (git tag v6.2.2608)
  Licence:   GNU Lesser General Public License version 2.1 (the text follows)
  Copyright: Joachim Schoeberl and the Netgen authors
  Website:   https://ngsolve.org and https://github.com/NGSolve/netgen
  Source:    the tag above of that repository; the changes of the build files that a cross build for Windows
             needs are in third_party/netgen/netgen-mingw.patch, the way to build the static libraries is
             third_party/netgen/build-netgen.sh of the Rolidium source code (BUILDING.md). With the source
             code of Rolidium you can build the programs with a modified Netgen (variable ROLIDIUM_NETGEN_ROOT)
             and so relink them, as the licence asks.
  zlib 1.3.1, Copyright (C) 1995-2024 Jean-loup Gailly and Mark Adler, the zlib licence (https://zlib.net/zlib_license.html).

----- GNU Lesser General Public License, version 2.1 (Netgen) -----

EOF
cat assets/legal/LICENSE_LGPL_21.txt
cat <<'EOF'


PART 2B. METIS (the order of the unknowns of the strength analysis)
-------------------------------------------------------------------

The program contains the graph partitioner and fill-reducing orderer METIS and its library GKlib, linked statically (built from their C source by the Rust crate metis-sys, MIT OR Apache-2.0).

  Version:   METIS 5.1 with GKlib (as bundled by metis-sys 0.3)
  Licence:   Apache License 2.0 (the text of the licence is the one printed with Manifold above)
  Copyright: 1995-2013 Regents of the University of Minnesota (George Karypis and others)
  Website:   http://glaros.dtc.umn.edu/gkhome/metis/metis/overview

EOF
cat <<'EOF'


PART 3. FONTS
-------------

Noto Sans JP (used for Japanese texts), under the SIL Open Font License 1.1 whose text follows.

EOF
cat assets/fonts/NotoSansJP-OFL.txt
cat <<'EOF'


The fonts of the Text tool (Liberation Sans and Liberation Serif under the SIL Open Font License 1.1, Hack under the MIT licence and the Bitstream Vera licence,
DejaVu Sans under the Bitstream Vera licence; the files are in crates/rolidium-text/fonts/) and their licences:

EOF
cat crates/rolidium-text/fonts/LICENSES.txt
printf '\n\n(The fonts bundled in the egui libraries are listed in part 3.)\n\n\nPART 4. RUST LIBRARIES\n----------------------\n\n'
sed -n '/^\* /,$p' "$tmp"
} > "$out"
rm -f "$tmp"
wc -l "$out"

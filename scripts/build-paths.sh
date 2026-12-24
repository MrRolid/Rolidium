#!/usr/bin/env bash
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
# Sourced by package.sh: the compilers write the paths of the sources into the programs (the place of a panic, the asserts of the C++ libraries), and with them the home folder and the name of the account
# of the machine that builds. Here they are told to write short paths instead: a file of the repository by its place in it (crates/..., third_party/...), a library by cargo/..., the standard library by rust/...
# The paths are found when it runs; nothing about the machine is written in the repository. The numbers of the lines stay.
build_paths() {
    local repo cargo rust target pair
    repo=$(pwd -P)
    cargo=$(realpath -m "${CARGO_HOME:-$HOME/.cargo}")
    rust=$(realpath -m "$(rustc --print sysroot)")
    target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
    local registry
    registry=$(find "$cargo/registry/src" -mindepth 1 -maxdepth 1 -type d 2>/dev/null || true)
    # the later of two that fit wins for rustc and for gcc: from the general to the special
    local pairs=("$(realpath -m "$HOME")=home" "$cargo=cargo" "$rust=rust")
    while read -r pair; do [ -n "$pair" ] && pairs+=("$pair=cargo"); done <<< "$registry"
    pairs+=("$repo=." "$target=target")
    local sep=$'\x1f' flags="" cpp=""
    # rustc: one argument after another, separated by a byte that no path has (a path may have a space)
    for pair in "${pairs[@]}"; do flags+="${flags:+$sep}--remap-path-prefix=$pair"; done
    # the C++ that the build scripts compile (the bridge to the kernel, Manifold, METIS, the interface of Netgen): the crate cc splits its flags at spaces
    for pair in "${pairs[@]}"; do
        case "$pair" in *[[:space:]]*) echo "a path with a space cannot be taken out of the C++ code: ${pair##*=}" >&2; return 1 ;; esac
        cpp+=" -ffile-prefix-map=$pair"
    done
    if [ -n "${CARGO_ENCODED_RUSTFLAGS:-}" ]; then flags="$CARGO_ENCODED_RUSTFLAGS$sep$flags"; elif [ -n "${RUSTFLAGS:-}" ]; then flags="${RUSTFLAGS// /$sep}$sep$flags"; fi
    export CARGO_ENCODED_RUSTFLAGS="$flags" CFLAGS="${CFLAGS:-}$cpp" CXXFLAGS="${CXXFLAGS:-}$cpp"
}

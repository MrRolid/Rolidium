// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Build script: finds the static Netgen libraries (built by `third_party/netgen/build-netgen.sh`) and compiles the C interface.
//!
//! Lookup order: `ROLIDIUM_NETGEN_ROOT` (a directory with `include/nglib.h` and `lib/`), then the archive `netgen-6_2_2608-r2-<target>.tar.gz` in `$ROLIDIUM_VENDOR_DIR` (default `~/rolidium-vendor/`),
//! whose SHA-256 is checked against the list in `third_party/netgen/SHA256SUMS` when the archive is listed there.

use sha2::{Digest, Sha256};
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=ROLIDIUM_NETGEN_ROOT");
    println!("cargo:rerun-if-env-changed=ROLIDIUM_VENDOR_DIR");
    println!("cargo:rerun-if-changed=src/shim.cpp");
    println!("cargo:rerun-if-changed=../../third_party/netgen/SHA256SUMS");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let windows = os == "windows";
    let name = if windows {
        "netgen-6_2_2608-r2-x86_64_pc_windows_gnu"
    } else {
        "netgen-6_2_2608-r2-x86_64_unknown_linux_gnu"
    };
    let root = match env::var("ROLIDIUM_NETGEN_ROOT") {
        Ok(r) => PathBuf::from(r),
        Err(_) => unpack(name),
    };
    let (include, lib) = (root.join("include"), root.join("lib"));
    assert!(
        include.join("nglib.h").is_file(),
        "Netgen headers not found in {}: run third_party/netgen/build-netgen.sh or set ROLIDIUM_NETGEN_ROOT",
        include.display()
    );
    let mut build = cc::Build::new();
    build.cpp(true);
    if windows {
        build
            .cpp_link_stdlib(None)
            .define("NETGEN_STATIC", None)
            .define("_USE_MATH_DEFINES", None);
    }
    build
        .file("src/shim.cpp")
        .include(&include)
        .std("c++17")
        .warnings(false)
        .compile("rolidium_netgen_shim");
    println!("cargo:rustc-link-search=native={}", lib.display());
    for l in ["nglib", "ngcore", "z"] {
        println!("cargo:rustc-link-lib=static={l}");
    }
    if windows {
        let cxx = build.get_compiler();
        for l in ["libstdc++.a", "libwinpthread.a"] {
            let out = Command::new(cxx.path())
                .arg(format!("-print-file-name={l}"))
                .output();
            if let Some(dir) = out
                .ok()
                .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
                .filter(|p| p.is_absolute())
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            {
                println!("cargo:rustc-link-search=native={}", dir.display());
            }
        }
        println!("cargo:rustc-link-lib=static=stdc++");
        println!("cargo:rustc-link-lib=static=winpthread");
    } else {
        println!("cargo:rustc-link-lib=dl");
    }
}

fn vendor_dir() -> Option<PathBuf> {
    if let Some(d) = env::var_os("ROLIDIUM_VENDOR_DIR") {
        return Some(PathBuf::from(d));
    }
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(|h| PathBuf::from(h).join("rolidium-vendor"))
}

fn unpack(name: &str) -> PathBuf {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = out.join(name);
    if root.join("include").join("nglib.h").is_file() {
        return root;
    }
    let file = format!("{name}.tar.gz");
    let archive = vendor_dir()
        .map(|d| d.join(&file))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| {
            panic!("the Netgen archive {file} is not in ~/rolidium-vendor/: build it with third_party/netgen/build-netgen.sh (or set ROLIDIUM_NETGEN_ROOT)")
        });
    let bytes = std::fs::read(&archive).unwrap_or_else(|e| panic!("cannot read {}: {e}", archive.display()));
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let sums = std::fs::read_to_string("../../third_party/netgen/SHA256SUMS").unwrap_or_default();
    let listed = sums.lines().find_map(|l| {
        let mut w = l.split_whitespace();
        let (h, f) = (w.next()?, w.next()?);
        (f == file).then(|| h.to_string())
    });
    match listed {
        Some(h) => assert!(
            h == sum,
            "{file} has the SHA-256 {sum}, third_party/netgen/SHA256SUMS says {h}"
        ),
        None => println!("cargo:warning={file} is not in third_party/netgen/SHA256SUMS (SHA-256 {sum})"),
    }
    let gz = flate2::read::GzDecoder::new(std::io::Cursor::new(bytes));
    tar::Archive::new(gz)
        .unpack(&out)
        .unwrap_or_else(|e| panic!("cannot unpack {}: {e}", archive.display()));
    root
}

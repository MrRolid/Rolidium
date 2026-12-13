// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `rolidium-mcp` as a separate small program (used by the tests; the packages contain the single `rolidium` program).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // the mesher of the strength analysis runs in a child process of this program (as in `rolidium`)
    if let Some(code) = rolidium_fea::netgen_mesh::worker_or_set(&args) {
        std::process::exit(code);
    }
    rolidium_fea::netgen_mesh::exit(rolidium_cli::entry::mcp(args));
}

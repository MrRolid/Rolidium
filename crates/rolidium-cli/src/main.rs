// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `rolidium-cli` as a separate small program (used by the tests and by developers; the packages contain the single `rolidium` program).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // the heavy calls of the kernel run in a child process of this program (as in `rolidium`)
    let version = rolidium_cli::entry::version();
    if let Some(code) = rolidium_kernel::remote::worker_or_not(&args, &version) {
        std::process::exit(code);
    }
    // the mesher of the strength analysis runs in a child process of this program (as in `rolidium`)
    if let Some(code) = rolidium_fea::netgen_mesh::worker_or_set(&args) {
        std::process::exit(code);
    }
    if rolidium_cli::entry::wants_helper("cli", &args) {
        rolidium_kernel::remote::enable_this_program(&version);
    }
    let code = rolidium_cli::entry::cli(args);
    rolidium_kernel::remote::shutdown();
    rolidium_fea::netgen_mesh::exit(code);
}

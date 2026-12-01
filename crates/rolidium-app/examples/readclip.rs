// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Prints the text of the clipboard of the desktop (another program than the window: the window tests use it to see that a button Copy really put its text there).
fn main() {
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(t) => print!("{t}"),
        Err(e) => {
            eprintln!("the clipboard cannot be read: {e}");
            std::process::exit(1);
        }
    }
}

// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/daphne.rc");
    println!("cargo:rerun-if-changed=assets/daphne.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let res_obj = out_dir.join("daphne_res.o");

    let status = Command::new("windres")
        .args([
            "-I",
            "assets",
            "assets/daphne.rc",
            "-O",
            "coff",
            "-o",
            res_obj.to_str().unwrap(),
        ])
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", res_obj.display());
        }
        Ok(s) => {
            println!(
                "cargo:warning=windres exited with {:?}; building without embedded Windows icon/version info",
                s.code()
            );
        }
        Err(e) => {
            println!(
                "cargo:warning=windres not found ({e}); building without embedded Windows icon/version info"
            );
        }
    }
}

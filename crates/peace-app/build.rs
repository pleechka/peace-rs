//! Adds the icon and the manifest to the program, also to the test program:
//! without the manifest the controls would look like Windows 95.
use std::{env, path::PathBuf, process::Command};

fn main() {
    for f in ["resources.rc", "peace-rs.manifest", "assets/icons/iconred.ico"] { println!("cargo:rerun-if-changed={f}"); }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("resources.o");
    // windres comes with the GCC that the gnu toolchain needs for linking anyway.
    let near_linker = env::var_os("RUSTC_LINKER").map(|l| PathBuf::from(l).with_file_name("windres.exe")).filter(|p| p.exists());
    let windres = near_linker.unwrap_or_else(|| "windres".into());
    let mut path = windres.parent().map(|p| p.as_os_str().to_owned()).unwrap_or_default();
    path.push(";");
    path.push(env::var_os("PATH").unwrap_or_default());
    let done = Command::new(&windres).env("PATH", path).args(["resources.rc", "-O", "coff", "-o"]).arg(&out).status();
    match done {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", out.display()),
        other => panic!("windres (part of MinGW-w64) is needed for the icon and the manifest: {other:?}"),
    }
}

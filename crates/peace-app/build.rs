//! Adds the icon and the manifest to the program, also to the test program:
//! without the manifest the controls would look like Windows 95.
use std::{env, fmt::Write, fs, path::PathBuf, process::Command};

fn main() {
    for f in ["resources.rc", "peace-rs.manifest", "assets/icons/iconred.ico"] { println!("cargo:rerun-if-changed={f}"); }
    configurations();
    data();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("resources.o");
    // windres comes with the GCC that the gnu toolchain needs for linking anyway.
    let near_linker = env::var_os("RUSTC_LINKER").map(|l| PathBuf::from(l).with_file_name("windres.exe")).filter(|p| p.exists());
    let windres = near_linker.unwrap_or_else(|| "windres".into());
    let mut path = windres.parent().map(|p| p.as_os_str().to_owned()).unwrap_or_default();
    path.push(";");
    path.push(env::var_os("PATH").unwrap_or_default());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let done = Command::new(&windres).env("PATH", path).arg(format!("-DNUMBERS={},0", version.replace('.', ","))).arg(format!("-DVERSION=\\\"{version}\\\""))
        .args(["resources.rc", "-O", "coff", "-o"]).arg(&out).status();
    match done {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", out.display()),
        other => panic!("windres (part of MinGW-w64) is needed for the icon and the manifest: {other:?}"),
    }
}

/// Lists the predefined configurations, so that a new file is all it takes to add one.
fn configurations() {
    const FOLDER: &str = "assets/configurations";
    println!("cargo:rerun-if-changed={FOLDER}");
    let folder = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(FOLDER);
    let mut files: Vec<PathBuf> = fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort_by_key(|f| f.to_string_lossy().to_lowercase());
    let mut list = String::from("&[");
    for f in files { let _ = writeln!(list, "({:?}, include_bytes!({f:?})),", f.file_stem().unwrap().to_string_lossy()); }
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("configurations.rs"), list + "]").unwrap();
}

/// Puts the themes and the headphones into `peace-rs.dat` beside the program, and tells the program what is where.
fn data() {
    let (assets, out) = (PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets"), PathBuf::from(env::var_os("OUT_DIR").unwrap()));
    let (mut all, mut list) = (Vec::new(), String::from("pub const PARTS: &[(&str, std::ops::Range<usize>)] = &["));
    for folder in ["themes", "autoeq"] {
        println!("cargo:rerun-if-changed=assets/{folder}");
        let mut files: Vec<PathBuf> = fs::read_dir(assets.join(folder)).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "zip" || e == "7z")).collect();
        files.sort();
        for f in files {
            let from = all.len();
            all.extend(fs::read(&f).unwrap());
            let _ = writeln!(list, "({:?}, {from}..{}),", f.file_name().unwrap().to_string_lossy(), all.len());
        }
    }
    // The program only takes the file it was built with.
    let stamp = all.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3)).to_le_bytes();
    let _ = writeln!(list, "];\npub const STAMP: [u8; 8] = {stamp:?};");
    all.extend(stamp);
    fs::write(out.join("data.rs"), list).unwrap();
    fs::write(out.join("peace-rs.dat"), &all).unwrap();
    // The program ends up beside the folder "build", which has more or fewer folders inside with each version of Cargo.
    let build = out.ancestors().find(|a| a.file_name().is_some_and(|n| n == "build")).unwrap();
    fs::write(build.with_file_name("peace-rs.dat"), &all).unwrap();
}

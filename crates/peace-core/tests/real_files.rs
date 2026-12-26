//! Checks against files written by Peace 1.7.0.12 and output of its own code.
use peace_core::{apo, ini, preset::{self, Limits}};
use std::{fs, path::PathBuf};

fn dir(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

fn text(path: PathBuf) -> String {
    ini::decode(&fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

fn presets(name: &str) -> Vec<PathBuf> {
    fs::read_dir(dir(name)).unwrap().map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "peace")).collect()
}

/// Files of a real installation. They are personal, so they are not in the repository.
#[test]
fn reproduces_the_files_of_a_real_installation() {
    let local = dir("local");
    if !local.join("peace.txt").exists() {
        eprintln!("skipped: no tests/fixtures/local");
        return;
    }
    let saved = text(local.join("Last Configuration.peace"));
    let c = preset::read(&saved, &Limits::default());
    assert_eq!(apo::build(&c, "", false), text(local.join("peace.txt")));
    assert_eq!(preset::write(&c), saved);
}

/// Expected output made from the original source, see examples/oracle.
#[test]
fn output_equals_the_original_code() {
    let all = presets("golden");
    assert_eq!(all.len(), 40);
    for p in all {
        let c = preset::read(&text(p.clone()), &Limits::default());
        assert_eq!(apo::build(&c, "", false), text(p.with_extension("txt")), "{}", p.display());
    }
}

#[test]
fn presets_survive_a_round_trip() {
    let all: Vec<_> = presets("").into_iter().chain(presets("golden")).collect();
    assert_eq!(all.len(), 24 + 40);
    for p in all {
        let limits = Limits::default();
        let c = preset::read(&text(p.clone()), &limits);
        let again = preset::read(&ini::decode(&ini::encode(&preset::write(&c))), &limits);
        assert_eq!(apo::build(&c, "", true), apo::build(&again, "", true), "{}", p.display());
    }
}

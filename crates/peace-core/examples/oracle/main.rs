//! Compares peace-core with the original Peace on random presets.
//!
//! The expected text comes from the functions in Peace's own source, which `autoit` runs, and not
//! from a second port. The source has to be in `reference/au3/Peace17012.au3`.
//!
//! `oracle [presets] [seed]` compares, `oracle write <folder>` writes what the original makes of
//! every preset in a folder. The files in `tests/fixtures/golden` were made like this.
mod autoit;
mod presets;

use autoit::{text, Array, Machine, Sections, Value::{self, *}};
use peace_core::{apo, preset};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, rc::Rc};

const FUNCTIONS: [&str; 10] = ["ReadFile", "AddToFilterFile", "Effects", "SurroundEffect", "UpmixBass", "ReverseChannels", "IsCopySpeakerCommand", "CalculateQuality", "StringMax", "Clamp"];

struct Original(Machine);

impl Original {
    fn new(source: &str) -> Original {
        let mut m = Machine::new(source, &FUNCTIONS);
        for name in ["FilterTypes", "SpeakerTypes"] { m.take(source, name); }
        // What Peace starts with when its settings are empty.
        for (name, n) in [("SlidersMaxNumber", 31), ("SlidersMinNumber", 7), ("PropertyMaximum", 6), ("SliderPropertyMaximum", 7), ("MaxSliderFrequency", 22050), ("dBLimit", 30), ("dBPreampLimit", 30),
            ("DefaultBassFrequency", 100), ("DefaultTrebleFrequency", 6000), ("ConfigurationEditorPID", 0), ("STR_STRIPLEADING", 1), ("STR_STRIPTRAILING", 2), ("STR_STRIPALL", 8)] { m.set(name, Int(n)); }
        for (name, v) in [("Pi", std::f64::consts::PI), ("QualityDefault", 1.41), ("BassPreampFactor", -0.4), ("TreblePreampFactor", -0.2)] { m.set(name, Float(v)); }
        for (name, size) in [("Text", &[9150][..]), ("Sliders", &[31, 7])] { m.set(name, Array::empty(size)); }
        m.set("NoDevices", Bool(true));
        m.set("ThemeIniFile", text(""));
        Original(m)
    }

    fn build(&mut self, preset: &str, write_all: bool) -> String {
        for (name, size) in [("Equalizer", &[1, 6, 31][..]), ("Effects", &[19, 4]), ("SurroundEffect", &[10, 8]), ("UpmixEffect", &[6]), ("MidsideEffect", &[6]), ("aCommands", &[7])] { self.0.set(name, Array::empty(size)); }
        self.0.set("WriteAll", Int(write_all as i64));
        self.0.call("readfile", vec![File(Rc::new(sections(preset)))]);
        let parts = Array::empty(&[5]);
        self.0.call("addtofilterfile", vec![parts.clone()]);
        let Value::Array(parts) = parts else { unreachable!() };
        let parts = parts.borrow();
        (0..5).map(|i| parts.get(&[i]).string()).collect()
    }
}

/// Reads an ini file without the help of peace-core. The first of two equal keys counts, as in Windows.
fn sections(preset: &str) -> Sections {
    let (mut all, mut name) = (Sections::new(), None);
    for line in preset.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix('[') { name = Some(rest.split(']').next().unwrap_or("").trim().to_ascii_lowercase()); }
        else if let (Some((key, value)), Some(name)) = (line.split_once('='), &name) {
            all.entry(name.clone()).or_default().entry(key.trim().to_ascii_lowercase()).or_insert_with(|| value.trim().into());
        }
    }
    all
}

fn ours(text: &str, write_all: bool) -> String { apo::build(&preset::read(text, &preset::Limits::default()), "", write_all) }

/// A line with `#` for every number, to count how different the lines are.
fn kind(line: &str) -> String {
    let (mut kind, mut number) = (String::new(), false);
    for c in line.chars() {
        let digit = c.is_ascii_digit() || number && c == '.';
        if digit && !number {
            if kind.ends_with('-') { kind.pop(); }
            kind.push('#');
        } else if !digit { kind.push(c); }
        number = digit;
    }
    kind
}

fn in_folder(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display())).map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "peace")).collect();
    all.sort();
    all
}

fn read(file: &Path) -> String { peace_core::ini::decode(&fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))) }

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut original = Original::new(&read(&root.join("../../reference/au3/Peace17012.au3")));
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let [command, folder] = &arguments[..] {
        if command == "write" {
            let files = in_folder(Path::new(folder));
            for f in &files { fs::write(f.with_extension("txt"), original.build(&read(f), false)).unwrap(); }
            return println!("{} files written", files.len());
        }
    }
    let number = |i: usize, usual| arguments.get(i).map_or(usual, |a| a.parse().unwrap_or_else(|_| panic!("{a} is not a number")));
    let (count, seed) = (number(0, 2000), number(1, 1));

    // First of all the interpreter itself: files that a real Peace wrote, and those of the tests.
    let fixtures = root.join("tests/fixtures");
    let local = fixtures.join("local");
    if local.join("peace.txt").exists() {
        assert_eq!(original.build(&read(&local.join("Last Configuration.peace")), false), read(&local.join("peace.txt")), "not what Peace wrote");
        println!("the interpreter makes the same file as a real Peace");
    }
    for f in in_folder(&fixtures.join("golden")) { assert_eq!(original.build(&read(&f), false), read(&f.with_extension("txt")), "{}", f.display()); }

    let mut random = presets::Random(seed);
    let (mut lines, mut different, mut kinds) = (0, 0, HashSet::new());
    for i in 0..count {
        let write_all = i % 2 == 1;
        let preset = presets::preset(&mut random);
        let (theirs, ours) = (original.build(&preset, write_all), ours(&preset, write_all));
        lines += theirs.matches("\r\n").count();
        kinds.extend(theirs.lines().map(kind));
        if theirs == ours { continue; }
        different += 1;
        if different > 5 { continue; }
        let at = theirs.lines().zip(ours.lines()).take_while(|(a, b)| a == b).count();
        let line = |s: &str| s.lines().nth(at).unwrap_or("(nothing)").to_string();
        println!("preset {i}, line {}\n  Peace:    {}\n  peace-rs: {}", at + 1, line(&theirs), line(&ours));
    }
    println!("{count} presets, {lines} lines, {} kinds of line, {different} presets differ", kinds.len());
    std::process::exit((different > 0) as i32);
}

//! The themes and the headphones. They would be two thirds of the program, and Windows checks all of it at every start.
//! So they lie in a file beside it and are only read when somebody wants them. A setup has them behind the program.
use std::{fs::File, io::{self, Read, Seek, SeekFrom}, path::Path};

include!(concat!(env!("OUT_DIR"), "/data.rs"));

pub const FILE: &str = "peace-rs.dat";
/// With the stamp at the end.
const LENGTH: usize = PARTS[PARTS.len() - 1].1.end + STAMP.len();

/// Where the last part of a program ends, according to its own table.
fn end_of_program(f: &mut File) -> Option<u64> {
    let mut head = Vec::new();
    f.seek(SeekFrom::Start(0)).ok()?;
    f.take(4096).read_to_end(&mut head).ok()?;
    let number = |at: usize, n: usize| Some(head.get(at..at + n)?.iter().rev().fold(0u64, |v, b| v << 8 | *b as u64));
    let pe = number(0x3C, 4)? as usize;
    if !head.starts_with(b"MZ") || head.get(pe..pe + 4)? != b"PE\0\0" { return None; }
    let table = pe + 24 + number(pe + 20, 2)? as usize;
    (0..number(pe + 6, 2)? as usize).map(|i| Some(number(table + 40 * i + 16, 4)? + number(table + 40 * i + 20, 4)?)).collect::<Option<Vec<_>>>()?.into_iter().max()
}

/// The data that belong to a program, and where they begin in their file.
fn find(program: &Path) -> Option<(File, u64)> {
    let fitting = |mut f: File, from: u64| {
        let mut stamp = [0; STAMP.len()];
        f.seek(SeekFrom::Start(from + (LENGTH - STAMP.len()) as u64)).ok()?;
        f.read_exact(&mut stamp).ok()?;
        (stamp == STAMP).then_some((f, from))
    };
    #[cfg(debug_assertions)]
    if let Some(built) = File::open(concat!(env!("OUT_DIR"), "/peace-rs.dat")).ok().and_then(|f| fitting(f, 0)) { return Some(built); }
    let beside = File::open(program.with_file_name(FILE)).ok().and_then(|f| fitting(f, 0));
    beside.or_else(|| {
        let mut f = File::open(program).ok()?;
        let end = end_of_program(&mut f)?;
        fitting(f, end)
    })
}

/// One of the files. Nothing when somebody took the data away.
pub fn read(name: &str) -> Option<Vec<u8>> {
    let part = &PARTS.iter().find(|p| p.0 == name)?.1;
    let (mut f, from) = find(&std::env::current_exe().ok()?)?;
    f.seek(SeekFrom::Start(from + part.start as u64)).ok()?;
    let mut data = vec![0; part.len()];
    f.read_exact(&mut data).ok()?;
    Some(data)
}

/// Takes a setup apart: the program and what belongs beside it.
pub fn split(setup: &Path) -> io::Result<(Vec<u8>, Option<Vec<u8>>)> {
    let mut program = std::fs::read(setup)?;
    let data = find(setup).and_then(|(mut f, from)| {
        let mut data = vec![0; LENGTH];
        f.seek(SeekFrom::Start(from)).ok()?;
        f.read_exact(&mut data).ok()?;
        Some(data)
    });
    if let Some(end) = end_of_program(&mut File::open(setup)?) { program.truncate(end as usize); }
    Ok((program, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_comes_apart_again() {
        let dir = std::env::temp_dir().join(format!("peace-rs data {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (own, data) = split(&std::env::current_exe().unwrap()).unwrap();
        let data = data.unwrap();
        assert_eq!(data.len(), LENGTH);
        for (name, part) in PARTS { assert_eq!(read(name).unwrap(), data[part.clone()], "{name}"); }
        assert!(read("somebody else's").is_none());
        // The table of the program knows its end, with or without something behind it.
        let setup = dir.join("setup.exe");
        std::fs::write(&setup, [&own[..], &data].concat()).unwrap();
        assert_eq!(end_of_program(&mut File::open(&setup).unwrap()), Some(own.len() as u64));
        assert!(split(&setup).unwrap() == (own, Some(data)));
        // Other files are taken as they are.
        std::fs::write(&setup, "no program").unwrap();
        assert_eq!(split(&setup).unwrap().0, b"no program");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

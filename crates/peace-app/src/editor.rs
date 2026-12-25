//! Equalizer APO's Configuration Editor for the commands of a configuration.
//! The commands go into two files, which the editor opens and Equalizer APO includes.
use crate::store;
use peace_core::ini;
use std::{fs, io, path::{Path, PathBuf}, process::{Child, Command}};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{
            Diagnostics::ToolHelp::*,
            Registry::*,
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
};

const PROGRAM: &str = "Editor.exe";
const KEY: PCWSTR = w!(r"Software\EqualizerAPO\Configuration Editor");
const NAMES: [&str; 2] = ["Before Peace-rs EQ and effects.txt", "After Peace-rs EQ and effects.txt"];

pub enum Problem {
    /// Somebody else started the editor.
    Running,
    Failed(io::Error),
}

/// The two files, removed at the end.
struct Files { paths: [PathBuf; 2], texts: [String; 2] }

impl Files {
    fn create(dir: &Path, texts: [&str; 2]) -> io::Result<Files> {
        let files = Files { paths: NAMES.map(|n| dir.join(n)), texts: texts.map(tidy) };
        for (path, text) in files.paths.iter().zip(&files.texts) { fs::write(path, text)?; }
        Ok(files)
    }

    /// Both texts, if one of them is not what it was.
    fn changes(&mut self) -> Option<[String; 2]> {
        // The editor may be writing: then there is a next time.
        let read = |p: &PathBuf| fs::read(p).ok().map(|b| tidy(&String::from_utf8(b).unwrap_or_else(|e| ini::decode(e.as_bytes()))));
        let texts = [read(&self.paths[0])?, read(&self.paths[1])?];
        if texts == self.texts { return None; }
        self.texts = texts.clone();
        Some(texts)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for p in &self.paths { let _ = fs::remove_file(p); }
    }
}

fn tidy(text: &str) -> String {
    text.trim_start_matches('\u{feff}').trim().replace("\r\n", "\n").replace('\n', "\r\n")
}

/// A value of the registry, or nothing if there was none.
type Value = Option<(REG_VALUE_TYPE, Vec<u8>)>;

/// Values of the editor's own settings that are put back afterwards.
struct Settings(Vec<(PCWSTR, Value)>);

impl Settings {
    fn change(name: PCWSTR, kind: REG_VALUE_TYPE, data: &[u8]) -> io::Result<()> {
        // SAFETY: the data outlives the call and its size is passed along.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, kind.0, Some(data.as_ptr() as _), data.len() as u32) }.ok().map_err(io::Error::from)
    }
    fn read(name: PCWSTR) -> Value {
        let (mut kind, mut size) = (REG_VALUE_TYPE(0), 0);
        // SAFETY: first the size, then a buffer of that size.
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, KEY, name, RRF_RT_ANY, Some(&mut kind), None, Some(&mut size)).ok().ok()?;
            let mut data = vec![0u8; size as usize];
            RegGetValueW(HKEY_CURRENT_USER, KEY, name, RRF_RT_ANY, Some(&mut kind), Some(data.as_mut_ptr() as _), Some(&mut size)).ok().ok()?;
            data.truncate(size as usize);
            Some((kind, data))
        }
    }
    /// Changes in the editor count at once, and it opens our files before the user's own.
    fn prepare(files: &[PathBuf; 2], dir: &Path) -> io::Result<Settings> {
        let names = [w!("instantMode"), w!("openFiles")];
        let settings = Settings(names.map(|n| (n, Self::read(n))).into());
        let bytes = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        Self::change(names[0], REG_SZ, &bytes("true"))?;
        let mut list: Vec<u8> = files.iter().flat_map(|f| bytes(&f.to_string_lossy())).collect();
        match &settings.0[1].1 {
            Some((_, others)) if others.len() > 2 => list.extend(others),
            _ => { list.extend(bytes(&dir.join("config.txt").to_string_lossy())); list.extend([0, 0]); }
        }
        Self::change(names[1], REG_MULTI_SZ, &list)?;
        Ok(settings)
    }
}

impl Drop for Settings {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            match value {
                Some((kind, data)) => { let _ = Self::change(*name, *kind, data); }
                // SAFETY: plain call.
                None => unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, *name); },
            }
        }
    }
}

pub struct Editor { process: Child, files: Files, _settings: Settings }

impl Editor {
    pub fn start(dir: &Path, texts: [&str; 2]) -> Result<Editor, Problem> {
        let folder = store::install_path().ok_or_else(|| Problem::Failed(io::ErrorKind::NotFound.into()))?;
        let program = folder.join(PROGRAM);
        if running(&program) { return Err(Problem::Running); }
        let start = || {
            let files = Files::create(dir, texts)?;
            let _settings = Settings::prepare(&files.paths, dir)?;
            let process = Command::new(&program).current_dir(&folder).spawn()?;
            Ok(Editor { process, files, _settings })
        };
        start().map_err(Problem::Failed)
    }

    pub fn names(&self) -> [&'static str; 2] { NAMES }
    pub fn changes(&mut self) -> Option<[String; 2]> { self.files.changes() }
    pub fn ended(&mut self) -> bool { !matches!(self.process.try_wait(), Ok(None)) }

    /// Closes the editor. It stores every change at once, so nothing gets lost.
    pub fn stop(&mut self) {
        if !self.ended() { let _ = self.process.kill(); let _ = self.process.wait(); }
    }
}

impl Drop for Editor {
    fn drop(&mut self) { self.stop(); }
}

/// Whether a program runs, no matter who started it.
fn running(program: &Path) -> bool {
    // SAFETY: the handles are closed again and the buffers outlive the calls.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        let mut found = false;
        while more && !found {
            let name = String::from_utf16_lossy(&entry.szExeFile);
            if name.trim_end_matches('\0').eq_ignore_ascii_case(PROGRAM) {
                if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) {
                    let mut path = [0u16; 1024];
                    let mut size = path.len() as u32;
                    let known = QueryFullProcessImageNameW(process, PROCESS_NAME_FORMAT(0), PWSTR(path.as_mut_ptr()), &mut size).is_ok();
                    let _ = CloseHandle(process);
                    found = known && String::from_utf16_lossy(&path[..size as usize]).eq_ignore_ascii_case(&program.to_string_lossy());
                }
            }
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_carry_the_commands() {
        let dir = std::env::temp_dir().join(format!("peace-rs-editor-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut files = Files::create(&dir, ["Preamp: -3 dB", ""]).unwrap();
        assert_eq!(files.changes(), None);
        fs::write(&files.paths[1], "# Бас\nFilter: ON PK Fc 50 Hz Gain 3 dB Q 1\n").unwrap();
        assert_eq!(files.changes(), Some(["Preamp: -3 dB".into(), "# Бас\r\nFilter: ON PK Fc 50 Hz Gain 3 dB Q 1".into()]));
        assert_eq!(files.changes(), None);
        drop(files);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn finds_programs() {
        assert!(!running(Path::new(r"C:\nowhere\Editor.exe")));
    }
}

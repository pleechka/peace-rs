//! The Equalizer APO configuration folder: presets and Peace's settings file.
use peace_core::{automation::Set, ini::{self, Ini}, model::Config, preset::{self, Limits}};
use std::{fs, io::ErrorKind, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        System::{Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ}, WindowsProgramming::WritePrivateProfileStringW},
        UI::{Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW}, WindowsAndMessaging::FindWindowW},
    },
};

pub const LAST: &str = "Last Configuration";
/// What Equalizer APO's setup writes, without the spaces. Nobody misses it.
const EXAMPLE: &str = "Preamp:-6dBInclude:example.txtGraphicEQ:250;400;630;1000;1600;2500;4000;6300;10000;16000;25000;40000;63000;100000;160000";

/// How far Equalizer APO is from reading `peace.txt`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Included {
    Ready,
    /// Nothing in `config.txt` that could be lost.
    Free,
    /// `config.txt` has commands of its own.
    Taken,
    /// There is no folder for it.
    NotInstalled,
}

pub struct Store {
    pub dir: PathBuf,
    /// False for a folder given on the command line, e.g. for tests.
    pub live: bool,
    /// Where the configurations are, normally the same folder.
    pub folder: PathBuf,
}

impl Store {
    pub fn open(custom: Option<PathBuf>) -> Self {
        match custom {
            Some(dir) => Store { folder: dir.clone(), dir, live: false },
            None => { let dir = config_path().unwrap_or_else(|| r"C:\Program Files\EqualizerAPO\config".into()); Store { folder: dir.clone(), dir, live: true } }
        }
    }

    /// Follows the setting for the folder of the configurations.
    pub fn find_folder(&mut self, ini: &Ini) {
        let folder = ini.get("General", "Configurations Path").map(|p| PathBuf::from(p.trim_end_matches('\\'))).filter(|p| p.is_dir());
        // The settings of a copy may still name the real folder, which is not to be touched.
        self.folder = folder.filter(|f| self.live || f.starts_with(&self.dir)).unwrap_or_else(|| self.dir.clone());
    }

    pub fn settings(&self) -> Ini {
        Ini::parse(&fs::read(self.dir.join("peace.ini")).map(|b| ini::decode(&b)).unwrap_or_default())
    }

    /// Changes one key and leaves the rest of Peace's settings alone.
    pub fn set(&self, key: &str, value: &str) {
        self.set_in("General", key, value);
    }

    pub fn set_in(&self, section: &str, key: &str, value: &str) { self.set_file(&self.dir.join("peace.ini"), section, key, value); }

    pub fn set_file(&self, path: &Path, section: &str, key: &str, value: &str) {
        let file = HSTRING::from(path.as_os_str());
        // Windows would write other letters in the encoding of the file, which may not have them.
        if ![section, key, value].iter().all(|t| t.is_ascii()) {
            let old = fs::read(path);
            let new = old.as_ref().is_err_and(|e| e.kind() == ErrorKind::NotFound);
            let old = old.unwrap_or_default();
            if new || !old.is_empty() && !old.starts_with(&[0xFF, 0xFE]) { let _ = fs::write(path, ini::wide(&ini::decode(&old))); }
        }
        // SAFETY: all strings outlive the call.
        unsafe { let _ = WritePrivateProfileStringW(&HSTRING::from(section), &HSTRING::from(key), &HSTRING::from(value), &file); }
    }

    /// Puts other lines in place of a section.
    pub fn replace(&self, section: &str, lines: &[(String, String)]) {
        let (name, file) = (HSTRING::from(section), HSTRING::from(self.dir.join("peace.ini").as_os_str()));
        // SAFETY: all strings outlive the call. Without a key the section is removed.
        unsafe { let _ = WritePrivateProfileStringW(&name, PCWSTR::null(), PCWSTR::null(), &file); }
        for (key, value) in lines { self.set_in(section, key, value); }
    }

    pub fn set_path(&self, name: &str) -> PathBuf { self.folder.join(format!("{name}.peaceset")) }

    /// Configurations that are activated together.
    pub fn sets(&self) -> Vec<(String, Set)> {
        let mut all: Vec<(String, Set)> = self.names("peaceset").into_iter().filter_map(|name| {
            let set = Set::read(&Ini::parse(&ini::decode(&fs::read(self.set_path(&name)).ok()?)));
            Some((name, set))
        }).collect();
        all.sort_by_key(|s| s.0.to_lowercase());
        all
    }

    fn names(&self, extension: &str) -> Vec<String> {
        fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)))
            .filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect()
    }

    pub fn path(&self, preset: &str) -> PathBuf {
        self.folder.join(format!("{preset}.peace"))
    }

    pub fn load(&self, preset: &str, limits: &Limits) -> std::io::Result<Config> {
        Ok(preset::read(&ini::decode(&fs::read(self.path(preset))?), limits))
    }

    pub fn presets(&self) -> Vec<String> {
        let mut v = self.names("peace");
        v.retain(|n| n != LAST);
        v.sort_by_key(|n| n.to_lowercase());
        v
    }

    /// The hotkey a configuration has, without the modifiers.
    pub fn key(&self, preset: &str) -> Option<String> {
        let text = ini::decode(&fs::read(self.path(preset)).ok()?);
        let own = text.find("[Configuration]")?;
        Ini::parse(&text[own..]).get("Configuration", "HotKey").filter(|k| !k.is_empty()).map(str::to_string)
    }

    /// The number other programs choose a configuration by, or 0.
    pub fn number(&self, preset: &str) -> isize {
        fs::read(self.path(preset)).map_or(0, |b| Ini::parse(&ini::decode(&b)).number("General", "Id", 0.0) as isize)
    }

    pub fn set_key(&self, preset: &str, key: Option<&str>) {
        let (value, file) = (key.map(HSTRING::from), HSTRING::from(self.path(preset).as_os_str()));
        // SAFETY: all strings outlive the call. Without a value the key is removed.
        unsafe { let _ = WritePrivateProfileStringW(w!("Configuration"), w!("HotKey"), value.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())), &file); }
    }

    /// Whether Equalizer APO is set up to read `peace.txt`.
    pub fn included(&self) -> Included {
        let text = match fs::read(self.dir.join("config.txt")) {
            Ok(b) => ini::decode(&b),
            Err(_) if !self.dir.is_dir() => return Included::NotInstalled,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            // Something is there that can't be read, so it is not touched without a question.
            Err(_) => return Included::Taken,
        };
        let there = text.lines()
            .any(|l| l.split_once(':').is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case("include") && Path::new(v.trim()).file_name().is_some_and(|f| f.eq_ignore_ascii_case("peace.txt"))));
        let words: String = text.split_whitespace().collect();
        if there { Included::Ready } else if words.is_empty() || words == EXAMPLE { Included::Free } else { Included::Taken }
    }

    /// Whether there are no commands for Equalizer APO at all.
    pub fn emptied(&self) -> bool { fs::read(self.dir.join("peace.txt")).map_or(true, |b| b.is_empty()) }

    /// Makes Equalizer APO read `peace.txt` and nothing else. What was there is kept in another file.
    pub fn include(&self) -> std::io::Result<()> {
        let file = self.dir.join("config.txt");
        if self.included() == Included::Taken {
            let copy = (0..).map(|n| self.dir.join(if n == 0 { "configbeforePeace-rs.txt".into() } else { format!("configbeforePeace-rs{n}.txt") })).find(|f| !f.exists());
            fs::copy(&file, copy.unwrap_or_default())?;
        }
        fs::write(file, "Include: peace.txt\r\n")
    }

    /// Gives `config.txt` back what `include` took away. False when there is nothing to give back.
    pub fn exclude(&self) -> std::io::Result<bool> {
        let (file, copy) = (self.dir.join("config.txt"), self.dir.join("configbeforePeace-rs.txt"));
        let ours = fs::read(&file).is_ok_and(|b| ini::decode(&b).trim() == "Include: peace.txt");
        if !ours || !copy.exists() { return Ok(false); }
        fs::copy(&copy, &file)?;
        Ok(true)
    }

    /// The original program writes the same files, so both must not run together.
    pub fn original_running(&self) -> bool {
        // SAFETY: plain window lookup.
        self.live && unsafe { FindWindowW(w!("AutoIt v3 GUI"), w!("Peace window messages")).is_ok() }
    }
}

fn config_path() -> Option<PathBuf> {
    registry(w!("ConfigPath"))
}

/// Where Equalizer APO and its device selector are installed.
pub fn install_path() -> Option<PathBuf> {
    registry(w!("InstallPath"))
}

/// Moves a file to the recycle bin.
pub fn recycle(path: &Path) -> std::io::Result<()> {
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut o = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16, ..Default::default() };
    // SAFETY: the double zero ends the list of files, which outlives the call.
    match unsafe { SHFileOperationW(&mut o) } {
        0 if !path.exists() => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code)),
    }
}

fn registry(value: PCWSTR) -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: the size in bytes of the buffer is passed along.
    let result = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\EqualizerAPO"), value, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size))
    };
    result.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]).into())
}

/// A name that can be used as a file name.
pub fn valid_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.eq_ignore_ascii_case(LAST) && !name.ends_with('.') && !name.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert!(valid_name("Мой бас 2"));
        for bad in ["", "  ", "a/b", r"..\x", "a:b", "last configuration", "x."] { assert!(!valid_name(bad), "{bad}"); }
    }
}

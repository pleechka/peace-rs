//! The Equalizer APO configuration folder: presets and Peace's settings file.
use peace_core::{ini::{self, Ini}, model::Config, preset::{self, Limits}};
use std::{fs, path::{Path, PathBuf}};
use windows::{
    core::{w, HSTRING},
    Win32::{
        System::{Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ}, WindowsProgramming::WritePrivateProfileStringW},
        UI::WindowsAndMessaging::FindWindowW,
    },
};

pub const LAST: &str = "Last Configuration";

pub struct Store {
    pub dir: PathBuf,
    /// False for a folder given on the command line, e.g. for tests.
    pub live: bool,
}

impl Store {
    pub fn open(custom: Option<PathBuf>) -> Self {
        match custom {
            Some(dir) => Store { dir, live: false },
            None => Store { dir: config_path().unwrap_or_else(|| r"C:\Program Files\EqualizerAPO\config".into()), live: true },
        }
    }

    pub fn settings(&self) -> Ini {
        Ini::parse(&fs::read(self.dir.join("peace.ini")).map(|b| ini::decode(&b)).unwrap_or_default())
    }

    /// Changes one key and leaves the rest of Peace's settings alone.
    pub fn set(&self, key: &str, value: &str) {
        let file = HSTRING::from(self.dir.join("peace.ini").as_os_str());
        // SAFETY: all strings outlive the call.
        unsafe { let _ = WritePrivateProfileStringW(w!("General"), &HSTRING::from(key), &HSTRING::from(value), &file); }
    }

    pub fn path(&self, preset: &str) -> PathBuf {
        self.dir.join(format!("{preset}.peace"))
    }

    pub fn load(&self, preset: &str, limits: &Limits) -> std::io::Result<Config> {
        Ok(preset::read(&ini::decode(&fs::read(self.path(preset))?), limits))
    }

    pub fn presets(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.dir).into_iter().flatten().flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("peace")))
            .filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .filter(|n| n != LAST).collect();
        v.sort_by_key(|n| n.to_lowercase());
        v
    }

    /// Whether Equalizer APO is set up to read `peace.txt`.
    pub fn included(&self) -> bool {
        fs::read(self.dir.join("config.txt")).map(|b| ini::decode(&b)).unwrap_or_default().lines()
            .any(|l| l.split_once(':').is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case("include") && Path::new(v.trim()).file_name().is_some_and(|f| f.eq_ignore_ascii_case("peace.txt"))))
    }

    /// The original program writes the same files, so both must not run together.
    pub fn original_running(&self) -> bool {
        // SAFETY: plain window lookup.
        self.live && unsafe { FindWindowW(w!("AutoIt v3 GUI"), w!("Peace window messages")).is_ok() }
    }
}

fn config_path() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: the size in bytes of the buffer is passed along.
    let result = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\EqualizerAPO"), w!("ConfigPath"), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size))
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

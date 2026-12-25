//! The trace log in the documents folder, written while the user has switched it on.
use std::{fmt::Display, fs::OpenOptions, io::Write, path::PathBuf, sync::Mutex};
use windows::Win32::{System::{Com::CoTaskMemFree, SystemInformation::GetLocalTime}, UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT}};

const NAME: &str = "Peace-rs.log";
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the log is. Tests have their own one.
pub fn path() -> Option<PathBuf> {
    if cfg!(test) { return Some(std::env::temp_dir().join(format!("{}-{NAME}", std::process::id()))); }
    // SAFETY: Windows allocates the text, which is copied and freed.
    let folder = unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let folder = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        folder?
    };
    Some(PathBuf::from(folder).join(NAME))
}

fn lock() -> std::sync::MutexGuard<'static, Option<PathBuf>> { FILE.lock().unwrap_or_else(|e| e.into_inner()) }

/// Starts or ends writing. Like Peace it removes the file once nobody wants it any more.
pub fn switch(on: bool) { turn(&mut lock(), on, path()); }

fn turn(file: &mut Option<PathBuf>, on: bool, path: Option<PathBuf>) {
    if on == file.is_some() { return; }
    if on { *file = path; } else if let Some(old) = file.take() { let _ = std::fs::remove_file(old); }
}

pub fn write(text: impl Display) { add(&lock(), text); }

fn add(file: &Option<PathBuf>, text: impl Display) {
    let Some(path) = file else { return };
    // SAFETY: plain call.
    let t = unsafe { GetLocalTime() };
    let line = format!("{}-{:02}-{:02} {:02}:{:02}:{:02}:{:03} {text}\r\n", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) { let _ = f.write_all(line.as_bytes()); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_writes_while_it_is_on() {
        let path = std::env::temp_dir().join(format!("peace-rs-log-{}", std::process::id()));
        let mut file = None;
        add(&file, "nobody asked");
        assert!(!path.exists());
        turn(&mut file, true, Some(path.clone()));
        add(&file, "first");
        add(&file, format_args!("{} {}", "second", 2));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().map(|l| &l[24..]).collect();
        assert_eq!(lines, ["first", "second 2"], "{text}");
        turn(&mut file, false, None);
        assert!(!path.exists());
    }
}

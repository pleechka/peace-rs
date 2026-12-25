//! Which programs run.
use std::collections::HashSet;
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::{Diagnostics::ToolHelp::*, ProcessStatus::EnumProcesses},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId},
    },
};

/// The numbers of all programs. This is quick enough to be asked all the time.
pub fn numbers() -> Vec<u32> {
    let mut all = vec![0u32; 1024];
    loop {
        let (room, mut used) = ((all.len() * 4) as u32, 0);
        // SAFETY: Windows gets the size of the buffer.
        if unsafe { EnumProcesses(all.as_mut_ptr(), room, &mut used) }.is_err() { return Vec::new(); }
        if used < room {
            all.truncate(used as usize / 4);
            return all;
        }
        all.resize(all.len() * 2, 0);
    }
}

/// The numbers and file names of all programs.
pub fn all() -> Vec<(u32, String)> {
    let mut list = Vec::new();
    // SAFETY: the structure knows its size, and the handle is closed at the end.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return list };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut p).is_ok();
        while more {
            let name = &p.szExeFile[..p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len())];
            // Number 0 is what the processor does when it does nothing.
            if p.th32ProcessID != 0 { list.push((p.th32ProcessID, String::from_utf16_lossy(name))); }
            more = Process32NextW(snapshot, &mut p).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    list
}

/// The programs that have a window, even if nobody can see it.
pub fn with_windows() -> HashSet<u32> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        let mut id = 0;
        GetWindowThreadProcessId(h, Some(&mut id));
        (*(l.0 as *mut HashSet<u32>)).insert(id);
        true.into()
    }
    let mut found = HashSet::new();
    // SAFETY: the set outlives the call.
    unsafe { let _ = EnumWindows(Some(add), LPARAM(&mut found as *mut _ as isize)); }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn this_program_runs() {
        let own = std::process::id();
        let name = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert!(numbers().contains(&own));
        assert!(all().iter().any(|p| p.0 == own && p.1.eq_ignore_ascii_case(&name)));
        assert!(!with_windows().is_empty());
    }

    /// Looking for programs has to be cheap, as it happens more than once a second.
    #[test]
    #[ignore]
    fn how_long_it_takes() {
        for (name, f) in [("numbers", &(|| numbers().len()) as &dyn Fn() -> usize), ("all", &|| all().len()), ("windows", &|| with_windows().len())] {
            let start = std::time::Instant::now();
            for _ in 0..50 { f(); }
            println!("{name}: {} programs, {:?}", f(), start.elapsed() / 50);
        }
    }
}

//! Shortcuts to this program on the desktop and in the startup menu.
use std::path::{Path, PathBuf};
use windows::{
    core::{Interface, Result, GUID, HSTRING},
    Win32::{
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::Shell::{FOLDERID_Desktop, FOLDERID_Startup, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT},
    },
};

pub struct Shortcut<'a> { pub arguments: &'a str, pub description: &'a str }

/// The desktop, or the menu of programs that start with Windows.
pub fn folder(startup: bool) -> Option<PathBuf> {
    known_folder(if startup { &FOLDERID_Startup } else { &FOLDERID_Desktop })
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let copy = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        copy.map(PathBuf::from)
    }
}

impl Shortcut<'_> {
    pub fn save(&self, file: &Path) -> Result<()> { self.save_to(&std::env::current_exe()?, file) }

    /// The same for another program.
    pub fn save_to(&self, program: &Path, file: &Path) -> Result<()> {
        // SAFETY: plain COM calls; the strings outlive them.
        unsafe {
            // Does nothing when the thread uses COM already.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(program.as_os_str()))?;
            link.SetArguments(&HSTRING::from(self.arguments))?;
            link.SetDescription(&HSTRING::from(self.description))?;
            if let Some(dir) = program.parent() { link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?; }
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)
        }
    }
}

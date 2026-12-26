//! The setup: the program itself, when its name says "setup". It puts a copy beside Equalizer APO's settings,
//! like Peace's setup tool does, and takes it away again.
use super::*;
use crate::{data, panel::{Event, Kind, Panel}, shortcut::{known_folder, Shortcut}, start, window::tabs};
use std::{path::Path, time::Instant};
use windows::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION},
    Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName},
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, MoveFileExW, VerQueryValueW, MOVEFILE_DELAY_UNTIL_REBOOT, VS_FIXEDFILEINFO},
    System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, REG_SZ},
    UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_Startup},
};

pub const PROGRAM: &str = "peace-rs.exe";
const G: &str = "General";
const APO_SITE: PCWSTR = w!("https://sourceforge.net/projects/equalizerapo/");
const ISSUES: PCWSTR = w!("https://github.com/pleechka/peace-rs/issues");
const VERSIONS: PCWSTR = w!("https://github.com/pleechka/peace-rs/releases");
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Peace-rs";

pub mod setup_id {
    pub const START: u16 = 101;
    pub const STATE: u16 = 1001;
    pub const NOTE: u16 = 1002;
    pub const GET_APO: u16 = 1003;
    pub const ON_DESKTOP: u16 = 1004;
    pub const IN_MENU: u16 = 1005;
    pub const INSTALL: u16 = 1006;
    pub const DONE: u16 = 1007;
    pub const APO_THERE: u16 = 1008;
    pub const APO_FOLDER: u16 = 1009;
    pub const DROP_SETTINGS: u16 = 2001;
    pub const DROP_FILES: u16 = 2002;
    pub const REMOVE: u16 = 2003;
    pub const REMOVED: u16 = 2004;
    /// The two after them say what to copy: the settings and the configurations.
    pub const BACK_UP: u16 = 3001;
    pub const COPY: u16 = 3002;
    pub const RESTORE: u16 = 4001;
    pub const COPY_BACK: u16 = 4002;
    /// On page 3; the same on page 4 is 1000 more.
    pub const FOLDER: u16 = 3010;
    pub const CHOOSE: u16 = 3011;
    pub const LANGUAGE: u16 = 5001;
    pub const SIMPLE: u16 = 5002;
    pub const FULL: u16 = 5003;
    pub const SMALL: u16 = 5004;
    pub const MEDIUM: u16 = 5005;
    pub const LARGE: u16 = 5006;
    pub const WINDOWS: u16 = 5007;
    pub const PICTURES: u16 = 5008;
    pub const MORE: u16 = 5009;
    pub const ADD: u16 = 5010;
    pub const DEVICES: u16 = 6001;
    pub const SITE: u16 = 6002;
    pub const ASK: u16 = 6003;
    pub const OTHERS: u16 = 6004;
}
use setup_id::*;

/// Height of the sliders, width and height of the list.
const SIZES: [(u16, [i32; 3]); 3] = [(SMALL, [200, 170, 100]), (MEDIUM, [300, 200, 165]), (LARGE, [450, 260, 300])];
const SIZE_KEYS: [&str; 3] = ["dB Slider Height", "Configurations Width", "Configurations Height"];

/// Whether the program was started to set itself up, and on which page.
pub fn wanted(program: &Path, arguments: &[String]) -> Option<u16> {
    let given = arguments.iter().position(|a| a.eq_ignore_ascii_case("--setup"));
    let named = program.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup"));
    let page = given.and_then(|i| arguments.get(i + 1)).filter(|p| p.eq_ignore_ascii_case("uninstall")).map_or(1, |_| 2);
    (given.is_some() || named).then_some(page)
}

/// The language of Windows, if there is a translation.
pub fn windows_language() -> &'static str {
    let mut name = [0u16; 85];
    // SAFETY: the buffer has the length Windows asks for.
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut name), 0) };
    language_of(&String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]))
}

fn language_of(locale: &str) -> &'static str {
    let simplified = ["zh-CN", "zh-SG", "zh-Hans"].iter().any(|z| locale.starts_with(z));
    match locale.split('-').next().unwrap_or("") {
        "zh" => if simplified { "Chinese simplified" } else { "Chinese traditional" },
        "cs" => "Czech", "nl" => "Dutch", "fr" => "French", "de" => "German", "it" => "Italian", "ko" => "Korean", "pt" => "Portuguese",
        "ru" => "Russian UTF8", "sr" => "Serbian", "es" => "Spanish", "tr" => "Turkish", "uk" => "Ukrainian", _ => "English",
    }
}

/// The version of a program, without zeros nobody writes.
fn version_of(file: &Path) -> Option<String> {
    let name = HSTRING::from(file.as_os_str());
    // SAFETY: the buffer has the size Windows asked for and lives as long as the pointer into it.
    unsafe {
        let size = GetFileVersionInfoSizeW(&name, None);
        if size == 0 { return None; }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&name, None, size, data.as_mut_ptr() as _).ok()?;
        let (mut info, mut length) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\"), &mut info, &mut length).as_bool() || info.is_null() { return None; }
        let v = (info as *const VS_FIXEDFILEINFO).read_unaligned();
        let parts = [v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xFFFF, v.dwFileVersionLS >> 16, v.dwFileVersionLS & 0xFFFF];
        let count = if parts[3] == 0 { 3 } else { 4 };
        Some(parts[..count].iter().map(u32::to_string).collect::<Vec<_>>().join("."))
    }
}

/// Tries again for a while, as long as somebody still uses the file.
fn patiently<R>(what: impl Fn() -> std::io::Result<R>) -> std::io::Result<R> {
    let start = Instant::now();
    loop {
        match what() {
            Err(e) if [ERROR_SHARING_VIOLATION, ERROR_ACCESS_DENIED].iter().any(|c| e.raw_os_error() == Some(c.0 as i32)) && start.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(100)),
            other => return other,
        }
    }
}

/// Puts the program and its data at their place. The old ones stay whole until the new ones are complete.
fn put(from: &Path, to: &Path) -> std::io::Result<()> {
    let (program, data) = data::split(from)?;
    // Read and written instead of copied: Windows would also copy the mark of a download and warn at every start.
    let write = |to: &Path, content: Vec<u8>| {
        let new = to.with_extension("new");
        std::fs::write(&new, content)?;
        patiently(|| std::fs::rename(&new, to)).inspect_err(|_| { let _ = std::fs::remove_file(&new); })
    };
    if let Some(d) = data { write(&to.with_file_name(data::FILE), d)?; }
    write(to, program)
}

/// Takes a program away, even when it is this one.
fn take_away(program: &Path) -> std::io::Result<()> {
    if !program.exists() { return Ok(()); }
    let own = std::env::current_exe().is_ok_and(|e| e == program);
    if !own { return patiently(|| std::fs::remove_file(program)); }
    // A running program can't be deleted, but it can move away.
    let away = std::env::temp_dir().join(format!("peace-rs-removed-{}.exe", std::process::id()));
    std::fs::rename(program, &away)?;
    // SAFETY: the name outlives the call. Without the rights for it the file waits for Windows to clean up.
    unsafe { let _ = MoveFileExW(&HSTRING::from(away.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT); }
    Ok(())
}

/// The entry in the list of installed programs.
fn list_program(key: &str, program: &Path) -> windows::core::Result<()> {
    let path = program.display();
    let texts = [
        ("DisplayName", SHORT.to_string()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("DisplayIcon", path.to_string()), ("Publisher", "pleechka, P.E. Verbeek".into()),
        ("UninstallString", format!("\"{path}\" --setup uninstall")), ("ModifyPath", format!("\"{path}\" --setup")),
        ("InstallLocation", program.parent().unwrap_or(Path::new("")).display().to_string()), ("URLInfoAbout", "https://github.com/pleechka/peace-rs".into()),
    ];
    let key = HSTRING::from(key);
    for (name, text) in texts {
        let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: the size is that of the text with its zero.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr() as _), data.len() as u32 * 2).ok()?; }
    }
    let size = [program.to_path_buf(), program.with_file_name(data::FILE)].iter().map(|f| f.metadata().map_or(0, |m| m.len() as u32 / 1024)).sum();
    for (name, value) in [("EstimatedSize", size), ("NoRepair", 1)] {
        // SAFETY: a number of four bytes.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_DWORD.0, Some(&value as *const u32 as _), 4).ok()?; }
    }
    Ok(())
}

fn unlist_program(key: &str) {
    // SAFETY: a constant key that belongs to this program.
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)); }
}

#[cfg(test)]
pub fn listed(key: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (mut data, mut size) = ([0u16; 512], 1024);
    // SAFETY: the size in bytes is that of the buffer.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(data.as_mut_ptr() as _), Some(&mut size)).ok().ok()?; }
    Some(String::from_utf16_lossy(&data[..size as usize / 2 - 1]))
}

/// Shows the setup until it is closed.
pub fn run(mut options: Options, page: u16) {
    options.fps = 0.0;
    let known = Store::open(options.dir.clone()).settings().get(G, "Language").is_some();
    if options.language.is_none() && !known { options.language = Some(windows_language().into()); }
    let hwnd = create(options);
    with(hwnd, |a| a.open_setup(page));
    let mut msg = MSG::default();
    // SAFETY: the usual message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if IsDialogMessageW(GetAncestor(msg.hwnd, GA_ROOT), &msg).as_bool() { continue; }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[derive(Clone, Copy)]
enum Place { Desktop, Menu, Startup }

impl App {
    fn program(&self) -> PathBuf { self.state.store.dir.join(PROGRAM) }

    /// A copy of the settings keeps everything to itself.
    fn shortcuts(&self, place: Place) -> Option<PathBuf> {
        let (id, name) = match place { Place::Desktop => (&FOLDERID_Desktop, "Desktop"), Place::Menu => (&FOLDERID_Programs, "Start menu"), Place::Startup => (&FOLDERID_Startup, "Startup") };
        if self.state.store.live && self.answers.is_none() { return known_folder(id); }
        let folder = self.state.store.dir.join(name);
        std::fs::create_dir_all(&folder).ok().map(|()| folder)
    }

    /// Where Windows looks for installed programs, or a place for tests.
    pub fn list_key(&self) -> String {
        if self.state.store.live && self.answers.is_none() { UNINSTALL.into() } else { format!(r"Software\Peace-rs test {}", self.state.store.dir.file_name().unwrap_or_default().to_string_lossy()) }
    }

    /// Ends the program that uses the files.
    fn stop_running(&self) { if self.state.store.live { tell_running("", start::Show::Quit); } }

    /// The original uses the same configurations and settings.
    fn with_original(&self) -> bool { self.state.store.dir.join("Peace.exe").exists() }

    pub fn open_setup(&mut self, page: u16) {
        let title = self.texts.own("Setup of Peace-rs", "Установка Peace-rs");
        self.open_panel(Kind::Setup, title, (640, 290), |a, p| a.build_setup(p));
        self.fill_setup();
        let there = self.apo_there();
        if let Some(p) = self.panel(Kind::Setup) { tabs::show(p, page, |_, id| id != GET_APO || !there); }
        self.fill_setup();
    }

    fn build_setup(&self, p: &Panel) {
        const H: i32 = 290;
        const X: i32 = 20;
        let own = |en, ru| self.texts.own(en, ru);
        let pages: Vec<(&str, String)> = [
            own("Install", "Установка"), own("Uninstall", "Удаление"), own("Back up", "Копия"), own("Restore", "Восстановление"), own("Basic settings", "Основные настройки"), own("Help", "Помощь"),
        ].into_iter().map(|t| (t, String::new())).collect();
        let button = |text| (p.width(text) + 16).max(88);
        let icon = 60;
        let label = |page: u16, y, text: &str| { p.label(1000 * page + tabs::LABEL, X, y, 0, text); };

        // Page 1
        let (version, apo, folder) = (own("Version to install", "Версия"), own("Equalizer APO installed?", "Equalizer APO установлен?"), own("Folder", "Папка"));
        let column = X + [version, apo, folder].map(|t| p.width(t)).into_iter().max().unwrap_or(0) + 20;
        let path = self.state.store.dir.display().to_string();
        for (y, text) in [(50, version), (75, apo), (100, folder)] { label(1, y, text); }
        p.label(1000 + tabs::LABEL, column, 50, 0, env!("CARGO_PKG_VERSION"));
        let answers = p.width(own("Yes", "Да")).max(p.width(own("No", "Нет")));
        p.label(APO_THERE, column, 75, answers, "");
        let get = own("Install Equalizer APO", "Установить Equalizer APO");
        p.button(GET_APO, column + answers + 15, 70, button(get), get, "");
        p.check(ON_DESKTOP, X, 130, own("Shortcut on the desktop", "Ярлык на рабочем столе"), "", true);
        p.check(IN_MENU, X, 152, own("Shortcut in the start menu", "Ярлык в меню «Пуск»"), "", true);
        let install = own("Install", "Установить");
        p.button(INSTALL, X, 180, button(install), install, "");
        let beside = X + button(install) + 12;

        // The pages with less text are as wide as the widest needs.
        let note = own("The original Peace is here, too. Both use the same configurations, but only one of them may run at a time.", "Здесь же установлен исходный Peace. Конфигурации у них общие, но запускать нужно что-то одно.");
        let help = [
            own("1. Install Equalizer APO and choose your sound devices in its Device Selector.", "1. Установите Equalizer APO и отметьте свои аудиоустройства в его Device Selector."),
            own("2. Restart Windows. Then install and start Peace-rs.", "2. Перезагрузите Windows. Затем установите и запустите Peace-rs."),
            own("3. No effect? Open the Device Selector again and check your device.", "3. Звук не меняется? Снова откройте Device Selector и проверьте своё устройство."),
            own("After big updates of Windows this can be necessary once more.", "После больших обновлений Windows это может понадобиться ещё раз."),
        ];
        let help_buttons = [(DEVICES, own("Device Selector", "Device Selector")), (SITE, own("Equalizer APO", "Equalizer APO")), (ASK, own("Report a problem", "Сообщить о проблеме")), (OTHERS, own("Other versions", "Другие версии"))];
        let row: i32 = help_buttons.iter().map(|b| button(b.1) + 10).sum();
        let width = [640, X + p.width(note) + X, column + p.width(&path) + X, tabs::end(p, 12, &pages) + 10, X + row + X, X + help.iter().map(|t| p.width(t)).max().unwrap_or(0) + X].into_iter().max().unwrap_or(640);
        p.widen(width);
        p.label(DONE, beside, 185, width - beside - X, "");
        p.add(APO_FOLDER, win::STATIC, (column, 100, width - column - X, 20), 0x8100, 0, Font::Normal, "", "");
        p.wrapped(NOTE, (X, 212, width - 2 * X, 34), if self.with_original() { note } else { "" });
        p.big_icon(STATE, (width - icon, 45), 48, Icon::new("red", 48));

        // Page 2
        label(2, 50, own("Removes the program, its shortcuts and its entry in the list of installed programs.", "Удаляет программу, её ярлыки и запись в списке установленных программ."));
        p.check(DROP_SETTINGS, X, 80, own("Also move the settings to the recycle bin", "Также отправить в корзину настройки"), "", false);
        p.check(DROP_FILES, X, 102, own("Also move the configurations to the recycle bin", "Также отправить в корзину конфигурации"), "", false);
        let kept = own("The original Peace needs them, so settings and configurations stay.", "Они нужны исходному Peace, поэтому настройки и конфигурации останутся.");
        if self.with_original() {
            label(2, 126, kept);
            for id in [DROP_SETTINGS, DROP_FILES] { p.enable(id, false); }
        }
        let remove = own("Uninstall", "Удалить");
        p.button(REMOVE, X, 180, button(remove), remove, "");
        p.label(REMOVED, X + button(remove) + 12, 185, width - X - button(remove) - 12 - X, "");

        // Pages 3 and 4
        let t = |n| self.texts.get(n);
        for (page, title, action, tip, checks) in [(3u16, own("Copy to this folder:", "Копировать в эту папку:"), 1460, 1461, [1462, 1463]), (4, own("Copy back from this folder:", "Вернуть из этой папки:"), 1470, 1471, [1472, 1473])] {
            label(page, 50, title);
            p.add(1000 * page + FOLDER % 1000, win::STATIC, (X, 72, width - 2 * X, 20), 0x8100, 0, Font::Normal, "", "");
            p.button(1000 * page + CHOOSE % 1000, X, 95, button(t(1453)), t(1453), t(1454));
            for (i, n) in checks.into_iter().enumerate() { p.check(1000 * page + 2 + i as u16, X, 130 + 22 * i as i32, t(n), "", true); }
            p.button(1000 * page + 1, X, 180, button(t(action)), t(action), t(tip));
        }

        // Page 5
        let titles = [own("Language", "Язык"), own("Window", "Окно"), own("Size", "Размер"), own("Look", "Вид")];
        let second = X + titles.map(|t| p.width(t)).into_iter().max().unwrap_or(0) + 20;
        for (i, text) in titles.into_iter().enumerate() { label(5, 50 + 32 * i as i32, text); }
        let languages: Vec<&str> = crate::lang::LANGUAGES.iter().map(|l| l.0).collect();
        p.combo(LANGUAGE, second, 46, 180, &languages, languages.iter().position(|l| *l == self.texts.language()).unwrap_or(0), "");
        let choices: [&[(u16, &str)]; 3] = [
            &[(SIMPLE, own("simple", "простое")), (FULL, own("full", "полное"))],
            &[(SMALL, own("small", "маленький")), (MEDIUM, own("normal", "обычный")), (LARGE, own("large", "большой"))],
            &[(WINDOWS, own("Windows", "Windows")), (PICTURES, own("drawn sliders", "рисованные слайдеры"))],
        ];
        let mut end = second + 180;
        for (i, all) in choices.into_iter().enumerate() {
            let mut x = second;
            for (j, (id, text)) in all.iter().enumerate() {
                p.radio(*id, x, 82 + 32 * i as i32, text, "", false, j == 0);
                x += p.width(text) + 16 + 12;
            }
            end = end.max(x);
        }
        let list = end + 20;
        p.label(5000 + tabs::LABEL, list, 50, 0, own("More configurations:", "Ещё конфигурации:"));
        let names: Vec<&str> = extras::PREDEFINED.iter().map(|c| c.0).collect();
        let add = own("Add", "Добавить");
        p.list(MORE, (list, 72, (width - X - list).max(150), 130), &names, t(280));
        p.button(ADD, list, 208, button(add), add, t(279));

        // Page 6
        for (i, text) in help.into_iter().enumerate() { label(6, 50 + 24 * i as i32, text); }
        let mut x = X;
        for (id, text) in help_buttons {
            p.button(id, x, 180, button(text), text, "");
            x += button(text) + 10;
        }

        tabs::build(p, (12, 10), width - 10, &pages);
        let (start, close) = (own("Start Peace-rs", "Запустить Peace-rs"), t(2205));
        p.button(START, 10, H - 35, button(start), start, "");
        p.button(2, width - 10 - button(close), H - 35, button(close), close, "");
    }

    /// Everything that depends on the files and settings.
    pub fn fill_setup(&self) {
        let Some(p) = self.panel(Kind::Setup) else { return };
        let (program, there) = (self.program(), self.apo_there());
        let installed = program.exists();
        let version = version_of(&program).unwrap_or_default();
        let own = |en, ru| self.texts.own(en, ru);
        p.set(APO_THERE, if there { own("Yes", "Да") } else { own("No", "Нет") });
        p.set(APO_FOLDER, &self.state.store.dir.display().to_string());
        // Without Equalizer APO nothing else can be done, so the line below is about it.
        if !there || self.updates.apo.is_some() { p.set(NOTE, &self.apo_text()); }
        p.enable(GET_APO, !self.updates.apo.is_some_and(effect::Fetch::busy));
        if win::style(p.item(INSTALL)) & WS_VISIBLE.0 != 0 { win::show(p.item(GET_APO), !there); }
        let text = if !installed { own("Not installed yet.", "Ещё не установлен.") } else if version == env!("CARGO_PKG_VERSION") { own("$1 is installed.", "Версия $1 установлена.") } else { own("$1 is installed and will be replaced.", "Установлена версия $1, она будет заменена.") };
        p.set(DONE, &text.replace("$1", &version));
        p.set(REMOVED, if installed { "" } else { own("Peace-rs is not installed.", "Peace-rs не установлен.") });
        for id in [INSTALL, COPY, COPY_BACK, 3003, 4003, BACK_UP, RESTORE, ADD, LANGUAGE, SIMPLE, FULL, SMALL, MEDIUM, LARGE, WINDOWS, PICTURES] { p.enable(id, there); }
        for id in [REMOVE, START] { p.enable(id, installed); }
        for id in [FOLDER, FOLDER + 1000] { p.set(id, &self.backup_folder()); }
        let s = &self.state.settings;
        let easy = s.number(G, "Program Mode", 0.0) == 1.0;
        let size = s.number(G, SIZE_KEYS[0], 300.0) as i32;
        let drawn = s.number("Skin", "Graphic Sliders", 0.0) == 1.0;
        for (id, on) in [(SIMPLE, easy), (FULL, !easy), (WINDOWS, !drawn), (PICTURES, drawn)].into_iter().chain(SIZES.map(|(id, v)| (id, v[0] == size))) { p.check_on(id, on); }
    }

    pub(super) fn setup_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Setup) else { return };
        match (e.id, e.code as u32) {
            (id, 0) if (tabs::TABS + 1..tabs::TABS + 7).contains(&id) => {
                let there = self.apo_there();
                tabs::show(p, id - tabs::TABS, |_, id| id != GET_APO || !there);
            }
            (START, 0) => self.start_installed(),
            (GET_APO, 0) => self.get_apo(),
            (SITE, 0) => self.open(APO_SITE),
            (ASK, 0) => self.open(ISSUES),
            (OTHERS, 0) => self.open(VERSIONS),
            (DEVICES, 0) => self.configurator(),
            (INSTALL, 0) => self.install(),
            (REMOVE, 0) => self.uninstall(),
            (BACK_UP, 0) => self.back_up(Kind::Setup, COPY),
            (RESTORE, 0) => {
                self.restore(Kind::Setup, COPY_BACK);
                self.fill_setup();
            }
            (id, 0) if id % 1000 == CHOOSE % 1000 => {
                self.choose_backup();
                self.fill_setup();
            }
            (LANGUAGE, CBN_SELCHANGE) => {
                let Some(l) = crate::lang::LANGUAGES.get(p.chosen(LANGUAGE)) else { return };
                self.state.remember(G, "Language", l.0);
            }
            (SIMPLE | FULL, 0) => {
                self.state.remember(G, "Program Mode", if e.id == SIMPLE { "1" } else { "0" });
                self.state.remember(G, "Show Program Mode", "0");
            }
            (WINDOWS | PICTURES, 0) => self.state.remember("Skin", "Graphic Sliders", if e.id == PICTURES { "1" } else { "0" }),
            (SMALL | MEDIUM | LARGE, 0) => {
                let values = SIZES[(e.id - SMALL) as usize].1;
                for (key, v) in SIZE_KEYS.into_iter().zip(values) { self.state.remember(G, key, &v.to_string()); }
            }
            (ADD, 0) => if let Some(i) = p.line(MORE) { self.add_predefined(i); },
            _ => {}
        }
    }

    fn start_installed(&mut self) {
        if self.answers.is_none() {
            let mut program = std::process::Command::new(self.program());
            if !self.state.store.live { program.arg("--config-dir").arg(&self.state.store.dir); }
            if let Err(e) = program.spawn() { return self.tell(&e.to_string()); }
        }
        self.close_panel(Kind::Setup);
    }

    fn install(&mut self) {
        let Ok(from) = std::env::current_exe() else { return };
        let from = self.setup_from.clone().unwrap_or(from);
        self.install_from(&from);
    }

    fn install_from(&mut self, from: &Path) {
        let Some(p) = self.panel(Kind::Setup) else { return };
        let places = [(Place::Desktop, p.checked(ON_DESKTOP)), (Place::Menu, p.checked(IN_MENU))];
        let program = self.program();
        if from != program {
            self.stop_running();
            if let Err(e) = put(from, &program) {
                let text = self.texts.own("Peace-rs could not be installed. Close it if it is running, or start the setup as administrator.", "Не удалось установить Peace-rs. Закройте его, если он запущен, или запустите установку от имени администратора.");
                return self.tell(&format!("{text}\n\n{}: {e}", program.display()));
            }
        }
        if self.state.settings.get(G, "Language").is_none() { self.state.remember(G, "Language", self.texts.language()); }
        let extra = if self.state.store.live { String::new() } else { format!("--config-dir \"{}\"", self.state.store.dir.display()) };
        for (place, wanted) in places {
            let Some(file) = self.shortcuts(place).map(|f| f.join(format!("{SHORT}.lnk"))) else { continue };
            if !wanted { continue; }
            if let Err(e) = (Shortcut { arguments: &extra, description: SHORT }).save_to(&program, &file) { self.tell(&format!("{}: {}", file.display(), e.message())); }
        }
        if let Err(e) = list_program(&self.list_key(), &program) { crate::log::write(format_args!("No entry in the list of programs: {e}")); }
        crate::log::write(format_args!("Installed as {}", program.display()));
        self.fill_setup();
        if let Some(p) = self.panel(Kind::Setup) {
            p.set(DONE, self.texts.own("Done. Peace-rs is ready to start.", "Готово. Peace-rs можно запускать."));
            // SAFETY: a control of this window.
            unsafe { let _ = SetFocus(Some(p.item(START))); }
        }
    }

    fn uninstall(&mut self) {
        let Some(p) = self.panel(Kind::Setup) else { return };
        let shared = self.with_original();
        let (settings, files) = (p.checked(DROP_SETTINGS) && !shared, p.checked(DROP_FILES) && !shared);
        if !self.ask_yes(self.texts.own("Uninstall Peace-rs?", "Удалить Peace-rs?")) { return; }
        self.stop_running();
        if let Err(e) = take_away(&self.program()) { return self.tell(&format!("{}: {e}", self.program().display())); }
        let _ = std::fs::remove_file(self.program().with_file_name(data::FILE));
        for place in [Place::Desktop, Place::Menu, Place::Startup] {
            for file in self.shortcuts(place).and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                // Also those for single configurations.
                if name == format!("{SHORT}.lnk") || name.starts_with(&format!("{SHORT} - ")) && name.ends_with(".lnk") { let _ = std::fs::remove_file(file.path()); }
            }
        }
        unlist_program(&self.list_key());
        let store = &self.state.store;
        if !shared {
            // Nobody is left to change the sound, so it becomes what it was.
            if !store.exclude().unwrap_or(false) { self.state.leave_empty(); }
        }
        let store = &self.state.store;
        let mut gone: Vec<PathBuf> = Vec::new();
        if settings { gone.extend(["peace.ini", "midisettings.ini"].map(|f| store.dir.join(f))); }
        if files { gone.extend(settings::configurations(&store.folder).into_iter().chain(store.sets().iter().map(|s| store.set_path(&s.0)))); }
        let failed: Vec<String> = gone.iter().filter(|f| f.exists()).filter_map(|f| store::recycle(f).err().map(|e| format!("{}: {e}", f.display()))).collect();
        if !failed.is_empty() { self.tell(&failed.join("\n")); }
        self.fill_setup();
        if let Some(p) = self.panel(Kind::Setup) { p.set(REMOVED, self.texts.own("Peace-rs has been removed.", "Peace-rs удалён.")); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_decides() {
        let w = |name: &str, arguments: &[&str]| wanted(Path::new(name), &arguments.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!((w("peace-rs.exe", &[]), w("peace-rs.exe", &["Rock", "start"])), (None, None));
        assert_eq!((w("peace-rs-1.0.0-setup.exe", &[]), w(r"C:\setup\peace-rs.exe", &[]), w("Peace-rs-Setup (1).exe", &[])), (Some(1), None, Some(1)));
        assert_eq!((w("peace-rs.exe", &["--setup"]), w("peace-rs.exe", &["--setup", "uninstall"])), (Some(1), Some(2)));
    }

    #[test]
    fn languages_of_windows() {
        for (locale, name) in [("ru-RU", "Russian UTF8"), ("de-AT", "German"), ("zh-CN", "Chinese simplified"), ("zh-TW", "Chinese traditional"), ("sr-Latn-RS", "Serbian"), ("fi-FI", "English"), ("", "English")] {
            assert_eq!(language_of(locale), name);
            assert!(crate::lang::built_in(name));
        }
    }
}

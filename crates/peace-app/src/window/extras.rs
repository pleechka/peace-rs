//! Predefined configurations, shortcuts and the export for Audacity.
use super::*;
use crate::{panel::{Event, Kind}, shortcut::{self, Shortcut}, start::{self, Show}, store::Included};
use peace_core::export::{self, Format};
use windows::Win32::UI::Controls::Dialogs::GetSaveFileNameW;

/// Name and content of every configuration that comes with Peace.
pub(super) const PREDEFINED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/configurations.rs"));

/// Controls of these windows.
pub mod extra_id {
    pub const LIST: u16 = 100;
    pub const DESKTOP: u16 = 110;
    pub const STARTUP: u16 = 111;
    pub const CURRENT: u16 = 112;
    pub const SELECTED: u16 = 113;
    pub const PRESET: u16 = 114;
    pub const START: u16 = 115;
    pub const START_SHOW: u16 = 116;
    pub const START_HIDE: u16 = 117;
    pub const NO_START: u16 = 118;
    pub const CREATE: u16 = 119;
    pub const REMOVE: u16 = 120;
    pub const CLOSE: u16 = 121;
    pub const FILE: u16 = 130;
    pub const FILE_NAME: u16 = 131;
    pub const VERSION: u16 = 132;
    pub const TYPE: u16 = 133;
    pub const COUNT_LABEL: u16 = 134;
    pub const COUNT: u16 = 135;
    pub const EXPORT: u16 = 136;
    pub const HELP: u16 = 137;
}
use extra_id::*;

impl App {
    pub fn open_predefined(&mut self) {
        // The list belongs to the mouse, so it starts anew each time.
        self.close_panel(Kind::Predefined);
        self.open_panel(Kind::Predefined, "", (200, 200), |a, p| {
            let names: Vec<&str> = PREDEFINED.iter().map(|c| c.0).collect();
            p.list(LIST, (0, 0, 200, 200), &names, a.texts.get(280));
        });
    }

    pub(super) fn add_predefined(&mut self, i: usize) {
        self.close_panel(Kind::Predefined);
        let Some((name, data)) = PREDEFINED.get(i) else { return };
        let path = self.state.store.path(name);
        if path.exists() && !self.message_box(&self.texts.with(282, name), MB_YESNO | MB_ICONQUESTION) { return; }
        if !self.state.allowed() { return; }
        if let Err(e) = std::fs::write(&path, data) { return self.tell(&format!("{}: {e}", path.display())); }
        self.state.list_presets();
        self.fill_presets();
        self.notice(&self.texts.with(281, name));
    }

    pub fn open_shortcut(&mut self) {
        self.open_panel(Kind::Shortcut, self.texts.get(2900), (600, 240), |a, p| {
            let t = |n| a.texts.get(n);
            let named = |n| a.texts.with(n, "Peace-rs");
            const M: i32 = 10;
            let mut x = M + 20;
            let mut radio = |id, y, text: &str, tip: &str, on, first| {
                if first { x = M + 20; }
                p.radio(id, x, y, text, tip, on, first);
                x += p.width(text) + 16 + 12;
            };
            for (y, text) in [(M, 2905), (M + 65, 2920), (M + 130, 2930)] { p.group((M, y, 580, 55), &format!(" {} ", t(text))); }
            radio(DESKTOP, M + 25, t(2906), t(2907), true, true);
            radio(STARTUP, M + 25, t(2908), t(2909), false, false);
            radio(CURRENT, M + 90, t(2921), &named(2922), false, true);
            radio(SELECTED, M + 90, t(2923), t(2924), true, false);
            let list = M + 20 + p.width(t(2921)) + p.width(t(2923)) + 2 * 28 - 8;
            let presets: Vec<&str> = a.state.presets.iter().map(|s| s.as_str()).collect();
            let chosen = a.state.presets.iter().position(|n| *n == a.state.selected).unwrap_or(0);
            p.combo(PRESET, list, M + 87, 600 - list - M - 20, &presets, chosen, t(2925));
            radio(START, M + 155, t(2937), t(2938), true, true);
            radio(START_SHOW, M + 155, t(2931), t(2932), false, false);
            radio(START_HIDE, M + 155, t(2933), t(2934), false, false);
            radio(NO_START, M + 155, &named(2935), &named(2936), false, false);
            let y = 240 - M - 25;
            p.button(CREATE, M, y, 88, t(2980), t(2981));
            p.button(REMOVE, 2 * M + 88, y, 88, t(2982), t(2983));
            p.enable(REMOVE, false);
            p.button(CLOSE, 600 - M - 88, y, 88, t(2990), t(2991));
        });
    }

    /// Only one shortcut can start with Windows, and it has to start the program.
    fn shortcut_choice(&self, id: u16) {
        let Some(p) = self.panel(Kind::Shortcut) else { return };
        let check = |ids: &[u16], on: u16| for i in ids { win::send(p.item(*i), BM_SETCHECK, (*i == on) as usize, 0); };
        let startup = p.checked(STARTUP);
        match id {
            DESKTOP => check(&[CURRENT, SELECTED], SELECTED),
            STARTUP => check(&[CURRENT, SELECTED], CURRENT),
            _ => {}
        }
        let selected = p.checked(SELECTED);
        if id == DESKTOP || id == STARTUP || id == CURRENT { check(&[START, START_SHOW, START_HIDE, NO_START], if startup { START_HIDE } else { START }); }
        p.enable(REMOVE, startup);
        p.enable(PRESET, selected);
        win::show(p.item(NO_START), selected && !startup);
        if startup && p.checked(NO_START) { check(&[START, START_SHOW, START_HIDE, NO_START], START_HIDE); }
    }

    pub(super) fn shortcut_folder(&self, startup: bool) -> Option<PathBuf> {
        // Tests must not fill the desktop.
        if self.answers.is_some() { return Some(self.state.store.dir.clone()); }
        shortcut::folder(startup)
    }

    fn create_shortcut(&mut self) {
        let Some(p) = self.panel(Kind::Shortcut) else { return };
        let startup = p.checked(STARTUP);
        let preset = if p.checked(SELECTED) { self.state.presets.get(p.chosen(PRESET)).cloned() } else { None };
        let show = [(START, Show::Stay), (START_SHOW, Show::Reveal), (START_HIDE, Show::Hide)].into_iter().find(|s| p.checked(s.0)).map(|s| s.1);
        let mut arguments = start::arguments(preset.as_deref(), show);
        if !self.state.store.live { arguments += &format!(" --config-dir \"{}\"", self.state.store.dir.display()); }
        let name = start::shortcut_name(preset.as_deref());
        // The startup menu holds one shortcut, whatever it activates.
        let file = if startup { start::shortcut_name(None) } else { name.clone() };
        let Some(folder) = self.shortcut_folder(startup) else { return };
        match (Shortcut { arguments: &arguments, description: &name }).save(&folder.join(format!("{file}.lnk"))) {
            Ok(()) => {
                let place = if startup { self.texts.own("the startup menu", "меню автозагрузки") } else { self.texts.own("the desktop", "рабочем столе") };
                let text = self.texts.own("The shortcut \"$1\" has been created: look for it on $2.", "Ярлык «$1» создан, ищите его на $2.");
                let text = if startup { self.texts.own("\"$1\" now starts with Windows.", "«$1» теперь запускается вместе с Windows.") } else { text };
                self.tell(&text.replace("$1", &name).replace("$2", place));
                self.close_panel(Kind::Shortcut);
            }
            Err(e) => self.tell(&e.message()),
        }
    }

    /// Asks before commands of the user in `config.txt` make room for Peace's.
    pub fn set_up(&mut self) {
        let t = |n| self.texts.get(n);
        let file = self.state.store.dir.join("config.txt").display().to_string();
        let setup = self.state.store.included();
        let question = format!("{}\n\n{}\n\n{}", self.texts.with_all(0, &["config.txt", SHORT]), self.texts.with_all(1, &["config.txt", SHORT]), self.texts.with(2, &file));
        match setup {
            Included::Ready => return,
            Included::NotInstalled => {
                let text = t(12).to_string();
                self.problem = Some(text.clone());
                return self.tell(&text);
            }
            _ if !self.state.allowed() => return,
            Included::Taken => if !self.ask_yes(&question) { return; },
            Included::Free => {}
        }
        match self.state.store.include() {
            Ok(()) => {
                crate::log::write("config.txt now includes peace.txt");
                self.problem = None;
            }
            Err(e) => {
                let text = format!("{file}: {e}");
                self.problem = Some(text.clone());
                self.tell(&text);
            }
        }
    }

    /// The configurations Peace brings along at its first start, or when the setting asks for them.
    pub fn install_configurations(&mut self) {
        const FIRST: [&str; 23] = [
            "Bluetooth Headset 1", "Bluetooth Headset 2", "Bass and High Boost", "Bass and High Boost 2", "Bass Boost", "Bass Boost 2", "Classic", "Dance", "Equalizer 5 Band", "Equalizer Octave 1",
            "Equalizer Octave 2", "Equalizer One Third Octave", "Graphic EQ", "Headphones and Hearing Test", "High Boost", "High Boost 2", "Left on Right channel", "Microphone mono", "Microphone stereo",
            "Rock", "Surround Effect Default", "Vocal", "Voice",
        ];
        let wanted = self.state.settings.number("General", "Install Configurations", -1.0);
        if wanted == 0.0 || !self.state.allowed() { return; }
        if wanted < 0.0 { self.state.remember("General", "Install Configurations", "0"); }
        for (name, data) in PREDEFINED.iter().filter(|p| FIRST.contains(&p.0)) {
            let file = self.state.store.path(name);
            if !file.exists() { let _ = std::fs::write(file, data); }
        }
        self.state.list_presets();
        self.fill_presets();
    }

    pub(super) fn startup_file(&self) -> Option<PathBuf> {
        Some(self.shortcut_folder(true)?.join(format!("{}.lnk", start::shortcut_name(None))))
    }

    /// Starts with Windows, hidden, or no longer.
    pub(super) fn toggle_startup(&mut self) {
        let Some(file) = self.startup_file() else { return };
        if file.exists() { return self.remove_startup(); }
        let mut arguments = start::arguments(None, Some(Show::Hide));
        if !self.state.store.live { arguments += &format!(" --config-dir \"{}\"", self.state.store.dir.display()); }
        let name = start::shortcut_name(None);
        match (Shortcut { arguments: &arguments, description: &name }).save(&file) {
            Ok(()) => self.tell(&self.texts.own("\"$1\" now starts with Windows.", "«$1» теперь запускается вместе с Windows.").replace("$1", &name)),
            Err(e) => self.tell(&e.message()),
        }
    }

    fn remove_startup(&mut self) {
        let Some(file) = self.startup_file() else { return };
        let _ = std::fs::remove_file(&file);
        self.tell(self.texts.own("Peace-rs no longer starts with Windows.", "Peace-rs больше не запускается вместе с Windows."));
    }

    pub fn open_export(&mut self) {
        self.open_panel(Kind::Export, self.texts.get(6200), (600, 180), |a, p| {
            let t = |n| a.texts.get(n);
            let number = |key, default| a.state.settings.number("Export", key, default);
            const M: i32 = 15;
            const X: i32 = 170;
            let w = 600 - X - M - 88 - 10;
            p.label(0, M, M, 0, t(6230));
            p.button(FILE, X, M - 5, 88, t(6234), t(6235));
            p.add(FILE_NAME, win::STATIC, (X + 93, M, w, 20), 0x4100, 0, Font::Normal, &a.state.settings.string("Export", "Audacity File"), t(6231));
            let version = number("Audacity Version", 0.0).clamp(0.0, 1.0) as usize;
            p.label(0, M, M + 31, 0, t(6250));
            p.combo(VERSION, X, M + 27, w, &[t(6252), t(6253)], version, t(6251));
            p.label(0, M, M + 58, 0, t(6260));
            p.combo(TYPE, X, M + 54, w, &[t(6262), t(6263)], number("Audacity Type", 0.0).clamp(0.0, 1.0) as usize, t(6261));
            p.enable(TYPE, version == 0);
            p.label(COUNT_LABEL, M, M + 85, 0, t(6270));
            p.edit(COUNT, X, M + 81, 100, &num::text(number("Frequency Count", 50.0)), t(6271));
            for id in [COUNT_LABEL, COUNT] { win::show(p.item(id), !a.state.speaker().graphic_eq); }
            let y = 180 - M - 25;
            p.button(EXPORT, M, y, 88, t(6290), t(6291));
            p.button(HELP, 2 * M + 88, y, 88, t(6284), t(6285));
            p.button(CLOSE, 600 - M - 88, y, 88, t(6296), t(6297));
        });
    }

    fn save_file_name(&mut self, before: &str) -> Option<String> {
        if let Some(a) = &mut self.answers { return if a.is_empty() { None } else { Some(a.remove(0)) }; }
        let mut file = [0u16; 1024];
        for (to, from) in file[..1000].iter_mut().zip(before.encode_utf16()) { *to = from; }
        let title = HSTRING::from(self.texts.get(6236));
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: self.dialog_start(), lpstrFile: PWSTR(file.as_mut_ptr()), nMaxFile: file.len() as u32, lpstrTitle: PCWSTR(title.as_ptr()),
            lpstrFilter: w!("Audacity (*.txt, *.xml)\0*.txt;*.xml\0*.*\0*.*\0"), Flags: OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR, ..Default::default()
        };
        // SAFETY: the buffers outlive the call.
        let chosen = unsafe { GetSaveFileNameW(&mut o) }.as_bool();
        self.dialog_done();
        let length = file.iter().position(|c| *c == 0).unwrap_or(0);
        chosen.then(|| String::from_utf16_lossy(&file[..length]))
    }

    fn export(&mut self) {
        let Some(p) = self.panel(Kind::Export) else { return };
        let name = p.text(FILE_NAME);
        if name.trim().is_empty() { return self.tell(self.texts.get(6232)); }
        let format = match (p.chosen(VERSION), p.chosen(TYPE)) { (1, _) => Format::Xml, (_, 0) => Format::FilterCurve, _ => Format::GraphicEq };
        let count = (num::parse(&p.text(COUNT)) as usize).clamp(1, 200);
        let mut path = PathBuf::from(&name);
        let extension = if format == Format::Xml { "xml" } else { "txt" };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)) { path = format!("{name}.{extension}").into(); }
        let title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let text = export::audacity(self.state.speaker(), format, count, RATE, &title);
        match std::fs::write(&path, text) {
            Ok(()) => self.tell(&self.texts.with(6292, &path.to_string_lossy())),
            Err(e) => self.tell(&format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn extras_event(&mut self, e: Event) {
        let changed = e.code == CBN_SELCHANGE as u16;
        match (e.kind, e.id) {
            (Kind::Predefined, LIST) if e.code == LBN_SELCHANGE as u16 => {
                let i = self.panel(e.kind).map_or(-1, |p| win::send(p.item(LIST), LB_GETCURSEL, 0, 0));
                if let Ok(i) = usize::try_from(i) { self.add_predefined(i); }
            }
            (Kind::Export, VERSION | TYPE) if changed => {
                let Some(p) = self.panel(e.kind) else { return };
                let (version, kind) = (p.chosen(VERSION), p.chosen(TYPE));
                p.enable(TYPE, version == 0);
                self.state.remember("Export", "Audacity Version", &version.to_string());
                self.state.remember("Export", "Audacity Type", &kind.to_string());
            }
            (Kind::Export, COUNT) if e.code == EN_KILLFOCUS as u16 => {
                let Some(p) = self.panel(e.kind) else { return };
                let count = num::parse(&p.text(COUNT)).round().clamp(1.0, 200.0);
                p.set(COUNT, &num::text(count));
                self.state.remember("Export", "Frequency Count", &num::text(count));
            }
            _ if e.code != 0 => {}
            (Kind::Export, FILE) => {
                let before = self.panel(e.kind).map(|p| p.text(FILE_NAME)).unwrap_or_default();
                let Some(name) = self.save_file_name(&before) else { return };
                if let Some(p) = self.panel(e.kind) { p.set(FILE_NAME, &name); }
                self.state.remember("Export", "Audacity File", &name);
            }
            (Kind::Export, EXPORT) => self.export(),
            (Kind::Export, HELP) => self.help("export.htm"),
            (Kind::Shortcut, DESKTOP..=SELECTED | START..=NO_START) => self.shortcut_choice(e.id),
            (Kind::Shortcut, CREATE) => self.create_shortcut(),
            (Kind::Shortcut, REMOVE) => self.remove_startup(),
            (kind, CLOSE) => self.close_panel(kind),
            _ => {}
        }
    }
}

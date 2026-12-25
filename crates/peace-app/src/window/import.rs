//! The window that takes equalizations, plugins and configurations from files.
use super::*;
use crate::{log, panel::{Event, Kind}};
use peace_core::import::{self, Part};
use std::path::Path;

pub mod import_id {
    /// Equalization, plugins or a configuration.
    pub const WHAT: u16 = 101;
    pub const SELECT: u16 = 104;
    pub const FILE: u16 = 105;
    pub const TYPE: u16 = 106;
    pub const NOTE: u16 = 107;
    /// Two ways for each of the three.
    pub const WAYS: u16 = 110;
    pub const IMPORT: u16 = 120;
    pub const HELP: u16 = 121;
    pub const CANCEL: u16 = 122;
}
use import_id::*;

/// The chosen file and what it says.
pub struct File { path: PathBuf, text: String }

/// Names and hints of the ways.
const WAY_TEXTS: [(u16, u16); 6] = [(3331, 3332), (3333, 3334), (3345, 3346), (3347, 3348), (3360, 3361), (3362, 3363)];
/// Channels and the texts that name them.
const CHANNELS: [(&str, u16); 10] = [("L", 161), ("R", 162), ("C", 163), ("SUB", 164), ("LFE", 164), ("RL", 165), ("RR", 166), ("SL", 167), ("SR", 168), ("RC", 169)];

impl App {
    pub fn open_import(&mut self) {
        self.open_panel(Kind::Import, self.texts.get(3300), (800, 210), |a, p| {
            const M: i32 = 15;
            let t = |n| a.texts.get(n);
            let x0 = [3301, 3306, 3310, 3311, 3330].iter().map(|n| M + p.width(t(*n)) + 5).fold(170, i32::max);
            let button = |text: &str| 88.max(p.width(text) + 8);
            for (y, text) in [(15, 3301), (45, 3306), (70, 3310), (90, 3311), (117, 3330)] { p.label(0, M, y, 0, t(text)); }
            let mut x = x0;
            let own = a.texts.with(3328, SHORT);
            for (i, (text, tip)) in [(t(3302), format!("{}\r\n{}", t(3303), t(3312))), (t(3304), t(3305).into()), (&own, a.texts.with(3329, SHORT))].iter().enumerate() {
                p.radio(WHAT + i as u16, x, 14, text, tip, i == 0, i == 0);
                x += p.width(text) + 16 + 15;
            }
            let w = button(t(3307));
            p.button(SELECT, x0, 40, w, t(3307), t(3308));
            p.label(FILE, x0 + w + 5, 45, 800 - x0 - w - 5 - M, "");
            p.label(TYPE, x0, 70, 800 - x0 - M, "");
            p.label(NOTE, x0, 90, 800 - x0 - M, "");
            for (i, (text, tip)) in WAY_TEXTS.iter().enumerate() {
                p.radio(WAYS + i as u16, x0, 116 + 20 * (i as i32 % 2), t(*text), t(*tip), i % 2 == 0, i % 2 == 0);
                p.show_part(WAYS + i as u16, i < 2);
            }
            let y = 210 - M - 25;
            p.button(IMPORT, M, y, button(t(3380)), t(3380), t(3381));
            p.button(HELP, 2 * M + button(t(3380)), y, button(t(3385)), t(3385), t(3386));
            let w = button(t(3390));
            p.button(CANCEL, 800 - M - w, y, w, t(3390), t(3391));
            p.enable(IMPORT, false);
        });
    }

    fn what_to_import(&self) -> usize { self.panel(Kind::Import).map_or(0, |p| (0..3).find(|i| p.checked(WHAT + i)).unwrap_or(0) as usize) }

    pub(super) fn import_event(&mut self, e: Event) {
        if e.code as u32 != BN_CLICKED { return; }
        match e.id {
            WHAT..SELECT => {
                let what = (e.id - WHAT) as usize;
                if let Some(p) = self.panel(Kind::Import) { for i in 0..6 { p.show_part(WAYS + i, i as usize / 2 == what); } }
                self.examine();
            }
            SELECT => {
                let filter = if self.what_to_import() == 2 { "Peace (*.peace)\0*.peace\0*.*\0*.*\0" } else { "*.txt\0*.txt\0*.*\0*.*\0" };
                let Some(path) = self.choose_a_file(self.texts.get(3309), filter) else { return };
                let text = std::fs::read(&path).map(|b| peace_core::ini::decode(&b)).unwrap_or_default();
                self.importing = Some(File { path, text });
                self.examine();
            }
            IMPORT => self.import(),
            HELP => self.help("import.htm"),
            CANCEL => self.close_panel(Kind::Import),
            _ => {}
        }
    }

    /// Says what is in the file and whether it can be used.
    fn examine(&mut self) {
        let (what, t) = (self.what_to_import(), |n| self.texts.get(n));
        let (Some(p), Some(f)) = (self.panel(Kind::Import), &self.importing) else { return };
        let no = |n| (t(n).to_string(), String::new(), false, true);
        // The kind, a note, whether it can be used and whether for a single speaker.
        let (kind, note, usable, one) = match what {
            0 => {
                let count = |s| import::count(&f.text, s);
                let (devices, channels) = (count("device:"), count("channel:"));
                if devices > 1 {
                    (self.texts.with(3314, &devices.to_string()), self.texts.with(3315, SHORT), false, true)
                } else if let Some((k, version)) = import::kind(&f.text).filter(|_| !import::parts(&f.text).is_empty()) {
                    let note = match k {
                        _ if channels > 0 => self.texts.with(3316, &channels.to_string()),
                        import::Kind::AudacityGraphic => t(3317).into(),
                        import::Kind::RewComma => t(3318).into(),
                        _ => "-".into(),
                    };
                    (self.texts.with(3320 + k as u16, &version), note, true, channels == 0)
                } else { no(3319) }
            }
            1 => match import::plugins(&f.text).len() {
                0 => no(3340),
                n => (self.texts.with(3341, &n.to_string()), self.texts.with(3342, SHORT), true, true),
            },
            _ if !f.text.lines().any(|l| ["[General]", "[Frequencies]", "[Gains]", "[Speakers]"].contains(&l.trim())) => no(3319),
            _ => {
                let whole = |p: Option<&Path>| p.and_then(|p| p.canonicalize().ok());
                let own = whole(f.path.parent()).is_some_and(|a| Some(a) == whole(self.state.store.path("x").parent()));
                (self.texts.with(3328, SHORT), if own { self.texts.with(3364, SHORT) } else { "-".into() }, !own, true)
            }
        };
        p.set(FILE, &f.path.display().to_string());
        p.set(TYPE, &kind);
        p.set(NOTE, &note);
        p.enable(WAYS + 1, one);
        if !one { p.check_on(WAYS, true); p.check_on(WAYS + 1, false); }
        p.enable(IMPORT, usable);
    }

    fn import(&mut self) {
        let what = self.what_to_import();
        let Some(first_way) = self.panel(Kind::Import).map(|p| p.checked(WAYS + 2 * what as u16)) else { return };
        let Some(File { path, text }) = self.importing.take() else { return };
        self.close_panel(Kind::Import);
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        log::write(format_args!("Imported {name}"));
        match what {
            0 => {
                let parts = import::parts(&text);
                let Some(first) = parts.first() else { return };
                if first_way {
                    let named: Vec<(String, Part)> = parts.iter().map(|p| (self.channel_name(&p.targets), p.clone())).collect();
                    self.start_over(&name, &named);
                } else {
                    self.state.equalize(self.state.speaker, first, 1000.0);
                    self.after_import();
                }
            }
            1 => {
                let new = import::plugins(&text).join("\r\n");
                let mut all = self.state.commands();
                let field = &mut all[if first_way { 1 } else { 2 }];
                *field = if field.trim().is_empty() { new } else { format!("{}\r\n{new}", field.trim_end()) };
                self.take_commands(all);
                let text = format!("{}\n\n{}", self.texts.with(3350, SHORT), self.texts.with(3351, SHORT));
                self.tell(&text);
            }
            _ => {
                if !self.state.allowed() { return self.fill_message(); }
                let mut target = name.clone();
                if first_way { for n in 1.. { if !self.state.exists(&target) { break; } target = format!("{name} {n:02}"); } }
                if let Err(e) = std::fs::copy(&path, self.state.store.path(&target)) { return self.after_file(&target, Err(e)); }
                self.state.list_presets();
                self.activate(&target);
            }
        }
    }

    /// What a speaker for these channels is called.
    fn channel_name(&self, targets: &str) -> String {
        if targets == "all" { return self.texts.get(160).into(); }
        let names: Vec<&str> = targets.split_whitespace().filter_map(|w| CHANNELS.iter().find(|c| c.0 == w)).map(|c| self.texts.get(c.1)).collect();
        if names.is_empty() { targets.into() } else { names.join(" ") }
    }

    /// Leaves everything of the current configuration behind.
    pub(super) fn start_over(&mut self, name: &str, speakers: &[(String, Part)]) {
        self.stop_editor();
        self.state.trial = None;
        self.state.start_over(name, speakers);
        self.after_import();
        self.fill_commands(true);
    }

    pub(super) fn after_import(&mut self) {
        self.selected_band = None;
        self.rebuild_and_graph();
        self.save_later();
    }

    pub(super) fn take_commands(&mut self, all: [String; 3]) {
        self.state.trial = None;
        self.state.set_commands(all);
        self.state.edited();
        self.fill_commands(true);
        self.fill();
        self.save_later();
    }
}

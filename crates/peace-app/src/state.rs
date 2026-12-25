//! What the window shows and what its buttons do, without any window code.
use crate::{store::{self, Store, LAST}, writer::Writer};
use std::collections::HashMap;
use peace_core::{apo, automation::{Automation, Set}, edit, import::Part, ini::{self, Ini}, model::{Band, Config, Filter, Speaker, MAX_BANDS}, preset::{self, Limits}};

pub struct State {
    pub store: Store,
    pub settings: Ini,
    pub limits: Limits,
    pub config: Config,
    pub presets: Vec<String>,
    /// The hotkeys of configurations.
    pub keys: HashMap<String, String>,
    pub selected: String,
    pub changed: bool,
    pub speaker: usize,
    /// Number of sliders in the window.
    pub shown: usize,
    pub on: bool,
    pub muted: bool,
    pub copied: Option<Speaker>,
    /// Peace itself is running: nothing is written then.
    pub blocked: bool,
    /// Something was changed since the last write of "Last Configuration".
    pub unsaved: bool,
    /// Commands that are only tried out.
    pub trial: Option<[String; 3]>,
    /// Files with the commands while the Configuration Editor has them.
    pub includes: Option<[&'static str; 2]>,
    writer: Writer,
    pub write_all: bool,
    pub snap: f64,
    /// What is active besides the selected configuration, and what selects one by itself.
    pub auto: Automation,
    pub sets: Vec<(String, Set)>,
    /// The set that was activated last.
    pub set: String,
    /// The commands of all configurations in `auto` that can be active besides the selected one.
    beside: HashMap<String, String>,
}

impl State {
    pub fn new(store: Store, writer: Writer) -> Self {
        let limits = Limits::default();
        let mut state = State {
            settings: store.settings(), config: preset::read("", &limits), blocked: store.original_running(), presets: Vec::new(), keys: HashMap::new(), selected: String::new(),
            changed: false, speaker: 0, shown: 1, on: true, muted: false, copied: None, unsaved: false, trial: None, includes: None, write_all: false, snap: 0.1, auto: Automation::default(), sets: Vec::new(), set: String::new(), beside: HashMap::new(), store, limits, writer,
        };
        state.reload();
        state
    }

    /// Reads everything again, after Peace was used in between.
    pub fn reload(&mut self) {
        self.settings = self.store.settings();
        self.read_settings();
        let ini = &self.settings;
        self.on = ini.number("General", "OnOff", 1.0) != 0.0;
        self.muted = ini.number("General", "Muted", 0.0) != 0.0;
        let selected = ini.string("General", "Selected Configuration");
        self.changed = selected.ends_with('*');
        self.selected = selected.trim_end_matches('*').into();
        self.list_presets();
        self.auto = Automation::read(&self.settings);
        self.auto.retain(|p| self.store.path(p).exists());
        self.config = self.store.load(LAST, &self.limits).unwrap_or_else(|_| preset::read("", &self.limits));
        self.shown = self.config.bands_shown();
        self.speaker = 0;
        self.unsaved = false;
        self.prepare();
    }

    /// Everything that is kept from the settings.
    pub fn read_settings(&mut self) {
        let ini = &self.settings;
        self.write_all = ini.number("General", "Write All", 0.0) == 1.0;
        self.snap = ini.number("Changing Sliders", "dB Snap Value", 0.1).clamp(0.01, 10.0);
        self.limits = Limits::from_settings(ini);
        self.store.find_folder(ini);
    }

    /// Reads the list of configurations again.
    pub fn list_presets(&mut self) {
        self.presets = self.store.presets();
        if self.settings.number("General", "Hide Non-deletables", 0.0) == 1.0 { self.presets.retain(|p| p != "Equalizer Default"); }
        self.keys = self.presets.iter().filter_map(|p| Some((p.clone(), self.store.key(p)?))).collect();
        self.sets = self.store.sets();
        self.prepare();
    }

    // ------------------------------------------------------------ automation

    pub fn automatic(&self) -> bool { self.settings.number("General", "Automation", 1.0) == 1.0 }

    /// Works out what the configurations beside the selected one do. Their files are only read here.
    pub fn prepare(&mut self) {
        let names: Vec<String> = self.auto.always.iter().chain(self.auto.keys.iter().map(|k| &k.0)).cloned().collect();
        self.beside = names.into_iter().filter_map(|name| {
            let c = self.store.load(&name, &self.limits).ok()?;
            let commands = apo::build(&c, &self.device_of(&c), self.write_all);
            Some((name, commands))
        }).collect();
    }

    /// The commands in front of those of the selected configuration.
    fn beside(&self) -> String {
        if !self.automatic() { return String::new(); }
        let once = self.settings.number("General", "Automation Same Configuration", 1.0) == 1.0;
        let always = self.auto.always.iter().filter(|p| !(once && **p == self.selected));
        let keys = self.auto.keys.iter().filter(|k| k.1).map(|k| &k.0);
        always.chain(keys).filter_map(|p| self.beside.get(p)).map(|c| format!("{c}\r\n")).collect()
    }

    /// Whether a configuration has any effect beside the selected one.
    pub fn does_something(&self, preset: &str) -> bool { self.beside.get(preset).is_some_and(|c| !c.trim().is_empty()) }

    /// Stores what is automated and makes it count.
    pub fn store_automation(&mut self) {
        let allowed = self.allowed();
        for (section, lines) in self.auto.sections() {
            self.settings.replace(section, &lines);
            if allowed { self.store.replace(section, &lines); }
        }
        self.prepare();
        self.send();
    }

    pub fn save_set(&mut self, name: &str, set: &Set) -> std::io::Result<()> {
        std::fs::write(self.store.set_path(name), ini::encode(&set.text()))?;
        self.set = name.into();
        self.sets = self.store.sets();
        Ok(())
    }

    /// Changes the names of the configurations in all sets; without a new name they go.
    fn change_sets(&mut self, from: &str, to: Option<&str>) {
        for (name, set) in &mut self.sets {
            let old = set.clone();
            match to {
                Some(to) => for p in set.presets.iter_mut().chain([&mut set.main]).filter(|p| *p == from) { *p = to.into(); },
                None => {
                    set.presets.retain(|p| p != from);
                    if set.main == from { set.main.clear(); }
                }
            }
            if *set != old { let _ = std::fs::write(self.store.set_path(name), ini::encode(&set.text())); }
        }
    }

    /// A configuration was deleted.
    pub fn forget(&mut self, preset: &str) {
        self.change_sets(preset, None);
        self.auto.retain(|p| p != preset);
        self.store_automation();
    }

    pub fn set_key(&mut self, preset: &str, key: Option<&str>) {
        self.store.set_key(preset, key);
        match key { Some(k) => self.keys.insert(preset.into(), k.into()), None => self.keys.remove(preset) };
    }

    pub fn current(&mut self) -> &mut Speaker {
        &mut self.config.speakers[self.speaker]
    }

    pub fn speaker(&self) -> &Speaker {
        &self.config.speakers[self.speaker]
    }

    /// The selected configuration as shown in the title.
    pub fn title(&self) -> String {
        format!("{}{}", self.selected, if self.changed { "*" } else { "" })
    }

    pub fn write_error(&self) -> Option<String> {
        self.writer.status().error
    }

    pub fn write_delay(&self) -> Option<std::time::Duration> {
        self.writer.status().delay
    }

    /// Hands the current state to the writer thread.
    pub fn send(&mut self) {
        if !self.allowed() { return; }
        let device = self.device();
        self.writer.output(if self.muted { apo::build_mute(&device) }
            else if !self.on { apo::build_off(&device) }
            else { self.beside() + &apo::build(&self.output(), &device, self.write_all) });
    }

    /// Equalizer APO does nothing with an empty file.
    pub fn leave_empty(&mut self) {
        if self.allowed() { self.writer.output(String::new()); }
    }

    /// Equalizer APO looks for each word in the device's names and its GUID.
    fn device(&self) -> String { self.device_of(&self.config) }

    fn device_of(&self, c: &Config) -> String {
        if c.device.trim().is_empty() { return String::new(); }
        let number = if self.settings.number("General", "Write Device GUID", 1.0) == 1.0 { c.device_guid.as_str() } else { "" };
        [&c.device.replace(',', ""), number].join(" ").trim().to_string()
    }

    /// The configuration with the commands that count at the moment.
    fn output(&self) -> std::borrow::Cow<'_, Config> {
        if self.trial.is_none() && self.includes.is_none() { return std::borrow::Cow::Borrowed(&self.config); }
        let mut c = self.config.clone();
        if let Some([before, after_device, after]) = self.trial.clone() {
            (c.commands_before, c.commands_after_device, c.commands_after) = (before, after_device, after);
        }
        if let Some([after_device, after]) = self.includes {
            (c.commands_after_device, c.commands_after) = (format!("Include: {after_device}"), format!("Include: {after}"));
        }
        std::borrow::Cow::Owned(c)
    }

    /// The device line and the commands this program makes, to show them.
    pub fn program(&self) -> (String, String) {
        let device = self.device();
        let device = if device.is_empty() { "all" } else { &device };
        (format!("Device: {device}"), apo::program(&self.config, self.write_all))
    }

    /// The user's commands: before the configuration, after the device and after the configuration.
    pub fn commands(&self) -> [String; 3] {
        let c = &self.config;
        [c.commands_before.clone(), c.commands_after_device.clone(), c.commands_after.clone()]
    }

    pub fn set_commands(&mut self, [before, after_device, after]: [String; 3]) {
        let c = &mut self.config;
        (c.commands_before, c.commands_after_device, c.commands_after) = (before, after_device, after);
    }

    pub fn edited(&mut self) {
        self.changed = true;
        self.unsaved = true;
        self.send();
    }

    /// Whether files may be written: not after Peace was started.
    pub fn allowed(&mut self) -> bool {
        self.blocked |= self.store.original_running();
        !self.blocked
    }

    /// Changes a setting here and in Peace's file.
    pub fn remember(&mut self, section: &str, key: &str, value: &str) {
        self.settings.set(section, key, value);
        if self.allowed() { self.store.set_in(section, key, value); }
    }

    /// Remembers the state for the next start.
    pub fn save_current(&mut self) {
        self.unsaved = false;
        if !self.allowed() { return; }
        let mut current = self.config.clone();
        current.hotkey.clear();
        self.writer.file(self.store.path(LAST), ini::encode(&preset::write(&current)));
        self.store.set("Selected Configuration", &self.title());
    }

    /// Checks again whether Peace is running; true when that changed.
    pub fn check_original(&mut self) -> bool {
        let running = self.store.original_running();
        std::mem::replace(&mut self.blocked, running) != running
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        if self.allowed() { self.store.set("OnOff", if on { "1" } else { "0" }); }
        self.send();
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if self.allowed() { self.store.set("Muted", if muted { "1" } else { "0" }); }
        self.send();
    }

    /// Choosing a configuration also switches the equalizer on, as in Peace.
    pub fn activate(&mut self, name: &str) -> std::io::Result<()> {
        self.config = self.store.load(name, &self.limits)?;
        // The key belongs to the file, not to what becomes of these values.
        self.config.hotkey.clear();
        self.selected = name.into();
        self.changed = false;
        self.speaker = 0;
        self.shown = self.config.bands_shown();
        if !self.on { self.set_on(true); }
        if self.muted { self.set_muted(false); }
        self.send();
        self.save_current();
        Ok(())
    }

    pub fn exists(&self, name: &str) -> bool {
        self.presets.iter().any(|p| p.to_lowercase() == name.to_lowercase())
    }

    pub fn save_as(&mut self, name: &str, key: Option<&str>) -> std::io::Result<()> {
        // The list is read back at once, so this small file is written here.
        self.config.hotkey = key.unwrap_or_default().into();
        let text = preset::write(&self.config);
        self.config.hotkey.clear();
        std::fs::write(self.store.path(name), ini::encode(&text))?;
        self.list_presets();
        self.selected = name.into();
        self.changed = false;
        self.save_current();
        Ok(())
    }

    pub fn rename(&mut self, from: &str, to: &str) -> std::io::Result<()> {
        if from != to && self.exists(to) && from.to_lowercase() != to.to_lowercase() { return Err(std::io::ErrorKind::AlreadyExists.into()); }
        std::fs::rename(self.store.path(from), self.store.path(to))?;
        self.change_sets(from, Some(to));
        let before = self.auto.clone();
        self.auto.rename(from, to);
        self.list_presets();
        if self.auto != before { self.store_automation(); }
        if self.selected == from {
            self.selected = to.into();
            self.save_current();
        }
        Ok(())
    }

    /// The sliders of a speaker as somebody else made them. `rest` is what the others become.
    fn take_part(&self, s: &mut Speaker, part: &Part, rest: f64) {
        let limits = self.limits;
        (s.preamp, s.graphic_eq) = (part.preamp.clamp(-limits.preamp, limits.preamp), part.graphic);
        for (i, b) in s.bands.iter_mut().enumerate() {
            *b = part.bands.get(i).copied().unwrap_or(Band { freq: if i < self.shown { rest } else { 0.0 }, gain: 0.0, q: limits.default_q, filter: Filter::Peak, disabled: false });
            (b.freq, b.gain, b.q) = (b.freq.min(limits.max_freq), b.gain.clamp(-limits.gain, limits.gain), edit::quality(b.filter, b.q));
        }
    }

    /// Room for more sliders; all speakers get them.
    fn show_at_least(&mut self, count: usize) {
        self.shown = self.shown.max(count.min(MAX_BANDS));
        let (shown, q) = (self.shown, self.limits.default_q);
        for b in self.config.speakers.iter_mut().flat_map(|s| &mut s.bands[..shown]) { if b.freq == 0.0 { (b.freq, b.q) = (1000.0, q); } }
    }

    /// Puts an equalization in place of the one of a speaker. `rest` is the frequency of the other sliders.
    pub fn equalize(&mut self, speaker: usize, part: &Part, rest: f64) {
        self.show_at_least(part.bands.len());
        let mut s = self.config.speakers[speaker].clone();
        self.take_part(&mut s, part, rest);
        self.config.speakers[speaker] = s;
        self.speaker = speaker;
        self.edited();
    }

    /// The same for a new speaker before all others, which plays on all channels like the first one.
    pub fn equalize_new(&mut self, name: &str, part: &Part) {
        let first = Speaker { name: name.into(), targets: "all".into(), delay: 0.0, delay_in_samples: false, off: false, ..self.config.speakers[0].clone() };
        self.config.speakers.insert(0, first);
        self.equalize(0, part, 0.0);
    }

    /// Starts over with these speakers and their names; everything else is as if nothing had been set.
    pub fn start_over(&mut self, name: &str, speakers: &[(String, Part)]) {
        let empty = self.defaults();
        let all = speakers.iter().map(|(name, part)| {
            let mut s = Speaker { name: name.clone(), targets: part.targets.clone(), ..empty.speakers[0].clone() };
            self.take_part(&mut s, part, 0.0);
            s
        }).collect();
        self.config = Config { speakers: all, ..empty };
        self.shown = self.config.bands_shown();
        (self.selected, self.speaker) = (name.into(), 0);
        self.edited();
    }

    pub fn set_preamp(&mut self, db: f64, snap: bool) {
        let v = if snap { edit::snap(db, self.snap) } else { db }.clamp(-self.limits.preamp, self.limits.preamp);
        if v != self.speaker().preamp {
            self.current().preamp = v;
            self.edited();
        }
    }

    /// The first speaker stands for all of them. True when the value changed.
    pub fn set_main_preamp(&mut self, db: f64) -> bool {
        let v = edit::snap(db, self.snap).clamp(-self.limits.preamp, self.limits.preamp);
        if v == self.config.speakers[0].preamp { return false; }
        self.config.speakers[0].preamp = v;
        self.edited();
        true
    }

    pub fn set_gain(&mut self, band: usize, db: f64, snap: bool) {
        let v = if snap { edit::snap(db, self.snap) } else { db }.clamp(-self.limits.gain, self.limits.gain);
        if v != self.speaker().bands[band].gain {
            self.current().bands[band].gain = v;
            self.edited();
        }
    }

    /// Whether a slider's gain has any effect.
    pub fn has_gain(&self, band: usize) -> bool {
        let s = self.speaker();
        !s.bands[band].disabled && (s.graphic_eq || s.bands[band].filter.spec().1)
    }

    /// An untouched configuration.
    pub fn defaults(&self) -> Config {
        preset::read("", &self.limits)
    }

    pub fn has_effects(&self) -> bool { self.effects_in(&self.config) }

    pub fn effects_in(&self, c: &Config) -> bool {
        let empty = self.defaults();
        c.effects != empty.effects || c.surround.on != 0.0 || c.upmix.on != 0.0 || c.midside.mid[1] != c.midside.side[1]
    }

    pub fn has_commands(&self) -> bool { Self::commands_in(&self.config) }

    pub fn commands_in(c: &Config) -> bool {
        [&c.commands_before, &c.commands_after_device, &c.commands_after].iter().any(|s| !s.is_empty())
    }

    pub fn can_save(name: &str) -> bool {
        store::valid_name(name)
    }
}

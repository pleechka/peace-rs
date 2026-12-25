//! What the hotkeys do, and the windows that attach one to a configuration.
use super::*;
use crate::{hotkey::{combine, KEYS}, panel::{Event, Kind, Panel}, sound};

pub mod key_id {
    pub const KEY: u16 = 100;
    pub const SAVE: u16 = 101;
    pub const NAME: u16 = 102;
    pub const NUMBER: u16 = 103;
    pub const NOTES: u16 = 104;
    pub const PAGE: u16 = 105;
    pub const FRAME: u16 = 106;
    pub const ICONS: u16 = 110;
}
use key_id::*;

const ICON_STEP: i32 = 37;
const ICON_Y: i32 = 319;

impl App {
    /// The modifiers in front of the keys of configurations.
    pub(super) fn modifiers(&self) -> String { self.state.settings.get("General", "Hotkey Combination").unwrap_or("^!").to_string() }

    pub(super) fn modifiers_name(&self) -> String {
        let m = self.modifiers();
        [('+', 910), ('^', 912), ('!', 914)].into_iter().filter(|k| m.contains(k.0)).map(|k| self.texts.get(k.1)).collect::<Vec<_>>().join(" ")
    }

    /// Tells Windows which keys are wanted.
    pub(super) fn set_keys(&mut self) {
        let ini = &self.state.settings;
        let key = |name: &str| ini.get("General", name).filter(|k| !k.is_empty()).map(str::to_string);
        let step = |name, default| ini.number("General", name, default);
        let mut keys = Vec::new();
        let mut add = |key: Option<String>, action| if let Some(k) = key { keys.push((k, action)); };
        add(key("Show/Hide Hotkey").filter(|_| self.tray_active()), Action::ShowHide);
        add(key("On/Off Hotkey"), Action::OnOff);
        add(key("Mute Hotkey"), Action::Mute);
        let preamp = step("Pre Amplifying Hotkey Step", 1.0);
        let balance = step("Balance Hotkey Step", 0.1);
        add(key("Pre Amplifying Up Hotkey"), Action::Preamp(preamp));
        add(key("Pre Amplifying Down Hotkey"), Action::Preamp(-preamp));
        add(key("Balance Right Hotkey"), Action::Balance(balance));
        add(key("Balance Left Hotkey"), Action::Balance(-balance));
        let (up, down) = (key("Sliders Keys Combi").unwrap_or("^!".into()), key("Sliders Keys Combi Down").unwrap_or("+^!".into()));
        let slider = step("Sliders Keys Step", 1.0);
        for i in 0..MAX_BANDS {
            let Some(k) = ini.get("Sliders Keys", &format!("Key Slider {i}")).filter(|k| !k.is_empty()) else { continue };
            add(Some(combine(&up, k)), Action::Slider(i, slider));
            add(Some(combine(&down, k)), Action::Slider(i, -slider));
        }
        add(key("Sliders Keys Reset HotKey").map(|k| combine(&up, &k)), Action::Zero);
        let modifiers = self.modifiers();
        for name in &self.state.presets {
            if let Some(k) = self.state.keys.get(name) { add(Some(combine(&modifiers, k)), Action::Preset(name.clone())); }
        }
        for (name, set) in &self.state.sets {
            if !set.key.is_empty() { add(Some(combine(&modifiers, &set.key)), Action::Set(name.clone())); }
        }
        self.hotkeys.set(self.hwnd, keys);
    }

    pub(super) fn hotkey(&mut self, number: usize) {
        if let Some(action) = self.hotkeys.action(number) { self.act(action); }
    }

    /// Plays one of the sounds from the settings. `name` is the start of their keys.
    fn beep(&self, name: &str, switch: &str, volume: &str, wait_for_last: bool, silence: bool) {
        if self.answers.is_some() { return; }
        let ini = &self.state.settings;
        let default = if name == "Beep Off" { 1.0 } else { 0.0 };
        if ini.number("General", switch, 0.0) > 0.0 {
            sound::play(ini.number("General", &format!("{name} Beep"), default) as i32, &ini.string("General", &format!("{name} File")), ini.number("General", volume, 50.0), wait_for_last, silence);
        }
    }

    pub fn act(&mut self, action: Action) {
        self.finish_edit();
        match action {
            Action::Preset(name) if self.state.auto.key(&name).is_some() => {
                if !self.state.automatic() { return; }
                let Some(on) = self.switch_beside(&name, None) else { return };
                self.automation_sound(if on { 0 } else { 1 });
            }
            Action::Set(name) => { self.activate_set(&name); }
            Action::Preset(name) => {
                if name == self.state.selected && !self.state.changed || !self.state.presets.contains(&name) { return; }
                self.activate(&name);
                self.tray_note(&name);
                self.beep("Beep on Hotkey Switch", "Beep on Hotkey Switch", "Beep on Hotkey Switch Volume", false, true);
            }
            Action::Mute => self.click(if self.state.muted { id::SPEAKER_OFF } else { id::SPEAKER_ON }),
            Action::OnOff => {
                self.click(if self.state.on { id::SWITCH_ON } else { id::SWITCH_OFF });
                self.beep(if self.state.on { "Beep On" } else { "Beep Off" }, "Beep On/Off", "Beep On/Off Volume", false, true);
            }
            Action::ShowHide => self.toggle(),
            Action::Preamp(step) => {
                let v = self.state.config.speakers[0].preamp + step;
                if self.state.set_main_preamp(v) { self.preamp_changed(1); }
                if self.state.settings.number("General", "Show Pre Amplifying Slider", 0.0) == 1.0 { self.show_preamp(); }
            }
            Action::Balance(step) => {
                let b = &mut self.state.config.effects.stereo_balance;
                *b = ((*b + step / 2.0) * 1000.0).round() / 1000.0;
                *b = b.clamp(-0.5, 0.5);
                self.effect_changed();
                if self.state.settings.number("General", "Show Balance Window", 1.0) == 1.0 { self.show_balance(); }
            }
            Action::Slider(i, step) => {
                self.key_slider = Some(i);
                if i >= self.state.shown || !self.state.has_gain(i) { return; }
                self.state.set_gain(i, self.state.speaker().bands[i].gain + step, false);
                self.after_band(i);
            }
            Action::Zero => if let Some(i) = self.key_slider.filter(|i| *i < self.state.shown && self.state.has_gain(*i)) {
                self.state.set_gain(i, 0.0, false);
                self.after_band(i);
            },
        }
    }

    /// The pre amplifying of all speakers was changed by a key (1) or a slider (2).
    pub(super) fn preamp_changed(&mut self, by: u8) {
        self.fill_speaker();
        self.changed();
        self.preamp_beep(by);
    }

    /// Sliders only make a noise if the setting says so.
    pub(super) fn preamp_beep(&self, by: u8) {
        if self.state.settings.number("General", "Beep Pre Amp", 0.0) >= by as f64 { self.beep("Beep Pre Amp", "Beep Pre Amp", "Beep Pre Amp Volume", true, false); }
    }

    // ------------------------------------------------------------ hotkey of a configuration

    /// How a configuration is listed: its hotkey comes behind the name.
    pub(super) fn preset_line(&self, name: &str) -> String {
        match self.state.keys.get(name) { Some(k) => format!("{name} <{k}>"), None => name.into() }
    }

    pub(super) fn key_list(&self, p: &Panel, x: i32, y: i32, w: i32, key: Option<&String>, tip: &str) {
        let lines: Vec<&str> = [self.texts.get(1245)].into_iter().chain(KEYS.iter().map(|k| k.1)).collect();
        let chosen = key.and_then(|k| KEYS.iter().position(|(stored, _)| stored == k)).map_or(0, |i| i + 1);
        p.combo(KEY, x, y, w, &lines, chosen, tip);
    }

    pub(super) fn chosen_key(p: &Panel) -> Option<&'static str> {
        Some(KEYS.get(p.chosen(KEY).checked_sub(1)?)?.0)
    }

    pub(super) fn open_hotkey(&mut self) {
        let name = self.state.selected.clone();
        if !self.state.presets.contains(&name) { return self.tell(self.texts.own("Choose a configuration first.", "Сначала выберите конфигурацию.")); }
        self.close_panel(Kind::Hotkey);
        self.open_panel(Kind::Hotkey, &self.texts.with(232, &name), (520, 140), |a, p| {
            let t = |n| a.texts.get(n);
            const M: i32 = 15;
            p.label(0, M, M, 0, &a.texts.with(233, &a.modifiers_name()));
            p.label(0, M, M + 35, 0, t(234));
            a.key_list(p, M + 50.max(p.width(t(234))), M + 31, 150, a.state.keys.get(&name), "");
            p.button(SAVE, M, 140 - M - 25, 88, t(235), t(236));
            p.button(2, 520 - M - 88, 140 - M - 25, 88, t(237), "");
        });
        self.key_preset = name;
    }

    fn save_hotkey(&mut self) {
        let Some(key) = self.panel(Kind::Hotkey).map(Self::chosen_key) else { return };
        self.close_panel(Kind::Hotkey);
        if !self.state.allowed() { return self.fill_message(); }
        let name = std::mem::take(&mut self.key_preset);
        self.state.set_key(&name, key);
        self.fill_presets();
        self.warn_refused(&name);
    }

    /// Says so when another program has the hotkey already.
    fn warn_refused(&mut self, name: &str) {
        let Some(key) = self.state.keys.get(name).map(|k| combine(&self.modifiers(), k)) else { return };
        if self.hotkeys.refused.contains(&key) {
            self.tell(self.texts.own("Another program uses this hotkey already, so it will not work here.", "Эту клавишу уже использует другая программа, поэтому здесь она работать не будет."));
        }
    }

    // ------------------------------------------------------------ saving

    pub(super) fn open_save(&mut self) {
        self.close_panel(Kind::Save);
        self.open_panel(Kind::Save, self.texts.get(222), (530, 400), |a, p| {
            let t = |n| a.texts.get(n);
            const M: i32 = 15;
            let x = 23 + [210, 234, 218, 208].map(|n| p.width(t(n))).into_iter().max().unwrap_or(0).max(117);
            let c = &a.state.config;
            p.label(0, M, M, 0, t(210));
            p.edit(NAME, x, 12, 515 - x, &a.state.selected, t(211));
            p.label(0, M, 42, 0, t(234));
            a.key_list(p, x, 38, 100, a.state.keys.get(&a.state.selected), &a.texts.with(233, &a.modifiers_name()));
            p.label(0, M, 69, 0, t(218));
            p.edit(NUMBER, x, 65, 100, &c.id, t(219));
            p.label(0, M, 96, 0, t(213));
            p.lines(NOTES, (M, 116, 500, 135), false, "");
            p.set(NOTES, &c.description.replace('|', "\r\n"));
            p.label(0, M, 258, 0, t(208));
            p.edit(PAGE, x, 255, 515 - x, &c.web_page, t(209));
            p.label(0, M, 292, 0, t(212));
            p.add(FRAME, win::STATIC, (0, 0, 32, 32), 0x12, 0, Font::Normal, "", "");
            for (i, name) in tray::COLORS.iter().enumerate() { p.icon(ICONS + i as u16, (M + i as i32 * ICON_STEP, ICON_Y), Icon::new(name, 24)); }
            p.button(SAVE, M, 360, 88, t(214), t(215));
            p.button(2, 530 - M - 88, 360, 88, t(216), t(217));
        });
        let icon = self.state.config.icon as i32;
        self.choose_icon(if (0..tray::COLORS.len() as i32).contains(&icon) { icon } else { 0 });
    }

    fn choose_icon(&mut self, i: i32) {
        self.save_icon = i;
        let Some(p) = self.panel(Kind::Save) else { return };
        p.place(FRAME, (15 + i * ICON_STEP - 4, ICON_Y - 4, 32, 32));
    }

    fn save_all(&mut self) {
        let Some(p) = self.panel(Kind::Save) else { return };
        let name = p.text(NAME).trim().trim_start_matches('+').to_string();
        let (key, number, notes, page) = (Self::chosen_key(p), p.text(NUMBER), p.text(NOTES), p.text(PAGE));
        let icon = self.save_icon as f64;
        let c = &mut self.state.config;
        (c.id, c.description, c.web_page, c.icon) = (number.trim().into(), notes.trim_end().replace("\r\n", "|"), page.trim().into(), icon);
        if self.save_as(&name, key) {
            self.close_panel(Kind::Save);
            self.warn_refused(&name);
        }
        self.fill_icon();
    }

    pub(super) fn key_event(&mut self, e: Event) {
        match (e.kind, e.id, e.code) {
            (Kind::Hotkey, SAVE, 0) => self.save_hotkey(),
            (Kind::Save, SAVE, 0) => self.save_all(),
            (Kind::Save, i, 0) if i >= ICONS => self.choose_icon((i - ICONS) as i32),
            _ => {}
        }
    }
}

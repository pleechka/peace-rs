//! Configurations that are active beside the chosen one, sets of them, and what chooses a configuration by itself.
use super::*;
use crate::{layout::Font, panel::{Event, Kind, Panel}, process, sound};
use peace_core::automation::{Device, Program, Set};
use super::settings::SOUND_NAMES;

pub mod automation_id {
    pub const ON: u16 = 101;
    pub const OFF: u16 = 102;
    pub const HELP: u16 = 103;
    pub const FRAME: u16 = 150;

    pub const FOR_ALWAYS: u16 = 1001;
    pub const ALWAYS: u16 = 1002;
    pub const ADD_ALWAYS: u16 = 1003;
    pub const ONCE: u16 = 1004;
    pub const SETS: u16 = 1005;
    pub const SAVE_SET: u16 = 1006;
    pub const DELETE_SET: u16 = 1007;

    pub const FOR_KEYS: u16 = 2001;
    pub const KEYS_OFF: u16 = 2002;
    pub const ADD_OFF: u16 = 2003;
    pub const KEYS_ON: u16 = 2004;
    pub const ADD_ON: u16 = 2005;

    pub const FOR_PROGRAM: u16 = 3001;
    pub const PROGRAMS: u16 = 3002;
    pub const SHOW_NUMBERS: u16 = 3003;
    pub const SHOW_ALL: u16 = 3004;
    pub const PROGRAM_RULES: u16 = 3005;
    pub const ADD_PROGRAM: u16 = 3006;

    pub const FOR_DEVICE: u16 = 4001;
    pub const DEVICES: u16 = 4002;
    pub const SHOW_GUID: u16 = 4003;
    pub const REFRESH: u16 = 4004;
    pub const DEVICE_RULES: u16 = 4005;
    pub const ADD_DEVICE: u16 = 4006;

    pub const WARN: u16 = 5001;
    pub const CONFIRM: u16 = 5002;
    pub const SIMPLE: u16 = 5003;
    pub const VOLUME: u16 = 5004;
    /// The switch of a group of sounds, its lists and their labels.
    pub const SOUNDS: u16 = 5010;

    /// The window that saves a set. Its hotkey has the number of the other windows for saving.
    pub const NAME: u16 = 201;
    pub const NUMBER: u16 = 202;
    pub const WITH_MAIN: u16 = 203;
    pub const SAVE: u16 = 204;

    pub const UNDERSTOOD: u16 = 211;
}
use automation_id::*;

const G: &str = "General";
const M: i32 = 15;
const WIDTH: i32 = 900;
const HEIGHT: i32 = 550;
/// Where the lists end.
const BOTTOM: i32 = HEIGHT - 60;
/// The lists on the left are as wide as in Peace, those on the right get wider with the window.
const LEFT_W: i32 = 290;
const RIGHT: i32 = 450;
/// How often programs are looked for, and how often the list of them is renewed.
const EVERY: u32 = 700;
const RENEW: u32 = 2500;

/// The switches of the window: number, setting and what counts without it.
const CHECKS: [(u16, &str, bool); 7] = [
    (ONCE, "Automation Same Configuration", true), (SHOW_NUMBERS, "Automation Show Process ID", false), (SHOW_ALL, "Automation Show All Processes", false), (SHOW_GUID, "Automation Show Device IDs", false),
    (WARN, HIDE_MESSAGE, true), (CONFIRM, "Automation Delete Warning", false), (SIMPLE, "Automation Simple Mode", false),
];
const HIDE_MESSAGE: &str = "Automation Hide Message";
const SOUND_VOLUME: &str = "Automation Sound Configuration Volume";

/// A sound: the setting that switches it on, that switch without a setting, its number, the number without a setting, and the user's own file.
type Sound = (&'static str, f64, &'static str, f64, &'static str);
const SOUND_LIST: [Sound; 4] = [
    ("Automation Sound Hotkey Configuration", 1.0, "Automation Sound Hotkey Sound On", 0.0, "Automation Sound Hotkey On File"),
    ("Automation Sound Hotkey Configuration", 1.0, "Automation Sound Hotkey Sound Off", 1.0, "Automation Sound Hotkey Off File"),
    ("Automation Sound Program Configuration", 0.0, "Automation Sound Program Sound", 0.0, "Automation Sound Program File"),
    ("Automation Sound Device Configuration", 0.0, "Automation Sound Device Sound", 0.0, "Automation Sound Device File"),
];
/// The lists of the sounds in the same order.
const SOUND_LISTS: [u16; 4] = [SOUNDS + 1, SOUNDS + 2, SOUNDS + 11, SOUNDS + 21];

/// What is remembered while the program runs.
#[derive(Default)]
pub struct Watching {
    /// Rules whose program runs: its number and the configuration to go back to.
    running: HashMap<Program, (u32, String)>,
    /// All programs of the last look.
    seen: Vec<u32>,
    /// The devices for playing and recording Windows used last.
    defaults: Option<[String; 2]>,
    /// What the lists in the window show.
    programs: Vec<(u32, String)>,
    devices: Vec<audio::Device>,
    /// The configurations differ from the chosen set.
    changed: bool,
    tab: u16,
}

impl App {
    // ------------------------------------------------------------ what is active

    /// The picture and the list of the main window.
    fn show_automation_state(&mut self) {
        self.fill_automation_button();
        self.fill_presets();
        self.watch_programs();
    }

    pub(super) fn automation_picture(&self) -> &'static str {
        if !self.state.automatic() { "robotoff" } else if self.state.auto.is_empty() { "roboton" } else { "robotworking" }
    }

    pub(super) fn automation_text(&self) -> &'static str {
        self.texts.get(match self.automation_picture() { "robotoff" => 352, "roboton" => 353, _ => 354 })
    }

    fn fill_automation_button(&self) {
        self.renew_picture(id::AUTOMATION);
        if self.spoken { self.set(id::AUTOMATION, self.automation_text()); }
    }

    pub fn set_automatic(&mut self, on: bool) {
        self.state.remember(G, "Automation", if on { "1" } else { "0" });
        crate::log::write(if on { "Automation on" } else { "Automation off" });
        self.state.send();
        self.fill_automation_button();
        self.watch_programs();
        if let Some(p) = self.panel(Kind::Automation) { p.show_part(ON, on); p.show_part(OFF, !on); }
    }

    /// After another choice of what is automated.
    fn automation_changed(&mut self) {
        self.state.store_automation();
        self.show_automation_state();
        self.fill_rules();
    }

    /// Configurations were saved, renamed or deleted.
    pub(super) fn presets_changed(&mut self) {
        self.show_automation_state();
        self.fill_automation_presets();
        self.fill_rules();
    }

    /// Switches a configuration beside the chosen one; without a wish to the other state. Nothing if it is not one of those.
    pub fn switch_beside(&mut self, name: &str, to: Option<bool>) -> Option<bool> {
        let on = self.state.auto.key(name)?;
        *on = to.unwrap_or(!*on);
        let on = *on;
        self.state.store_automation();
        self.fill_rules();
        crate::log::write(format_args!("Configuration {name} {}", if on { "on" } else { "off" }));
        self.tray_note(&format!("{name} {}", self.texts.get(if on { 5137 } else { 5143 })));
        Some(on)
    }

    pub(super) fn automation_sound(&self, i: usize) {
        if self.answers.is_some() || self.quiet { return; }
        let ini = &self.state.settings;
        let (switch, on, number, default, file) = SOUND_LIST[i];
        if ini.number(G, switch, on) == 1.0 { sound::play(ini.number(G, number, default) as i32, &ini.string(G, file), ini.number(G, SOUND_VOLUME, 50.0), false, true); }
    }

    /// The configurations of a set replace the ones that are always active.
    pub fn activate_set(&mut self, name: &str) -> bool {
        let Some(set) = self.state.sets.iter().find(|s| s.0 == name && self.state.store.set_path(name).exists()).map(|s| s.1.clone()) else { return false };
        self.state.auto.always = set.presets.into_iter().filter(|p| self.state.presets.contains(p)).collect();
        self.state.set = name.into();
        self.automation.changed = false;
        self.automation_changed();
        if self.state.presets.contains(&set.main) { self.activate(&set.main); }
        crate::log::write(format_args!("Set of configurations {name}"));
        self.tray_note(&self.texts.with(2067, name));
        true
    }

    // ------------------------------------------------------------ rules

    /// Looks for programs only while there is a reason to.
    pub(super) fn watch_programs(&self) {
        let open = self.panel(Kind::Automation).is_some();
        let wanted = self.state.automatic() && !self.state.auto.programs.is_empty() && (!self.easy || self.setting("Automation Simple Mode", 0.0));
        // SAFETY: a timer of this window.
        unsafe {
            if open || wanted { SetTimer(Some(self.hwnd), AUTOMATION_TIMER, if open { RENEW } else { EVERY }, None); } else { let _ = KillTimer(Some(self.hwnd), AUTOMATION_TIMER); }
        }
    }

    pub(super) fn automation_step(&mut self) {
        // While the user makes rules, none of them does anything.
        if self.panel(Kind::Automation).is_some() { return self.fill_programs(false); }
        let mut now = process::numbers();
        now.sort_unstable();
        if now == self.automation.seen { return; }
        self.automation.seen = now;
        let running = process::all();
        while self.follow_programs(&running) {}
    }

    /// Follows the first program that was started or ended. False when there was none.
    pub fn follow_programs(&mut self, running: &[(u32, String)]) -> bool {
        if !self.state.allowed() { return false; }
        let rules = self.state.auto.programs.clone();
        self.automation.running.retain(|r, _| rules.contains(r));
        for rule in rules {
            let found = |wanted: Option<u32>| running.iter().find(|p| wanted.is_none_or(|n| p.0 == n) && p.1.eq_ignore_ascii_case(&rule.program)).map(|p| p.0);
            match self.automation.running.get_mut(&rule) {
                None => if let Some(number) = found(None) {
                    // There is nothing to go back to if the configuration was chosen already.
                    let before = if self.state.selected == rule.preset { String::new() } else { self.state.selected.clone() };
                    self.automation.running.insert(rule.clone(), (number, before.clone()));
                    if !before.is_empty() || self.state.selected.is_empty() {
                        self.activate_by_rule(&rule.preset, 2);
                        return true;
                    }
                },
                Some((number, before)) => if found(Some(*number)).is_none() {
                    // Another window of it may still be there.
                    if let Some(other) = found(None) { *number = other; continue; }
                    let before = std::mem::take(before);
                    self.automation.running.remove(&rule);
                    if self.state.presets.contains(&before) {
                        self.activate_by_rule(&before, 2);
                        return true;
                    }
                },
            }
        }
        false
    }

    fn activate_by_rule(&mut self, preset: &str, sound: usize) {
        self.finish_edit();
        self.activate(preset);
        self.automation_sound(sound);
        self.tray_note(&format!("{}: {preset}", self.texts.get(355)));
    }

    /// The list of devices is new, so another one may be the default.
    pub fn follow_devices(&mut self) {
        let devices = self.audio.devices.lock().unwrap().clone();
        self.complete_devices(&devices);
        let now = [false, true].map(|input| devices.iter().find(|d| d.default && d.input == input).map_or(String::new(), |d| d.guid.clone()));
        let before = self.automation.defaults.replace(now.clone());
        self.fill_automation_devices();
        // At the start everything stays as it was.
        let Some(before) = before else { return };
        if !self.state.automatic() || !self.state.allowed() { return; }
        for (now, _) in now.iter().zip(&before).filter(|(now, before)| now != before && !now.is_empty()) {
            let Some(rule) = self.state.auto.devices.iter().find(|r| r.guid.eq_ignore_ascii_case(now)).cloned() else { continue };
            if self.state.selected != rule.preset || self.state.changed { self.activate_by_rule(&rule.preset, 3); }
        }
    }

    /// Old rules only know the name of their device, and names change.
    fn complete_devices(&mut self, devices: &[audio::Device]) {
        let before = self.state.auto.devices.clone();
        for rule in &mut self.state.auto.devices {
            let known = if rule.guid.is_empty() { devices.iter().find(|d| d.name == rule.name) } else { devices.iter().find(|d| d.guid.eq_ignore_ascii_case(&rule.guid)) };
            if let Some(d) = known { (rule.name, rule.guid) = (d.name.clone(), d.guid.clone()); }
        }
        if self.state.auto.devices != before { self.automation_changed(); }
    }

    // ------------------------------------------------------------ the window

    pub(super) fn open_automation(&mut self) {
        if self.setting(HIDE_MESSAGE, 1.0) { return self.show_automation(); }
        self.close_panel(Kind::AboutGain);
        self.open_panel(Kind::AboutGain, self.texts.get(360), (520, 120), |a, p| {
            let t = |n| a.texts.get(n);
            let button = p.width(t(366)).max(80) + 8;
            let width = (M + p.width(t(365)) + 16 + 20 + button + M).max(520);
            let lines = p.width(t(361)) * 21 / 20 / (width - 2 * M) + 1;
            let y = M + lines * 14 + 20;
            p.wrapped(0, (M, M, width - 2 * M, lines * 14), t(361));
            p.check(UNDERSTOOD, M, y + 4, t(365), "", false);
            p.button(2, width - M - button, y, button, t(366), "");
            p.size((width, y + 25 + M));
        });
    }

    /// The message about loud configurations was read.
    pub(super) fn gain_understood(&mut self) {
        if self.panel(Kind::AboutGain).is_some_and(|p| p.checked(UNDERSTOOD)) { self.state.remember(G, HIDE_MESSAGE, "1"); }
        self.close_panel(Kind::AboutGain);
        self.show_automation();
    }

    pub fn show_automation(&mut self) {
        let new = self.panel(Kind::Automation).is_none();
        self.open_panel(Kind::Automation, self.texts.get(5000), (WIDTH, HEIGHT), |a, p| a.build_automation(p));
        if !new { return; }
        self.fill_automation_presets();
        self.fill_rules();
        self.fill_programs(true);
        self.fill_automation_devices();
        self.show_automation_tab(1);
        self.watch_programs();
    }

    pub(super) fn automation_closed(&mut self) {
        // The rules begin again with what runs now.
        self.automation.seen.clear();
        self.automation.programs.clear();
        self.close_panel(Kind::Set);
    }

    fn build_automation(&self, p: &Panel) {
        let t = |n| self.texts.get(n);
        let button = |n| p.width(t(n)).max(80) + 8;
        let check = |n| p.width(t(n)) + 16;
        let tabs = [(5010, 5011), (5012, 5013), (5015, 5016), (5020, 5021), (5400, 5401)].map(|(text, tip)| (t(text), t(tip).to_string()));
        let sounds = SOUND_NAMES.map(|n| p.width(t(n)) + 30).max().unwrap_or(0).max(180);
        let first = M + 40 + p.width(t(5515)) + 5;
        let second = (M + 450).max(first + sounds + 20);
        let width = [
            WIDTH, tabs::end(p, 5, &tabs) + 10 + 75 + M, 5 + p.width(t(5001)).max(p.width(t(5002))) + 10 + button(5005) + 10 + button(5007) + 10, RIGHT + check(5120) + 20,
            second + p.width(t(5519)) + 5 + sounds + M, M + check(5530).max(check(5540)) + 5 + sounds + M, RIGHT + [5110, 5122, 5135, 5141, 5190, 5250].map(|n| p.width(t(n))).into_iter().max().unwrap_or(0) + M,
        ].into_iter().max().unwrap_or(WIDTH);
        p.size((width, HEIGHT));
        let wide = width - RIGHT - 20;
        p.label(0, 5, HEIGHT - 40, 0, t(5001));
        p.label(0, 5, HEIGHT - 20, 0, t(5002));
        p.button(2, width - 10 - button(5007), HEIGHT - 30, button(5007), t(5007), t(5008));
        p.button(HELP, width - 20 - button(5007) - button(5005), HEIGHT - 30, button(5005), t(5005), t(5006));
        tabs::build(p, (5, M), width - 7, &tabs);
        for (id, control, tip) in [(ON, id::SWITCH_ON, 5003), (OFF, id::SWITCH_OFF, 5004)] {
            let picture = self.picture_of(control).map_or(0, |n| self.pictures.get(&n));
            let w = picture::size(picture).0;
            p.image(id, (width - M - w, 16, w, 24), picture, t(tip), false);
        }
        let on = self.state.automatic();
        p.show_part(ON, on);
        p.show_part(OFF, !on);

        let label = |tab: u16, x, y, n| { p.label(1000 * tab + tabs::LABEL, x, y, 0, t(n)); };
        let list = |id, area, tip| { p.list(id, area, &[], t(tip)); };
        let add = |id, y, text, tip| p.picture_button(id, (M + LEFT_W + (RIGHT - M - LEFT_W - 88) / 2, y, 88, 25), t(text), self.pictures.get("arrowrightlarge"), t(tip));
        let checked = |id: u16| CHECKS.iter().find(|c| c.0 == id).is_some_and(|(_, key, default)| self.setting(key, *default as u8 as f64) != (id == WARN));

        label(1, M, 45, 5105);
        list(FOR_ALWAYS, (M, 60, LEFT_W, BOTTOM - 60), 5106);
        add(ADD_ALWAYS, 160, 5107, 5108);
        label(1, RIGHT, 45, 5110);
        list(ALWAYS, (RIGHT, 60, wide, 230), 5111);
        p.check(ONCE, RIGHT, 291, t(5120), t(5121), checked(ONCE));
        label(1, RIGHT, 320, 5122);
        list(SETS, (RIGHT, 335, wide, 150), 5123);
        let w = (p.width(t(5125)) + p.width("* ")).max(p.width(t(5127))).max(80) + 8;
        p.button(SAVE_SET, RIGHT - 5 - w, 338, w, t(5125), t(5126));
        p.button(DELETE_SET, RIGHT - 5 - w, 373, w, t(5127), t(5128));

        label(2, M, 45, 5130);
        list(FOR_KEYS, (M, 60, LEFT_W, BOTTOM - 60), 5131);
        label(2, RIGHT, 45, 5135);
        list(KEYS_OFF, (RIGHT, 60, wide, 215), 5136);
        add(ADD_OFF, 155, 5132, 5133);
        label(2, RIGHT, 285, 5141);
        list(KEYS_ON, (RIGHT, 300, wide, BOTTOM - 300), 5142);
        add(ADD_ON, 380, 5138, 5139);

        label(3, M, 45, 5150);
        list(FOR_PROGRAM, (M, 60, LEFT_W, 220), 5151);
        label(3, M, 280, 5155);
        list(PROGRAMS, (M, 295, LEFT_W, 180), 5156);
        p.check(SHOW_NUMBERS, M, 478, t(5165), "", checked(SHOW_NUMBERS));
        p.check(SHOW_ALL, (M + 20 + LEFT_W / 2).max(M + check(5165) + 10), 478, t(5168), "", checked(SHOW_ALL));
        label(3, RIGHT, 45, 5190);
        // The second switch may need more room than the list above it.
        let from = (M + 20 + LEFT_W / 2).max(M + check(5165) + 10) + check(5168);
        list(PROGRAM_RULES, (RIGHT, 60, wide, if from + 5 > RIGHT { BOTTOM - 80 } else { BOTTOM - 60 }), 5191);
        add(ADD_PROGRAM, 275, 5175, 5176);

        label(4, M, 45, 5220);
        list(FOR_DEVICE, (M, 60, LEFT_W, 220), 5221);
        label(4, M, 280, 5224);
        list(DEVICES, (M, 295, LEFT_W, 180), 5225);
        p.check(SHOW_GUID, M, 478, t(5236), "", checked(SHOW_GUID));
        p.button(REFRESH, (M + LEFT_W - button(5230)).max(M + check(5236) + 10), 476, button(5230), t(5230), t(5231));
        label(4, RIGHT, 45, 5250);
        list(DEVICE_RULES, (RIGHT, 60, wide, BOTTOM - 60), 5251);
        add(ADD_DEVICE, 275, 5240, 5241);

        for (i, (id, n)) in [(WARN, 5410), (CONFIRM, 5420), (SIMPLE, 5430)].into_iter().enumerate() { p.check(id, M, 55 + 30 * i as i32, t(n), "", checked(id)); }
        let ini = &self.state.settings;
        p.tip(p.label(5000 + tabs::LABEL, M, 155, 0, t(5500)), t(5501));
        p.slider(VOLUME, (M + p.width(t(5500)) + 5, 152, 250, 26), TBS_DOWNISLEFT | TBS_AUTOTICKS, (0, 100), (10, 12, 10));
        p.slide(VOLUME, ini.number(G, SOUND_VOLUME, 50.0) as i32);
        let sound_on = |i: usize| ini.number(G, SOUND_LIST[i].0, SOUND_LIST[i].1) == 1.0;
        let sound = |i: usize, x, y, tip| {
            p.combo(SOUND_LISTS[i], x, y, sounds, &[], 0, t(tip));
            self.fill_sounds(p, SOUND_LISTS[i], &ini.string(G, SOUND_LIST[i].4), ini.number(G, SOUND_LIST[i].2, SOUND_LIST[i].3) as i32 + 1);
        };
        p.check(SOUNDS, M, 185, t(5510), t(5511), sound_on(0));
        p.label(SOUNDS + 3, M + 40, 216, 0, t(5515));
        sound(0, first, 212, 5516);
        p.label(SOUNDS + 4, second, 216, 0, t(5519));
        sound(1, second + p.width(t(5519)) + 5, 212, 5520);
        for (i, y, n) in [(2, 245, 5530), (3, 275, 5540)] {
            p.check(SOUNDS + 10 * (i as u16 - 1), M, y, t(n), t(n + 1), sound_on(i));
            sound(i, M + check(n) + 5, y - 3, n + 1);
        }
        p.add(FRAME, win::STATIC, (3, 13, width - 10, BOTTOM), 0x12, 0, Font::Normal, "", "");
    }

    fn show_automation_tab(&mut self, tab: u16) {
        self.automation.tab = tab;
        let Some(p) = self.panel(Kind::Automation) else { return };
        tabs::show(p, tab, |p, id| !(SOUNDS..SOUNDS + 30).contains(&id) || id % 10 == 0 || p.checked(id - id % 10));
    }

    fn fill_automation_presets(&self) {
        let Some(p) = self.panel(Kind::Automation) else { return };
        for list in [FOR_ALWAYS, FOR_KEYS, FOR_PROGRAM, FOR_DEVICE] {
            let chosen = p.line(list).map(|i| Self::line_text(p, list, i));
            p.relist(list, &self.state.presets, self.state.presets.iter().position(|n| Some(n) == chosen.as_ref()));
        }
        let sets: Vec<String> = self.state.sets.iter().map(|(name, set)| if set.key.is_empty() { name.clone() } else { format!("{name} <{}>", set.key) }).collect();
        p.relist(SETS, &sets, self.state.sets.iter().position(|s| s.0 == self.state.set));
    }

    fn line_text(p: &Panel, list: u16, i: usize) -> String {
        let mut text = vec![0u16; win::send(p.item(list), LB_GETTEXTLEN, i, 0).max(0) as usize + 1];
        let n = win::send(p.item(list), LB_GETTEXT, i, text.as_mut_ptr() as isize).max(0) as usize;
        String::from_utf16_lossy(&text[..n])
    }

    /// The lists on the right.
    fn fill_rules(&self) {
        let Some(p) = self.panel(Kind::Automation) else { return };
        let auto = &self.state.auto;
        let keys = |on| auto.keys.iter().filter(|k| k.1 == on).map(|k| k.0.clone()).collect::<Vec<_>>();
        p.relist(ALWAYS, &auto.always, None);
        p.relist(KEYS_ON, &keys(true), None);
        p.relist(KEYS_OFF, &keys(false), None);
        p.relist(PROGRAM_RULES, &auto.programs.iter().map(|r| format!("{} {} {}", r.program, self.texts.get(5172), r.preset)).collect::<Vec<_>>(), None);
        p.relist(DEVICE_RULES, &auto.devices.iter().map(|r| format!("{} {} {}", r.name, self.texts.get(5238), r.preset)).collect::<Vec<_>>(), None);
        let star = self.automation.changed && p.line(SETS).is_some();
        p.set(SAVE_SET, &format!("{}{}", if star { "* " } else { "" }, self.texts.get(5125)));
    }

    /// The programs that run. Without `again` the list only changes when they do.
    fn fill_programs(&mut self, again: bool) {
        let mut all = process::all();
        if !self.setting("Automation Show All Processes", 0.0) {
            let windows = process::with_windows();
            all.retain(|p| windows.contains(&p.0));
        }
        all.sort_by_key(|p| (p.1.to_lowercase(), p.0));
        if all == self.automation.programs && !again { return; }
        let Some(p) = self.panels.iter().find(|p| p.kind == Kind::Automation) else { return };
        let chosen = p.line(PROGRAMS).and_then(|i| self.automation.programs.get(i)).and_then(|c| all.iter().position(|p| p.0 == c.0));
        let top = win::send(p.item(PROGRAMS), LB_GETTOPINDEX, 0, 0);
        let numbers = self.setting("Automation Show Process ID", 0.0);
        p.relist(PROGRAMS, &all.iter().map(|(n, name)| if numbers { format!("{name} - {n}") } else { name.clone() }).collect::<Vec<_>>(), chosen);
        win::send(p.item(PROGRAMS), LB_SETTOPINDEX, top.max(0) as usize, 0);
        self.automation.programs = all;
    }

    fn fill_automation_devices(&mut self) {
        let Some(p) = self.panels.iter().find(|p| p.kind == Kind::Automation) else { return };
        let all = self.audio.devices.lock().unwrap().clone();
        let chosen = p.line(DEVICES).and_then(|i| self.automation.devices.get(i)).and_then(|c| all.iter().position(|d| d.guid == c.guid));
        let ids = self.setting("Automation Show Device IDs", 0.0);
        p.relist(DEVICES, &all.iter().map(|d| if ids { format!("{} {}", d.name, d.guid) } else { d.name.clone() }).collect::<Vec<_>>(), chosen);
        self.automation.devices = all;
    }

    pub(super) fn automation_event(&mut self, e: Event) {
        if e.kind == Kind::Set { return self.set_event(e); }
        if e.id == VOLUME {
            let Some(v) = self.panel(Kind::Automation).map(|p| p.position(VOLUME)) else { return };
            return self.state.remember(G, SOUND_VOLUME, &v.to_string());
        }
        if let Some(i) = SOUND_LISTS.iter().position(|l| *l == e.id) {
            if e.code != CBN_SELCHANGE as u16 { return; }
            let ini = &self.state.settings;
            let (number, file) = self.sound_chosen(Kind::Automation, e.id, ini.string(G, SOUND_LIST[i].4), ini.number(G, SOUND_VOLUME, 50.0));
            self.state.remember(G, SOUND_LIST[i].2, &number.to_string());
            return self.state.remember(G, SOUND_LIST[i].4, &file);
        }
        const LISTS: [u16; 6] = [ALWAYS, SETS, KEYS_OFF, KEYS_ON, PROGRAM_RULES, DEVICE_RULES];
        if LISTS.contains(&e.id) {
            // A click takes a line away. Keys only move through the list, and Del takes away.
            let by_key = [VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT, VK_HOME, VK_END].into_iter().any(win::pressed);
            if e.code == LBN_SELCHANGE as u16 && !by_key { self.use_line(e.id); }
            return;
        }
        if e.code != 0 { return; }
        match e.id {
            i if (tabs::TABS + 1..tabs::TABS + 6).contains(&i) => self.show_automation_tab(i - tabs::TABS),
            ON | OFF => self.set_automatic(e.id == OFF),
            HELP => self.help("automation.htm"),
            ADD_ALWAYS | ADD_OFF | ADD_ON => self.add_beside(e.id),
            ADD_PROGRAM => {
                let Some(p) = self.panel(Kind::Automation) else { return };
                let (Some(preset), Some(program)) = (p.line(FOR_PROGRAM), p.line(PROGRAMS)) else { return };
                let (Some(preset), Some((_, program))) = (self.state.presets.get(preset).cloned(), self.automation.programs.get(program).cloned()) else { return };
                let rule = Program { preset, program };
                if self.state.auto.programs.contains(&rule) { return; }
                self.state.auto.programs.push(rule);
                self.automation_changed();
            }
            ADD_DEVICE => {
                let Some(p) = self.panel(Kind::Automation) else { return };
                let (Some(preset), Some(device)) = (p.line(FOR_DEVICE), p.line(DEVICES)) else { return };
                let (Some(preset), Some(d)) = (self.state.presets.get(preset).cloned(), self.automation.devices.get(device).cloned()) else { return };
                let rule = Device { preset, name: d.name, guid: d.guid };
                if self.state.auto.devices.contains(&rule) { return; }
                self.state.auto.devices.push(rule);
                self.automation_changed();
            }
            REFRESH => self.audio.tell(Command::DefaultDevice),
            SAVE_SET => self.open_set(),
            DELETE_SET => self.delete_set(),
            i if (SOUNDS..SOUNDS + 30).contains(&i) && i % 10 == 0 => {
                let on = self.panel(Kind::Automation).is_some_and(|p| p.checked(i));
                self.state.remember(G, SOUND_LIST[[0, 2, 3][(i - SOUNDS) as usize / 10]].0, if on { "1" } else { "0" });
                self.show_automation_tab(self.automation.tab);
            }
            i => if let Some((_, key, _)) = CHECKS.iter().find(|c| c.0 == i) {
                let on = self.panel(Kind::Automation).is_some_and(|p| p.checked(i));
                self.state.remember(G, key, if on != (i == WARN) { "1" } else { "0" });
                match i {
                    ONCE => self.state.send(),
                    SHOW_NUMBERS | SHOW_ALL => self.fill_programs(true),
                    SHOW_GUID => self.fill_automation_devices(),
                    _ => {}
                }
            },
        }
    }

    /// Del in one of the lists.
    pub(super) fn automation_key(&mut self, key: VIRTUAL_KEY) -> bool {
        // SAFETY: plain calls.
        let id = unsafe { GetDlgCtrlID(GetFocus()) } as u16;
        let used = key == VK_DELETE && [ALWAYS, KEYS_OFF, KEYS_ON, PROGRAM_RULES, DEVICE_RULES].contains(&id);
        if used { self.use_line(id); }
        used
    }

    /// A line on the right was chosen: a set becomes active, anything else goes.
    fn use_line(&mut self, list: u16) {
        let Some(i) = self.panel(Kind::Automation).and_then(|p| p.line(list)) else { return };
        if list == SETS {
            let Some(name) = self.state.sets.get(i).map(|s| s.0.clone()) else { return };
            if !self.activate_set(&name) { self.tell(&self.texts.with(5124, &name)); }
            return;
        }
        if self.setting("Automation Delete Warning", 0.0) && !self.ask_yes(self.texts.get(5112)) { return; }
        let auto = &mut self.state.auto;
        let mut remove_key = |on| { let mut n = 0; auto.keys.retain(|k| { let this = k.1 == on; n += this as usize; !(this && n == i + 1) }); };
        match list {
            KEYS_ON => remove_key(true),
            KEYS_OFF => remove_key(false),
            ALWAYS if i < auto.always.len() => { auto.always.remove(i); self.automation.changed = true; }
            PROGRAM_RULES if i < auto.programs.len() => { auto.programs.remove(i); }
            DEVICE_RULES if i < auto.devices.len() => { auto.devices.remove(i); }
            _ => {}
        }
        self.automation_changed();
    }

    /// Makes a configuration active beside the chosen one.
    fn add_beside(&mut self, button: u16) {
        let from = if button == ADD_ALWAYS { FOR_ALWAYS } else { FOR_KEYS };
        let Some(name) = self.panel(Kind::Automation).and_then(|p| p.line(from)).and_then(|i| self.state.presets.get(i)).cloned() else { return };
        if button == ADD_ALWAYS {
            if self.state.auto.always.contains(&name) { return self.tell(&self.texts.with(5109, &name)); }
            self.state.auto.always.push(name.clone());
            self.automation.changed = true;
        } else if let Some(on) = self.state.auto.key(&name) {
            // It is in one of both lists.
            *on = button == ADD_ON;
        } else {
            self.state.auto.keys.push((name.clone(), button == ADD_ON));
        }
        self.automation_changed();
        if !self.state.does_something(&name) { self.tell(&self.texts.with(5009, &name)); }
    }

    // ------------------------------------------------------------ sets

    fn open_set(&mut self) {
        self.close_panel(Kind::Set);
        let chosen = self.panel(Kind::Automation).and_then(|p| p.line(SETS)).and_then(|i| self.state.sets.get(i)).cloned();
        self.open_panel(Kind::Set, self.texts.get(5300), (530, 165), |a, p| {
            let t = |n| a.texts.get(n);
            let button = |n| p.width(t(n)).max(80) + 8;
            let (name, set) = chosen.unwrap_or_default();
            let x = (M + [5305, 5310, 5315].map(|n| p.width(t(n))).into_iter().max().unwrap_or(0) + 5).max(140);
            let main = a.texts.with(5320, &a.state.selected);
            let width = (x + p.width(&main) + 16 + M).max(x + 100 + M).max(530);
            p.size((width, 165));
            p.label(0, M, M, 0, t(5305));
            p.edit(NAME, x, 12, width - M - x, &name, t(5306));
            p.label(0, M, 42, 0, t(5310));
            a.key_list(p, x, 38, 100, Some(&set.key), &a.texts.with(5311, &a.modifiers_name()));
            p.label(0, M, 69, 0, t(5315));
            p.edit(NUMBER, x, 65, 100, &set.id, t(5316));
            p.check(WITH_MAIN, x, 96, &main, t(5321), !set.main.is_empty());
            p.button(SAVE, M, 125, button(5350), t(5350), t(5351));
            p.button(2, width - M - button(5354), 125, button(5354), t(5354), t(5355));
        });
    }

    fn set_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Set) else { return };
        if (e.id, e.code) != (SAVE, 0) { return; }
        let name = p.text(NAME).trim().to_string();
        let main = if p.checked(WITH_MAIN) { self.state.selected.clone() } else { String::new() };
        let set = Set { key: Self::chosen_key(p).unwrap_or("").into(), id: p.text(NUMBER).split_whitespace().collect(), main, presets: self.state.auto.always.clone() };
        if !crate::store::valid_name(&name) { return self.tell(self.texts.own("This name cannot be used for a file.", "Такое имя нельзя использовать для файла.")); }
        if !self.state.allowed() { return self.fill_message(); }
        if self.state.store.set_path(&name).exists() && !self.ask_yes(&self.texts.with(5352, &name)) { return; }
        if let Err(e) = self.state.save_set(&name, &set) { return self.tell(&format!("{name}: {e}")); }
        self.automation.changed = false;
        self.close_panel(Kind::Set);
        self.presets_changed();
    }

    fn delete_set(&mut self) {
        let Some(name) = self.panel(Kind::Automation).and_then(|p| p.line(SETS)).and_then(|i| self.state.sets.get(i)).map(|s| s.0.clone()) else { return };
        if !self.state.allowed() { return self.fill_message(); }
        if !self.ask_yes(&self.texts.with(5129, &name)) { return; }
        if let Err(e) = crate::store::recycle(&self.state.store.set_path(&name)) { return self.tell(&format!("{name}: {e}")); }
        self.state.set.clear();
        self.automation.changed = false;
        self.state.list_presets();
        self.presets_changed();
    }
}

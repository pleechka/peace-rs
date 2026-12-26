//! Knobs and keys of MIDI devices: the window that links them to features, and what they do.
use super::*;
use crate::panel::{Event, Kind, Panel, Shown};
use peace_core::{ini::{self, Ini}, midi::{features, Action, Change, Feature, Link, Message, Settings, Target, CONTROL, NOTE}};
use std::{path::Path, time::Instant};
use windows::Win32::Media::{Audio::{midiInClose, midiInGetDevCapsW, midiInGetNumDevs, midiInOpen, midiInReset, midiInStart, CALLBACK_WINDOW, HMIDIIN, MIDIINCAPSW}, MM_MIM_DATA};

pub mod midi_id {
    pub const ON: u16 = 101;
    pub const OFF: u16 = 102;
    pub const RESET: u16 = 104;
    pub const INPUT: u16 = 105;
    /// Features for knobs, those for keys, and which of both lists is shown.
    pub const KNOBS: u16 = 106;
    pub const KEYS: u16 = 107;
    pub const STEPWISE: u16 = 108;
    pub const DETECT: u16 = 109;
    pub const DATA: u16 = 110;
    pub const DIAL: u16 = 111;
    pub const LINKS: u16 = 112;
    pub const LOW: u16 = 113;
    pub const HIGH: u16 = 114;
    pub const STEP: u16 = 115;
    pub const DELTA: u16 = 116;
    pub const POSITIONS: u16 = 117;
    pub const MID: u16 = 118;
    pub const LOWER: u16 = 119;
    pub const HIGHER: u16 = 120;
    pub const PRESET: u16 = 121;
    pub const ANY_CHANNEL: u16 = 122;
    pub const DISABLE: u16 = 123;
    pub const ENABLE: u16 = 124;
    pub const REMOVE: u16 = 125;
    pub const OPEN: u16 = 126;
    pub const ADD: u16 = 127;
    pub const NEXT: u16 = 128;
    pub const PREVIOUS: u16 = 129;
    pub const SAVE: u16 = 130;
    pub const CLEAR: u16 = 131;
    pub const OPTIONS: u16 = 132;
    pub const HELP: u16 = 133;

    /// The window with the general settings.
    pub const PAUSE: u16 = 140;
    pub const WHEN: u16 = 141;
    pub const DELAY: u16 = 142;
    pub const BORDER: u16 = 143;
    pub const SIZE: u16 = 144;
    pub const OWN_COLORS: u16 = 145;
    pub const DEFAULTS: u16 = 146;
    pub const COLORS: u16 = 150;
    pub const FIELDS: u16 = 160;
}
use midi_id::*;

const S: &str = "Midi";
const OWN_FILE: &str = "midisettings.ini";
const FILES: &str = "Peace midi settings files (*.pms)\0*.pms\0";
const M: i32 = 10;
const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// The colours of messages on the screen: their names in the settings, first values and texts.
const OSD_COLORS: [(&str, u32, u16); 4] = [("Background Color", 0xF2F2F2, 9070), ("Info Color", 0, 9075), ("Enabled Color", 0x00A000, 9080), ("Disabled Color", 0xA00000, 9085)];

/// An open device. Windows sends its messages to the main window.
struct Input { handle: HMIDIIN, name: String }

impl Input {
    fn open(window: HWND, i: usize, name: &str) -> Option<Self> {
        let mut handle = HMIDIIN::default();
        // SAFETY: the window lives longer than the App that owns the device.
        let error = unsafe { midiInOpen(&mut handle, i as u32, Some(window.0 as usize), None, CALLBACK_WINDOW) };
        if error != 0 {
            crate::log::write(format!("MIDI device {name} can't be opened: error {error}"));
            return None;
        }
        // SAFETY: just opened.
        unsafe { midiInStart(handle); }
        crate::log::write(format!("MIDI device {name} connected"));
        Some(Input { handle, name: name.into() })
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: opened in `open`.
        unsafe { midiInReset(self.handle); midiInClose(self.handle); }
    }
}

/// The names of all devices that can send something.
fn inputs() -> Vec<String> {
    // SAFETY: the structure outlives each call.
    unsafe {
        (0..midiInGetNumDevs()).map(|i| {
            let mut caps = MIDIINCAPSW::default();
            midiInGetDevCapsW(i as usize, &mut caps, size_of::<MIDIINCAPSW>() as u32);
            let name = caps.szPname;
            String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())])
        }).collect()
    }
}

#[derive(Default)]
pub struct Midi {
    pub on: bool,
    input: Option<Input>,
    pub devices: Vec<String>,
    features: Vec<Feature>,
    pub settings: Settings,
    chosen: Option<usize>,
    /// The next message becomes a link.
    detecting: bool,
    /// Nothing happens for a moment after that.
    quiet: Option<Instant>,
    /// The file the settings came from.
    file: String,
    last: Option<Message>,
}

/// Takes what else has already arrived, so that a fast knob does not lag behind.
pub fn waiting(h: HWND, first: (usize, isize)) -> Vec<(usize, isize)> {
    let mut all = vec![first];
    let mut m = MSG::default();
    // SAFETY: messages of this thread.
    while all.len() < 1000 && unsafe { PeekMessageW(&mut m, Some(h), MM_MIM_DATA, MM_MIM_DATA, PM_REMOVE) }.as_bool() { all.push((m.wParam.0, m.lParam.0)); }
    all
}

/// Leaves out what a knob passed on its way. The same value again or 0 is a button, and those all count.
fn shortened(data: impl Iterator<Item = Message>) -> Vec<Message> {
    let mut all: Vec<Message> = Vec::new();
    for m in data {
        match all.last_mut() {
            Some(l) if m.kind == CONTROL && l.same_source(&m) && l.value > 0 && m.value > 0 && l.value != m.value => *l = m,
            _ => all.push(m),
        }
    }
    all
}

impl App {
    pub(super) fn midi_picture(&self) -> &'static str {
        if !self.midi.on { "midioff" } else if self.midi.input.is_some() { "midionconnect" } else { "midion" }
    }

    fn fill_midi_button(&self) {
        self.renew_picture(id::MIDI);
        if self.spoken { self.set(id::MIDI, self.texts.get(match self.midi_picture() { "midioff" => 7953, "midion" => 7954, _ => 7955 })); }
    }

    fn midi_file(&self) -> PathBuf { self.state.store.dir.join(OWN_FILE) }

    fn read_midi_file(&self, file: &Path) -> std::io::Result<Settings> {
        Ok(Settings::read(&Ini::parse(&ini::decode(&std::fs::read(file)?)), &self.midi.features))
    }

    fn read_midi(&mut self) {
        self.midi.features = features(&self.state.limits);
        self.midi.file = self.state.settings.string(S, "Current Midi File");
        self.midi.settings = self.read_midi_file(&self.midi_file()).unwrap_or_default();
        self.midi.chosen = None;
    }

    /// Without this setting no device is ever looked for.
    pub fn start_midi(&mut self) {
        self.midi.on = self.state.settings.number(S, "Midi On", 0.0) == 1.0;
        if self.midi.on {
            self.read_midi();
            self.find_midi();
        }
        self.fill_midi_button();
    }

    /// Windows tells about new devices more than once, so this waits until it is quiet.
    pub(super) fn devices_plugged(&self) {
        // SAFETY: a timer of this window.
        if self.midi.on { unsafe { SetTimer(Some(self.hwnd), MIDI_TIMER, 1000, None); } }
    }

    /// Opens the chosen device, or the first one without it.
    pub(super) fn find_midi(&mut self) {
        // SAFETY: a timer of this window.
        unsafe { let _ = KillTimer(Some(self.hwnd), MIDI_TIMER); }
        self.midi.input = None;
        if self.answers.is_none() {
            self.midi.devices = inputs();
            let i = self.midi.devices.iter().position(|d| *d == self.midi.settings.device).unwrap_or(0);
            if let Some(name) = self.midi.devices.get(i).filter(|_| self.midi.on) { self.midi.input = Input::open(self.hwnd, i, name); }
        }
        for l in &mut self.midi.settings.links { l.forget(); }
        self.fill_midi_button();
        self.fill_midi_devices();
    }

    fn set_midi(&mut self, on: bool) {
        self.state.remember(S, "Midi On", if on { "1" } else { "0" });
        self.midi.on = on;
        self.midi.detecting = false;
        self.find_midi();
        self.fill_midi();
    }

    fn store_midi(&mut self, file: &Path) {
        if !self.state.allowed() { return; }
        if let Err(e) = std::fs::write(file, ini::encode(&self.midi.settings.text())) { self.tell(&format!("{}: {e}", file.display())); }
    }

    /// Chooses another file. A knob does that without questions.
    fn load_midi(&mut self, file: &Path, quiet: bool) -> bool {
        let mut new = match self.read_midi_file(file) {
            Ok(s) => s,
            Err(e) => {
                if !quiet { self.tell(&format!("{}: {e}", file.display())); }
                return false;
            }
        };
        let now = self.midi.settings.device.clone();
        if !self.midi.devices.contains(&new.device) { new.device = now.clone(); }
        let other = new.device != now;
        self.midi.settings = new;
        self.midi.chosen = None;
        self.name_midi_file(file.display().to_string());
        self.store_midi(&self.midi_file());
        if other { self.find_midi(); }
        self.fill_midi();
        true
    }

    fn name_midi_file(&mut self, file: String) {
        self.state.remember(S, "Current Midi File", &file);
        self.midi.file = file;
        if let Some(p) = self.panel(Kind::Midi) { win::set_text(p.hwnd, &self.midi_title()); }
    }

    /// The file before or after the current one in its folder.
    fn midi_neighbour(&self, next: bool) -> Option<PathBuf> {
        let file = Path::new(&self.midi.file);
        let kind = file.extension()?;
        let mut all: Vec<PathBuf> = std::fs::read_dir(file.parent()?).ok()?.filter_map(|f| Some(f.ok()?.path())).filter(|f| f.is_file() && f.extension().is_some_and(|e| e.eq_ignore_ascii_case(kind))).collect();
        all.sort_by_key(|f| f.to_string_lossy().to_lowercase());
        let i = all.iter().position(|f| f.file_name() == file.file_name())?;
        let new = (if next { i + 1 } else { i + all.len() - 1 }) % all.len();
        (new != i).then(|| all.swap_remove(new))
    }

    // ------------------------------------------------------------ what devices send

    pub(super) fn midi_data(&mut self, data: &[(usize, isize)]) {
        let handle = self.midi.input.as_ref().map(|i| i.handle.0 as usize);
        // A device that was just closed may still have something on its way.
        let ours = data.iter().filter(|d| handle == Some(d.0) || self.answers.is_some());
        for m in shortened(ours.filter_map(|d| Message::read(d.1 as u32))) { self.midi_message(m); }
    }

    fn midi_message(&mut self, m: Message) {
        if !self.midi.on { return; }
        self.midi.last = Some(m);
        self.fill_midi_data();
        if self.midi.detecting { return self.link_to(m); }
        if self.midi.quiet.is_some_and(|t| Instant::now() < t) { return; }
        let dial = self.midi.settings.dial;
        let actions: Vec<Action> = self.midi.settings.links.iter_mut().filter_map(|l| l.act(&m, dial)).collect();
        if actions.is_empty() { return; }
        self.finish_edit();
        for a in actions { self.midi_does(a); }
    }

    fn link_to(&mut self, m: Message) {
        let Some(p) = self.panel(Kind::Midi) else { return };
        let keys = p.checked(STEPWISE);
        let i = p.chosen(if keys { KEYS } else { KNOBS });
        let Some(feature) = self.midi.features.iter().filter(|f| f.stepwise() == keys).nth(i).copied() else { return };
        self.midi.settings.links.push(Link::new(&feature, &m));
        self.midi.chosen = Some(self.midi.settings.links.len() - 1);
        self.midi.detecting = false;
        self.midi.quiet = Some(Instant::now() + Duration::from_millis(self.state.settings.number(S, "Detection Cool Down Delay", 1500.0).clamp(0.0, 9999.0) as u64));
        self.store_midi(&self.midi_file());
        self.fill_midi();
    }

    /// A line in the middle of the screen, if the user wants that. `sound` says that it is about something that is not heard while Peace is off.
    fn midi_shows(&mut self, title: &str, value: &str, off: bool, sound: bool) {
        match self.state.settings.number(S, "Show OSD", 2.0) as i32 { 0 => return, 1 if self.visible() => return, _ => {} }
        let silent = sound && !self.state.on;
        if silent { self.message_on_screen(self.texts.get(8402), self.texts.get(8404), true, None); }
        self.message_on_screen(title, value, off || silent, None);
    }

    fn slider_title(&self, n: u16, i: usize) -> String { self.texts.with(n, &format!("{:02}", i + 1)) }

    pub fn midi_does(&mut self, action: Action) {
        let states = [8404, 8403].map(|n| self.texts.get(n));
        match action {
            Action::Value(target, change, range) => self.midi_changes(target, change, range),
            Action::Power(on) => {
                let now = self.state.on;
                if on.unwrap_or(!now) != now { self.click(if now { id::SWITCH_ON } else { id::SWITCH_OFF }); }
                self.osd = None;
                self.midi_shows(self.texts.get(8402), states[self.state.on as usize], !self.state.on, false);
            }
            Action::Mute(on) => {
                let Some((volume, muted)) = self.volume else { return };
                let new = on.unwrap_or(!muted);
                if new != muted {
                    self.audio.tell(Command::Mute(new));
                    self.volume = Some((volume, new));
                    self.fill_volume();
                    if !new { self.end_forced(); }
                }
                self.midi_shows(self.texts.get(8420), self.texts.get(if new { 8426 } else { 8427 }), new, false);
            }
            Action::Filter(i, on) => {
                if i >= self.state.shown { return; }
                let b = &mut self.state.current().bands[i];
                b.disabled = !on.unwrap_or(b.disabled);
                let on = !b.disabled;
                self.state.edited();
                self.after_band(i);
                self.midi_shows(&self.slider_title(8519, i), states[on as usize], !on, true);
            }
            Action::Speaker { up } => {
                let new = if up { self.state.speaker.saturating_sub(1) } else { (self.state.speaker + 1).min(self.state.config.speakers.len() - 1) };
                if new != self.state.speaker {
                    self.state.speaker = new;
                    self.fill_speakers();
                    self.show_speaker();
                }
                let name = self.state.speaker().name.clone();
                self.midi_shows(self.texts.get(8562), &name, false, true);
            }
            Action::Preset(number) => {
                let Some(name) = self.numbered(num::parse(&number) as isize) else { return };
                if name != self.state.selected || self.state.changed { self.activate(&name); }
                self.midi_shows(self.texts.get(210), &name, false, true);
            }
            Action::File { next } => {
                let Some(file) = self.midi_neighbour(next) else { return };
                if self.load_midi(&file, true) { self.midi_shows(self.texts.get(8630), &file.file_name().unwrap_or_default().to_string_lossy(), false, false); }
            }
        }
    }

    fn midi_changes(&mut self, target: Target, change: Change, (low, high): (f64, f64)) {
        let new = |now: f64| match change { Change::To(v) => v, Change::By(v) => now + v }.clamp(low, high);
        let round = |v: f64, by: f64| (v * by).round() / by;
        let db = |v: f64| format!("{} dB", num::text(v));
        let hz = |v: f64| format!("{} Hz", num::text(v));
        // Peace changes the frequencies of its effects in steps of 5.
        let fives = |v: f64| if matches!(change, Change::To(_)) { round(v, 0.2) } else { v.round() }.clamp(low, high);
        match target {
            Target::Volume => {
                let Some((volume, muted)) = self.volume else { return };
                // Windows' volume is kept in whole percents, which a small step has to reach.
                let v = match change { Change::By(s) if s != 0.0 => (volume as f64 + s.signum() * s.abs().max(1.0)).clamp(low, high), _ => new(volume as f64) }.round().clamp(0.0, 100.0);
                self.audio.tell(Command::Volume(v as f32 / 100.0));
                self.volume = Some((v as u32, muted));
                self.fill_volume();
                self.midi_shows(self.texts.get(8420), &format!("{v}%"), false, false);
            }
            Target::Preamp => {
                let v = new(self.state.config.speakers[0].preamp);
                if self.state.set_main_preamp(v) {
                    self.fill_speaker();
                    self.changed();
                }
                if self.setting("Show Pre Amplifying Slider", 0.0) { return self.show_preamp(); }
                let v = self.state.config.speakers[0].preamp;
                self.midi_shows(self.texts.get(8300), &db(v), v > 0.0, true);
            }
            Target::SpeakerPreamp => {
                self.state.set_preamp(new(self.state.speaker().preamp), true);
                self.fill_speaker();
                self.changed();
                let v = self.state.speaker().preamp;
                self.midi_shows(self.texts.get(8301), &db(v), v > 0.0, true);
            }
            Target::Balance => {
                let v = round(new(self.state.config.effects.stereo_balance * 2.0), 100.0);
                self.state.config.effects.stereo_balance = v / 2.0;
                self.effect_changed();
                if self.setting("Show Balance Window", 1.0) { return self.show_balance(); }
                self.midi_shows(self.texts.get(8310), &num::text(v), false, true);
            }
            Target::Crossfeed => {
                let v = round(new((self.state.config.effects.crossfeed - 0.5) * 2.0), 100.0);
                self.state.config.effects.crossfeed = 0.5 + v / 2.0;
                self.effect_changed();
                self.midi_shows(self.texts.get(8312), &num::text(v), false, true);
            }
            Target::BassGain | Target::TrebleGain => {
                let e = &mut self.state.config.effects;
                let (gain, text) = if target == Target::BassGain { (&mut e.bass_gain, 8330) } else { (&mut e.treble_gain, 8336) };
                *gain = round(new(*gain), 10.0);
                let v = *gain;
                self.effect_changed();
                self.midi_shows(self.texts.get(text), &db(v), false, true);
            }
            Target::BassFreq | Target::TrebleFreq => {
                let e = &mut self.state.config.effects;
                let (freq, text) = if target == Target::BassFreq { (&mut e.bass_freq, 8332) } else { (&mut e.treble_freq, 8338) };
                *freq = fives(new(*freq));
                let v = *freq;
                self.effect_changed();
                self.midi_shows(self.texts.get(text), &hz(v), false, true);
            }
            Target::Gain(i) | Target::Freq(i) | Target::Q(i) => {
                if i >= self.state.shown { return; }
                let highest = self.state.limits.max_freq;
                let b = self.state.speaker().bands[i];
                let (title, value) = match target {
                    Target::Gain(_) => {
                        self.state.set_gain(i, new(b.gain), true);
                        (self.slider_title(8305, i) + ":", db(self.state.speaker().bands[i].gain))
                    }
                    Target::Freq(_) => {
                        let v = round(new(b.freq), 10.0).clamp(1.0, highest);
                        self.state.current().bands[i].freq = v;
                        (self.slider_title(8306, i) + ":", hz(v))
                    }
                    _ => {
                        let v = edit::quality(b.filter, round(new(b.q), 100.0));
                        self.state.current().bands[i].q = v;
                        (self.slider_title(8307, i) + ":", num::text(v))
                    }
                };
                self.state.edited();
                self.after_band(i);
                self.midi_shows(&title, &value, false, true);
            }
        }
    }

    // ------------------------------------------------------------ the window

    fn midi_title(&self) -> String {
        let title = self.texts.get(8000);
        if self.midi.file.is_empty() { title.into() } else { format!("{title} - {}", self.midi.file) }
    }

    pub fn open_midi(&mut self) {
        if !self.midi.on { self.read_midi(); }
        self.midi.features = features(&self.state.limits);
        let title = self.midi_title();
        self.open_panel(Kind::Midi, &title, (1000, 600), |a, p| a.build_midi(p));
        self.fill_midi_devices();
        self.fill_midi();
        self.fill_midi_data();
    }

    fn feature_text(&self, f: &Feature) -> String { f.slider.map_or_else(|| self.texts.get(f.text).to_string(), |i| self.texts.with(f.text, &(i + 1).to_string())) }

    fn build_midi(&self, p: &Panel) {
        const HEIGHT: i32 = 600;
        let t = |n| self.texts.get(n);
        let button = |n| (p.width(t(n)) + 10).max(88);
        let widest = |all: &[u16]| all.iter().map(|n| p.width(t(*n))).max().unwrap_or(0);
        let feature = self.texts.with(8030, SHORT);
        let column = 150.max(M + p.width(t(8010)).max(p.width(&feature)) + 5);
        let detect = (widest(&[8060, 8064]) + 16).max(264);
        let lists = 550.max(detect + 15 + p.width(t(8080)) + 5 + 80);
        let x = column + lists + M;
        let switch = self.picture_of(id::SWITCH_ON).map_or(0, |n| self.pictures.get(&n));
        let (switch_w, switch_h) = picture::size(switch);
        let bottom: i32 = [8230, 8236, 8245, 8247, 8240, 8250, 8995, 8270, 8280].map(|n| button(n) + M).into_iter().sum::<i32>() + 2 * M;
        let edits = widest(&[8120, 8126, 8132, 8150, 8154, 8158, 8190]) + 3 + 60;
        let width = [1000, x + (widest(&[8036, 8086, 8136, 8146, 8140]) + 18).max(edits).max(button(8020)) + 10 + switch_w + M, bottom].into_iter().max().unwrap_or(1000);
        p.widen(width);
        for (id, control, tip) in [(ON, id::SWITCH_ON, 8005), (OFF, id::SWITCH_OFF, 8007)] {
            p.image(id, (width - M - switch_w, M, switch_w, switch_h), self.picture_of(control).map_or(0, |n| self.pictures.get(&n)), t(tip), false);
        }

        p.label(0, M, M + 3, 0, t(8010));
        p.combo(INPUT, column, M, lists, &[], 0, t(8012));
        p.button(RESET, x, M, button(8020), t(8020), t(8022));
        p.label(0, M, M + 33, 0, &feature);
        for (id, keys) in [(KNOBS, false), (KEYS, true)] {
            let lines: Vec<String> = self.midi.features.iter().filter(|f| f.stepwise() == keys).map(|f| self.feature_text(f)).collect();
            p.combo(id, column, M + 30, lists, &lines.iter().map(String::as_str).collect::<Vec<_>>(), 0, t(8032));
        }
        p.show_part(KEYS, false);
        p.check(STEPWISE, x, M + 33, t(8036), t(8038), false);
        let y = 73;
        p.button(DETECT, column, y, detect, t(8060), t(8062));
        let data = column + lists - 80;
        p.label(0, data - 5 - p.width(t(8080)), y + 5, 0, t(8080));
        p.add(DATA, win::STATIC, (data, y + 5, 80, 15), 0x1002, 0, Font::Normal, "", t(8082));
        p.check(DIAL, x, y + 5, t(8086), t(8088), self.midi.settings.dial);

        let mut y = 103;
        p.wrapped(0, (M, y, column - 2 * M, 80), t(8090));
        p.list(LINKS, (column, y, lists, HEIGHT - y - 45), &[], t(8092));
        let field = |id, n: u16, y| {
            let label = p.width(t(n));
            p.label(0, x, y + 3, 0, t(n));
            p.edit(id, x + label + 3, y, 60, "", t(n + 2));
        };
        let check = |id, n: u16, y| { p.check(id, x, y + 3, t(n), t(n + 2), false); };
        for (id, n) in [(LOW, 8120), (HIGH, 8126), (STEP, 8132), (DELTA, 8136), (POSITIONS, 8146), (MID, 8150), (LOWER, 8154), (HIGHER, 8158), (PRESET, 8190), (ANY_CHANNEL, 8140)] {
            if matches!(id, DELTA | POSITIONS | ANY_CHANNEL) { check(id, n, y); } else { field(id, n, y); }
            y += 30;
        }
        for (id, y, n) in [(DISABLE, HEIGHT - 105, 8176), (ENABLE, HEIGHT - 105, 8180), (REMOVE, HEIGHT - 70, 8170)] { p.button(id, x, y, button(n), t(n), t(n + 2)); }

        let y = HEIGHT - 35;
        let mut at = M;
        for (id, n, tip) in [(OPEN, 8230, 8232), (ADD, 8236, 8237), (NEXT, 8245, 8246), (PREVIOUS, 8247, 8248), (SAVE, 8240, 8242), (CLEAR, 8250, 8252)] {
            p.button(id, at, y, button(n), t(n), t(tip));
            at += button(n) + M;
        }
        let mut at = width;
        for (id, n, tip) in [(2, 8280, 8282), (HELP, 8270, 8272), (OPTIONS, 8995, 8996)] {
            at -= button(n) + M;
            p.button(id, at, y, button(n), t(n), t(tip));
        }
    }

    fn fill_midi_devices(&self) {
        let Some(p) = self.panel(Kind::Midi) else { return };
        crate::panel::fill(p.item(INPUT), self.midi.devices.iter().map(String::as_str));
        let name = self.midi.input.as_ref().map_or(&self.midi.settings.device, |i| &i.name);
        p.choose(INPUT, self.midi.devices.iter().position(|d| d == name).unwrap_or(usize::MAX));
    }

    fn fill_midi_data(&self) {
        let (Some(p), Some(m)) = (self.panel(Kind::Midi), self.midi.last) else { return };
        p.set(DATA, &format!("{} {} {} {}", m.kind, m.channel, m.number, m.value));
    }

    /// How a link is listed.
    fn link_line(&self, l: &Link) -> String {
        let t = |n| self.texts.get(n);
        let v = num::text;
        let Some(f) = l.feature(&self.midi.features) else { return String::new() };
        let mut s = if l.disabled { format!("*{}: ", t(8289)) } else { String::new() };
        s += &self.feature_text(f);
        if !l.id.is_empty() { s += &format!(" {}", l.id); }
        s += &match l.message {
            CONTROL => format!(" - {} {}", t(8290), l.number),
            NOTE => format!(" - {} {} {}", t(8291), NOTES[l.number.rem_euclid(12) as usize], l.number.div_euclid(12)),
            _ => format!(" - {} {}", self.texts.own("Program", "Программа"), l.number),
        };
        s += &format!(", {} {}", t(8294), l.channel);
        if l.any_channel { s += &format!(" {}", t(8295)); }
        if f.fields != peace_core::midi::Fields::Nothing { s.push(','); }
        if f.fields.low() { s += &format!(" {} {}", t(8296), v(l.low)); }
        if f.fields.high() { s += &format!(" {} {}", t(8297), v(l.high)); }
        if l.delta { s += &format!(" {}", t(8299)); } else if l.positions { s += &format!(" {} {} {} {} & {}", t(8292), v(l.mid), t(8293), v(l.lower), v(l.higher)); }
        if f.fields.step() || l.delta { s += &format!(" {} {}", t(8298), v(l.step)); }
        s
    }

    /// Everything that depends on the links and on the switch.
    fn fill_midi(&self) {
        let Some(p) = self.panel(Kind::Midi) else { return };
        let (on, m) = (self.midi.on, &self.midi);
        p.show_part(ON, on);
        p.show_part(OFF, !on);
        let detect = if m.detecting { (8064, 8066) } else { (8060, 8062) };
        p.set(DETECT, self.texts.get(detect.0));
        p.retip(DETECT, self.texts.get(detect.1));
        p.check_on(DIAL, m.settings.dial);
        for id in [INPUT, RESET, KNOBS, KEYS, STEPWISE, DETECT, DIAL, LINKS] { p.enable(id, on); }
        let top = win::send(p.item(LINKS), LB_GETTOPINDEX, 0, 0);
        p.relist(LINKS, &m.settings.links.iter().map(|l| self.link_line(l)).collect::<Vec<_>>(), m.chosen);
        if m.chosen.is_none_or(|i| i as isize >= top) { win::send(p.item(LINKS), LB_SETTOPINDEX, top.max(0) as usize, 0); }
        if let Some(i) = m.chosen { win::send(p.item(LINKS), LB_SETCURSEL, i, 0); }
        self.fill_link();
    }

    fn fill_link(&self) {
        let Some(p) = self.panel(Kind::Midi) else { return };
        let link = self.midi.chosen.and_then(|i| self.midi.settings.links.get(i));
        let feature = link.and_then(|l| l.feature(&self.midi.features));
        let enable = |id, on| p.enable(id, on && self.midi.on);
        let (Some(l), Some(f)) = (link, feature) else {
            for id in LOW..=ANY_CHANNEL { p.enable(id, false); }
            for id in [LOW, HIGH, STEP, MID, LOWER, HIGHER, PRESET] { p.set(id, ""); }
            for id in [DISABLE, REMOVE] { p.enable(id, false); }
            p.show_part(ENABLE, false);
            p.show_part(DISABLE, true);
            return;
        };
        let positions = f.continuous() && l.positions && !l.delta;
        for (id, v, on) in [
            (LOW, l.low, f.fields.low()), (HIGH, l.high, f.fields.high()), (STEP, l.step, f.fields.step() || l.delta), (MID, l.mid, positions), (LOWER, l.lower, positions), (HIGHER, l.higher, positions),
        ] {
            p.set(id, &if f.fields == peace_core::midi::Fields::Nothing { String::new() } else { num::text(v) });
            enable(id, on);
        }
        for (id, checked, on) in [(DELTA, l.delta, f.continuous()), (POSITIONS, l.positions, f.continuous() && !l.delta), (ANY_CHANNEL, l.any_channel, true)] {
            p.check_on(id, checked);
            enable(id, on);
        }
        p.set(PRESET, &l.id);
        enable(PRESET, f.kind == 60);
        for id in [DISABLE, ENABLE, REMOVE] { enable(id, true); }
        p.show_part(DISABLE, !l.disabled);
        p.show_part(ENABLE, l.disabled);
    }

    /// Changes the chosen link.
    fn change_link(&mut self, change: impl FnOnce(&mut Link)) {
        let Some(l) = self.midi.chosen.and_then(|i| self.midi.settings.links.get_mut(i)) else { return };
        let before = l.clone();
        change(l);
        if *l == before { return self.fill_link(); }
        self.store_midi(&self.midi_file());
        self.fill_midi();
    }

    pub(super) fn midi_closed(&mut self) { self.midi.detecting = false; }

    pub(super) fn midi_event(&mut self, e: Event) {
        if e.kind == Kind::MidiOptions { return self.midi_option(e); }
        let Some(p) = self.panel(Kind::Midi) else { return };
        let checked = p.checked(e.id);
        match (e.id, e.code as u32) {
            (ON, 0) => self.set_midi(false),
            (OFF, 0) => self.set_midi(true),
            (INPUT, CBN_SELCHANGE) => {
                let Some(name) = self.midi.devices.get(p.chosen(INPUT)).cloned() else { return };
                self.midi.settings.device = name;
                self.store_midi(&self.midi_file());
                self.find_midi();
            }
            (RESET, 0) => {
                self.midi.detecting = false;
                self.read_midi();
                self.find_midi();
                self.fill_midi();
                self.tell(self.texts.get(8024));
            }
            (STEPWISE, 0) => {
                p.show_part(KNOBS, !checked);
                p.show_part(KEYS, checked);
            }
            (DETECT, 0) => {
                if self.midi.input.is_none() && self.answers.is_none() { return self.tell(self.texts.get(8070)); }
                self.midi.detecting = !self.midi.detecting;
                self.fill_midi();
            }
            (DIAL, 0) => {
                self.midi.settings.dial = checked;
                self.store_midi(&self.midi_file());
            }
            (LINKS, LBN_SELCHANGE) => {
                self.midi.chosen = p.line(LINKS);
                self.fill_link();
            }
            (LOW | HIGH | STEP | MID | LOWER | HIGHER | PRESET, EN_KILLFOCUS) => {
                let text = p.text(e.id);
                let Some(f) = self.midi.chosen.and_then(|i| self.midi.settings.links.get(i)?.feature(&self.midi.features)) else { return };
                let ((low, high), (least, most)) = f.allowed(&self.state.limits);
                let v = num::parse(&text);
                self.change_link(|l| match e.id {
                    LOW => l.low = v.clamp(low, high),
                    HIGH => l.high = v.clamp(low, high),
                    STEP => l.step = v.clamp(least, most),
                    MID => l.mid = v.clamp(low, high),
                    LOWER => l.lower = v.round().clamp(1.0, 999.0),
                    HIGHER => l.higher = v.round().clamp(1.0, 999.0),
                    _ => l.id = text.trim().to_string(),
                });
            }
            (DELTA, 0) => self.change_link(|l| { l.delta = checked; l.forget(); }),
            (POSITIONS, 0) => self.change_link(|l| l.positions = checked),
            (ANY_CHANNEL, 0) => self.change_link(|l| l.any_channel = checked),
            (DISABLE, 0) => self.change_link(|l| l.disabled = true),
            (ENABLE, 0) => self.change_link(|l| l.disabled = false),
            (REMOVE, 0) => {
                let Some(i) = self.midi.chosen.filter(|i| *i < self.midi.settings.links.len()) else { return };
                self.midi.settings.links.remove(i);
                self.midi.chosen = self.midi.settings.links.len().checked_sub(1).map(|last| i.min(last));
                self.store_midi(&self.midi_file());
                self.fill_midi();
            }
            (OPEN | ADD, 0) => {
                let add = e.id == ADD;
                let Some(file) = self.choose_a_file(self.texts.get(if add { 8238 } else { 8234 }), FILES) else { return };
                if !add { self.load_midi(&file, false); return; }
                match self.read_midi_file(&file) {
                    Ok(s) => {
                        self.midi.settings.links.extend(s.links);
                        self.store_midi(&self.midi_file());
                        self.fill_midi();
                    }
                    Err(e) => self.tell(&format!("{}: {e}", file.display())),
                }
            }
            (NEXT | PREVIOUS, 0) => if let Some(file) = self.midi_neighbour(e.id == NEXT) { self.load_midi(&file, false); },
            (SAVE, 0) => {
                let before = self.midi.file.clone();
                let Some(file) = self.choose_new_file(self.texts.get(8244), FILES, &before) else { return };
                self.store_midi(&file);
                self.name_midi_file(file.display().to_string());
            }
            (CLEAR, 0) => if self.ask_yes(self.texts.get(8254)) {
                self.midi.settings.links.clear();
                self.midi.chosen = None;
                self.name_midi_file(String::new());
                self.store_midi(&self.midi_file());
                self.fill_midi();
            },
            (OPTIONS, 0) => self.open_midi_options(),
            (HELP, 0) => self.help("midi.htm"),
            _ => {}
        }
    }

    // ------------------------------------------------------------ general settings

    fn osd_setting(&self, key: &str, default: f64) -> f64 { skin::look().setting("OSD", key).map_or_else(|| self.state.settings.number("OSD", key, default), num::parse) }

    /// Colours belong to the theme as long as one is installed that has them.
    fn store_osd(&mut self, key: &str, value: f64) {
        let theme = skin::theme_folder(&self.state.store.dir).join("theme.ini");
        if skin::look().setting("OSD", key).is_some() {
            if self.state.allowed() { self.state.store.set_file(&theme, "OSD", key, &num::text(value)); }
            skin::choose(Look::new(&self.state.settings, &self.state.store.dir));
        } else { self.state.remember("OSD", key, &num::text(value)); }
        self.osd = None;
    }

    pub fn open_midi_options(&mut self) {
        self.open_panel(Kind::MidiOptions, self.texts.get(9000), (450, 415), |a, p| {
            const HEIGHT: i32 = 415;
            const ROW: i32 = 35;
            let t = |n| a.texts.get(n);
            let button = |n| (p.width(t(n)) + 10).max(88);
            let column = [9010, 9045, 9050, 9060].map(|n| p.width(t(n)) + 5).into_iter().chain([9070, 9075, 9080, 9085].map(|n| p.width(t(n)) + 14)).max().unwrap_or(0).max(150);
            let x = 2 * M + column;
            let list = [9047, 9049].map(|n| p.width(t(n))).into_iter().chain([p.width(&a.texts.with(9048, SHORT))]).max().unwrap_or(0) + 30;
            let width = [450, x + list + M, 2 * M + 18 + p.width(t(9055)).max(p.width(t(9065)))].into_iter().max().unwrap_or(450);
            p.widen(width);
            let edit = |id, y, n: u16, v: f64, unit: &str| {
                p.label(0, M, y + 3, 0, t(n));
                p.edit(id, x, y, 70, &num::text(v), t(n + 1));
                p.label(0, x + 75, y + 3, 0, unit);
            };
            let y = |row| 20 + ROW * row;
            edit(PAUSE, y(0), 9010, a.state.settings.number(S, "Detection Cool Down Delay", 1500.0), "ms");
            p.label(0, M, y(1) + 3, 0, t(9045));
            p.combo(WHEN, x, y(1), width - x - M, &[t(9047), &a.texts.with(9048, SHORT), t(9049)], (a.state.settings.number(S, "Show OSD", 2.0) as usize).min(2), t(9046));
            edit(DELAY, y(2), 9050, a.osd_setting("Show Delay", 1000.0), "ms");
            p.check(BORDER, M, y(3), t(9055), t(9056), a.osd_setting("Show Border", 1.0) == 1.0);
            edit(SIZE, y(4), 9060, a.osd_setting("Font Size", 15.0), t(9062));
            p.check(OWN_COLORS, M, y(5), t(9065), t(9066), a.osd_setting("Own Colors", 1.0) == 1.0);
            for (i, (_, _, n)) in OSD_COLORS.into_iter().enumerate() {
                p.button(COLORS + i as u16, M, y(6 + i as i32), column, t(n), t(n + 1));
                p.field(FIELDS + i as u16, (x, y(6 + i as i32), 25, 25), true, t(n + 1));
            }
            p.button(DEFAULTS, M, HEIGHT - 35, button(9110), t(9110), t(9111));
            p.button(2, width - M - button(9100), HEIGHT - 35, button(9100), t(9100), t(9101));
        });
        self.fill_osd_colors();
    }

    fn fill_osd_colors(&self) {
        let Some(p) = self.panel(Kind::MidiOptions) else { return };
        let own = self.osd_setting("Own Colors", 1.0) == 1.0;
        for (i, (key, default, _)) in OSD_COLORS.into_iter().enumerate() {
            p.show_in(FIELDS + i as u16, Shown::Color(self.osd_setting(key, default as f64) as u32));
            for id in [COLORS, FIELDS] { p.enable(id + i as u16, own); }
        }
    }

    fn midi_option(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::MidiOptions) else { return };
        let checked = p.checked(e.id);
        let v = if matches!(e.id, PAUSE | DELAY | SIZE) { num::parse(&p.text(e.id)).round() } else { 0.0 };
        match (e.id, e.code as u32) {
            (PAUSE, EN_KILLFOCUS) => {
                let v = num::text(v.clamp(0.0, 9999.0));
                p.set(PAUSE, &v);
                self.state.remember(S, "Detection Cool Down Delay", &v);
            }
            (WHEN, CBN_SELCHANGE) => { let i = p.chosen(WHEN).to_string(); self.state.remember(S, "Show OSD", &i); }
            (DELAY | SIZE, EN_KILLFOCUS) => {
                let (key, v) = if e.id == DELAY { ("Show Delay", v.clamp(100.0, 9999.0)) } else { ("Font Size", v.clamp(5.0, 99.0)) };
                p.set(e.id, &num::text(v));
                self.store_osd(key, v);
            }
            (BORDER, 0) => self.store_osd("Show Border", checked as u8 as f64),
            (OWN_COLORS, 0) => {
                self.store_osd("Own Colors", checked as u8 as f64);
                self.fill_osd_colors();
            }
            (id, 0) if (COLORS..COLORS + 4).contains(&id) || (FIELDS..FIELDS + 4).contains(&id) => {
                let (key, default, _) = OSD_COLORS[(id % 10) as usize];
                let Some(c) = self.choose_color(self.osd_setting(key, default as f64) as u32) else { return };
                self.store_osd(key, c as f64);
                self.fill_osd_colors();
            }
            (DEFAULTS, 0) => {
                if !self.ask_yes(self.texts.get(9112)) { return; }
                self.state.remember(S, "Detection Cool Down Delay", "2000");
                self.state.remember(S, "Show OSD", "2");
                for (key, v) in [("Show Delay", 2000.0), ("Show Border", 1.0), ("Font Size", 15.0), ("Own Colors", 0.0)].into_iter().chain(OSD_COLORS.map(|c| (c.0, c.1 as f64))) { self.store_osd(key, v); }
                let Some(p) = self.panel(Kind::MidiOptions) else { return };
                for (id, v) in [(PAUSE, "2000"), (DELAY, "2000"), (SIZE, "15")] { p.set(id, v); }
                p.choose(WHEN, 2);
                p.check_on(BORDER, true);
                p.check_on(OWN_COLORS, false);
                self.fill_osd_colors();
            }
            _ => {}
        }
    }
}

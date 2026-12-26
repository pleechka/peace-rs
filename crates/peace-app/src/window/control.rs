//! Control by other programs, the way Peace offers it: messages to a hidden window with a known name,
//! or a small file in the folder of the configurations. The numbers and answers are those of Peace.
use super::*;
use crate::{audio::peaks, panel::Kind};
use peace_core::ini::Ini;
use std::path::Path;
use windows::Win32::{Storage::FileSystem::{FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_FILE_NAME}, System::Threading::{WaitForSingleObject, INFINITE}};

const TITLE: PCWSTR = w!("Peace window messages");
const FILE: &str = "Peace runtime control.ini";
/// The file may be there.
pub(super) const WISH: u32 = WM_APP + 14;

const DONE: isize = 1;
/// It was like that before.
const ALREADY: isize = 2;
const NOT_NOW: isize = -2;
const BUSY: isize = -4;
const UNKNOWN: isize = -5;
const MISSING: isize = -6;

/// The two sides of a switch.
fn side(first: bool) -> isize { if first { 1 } else { 2 } }

/// Opens the window for messages. It belongs to the window of the program and goes with it.
pub fn listen(app: HWND, title: PCWSTR) -> HWND {
    const CLASS: PCWSTR = w!("PeaceRsControl");
    win::register(CLASS, Some(procedure), HICON::default());
    // SAFETY: plain window calls. The window of the program is destroyed later than what it owns.
    unsafe {
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, title, WS_POPUP, 0, 0, 0, 0, Some(app), None, Some(win::instance()), None).unwrap_or_default();
        SetWindowLongPtrW(h, GWLP_USERDATA, app.0 as isize);
        h
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let app = HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _);
    let answer = match msg {
        WM_COPYDATA => {
            let Some(copy) = (l.0 as *const COPYDATASTRUCT).as_ref() else { return LRESULT(-7) };
            if copy.cbData == 0 { return LRESULT(-8); }
            if copy.lpData.is_null() { return LRESULT(-9); }
            // Windows copied exactly this many bytes for the time of the message, on any address.
            let bytes = std::slice::from_raw_parts(copy.lpData as *const u8, copy.cbData as usize);
            let name: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_ne_bytes(*b)).take_while(|c| *c != 0).collect();
            with(app, |a| a.perform_named(w.0, copy.dwData, String::from_utf16_lossy(&name).trim()))
        }
        _ => match msg.checked_sub(WM_APP) {
            Some(group @ (0..=7 | 20..=22 | 101..=199)) => with(app, |a| a.perform(group, w.0, l.0)),
            _ => return DefWindowProcW(h, msg, w, l),
        },
    };
    // The program may have been told to end.
    if answer.is_some() { after(app); }
    LRESULT(answer.unwrap_or(BUSY))
}

/// Waits for the file in a thread of its own. It sleeps until a file appears in or leaves the folder.
fn wait_for_file(app: HWND, folder: &Path) {
    let (app, folder) = (app.0 as isize, HSTRING::from(folder.as_os_str()));
    let _ = std::thread::Builder::new().name("control".into()).spawn(move || {
        // SAFETY: the handle is valid until the process ends, and so is the thread.
        unsafe {
            let Ok(change) = FindFirstChangeNotificationW(&folder, false, FILE_NOTIFY_CHANGE_FILE_NAME) else { return };
            while WaitForSingleObject(change, INFINITE) == WAIT_OBJECT_0 {
                // The file is written key by key.
                std::thread::sleep(Duration::from_millis(200));
                win::post(HWND(app as _), WISH, 0, 0);
                if FindNextChangeNotification(change).is_err() { return; }
            }
        }
    });
}

impl App {
    pub(super) fn listen(&mut self) {
        if !self.state.store.live { return; }
        listen(self.hwnd, TITLE);
        wait_for_file(self.hwnd, &self.state.store.folder);
        self.read_wish();
    }

    /// Does what the file says and deletes it.
    pub fn read_wish(&mut self) {
        let file = self.state.store.folder.join(FILE);
        let Ok(bytes) = std::fs::read(&file) else { return };
        if !self.state.allowed() { return; }
        let ini = Ini::parse(&peace_core::ini::decode(&bytes));
        let read = |key| ini.get("General", key).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        let (name, show) = (read("Selected Configuration"), read("Show Main GUI").map(|v| num::parse(&v)));
        if name.is_none() && show.is_none() { return; }
        let _ = std::fs::remove_file(&file);
        let name = name.filter(|n| self.state.presets.contains(n));
        if let Some(n) = &name { self.activate(n); }
        match (show, self.visible()) {
            (Some(1.0), false) => self.reveal(),
            (Some(0.0), true) if name.is_none() => self.hide(),
            (Some(-1.0), false) => if let Some(n) = &name { self.tray_note(n); },
            _ => {}
        }
    }

    /// The configuration with this number.
    pub(super) fn numbered(&self, number: isize) -> Option<String> {
        if number <= 0 { return None; }
        self.state.presets.iter().find(|p| self.state.store.number(p) == number).cloned()
    }

    /// `how`: 1 shows the windows, 2 hides them.
    fn choose_named(&mut self, name: Option<String>, how: usize) -> isize {
        let Some(name) = name else { return MISSING };
        self.activate(&name);
        match how {
            1 => self.reveal(),
            2 if self.visible() => self.hide(),
            _ => {}
        }
        if !self.visible() { self.tray_note(&name); }
        DONE
    }

    /// What needs a name: choosing (0 to 2), saving (3) and the device (10).
    pub fn perform_named(&mut self, what: usize, number: usize, name: &str) -> isize {
        if self.panel(Kind::Settings).is_some() { return NOT_NOW; }
        if name.is_empty() { return -10; }
        self.finish_edit();
        match what {
            0..=2 => self.choose_named(self.state.presets.iter().find(|p| p.to_lowercase() == name.to_lowercase()).cloned(), what),
            3 => {
                if !State::can_save(name) || !self.state.allowed() { return MISSING; }
                self.state.config.id = if number == 0 { String::new() } else { number.to_string() };
                self.store_as(name)
            }
            10 => {
                let guid = name.trim_matches(['{', '}']);
                let found = if name.eq_ignore_ascii_case("All devices") { Some(Default::default()) } else {
                    let all = self.audio.devices.lock().unwrap();
                    all.iter().find(|d| d.name.to_lowercase().starts_with(&name.to_lowercase()) || d.guid.trim_matches(['{', '}']).eq_ignore_ascii_case(guid)).map(|d| (d.name.clone(), d.guid.clone()))
                };
                let Some((device, guid)) = found else { return MISSING };
                self.use_device(device, guid);
                DONE
            }
            _ => UNKNOWN,
        }
    }

    fn store_as(&mut self, name: &str) -> isize {
        let key = self.state.keys.get(name).cloned();
        let result = self.state.save_as(name, key.as_deref());
        let done = result.is_ok();
        self.after_file(name, result);
        if done { DONE } else { MISSING }
    }

    /// Everything else. `group` tells what it is about, `what` is the action.
    pub fn perform(&mut self, group: u32, what: usize, value: isize) -> isize {
        let settings = self.panel(Kind::Settings).is_some();
        if group == 0 {
            return match what {
                0 => side(!settings),
                1 => { self.close(); side(!settings) }
                2 if !settings => ALREADY,
                2 => {
                    if value == 1 { self.save_settings(); } else { self.close_panel(Kind::Settings); }
                    DONE
                }
                3 if settings => ALREADY,
                3 => { self.click(id::SETTINGS); DONE }
                _ => UNKNOWN,
            };
        }
        if settings { return NOT_NOW; }
        self.finish_edit();
        // Programs with 32 bits have negative values with 32 bits.
        let v = value as i32 as f64;
        match group {
            1 => self.perform_window(what),
            2 => self.perform_preset(what, value as i32 as isize),
            3 => {
                let on = self.state.on;
                let wanted = match what { 0 => true, 1 => false, 2 => !on, 3 => return side(on), _ => return UNKNOWN };
                if wanted == on { return ALREADY; }
                self.click(if on { id::SWITCH_ON } else { id::SWITCH_OFF });
                // Peace has the same answer for both when switching off.
                if what == 2 { side(!on) } else if wanted { DONE } else { ALREADY }
            }
            4 => self.perform_volume(what, v),
            5 => self.perform_preamp(what, v),
            6 => self.perform_effect(what, v),
            7 => match what {
                0 => { self.use_device(String::new(), String::new()); DONE }
                1 => { self.configurator(); DONE }
                _ => UNKNOWN,
            },
            20 => self.perform_speaker(what, value),
            21 => {
                let now = self.state.speaker().preamp;
                let new = match what { 0 => v, 1 => v / 1000.0, 2 => now + v, 3 => now + v / 1000.0, 4 => return now as isize, 5 => return (now * 1000.0).round() as isize, _ => return UNKNOWN };
                self.state.set_preamp(new, true);
                self.fill_speaker();
                self.changed();
                DONE
            }
            22 => self.perform_sliders(what, v),
            101.. => self.perform_slider(group as usize - 101, what, v),
            _ => -3,
        }
    }

    fn perform_window(&mut self, what: usize) -> isize {
        let (seen, tray) = (self.visible(), self.tray_active());
        match what {
            0 => { self.reveal(); if seen { ALREADY } else { DONE } }
            1 | 2 if !tray && seen => 3,
            1 if !seen => ALREADY,
            1 => { self.hide(); DONE }
            2 => { self.toggle(); side(!seen) }
            3 => side(seen),
            4 | 5 if self.small == (what == 4) => ALREADY,
            4 | 5 => { self.click(id::SMALL); DONE }
            6 => { self.click(id::SMALL); side(!self.small) }
            7 => side(!self.small),
            8 | 9 if self.wide_list == (what == 9) => ALREADY,
            8 | 9 => { self.click(id::WIDE_LIST); DONE }
            10 => { self.click(id::WIDE_LIST); side(!self.wide_list) }
            11 => side(!self.wide_list),
            _ => UNKNOWN,
        }
    }

    fn perform_preset(&mut self, what: usize, number: isize) -> isize {
        match what {
            0..=2 => self.choose_named(self.numbered(number), what),
            3 => {
                let name = self.state.selected.clone();
                if name.is_empty() || !self.state.allowed() { return MISSING; }
                self.store_as(&name)
            }
            4 => {
                self.state.config.id = if number > 0 { number.to_string() } else { String::new() };
                self.save_later();
                DONE
            }
            5 => match num::parse(&self.state.config.id) as isize { 0 => MISSING, n => n },
            10..=13 => {
                let Some(name) = self.numbered(number) else { return MISSING };
                if what == 13 { return self.state.auto.key(&name).map_or(-7, |on| *on as isize + 1); }
                let on = self.switch_beside(&name, match what { 10 => Some(true), 11 => Some(false), _ => None });
                match on { None => -7, Some(on) if what == 12 => on as isize + 1, _ => DONE }
            }
            20 => {
                let set = self.state.sets.iter().find(|s| number > 0 && num::parse(&s.1.id) as isize == number).map(|s| s.0.clone());
                if set.is_some_and(|s| self.activate_set(&s)) { DONE } else { MISSING }
            }
            _ => UNKNOWN,
        }
    }

    fn perform_volume(&mut self, what: usize, v: f64) -> isize {
        if !self.setting("Show Peak Meter", 1.0) { return MISSING; }
        if matches!(what, 3 | 4 | 9) {
            let Some((peak, channels)) = peaks() else { return -7 };
            return match what {
                3 => (peak * 100.0) as isize,
                4 => match (v as usize).checked_sub(1).and_then(|i| channels.get(i)) { Some(p) => (p * 100.0).round() as isize, None => -10 },
                _ => channels.len() as isize,
            };
        }
        if let 10..=13 = what {
            let open = self.panel(Kind::Meters).is_some();
            match what {
                10 | 11 if open == (what == 10) => return ALREADY,
                13 => return side(open),
                _ if open => self.close_panel(Kind::Meters),
                _ => self.open_meters(),
            }
            return if what == 12 { side(!open) } else { DONE };
        }
        let Some((volume, muted)) = self.volume else { return -8 };
        match what {
            0 | 1 => {
                let new = (if what == 0 { v } else { volume as f64 + v }).clamp(0.0, 100.0);
                self.audio.tell(Command::Volume(new as f32 / 100.0));
                // The next message may come before Windows tells about this one.
                self.volume = Some((new as u32, muted));
                self.fill_volume();
                DONE
            }
            2 => volume as isize,
            5 | 6 if muted == (what == 5) => ALREADY,
            5..=7 => {
                self.audio.tell(Command::Mute(!muted));
                self.volume = Some((volume, !muted));
                self.fill_volume();
                if what == 7 { side(!muted) } else { DONE }
            }
            8 => side(muted),
            _ => UNKNOWN,
        }
    }

    fn perform_preamp(&mut self, what: usize, v: f64) -> isize {
        let now = self.state.config.speakers[0].preamp;
        let muted = self.state.muted;
        let new = match what {
            0 => v,
            1 => v / 1000.0,
            2 => now + v,
            3 => now + v / 1000.0,
            4 => return now as isize,
            5 => return (now * 1000.0).round() as isize,
            6 | 7 if muted == (what == 6) => return ALREADY,
            6..=8 => {
                self.click(if muted { id::SPEAKER_OFF } else { id::SPEAKER_ON });
                return if what == 8 { side(!muted) } else { DONE };
            }
            9 => return side(muted),
            _ => return UNKNOWN,
        };
        if self.state.set_main_preamp(new) {
            self.fill_speaker();
            self.changed();
        }
        DONE
    }

    fn perform_effect(&mut self, what: usize, v: f64) -> isize {
        let open = self.panel(Kind::Effects).is_some();
        match what {
            0 if open => return ALREADY,
            1 if !open => return ALREADY,
            3 => return side(open),
            0..=2 => {
                if open { self.close_panel(Kind::Effects); } else { self.open_effects(); }
                return if what == 2 { side(!open) } else { DONE };
            }
            _ => {}
        }
        let e = &mut self.state.config.effects;
        let hundredths = |v: f64| (v * 100.0).round() / 100.0;
        let gain = |v: f64| hundredths(v).clamp(-20.0, 20.0);
        let fives = |v: f64, low: f64, high: f64| ((v.clamp(low, high) / 5.0).round() * 5.0).clamp(low, high);
        // A switch that is set to a value, or that is there already.
        let set = |to: &mut f64, v: f64| if *to == v { ALREADY } else { *to = v; DONE };
        let upmix = |e: f64| match e as i32 { 0 => 1, 1 => 3, _ => 2 };
        let downmix = |a: f64, b: f64| if a == 1.0 { 2 } else if b == 1.0 { 3 } else { 1 };
        let answer = match what {
            4 => { e.bass_gain = gain(v); DONE }
            5 => { e.bass_gain = gain(v / 1000.0); DONE }
            6 => { e.bass_gain = gain(e.bass_gain + v); DONE }
            7 => { e.bass_gain = gain(e.bass_gain + v / 1000.0); DONE }
            8 => return e.bass_gain as isize,
            9 => return (e.bass_gain * 1000.0).round() as isize,
            10 => { e.bass_freq = fives(v, 1.0, 10_000.0); DONE }
            11 => { e.bass_freq = fives(e.bass_freq + v, 1.0, 10_000.0); DONE }
            12 => return e.bass_freq as isize,
            13 | 14 => set(&mut e.bass_target, (what - 13) as f64),
            15 => { e.bass_target = 1.0 - e.bass_target; e.bass_target as isize + 1 }
            16 => return e.bass_target as isize + 1,
            17 => { e.treble_gain = gain(v); DONE }
            18 => { e.treble_gain = gain(v / 1000.0); DONE }
            19 => { e.treble_gain = gain(e.treble_gain + v); DONE }
            20 => { e.treble_gain = gain(e.treble_gain + v / 1000.0); DONE }
            21 => return e.treble_gain as isize,
            22 => return (e.treble_gain * 1000.0).round() as isize,
            23 => { e.treble_freq = fives(v, 500.0, 20_000.0); DONE }
            24 => { e.treble_freq = fives(e.treble_freq + v, 500.0, 20_000.0); DONE }
            25 => return e.treble_freq as isize,
            26 => set(&mut e.upmix, 0.0),
            27 => set(&mut e.upmix, 2.0),
            28 => set(&mut e.upmix, 1.0),
            29 => { e.upmix = match e.upmix as i32 { 0 => 2.0, 1 => 0.0, _ => 1.0 }; upmix(e.upmix) }
            30 => return upmix(e.upmix),
            31 | 32 => set(&mut e.upmix_way, (what - 31) as f64),
            33 => { e.upmix_way = 1.0 - e.upmix_way; e.upmix_way as isize + 1 }
            34 => return e.upmix_way as isize + 1,
            35..=38 => {
                let now = downmix(e.downmix_51, e.downmix_71);
                let new = if what == 38 { now % 3 + 1 } else { what as isize - 34 };
                if new == now { return ALREADY; }
                (e.downmix_51, e.downmix_71) = ((new == 2) as i32 as f64, (new == 3) as i32 as f64);
                if what == 38 { new } else { DONE }
            }
            39 => return downmix(e.downmix_51, e.downmix_71),
            40 | 41 => set(&mut e.downmix_way, (what - 40) as f64),
            42 => { e.downmix_way = 1.0 - e.downmix_way; e.downmix_way as isize + 1 }
            43 => return e.downmix_way as isize + 1,
            44 => { e.crossfeed = (v / 100.0).clamp(0.0, 1.0); DONE }
            45 => { e.crossfeed = (e.crossfeed + v / 100.0).clamp(0.0, 1.0); DONE }
            46 => return ((e.crossfeed - 0.5) * 200.0).round() as isize,
            47..=49 => set(&mut e.crossfeed_simulation, (what - 47) as f64),
            50 => { e.crossfeed_simulation = (e.crossfeed_simulation + 1.0) % 3.0; e.crossfeed_simulation as isize + 1 }
            51 => return e.crossfeed_simulation as isize + 1,
            _ => return UNKNOWN,
        };
        if answer != ALREADY || matches!(what, 15 | 29 | 33 | 38 | 42 | 50) { self.effect_changed(); }
        answer
    }

    fn perform_speaker(&mut self, what: usize, value: isize) -> isize {
        match what {
            0 => {
                let Some(i) = usize::try_from(value - 1).ok().filter(|i| *i < self.state.config.speakers.len()) else { return MISSING };
                if self.state.speaker == i { return ALREADY; }
                self.state.speaker = i;
                self.fill_speakers();
                self.show_speaker();
                DONE
            }
            1 => self.state.speaker as isize + 1,
            2..=21 => {
                let part = match what / 2 { 1 => "all", n => EFFECT_PARTS[n - 2] };
                let now = &self.state.speaker().targets;
                let has = now.split(' ').any(|t| t == part);
                if what % 2 == 1 { return side(has); }
                if has == (value == 1) { return ALREADY; }
                let parts: Vec<&str> = EFFECT_PARTS.into_iter().filter(|p| if *p == part { !has } else { now.split(' ').any(|t| t == *p) }).collect();
                // Without any part it is about all of them.
                let new = if part == "all" || parts.is_empty() { "all".to_string() } else { parts.join(" ") };
                if new == *now { return ALREADY; }
                self.state.current().targets = new;
                self.state.edited();
                self.fill_speakers();
                self.changed();
                DONE
            }
            _ => UNKNOWN,
        }
    }

    fn perform_sliders(&mut self, what: usize, v: f64) -> isize {
        let shown = self.state.shown;
        match what {
            0..=3 | 6 | 7 => for i in 0..shown { self.slide_by(i, what, v); },
            4 => self.click(id::EXPAND),
            5 => self.click(id::COMPRESS),
            8 => {
                let Some(filter) = filter_choice(v) else { return MISSING };
                for i in 0..shown {
                    let b = &mut self.state.current().bands[i];
                    match filter { Some(f) => b.set_filter(f), None => b.disabled = true }
                }
                self.after_shape();
            }
            9 | 10 if self.state.speaker().graphic_eq == (what == 10) => return ALREADY,
            9..=11 => {
                self.click(if self.state.speaker().graphic_eq { id::GEQ_ON } else { id::GEQ_OFF });
                if what == 11 { return side(!self.state.speaker().graphic_eq); }
            }
            12 => return side(!self.state.speaker().graphic_eq),
            13 => return shown as isize,
            14 | 15 => {
                self.click(if what == 14 { id::MORE } else { id::LESS });
                if self.state.shown == shown { return UNKNOWN; }
            }
            _ => return UNKNOWN,
        }
        if matches!(what, 0..=3 | 6 | 7) { self.after_shape(); }
        DONE
    }

    /// The gain (0 to 3) or the quality (6 and 7) of a slider.
    fn slide_by(&mut self, i: usize, what: usize, v: f64) {
        let gain = self.state.speaker().bands[i].gain;
        match what {
            0 => self.state.set_gain(i, v, true),
            1 => self.state.set_gain(i, v / 1000.0, true),
            2 => self.state.set_gain(i, gain + v, true),
            3 => self.state.set_gain(i, gain + v / 1000.0, true),
            _ => {
                let b = &mut self.state.current().bands[i];
                let q = v / 1000.0 + if what == 7 { b.q } else { 0.0 };
                b.q = edit::quality(b.filter, (q * 100.0).round() / 100.0);
            }
        }
    }

    fn perform_slider(&mut self, i: usize, what: usize, v: f64) -> isize {
        if i >= self.state.shown { return MISSING; }
        let highest = self.state.limits.max_freq;
        let b = self.state.speaker().bands[i];
        match what {
            0..=3 => self.slide_by(i, what, v),
            4 => return b.gain as isize,
            5 => return (b.gain * 1000.0).round() as isize,
            6 | 7 => self.state.current().bands[i].freq = (v + if what == 7 { b.freq } else { 0.0 }).clamp(1.0, highest),
            8 => return b.freq as isize,
            9 | 10 => self.slide_by(i, what - 3, v),
            11 => return (b.q * 1000.0).round() as isize,
            12 | 13 if b.disabled == (what == 13) => return ALREADY,
            12..=14 => self.state.current().bands[i].disabled = !b.disabled,
            15 => return side(!b.disabled),
            16 => {
                let Some(Some(f)) = filter_choice(v) else { return -7 };
                if b.filter == f { return ALREADY; }
                self.state.current().bands[i].set_filter(f);
            }
            17 => return b.filter as isize + 1,
            _ => return UNKNOWN,
        }
        self.state.edited();
        self.after_band(i);
        if what == 14 { side(b.disabled) } else { DONE }
    }
}

/// Filters are counted from 1; 0 switches a slider off.
fn filter_choice(v: f64) -> Option<Option<Filter>> {
    if v == 0.0 { return Some(None); }
    Filter::ALL.get((v as usize).checked_sub(1)?).copied().map(Some)
}

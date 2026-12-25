//! The levels of all channels, and what switches the sound off when it gets too loud.
use super::*;
use crate::{audio::Force, panel::{Event, Kind, Panel, RESIZED, SCROLL}};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_FORCE24HOURFORMAT};

pub mod meters_id {
    /// The bars, lights and names of the channels.
    pub const BARS: u16 = 100;
    pub const QUIET: u16 = 110;
    pub const LOUD: u16 = 120;
    pub const NAMES: u16 = 130;

    pub const ON: u16 = 101;
    pub const OFF: u16 = 102;
    pub const LIMIT: u16 = 103;
    pub const LIMIT_TEXT: u16 = 104;
    pub const FLASH: u16 = 105;
    pub const NOTE: u16 = 106;
    pub const FLASH_TRAY: u16 = 107;
    pub const OSD: u16 = 108;
    pub const LISTENER: u16 = 109;
    pub const LISTENER_NAME: u16 = 110;
    pub const INPUT: u16 = 111;
    pub const INCLUDE: u16 = 112;
    pub const LAST: u16 = 113;
    pub const HELP: u16 = 114;
    /// Speaker, muted speaker, slider and percentage of the two other devices.
    pub const OTHERS: u16 = 120;
}
use meters_id::*;

const S: &str = "Forced Muting";
const ROWS: usize = 8;
const ROW: i32 = 16;
const M: i32 = 15;
const NARROWEST: i32 = 150;
/// The switches with their names in Peace's settings and their first values.
const CHECKS: [(u16, &str, f64); 5] = [(FLASH, "Flash Taskbar", 1.0), (NOTE, "Tray Message", 1.0), (FLASH_TRAY, "Flash Tray", 0.0), (OSD, "Show OSD", 0.0), (LISTENER, "Secondary Device", 0.0)];

#[derive(Default)]
pub struct Muting {
    /// The sound is off because it was too loud.
    pub forced: bool,
    /// The icon in the notification area shows its other side.
    pub blink: bool,
    /// Volume and mute state of the other devices.
    pub others: [Option<(u32, bool)>; crate::audio::OTHERS],
}

/// The time and the date the way the user's Windows writes them.
fn now() -> (String, String) {
    let mut text = [[0u16; 80]; 2];
    // SAFETY: both calls get buffers with their lengths.
    let (t, d) = unsafe { (GetTimeFormatEx(PCWSTR::null(), TIME_FORCE24HOURFORMAT, None, w!("HH':'mm':'ss"), Some(&mut text[0])), GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut text[1]), PCWSTR::null())) };
    let read = |t: &[u16], n: i32| String::from_utf16_lossy(&t[..(n - 1).max(0) as usize]);
    (read(&text[0], t), read(&text[1], d))
}

impl App {
    // ------------------------------------------------------------ all channels

    pub fn open_meters(&mut self) {
        let width = (self.state.settings.number("General", "Peak Meters Width", 310.0) as i32).clamp(20, 4000);
        self.open_panel(Kind::Meters, self.texts.get(554), (width + 90, ROW * ROWS as i32), |a, p| {
            for i in 0..ROWS as u16 {
                let y = ROW * i as i32;
                p.add(BARS + i, level::CLASS, (0, y, width, ROW), 0, 0, Font::Normal, "", "");
                for (id, name) in [(QUIET, "nopeak"), (LOUD, "peak")] { p.image(id + i, (width, y, ROW, ROW), a.pictures.get(name), "", false); }
                p.show_part(LOUD + i, false);
                p.label(NAMES + i, width + ROW, y + 1, 0, a.texts.get(161 + i));
            }
        });
        // The device tells how many of them it has.
        self.show_channels(2);
        self.measure_channels();
    }

    fn names_width(&self, p: &Panel, count: usize) -> i32 {
        ROW + (0..count as u16).map(|i| p.width(self.texts.get(161 + i))).max().unwrap_or(0)
    }

    pub(super) fn show_channels(&self, count: usize) {
        let Some(p) = self.panel(Kind::Meters) else { return };
        let count = count.clamp(1, ROWS);
        for i in 0..ROWS { for id in [BARS, NAMES] { p.show_part(id + i as u16, i < count); } }
        for i in 0..ROWS { p.show_part(QUIET + i as u16, i < count); p.show_part(LOUD + i as u16, false); }
        let names = self.names_width(p, count);
        p.at_least((NARROWEST.max(names + 20), ROW * count as i32));
        p.size((win::client(p.item(BARS)).right + names, ROW * count as i32));
        self.place_channels();
    }

    fn place_channels(&self) {
        let Some(p) = self.panel(Kind::Meters) else { return };
        let count = (win::client(p.hwnd).bottom / ROW).clamp(1, ROWS as i32) as usize;
        let width = (win::client(p.hwnd).right - self.names_width(p, count)).max(20);
        if width == win::client(p.item(BARS)).right { return; }
        for i in 0..ROWS as u16 {
            let y = ROW * i as i32;
            p.place(BARS + i, (0, y, width, ROW));
            for id in [QUIET, LOUD] { p.place(id + i, (width, y, ROW, ROW)); }
            p.place(NAMES + i, (width + ROW, y + 1, p.width(self.texts.get(161 + i)), 15));
        }
        self.measure_channels();
    }

    fn measure_channels(&self) {
        let Some(p) = self.panel(Kind::Meters) else { return };
        self.audio.tell(Command::Meters((0..ROWS as u16).map(|i| p.item(BARS + i).0 as isize).collect(), level::span(win::client(p.item(BARS)).right)));
    }

    pub(super) fn channel_clips(&self, i: usize, on: bool) {
        let Some(p) = self.panel(Kind::Meters).filter(|_| i < ROWS) else { return };
        p.show_part(LOUD + i as u16, on);
        p.show_part(QUIET + i as u16, !on);
    }

    pub(super) fn meters_closed(&mut self) {
        self.audio.tell(Command::Meters(Vec::new(), 0));
        let Some(width) = self.panel(Kind::Meters).map(|p| win::client(p.item(BARS)).right) else { return };
        self.state.remember("General", "Peak Meters Width", &width.to_string());
    }

    // ------------------------------------------------------------ forced muting

    fn muting(&self, key: &str, default: f64) -> f64 { self.state.settings.number(S, key, default) }

    /// Tells the thread that watches the sound what to do.
    pub(super) fn arm(&self) {
        self.audio.tell(Command::Force(Force {
            on: self.muting("Enabled", 0.0) == 1.0 && self.setting("Show Peak Meter", 1.0),
            limit: self.muting("Volume", 90.0) as f32,
            listener: self.muting("Secondary Device", 0.0) == 1.0,
            include: self.state.settings.string(S, "Include Device").trim_matches(['{', '}']).to_string(),
        }));
    }

    /// The lights beside the volume bar and the word below it.
    pub(super) fn fill_forced(&self) {
        let on = self.muting("Enabled", 0.0) == 1.0;
        self.show(id::FORCED, on && self.muting.forced);
        self.show(id::NOT_FORCED, on && !self.muting.forced);
        let muted = self.volume.is_some_and(|v| v.1);
        self.set(id::MUTED_LABEL, if muted { self.texts.get(if self.muting.forced { 581 } else { 580 }) } else { "" });
    }

    /// The sound was just switched off.
    pub fn forced(&mut self) {
        self.muting.forced = true;
        crate::log::write("Forced muting");
        let (time, date) = now();
        self.state.remember(S, "Last Time", &time);
        self.state.remember(S, "Last Date", &date);
        if let Some(p) = self.panel(Kind::ForceMute) { p.set(LAST, &self.last_forced()); }
        self.fill_forced();
        if self.muting("Tray Message", 1.0) == 1.0 { self.tell_tray(self.texts.get(5882)); }
        if self.answers.is_some() { return; }
        // SAFETY: plain window calls.
        unsafe {
            if self.muting("Flash Taskbar", 1.0) == 1.0 {
                let _ = FlashWindowEx(&FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: self.hwnd, dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG, uCount: 10, dwTimeout: 0 });
            }
            if self.muting("Flash Tray", 0.0) == 1.0 { SetTimer(Some(self.hwnd), BLINK_TIMER, 500, None); }
            if self.muting("Show OSD", 0.0) == 1.0 && GetForegroundWindow() != self.hwnd {
                let text = self.texts.get(5882).to_string();
                self.message_on_screen(&text, "", false, Some(5000));
            }
        }
    }

    pub(super) fn blink(&mut self) {
        self.muting.blink = self.muting.forced && !self.muting.blink;
        // SAFETY: a timer of this window.
        if !self.muting.forced { unsafe { let _ = KillTimer(Some(self.hwnd), BLINK_TIMER); } }
        self.update_tray();
    }

    /// The user switched the sound on again, so the other devices follow.
    pub fn end_forced(&mut self) {
        if !std::mem::take(&mut self.muting.forced) { return; }
        for i in 0..self.muting.others.len() { self.audio.tell(Command::OtherMute(i, false)); }
        self.blink();
        self.fill_forced();
    }

    fn last_forced(&self) -> String {
        let last = |key| self.state.settings.string(S, key);
        if last("Last Time").is_empty() { String::new() } else { self.texts.with(5880, &last("Last Time")).replace("$2", &last("Last Date")) }
    }

    pub fn open_force_mute(&mut self) {
        self.open_panel(Kind::ForceMute, self.texts.get(5800), (570, 350), |a, p| a.build_force_mute(p));
        self.fill_include();
        self.fill_others();
    }

    fn build_force_mute(&self, p: &Panel) {
        const HEIGHT: i32 = 350;
        let t = |n| self.texts.get(n);
        let button = |n| (p.width(t(n)) + 8).max(88);
        let (help, close, select) = (button(5885), button(5890), button(5852));
        let switch = self.picture_of(id::SWITCH_ON).map_or(0, |n| self.pictures.get(&n));
        let switch_w = picture::size(switch).0;
        let include = M + p.width(t(5860)) + 3;
        let last = p.width(&t(5880).replace("$1", "00:00:00").replace("$2", "00.00.0000"));
        let checks = [5830, 5832, 5835, 5840, 5850].map(|n| M + 16 + p.width(t(n)) + M).into_iter().max().unwrap_or(0);
        let w = [570, M + p.width(t(5820)) + 10 + switch_w + M, include + 200 + M, checks, M + last + 10 + help + 10 + close + 10].into_iter().max().unwrap_or(570);
        p.widen(w);
        for (id, control, tip) in [(ON, id::SWITCH_ON, 5805), (OFF, id::SWITCH_OFF, 5810)] {
            let picture = self.picture_of(control).map_or(0, |n| self.pictures.get(&n));
            p.image(id, (w - M - switch_w, M, switch_w, picture::size(picture).1), picture, t(tip), false);
        }
        let on = self.muting("Enabled", 0.0) == 1.0;
        p.show_part(ON, on);
        p.show_part(OFF, !on);
        p.label(0, M, M, 0, t(5820));
        let slider = |id: u16, x, y, w, tip| { let h = p.slider(id, (x, y, w, 25), TBS_DOWNISLEFT | TBS_AUTOTICKS, (0, 100), (5, 20, 5)); p.tip(h, t(tip)); };
        let limit = self.muting("Volume", 90.0).clamp(0.0, 100.0);
        slider(LIMIT, M - 5, 35, 390, 5821);
        p.slide(LIMIT, limit.round() as i32);
        p.label(LIMIT_TEXT, M - 5 + 390, 37, 45, &format!("{}%", limit.round()));
        for (i, (id, key, default)) in CHECKS.into_iter().enumerate() {
            let (text, tip) = [(5830, ""), (5832, ""), (5835, ""), (5840, t(5841)), (5850, t(5851))][i];
            p.check(id, M, [70, 95, 120, 145, 175][i], t(text), tip, self.muting(key, default) == 1.0);
        }
        p.label(LISTENER_NAME, M + 30, 195, w - 2 * M - 30 - select, "");
        p.button(INPUT, w - select - 10, 191, select, t(5852), t(5853));
        p.label(0, M, 255, 0, t(5860));
        p.combo(INCLUDE, include, 251, w - include - M, &[], 0, t(5861));
        for (i, y) in [(0, 217), (1, 281)] {
            let id = OTHERS + 10 * i;
            for (n, control, tip) in [(0, id::MAIN_SPEAKER, 5855), (1, id::MAIN_MUTED, 5856)] {
                let picture = self.picture_of(control).map_or(0, |n| self.pictures.get(&n));
                let (pw, ph) = picture::size(picture);
                p.image(id + n, (M + 25, y, pw, ph), picture, t(tip), false);
            }
            slider(id + 2, M + 45, y, 380, 5854);
            p.label(id + 3, M + 45 + 380, y + 2, 45, "");
        }
        p.label(LAST, M, HEIGHT - 25, w - M - help - close - 30, &self.last_forced());
        p.button(HELP, w - help - close - 20, HEIGHT - 30, help, t(5885), t(5886));
        p.button(2, w - close - 10, HEIGHT - 30, close, t(5890), t(5891));
    }

    /// The devices that can be switched off as well.
    pub(super) fn fill_include(&self) {
        let Some(p) = self.panel(Kind::ForceMute) else { return };
        let devices = self.audio.devices.lock().unwrap().clone();
        let guid = self.state.settings.string(S, "Include Device");
        let mut lines = vec![self.texts.get(5862).to_string()];
        lines.extend(devices.iter().map(|d| d.name.clone()));
        let mut chosen = devices.iter().position(|d| d.guid == guid).map_or(0, |i| i + 1);
        if chosen == 0 && !guid.is_empty() {
            lines.push(self.state.settings.string(S, "Include Device Name"));
            chosen = lines.len() - 1;
        }
        crate::panel::fill(p.item(INCLUDE), lines.iter().map(String::as_str));
        p.choose(INCLUDE, chosen);
        let second = self.audio.listener.lock().unwrap().clone();
        p.set(LISTENER_NAME, devices.iter().find(|d| d.guid == second).map_or("", |d| &d.name));
    }

    pub(super) fn other_changed(&mut self, i: usize, state: isize) {
        let Some(o) = self.muting.others.get_mut(i) else { return };
        *o = (state >= 0).then_some((state as u32 & 0xFF, state & 256 != 0));
        self.fill_include();
        self.fill_others();
    }

    fn fill_others(&self) {
        let Some(p) = self.panel(Kind::ForceMute) else { return };
        let wanted = [self.muting("Secondary Device", 0.0) == 1.0, !self.state.settings.string(S, "Include Device").is_empty()];
        for id in [LISTENER_NAME, INPUT] { p.show_part(id, wanted[0]); }
        for (i, wanted) in wanted.into_iter().enumerate() {
            let (id, now) = (OTHERS + 10 * i as u16, self.muting.others[i].filter(|_| wanted));
            let (volume, muted) = now.unwrap_or_default();
            p.show_part(id, now.is_some() && !muted);
            p.show_part(id + 1, now.is_some() && muted);
            for n in 2..4 { p.show_part(id + n, now.is_some()); }
            // SAFETY: plain call. A slider in the hand of the user stays where it is.
            if unsafe { GetCapture() } != p.item(id + 2) { p.slide(id + 2, volume as i32); }
            p.set(id + 3, &format!("{volume}%"));
        }
    }

    fn change_muting(&mut self, key: &str, value: &str) {
        self.state.remember(S, key, value);
        self.arm();
    }

    pub(super) fn meters_event(&mut self, e: Event) {
        if e.kind == Kind::Meters {
            if e.code == RESIZED { self.place_channels(); }
            return;
        }
        let Some(p) = self.panel(Kind::ForceMute) else { return };
        match (e.id, e.code) {
            (ON | OFF, 0) => {
                let on = e.id == OFF;
                p.show_part(ON, on);
                p.show_part(OFF, !on);
                if !on { self.end_forced(); }
                self.change_muting("Enabled", if on { "1" } else { "0" });
                self.fill_forced();
            }
            (LIMIT, SCROLL) => {
                let v = p.position(LIMIT).to_string();
                p.set(LIMIT_TEXT, &format!("{v}%"));
                // The file is written once, when the slider rests.
                if e.value as u32 == TB_ENDTRACK { self.change_muting("Volume", &v); }
            }
            (HELP, 0) => self.help("forcemute.htm"),
            (INPUT, 0) => self.sound_panel(true),
            (INCLUDE, code) if code == CBN_SELCHANGE as u16 => {
                let i = p.chosen(INCLUDE);
                let device = self.audio.devices.lock().unwrap().get(i.wrapping_sub(1)).cloned();
                // The last line can be a device that is not connected now; it stays chosen.
                if i > 0 && device.is_none() { return; }
                let (guid, name) = device.map_or_else(Default::default, |d| (d.guid, d.name));
                self.muting.others[1] = None;
                self.state.remember(S, "Include Device Name", &name);
                self.change_muting("Include Device", &guid);
                self.fill_others();
            }
            (id, 0) if CHECKS.iter().any(|c| c.0 == id) => {
                let on = p.checked(id);
                let key = CHECKS.iter().find(|c| c.0 == id).map_or("", |c| c.1);
                self.change_muting(key, if on { "1" } else { "0" });
                self.fill_others();
            }
            (id, code) if id >= OTHERS => {
                let (i, part) = (((id - OTHERS) / 10) as usize, (id - OTHERS) % 10);
                match (part, code) {
                    (0 | 1, 0) => self.audio.tell(Command::OtherMute(i, part == 0)),
                    (2, SCROLL) => {
                        let v = p.position(id);
                        p.set(id + 1, &format!("{v}%"));
                        self.audio.tell(Command::OtherVolume(i, v as f32 / 100.0));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Windows' own window for sound devices, or its page about the default input.
    pub(super) fn sound_panel(&self, input: bool) {
        if self.answers.is_some() { return; }
        let device = self.audio.devices.lock().unwrap().iter().find(|d| d.default && d.input).map(|d| format!(",{{0.0.1.00000000}}.{},1", d.guid)).filter(|_| input);
        let page = HSTRING::from(format!("shell32.dll,Control_RunDLL mmsys.cpl,{}", device.unwrap_or(",0".into())));
        // SAFETY: the strings outlive the call.
        unsafe { ShellExecuteW(None, None, w!("rundll32.exe"), &page, None, SW_SHOWNORMAL); }
    }
}

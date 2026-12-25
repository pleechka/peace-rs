//! Small windows for pre amplifying and balance that work without the main window.
use super::*;
use crate::{osd::Osd, panel::{Event, Kind, Panel, Setup, RESIZED, SCROLL}};

pub mod volume_id {
    pub const DB: u16 = 100;
    pub const SLIDER: u16 = 101;
    pub const MUTE: u16 = 102;
    pub const DRAG: u16 = crate::panel::DRAG;
    pub const CLOSE: u16 = 104;
    pub const BALANCE: u16 = 105;
    pub const BAR: u16 = 106;
}
use volume_id::*;

const TRAY_SIZE: (i32, i32) = (50, 250);
const LONG: i32 = 300;
pub const FLAT: i32 = 28;
const BUTTON: i32 = 20;
/// The picture is twice as wide as its window.
const BALANCE_WIDTH: i32 = 400;
const BALANCE_HEIGHT: i32 = 21;

impl App {
    fn small_window(&mut self, kind: Kind, size: (i32, i32), at: Option<(i32, i32)>, build: impl FnOnce(&App, &Panel)) {
        if self.panel(kind).is_some() { return; }
        let at = at.or_else(|| { let a = win::work_area(POINT::default()); Some(((a.left + a.right - size.0) / 2, (a.top + a.bottom - size.1) / 2)) });
        let p = Panel::new(self.hwnd, self.fonts.clone(), Setup { kind, title: "", size, at, icon: self.icon.0 });
        build(self, &p);
        self.panels.push(p);
    }

    fn show_small(&self, kind: Kind) {
        if self.answers.is_some() { return; }
        // SAFETY: plain window call.
        if let Some(p) = self.panel(kind) { unsafe { let _ = ShowWindow(p.hwnd, SW_SHOWNA); } }
    }

    fn preamp_slider(&self, p: &Panel, area: (i32, i32, i32, i32), style: u32) {
        let limit = self.state.limits.preamp * PER_DB;
        let ticks = self.state.settings.number("GUI", "Tick Ratio", 6.0).max(1.0);
        p.slider(SLIDER, area, style, (-limit as i32, limit as i32), ((limit / ticks) as i32, 20, (self.wheel * PER_DB) as i32));
    }

    fn volume_place(&mut self, at: (i32, i32)) {
        self.small_window(Kind::TrayVolume, TRAY_SIZE, Some(at), |a, p| {
            let (w, h) = TRAY_SIZE;
            p.add(DB, win::STATIC, (0, 5, w, 20), 1, 0, Font::Normal, "", "");
            a.preamp_slider(p, (5, 25, w - 10, h - 53), TBS_VERT | TBS_BOTH | TBS_AUTOTICKS);
            p.check(MUTE, 3 + (w - 16) / 2, h - 26, "", a.texts.get(if a.state.muted { 25 } else { 26 }), a.state.muted);
        });
        self.fill_preamps();
    }

    /// The slider that opens from the icon in the notification area.
    pub(super) fn tray_volume(&mut self) {
        self.close_panel(Kind::TrayVolume);
        let (p, (w, h)) = (win::cursor(), TRAY_SIZE);
        self.volume_place((p.x - w / 2 + 3, (p.y - h - 8).max(2)));
        if self.answers.is_none() { if let Some(p) = self.panel(Kind::TrayVolume) { p.show(); } }
    }

    /// The same slider in the corner for some seconds after a key was pressed.
    pub(super) fn show_preamp(&mut self) {
        if self.panel(Kind::TrayVolume).is_none() { self.volume_place((40, 40)); }
        self.show_small(Kind::TrayVolume);
        self.close_after(VOLUME_TIMER, "Show Pre Amplifying Slider Time", 3.0);
    }

    fn close_after(&self, timer: usize, key: &str, default: f64) {
        let seconds = self.state.settings.number("General", key, default).clamp(0.1, 3600.0);
        // SAFETY: a timer of this window.
        unsafe { SetTimer(Some(self.hwnd), timer, (seconds * 1000.0) as u32, None); }
    }

    pub(super) fn small_window_ends(&mut self, timer: usize) {
        // SAFETY: a timer of this window.
        unsafe { let _ = KillTimer(Some(self.hwnd), timer); }
        match timer {
            VOLUME_TIMER => self.close_panel(Kind::TrayVolume),
            BALANCE_TIMER => self.close_panel(Kind::Balance),
            _ => self.osd = None,
        }
    }

    fn upright(&self) -> bool { self.state.settings.number("General", "Volume Orientation", 0.0) != 0.0 }

    /// The slider that stays above the other programs.
    pub(super) fn detach_volume(&mut self, on: bool) {
        self.state.remember("General", "Volume Show", if on { "1" } else { "0" });
        if on { self.open_volume(); } else { self.close_panel(Kind::Volume); }
        self.fill_detached();
    }

    pub(super) fn open_volume(&mut self) {
        let number = |key, default| self.state.settings.number("General", key, default) as i32;
        let long = match number("Volume Width", LONG as f64) { 0 => LONG, w => w.max(150) };
        let at = (number("Volume X", -1.0), number("Volume Y", -1.0));
        let upright = self.upright();
        self.small_window(Kind::Volume, if upright { (FLAT, long) } else { (long, FLAT) }, (at != (-1, -1)).then_some(at), |a, p| {
            let t = |n| a.texts.get(n);
            p.add(MUTE, win::BUTTON, (3, 3, BUTTON, BUTTON), 3, 0, Font::Normal, "", t(if a.state.muted { 25 } else { 26 }));
            a.preamp_slider(p, (0, 0, 10, 10), if upright { TBS_VERT } else { TBS_DOWNISLEFT } | TBS_AUTOTICKS);
            for (id, text, tip) in [(DRAG, "+", 22), (CLOSE, "x", 23)] { p.add(id, win::BUTTON, (0, 0, BUTTON, BUTTON), 0, 0, Font::Normal, text, t(tip)); }
        });
        self.place_volume();
        self.fill_preamps();
        self.show_small(Kind::Volume);
    }

    fn place_volume(&self) {
        let Some(p) = self.panel(Kind::Volume) else { return };
        let r = win::client(p.hwnd);
        if self.upright() {
            p.place(SLIDER, (0, BUTTON, FLAT, r.bottom - 3 * BUTTON));
            p.place(DRAG, (4, r.bottom - 2 * BUTTON, BUTTON, BUTTON));
            p.place(CLOSE, (4, r.bottom - BUTTON, BUTTON, BUTTON));
        } else {
            p.place(SLIDER, (BUTTON, 0, r.right - 3 * BUTTON, FLAT));
            p.place(DRAG, (r.right - 2 * BUTTON, 2, BUTTON, BUTTON));
            p.place(CLOSE, (r.right - BUTTON, 2, BUTTON, BUTTON));
        }
    }

    /// Stores where the detached slider is. Its length is called width, whatever its direction.
    pub(super) fn volume_closed(&mut self, hwnd: HWND) {
        if self.answers.is_some() { return; }
        let (r, inner) = (win::window_rect(hwnd), win::client(hwnd));
        for (key, v) in [("Volume X", r.left), ("Volume Y", r.top), ("Volume Width", inner.right.max(inner.bottom))] { self.state.remember("General", key, &v.to_string()); }
    }

    pub(super) fn fill_detached(&self) {
        let on = self.panel(Kind::Volume).is_some();
        self.show(id::DETACH, !on);
        self.show(id::ATTACH, on);
    }

    /// Shows the pre amplifying of all speakers in the small windows.
    pub(super) fn fill_preamps(&self) {
        for p in self.panels.iter().filter(|p| matches!(p.kind, Kind::Volume | Kind::TrayVolume)) {
            let preamp = self.state.config.speakers[0].preamp;
            let position = (preamp * PER_DB).round() as i32;
            // SAFETY: plain call. A slider in the hand of the user stays where it is.
            let held = unsafe { GetCapture() } == p.item(SLIDER);
            if !held { p.slide(SLIDER, if win::style(p.item(SLIDER)) & TBS_VERT != 0 { -position } else { position }); }
            p.enable(SLIDER, !self.state.muted);
            win::send(p.item(MUTE), BM_SETCHECK, self.state.muted as usize, 0);
            p.retip(MUTE, self.texts.get(if self.state.muted { 25 } else { 26 }));
            if p.kind == Kind::TrayVolume { p.set(DB, &format!("{} dB", num::text(preamp))); }
        }
    }

    pub(super) fn volume_event(&mut self, e: Event) {
        match (e.id, e.code) {
            (SLIDER, SCROLL) => {
                let Some(p) = self.panel(e.kind) else { return };
                let position = p.position(SLIDER) as f64 / PER_DB;
                let v = if win::style(p.item(SLIDER)) & TBS_VERT != 0 { -position } else { position };
                if self.state.set_main_preamp(v) { self.preamp_changed(2); }
            }
            (MUTE, 0) => self.click(if self.state.muted { id::SPEAKER_OFF } else { id::SPEAKER_ON }),
            (CLOSE, 0) => self.detach_volume(false),
            (_, RESIZED) => self.place_volume(),
            _ => {}
        }
    }

    // ------------------------------------------------------------ balance and messages

    pub(super) fn show_balance(&mut self) {
        const W: i32 = BALANCE_WIDTH / 2;
        self.small_window(Kind::Balance, (W, 20 + BALANCE_HEIGHT + 20 + BALANCE_WIDTH / 60), None, |a, p| {
            p.label(BALANCE, 0, 0, W, "");
            let bar = p.add(BAR, win::STATIC, (0, 20, BALANCE_WIDTH, BALANCE_HEIGHT), 0xE, 0, Font::Normal, "", "");
            win::send(bar, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, a.pictures.get("balance"));
            let y = 20 + BALANCE_HEIGHT;
            let right = p.width(a.texts.get(4107));
            p.label(0, 2, y, 0, a.texts.get(4106));
            p.label(0, W - right, y, 0, a.texts.get(4107));
            p.label(0, (W - p.width("0")) / 2 + 4, y, 0, "0");
        });
        let balance = self.state.config.effects.stereo_balance;
        if let Some(p) = self.panel(Kind::Balance) {
            p.set(BALANCE, &format!("{} {}", self.texts.get(4180), num::text((balance * 200.0).round() / 100.0)));
            p.place(BAR, ((0.5 * (balance - 0.5) * BALANCE_WIDTH as f64) as i32, 20, BALANCE_WIDTH, BALANCE_HEIGHT));
        }
        self.show_small(Kind::Balance);
        self.close_after(BALANCE_TIMER, "Show Balance Time", 2.0);
    }

    /// A line in the middle of the screen.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn message_on_screen(&mut self, title: &str, value: &str, off: bool, milliseconds: Option<u32>) {
        let quiet = self.answers.is_some();
        let osd = self.osd.get_or_insert_with(|| Osd::new(&self.state.settings));
        osd.set(title, value, off);
        if !quiet { osd.show(); }
        let delay = milliseconds.unwrap_or(osd.delay);
        // SAFETY: a timer of this window.
        unsafe { SetTimer(Some(self.hwnd), OSD_TIMER, delay, None); }
    }
}

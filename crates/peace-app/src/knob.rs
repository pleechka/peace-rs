//! The rotary knobs and switches of Peace's effect windows as one control.
//! A knob tells its parent every new value with `CHANGED`.
use crate::{picture::GdiPlus, win};
use peace_core::num;
use std::{cell::RefCell, rc::{Rc, Weak}};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::SHCreateMemStream, WindowsAndMessaging::*},
    },
};

pub const CLASS: PCWSTR = w!("PeaceRsKnob");
/// To the parent: the number of the knob, and the bits of its value.
pub const CHANGED: u32 = WM_APP + 30;
/// To the knob: the bits of a new value; the parent is not told.
const SET: u32 = WM_APP + 31;
/// To the knob: a new start value.
const DEFAULT: u32 = WM_APP + 33;

pub const DIAL: i32 = 29;
pub const SWITCH: (i32, i32) = (38, 20);

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// `green` switches show whether something is on.
    Switch { green: bool, three: bool },
    /// `pixels` is how far the mouse goes for one step, `wheel` how many steps a notch is.
    Dial { low: f64, high: f64, step: f64, angle: f32, exponential: bool, wheel: f64, pixels: f64 },
}

pub struct Setup {
    pub kind: Kind,
    pub default: f64,
    /// Hint with `%v` in the place of the value.
    pub hint: String,
    /// Text below the knob, with `%v`, or `%c` for the value in feet.
    pub text: &'static str,
    pub label: HWND,
    pub tips: HWND,
}

struct Knob {
    setup: Setup,
    value: f64,
    /// Switched off with Ctrl and a click: the start value counts then.
    off: bool,
    /// Height of the mouse and the value where the turning began.
    drag: Option<(i32, f64)>,
    images: Rc<Images>,
}

macro_rules! images { ($($name:literal)*) => { [$(($name, include_bytes!(concat!("../assets/images/", $name, ".png")) as &[u8])),*] }; }
const FILES: [(&str, &[u8]); 19] = images![
    "knobdialback" "knobdialback0" "knobdialbackdisabled" "knobdialfront" "knobdialfront0" "knobdialfrontdisabled" "knobfront" "knobfront0" "knobfrontdisabled" "knobon" "knoboff"
    "switchback" "switchbackdisabled" "switchfront" "switchfrontdisabled" "switchfrontoff" "switchfrontoffdisabled" "switchfronton" "switchfrontondisabled"
];

/// Pictures all knobs share; they are freed with the last one.
struct Images { list: Vec<*mut GpBitmap>, _gdi: GdiPlus }

impl Images {
    fn shared() -> Rc<Images> {
        thread_local! { static IMAGES: RefCell<Weak<Images>> = const { RefCell::new(Weak::new()) }; }
        IMAGES.with_borrow_mut(|weak| weak.upgrade().unwrap_or_else(|| {
            let _gdi = GdiPlus::start();
            let list = FILES.iter().map(|(_, data)| {
                let mut image = std::ptr::null_mut();
                // SAFETY: the stream copies the data and the image keeps the stream.
                unsafe { if let Some(stream) = SHCreateMemStream(Some(data)) { GdipCreateBitmapFromStream(&stream, &mut image); } }
                image
            }).collect();
            let images = Rc::new(Images { list, _gdi });
            *weak = Rc::downgrade(&images);
            images
        }))
    }
    /// Draws a picture with its middle at `x`, `y`.
    fn draw(&self, g: *mut GpGraphics, name: &str, x: f32, y: f32) {
        let Some(image) = FILES.iter().position(|f| f.0 == name).map(|i| self.list[i]).filter(|i| !i.is_null()) else { return };
        let (mut w, mut h) = (0, 0);
        // SAFETY: the image lives as long as `self`.
        unsafe {
            GdipGetImageWidth(image as _, &mut w);
            GdipGetImageHeight(image as _, &mut h);
            GdipDrawImageRect(g, image as _, x - w as f32 / 2.0, y - h as f32 / 2.0, w as f32, h as f32);
        }
    }
}

impl Drop for Images {
    fn drop(&mut self) {
        // SAFETY: created in `shared`, and GDI+ is still loaded.
        for i in &self.list { if !i.is_null() { unsafe { GdipDisposeImage(*i as _); } } }
    }
}

pub fn create(parent: HWND, id: u16, (x, y): (i32, i32), setup: Setup) -> HWND {
    win::register(CLASS, Some(procedure), HICON::default());
    let (w, h) = match setup.kind { Kind::Switch { .. } => SWITCH, Kind::Dial { .. } => (DIAL, DIAL) };
    let tips = setup.tips;
    let knob = Box::into_raw(Box::new(RefCell::new(Knob { value: setup.default, off: false, drag: None, images: Images::shared(), setup })));
    // SAFETY: the window owns the knob from WM_NCCREATE to WM_NCDESTROY.
    unsafe {
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, None, WS_CHILD | WS_VISIBLE | WS_TABSTOP, x, y, w, h, Some(parent), Some(HMENU(id as usize as _)), Some(win::instance()), Some(knob as _)).unwrap_or_default();
        win::send(tips, TTM_ADDTOOLW, 0, &tool(parent, window, PWSTR(w!("").0 as _)) as *const _ as isize);
        with(window, |k| k.describe(window));
        window
    }
}

/// Shows a value. A disabled knob keeps it but looks grey.
pub fn set(h: HWND, value: f64) { win::send(h, SET, 0, value.to_bits() as isize); }
pub fn set_default(h: HWND, value: f64) { win::send(h, DEFAULT, 0, value.to_bits() as isize); }

fn tool(parent: HWND, window: HWND, text: PWSTR) -> TTTOOLINFOW {
    TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND | TTF_SUBCLASS, hwnd: parent, uId: window.0 as usize, lpszText: text, ..Default::default() }
}

/// The value a mouse that moved up `dy` pixels leads to.
fn turned(start: f64, dy: i32, low: f64, high: f64, step: f64, exponential: bool, pixels: f64) -> f64 {
    // Exponential knobs count in steps of 1 and grow by a tenth per pixel.
    let delta = if exponential { (step.powi(dy.abs()) - 1.0).round() * dy.signum() as f64 } else { dy as f64 / pixels * step };
    let snap = if exponential { 1.0 } else { step };
    round((start + delta).clamp(low, high), snap)
}

/// The nearest multiple of `step`, without the dust of binary fractions.
fn round(v: f64, step: f64) -> f64 {
    let v = step * (v / step).round();
    (v * 1e6).round() / 1e6
}

impl Knob {
    fn result(&self) -> f64 { if self.off { self.setup.default } else { self.value } }

    fn limit(&self, v: f64) -> f64 {
        match self.setup.kind {
            Kind::Switch { three, .. } => v.round().clamp(0.0, if three { 2.0 } else { 1.0 }),
            Kind::Dial { low, high, .. } => v.clamp(low, high),
        }
    }

    /// Updates the text below and the hint.
    fn describe(&self, h: HWND) {
        let v = match self.setup.kind { Kind::Dial { step, exponential, .. } => round(self.result(), if exponential { 1.0 } else { step }), _ => self.value };
        let fill = |text: &str| text.replace("%v", &num::text(v)).replace("%c", &num::text(round(v * 3.28084, 0.1)));
        if !self.setup.text.is_empty() { win::set_text(self.setup.label, &fill(self.setup.text)); }
        // SAFETY: the text outlives the call.
        unsafe {
            let text = HSTRING::from(fill(&self.setup.hint));
            win::send(self.setup.tips, TTM_UPDATETIPTEXTW, 0, &tool(GetParent(h).unwrap_or_default(), h, PWSTR(text.as_ptr() as _)) as *const _ as isize);
            let _ = InvalidateRect(Some(h), None, false);
        }
    }

    fn change(&mut self, h: HWND, v: f64) {
        let v = self.limit(v);
        if v == self.value && !self.off { return; }
        (self.value, self.off) = (v, false);
        self.tell(h);
    }

    fn tell(&self, h: HWND) {
        self.describe(h);
        // SAFETY: plain window calls.
        unsafe { win::post(GetParent(h).unwrap_or_default(), CHANGED, GetDlgCtrlID(h) as usize, self.result().to_bits() as isize); }
    }

    fn step(&mut self, h: HWND, steps: f64) {
        match self.setup.kind {
            Kind::Dial { exponential, step, .. } => {
                let step = if exponential { 1.0 } else { step };
                if !self.off { self.change(h, round(self.limit(self.value + step * steps), step)) }
            }
            Kind::Switch { .. } => self.change(h, self.value + steps.signum()),
        }
    }

    fn press(&mut self, h: HWND, y: i32, control: bool) {
        // SAFETY: plain window calls.
        unsafe { let _ = SetFocus(Some(h)); }
        match self.setup.kind {
            Kind::Switch { three, .. } => {
                let next = if self.value as i32 >= if three { 2 } else { 1 } { 0.0 } else { self.value + 1.0 };
                self.change(h, next);
            }
            _ if control => {
                self.off = !self.off;
                self.tell(h);
            }
            _ if !self.off => {
                self.drag = Some((y, self.value));
                // SAFETY: as above.
                unsafe { SetCapture(h); }
            }
            _ => {}
        }
    }

    fn draw(&self, h: HWND, dc: HDC, r: RECT) {
        let on = win::style(h) & WS_DISABLED.0 == 0;
        let grey = if on { "" } else { "disabled" };
        // SAFETY: the graphics object is released at the end.
        unsafe {
            FillRect(dc, &r, GetSysColorBrush(COLOR_BTNFACE));
            let mut g = std::ptr::null_mut();
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeHighQuality);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
            let (x, y) = (r.right as f32 / 2.0, r.bottom as f32 / 2.0);
            match self.setup.kind {
                Kind::Switch { green, three } => {
                    self.images.draw(g, &format!("switchback{grey}"), x, y);
                    let place = if !three && self.value > 0.0 { 2 } else { self.value as usize };
                    let front = match (green, self.value > 0.0) { (false, _) => "", (true, true) => "on", (true, false) => "off" };
                    self.images.draw(g, &format!("switchfront{front}{grey}"), [11.0, 19.0, 28.0][place.min(2)], y);
                }
                Kind::Dial { low, high, angle, .. } => {
                    let middle = if on && self.setup.default - low == high - self.setup.default { "0" } else { "" };
                    let turn = -angle + 2.0 * angle * ((self.value - low) / (high - low)) as f32;
                    let rotated = |name: &str| {
                        GdipTranslateWorldTransform(g, x, y, MatrixOrderPrepend);
                        GdipRotateWorldTransform(g, turn, MatrixOrderPrepend);
                        self.images.draw(g, name, 0.0, 0.0);
                        GdipResetWorldTransform(g);
                    };
                    rotated(&format!("knobdialback{middle}{grey}"));
                    self.images.draw(g, &format!("knobfront{middle}{grey}"), x, y);
                    if on && self.off {
                        self.images.draw(g, "knoboff", x, y);
                    } else {
                        if on && self.value != self.setup.default { self.images.draw(g, "knobon", x, y); }
                        rotated(&format!("knobdialfront{middle}{grey}"));
                    }
                }
            }
            GdipDeleteGraphics(g);
        }
    }
}

fn with<R>(h: HWND, f: impl FnOnce(&mut Knob) -> R) -> Option<R> {
    // SAFETY: set in WM_NCCREATE and cleared before the knob is freed; one thread uses it.
    let cell = unsafe { (GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<Knob>).as_ref() }?;
    let mut knob = cell.try_borrow_mut().ok()?;
    Some(f(&mut knob))
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let y = (l.0 >> 16) as i16 as i32;
    let value = || f64::from_bits(l.0 as u64);
    let done = match msg {
        WM_NCCREATE => {
            SetWindowLongPtrW(h, GWLP_USERDATA, (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as isize);
            None
        }
        WM_NCDESTROY => {
            let knob = SetWindowLongPtrW(h, GWLP_USERDATA, 0) as *mut RefCell<Knob>;
            if !knob.is_null() { drop(Box::from_raw(knob)); }
            None
        }
        SET => with(h, |k| {
            let v = k.limit(value());
            // The value a hand is turning must not jump back, and a knob that is off stands for its start value.
            if k.drag.is_none() && v != k.result() { (k.value, k.off) = (v, false); k.describe(h); }
        }),
        DEFAULT => with(h, |k| { k.setup.default = k.limit(value()); k.describe(h) }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => with(h, |k| k.press(h, y, w.0 & 8 != 0)),
        WM_MOUSEMOVE => with(h, |k| if let (Some((from, start)), Kind::Dial { low, high, step, exponential, pixels, .. }) = (k.drag, k.setup.kind) {
            k.change(h, turned(start, from - y, low, high, step, exponential, pixels));
        }),
        WM_LBUTTONUP => {
            with(h, |k| k.drag = None);
            let _ = ReleaseCapture();
            Some(())
        }
        WM_CAPTURECHANGED => with(h, |k| k.drag = None),
        WM_RBUTTONDOWN => with(h, |k| { k.drag = None; let start = k.setup.default; k.change(h, start) }),
        WM_MOUSEWHEEL => with(h, |k| if let Kind::Dial { wheel, .. } = k.setup.kind { k.step(h, wheel * ((w.0 >> 16) as i16 as f64 / WHEEL_DELTA as f64).signum()) }),
        WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
            VK_UP | VK_RIGHT => with(h, |k| k.step(h, 1.0)),
            VK_DOWN | VK_LEFT => with(h, |k| k.step(h, -1.0)),
            VK_SPACE => with(h, |k| if matches!(k.setup.kind, Kind::Switch { .. }) { k.press(h, 0, false) }),
            _ => None,
        },
        WM_GETDLGCODE => return LRESULT(DLGC_WANTARROWS as isize),
        WM_ENABLE => { let _ = InvalidateRect(Some(h), None, false); None }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            win::paint(h, |dc, r| { with(h, |k| k.draw(h, dc, r)); });
            Some(())
        }
        _ => None,
    };
    if done.is_some() { LRESULT(0) } else { DefWindowProcW(h, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_follows_peace() {
        // 25 pixels up at 0.02 a pixel.
        assert_eq!(turned(0.0, 25, -1.0, 1.0, 0.02, false, 1.0), 0.5);
        assert_eq!(turned(0.5, 1000, -1.0, 1.0, 0.02, false, 1.0), 1.0);
        assert_eq!(turned(1.0, -30, 0.0, 1.0, 0.01, false, 1.0), 0.7);
        // 1.1 to the power of 50, minus 1, and the same down.
        assert_eq!(turned(0.0, 50, -1e6, 1e6, 1.1, true, 1.0), 116.0);
        assert_eq!(turned(0.0, -50, -1e6, 1e6, 1.1, true, 1.0), -116.0);
        assert_eq!(turned(0.0, 300, -1e6, 1e6, 1.1, true, 1.0), 1e6);
        // The number of echoes: ten pixels each.
        assert_eq!((turned(0.0, 14, 0.0, 5.0, 1.0, false, 10.0), turned(0.0, 16, 0.0, 5.0, 1.0, false, 10.0)), (1.0, 2.0));
        assert_eq!(num::text(round(0.1 + 0.2, 0.01)), "0.3");
    }
}

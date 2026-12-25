//! Short messages in the middle of the screen, for changes made without the window.
// MIDI controllers and forced muting will show these messages.
#![cfg_attr(not(test), allow(dead_code))]
use crate::win;
use peace_core::ini::Ini;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};

const CLASS: PCWSTR = w!("PeaceRsMessage");
const MARGIN: i32 = 5;

struct Line { title: String, value: String, off: bool, width: i32 }

pub struct Osd {
    pub hwnd: HWND,
    lines: Vec<Line>,
    font: HFONT,
    /// Background, title, value and value of something that is off.
    colors: [COLORREF; 4],
    pub delay: u32,
}

/// Peace stores colours as RRGGBB.
fn color(rgb: f64) -> COLORREF {
    let c = rgb as u32;
    COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)
}

impl Osd {
    pub fn new(ini: &Ini) -> Box<Osd> {
        win::register(CLASS, Some(procedure), HICON::default());
        let look = crate::skin::look();
        // A theme can have colours for this as well.
        let number = |key: &str, default: f64| look.setting("OSD", key).map_or_else(|| ini.number("OSD", key, default), peace_core::num::parse);
        // SAFETY: plain window calls; everything is released in `drop`. The box gives the window an address that stays.
        unsafe {
            let own = number("Own Colors", 1.0) == 1.0;
            let system = [COLOR_BTNFACE, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT].map(|c| COLORREF(GetSysColor(c)));
            let colors = if own { [("Background Color", 0xF2F2F2), ("Info Color", 0), ("Enabled Color", 0x00A000), ("Disabled Color", 0xA00000)].map(|(k, d)| color(number(k, d as f64))) } else { system };
            let screen = GetDC(None);
            let height = -(number("Font Size", 15.0).clamp(5.0, 99.0) * GetDeviceCaps(Some(screen), LOGPIXELSY) as f64 / 72.0).round() as i32;
            ReleaseDC(None, screen);
            let font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("MS Shell Dlg"));
            let style = if number("Show Border", 1.0) == 1.0 { WS_POPUP | WS_DLGFRAME } else { WS_POPUP };
            // Clicks go through and the program in front stays there.
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT, CLASS, None, style, 0, 0, 10, 10, None, None, Some(win::instance()), None).unwrap_or_default();
            let osd = Box::new(Osd { hwnd, lines: Vec::new(), font, colors, delay: number("Show Delay", 1000.0).clamp(100.0, 9999.0) as u32 });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*osd as *const Osd as isize);
            osd
        }
    }

    fn width(&self, text: &str) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: the screen's device context is given back.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, self.font.into());
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
        }
        size.cx
    }

    fn line_height(&self) -> i32 {
        let mut m = TEXTMETRICW::default();
        // SAFETY: as above.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, self.font.into());
            let _ = GetTextMetricsW(dc, &mut m);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
        }
        m.tmHeight + 4
    }

    /// Adds a line or changes the one with this title.
    pub fn set(&mut self, title: &str, value: &str, off: bool) {
        let width = self.width(title) + self.width(value) + 12;
        let line = Line { title: title.into(), value: value.into(), off, width };
        match self.lines.iter_mut().find(|l| l.title == title) {
            // The window does not get narrower while values change.
            Some(l) => { let width = l.width.max(width); *l = Line { width, ..line } }
            None => self.lines.push(line),
        }
    }

    pub fn show(&self) {
        let (_, _, fw, fh) = win::frame(WINDOW_STYLE(win::style(self.hwnd)), WS_EX_TOPMOST);
        let w = self.lines.iter().map(|l| l.width).max().unwrap_or(0) + 2 * MARGIN + fw;
        let h = self.lines.len() as i32 * self.line_height() + 2 * MARGIN + fh;
        let area = win::work_area(POINT::default());
        // SAFETY: plain window calls.
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), (area.left + area.right - w) / 2, (area.top + area.bottom - h) / 2, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{} {}\n", l.title, l.value)).collect()
    }

    fn draw(&self, dc: HDC, r: RECT) {
        // SAFETY: drawing into a device context that is valid for this call.
        unsafe {
            let brush = CreateSolidBrush(self.colors[0]);
            FillRect(dc, &r, brush);
            let _ = DeleteObject(brush.into());
            let old = SelectObject(dc, self.font.into());
            SetBkMode(dc, TRANSPARENT);
            let height = self.line_height();
            for (i, l) in self.lines.iter().enumerate() {
                let y = MARGIN + i as i32 * height;
                SetTextColor(dc, self.colors[1]);
                let _ = TextOutW(dc, MARGIN, y, &HSTRING::from(&l.title));
                SetTextColor(dc, self.colors[if l.off { 3 } else { 2 }]);
                let _ = TextOutW(dc, r.right - MARGIN - self.width(&l.value), y, &HSTRING::from(&l.value));
            }
            SelectObject(dc, old);
        }
    }
}

impl Drop for Osd {
    fn drop(&mut self) {
        // SAFETY: created in `new`.
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(self.font.into());
        }
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => if let Some(osd) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Osd).as_ref() {
            win::paint(h, |dc, r| osd.draw(dc, r));
            return LRESULT(0);
        },
        WM_ERASEBKGND => return LRESULT(1),
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

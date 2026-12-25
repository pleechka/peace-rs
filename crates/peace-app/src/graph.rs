//! The graph window: the curve of the current speaker.
use crate::{layout::Font, picture::GdiPlus, win::{self, Fonts}};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        UI::WindowsAndMessaging::*,
    },
};

const CLASS: PCWSTR = w!("PeaceRsGraph");
/// Hands over a new `Curve` (a pointer to a boxed one).
const CURVE: u32 = WM_APP + 1;
/// Tells the main window that the graph was closed.
pub const CLOSED: u32 = WM_APP + 9;

pub const RANGE: (f64, f64) = (10.0, 22050.0);
const MARGIN: (i32, i32) = (46, 26);
const LINES: [(f64, &str); 11] = [(10.0, "10Hz"), (20.0, "20Hz"), (50.0, "50Hz"), (100.0, "100Hz"), (200.0, "200Hz"), (500.0, "500Hz"), (1000.0, "1kHz"), (2000.0, "2kHz"), (5000.0, "5kHz"), (10000.0, "10kHz"), (20000.0, "20kHz")];

pub struct Curve {
    /// Gain in dB at evenly spaced places between the ends of `RANGE`.
    pub gains: Vec<f64>,
    pub limit: f64,
    pub note: String,
}

struct Graph {
    curve: Curve,
    fonts: *const Fonts,
    _gdi: GdiPlus,
}

/// The frequency at place `i` of `n`.
pub fn frequency(i: usize, n: usize) -> f64 {
    RANGE.0 * (RANGE.1 / RANGE.0).powf(i as f64 / (n - 1) as f64)
}

/// `fonts` belongs to the main window, which outlives the graph.
pub fn open(owner: HWND, title: &str, fonts: &Fonts, icon: HICON, curve: Curve) -> HWND {
    win::register(CLASS, Some(procedure), icon);
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let r = win::window_rect(owner);
    let work = win::work_area(POINT { x: r.left, y: r.top });
    let (w, h) = (900.min(work.right - work.left), 440.min(work.bottom - work.top));
    let x = r.left.min(work.right - w).max(work.left);
    let y = if r.bottom + h <= work.bottom { r.bottom } else { (r.top + 60).min(work.bottom - h).max(work.top) };
    let state = Box::into_raw(Box::new(Graph { curve, fonts, _gdi: GdiPlus::start() }));
    // SAFETY: the window owns `state` until it is destroyed.
    unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(title), style | WS_VISIBLE, x, y, w, h, Some(owner), None, Some(win::instance()), Some(state as _)).unwrap_or_default()
    }
}

pub fn update(h: HWND, title: &str, curve: Curve) {
    win::set_text(h, title);
    win::send(h, CURVE, 0, Box::into_raw(Box::new(curve)) as isize);
}

impl Graph {
    fn draw(&self, dc: HDC, size: RECT) {
        let (w, h) = ((size.right - 2 * MARGIN.0).max(10), (size.bottom - 2 * MARGIN.1).max(10));
        let limit = self.curve.gains.iter().fold(self.curve.limit, |m, g| m.max(g.abs().min(100.0)));
        let x_of = |f: f64| MARGIN.0 as f64 + w as f64 * (f / RANGE.0).ln() / (RANGE.1 / RANGE.0).ln();
        let y_of = |g: f64| MARGIN.1 as f64 + h as f64 / 2.0 * (1.0 - g.clamp(-limit, limit) / limit);
        // SAFETY: every object is released before the end; the fonts outlive this window.
        unsafe {
            FillRect(dc, &size, GetSysColorBrush(COLOR_BTNFACE));
            let old = SelectObject(dc, (*self.fonts).get(Font::Normal).into());
            SetBkMode(dc, TRANSPARENT);
            let mut g = std::ptr::null_mut();
            GdipCreateFromHDC(dc, &mut g);
            let line = |color: u32, width: f32, points: &[PointF]| {
                let mut pen = std::ptr::null_mut();
                GdipCreatePen1(color, width, UnitPixel, &mut pen);
                GdipDrawLines(g, pen, points.as_ptr(), points.len() as i32);
                GdipDeletePen(pen);
            };
            let p = |x: f64, y: f64| PointF { X: x as f32, Y: y as f32 };
            let (left, top, right, bottom) = (MARGIN.0 as f64, MARGIN.1 as f64, (MARGIN.0 + w) as f64, (MARGIN.1 + h) as f64);
            let label = |x: f64, y: f64, align: u32, text: &str| {
                let text: Vec<u16> = text.encode_utf16().collect();
                SetTextAlign(dc, TEXT_ALIGN_OPTIONS(align));
                let _ = TextOutW(dc, x as i32, y as i32, &text);
            };
            const GRID: u32 = 0xFFD0_D0D0;
            for (f, name) in LINES {
                line(GRID, 1.0, &[p(x_of(f), top), p(x_of(f), bottom)]);
                for y in [top - 18.0, bottom + 4.0] { label(x_of(f), y, TA_CENTER, name); }
            }
            let step = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0].into_iter().find(|s| limit / s <= 6.0).unwrap_or(50.0);
            for i in -6..=6 {
                let db = i as f64 * step;
                if db.abs() > limit { continue; }
                line(if i == 0 { 0xFF40_4040 } else { GRID }, 1.0, &[p(left, y_of(db)), p(right, y_of(db))]);
                label(left - 5.0, y_of(db) - 7.0, TA_RIGHT, &format!("{db}dB"));
                label(right + 5.0, y_of(db) - 7.0, TA_LEFT, &format!("{db}dB"));
            }
            line(0xFF40_4040, 1.0, &[p(left, top), p(left, bottom)]);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let n = self.curve.gains.len();
            let points: Vec<PointF> = self.curve.gains.iter().enumerate().map(|(i, db)| p(left + w as f64 * i as f64 / (n - 1) as f64, y_of(*db))).collect();
            line(0xFFC8_1E28, 2.0, &points);
            GdipDeleteGraphics(g);
            SetTextColor(dc, COLORREF(0x0028_1EC8));
            let top_gain = self.curve.gains.iter().copied().fold(f64::MIN, f64::max);
            label(right - 6.0, top + 4.0, TA_RIGHT, &format!("{top_gain:.1} dB"));
            label(left + 6.0, bottom - 18.0, TA_LEFT, &self.curve.note);
            SelectObject(dc, old);
        }
    }
}

const TA_LEFT: u32 = 0;
const TA_RIGHT: u32 = 2;
const TA_CENTER: u32 = 6;

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let graph = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Graph;
    match msg {
        WM_NCCREATE => { SetWindowLongPtrW(h, GWLP_USERDATA, (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as isize); }
        WM_DESTROY if !graph.is_null() => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            drop(Box::from_raw(graph));
            if let Result::Ok(owner) = GetWindow(h, GW_OWNER) { win::post(owner, CLOSED, 0, 0); }
        }
        _ if graph.is_null() => {}
        CURVE => {
            (*graph).curve = *Box::from_raw(l.0 as *mut Curve);
            let _ = InvalidateRect(Some(h), None, false);
            return LRESULT(0);
        }
        WM_SIZE => { let _ = InvalidateRect(Some(h), None, false); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_KEYDOWN if w.0 == 27 => win::post(h, WM_CLOSE, 0, 0),
        WM_GETMINMAXINFO => (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 420, y: 240 },
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let r = win::client(h);
            // Drawn off screen first, so nothing flickers.
            let memory = CreateCompatibleDC(Some(dc));
            let bitmap = CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1));
            let old = SelectObject(memory, bitmap.into());
            (*graph).draw(memory, r);
            let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(memory), 0, 0, SRCCOPY);
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

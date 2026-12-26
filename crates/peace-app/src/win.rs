//! Thin wrappers around the Win32 calls the windows share.
use crate::layout::Font;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub fn instance() -> HINSTANCE {
    // SAFETY: the handle of the running program is always valid.
    unsafe { GetModuleHandleW(PCWSTR::null()).map(|m| m.into()).unwrap_or_default() }
}

pub fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    // SAFETY: callers pass values that fit the message; pointers outlive the call.
    unsafe { SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

/// Sends a message whose last value is a text.
pub fn send_text(h: HWND, msg: u32, w: usize, text: &str) -> isize {
    let text = HSTRING::from(text);
    send(h, msg, w, text.as_ptr() as isize)
}

pub fn post(h: HWND, msg: u32, w: usize, l: isize) {
    // SAFETY: posting to a window that is gone fails without harm.
    unsafe { let _ = PostMessageW(Some(h), msg, WPARAM(w), LPARAM(l)); }
}

pub fn text(h: HWND) -> String {
    // SAFETY: the buffer has the length that is passed along.
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut buffer) as usize;
        String::from_utf16_lossy(&buffer[..n])
    }
}

/// Changes a text only if it is different, so nothing is redrawn in vain.
/// The window a control is in.
#[cfg(test)]
pub fn parent(h: HWND) -> HWND {
    // SAFETY: plain window call.
    unsafe { GetParent(h).unwrap_or_default() }
}

pub fn set_text(h: HWND, new: &str) {
    if text(h) != new {
        // SAFETY: the string outlives the call.
        unsafe { let _ = SetWindowTextW(h, &HSTRING::from(new)); }
    }
}

pub fn show(h: HWND, visible: bool) {
    if (style(h) & WS_VISIBLE.0 != 0) != visible {
        // SAFETY: plain window call.
        unsafe { let _ = ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE }); }
    }
}

pub fn enable(h: HWND, on: bool) {
    if !crate::skin::enable(h, on) && (style(h) & WS_DISABLED.0 == 0) != on {
        // SAFETY: plain window call.
        unsafe { let _ = EnableWindow(h, on); }
    }
}

pub fn style(h: HWND) -> u32 {
    // SAFETY: plain window call.
    unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 }
}

pub fn client(h: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: the rectangle outlives the call.
    unsafe { let _ = GetClientRect(h, &mut r); }
    r
}

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: the rectangle outlives the call.
    unsafe { let _ = GetWindowRect(h, &mut r); }
    r
}

pub fn cursor() -> POINT {
    let mut p = POINT::default();
    // SAFETY: the point outlives the call.
    unsafe { let _ = GetCursorPos(&mut p); }
    p
}

pub fn pressed(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain call.
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// The usable part of the screen a point is on.
/// The build number of Windows and its revision, or zeros.
pub fn windows_build() -> (u32, u32) {
    use windows::{core::w, Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ}};
    const KEY: windows::core::PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let (mut text, mut size, mut revision, mut four) = ([0u16; 16], 32u32, 0u32, 4u32);
    // SAFETY: both buffers have the stated sizes.
    let found = unsafe {
        let _ = RegGetValueW(HKEY_LOCAL_MACHINE, KEY, w!("UBR"), RRF_RT_REG_DWORD, None, Some(&mut revision as *mut u32 as _), Some(&mut four));
        RegGetValueW(HKEY_LOCAL_MACHINE, KEY, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as _), Some(&mut size))
    };
    let build = String::from_utf16_lossy(&text).trim_end_matches('\0').parse().unwrap_or(0);
    if found.is_ok() { (build, revision) } else { (0, 0) }
}

pub fn work_area(p: POINT) -> RECT {
    // The tests expect the same sizes on every computer, also on the small screens of build servers.
    if cfg!(test) { return RECT { left: 0, top: 0, right: 2560, bottom: 1400 }; }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the structure knows its own size.
    unsafe { let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut info); }
    info.rcWork
}

/// Paints a window off screen first, so nothing flickers.
pub fn paint(h: HWND, draw: impl FnOnce(HDC, RECT)) {
    // SAFETY: everything that is created here is released again.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let r = client(h);
        let memory = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1));
        let old = SelectObject(memory, bitmap.into());
        draw(memory, r);
        let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(memory), 0, 0, SRCCOPY);
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        let _ = EndPaint(h, &ps);
    }
}

/// Space the frame takes around the client area.
pub fn frame(style: WINDOW_STYLE, ex: WINDOW_EX_STYLE) -> (i32, i32, i32, i32) {
    let mut r = RECT::default();
    // SAFETY: the rectangle outlives the call.
    unsafe { let _ = AdjustWindowRectEx(&mut r, style, false, ex); }
    (-r.left, -r.top, r.right - r.left, r.bottom - r.top)
}

/// The fonts of the window, freed with it.
pub struct Fonts([HFONT; 7]);

impl Fonts {
    /// The size in points, and the font of the list of configurations if it has its own.
    pub fn new(size: f64, list: &str) -> Self {
        let scale = size / 8.5;
        let font_of = |height: i32, weight, underline, quality, face: &str| {
            let mut f = LOGFONTW { lfHeight: (height as f64 * scale).round() as i32, lfWeight: weight, lfUnderline: underline, lfCharSet: DEFAULT_CHARSET, lfQuality: quality, ..Default::default() };
            for (to, from) in f.lfFaceName.iter_mut().zip(face.encode_utf16()) { *to = from as _; }
            // SAFETY: the description outlives the call.
            unsafe { CreateFontIndirectW(&f) }
        };
        let font = |height, underline, quality, face: &str| font_of(height, 400, underline, quality, face);
        // The same fonts AutoIt creates for Peace.
        Fonts([
            font(-11, 0, DEFAULT_QUALITY, "MS Shell Dlg"), font(-10, 0, PROOF_QUALITY, ""), font(-11, 1, PROOF_QUALITY, ""),
            font(-9, 0, PROOF_QUALITY, ""), font(-12, 0, DEFAULT_QUALITY, "Consolas"),
            font(-11, 0, DEFAULT_QUALITY, if list.is_empty() { "MS Shell Dlg" } else { list }),
            font_of(-12, 700, 0, DEFAULT_QUALITY, "MS Shell Dlg"),
        ])
    }
    pub fn get(&self, f: Font) -> HFONT {
        self.0[f as usize]
    }
    pub fn width(&self, text: &str, f: Font) -> i32 {
        let mut size = SIZE::default();
        let text: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the device context is released with the old font back in it.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, self.get(f).into());
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
        }
        size.cx
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: created in `new`, and no window uses them any more.
        for f in self.0 { unsafe { let _ = DeleteObject(f.into()); } }
    }
}

pub fn register(class: PCWSTR, proc: WNDPROC, icon: HICON) {
    // SAFETY: the class description is copied; registering twice fails without harm.
    unsafe {
        let c = WNDCLASSW {
            lpfnWndProc: proc, hInstance: instance(), lpszClassName: class, hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hbrBackground: GetSysColorBrush(COLOR_BTNFACE), ..Default::default()
        };
        RegisterClassW(&c);
    }
}

/// Creates a control. The handle is only empty when Windows has none left.
#[allow(clippy::too_many_arguments)]
pub fn control(parent: HWND, id: u16, class: PCWSTR, text: &str, (x, y, cx, cy): (i32, i32, i32, i32), style: u32, ex: u32, font: HFONT) -> HWND {
    // SAFETY: all values are owned by the caller for the time of the call.
    let h = unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(ex), class, &HSTRING::from(text), WINDOW_STYLE(style), x, y, cx, cy, Some(parent), Some(HMENU(id as usize as _)), Some(instance()), None)
            .unwrap_or_default()
    };
    send(h, WM_SETFONT, font.0 as usize, 0);
    // A list cuts its height to whole lines, at first with the wrong font.
    // SAFETY: plain window call, and names of classes are constant texts.
    unsafe { if [w!("ListBox"), w!("ComboBox")].iter().any(|c| c.as_wide() == class.as_wide()) { let _ = SetWindowPos(h, None, x, y, cx, cy, SWP_NOZORDER | SWP_NOACTIVATE); } }
    crate::skin::dress_new(h);
    h
}

pub const EDIT: PCWSTR = w!("Edit");
pub const BUTTON: PCWSTR = w!("Button");
pub const STATIC: PCWSTR = w!("Static");

/// Where a control is in its window.
pub fn area_in(window: HWND, control: HWND) -> RECT {
    let r = window_rect(control);
    let mut p = POINT { x: r.left, y: r.top };
    // SAFETY: the point outlives the call.
    unsafe { let _ = ScreenToClient(window, &mut p); }
    RECT { left: p.x, top: p.y, right: p.x + r.right - r.left, bottom: p.y + r.bottom - r.top }
}

/// All controls of a window.
pub fn children(h: HWND) -> Vec<HWND> {
    let mut all = Vec::new();
    // SAFETY: plain window calls.
    unsafe {
        let mut next = GetWindow(h, GW_CHILD);
        while let Ok(c) = next { all.push(c); next = GetWindow(c, GW_HWNDNEXT); }
    }
    all
}

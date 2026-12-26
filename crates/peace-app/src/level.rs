//! The level bar. Windows' own progress bar animates: it lags behind the sound
//! and redraws all the time. This one looks the same but only paints the part
//! that changed, once for every pixel the level moves. Themes bring pictures for it.
use crate::{skin, win};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
};

pub const CLASS: PCWSTR = w!("PeaceRsLevel");
/// The new length of the bar in pixels, and where the highest level of the last second was, or 0.
pub const LENGTH: u32 = WM_APP + 1;

const MARK: i32 = 5;

struct Bar {
    length: i32,
    mark: i32,
    size: RECT,
    /// The empty bar and the full bar, drawn once.
    dc: [HDC; 2],
    bitmap: [HBITMAP; 2],
    old: [HGDIOBJ; 2],
    paints: isize,
}

pub fn register() {
    win::register(CLASS, Some(procedure), HICON::default());
}

/// Pixels the bar can fill: the frame takes one on each side.
pub fn span(width: i32) -> i32 {
    width - 2
}

impl Bar {
    fn new(h: HWND) -> Self {
        let r = win::client(h);
        // SAFETY: everything created here is released in `drop`, except the theme and screen handles released below.
        unsafe {
            let screen = GetDC(Some(h));
            let look = skin::look();
            let pictures = look.level_pictures((r.right, r.bottom));
            let theme = if pictures.is_some() { HTHEME::default() } else { OpenThemeData(Some(h), w!("PROGRESS")) };
            let mut bar = Bar { length: 0, mark: 0, size: r, dc: [HDC::default(); 2], bitmap: [HBITMAP::default(); 2], old: [HGDIOBJ::default(); 2], paints: 0 };
            for full in 0..2 {
                bar.dc[full] = CreateCompatibleDC(Some(screen));
                bar.bitmap[full] = CreateCompatibleBitmap(screen, r.right.max(1), r.bottom.max(1));
                bar.old[full] = SelectObject(bar.dc[full], bar.bitmap[full].into());
                FillRect(bar.dc[full], &r, look.back());
                if let Some(p) = &pictures {
                    p[full].draw(bar.dc[full], 0, 0, 255);
                } else if let Some([_, line, empty]) = look.all_dark().filter(|_| full == 0) {
                    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
                    FillRect(bar.dc[full], &r, look.brush(line));
                    FillRect(bar.dc[full], &inner, look.brush(empty));
                } else if theme.is_invalid() {
                    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
                    FillRect(bar.dc[full], &r, GetSysColorBrush(COLOR_BTNSHADOW));
                    FillRect(bar.dc[full], &inner, GetSysColorBrush(if full == 1 { COLOR_HIGHLIGHT } else { COLOR_WINDOW }));
                } else {
                    let _ = DrawThemeBackground(theme, bar.dc[full], PP_TRANSPARENTBAR.0, PBBS_NORMAL.0, &r, None);
                    let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
                    if full == 1 { let _ = DrawThemeBackground(theme, bar.dc[full], PP_FILL.0, PBFS_NORMAL.0, &inner, None); }
                }
            }
            if !theme.is_invalid() { let _ = CloseThemeData(theme); }
            ReleaseDC(Some(h), screen);
            bar
        }
    }

    fn draw(&mut self, dc: HDC, part: RECT) {
        let edge = if self.length > 0 { self.length + 1 } else { 0 };
        let split = edge.clamp(part.left, part.right);
        self.paints += 1;
        let mark = (self.mark - MARK).clamp(split, part.right.max(split));
        let after = (self.mark).clamp(mark, part.right.max(mark));
        for (full, left, right) in [(1, part.left, split), (0, split, mark), (1, mark, after), (0, after, part.right)] {
            let left = left.max(part.left);
            if right > left {
                // SAFETY: both device contexts are alive.
                unsafe { let _ = BitBlt(dc, left, part.top, right - left, part.bottom - part.top, Some(self.dc[full]), left, part.top, SRCCOPY); }
            }
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        for i in 0..2 {
            // SAFETY: created in `new`.
            unsafe {
                SelectObject(self.dc[i], self.old[i]);
                let _ = DeleteObject(self.bitmap[i].into());
                let _ = DeleteDC(self.dc[i]);
            }
        }
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let bar = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Bar;
    match msg {
        WM_CREATE => {
            SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(Box::new(Bar::new(h))) as isize);
            return LRESULT(0);
        }
        WM_DESTROY if !bar.is_null() => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            drop(Box::from_raw(bar));
        }
        _ if bar.is_null() => {}
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE if win::client(h) == (*bar).size => return LRESULT(0),
        WM_SIZE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
            let mut new = Bar::new(h);
            (new.length, new.mark) = ((*bar).length, (*bar).mark);
            *bar = new;
            let _ = InvalidateRect(Some(h), None, false);
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            (*bar).draw(dc, ps.rcPaint);
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            win::post(GetParent(h).unwrap_or_default(), WM_COMMAND, GetDlgCtrlID(h) as u16 as usize, h.0 as isize);
            return LRESULT(0);
        }
        LENGTH => {
            let (old, new) = ((*bar).length, w.0 as i32);
            let old_mark = std::mem::replace(&mut (*bar).mark, l.0 as i32);
            if old_mark != l.0 as i32 {
                // Both places of the mark, and the end of the bar between them.
                (*bar).length = new;
                let r = win::client(h);
                let ends = [old, new, old_mark - MARK, l.0 as i32 - MARK, old_mark, l.0 as i32];
                let dc = GetDC(Some(h));
                (*bar).draw(dc, RECT { left: ends.into_iter().min().unwrap_or(0).max(0), top: 0, right: (ends.into_iter().max().unwrap_or(0) + 1).min(r.right), bottom: r.bottom });
                ReleaseDC(Some(h), dc);
            } else if old != new {
                if GetDlgCtrlID(h) as u16 == crate::layout::id::METER { crate::measure::moved(); }
                (*bar).length = new;
                let dc = GetDC(Some(h));
                let r = win::client(h);
                (*bar).draw(dc, RECT { left: old.min(new), top: 0, right: (old.max(new) + 1).min(r.right), bottom: r.bottom });
                ReleaseDC(Some(h), dc);
            }
            return LRESULT(0);
        }
        // For tests: the length, the number of paints and the width of the pictures.
        PBM_GETPOS => return LRESULT((*bar).length as isize),
        PBM_GETSTEP => return LRESULT((*bar).paints),
        PBM_GETRANGE => return LRESULT((*bar).size.right as isize),
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

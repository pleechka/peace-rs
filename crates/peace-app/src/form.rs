//! Small dialogs: a list of controls, shown until one of them closes the dialog.
use crate::{layout::Font, skin, win::{self, Fonts}};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        UI::{Controls::BST_CHECKED, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
};

pub const OK: u16 = 1;
pub const CANCEL: u16 = 2;

const LABEL: u32 = 0x5000_0100;
const EDIT: u32 = 0x5001_0080;
const LINES: u32 = 0x5021_1044;
const BUTTON: u32 = 0x5001_0000;
const CHECK: u32 = 0x5001_0003;

/// Left, top, width and height.
type Area = (i32, i32, i32, i32);

pub struct Form<'a> {
    title: &'a str,
    size: (i32, i32),
    /// Number, class, style, text and place.
    items: Vec<(u16, PCWSTR, u32, String, Area)>,
    /// Called for every click and change; `true` closes the dialog.
    act: &'a mut dyn FnMut(HWND, u16, u16) -> bool,
    fonts: &'a Fonts,
}

impl<'a> Form<'a> {
    pub fn new(fonts: &'a Fonts, title: &'a str, size: (i32, i32), act: &'a mut dyn FnMut(HWND, u16, u16) -> bool) -> Self {
        Form { title, size, items: Vec::new(), act, fonts }
    }
    pub fn label(&mut self, id: u16, x: i32, y: i32, w: i32, text: &str) {
        let w = if w == 0 { self.fonts.width(text, Font::Normal) + 8 } else { w };
        self.items.push((id, win::STATIC, LABEL, text.into(), (x, y, w, 20)));
    }
    pub fn edit(&mut self, id: u16, x: i32, y: i32, w: i32, text: &str) {
        self.items.push((id, win::EDIT, EDIT, text.into(), (x, y, w, 20)));
    }
    pub fn secret(&mut self, id: u16, x: i32, y: i32, w: i32) {
        self.items.push((id, win::EDIT, EDIT | ES_PASSWORD as u32, String::new(), (x, y, w, 20)));
    }
    pub fn lines(&mut self, id: u16, area: Area, text: &str) {
        self.items.push((id, win::EDIT, LINES, text.into(), area));
    }
    pub fn button(&mut self, id: u16, x: i32, y: i32, text: &str) {
        self.items.push((id, win::BUTTON, BUTTON, text.into(), (x, y, 88, 25)));
    }
    pub fn wide_button(&mut self, id: u16, x: i32, y: i32, w: i32, text: &str) {
        self.items.push((id, win::BUTTON, BUTTON, text.into(), (x, y, w, 25)));
    }
    pub fn check(&mut self, id: u16, x: i32, y: i32, text: &str) {
        let w = self.fonts.width(text, Font::Normal) + 24;
        self.items.push((id, win::BUTTON, CHECK, text.into(), (x, y, w, 18)));
    }

    /// True when the dialog was closed with something else than cancel.
    pub fn show(mut self, owner: HWND) -> bool {
        #[repr(C, align(4))]
        struct Template(DLGTEMPLATE, [u16; 3]);
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WINDOW_STYLE(DS_MODALFRAME as u32);
        let template = Template(DLGTEMPLATE { style: style.0, dwExtendedStyle: 0, cdit: 0, x: 0, y: 0, cx: 100, cy: 100 }, [0; 3]);
        // SAFETY: template and form outlive the dialog, which is modal.
        unsafe { DialogBoxIndirectParamW(Some(win::instance()), &template.0, Some(owner), Some(procedure), LPARAM(&mut self as *mut Form as isize)) == OK as isize }
    }

    fn create(&mut self, h: HWND) {
        let owner = win::window_rect(unsafe { GetWindow(h, GW_OWNER) }.unwrap_or_default());
        let (_, _, fw, fh) = win::frame(WINDOW_STYLE(win::style(h)), WINDOW_EX_STYLE(0));
        let (w, height) = (self.size.0 + fw, self.size.1 + fh);
        let work = win::work_area(POINT { x: (owner.left + owner.right) / 2, y: (owner.top + owner.bottom) / 2 });
        let x = ((owner.left + owner.right - w) / 2).clamp(work.left, (work.right - w).max(work.left));
        let y = ((owner.top + owner.bottom - height) / 2).clamp(work.top, (work.bottom - height).max(work.top));
        // SAFETY: plain window call.
        unsafe { let _ = SetWindowPos(h, None, x, y, w, height, SWP_NOZORDER); }
        win::set_text(h, self.title);
        for (id, class, style, text, area) in &self.items {
            let ex = if *style == EDIT || *style == LINES { 0x200 } else { 0 };
            win::control(h, *id, *class, text, *area, *style, ex, self.fonts.get(Font::Normal));
        }
        if let Some(first) = self.items.iter().find(|i| i.2 == EDIT || i.1 == win::BUTTON) {
            let edit = item(h, first.0);
            win::send(edit, windows::Win32::UI::Controls::EM_SETSEL, 0, -1);
            // SAFETY: plain window call.
            unsafe { let _ = SetFocus(Some(edit)); }
        }
    }
}

pub fn item(h: HWND, id: u16) -> HWND {
    // SAFETY: plain window call.
    unsafe { GetDlgItem(Some(h), id as i32).unwrap_or_default() }
}

pub fn checked(h: HWND, id: u16) -> bool {
    win::send(item(h, id), BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

pub fn set_checked(h: HWND, id: u16, on: bool) {
    win::send(item(h, id), BM_SETCHECK, on as usize, 0);
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if let Some(r) = skin::message(h, msg, w, l, 0..0, |_| false) {
        // Brushes are returned themselves, everything else goes this way.
        if msg != WM_NOTIFY { return r.0; }
        SetWindowLongPtrW(h, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT as i32), r.0);
        return 1;
    }
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l.0);
        let form = &mut *(l.0 as *mut Form);
        form.create(h);
        skin::dress_new_window(h);
        (form.act)(h, 0, 0);
        return 0;
    }
    if msg == WM_COMMAND {
        let form = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Form;
        let (id, code) = (w.0 as u16, (w.0 >> 16) as u16);
        if id == CANCEL {
            let _ = EndDialog(h, 0);
        } else if !form.is_null() && id != 0 && ((*form).act)(h, id, code) {
            let _ = EndDialog(h, OK as isize);
        }
        return 1;
    }
    0
}

/// The list of filter kinds under a filter button. Tells its owner the choice
/// with `CHOSEN` and disappears when something else is clicked.
pub const CHOSEN: u32 = WM_APP + 8;
const FILTERS: PCWSTR = w!("PeaceRsFilters");

pub fn filters(owner: HWND, at: POINT, band_w: i32, fonts: &Fonts, choices: &[(isize, String)]) -> HWND {
    const ROW: i32 = 18;
    win::register(FILTERS, Some(popup), HICON::default());
    let label_w = choices.iter().map(|c| fonts.width(&c.1, Font::Normal) + 8).max().unwrap_or(0).max(220);
    let style = WS_POPUP | WS_DLGFRAME;
    let (_, _, fw, fh) = win::frame(style, WS_EX_TOPMOST);
    let (w, h) = (band_w + label_w + fw, choices.len() as i32 * ROW + fh);
    let work = win::work_area(at);
    let (x, y) = (at.x.min(work.right - w).max(work.left), at.y.min(work.bottom - h).max(work.top));
    // SAFETY: plain window calls; the window frees itself.
    unsafe {
        let popup = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, FILTERS, w!(""), style, x, y, w, h, Some(owner), None, Some(win::instance()), None).unwrap_or_default();
        for (i, (picture, text)) in choices.iter().enumerate() {
            let (id, y) = (100 + i as u16, i as i32 * ROW);
            let b = win::control(popup, id, win::BUTTON, text, (0, y, band_w, ROW), BUTTON | 0x80, 0, fonts.get(Font::Normal));
            win::send(b, BM_SETIMAGE, 0, *picture);
            win::control(popup, id, win::STATIC, text, (band_w + 3, y + 2, label_w - 3, ROW - 2), LABEL, 0, fonts.get(Font::Normal));
        }
        popup
    }
}

unsafe extern "system" fn popup(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = skin::message(h, msg, w, l, 0..0, |_| false) { return r; }
    match msg {
        WM_COMMAND if (w.0 as u16) >= 100 => {
            if let Result::Ok(owner) = GetWindow(h, GW_OWNER) { win::post(owner, CHOSEN, (w.0 as u16 - 100) as usize, 0); }
            win::post(h, WM_CLOSE, 0, 0);
        }
        WM_COMMAND if w.0 as u16 == CANCEL => win::post(h, WM_CLOSE, 0, 0),
        WM_ACTIVATE if w.0 as u16 == WA_INACTIVE as u16 => win::post(h, WM_CLOSE, 0, 0),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}

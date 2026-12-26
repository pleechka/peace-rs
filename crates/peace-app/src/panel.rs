//! Windows beside the main window: effects, commands, settings and so on.
//! They only hold controls; whatever happens in them is posted to the main window.
use crate::{knob::{self, Kind as Knob}, layout::Font, picture::{Icon, Picture}, skin, win::{self, Fonts}};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*},
    },
};

pub const CLASS: PCWSTR = w!("PeaceRsPanel");
const OWNER: PCWSTR = w!("Owner");
/// The smallest inner size, if the texts need more than `Kind::smallest`.
const LEAST: PCWSTR = w!("Least");
/// To the main window: `Event` packed into both values.
pub const EVENT: u32 = WM_APP + 20;
/// To the main window: the panel of this kind wants to close.
pub const CLOSED: u32 = WM_APP + 21;

/// Codes for events that are no plain notification of a control.
pub const KNOB: u16 = 0xFF01;
pub const SCROLL: u16 = 0xFF02;
pub const RESIZED: u16 = 0xFF03;
pub const NOTIFY: u16 = 0xFF04;
/// The mouse button is still held down on a picture.
pub const HELD: u16 = 0xFF05;

/// This button moves the window that holds it.
pub const DRAG: u16 = 103;

/// A label its window paints.
pub const SS_OWNERDRAW: u32 = 0xD;

/// Texts with these numbers look and act like links.
pub const LINKS: std::ops::Range<u16> = 90..100;
/// Added to the number of a knob: its title, its two ends and its value.
const PARTS: [u16; 4] = [10000, 20000, 30000, 40000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind { Effects = 1, Routing, Surround, Upmix, EffectSettings, Commands, Predefined, Shortcut, Export, TrayVolume, Volume, Balance, Hotkey, Save, Settings, SliderKeys, Look, Themes, Mode, Updated, NotInstalled, NewVersion, Slider, Translate, Graph, GraphSettings, GraphSelect, GraphSave, AutoEq, Import, Introduction, Hearing, UseResult, Automation, Set, AboutGain, Meters, ForceMute, Midi, MidiOptions, Setup, NoEffect }

impl Kind {
    const ALL: [Kind; 42] = [Kind::Effects, Kind::Routing, Kind::Surround, Kind::Upmix, Kind::EffectSettings, Kind::Commands, Kind::Predefined, Kind::Shortcut, Kind::Export, Kind::TrayVolume, Kind::Volume, Kind::Balance, Kind::Hotkey, Kind::Save, Kind::Settings, Kind::SliderKeys, Kind::Look, Kind::Themes, Kind::Mode, Kind::Updated, Kind::NotInstalled, Kind::NewVersion, Kind::Slider, Kind::Translate, Kind::Graph, Kind::GraphSettings, Kind::GraphSelect, Kind::GraphSave, Kind::AutoEq, Kind::Import, Kind::Introduction, Kind::Hearing, Kind::UseResult, Kind::Automation, Kind::Set, Kind::AboutGain, Kind::Meters, Kind::ForceMute, Kind::Midi, Kind::MidiOptions, Kind::Setup, Kind::NoEffect];
    pub fn from(n: usize) -> Option<Kind> {
        Self::ALL.into_iter().find(|k| *k as usize == n)
    }
    /// The name Peace stores the place of the window under.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Effects => "Effects", Kind::Routing => "Routing", Kind::Surround => "Surround", Kind::Upmix => "Upmix", Kind::EffectSettings => "Effects Settings",
            Kind::Commands => "Commands", Kind::Shortcut => "Shortcut", Kind::Export => "Export", Kind::Hotkey => "Hotkey", Kind::Save | Kind::Set => "Save", Kind::Automation => "Automation", Kind::Settings => "Settings", Kind::SliderKeys => "Sliders Keys Settings", Kind::Look => "Skins Settings", Kind::Themes => "Themes Settings",
            Kind::Translate => "Translation", Kind::Import => "Import", Kind::Hearing => "Test", Kind::UseResult => "Use", Kind::Graph => "Graph", Kind::GraphSettings => "Graph Settings", Kind::Meters => "Peak Meters", Kind::Midi => "Midi", Kind::MidiOptions => "Midi Settings",
            Kind::Predefined | Kind::TrayVolume | Kind::Volume | Kind::Balance | Kind::Mode | Kind::Updated | Kind::NotInstalled | Kind::NewVersion | Kind::Slider | Kind::GraphSelect | Kind::GraphSave | Kind::AutoEq | Kind::Introduction | Kind::AboutGain | Kind::ForceMute | Kind::Setup | Kind::NoEffect => "",
        }
    }
    /// All windows whose place is remembered.
    pub fn names() -> impl Iterator<Item = &'static str> { Self::ALL.into_iter().map(Kind::name).filter(|n| !n.is_empty()) }
    /// Disappears when something else is clicked.
    fn popup(self) -> bool { matches!(self, Kind::Predefined | Kind::TrayVolume | Kind::Slider | Kind::GraphSelect) }
    /// Appears beside the mouse instead of in the middle.
    pub fn at_mouse(self) -> bool { self.name().is_empty() && !matches!(self, Kind::Mode | Kind::Updated | Kind::NotInstalled | Kind::NewVersion | Kind::GraphSave | Kind::AutoEq | Kind::Introduction | Kind::AboutGain | Kind::ForceMute | Kind::Setup | Kind::NoEffect) }
    /// Stays above all programs, whatever happens to the main window.
    pub fn floating(self) -> bool { matches!(self, Kind::TrayVolume | Kind::Volume | Kind::Balance) }
    /// The smallest inner size of a window whose size can be changed.
    pub fn smallest(self) -> Option<(i32, i32)> {
        match self { Kind::Commands => Some((5 + 6 * 93 + 150, 450)), Kind::Graph => Some((600, 250)), Kind::Meters => Some((150, 16)), _ => None }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Event { pub kind: Kind, pub id: u16, pub code: u16, pub value: isize }

impl Event {
    pub fn unpack(w: usize, l: isize) -> Option<Event> {
        Some(Event { kind: Kind::from(w >> 32)?, id: w as u16, code: (w >> 16) as u16, value: l })
    }
}

pub struct Panel {
    pub kind: Kind,
    pub hwnd: HWND,
    pub tips: HWND,
    fonts: Rc<Fonts>,
    icons: RefCell<Vec<Icon>>,
    /// Controls with a picture that belongs to the main window.
    pictures: RefCell<Vec<(u16, isize)>>,
    /// What fields show; each field knows the address of its own.
    shown: RefCell<HashMap<u16, Box<Shown>>>,
}

/// A knob or switch with its texts, placed like in Peace's knob library.
pub struct Spot {
    pub id: u16,
    pub at: (i32, i32),
    pub kind: Knob,
    pub default: f64,
    pub title: &'static str,
    pub hint: String,
    /// What is at the left and at the right end.
    pub ends: (String, String),
    /// Below: the middle of a switch, or how a dial shows its value.
    pub text: &'static str,
}

impl Spot {
    /// Title, left end, right end and the text below: the area of each, across measured from the knob, and how it is aligned.
    /// No area is larger than its text, or it would cover the texts of the next knob.
    fn parts(&self, fonts: &Fonts) -> [(RECT, u32, String); 4] {
        const SIZE: f64 = 8.5;
        const GAP: f64 = 6.0;
        const LEFT: u32 = 0;
        const CENTER: u32 = 1;
        const RIGHT: u32 = 2;
        // The place of a text: its left end, its middle or its right end.
        let part = |x: f64, y: f64, align: u32, text: String, font: Font| {
            let w = fonts.width(&text, font) + 2;
            let left = (x - w as f64 * align as f64 / 2.0).round() as i32;
            let top = (self.at.1 as f64 + y) as i32;
            (RECT { left, top, right: left + w, bottom: top + if font == Font::Normal { 14 } else { 13 } }, align, text)
        };
        let title = |middle: f64| part(middle, -GAP - 1.2 * SIZE, CENTER, self.title.into(), Font::Normal);
        let (left, right) = (self.ends.0.clone(), self.ends.1.clone());
        match self.kind {
            Knob::Switch { .. } => {
                let (w, h) = (knob::SWITCH.0 as f64, knob::SWITCH.1 as f64);
                let at = h / 2.0 - 0.8 * SIZE;
                [title(w / 2.0), part(3.0 - GAP, at, RIGHT, left, Font::Small), part(w + GAP, at, LEFT, right, Font::Small),
                    part(w / 2.0, h + GAP - 0.2 * SIZE, CENTER, self.text.into(), Font::Small)]
            }
            Knob::Dial { low, high, step, angle, .. } => {
                let half = knob::DIAL as f64 / 2.0;
                let (sin, cos) = (angle as f64 - 90.0).to_radians().sin_cos();
                let at = half - SIZE * (210.0 - angle as f64) / 180.0 + (half + GAP) * sin;
                let away = half + (half + GAP) * cos - SIZE / 3.0;
                // As wide as the longest value. Peace has it three pixels higher, where it cuts off the g and p of the ends.
                let value = [low, low + step, self.default, high - step, high].map(|v| knob::fill(self.text, v)).into_iter().max_by_key(|t| fonts.width(t, Font::Small)).unwrap_or_default();
                [title(half), part(2.0 * half - away - 2.0, at, RIGHT, left, Font::Small), part(away + 3.0, at, LEFT, right, Font::Small),
                    part(half + 1.0, 2.0 * half + GAP - 0.2 * SIZE + 3.0, CENTER, value, Font::Small)]
            }
        }
    }

    /// All it takes up, across measured from the knob.
    pub fn areas(&self, fonts: &Fonts) -> Vec<RECT> {
        let (w, h) = match self.kind { Knob::Switch { .. } => knob::SWITCH, Knob::Dial { .. } => (knob::DIAL, knob::DIAL) };
        let own = RECT { left: 0, top: self.at.1, right: w, bottom: self.at.1 + h };
        self.parts(fonts).into_iter().filter(|p| !p.2.is_empty()).map(|p| p.0).chain([own]).collect()
    }
}

/// Things side by side: where each of them wants to be, and the areas it takes up, across measured from there.
pub type Row = Vec<(i32, Vec<RECT>)>;

/// Room between two texts, and between a text and the edge of the window.
const ROOM: i32 = 6;

/// How far `b` has to be from `a` on its left so that nothing touches.
fn apart(a: &[RECT], b: &[RECT]) -> Option<i32> {
    a.iter().flat_map(|a| b.iter().filter(|b| a.top < b.bottom && b.top < a.bottom).map(|b| a.right + ROOM - b.left)).max()
}

/// Moves everything to the right that is too near to its left neighbours or to the edge. Returns where the row ends.
fn push(row: &mut Row) -> i32 {
    let mut end = 0;
    for i in 0..row.len() {
        let (before, rest) = row.split_at_mut(i);
        let (x, areas) = &mut rest[0];
        *x = (*x).max(ROOM - areas.iter().map(|r| r.left).min().unwrap_or(0));
        for (other, theirs) in before { if let Some(d) = apart(theirs, areas) { *x = (*x).max(*other + d); } }
        end = end.max(*x + areas.iter().map(|r| r.right).max().unwrap_or(0) + ROOM);
    }
    end
}

/// The width a row needs at least.
pub fn least(row: &Row) -> i32 {
    push(&mut row.iter().map(|(_, areas)| (i32::MIN, areas.clone())).collect())
}

/// Moves things apart that would touch. Nothing moves without need. The row has to fit into the width.
pub fn spread(row: &mut Row, width: i32) {
    push(row);
    for i in (0..row.len()).rev() {
        let (rest, after) = row.split_at_mut(i + 1);
        let (x, areas) = &mut rest[i];
        *x = (*x).min(width - ROOM - areas.iter().map(|r| r.right).max().unwrap_or(0));
        for (other, theirs) in after { if let Some(d) = apart(areas, theirs) { *x = (*x).min(*other - d); } }
    }
}

/// The content of a field that is painted.
pub enum Shown { Nothing, Color(u32), Picture(Rc<Picture>) }

pub struct Setup<'a> {
    pub kind: Kind,
    pub title: &'a str,
    pub size: (i32, i32),
    /// Where the window was the last time; in the middle otherwise.
    pub at: Option<(i32, i32)>,
    pub icon: HICON,
}

type Area = (i32, i32, i32, i32);

#[allow(clippy::too_many_arguments)]
impl Panel {
    pub fn new(owner: HWND, fonts: Rc<Fonts>, s: Setup) -> Panel {
        win::register(CLASS, Some(procedure), s.icon);
        let style = match s.kind {
            Kind::Predefined | Kind::Balance | Kind::Slider | Kind::GraphSelect => WS_POPUP | WS_DLGFRAME,
            Kind::TrayVolume => WS_POPUP | WS_BORDER,
            Kind::Volume => WS_POPUP | WS_THICKFRAME,
            k => WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | if k.smallest().is_some() { WS_THICKFRAME | WS_CLIPCHILDREN } else { WINDOW_STYLE(0) },
        };
        let (ex, above) = if s.kind.floating() { (WS_EX_TOPMOST | WS_EX_TOOLWINDOW, None) } else if matches!(s.kind, Kind::Mode | Kind::Hearing | Kind::Setup) { (WS_EX_APPWINDOW, Some(owner)) } else if matches!(s.kind, Kind::Meters | Kind::ForceMute) { (WS_EX_TOPMOST, Some(owner)) } else { (WINDOW_EX_STYLE(0), Some(owner)) };
        let (_, _, fw, fh) = win::frame(style, ex);
        let (w, h) = (s.size.0 + fw, s.size.1 + fh);
        let around = win::window_rect(owner);
        let middle = POINT { x: (around.left + around.right) / 2, y: (around.top + around.bottom) / 2 };
        let at = s.at.map_or(POINT { x: middle.x - w / 2, y: middle.y - h / 2 }, |(x, y)| POINT { x, y });
        let work = win::work_area(if s.at.is_some() { at } else { middle });
        let (x, y) = (at.x.min(work.right - w).max(work.left), at.y.min(work.bottom - h).max(work.top));
        // SAFETY: plain window calls; the windows are destroyed in `drop`.
        unsafe {
            let hwnd = CreateWindowExW(ex, CLASS, &HSTRING::from(s.title), style, x, y, w, h, above, None, Some(win::instance()), None).unwrap_or_default();
            // Windows would hide a window together with its owner, so a floating one only knows it.
            let _ = SetPropW(hwnd, OWNER, Some(HANDLE(owner.0)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, s.kind as isize);
            skin::dress_new_window(hwnd);
            let tips = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(hwnd), None, Some(win::instance()), None).unwrap_or_default();
            win::send(tips, TTM_SETMAXTIPWIDTH, 0, 1000);
            Panel { kind: s.kind, hwnd, tips, fonts, icons: Default::default(), pictures: Default::default(), shown: Default::default() }
        }
    }

    /// Never lets the inner part get smaller than this.
    pub fn at_least(&self, (w, h): (i32, i32)) {
        // SAFETY: plain window call; the value is no pointer.
        unsafe { let _ = SetPropW(self.hwnd, LEAST, Some(HANDLE((w as usize | (h as usize) << 16) as _))); }
    }

    /// Another size of the inner part; the middle stays where it is.
    pub fn size(&self, (width, height): (i32, i32)) {
        self.widen(width);
        let (r, by) = (win::window_rect(self.hwnd), height - win::client(self.hwnd).bottom);
        let work = win::work_area(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
        let h = r.bottom - r.top + by;
        // SAFETY: plain window call.
        unsafe { let _ = SetWindowPos(self.hwnd, None, r.left, (r.top - by / 2).min(work.bottom - h).max(work.top), r.right - r.left, h, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    /// Another width of the inner part; the middle stays where it is.
    pub fn widen(&self, width: i32) {
        let (r, by) = (win::window_rect(self.hwnd), width - win::client(self.hwnd).right);
        let work = win::work_area(POINT { x: (r.left + r.right) / 2, y: r.top });
        let w = r.right - r.left + by;
        // SAFETY: plain window call.
        unsafe { let _ = SetWindowPos(self.hwnd, None, (r.left - by / 2).min(work.right - w).max(work.left), r.top, w, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
    }

    pub fn show(&self) {
        // SAFETY: plain window calls.
        unsafe {
            let _ = ShowWindow(self.hwnd, if IsIconic(self.hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    // ------------------------------------------------------------ building

    pub fn add(&self, id: u16, class: PCWSTR, area: Area, style: u32, ex: u32, font: Font, text: &str, tip: &str) -> HWND {
        let h = win::control(self.hwnd, id, class, text, area, 0x5000_0000 | style, ex, self.fonts.get(font));
        if !tip.is_empty() { self.tip(h, tip); }
        h
    }
    /// A width of 0 fits the text.
    pub fn label(&self, id: u16, x: i32, y: i32, w: i32, text: &str) -> HWND {
        self.add(id, win::STATIC, (x, y, if w == 0 { self.width(text) } else { w }, 20), 0x100, 0, Font::Normal, text, "")
    }
    /// A label with several lines.
    pub fn wrapped(&self, id: u16, area: Area, text: &str) {
        self.add(id, win::STATIC, area, 0x80, 0, Font::Normal, text, "");
    }
    /// A button that shows a picture; screen readers read its text. The picture has to live as long as the button.
    pub fn picture_button(&self, id: u16, area: Area, text: &str, picture: isize, tip: &str) {
        let h = self.add(id, win::BUTTON, area, 0x0001_0080, 0, Font::Normal, text, tip);
        win::send(h, BM_SETIMAGE, IMAGE_BITMAP.0 as usize, picture);
    }
    /// The same with a picture only this button shows.
    pub fn photo_button(&self, id: u16, area: Area, text: &str, picture: Picture, tip: &str) {
        self.picture_button(id, area, text, picture.handle(), tip);
        self.shown.borrow_mut().insert(id, Box::new(Shown::Picture(Rc::new(picture))));
    }
    /// A picture without a button around it that can be clicked. `repeats` tells the window again and again while the mouse holds it.
    pub fn image(&self, id: u16, area: Area, picture: isize, tip: &str, repeats: bool) {
        let h = self.add(id, win::STATIC, area, 0x10E, 0, Font::Normal, "", tip);
        win::send(h, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, picture);
        self.pictures.borrow_mut().push((id, picture));
        // SAFETY: the procedure removes itself together with the control.
        if repeats { unsafe { let _ = SetWindowSubclass(h, Some(repeating), 1, 0); } }
    }
    /// A small area in a colour.
    pub fn mark(&self, id: u16, area: Area, color: i32) {
        self.field(id, area, false, "");
        self.show_in(id, Shown::Color(color as u32));
    }
    pub fn link(&self, id: u16, x: i32, y: i32, text: &str, tip: &str) {
        self.add(id, win::STATIC, (x, y, self.fonts.width(text, Font::Link) + 12, 16), 0x100, 0, Font::Link, text, tip);
    }
    pub fn edit(&self, id: u16, x: i32, y: i32, w: i32, text: &str, tip: &str) -> HWND {
        self.add(id, win::EDIT, (x, y, w, 20), 0x0001_0080, 0x200, Font::Normal, text, tip)
    }
    pub fn button(&self, id: u16, x: i32, y: i32, w: i32, text: &str, tip: &str) -> HWND {
        self.add(id, win::BUTTON, (x, y, w, 25), 0x0001_0000, 0, Font::Normal, text, tip)
    }
    pub fn check(&self, id: u16, x: i32, y: i32, text: &str, tip: &str, on: bool) -> HWND {
        let h = self.add(id, win::BUTTON, (x, y, self.width(text) + 16, 18), 0x0001_0003, 0, Font::Normal, text, tip);
        win::send(h, BM_SETCHECK, on as usize, 0);
        h
    }
    pub fn combo(&self, id: u16, x: i32, y: i32, w: i32, lines: &[&str], chosen: usize, tip: &str) -> HWND {
        let h = self.add(id, w!("ComboBox"), (x, y, w, 300), 0x0021_0003, 0, Font::Normal, "", tip);
        fill(h, lines.iter().copied());
        win::send(h, CB_SETCURSEL, chosen, 0);
        h
    }
    /// A list with many lines that is only filled when somebody uses it, so a window with dozens of them opens at once.
    pub fn late_combo(&self, id: u16, x: i32, y: i32, w: i32, lines: &Rc<[String]>, chosen: usize, tip: &str) {
        let h = self.combo(id, x, y, w, &[&lines[chosen]], 0, tip);
        WAITING.with_borrow_mut(|all| all.insert(h.0 as usize, (lines.clone(), chosen)));
    }
    pub fn radio(&self, id: u16, x: i32, y: i32, text: &str, tip: &str, on: bool, first: bool) {
        let w = if text.is_empty() { 16 } else { self.width(text) + 16 };
        let h = self.add(id, win::BUTTON, (x, y, w, 18), 0x0000_0009 | if first { 0x0003_0000 } else { 0 }, 0, Font::Normal, text, tip);
        win::send(h, BM_SETCHECK, on as usize, 0);
    }
    pub fn group(&self, area: Area, text: &str) {
        self.add(0, win::BUTTON, area, 0x0000_0007, 0, Font::Normal, text, "");
    }
    pub fn list(&self, id: u16, area: Area, lines: &[&str], tip: &str) -> HWND {
        let h = self.add(id, w!("ListBox"), area, 0x0031_0101, 0x200, Font::Normal, "", tip);
        for l in lines { win::send_text(h, LB_ADDSTRING, 0, l); }
        win::send(h, LB_SETHORIZONTALEXTENT, lines.iter().map(|l| self.width(l)).max().unwrap_or(0) as usize, 0);
        h
    }
    /// Replaces the lines of a list and chooses one of them.
    pub fn relist(&self, id: u16, lines: &[String], chosen: Option<usize>) {
        let h = self.item(id);
        win::send(h, WM_SETREDRAW, 0, 0);
        win::send(h, LB_RESETCONTENT, 0, 0);
        for l in lines { win::send_text(h, LB_ADDSTRING, 0, l); }
        win::send(h, LB_SETHORIZONTALEXTENT, lines.iter().map(|l| self.width(l)).max().unwrap_or(0) as usize, 0);
        win::send(h, LB_SETCURSEL, chosen.unwrap_or(usize::MAX), 0);
        win::send(h, WM_SETREDRAW, 1, 0);
    }
    /// The chosen line of a list.
    pub fn line(&self, id: u16) -> Option<usize> { usize::try_from(win::send(self.item(id), LB_GETCURSEL, 0, 0)).ok() }
    /// A table for thousands of lines. It asks for their texts when it shows them; `rows` tells where from.
    pub fn table(&self, id: u16, area: Area, columns: &[(&str, i32)], tip: &str) {
        let h = self.add(id, WC_LISTVIEWW, area, 0x0001_0000 | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_OWNERDATA, 0x200, Font::Normal, "", tip);
        win::send(h, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize);
        for (i, (text, width)) in columns.iter().enumerate() {
            let text = HSTRING::from(*text);
            let column = LVCOLUMNW { mask: LVCF_TEXT | LVCF_WIDTH, cx: *width, pszText: PWSTR(text.as_ptr() as _), ..Default::default() };
            win::send(h, LVM_INSERTCOLUMNW, i, &column as *const _ as isize);
        }
    }
    /// Fills a table: how many lines there are and what each column of them says.
    pub fn rows(&self, id: u16, count: usize, text: Rc<Cells>) {
        let h = self.item(id);
        CELLS.with_borrow_mut(|all| all.insert(h.0 as usize, (count, text)));
        win::send(h, LVM_SETITEMCOUNT, count, 0);
        // SAFETY: plain window call.
        unsafe { let _ = InvalidateRect(Some(h), None, true); }
    }
    pub fn row(&self, id: u16) -> Option<usize> { usize::try_from(win::send(self.item(id), LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize)).ok() }
    /// Selects a line and brings it to the middle, or selects none.
    pub fn select_row(&self, id: u16, row: Option<usize>) {
        let h = self.item(id);
        let both = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
        let state = |on: bool| LVITEMW { stateMask: both, state: if on { both } else { Default::default() }, ..Default::default() };
        let Some(row) = row else { win::send(h, LVM_SETITEMSTATE, usize::MAX, &state(false) as *const _ as isize); return };
        win::send(h, LVM_SETITEMSTATE, row, &state(true) as *const _ as isize);
        let page = win::send(h, LVM_GETCOUNTPERPAGE, 0, 0);
        let top = win::send(h, LVM_GETTOPINDEX, 0, 0);
        if (top..top + page).contains(&(row as isize)) { return; }
        win::send(h, LVM_ENSUREVISIBLE, row.saturating_sub(page as usize / 2), 0);
        win::send(h, LVM_ENSUREVISIBLE, row + page as usize / 2, 0);
        win::send(h, LVM_ENSUREVISIBLE, row, 0);
    }
    /// A field for several lines.
    pub fn lines(&self, id: u16, area: Area, read_only: bool, tip: &str) -> HWND {
        self.add(id, win::EDIT, area, 0x0031_10C4 | if read_only { 0x800 } else { 0 }, 0x200, Font::Normal, "", tip)
    }
    pub fn bold(&self, id: u16, x: i32, y: i32, text: &str) {
        self.add(id, win::STATIC, (x, y, self.width_bold(text), 17), 0x80, 0, Font::Bold, text, "");
    }
    pub fn width_bold(&self, text: &str) -> i32 { self.fonts.width(text, Font::Bold) + 4 }
    /// A field that shows a colour or a picture and can be clicked.
    pub fn field(&self, id: u16, area: Area, sunken: bool, tip: &str) {
        self.add(id, win::STATIC, area, SS_OWNERDRAW | 0x100 | if sunken { 0x1000 } else { 0 }, 0, Font::Normal, "", tip);
        self.show_in(id, Shown::Nothing);
    }
    pub fn show_in(&self, id: u16, what: Shown) {
        let (h, new) = (self.item(id), Box::new(what));
        if h.is_invalid() { return; }
        // SAFETY: the box stays at its address until the field shows another one or is gone.
        unsafe {
            SetWindowLongPtrW(h, GWLP_USERDATA, &*new as *const Shown as isize);
            let _ = InvalidateRect(Some(h), None, false);
        }
        self.shown.borrow_mut().insert(id, new);
    }
    /// An icon that can be clicked.
    pub fn icon(&self, id: u16, at: (i32, i32), icon: Icon) { self.big_icon(id, at, 24, icon); }
    pub fn big_icon(&self, id: u16, (x, y): (i32, i32), size: i32, icon: Icon) {
        let h = self.add(id, win::STATIC, (x, y, size, size), 0x103, 0, Font::Normal, "", "");
        win::send(h, STM_SETICON, icon.0.0 as usize, 0);
        self.icons.borrow_mut().push(icon);
    }
    /// Little arrows that count up and down in a field.
    pub fn spin(&self, id: u16, field: u16, sideways: bool, (low, high): (i32, i32)) {
        let style = UDS_SETBUDDYINT | UDS_ALIGNRIGHT | UDS_ARROWKEYS | UDS_NOTHOUSANDS | if sideways { UDS_HORZ } else { 0 };
        let h = self.add(id, UPDOWN_CLASSW, (0, 0, 0, 0), style, 0, Font::Normal, "", "");
        win::send(h, UDM_SETBUDDY, self.item(field).0 as usize, 0);
        win::send(h, UDM_SETRANGE32, low as usize, high as isize);
    }
    pub fn place(&self, id: u16, (x, y, w, h): Area) {
        // SAFETY: plain window call.
        unsafe { let _ = SetWindowPos(self.item(id), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE); }
    }
    /// A slider whose lowest value is at the right or at the bottom.
    pub fn slider(&self, id: u16, area: Area, style: u32, (low, high): (i32, i32), (tick, thumb, page): (i32, i32, i32)) -> HWND {
        let h = self.add(id, TRACKBAR_CLASSW, area, 0x0001_0000 | style, 0x20, Font::Normal, "", "");
        win::send(h, TBM_SETRANGEMIN, 0, low as isize);
        win::send(h, TBM_SETRANGEMAX, 0, high as isize);
        win::send(h, TBM_SETTICFREQ, tick as usize, 0);
        win::send(h, TBM_SETTHUMBLENGTH, thumb as usize, 0);
        win::send(h, TBM_SETPAGESIZE, 0, page as isize);
        h
    }

    pub fn knob(&self, s: &Spot) {
        let mut label = HWND::default();
        for (i, (r, align, text)) in s.parts(&self.fonts).into_iter().enumerate() {
            // The value of a dial is filled in later.
            let value = i == 3 && matches!(s.kind, Knob::Dial { .. });
            if text.is_empty() { continue; }
            let font = if i == 0 { Font::Normal } else { Font::Small };
            let h = self.add(s.id + PARTS[i], win::STATIC, (s.at.0 + r.left, r.top, r.right - r.left, r.bottom - r.top), 0x100 | align, 0, font, if value { "" } else { &text }, "");
            if value { label = h; }
        }
        let text = if matches!(s.kind, Knob::Switch { .. }) { "" } else { s.text };
        knob::create(self.hwnd, s.id, s.at, knob::Setup { kind: s.kind, default: s.default, hint: s.hint.clone(), text, label, tips: self.tips });
    }

    pub fn width(&self, text: &str) -> i32 {
        text.lines().map(|l| self.fonts.width(l, Font::Normal)).max().unwrap_or(0) + 8
    }

    fn tool(&self, control: HWND, text: &HSTRING) -> TTTOOLINFOW {
        TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND | TTF_SUBCLASS, hwnd: self.hwnd, uId: control.0 as usize, lpszText: PWSTR(text.as_ptr() as _), ..Default::default() }
    }
    pub fn tip(&self, control: HWND, text: &str) {
        let text = HSTRING::from(text);
        win::send(self.tips, TTM_ADDTOOLW, 0, &self.tool(control, &text) as *const _ as isize);
    }
    pub fn show_part(&self, id: u16, on: bool) {
        // SAFETY: plain window call.
        unsafe { let _ = ShowWindow(self.item(id), if on { SW_SHOW } else { SW_HIDE }); }
    }
    pub fn check_on(&self, id: u16, on: bool) { win::send(self.item(id), BM_SETCHECK, on as usize, 0); }
    /// Changes the hint of a control that has one.
    pub fn retip(&self, id: u16, text: &str) {
        let text = HSTRING::from(text);
        win::send(self.tips, TTM_UPDATETIPTEXTW, 0, &self.tool(self.item(id), &text) as *const _ as isize);
    }

    // ------------------------------------------------------------ using

    pub fn item(&self, id: u16) -> HWND {
        // SAFETY: plain window call.
        unsafe { GetDlgItem(Some(self.hwnd), id as i32).unwrap_or_default() }
    }
    pub fn text(&self, id: u16) -> String { win::text(self.item(id)) }
    pub fn set(&self, id: u16, text: &str) { win::set_text(self.item(id), text); }
    pub fn checked(&self, id: u16) -> bool { win::send(self.item(id), BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize }
    pub fn chosen(&self, id: u16) -> usize {
        if let Some(i) = WAITING.with_borrow(|all| all.get(&(self.item(id).0 as usize)).map(|w| w.1)) { return i; }
        win::send(self.item(id), CB_GETCURSEL, 0, 0).max(0) as usize
    }
    pub fn choose(&self, id: u16, i: usize) {
        let h = self.item(id);
        let line = WAITING.with_borrow_mut(|all| all.get_mut(&(h.0 as usize)).map(|w| { w.1 = i; w.0.get(i).cloned().unwrap_or_default() }));
        if let Some(line) = &line { fill(h, std::iter::once(line.as_str())); }
        win::send(h, CB_SETCURSEL, if line.is_some() { 0 } else { i }, 0);
    }
    pub fn enable(&self, id: u16, on: bool) {
        win::enable(self.item(id), on);
        for part in PARTS {
            if let Some(id) = id.checked_add(part) {
                let h = self.item(id);
                if !h.is_invalid() { win::enable(h, on); }
            }
        }
    }
    pub fn position(&self, id: u16) -> i32 { win::send(self.item(id), WM_USER, 0, 0) as i32 }
    pub fn slide(&self, id: u16, position: i32) {
        if self.position(id) != position { win::send(self.item(id), TBM_SETPOS, 1, position as isize); }
    }
    pub fn turn(&self, id: u16, value: f64) { knob::set(self.item(id), value); }
}

impl Drop for Panel {
    fn drop(&mut self) {
        for (id, own) in self.pictures.take() {
            // Windows shows a copy of pictures with transparent parts and leaves it to us to free it.
            let copy = win::send(self.item(id), STM_SETIMAGE, IMAGE_BITMAP.0 as usize, 0);
            // SAFETY: nobody else knows this bitmap.
            if copy != 0 && copy != own { unsafe { let _ = DeleteObject(HGDIOBJ(copy as _)); } }
        }
        // SAFETY: created in `new`.
        unsafe { let _ = DestroyWindow(self.hwnd); }
        // SAFETY: only asks whether the window is still there.
        let there = |h: &usize| unsafe { IsWindow(Some(HWND(*h as _))) }.as_bool();
        WAITING.with_borrow_mut(|all| all.retain(|h, _| there(h)));
        CELLS.with_borrow_mut(|all| all.retain(|h, _| there(h)));
    }
}

/// A picture that goes on telling its window while the mouse button is held on it.
unsafe extern "system" fn repeating(h: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    const HOLD: usize = 1;
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            SetTimer(Some(h), HOLD, 50, None);
        }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => { let _ = KillTimer(Some(h), HOLD); }
        WM_TIMER => {
            let (r, at) = (win::window_rect(h), win::cursor());
            if PtInRect(&r, at).as_bool() { win::post(GetParent(h).unwrap_or_default(), WM_COMMAND, GetDlgCtrlID(h) as u16 as usize | (HELD as usize) << 16, h.0 as isize); }
            return LRESULT(0);
        }
        WM_NCDESTROY => { let _ = RemoveWindowSubclass(h, Some(repeating), id); }
        _ => {}
    }
    DefSubclassProc(h, msg, w, l)
}

/// The lines of a list and the chosen one.
type Lines = (Rc<[String]>, usize);
thread_local! {
    /// Lists that are not filled yet.
    static WAITING: RefCell<HashMap<usize, Lines>> = RefCell::default();
    /// What the tables show.
    static CELLS: RefCell<HashMap<usize, (usize, Rc<Cells>)>> = RefCell::default();
}
/// The text for a line and a column.
pub type Cells = dyn Fn(usize, usize) -> String;

/// A table asks for a text, or for the line that starts with what was typed.
unsafe fn answer_table(header: &NMHDR, l: isize) -> Option<isize> {
    let (count, text) = CELLS.with_borrow(|all| all.get(&(header.hwndFrom.0 as usize)).cloned())?;
    match header.code {
        LVN_GETDISPINFOW => {
            let item = &mut (*(l as *mut NMLVDISPINFOW)).item;
            if item.mask.0 & LVIF_TEXT.0 != 0 && !item.pszText.is_null() && item.cchTextMax > 0 {
                let line = text(item.iItem.max(0) as usize, item.iSubItem.max(0) as usize);
                let room = std::slice::from_raw_parts_mut(item.pszText.0, item.cchTextMax as usize);
                let mut n = 0;
                for u in line.encode_utf16().take(room.len() - 1) { room[n] = u; n += 1; }
                room[n] = 0;
            }
            Some(0)
        }
        LVN_ODFINDITEMW => {
            let f = &*(l as *const NMLVFINDITEMW);
            if f.lvfi.flags.0 & (LVFI_STRING.0 | LVFI_PARTIAL.0) == 0 || f.lvfi.psz.is_null() || count == 0 { return Some(-1); }
            let typed = String::from_utf16_lossy(f.lvfi.psz.as_wide()).to_lowercase();
            let from = f.iStart.max(0) as usize;
            Some((0..count).map(|i| (from + i) % count).find(|i| text(*i, 0).to_lowercase().starts_with(&typed)).map_or(-1, |i| i as isize))
        }
        _ => None,
    }
}

/// Replaces the lines of a drop-down list. It would measure and paint itself after every line.
pub fn fill<'a>(list: HWND, lines: impl Iterator<Item = &'a str>) {
    win::send(list, WM_SETREDRAW, 0, 0);
    win::send(list, CB_RESETCONTENT, 0, 0);
    for l in lines { win::send_text(list, CB_ADDSTRING, 0, l); }
    win::send(list, WM_SETREDRAW, 1, 0);
}

/// Fills a list that waited for it.
fn fill_late(list: HWND) {
    let Some((lines, chosen)) = WAITING.with_borrow_mut(|all| all.remove(&(list.0 as usize))) else { return };
    fill(list, lines.iter().map(String::as_str));
    win::send(list, CB_SETCURSEL, chosen, 0);
}

/// The enabled knob around a point: Peace takes twice the size of a knob.
fn knob_near(h: HWND, x: i32, y: i32) -> Option<HWND> {
    let mut found = None;
    let mut next = None;
    // SAFETY: walks through the children of an own window.
    unsafe {
        while let Ok(c) = FindWindowExW(Some(h), next, knob::CLASS, None) {
            let mut r = win::window_rect(c);
            let mut corner = POINT { x: r.left, y: r.top };
            let _ = ScreenToClient(h, &mut corner);
            let (w, height) = (r.right - r.left, r.bottom - r.top);
            r = RECT { left: corner.x - w / 2, top: corner.y - height / 2, right: corner.x + w + w / 2, bottom: corner.y + height + height / 2 };
            if win::style(c) & WS_DISABLED.0 == 0 && (r.left..=r.right).contains(&x) && (r.top..=r.bottom).contains(&y) { found = found.or(Some(c)); }
            next = Some(c);
        }
    }
    found
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = skin::message(h, msg, w, l, LINKS, |_| false) { return r; }
    let owner = HWND(GetPropW(h, OWNER).0);
    let kind = GetWindowLongPtrW(h, GWLP_USERDATA) as usize;
    let tell = |id: u16, code: u16, value: isize| if kind != 0 { win::post(owner, EVENT, kind << 32 | (code as usize) << 16 | id as usize, value) };
    match msg {
        WM_COMMAND => {
            let (id, code) = (w.0 as u16, (w.0 >> 16) as u16);
            if matches!(code as u32, CBN_SETFOCUS | CBN_DROPDOWN) { fill_late(HWND(l.0 as _)); }
            match id {
                2 => win::post(h, WM_CLOSE, 0, 0),
                // Enter takes over what was typed.
                1 => tell(GetDlgCtrlID(GetFocus()) as u16, EN_KILLFOCUS as u16, 0),
                _ => tell(id, code, l.0),
            }
        }
        WM_HSCROLL | WM_VSCROLL if l.0 != 0 => tell(GetDlgCtrlID(HWND(l.0 as _)) as u16, SCROLL, (w.0 & 0xFFFF) as isize),
        knob::CHANGED => tell(w.0 as u16, KNOB, l.0),
        WM_NOTIFY => {
            let header = &*(l.0 as *const NMHDR);
            if let Some(r) = answer_table(header, l.0) { return LRESULT(r); }
            // Drawing and moving the mouse is no news.
            if !matches!(header.code, NM_CUSTOMDRAW | LVN_ODCACHEHINT | LVN_HOTTRACK) { tell(header.idFrom as u16, NOTIFY, header.code as i32 as isize); }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL => {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            if msg == WM_MOUSEWHEEL { let _ = ScreenToClient(h, &mut p); }
            if let Some(knob) = knob_near(h, p.x, p.y) {
                let mut own = p;
                let _ = ClientToScreen(h, &mut own);
                let _ = ScreenToClient(knob, &mut own);
                win::send(knob, msg, w.0, (own.y as i16 as u16 as isize) << 16 | own.x as i16 as u16 as isize);
            }
        }
        WM_SIZE => tell(0, RESIZED, l.0),
        WM_ACTIVATE if w.0 & 0xFFFF == 0 && Kind::from(kind).is_some_and(Kind::popup) => win::post(owner, CLOSED, kind, 0),
        WM_GETMINMAXINFO if kind == Kind::Volume as usize => {
            // Only the length of the slider can be changed.
            let (_, _, fw, fh) = win::frame(WINDOW_STYLE(win::style(h)), WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
            let info = &mut *(l.0 as *mut MINMAXINFO);
            let r = win::client(h);
            let upright = r.bottom > r.right;
            let (short, long) = (28, 150);
            info.ptMinTrackSize = if upright { POINT { x: short + fw, y: long + fh } } else { POINT { x: long + fw, y: short + fh } };
            if upright { info.ptMaxTrackSize.x = short + fw } else { info.ptMaxTrackSize.y = short + fh }
        }
        WM_GETMINMAXINFO => if let Some((w, height)) = Some(GetPropW(h, LEAST).0 as usize).filter(|v| *v != 0).map(|v| ((v & 0xFFFF) as i32, (v >> 16) as i32)).or(Kind::from(kind).and_then(Kind::smallest)) {
            let (_, _, fw, fh) = win::frame(WINDOW_STYLE(win::style(h)), WINDOW_EX_STYLE(0));
            let info = &mut *(l.0 as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: w + fw, y: height + fh };
            // Its height belongs to the number of channels.
            if kind == Kind::Meters as usize { info.ptMaxTrackSize.y = height + fh; }
        },
        WM_SETCURSOR if (l.0 >> 16) as u32 == WM_LBUTTONDOWN && kind == Kind::Volume as usize && GetDlgCtrlID(HWND(w.0 as _)) as u16 == DRAG => {
            let _ = ReleaseCapture();
            // Moves the window as if its title was held.
            win::post(h, WM_SYSCOMMAND, (SC_MOVE | HTCAPTION) as usize, 0);
            return LRESULT(1);
        }
        WM_DRAWITEM => {
            let d = &*(l.0 as *const DRAWITEMSTRUCT);
            let (look, r) = (skin::look(), d.rcItem);
            FillRect(d.hDC, &r, look.back());
            match (GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) as *const Shown).as_ref() {
                Some(Shown::Color(c)) => { FillRect(d.hDC, &r, look.brush(*c)); }
                Some(Shown::Picture(p)) => p.draw(d.hDC, (r.right - p.w) / 2, (r.bottom - p.h) / 2, 255),
                _ => {}
            }
            return LRESULT(1);
        }
        WM_NCDESTROY => {
            for name in [OWNER, LEAST] { let _ = RemovePropW(h, name); }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_CLOSE => win::post(owner, CLOSED, kind, 0),
        WM_CTLCOLORSTATIC if LINKS.contains(&(GetDlgCtrlID(HWND(l.0 as _)) as u16)) => {
            let dc = HDC(w.0 as _);
            SetTextColor(dc, COLORREF(0x00FF_915B));
            SetBkColor(dc, COLORREF(GetSysColor(COLOR_BTNFACE)));
            return LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize);
        }
        WM_SETCURSOR if LINKS.contains(&(GetDlgCtrlID(HWND(w.0 as _)) as u16)) => {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}

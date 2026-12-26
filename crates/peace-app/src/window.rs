//! The main window: creates Peace's controls and connects them to the state.
use crate::{
    hotkey::{Action, Hotkeys},
    osd::Osd,
    picture,
    start::Show,
    audio::{self, Audio, Command},
    form::{self, Form},
    lang::Texts,
    layout::{self, id::{self, band, band_of}, Class, Font, Item, Layout, Params, Sizes},
    editor::Editor,
    level, measure,
    panel::{self, Panel},
    picture::{Icon, Pictures, FILTERS},
    skin::{self, Look},
    state::State,
    store::{self, Store},
    win::{self, Fonts},
    writer::Writer,
};
use peace_core::{edit, model::{Filter, MAX_BANDS, MIN_BANDS}, num};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, time::Duration};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
        System::DataExchange::COPYDATASTRUCT,
        UI::{Controls::{Dialogs::*, *}, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub mod autoeq;
pub mod commands;
pub mod control;
pub mod effect;
pub mod effects;
pub mod extras;
pub mod graph;
pub mod hearing;
pub mod import;
pub mod keys;
pub mod automation;
pub mod tabs;
pub mod look;
pub mod meters;
pub mod midi;
pub mod notes;
pub mod settings;
pub mod setup;
pub mod translate;
pub mod tray;
pub mod volume;
use tray::Tray;

/// The sample rate of a device that is not known.
const RATE: f64 = 48000.0;
pub const TITLE: &str = concat!("Peter's Equalizer APO Configuration Extension (Peace-rs) ", env!("CARGO_PKG_VERSION"));
const SHORT: &str = "Peace-rs";
pub const CLASS: PCWSTR = w!("PeaceRs");
const HOME: PCWSTR = w!("https://github.com/pleechka/peace-rs#readme");

/// Messages the window sends to itself.
const TRAY: u32 = WM_APP + 6;
const RIGHT_CLICK: u32 = WM_APP + 10;
const WHEEL: u32 = WM_APP + 11;
const WRITTEN: u32 = WM_APP + 12;
/// The download thread has news.
const NEWS: u32 = WM_APP + 13;

/// Missing in the windows crate.
pub const TBM_GETPOS: u32 = WM_USER;
const TEXT_CALLBACK: *mut u16 = -1isize as _;

const SAVE_TIMER: usize = 1;
const MEASURE_TIMER: usize = 2;
const EDITOR_TIMER: usize = 3;
const NOTICE_TIMER: usize = 4;
const VOLUME_TIMER: usize = 5;
const BALANCE_TIMER: usize = 6;
const OSD_TIMER: usize = 7;
const DAY_TIMER: usize = 8;
const AUTOMATION_TIMER: usize = 9;
const BLINK_TIMER: usize = 10;
const MIDI_TIMER: usize = 11;
const EFFECT_TIMER: usize = 12;
const SAVE_AFTER: u32 = 800;
/// Trackbars count in hundredths of a dB.
const PER_DB: f64 = 100.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_MINIMIZEBOX.0 | WS_CAPTION.0 | WS_POPUP.0 | WS_SYSMENU.0);
const EFFECT_PARTS: [&str; 9] = ["L", "C", "R", "SUB", "SL", "SR", "RL", "RC", "RR"];

pub struct Options {
    pub dir: Option<PathBuf>,
    pub fps: f32,
    pub demo: bool,
    pub measure: Option<(Duration, PathBuf)>,
    pub language: Option<String>,
    /// A configuration to activate at the start.
    pub preset: Option<String>,
    /// Start in the notification area.
    pub hidden: bool,
}

pub struct App {
    pub hwnd: HWND,
    pub items: HashMap<u16, HWND>,
    /// All controls with their description, also the labels that share a number.
    pub controls: Vec<(Item, HWND)>,
    pub state: State,
    pub texts: Texts,
    // Audio goes first: its thread posts to the bars.
    pub audio: Audio,
    pictures: Pictures,
    fonts: Rc<Fonts>,
    /// The other windows that are open.
    pub panels: Vec<Panel>,
    /// Whether balance, bass and treble are in the main window.
    rows: [bool; 3],
    editor: Option<Editor>,
    /// The size of the commands window was changed.
    resized: bool,
    notice: HWND,
    /// What the lists show.
    lists: RefCell<HashMap<u16, Vec<String>>>,
    icon: Icon,
    sizes: Sizes,
    wide_list: bool,
    pub small: bool,
    /// The simple interface.
    pub easy: bool,
    /// Texts instead of pictures, for screen readers.
    spoken: bool,
    trace: bool,
    pub updates: notes::Updates,
    pub translation: translate::Translation,
    pub headphones: autoeq::Headphones,
    /// The file in the import window.
    pub importing: Option<import::File>,
    pub hearing: Option<Box<hearing::Hearing>>,
    pub automation: automation::Watching,
    pub muting: meters::Muting,
    pub midi: midi::Midi,
    /// What the setup installs instead of itself, for tests.
    pub setup_from: Option<PathBuf>,
    /// Whether the open message is the one about the hearing test, not the one about the equalization.
    about_test: bool,
    /// Nothing may be heard, as in measurements and tests.
    quiet: bool,
    tips: HWND,
    tip: Vec<u16>,
    /// The edit field with the cursor and its text before typing.
    editing: Option<(u16, String)>,
    /// The slider the arrow buttons move.
    pub selected_band: Option<usize>,
    popup_band: usize,
    pub volume: Option<(u32, bool)>,
    dragging: bool,
    anticlip: bool,
    taskbar: Option<ITaskbarList3>,
    clip_step: f64,
    wheel: f64,
    shape: (f64, f64, f64),
    confirm: i32,
    esc_to_tray: bool,
    pub graph: graph::Graph,
    tray: Option<Tray>,
    pub hotkeys: Hotkeys,
    /// The slider a key moved last.
    key_slider: Option<usize>,
    /// Size of the texts and the font of the list.
    font: (f64, String),
    /// What belongs to the settings window.
    shown: settings::Shown,
    /// The configuration the hotkey window is about.
    key_preset: String,
    /// The icon chosen in the window for saving.
    save_icon: i32,
    pub osd: Option<Box<Osd>>,
    /// The colour of the icons in the window, and all icons used so far.
    color_shown: &'static str,
    icons: Vec<Icon>,
    /// Starts the program again after the end.
    restart: bool,
    /// Sent by the taskbar when it was started again.
    taskbar_message: u32,
    problem: Option<String>,
    pub quit: bool,
    measure: Option<(Duration, PathBuf, Vec<f64>)>,
    /// Tests answer questions beforehand; a window nobody sees must not wait.
    pub answers: Option<Vec<String>>,
}

// ---------------------------------------------------------------- start and end

/// Creates the window; it is shown by `run`.
pub fn create(options: Options) -> HWND {
    let icon = Icon::new("red", 32);
    level::register();
    crate::graph::register();
    win::register(CLASS, Some(procedure), icon.0);
    // SAFETY: plain window calls. The window owns the App until it is destroyed.
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_WIN95_CLASSES | ICC_STANDARD_CLASSES });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(TITLE), STYLE, 0, 0, 200, 200, None, None, Some(win::instance()), None).unwrap_or_default();
        let app = Box::new(RefCell::new(App::new(hwnd, options, icon)));
        app.borrow_mut().read_settings();
        app.borrow_mut().rebuild();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize);
        hwnd
    }
}

/// Shows the window until it is closed. True when the program shall start again.
pub fn run(mut options: Options) -> bool {
    let measured = options.measure.as_ref().map(|m| m.0);
    let quiet = measured.is_some() || options.demo;
    let (preset, mut hidden) = (options.preset.take(), options.hidden);
    let asks = options.dir.is_none() && !quiet;
    let hwnd = create(options);
    if with(hwnd, |a| { if asks { a.set_up(); } a.password_known() }) != Some(true) {
        // SAFETY: a window of this thread.
        unsafe { let _ = DestroyWindow(hwnd); }
        return false;
    }
    let asks = with(hwnd, |a| {
        a.go_live();
        hidden |= a.tray_active() && a.state.settings.number("General", "Show Main GUI", 1.0) == 0.0;
        if let Some(name) = preset { a.activate(&name); }
        if hidden { a.hide(); }
        !quiet && !hidden && a.choose_mode()
    });
    // SAFETY: plain window calls and the usual message loop.
    unsafe {
        if !hidden && asks != Some(true) {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            // Drawn at once: everything below can wait until the window is there.
            let _ = RedrawWindow(Some(hwnd), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN);
        }
        with(hwnd, |a| if a.tray_active() { a.show_tray(); });
        if !quiet && asks != Some(true) { with(hwnd, |a| { if !hidden { a.graph_at_start(); } a.start_checks(); }); }
        if let Some(length) = measured {
            measure::start();
            SetTimer(Some(hwnd), MEASURE_TIMER, 500, None);
            with(hwnd, |a| a.measure.as_mut().unwrap().0 = length);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_KEYDOWN && GetAncestor(msg.hwnd, GA_ROOT) == hwnd && with(hwnd, |a| a.key(VIRTUAL_KEY(msg.wParam.0 as u16))) == Some(true) {
                after(hwnd);
                continue;
            }
            if msg.message == WM_KEYDOWN && with(hwnd, |a| a.panel_key(GetAncestor(msg.hwnd, GA_ROOT), VIRTUAL_KEY(msg.wParam.0 as u16))) == Some(true) { continue; }
            // Tab, Enter and Esc work in every window.
            if IsDialogMessageW(GetAncestor(msg.hwnd, GA_ROOT), &msg).as_bool() { continue; }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    RESTART.get()
}

thread_local! { static RESTART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Runs `f` with the App of a window, unless it is busy or gone.
pub fn with<R>(hwnd: HWND, f: impl FnOnce(&mut App) -> R) -> Option<R> {
    // SAFETY: the pointer is set in `create` and cleared before the App is freed; one thread uses it.
    let cell = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>).as_ref() }?;
    let mut app = cell.try_borrow_mut().ok()?;
    Some(f(&mut app))
}

/// Destroying the window sends messages, so it waits until the App is free.
/// Those messages end up here again, but only the first one may destroy.
fn after(hwnd: HWND) {
    if with(hwnd, |a| std::mem::take(&mut a.quit)) == Some(true) {
        // SAFETY: a window of this thread.
        unsafe { let _ = DestroyWindow(hwnd); }
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Answered without the App, which is busy when it changes a label itself.
        WM_CTLCOLORSTATIC if GetDlgCtrlID(HWND(l.0 as _)) as u16 == id::ERROR => {
            let (dc, back) = (HDC(w.0 as _), skin::look().back());
            SetTextColor(dc, COLORREF(0x0000_00FF));
            SetBkMode(dc, TRANSPARENT);
            return LRESULT(back.0 as isize);
        }
        WM_CTLCOLORSTATIC if GetDlgCtrlID(HWND(l.0 as _)) as u16 == id::NO_EFFECT => {
            let (dc, look) = (HDC(w.0 as _), skin::look());
            SetTextColor(dc, if effect::broken() { COLORREF(0x0000_00FF) } else { look.link() });
            SetBkMode(dc, TRANSPARENT);
            return LRESULT(look.back().0 as isize);
        }
        WM_SETCURSOR if GetDlgCtrlID(HWND(w.0 as _)) as u16 == id::NO_EFFECT => {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        }
        WM_CTLCOLORSTATIC | WM_NOTIFY => {
            let which = |h: HWND| match GetDlgCtrlID(h) as u16 {
                id::PREAMP_SLIDER => Some((None, true)),
                id => band_of(id).filter(|b| b.1 == id::SLIDER).map(|b| (Some(b.0), true)),
            };
            if let Some(r) = skin::slider_message(msg, l, which) { return r; }
        }
        WM_DESTROY => {
            let app = SetWindowLongPtrW(h, GWLP_USERDATA, 0) as *mut RefCell<App>;
            // The children are still there, so the audio thread stops before they go.
            if !app.is_null() { drop(Box::from_raw(app)); }
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    if msg == WM_CTLCOLOREDIT {
        if let Some(color) = graph::marked(GetDlgCtrlID(HWND(l.0 as _)) as u16) {
            SetTextColor(HDC(w.0 as _), skin::rgb(0xFF_FFFF));
            SetBkColor(HDC(w.0 as _), skin::rgb(color));
            return LRESULT(skin::look().brush(color).0 as isize);
        }
    }
    if msg == windows::Win32::Media::MM_MIM_DATA {
        let data = midi::waiting(h, (w.0, l.0));
        with(h, |app| app.midi_data(&data));
        after(h);
        return LRESULT(0);
    }
    if let Some(r) = skin::message(h, msg, w, l, 0..0, layout::flat) { return r; }
    let done = with(h, |app| app.message(msg, w.0, l.0)).flatten();
    after(h);
    done.map_or_else(|| DefWindowProcW(h, msg, w, l), LRESULT)
}

/// Sliders and filter buttons pass right clicks and the mouse wheel on.
unsafe extern "system" fn child(h: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    let parent = GetParent(h).unwrap_or_default();
    /// Ctrl is held; missing in the windows crate.
    const MK_CONTROL: usize = 8;
    let own = w.0 & MK_CONTROL != 0 && band_of(id as u16).is_some_and(|b| b.1 == id::SLIDER);
    match msg {
        WM_LBUTTONDOWN if own => win::post(parent, RIGHT_CLICK, id, 1),
        WM_RBUTTONDOWN => win::post(parent, RIGHT_CLICK, id, own as isize),
        WM_RBUTTONUP | WM_CONTEXTMENU => {}
        WM_MOUSEWHEEL => win::post(parent, WHEEL, id, ((w.0 >> 16) as i16) as isize),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(h, Some(child), id);
            return DefSubclassProc(h, msg, w, l);
        }
        _ => return DefSubclassProc(h, msg, w, l),
    }
    LRESULT(0)
}

thread_local! { static BIG_ICONS: RefCell<HashMap<&'static str, isize>> = RefCell::default(); }

impl App {
    fn new(hwnd: HWND, options: Options, icon: Icon) -> Self {
        let store = Store::open(options.dir);
        let handle = hwnd.0 as isize;
        let writer = Writer::new(store.dir.clone(), move || win::post(HWND(handle as _), WRITTEN, 0, 0));
        let included = store.included() == store::Included::Ready;
        let state = State::new(store, writer);
        let ini = &state.settings;
        skin::choose(Look::new(ini, &state.store.dir));
        skin::dress_new_window(hwnd);
        let texts = Texts::open(options.language.as_deref().or(ini.get("General", "Language")).unwrap_or("English"), &state.store.dir);
        let number = |section, key, default| ini.number(section, key, default);
        let problem = (!included).then(|| texts.own("config.txt does not include peace.txt, so changes have no effect.", "В config.txt нет строки «Include: peace.txt», изменения не подействуют.").to_string());
        App {
            hwnd, items: HashMap::new(), controls: Vec::new(), audio: Audio::start(hwnd, options.fps, options.demo), pictures: Pictures::new(skin::look()), fonts: Rc::new(Fonts::new(8.5, "")), panels: Vec::new(), rows: ["Balance on Main", "Bass on Main", "Treble on Main"].map(|key| number("General", key, 0.0) == 1.0), lists: Default::default(), icon, editor: None, resized: false, notice: HWND::default(),
            sizes: Sizes::from_settings(ini), font: (8.5, String::new()), shown: Default::default(), wide_list: number("General", "Large Configurations List", 0.0) != 0.0, small: false, easy: false, spoken: false, trace: false, updates: Default::default(), translation: Default::default(), headphones: Default::default(), importing: None, hearing: None, automation: Default::default(), muting: Default::default(), midi: Default::default(), setup_from: None, about_test: false, quiet: options.demo || options.fps == 0.0,
            tips: HWND::default(), tip: Vec::new(), editing: None, selected_band: None, popup_band: 0, volume: None, dragging: false,
            anticlip: number("General", "Anticlipping", 0.0) == 1.0, taskbar: None, clip_step: 1.0, wheel: 1.0, shape: (0.5, 1.25, 0.8), confirm: 2, esc_to_tray: false,
            graph: Default::default(), tray: None, hotkeys: Hotkeys::default(), key_slider: None, key_preset: String::new(), save_icon: 0, osd: None, color_shown: tray::COLORS[0], icons: Vec::new(), restart: false,
            // SAFETY: a constant name.
            taskbar_message: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, quit: false, measure: options.measure.map(|(t, f)| (t, f, Vec::new())), answers: None,
            problem, state, texts,
        }
    }

    /// Fits the controls to another number of sliders or another view.
    pub fn rebuild(&mut self) {
        let visible = win::style(self.hwnd) & WS_VISIBLE.0 != 0;
        self.audio.tell(Command::Bars(0, 0, 0));
        if visible { win::send(self.hwnd, WM_SETREDRAW, 0, 0); }
        let (_, _, fw, fh) = win::frame(STYLE, WINDOW_EX_STYLE(0));
        let first = win::client(self.hwnd).right <= 200 && !visible;
        let ini = |key| self.state.settings.number("General", key, -1.0) as i32;
        let at = win::window_rect(self.hwnd);
        let at = if first { POINT { x: ini("Window Main X Position"), y: ini("Window Main Y Position") } } else { POINT { x: at.left, y: at.top } };
        let work = win::work_area(at);
        let l = {
            let fonts = &self.fonts;
            layout::build(&Params {
                bands: self.state.shown, wide_list: self.wide_list, level: self.state.settings.number("General", "Show Peak Meter", 1.0) == 1.0, small: self.small, easy: self.easy, spoken: self.spoken, rows: self.rows, sizes: self.sizes, screen: (work.right - work.left - fw, work.bottom - work.top - fh),
                gain: self.state.limits.gain, preamp: self.state.limits.preamp, texts: &self.texts, width_of: &|text, font| fonts.width(text, font) + if font == Font::Link { 12 } else { 8 },
            })
        };
        let (w, h) = (l.width + fw, l.height + fh);
        // Like Peace: in the middle unless a place was stored, and always on the screen.
        let (x, y) = if first && at.x == -1 && at.y == -1 { ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2) } else { (at.x, at.y) };
        let (x, y) = (x.min(work.right - w).max(work.left), y.min(work.bottom - h).max(work.top));
        // SAFETY: plain window calls on own windows.
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            if self.tips.is_invalid() {
                self.tips = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(self.hwnd), None, Some(win::instance()), None).unwrap_or_default();
                win::send(self.tips, TTM_SETMAXTIPWIDTH, 0, 1000);
                self.tip_times(self.tips);
            }
        }
        self.place_controls(&l);
        if self.editing.as_ref().is_some_and(|e| !self.items.contains_key(&e.0)) { self.editing = None; }
        self.fill();
        if visible {
            win::send(self.hwnd, WM_SETREDRAW, 1, 0);
            // SAFETY: plain window call.
            unsafe { let _ = RedrawWindow(Some(self.hwnd), None, None, RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN); }
        }
        if let Some(meter) = self.item(id::METER) {
            let volume = self.item(id::VOLUME_METER).unwrap_or_default();
            self.audio.tell(Command::Bars(meter.0 as isize, volume.0 as isize, level::span(win::client(meter).right)));
        }
        self.watch();
        self.arm();
    }

    /// Creating a control takes Windows about half a millisecond, moving one
    /// next to nothing. So everything that is there already is used again.
    fn place_controls(&mut self, l: &Layout) {
        let mut old = std::mem::take(&mut self.controls);
        self.items.clear();
        // Windows puts each new control behind the others, so the order is right when all are new.
        let first = old.is_empty();
        let mut previous = HWND_TOP;
        for i in &l.items {
            let h = match old.iter().position(|(o, _)| o.same_control(i)) {
                Some(n) => {
                    let (o, h) = old.swap_remove(n);
                    if (o.x, o.y, o.w, o.h) != (i.x, i.y, i.w, i.h) {
                        // SAFETY: a control of this window.
                        unsafe { let _ = SetWindowPos(h, None, i.x, i.y, i.w, i.h, SWP_NOZORDER | SWP_NOACTIVATE); }
                    }
                    h
                }
                None => self.create_control(i, (!first).then_some(previous)),
            };
            if i.class == Class::Slider { self.set_up_slider(h, i.id, l.thumb); }
            if matches!(i.id, id::WIDE_LIST | id::SMALL) { self.set_picture(i, h); }
            previous = h;
            self.items.insert(i.id, h);
            self.controls.push((i.clone(), h));
        }
        for (i, h) in old {
            if i.class == Class::Static && i.id != id::ICON {
                // Windows shows a copy of pictures with transparent parts and leaves it to us to free it.
                let copy = win::send(h, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, 0);
                if copy != 0 && !self.pictures.owns(copy) {
                    // SAFETY: nobody else knows this bitmap.
                    unsafe { let _ = DeleteObject(HGDIOBJ(copy as _)); }
                }
            }
            win::send(self.tips, TTM_DELTOOLW, 0, &self.tool(h) as *const _ as isize);
            // SAFETY: a control of this window that is not needed any more.
            unsafe { let _ = DestroyWindow(h); }
        }
        for (check, on) in [(id::ANTICLIP, self.anticlip), (id::TASKBAR, self.taskbar.is_some())] {
            if let Some(h) = self.item(check) { win::send(h, BM_SETCHECK, on as usize, 0); }
        }
    }

    /// `previous` decides the order of the Tab key.
    fn create_control(&self, i: &Item, previous: Option<HWND>) -> HWND {
        let class = match i.class {
            Class::Static => win::STATIC, Class::Edit => win::EDIT, Class::Button => win::BUTTON, Class::Slider => TRACKBAR_CLASSW, Class::List => w!("ListBox"),
            Class::Combo => w!("ComboBox"), Class::UpDown => UPDOWN_CLASSW, Class::Level => level::CLASS,
        };
        let h = win::control(self.hwnd, i.id, class, &i.text, (i.x, i.y, i.w, i.h), i.style, i.ex, self.fonts.get(i.font));
        // SAFETY: controls of this window; `child` removes itself when the control goes.
        unsafe {
            if previous.is_some() { let _ = SetWindowPos(h, previous, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            if matches!(band_of(i.id), Some((_, id::SLIDER | id::FILTER))) || matches!(i.id, id::PREAMP_SLIDER | id::BALANCE_SLIDER | id::BASS_SLIDER | id::TREBLE_SLIDER) { let _ = SetWindowSubclass(h, Some(child), i.id as usize, 0); }
        }
        if i.class == Class::UpDown {
            win::send(h, UDM_SETBUDDY, self.item(id::DELAY).unwrap_or_default().0 as usize, 0);
            win::send(h, UDM_SETRANGE32, 0, 1_000_000);
        }
        self.set_picture(i, h);
        self.lists.borrow_mut().remove(&i.id);
        if !matches!(i.id, id::LABEL | id::EXPLANATION | id::ERROR) { self.add_tip(h); }
        h
    }

    fn set_picture(&self, i: &Item, h: HWND) {
        let set = match i.class { Class::Button => BM_SETIMAGE, Class::Static => STM_SETIMAGE, _ => return };
        if self.spoken && i.class == Class::Button { return; }
        let picture = if i.id == id::ICON { Self::big_icon(self.color_shown).0 as isize } else { self.picture_of(i.id).map_or(0, |n| self.pictures.get(&n)) };
        if picture != 0 { win::send(h, set, IMAGE_BITMAP.0 as usize, picture); }
    }

    /// Another picture counts for a control now.
    pub(super) fn renew_picture(&self, control: u16) {
        let (Some(h), false) = (self.item(control), self.spoken) else { return };
        let new = self.picture_of(control).map_or(0, |n| self.pictures.get(&n));
        let old = win::send(h, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, new);
        // SAFETY: a copy that Windows made, which nobody else knows.
        if old != 0 && !self.pictures.owns(old) { unsafe { let _ = DeleteObject(HGDIOBJ(old as _)); } }
    }

    /// After another choice of colours or another theme.
    pub fn new_look(&mut self) {
        skin::choose(Look::new(&self.state.settings, &self.state.store.dir));
        let look = skin::look();
        crate::knob::forget();
        self.sizes = Sizes::from_settings(&self.state.settings);
        let old = std::mem::replace(&mut self.pictures, Pictures::new(look.clone()));
        self.show_big_icon(None);
        // SAFETY: no control shows these any more.
        for b in BIG_ICONS.take().into_values() { unsafe { let _ = DeleteObject(HGDIOBJ(b as _)); } }
        let icon = std::mem::replace(&mut self.icon, Icon::new("red", 32));
        for h in self.panels.iter().map(|p| p.hwnd) { self.show_icon(h, &self.icon); }
        self.keep_icon(icon);
        (self.color_shown, self.osd) = ("", None);
        self.fill_icon();
        for (i, h) in &self.controls {
            if i.class == Class::Static && i.id != id::ICON {
                // The label showed a copy of the picture when that has transparent parts.
                let Some(new) = self.picture_of(i.id).map(|n| self.pictures.get(&n)) else { continue };
                let shown = win::send(*h, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, new);
                // SAFETY: nobody else knows the copy.
                if shown != 0 && !old.owns(shown) { unsafe { let _ = DeleteObject(HGDIOBJ(shown as _)); } }
            } else if i.class == Class::Button { self.set_picture(i, *h); }
        }
        self.search_look();
        self.tray_look();
        self.rebuild();
        for h in std::iter::once(self.hwnd).chain(self.panels.iter().map(|p| p.hwnd)) {
            for c in win::children(h) {
                if matches!(skin::class(c).as_str(), "PeaceRsKnob" | "PeaceRsLevel") { win::send(c, WM_THEMECHANGED, 0, 0); }
            }
            look.dress_all(h);
        }
        self.read_graph();
        self.fill_graph();
        self.update_graph();
    }

    fn set_up_slider(&self, h: HWND, control: u16, thumb: i32) {
        let set = |msg, value: i32| { win::send(h, msg, 0, value as isize); };
        let range = |limit: i32, low: i32| {
            win::send(h, TBM_SETRANGEMIN, 0, low as isize);
            win::send(h, TBM_SETRANGEMAX, 0, limit as isize);
        };
        if control == id::VOLUME {
            range(100, 0);
            win::send(h, TBM_SETTICFREQ, 25, 0);
            win::send(h, TBM_SETTHUMBLENGTH, 20, 0);
            return;
        }
        if control == id::BALANCE_SLIDER {
            range(100, -100);
            win::send(h, TBM_SETTICFREQ, 10, 0);
            win::send(h, TBM_SETTHUMBLENGTH, thumb as usize, 0);
            set(TBM_SETPAGESIZE, (self.wheel * 5.0) as i32);
            return;
        }
        let limit = if matches!(control, id::BASS_SLIDER | id::TREBLE_SLIDER) { 20.0 } else if control == id::PREAMP_SLIDER { self.state.limits.preamp } else { self.state.limits.gain } * PER_DB;
        let ticks = self.state.settings.number("GUI", "Tick Ratio", 6.0).max(1.0);
        range(limit as i32, -limit as i32);
        win::send(h, TBM_SETTICFREQ, (limit / ticks) as usize, 0);
        win::send(h, TBM_SETTHUMBLENGTH, thumb as usize, 0);
        set(TBM_SETPAGESIZE, (self.wheel * PER_DB) as i32);
        if band_of(control).is_some() { set(TBM_SETLINESIZE, (self.wheel * PER_DB) as i32); }
    }

    /// The icon of a configuration, 48 x 48, on the colour of the window.
    fn big_icon(name: &'static str) -> HBITMAP {
        HBITMAP(BIG_ICONS.with_borrow_mut(|all| *all.entry(name).or_insert_with(|| {
            let icon = Icon::new(name, 48);
            // SAFETY: the bitmap is kept for the whole run, everything else is released.
            unsafe {
                let screen = GetDC(None);
                let dc = CreateCompatibleDC(Some(screen));
                let bitmap = CreateCompatibleBitmap(screen, 48, 48);
                let old = SelectObject(dc, bitmap.into());
                FillRect(dc, &RECT { left: 0, top: 0, right: 48, bottom: 48 }, skin::look().back());
                let _ = DrawIconEx(dc, 0, 0, icon.0, 48, 48, 0, None, DI_NORMAL);
                SelectObject(dc, old);
                let _ = DeleteDC(dc);
                ReleaseDC(None, screen);
                bitmap.0 as isize
            }
        })) as _)
    }

    /// A configuration can have an icon of its own.
    fn fill_icon(&mut self) {
        let name = self.color();
        if name == self.color_shown { return; }
        self.color_shown = name;
        let icon = Icon::new(name, 32);
        self.show_icon(self.hwnd, &icon);
        self.keep_icon(icon);
        self.show_big_icon(Some(name));
    }

    fn show_icon(&self, h: HWND, icon: &Icon) {
        for size in [ICON_BIG, ICON_SMALL] { win::send(h, WM_SETICON, size as usize, icon.0.0 as isize); }
    }

    /// Windows may still draw the last icons, so some stay for a while.
    fn keep_icon(&mut self, icon: Icon) {
        self.icons.push(icon);
        if self.icons.len() > 4 { self.icons.remove(0); }
    }

    fn show_big_icon(&self, name: Option<&'static str>) {
        let Some(h) = self.item(id::ICON) else { return };
        let shown = win::send(h, STM_SETIMAGE, IMAGE_BITMAP.0 as usize, name.map_or(0, |n| Self::big_icon(n).0 as isize));
        // The label showed a copy, which is left to us like those of the other pictures.
        // SAFETY: nobody else knows the copy.
        if shown != 0 && !BIG_ICONS.with_borrow(|all| all.values().any(|b| *b == shown)) { unsafe { let _ = DeleteObject(HGDIOBJ(shown as _)); } }
    }

    fn picture_of(&self, control: u16) -> Option<String> {
        let n = self.sizes.switch;
        Some(match control {
            id::SWITCH_ON => return Some(format!("on{n}")),
            id::SWITCH_OFF => return Some(format!("off{n}")),
            id::SPEAKER_ON => "speakeron", id::SPEAKER_OFF => "speakeroff", id::DETACH => "preampshow", id::ATTACH => "preamphide",
            id::GEQ_OFF => "GraphicEQoff", id::GEQ_ON => "GraphicEQon", id::IMPORT => "importfile", id::AUTOEQ => "AutoEQ",
            id::DOWN => "arrowdown", id::UP => "arrowup", id::LEFT => "arrowleft", id::RIGHT => "arrowright", id::BAND_LEFT => "bandleft", id::BAND_RIGHT => "bandright",
            id::SPEAKER_TOGGLE => "speakertoggle", id::SPEAKER_ADD => "speakeradd", id::SPEAKER_CHANGE => "speakerchange", id::SPEAKER_REMOVE => "speakerremove",
            id::SPEAKER_COPY => "speakercopy", id::SPEAKER_PASTE => "speakerpaste", id::EFFECTS_ON | id::COMMANDS_ON => "changed", id::GRAPH => "graphshow", id::TEST => "headphones",
            id::MORE => "plus", id::LESS => "minus", id::NO_PEAK | id::NOT_FORCED => "nopeak", id::PEAK | id::FORCED => "peak", id::MAIN_SPEAKER => "mainspeaker", id::MAIN_MUTED => "mainspeakermuted",
            id::AUTOMATION => self.automation_picture(), id::MIDI => self.midi_picture(),
            id::WIDE_LIST => if self.wide_list { "shortlist" } else { "largelist" },
            id::SMALL => if self.small { "maximize" } else { "minimize" },
            id::TRAY if self.small => "totray",
            id::DONE if self.small => "exit",
            _ => return None,
        }.into())
    }

    pub fn item(&self, id: u16) -> Option<HWND> {
        self.items.get(&id).copied()
    }

    fn set(&self, id: u16, text: &str) {
        if let Some(h) = self.item(id) { win::set_text(h, text); }
    }

    fn show(&self, id: u16, visible: bool) {
        if let Some(h) = self.item(id) { win::show(h, visible); }
    }

    fn enable(&self, id: u16, on: bool) {
        if let Some(h) = self.item(id) { win::enable(h, on); }
    }

    fn slide(&self, id: u16, position: i32) {
        if let Some(h) = self.item(id) {
            if win::send(h, TBM_GETPOS, 0, 0) != position as isize { win::send(h, TBM_SETPOS, 1, position as isize); }
        }
    }

    fn position(&self, id: u16) -> i32 {
        self.item(id).map_or(0, |h| win::send(h, TBM_GETPOS, 0, 0) as i32)
    }

    // ------------------------------------------------------------ showing the state

    /// Shows the whole state.
    pub fn fill(&mut self) {
        self.fill_presets();
        self.fill_speakers();
        self.fill_devices();
        self.fill_speaker();
        self.fill_effects();
        self.fill_switches();
        self.fill_volume();
        self.fill_message();
        self.fill_title();
        self.fill_icon();
        self.fill_detached();
        self.update_tray();
        self.select_band(self.selected_band);
        self.enable(id::SPEAKER_PASTE, self.state.copied.is_some());
        self.enable(id::MORE, self.state.shown < MAX_BANDS);
        self.enable(id::LESS, self.state.shown > MIN_BANDS);
    }

    /// Shows the values of the current speaker.
    fn fill_speaker(&self) {
        if skin::slider_colors(&self.state.config.slider_props) {
            // SAFETY: plain window call.
            for h in (0..MAX_BANDS).filter_map(|i| self.item(band(i, id::SLIDER))) { unsafe { let _ = InvalidateRect(Some(h), None, true); } }
        }
        let s = self.state.speaker();
        self.set(id::PREAMP, &num::text(s.preamp));
        self.slide(id::PREAMP_SLIDER, (s.preamp * PER_DB).round() as i32);
        self.set(id::DELAY, &num::text(s.delay));
        self.set(id::DELAY_UNIT, self.texts.get(if s.delay_in_samples { 71 } else { 70 }));
        self.show(id::GEQ_OFF, !s.graphic_eq);
        self.show(id::GEQ_ON, s.graphic_eq);
        self.enable(id::ALL_Q, !s.graphic_eq);
        for i in 0..self.state.shown { self.fill_band(i); }
    }

    fn fill_band(&self, i: usize) {
        let s = self.state.speaker();
        let b = &s.bands[i];
        self.set(band(i, id::FREQ), &num::text(b.freq));
        self.set(band(i, id::GAIN), &num::text(b.gain));
        self.set(band(i, id::Q), &num::text(b.q));
        self.slide(band(i, id::SLIDER), -(b.gain * PER_DB).round() as i32);
        if let Some(h) = self.item(band(i, id::FILTER)) {
            if self.spoken { win::set_text(h, self.texts.get(if b.disabled { 3198 } else { 3200 + b.filter as u16 })); }
            let new = if self.spoken { 0 } else { self.pictures.get(if b.disabled { "filteroff" } else { FILTERS[b.filter as usize] }) };
            if win::send(h, BM_GETIMAGE, 0, 0) != new { win::send(h, BM_SETIMAGE, 0, new); }
        }
        let gain = self.state.has_gain(i);
        self.enable(band(i, id::FREQ), !b.disabled && !self.easy);
        self.enable(band(i, id::GAIN), gain);
        self.enable(band(i, id::SLIDER), gain);
        self.enable(band(i, id::Q), !b.disabled && !s.graphic_eq && b.filter.spec().2);
        self.enable(band(i, id::FILTER), !s.graphic_eq);
    }

    fn fill_switches(&mut self) {
        let (on, muted) = (self.state.on, self.state.muted);
        self.show(id::SWITCH_ON, on);
        self.show(id::SWITCH_OFF, !on);
        self.show(id::SPEAKER_ON, !muted);
        self.show(id::SPEAKER_OFF, muted);
        for (control, on) in [(id::EFFECTS, self.state.has_effects()), (id::COMMANDS, self.state.has_commands())] {
            self.show(control, !on);
            self.show(control + 1, on);
        }
        self.update_tray();
        self.fill_preamps();
    }

    fn fill_volume(&self) {
        let (volume, muted) = self.volume.unwrap_or((0, false));
        self.show(id::MAIN_SPEAKER, !muted);
        self.show(id::MAIN_MUTED, muted);
        self.enable(id::VOLUME, self.volume.is_some());
        if !self.dragging { self.slide(id::VOLUME, volume as i32); }
        self.set(id::VOLUME_LABEL, &format!("{volume}%"));
        self.fill_forced();
    }

    /// The message takes the place of the explanation at the top.
    fn fill_message(&self) {
        let text = if self.state.blocked {
            Some(self.texts.own("Peace is running. Close it first: both programs write the same files.", "Запущен Peace. Сначала закройте его: обе программы пишут одни и те же файлы.").to_string())
        } else {
            self.state.write_error().or_else(|| self.problem.clone())
        };
        self.set(id::ERROR, text.as_deref().unwrap_or(""));
        self.show(id::ERROR, text.is_some());
        self.show(id::EXPLANATION, text.is_none());
    }

    fn fill_title(&self) {
        let title = match self.state.title() {
            _ if self.small || self.spoken => SHORT.to_string(),
            t if t.is_empty() => TITLE.to_string(),
            t if self.easy => format!("{TITLE} - {t}"),
            t => format!("{TITLE} - {t} - {} {}", self.texts.get(3402), self.state.speaker().name),
        };
        win::set_text(self.hwnd, &title);
    }

    /// Shows lines in a list and leaves those alone that did not change.
    fn fill_list(&self, control: u16, lines: Vec<String>) {
        let Some(h) = self.item(control) else { return };
        let (reset, add) = if control == id::DEVICES { (CB_RESETCONTENT, CB_ADDSTRING) } else { (LB_RESETCONTENT, LB_ADDSTRING) };
        let mut lists = self.lists.borrow_mut();
        let old = lists.entry(control).or_default();
        if *old == lines { return; }
        if old.len() == lines.len() && control != id::DEVICES {
            for (i, (_, new)) in old.iter().zip(&lines).enumerate().filter(|(_, (old, new))| old != new) {
                let chosen = win::send(h, LB_GETSEL, i, 0) > 0;
                win::send(h, LB_DELETESTRING, i, 0);
                win::send_text(h, LB_INSERTSTRING, i, new);
                if chosen && control == id::SPEAKERS { win::send(h, LB_SETSEL, 1, i as isize); }
            }
        } else {
            win::send(h, WM_SETREDRAW, 0, 0);
            win::send(h, reset, 0, 0);
            for l in &lines { win::send_text(h, add, 0, l); }
            win::send(h, WM_SETREDRAW, 1, 0);
            // SAFETY: plain window call.
            unsafe { let _ = InvalidateRect(Some(h), None, true); }
        }
        *old = lines;
    }

    pub fn fill_presets(&mut self) {
        self.fill_list(id::PRESETS, self.state.presets.iter().map(|p| format!("{}{}", if self.state.auto.always.contains(p) { "+" } else { "" }, self.preset_line(p))).collect());
        self.select_preset();
        self.set_keys();
    }

    fn select_preset(&self) {
        let Some(h) = self.item(id::PRESETS) else { return };
        let index = self.state.presets.iter().position(|p| *p == self.state.selected);
        win::send(h, LB_SETCURSEL, index.unwrap_or(usize::MAX), 0);
        if let Some(i) = index { win::send(h, LB_SETTOPINDEX, i.saturating_sub(4), 0); }
    }

    fn fill_speakers(&self) {
        self.fill_speaker_lines();
        let Some(h) = self.item(id::SPEAKERS) else { return };
        win::send(h, LB_SETSEL, 0, -1);
        win::send(h, LB_SETSEL, 1, self.state.speaker as isize);
    }

    /// The star in front of a speaker comes and goes with its values.
    fn fill_speaker_lines(&self) {
        self.fill_list(id::SPEAKERS, (0..self.state.config.speakers.len()).map(|i| self.speaker_line(i)).collect());
    }

    fn speaker_line(&self, i: usize) -> String {
        let s = &self.state.config.speakers[i];
        let off = if s.off { format!(" {} - ", self.texts.get(155)) } else { String::new() };
        format!("{off}{}{}", if s.equalized(self.state.shown) { "*" } else { "" }, s.name)
    }

    fn fill_devices(&self) {
        let Some(h) = self.item(id::DEVICES) else { return };
        let devices = self.audio.devices.lock().unwrap().clone();
        let c = &self.state.config;
        let device = c.device.trim();
        let mut lines: Vec<String> = [self.texts.get(195)].into_iter().chain(devices.iter().map(|d| d.name.as_str())).map(String::from).collect();
        let mut index = devices.iter().position(|d| !c.device_guid.is_empty() && d.guid == c.device_guid)
            .or_else(|| devices.iter().position(|d| !device.is_empty() && d.name == device)).map_or(0, |i| i + 1);
        // A device that is not there any more stays in the list.
        if index == 0 && !device.is_empty() {
            lines.push(device.into());
            index = devices.len() + 1;
        }
        self.fill_list(id::DEVICES, lines);
        win::send(h, CB_SETCURSEL, index, 0);
    }

    /// After every change of a value.
    fn changed(&mut self) {
        self.fill_commands(false);
        self.fill_message();
        self.fill_title();
        self.update_tray();
        self.fill_preamps();
        self.fill_speaker_lines();
        self.update_graph();
        self.save_later();
    }

    fn save_later(&self) {
        // SAFETY: a timer of this window.
        unsafe { SetTimer(Some(self.hwnd), SAVE_TIMER, SAVE_AFTER, None); }
    }

    /// A configuration was chosen, or another speaker.
    fn reload(&mut self) {
        if self.item(id::FREQ).is_none() && self.bands_built() != self.state.shown { return self.rebuild_and_graph(); }
        self.fill();
        self.update_graph();
    }

    fn rebuild_and_graph(&mut self) {
        if self.small { self.fill(); } else { self.rebuild(); }
        self.update_graph();
    }

    fn bands_built(&self) -> usize {
        if self.small { return self.state.shown; }
        (0..MAX_BANDS).take_while(|i| self.items.contains_key(&band(*i, id::FREQ))).count()
    }

    pub fn select_band(&mut self, i: Option<usize>) {
        self.selected_band = i.filter(|i| *i < self.state.shown);
        self.enable(id::BAND_LEFT, self.selected_band.is_some_and(|i| i > 0));
        self.enable(id::BAND_RIGHT, self.selected_band.is_some_and(|i| i + 1 < self.state.shown));
    }

    // ------------------------------------------------------------ messages

    fn message(&mut self, msg: u32, w: usize, l: isize) -> Option<isize> {
        match msg {
            WM_COMMAND => self.command(w as u16, (w >> 16) as u16),
            WM_HSCROLL | WM_VSCROLL => {
                // SAFETY: a control of this window.
                let id = unsafe { GetDlgCtrlID(HWND(l as _)) } as u16;
                self.scrolled(id, w as u16 as u32);
            }
            WM_NOTIFY => return self.notify(l),
            RIGHT_CLICK if l != 0 => if let Some((i, _)) = band_of(w as u16) { self.open_slider(i) },
            RIGHT_CLICK => self.right_click(w as u16),
            // SAFETY: only asks for the number of the control.
            WM_CONTEXTMENU => match unsafe { GetDlgCtrlID(HWND(w as _)) } as u16 {
                id::AUTOMATION => self.set_automatic(!self.state.automatic()),
                id::ANTICLIP | id::ANTICLIP_LABEL if !self.easy => self.open_force_mute(),
                id::METER => self.sound_panel(false),
                _ => return None,
            },
            NEWS => self.read_news(),
            WHEEL => self.wheel(w as u16, l),
            WM_TIMER if w == SAVE_TIMER => {
                // SAFETY: a timer of this window.
                unsafe { let _ = KillTimer(Some(self.hwnd), SAVE_TIMER); }
                self.state.save_current();
            }
            WM_TIMER if w == MEASURE_TIMER => self.measure_step(),
            WM_ACTIVATE if w as u16 != 0 => {
                self.check_original();
                self.keep_effect();
                self.follow_windows();
                return None;
            }
            WM_SIZE | WM_SHOWWINDOW => {
                if msg == WM_SHOWWINDOW { self.watch_visible(w != 0); } else { self.watch_visible(w as u32 != SIZE_MINIMIZED); }
                return None;
            }
            audio::VOLUME => {
                self.volume = (w != usize::MAX).then_some((w as u32, l != 0));
                if l == 0 { self.end_forced(); }
                self.fill_volume();
            }
            audio::DEVICES => if w == 0 { self.audio.tell(Command::DefaultDevice) } else {
                self.fill_devices();
                self.fill_include();
                self.follow_devices();
                self.look_for_trouble();
            },
            audio::CLIP => self.clip(w != 0),
            audio::FORCED => self.forced(),
            audio::OTHER => self.other_changed(w, l),
            audio::CHANNELS => self.show_channels(w),
            audio::CHANNEL_CLIP => self.channel_clips(w, l != 0),
            audio::TASKBAR => if let Some(t) = &self.taskbar { unsafe { let _ = t.SetProgressValue(self.hwnd, w as u64, 100); } },
            WRITTEN => self.fill_message(),
            control::WISH => self.read_wish(),
            form::CHOSEN => self.choose_filter(w),
            panel::EVENT => if let Some(e) = panel::Event::unpack(w, l) { self.panel_event(e) },
            panel::CLOSED => match panel::Kind::from(w) {
                Some(panel::Kind::Settings) => if self.settings_may_close() { self.close_panel(panel::Kind::Settings) },
                Some(panel::Kind::SliderKeys) => self.take_slider_keys(),
                Some(panel::Kind::Mode) => {
                    self.close_panel(panel::Kind::Mode);
                    self.quit = true;
                }
                Some(panel::Kind::Graph) => self.close_graph(),
                Some(panel::Kind::Hearing) => self.close_hearing(),
                Some(panel::Kind::AboutGain) => self.gain_understood(),
                Some(kind) => self.close_panel(kind),
                None => {}
            },
            TRAY => self.tray_message(l as u32),
            WM_COPYDATA => return Some(self.request(l) as isize),
            WM_TIMER if w == DAY_TIMER => self.day_passes(),
            WM_TIMER if w == BLINK_TIMER => self.blink(),
            WM_TIMER if w == MIDI_TIMER => self.find_midi(),
            WM_TIMER if w == EFFECT_TIMER => self.fill_effect(),
            WM_DEVICECHANGE => { self.devices_plugged(); return None; }
            WM_TIMER if w == AUTOMATION_TIMER => self.automation_step(),
            WM_TIMER if w == EDITOR_TIMER => self.check_editor(),
            WM_TIMER if matches!(w, VOLUME_TIMER | BALANCE_TIMER | OSD_TIMER) => self.small_window_ends(w),
            WM_HOTKEY => self.hotkey(w),
            WM_TIMER if w == NOTICE_TIMER => self.end_notice(),
            _ if msg == self.taskbar_message => self.tray_again(),
            WM_QUERYENDSESSION => {
                self.finish_edit();
                self.state.save_current();
                return Some(1);
            }
            WM_CLOSE => if self.esc_to_tray { self.hide() } else { self.close() },
            WM_SETTINGCHANGE => { self.follow_windows(); return None; }
            // Children repaint themselves when the theme or the colours change.
            WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                for (_, h) in &self.controls { win::send(*h, msg, w, l); }
                return None;
            }
            _ => return None,
        }
        Some(0)
    }

    /// Looks whether Peace was started or closed since the last time.
    fn check_original(&mut self) {
        if !self.state.check_original() { return; }
        if !self.state.blocked {
            // What Peace saved last counts, not what this window still shows.
            self.state.reload();
            self.rebuild_and_graph();
        }
        self.fill_message();
    }

    /// Keys that work everywhere in the window; `true` when used.
    pub fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        let control = win::pressed(VK_CONTROL);
        match key {
            VK_S if control => self.click(id::SAVE),
            VK_T if control => self.click(id::SPEAKER_TOGGLE),
            VK_OEM_PLUS | VK_ADD if control => self.click(id::MORE),
            VK_OEM_MINUS | VK_SUBTRACT if control => self.click(id::LESS),
            VK_P if control && self.spoken => self.focus(id::PREAMP),
            VK_F if control && self.spoken => self.focus(band(0, id::FREQ)),
            VK_0 if control && self.spoken => self.focus(band(9, id::FREQ)),
            VK_K if control && self.spoken => self.focus(id::SPEAKERS),
            VK_E if control && self.spoken => self.click(id::EFFECTS),
            VK_G if control && self.spoken => self.click(id::GRAPH),
            VK_C if control && self.spoken => self.click(id::COMMANDS),
            VK_A if control && self.spoken => self.focus(id::SAVE),
            VK_I if control && self.spoken => self.focus(id::SETTINGS),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if !self.small && self.arrows_free() => self.arrow(key),
            VK_ESCAPE if self.esc_to_tray => self.hide(),
            VK_ESCAPE => {
                // Takes back what was typed.
                if let Some((id, text)) = self.editing.clone() { self.set(id, &text); }
            }
            VK_RETURN if self.editing.is_some() => {
                self.finish_edit();
                if let Some(h) = self.editing.as_ref().and_then(|e| self.item(e.0)) { win::send(h, EM_SETSEL, 0, -1); }
            }
            _ => return false,
        }
        true
    }

    fn focus(&self, control: u16) {
        // SAFETY: a control of this window.
        if let Some(h) = self.item(control) { unsafe { let _ = SetFocus(Some(h)); } }
    }

    /// Keys in the other windows.
    pub fn panel_key(&mut self, window: HWND, key: VIRTUAL_KEY) -> bool {
        if self.panels.iter().any(|p| p.hwnd == window && p.kind == panel::Kind::Graph) { return self.graph_key(key); }
        if self.panels.iter().any(|p| p.hwnd == window && p.kind == panel::Kind::Hearing) { return self.hearing_key(key); }
        if self.panels.iter().any(|p| p.hwnd == window && p.kind == panel::Kind::Automation) { return self.automation_key(key); }
        let used = key == VK_DELETE && win::pressed(VK_CONTROL) && self.panels.iter().any(|p| p.hwnd == window && p.kind == panel::Kind::Translate);
        if used { self.delete_line(); }
        used
    }

    /// Fields, lists and the other sliders need the arrow keys for themselves.
    fn arrows_free(&self) -> bool {
        // SAFETY: plain window calls.
        let (id, mut class) = unsafe { let h = GetFocus(); (GetDlgCtrlID(h) as u16, [0u16; 32]) };
        let n = unsafe { GetClassNameW(GetFocus(), &mut class) } as usize;
        let class = String::from_utf16_lossy(&class[..n]).to_lowercase();
        band_of(id).is_some_and(|b| b.1 == id::SLIDER) || !["edit", "listbox", "combobox", "msctls_trackbar32"].contains(&class.as_str())
    }

    /// Left and right choose a slider, up and down move it.
    fn arrow(&mut self, key: VIRTUAL_KEY) {
        let n = self.state.shown;
        match key {
            VK_LEFT => self.select_band(Some(self.selected_band.map_or(n - 1, |i| (i + n - 1) % n))),
            VK_RIGHT => self.select_band(Some(self.selected_band.map_or(0, |i| (i + 1) % n))),
            _ => if let Some(i) = self.selected_band.filter(|i| self.state.has_gain(*i)) {
                let step = if key == VK_UP { self.shape.0 } else { -self.shape.0 };
                self.state.set_gain(i, self.state.speaker().bands[i].gain + step, false);
                self.after_band(i);
            },
        }
    }

    fn command(&mut self, control: u16, code: u16) {
        const EDIT_FOCUS: u16 = EN_SETFOCUS as u16;
        const EDIT_LEFT: u16 = EN_KILLFOCUS as u16;
        let editable = matches!(control, id::PREAMP | id::ALL_GAIN | id::ALL_Q | id::DELAY | id::BALANCE | id::BASS | id::TREBLE) || matches!(band_of(control), Some((_, id::FREQ | id::GAIN | id::Q)));
        match (control, code as u32) {
            _ if editable => match code {
                EDIT_FOCUS => {
                    if let Some(h) = self.item(control) { self.editing = Some((control, win::text(h))); }
                    if let Some((i, _)) = band_of(control) { self.select_band(Some(i)); }
                }
                EDIT_LEFT => {
                    self.finish_edit();
                    self.editing = None;
                }
                _ => {}
            },
            (id::PRESETS, LBN_SELCHANGE) => self.choose_preset(),
            (id::SPEAKERS, LBN_SELCHANGE) => self.choose_speaker(),
            (id::DEVICES, CBN_SELCHANGE) => self.choose_device(),
            (id::PRESETS | id::SPEAKERS | id::DEVICES, _) => {}
            // Clicks on buttons and pictures, also the second of a double click on a picture.
            (_, BN_CLICKED | STN_DBLCLK) => self.click(control),
            _ => {}
        }
    }

    /// Takes over what was typed in the field with the cursor, which may stay there.
    pub fn finish_edit(&mut self) {
        let Some((control, before)) = self.editing.clone() else { return };
        let Some(h) = self.item(control) else { return };
        let typed = win::text(h);
        if typed == before { return; }
        self.apply_edit(control, h, &before, &typed);
        self.editing = Some((control, win::text(h)));
    }

    fn apply_edit(&mut self, control: u16, h: HWND, before: &str, typed: &str) {
        if !typed.contains(|c: char| c.is_ascii_digit()) {
            win::set_text(h, before);
            return;
        }
        let v = num::parse(&typed.trim().replace(',', "."));
        let (shown, limits) = (self.state.shown, self.state.limits);
        match control {
            id::PREAMP => self.state.set_preamp(v, false),
            id::BALANCE | id::BASS | id::TREBLE => return self.set_row(control, v),
            id::DELAY => {
                self.state.current().delay = v.max(0.0);
                self.state.edited();
            }
            id::ALL_GAIN => {
                for b in &mut self.state.current().bands[..shown] { b.gain = v.clamp(-limits.gain, limits.gain); }
                self.state.edited();
                win::set_text(h, "");
            }
            id::ALL_Q => {
                for b in &mut self.state.current().bands[..shown] { b.q = edit::quality(b.filter, v); }
                self.state.edited();
                win::set_text(h, "");
            }
            _ => if let Some((i, part)) = band_of(control) {
                if part == id::GAIN {
                    self.state.set_gain(i, v, false);
                } else {
                    let b = &mut self.state.current().bands[i];
                    if part == id::FREQ { b.freq = v.clamp(0.0, limits.max_freq) } else { b.q = edit::quality(b.filter, v) }
                    self.state.edited();
                }
                self.fill_band(i);
                return self.changed();
            },
        }
        self.fill_speaker();
        self.changed();
    }

    fn scrolled(&mut self, control: u16, code: u32) {
        match control {
            id::VOLUME => {
                self.dragging = code == TB_THUMBTRACK;
                let v = self.position(id::VOLUME);
                self.audio.tell(Command::Volume(v as f32 / 100.0));
                self.set(id::VOLUME_LABEL, &format!("{v}%"));
            }
            id::BALANCE_SLIDER | id::BASS_SLIDER | id::TREBLE_SLIDER => self.set_row(control - 1, self.position(control) as f64 / PER_DB),
            id::PREAMP_SLIDER => {
                let before = self.state.speaker().preamp;
                self.state.set_preamp(self.position(control) as f64 / PER_DB, true);
                let preamp = self.state.speaker().preamp;
                if preamp != before { self.preamp_beep(2); }
                self.set(id::PREAMP, &num::text(preamp));
                if code != TB_THUMBTRACK { self.slide(control, (preamp * PER_DB).round() as i32); }
                self.changed();
            }
            _ => if let Some((i, id::SLIDER)) = band_of(control) {
                self.state.set_gain(i, -self.position(control) as f64 / PER_DB, true);
                let gain = self.state.speaker().bands[i].gain;
                self.set(band(i, id::GAIN), &num::text(gain));
                if code != TB_THUMBTRACK { self.slide(control, -(gain * PER_DB).round() as i32); }
                self.select_band(Some(i));
                self.changed();
            },
        }
    }

    fn wheel(&mut self, control: u16, delta: isize) {
        let step = self.wheel * delta as f64 / WHEEL_DELTA as f64;
        if control == id::PREAMP_SLIDER {
            self.state.set_preamp(self.state.speaker().preamp + step, true);
            self.preamp_beep(2);
            self.fill_speaker();
        } else if matches!(control, id::BALANCE_SLIDER | id::BASS_SLIDER | id::TREBLE_SLIDER) {
            let step = if control == id::BALANCE_SLIDER { step * 0.05 } else { step };
            return self.set_row(control - 1, self.position(control) as f64 / PER_DB + step);
        } else if let Some((i, id::SLIDER)) = band_of(control) {
            if !self.state.has_gain(i) { return; }
            self.state.set_gain(i, self.state.speaker().bands[i].gain + step, true);
            self.fill_band(i);
            self.select_band(Some(i));
        } else { return }
        self.changed();
    }

    /// Right click: a slider goes to 0 dB, a filter is switched off or on.
    fn right_click(&mut self, control: u16) {
        match band_of(control) {
            Some((i, id::SLIDER)) if self.state.has_gain(i) => {
                self.state.set_gain(i, 0.0, false);
                self.after_band(i);
            }
            Some((i, id::FILTER)) => {
                let b = &mut self.state.current().bands[i];
                b.disabled = !b.disabled;
                self.state.edited();
                self.after_band(i);
            }
            _ if matches!(control, id::BALANCE_SLIDER | id::BASS_SLIDER | id::TREBLE_SLIDER) => self.set_row(control - 1, 0.0),
            _ => {}
        }
    }

    fn after_band(&mut self, i: usize) {
        self.fill_band(i);
        self.select_band(Some(i));
        self.changed();
    }

    fn after_shape(&mut self) {
        self.state.edited();
        self.fill_speaker();
        self.changed();
    }

    // ------------------------------------------------------------ buttons

    pub fn click(&mut self, control: u16) {
        self.finish_edit();
        let (shown, limit) = (self.state.shown, self.state.limits.gain);
        let (add, expand, compress) = self.shape;
        match control {
            id::SWITCH_ON | id::SWITCH_OFF => {
                self.state.set_on(control == id::SWITCH_OFF);
                crate::log::write(if self.state.on { "Equalizer on" } else { "Equalizer off" });
                self.fill_switches();
                self.update_graph();
            }
            id::SPEAKER_ON | id::SPEAKER_OFF => {
                self.state.set_muted(control == id::SPEAKER_ON);
                crate::log::write(if self.state.muted { "Sound muted" } else { "Sound not muted" });
                self.fill_switches();
            }
            id::MAIN_SPEAKER | id::MAIN_MUTED => self.audio.tell(Command::Mute(control == id::MAIN_SPEAKER)),
            id::FLATTEN => { self.state.current().flatten(shown); self.after_shape() }
            id::UP => { self.state.current().add_gain(shown, add, limit); self.after_shape() }
            id::DOWN => { self.state.current().add_gain(shown, -add, limit); self.after_shape() }
            id::LEFT | id::RIGHT => { self.state.current().shift_gain(shown, control == id::LEFT); self.after_shape() }
            id::EXPAND => { self.state.current().scale_gain(shown, expand, limit); self.after_shape() }
            id::COMPRESS => { self.state.current().scale_gain(shown, compress, limit); self.after_shape() }
            id::SET1..=id::SET4 => { self.state.current().set_frequencies(shown, (control - id::SET1) as usize); self.after_shape() }
            id::GEQ_OFF | id::GEQ_ON => { self.state.current().graphic_eq = control == id::GEQ_OFF; self.after_shape() }
            id::DELAY_UNIT => {
                let s = self.state.current();
                (s.delay, s.delay_in_samples) = (0.0, !s.delay_in_samples);
                self.after_shape();
            }
            id::MORE | id::LESS => {
                let new = if control == id::MORE { self.state.config.add_band(shown) } else { self.state.config.remove_band(shown, self.state.limits.default_q) };
                if new == shown { return; }
                self.state.shown = new;
                crate::log::write(format_args!("{new} sliders"));
                self.state.edited();
                self.rebuild_and_graph();
                self.save_later();
            }
            id::BAND_LEFT | id::BAND_RIGHT => {
                let Some(i) = self.selected_band else { return };
                let to = if control == id::BAND_LEFT { i.checked_sub(1) } else { Some(i + 1).filter(|t| *t < shown) };
                let Some(to) = to else { return };
                self.state.config.swap_bands(i, to);
                self.after_shape();
                self.select_band(Some(to));
            }
            id::SPEAKER_TOGGLE => {
                for i in self.chosen_speakers() { let s = &mut self.state.config.speakers[i]; s.off = !s.off; }
                self.state.edited();
                self.fill_speakers();
                self.changed();
            }
            id::SPEAKER_ADD | id::SPEAKER_CHANGE => self.speaker_dialog(control == id::SPEAKER_ADD),
            id::SPEAKER_REMOVE => self.remove_speaker(),
            id::SPEAKER_COPY => {
                self.state.copied = Some(self.state.speaker().clone());
                self.enable(id::SPEAKER_PASTE, true);
            }
            id::SPEAKER_PASTE => if let Some(from) = self.state.copied.clone() {
                self.state.current().paste(&from);
                self.after_shape();
            },
            id::GRAPH => self.toggle_graph(),
            id::EFFECTS | id::EFFECTS_ON => self.open_effects(),
            id::COMMANDS | id::COMMANDS_ON => self.open_commands(),
            id::PREDEFINED => self.open_predefined(),
            id::SHORTCUT => self.open_shortcut(),
            id::EXPORT => self.open_export(),
            id::SAVE => self.save_dialog(),
            id::SETTINGS => self.open_settings(),
            id::ICON => self.open_themes(),
            id::HOTKEY => self.open_hotkey(),
            id::DETACH | id::ATTACH => self.detach_volume(control == id::DETACH),
            id::RENAME => self.rename_dialog(),
            id::DELETE => self.delete(),
            id::IMPORT => self.open_import(),
            id::CONFIGURATOR => self.configurator(),
            id::ANTICLIP | id::ANTICLIP_LABEL => {
                self.anticlip = !self.anticlip;
                if let Some(h) = self.item(id::ANTICLIP) { win::send(h, BM_SETCHECK, self.anticlip as usize, 0); }
                if self.state.allowed() { self.state.store.set("Anticlipping", if self.anticlip { "1" } else { "0" }); }
                self.watch();
            }
            id::TASKBAR | id::TASKBAR_LABEL => self.toggle_taskbar(),
            id::METER => self.open_meters(),
            id::WIDE_LIST => {
                self.wide_list = !self.wide_list;
                if self.state.allowed() { self.state.store.set("Large Configurations List", if self.wide_list { "1" } else { "0" }); }
                self.rebuild();
            }
            id::SMALL => { self.small = !self.small; self.rebuild() }
            id::TRAY => self.hide(),
            id::DONE => self.close(),
            id::EXPERT => self.set_easy(false),
            id::HELP => self.open(HOME),
            id::NO_EFFECT => self.open_no_effect(),
            id::AUTOEQ => self.open_autoeq(),
            id::TEST => self.open_hearing(),
            _ => if let Some((i, id::FILTER)) = band_of(control) {
                if self.state.speaker().bands[i].disabled { self.right_click(control) } else { self.filter_popup(i) }
            } else if control == id::AUTOMATION {
                self.open_automation();
            } else if control == id::MIDI {
                self.open_midi();
            },
        }
    }

    fn chosen_speakers(&self) -> Vec<usize> {
        let Some(h) = self.item(id::SPEAKERS) else { return vec![self.state.speaker] };
        (0..self.state.config.speakers.len()).filter(|i| win::send(h, LB_GETSEL, *i, 0) > 0).collect()
    }

    fn choose_speaker(&mut self) {
        self.finish_edit();
        self.state.speaker = self.chosen_speakers().first().copied().unwrap_or(0);
        if self.chosen_speakers().is_empty() { self.fill_speakers(); }
        self.show_speaker();
    }

    fn show_speaker(&mut self) {
        self.fill_speaker();
        self.fill_title();
        self.select_band(None);
        self.update_graph();
    }

    fn choose_preset(&mut self) {
        self.finish_edit();
        let Some(h) = self.item(id::PRESETS) else { return };
        let index = win::send(h, LB_GETCURSEL, 0, 0);
        let Some(name) = usize::try_from(index).ok().and_then(|i| self.state.presets.get(i)).cloned() else { return };
        let ask = self.confirm == 1 || self.confirm == 2 && self.state.changed;
        if ask && !self.ask(&self.texts.with(410, &name)) { return self.select_preset(); }
        self.activate(&name);
    }

    pub fn activate(&mut self, name: &str) {
        self.stop_editor();
        self.state.trial = None;
        let bands = self.state.shown;
        match self.state.activate(name) {
            Ok(()) => {
                // SAFETY: a timer of this window; the file was just written.
                unsafe { let _ = KillTimer(Some(self.hwnd), SAVE_TIMER); }
                crate::log::write(format_args!("Selected configuration {name}"));
                self.problem = None;
                self.selected_band = None;
                if self.state.shown != bands { self.rebuild_and_graph(); } else { self.reload(); }
                self.fill_commands(true);
            }
            Err(e) => {
                self.problem = Some(format!("{name}: {e}"));
                crate::log::write(format_args!("{name}: {e}"));
                self.fill_message();
                self.select_preset();
            }
        }
    }

    fn choose_device(&mut self) {
        let Some(h) = self.item(id::DEVICES) else { return };
        let index = win::send(h, CB_GETCURSEL, 0, 0);
        let devices = self.audio.devices.lock().unwrap().clone();
        match usize::try_from(index - 1).ok().map(|i| devices.get(i)) {
            None => self.use_device(String::new(), String::new()),
            Some(Some(d)) => self.use_device(d.name.clone(), d.guid.clone()),
            Some(None) => return,
        }
        self.check_device();
    }

    fn use_device(&mut self, name: String, guid: String) {
        crate::log::write(format_args!("Selected device {name} {guid}"));
        (self.state.config.device, self.state.config.device_guid) = (name, guid);
        self.state.edited();
        self.fill_devices();
        self.changed();
    }

    fn filter_popup(&mut self, i: usize) {
        let mut choices: Vec<(isize, String)> = FILTERS.iter().enumerate().map(|(n, name)| (self.pictures.get(name), self.texts.get(3200 + n as u16).to_string())).collect();
        choices.push((self.pictures.get("filteroff"), self.texts.get(3199).into()));
        let Some(button) = self.item(band(i, id::FILTER)) else { return };
        let r = win::window_rect(button);
        self.popup_band = i;
        let popup = form::filters(self.hwnd, POINT { x: r.left, y: r.bottom }, r.right - r.left, &self.fonts, &choices);
        let current = form::item(popup, 100 + self.state.speaker().bands[i].filter as u16);
        // SAFETY: plain window calls.
        unsafe {
            let _ = ShowWindow(popup, SW_SHOW);
            let _ = SetFocus(Some(current));
        }
    }

    fn choose_filter(&mut self, choice: usize) {
        self.choose_filter_of(self.popup_band, choice);
    }

    pub fn choose_filter_of(&mut self, i: usize, choice: usize) {
        let b = &mut self.state.current().bands[i];
        if choice < Filter::ALL.len() { b.set_filter(Filter::ALL[choice]) } else { b.disabled = true }
        self.state.edited();
        self.after_band(i);
    }

    fn configurator(&mut self) {
        let program = store::install_path().map(|p| ["DeviceSelector.exe", "Configurator.exe"].map(|n| p.join(n))).into_iter().flatten().find(|p| p.exists());
        let Some(program) = program else { return self.tell(self.texts.get(193)) };
        // SAFETY: the strings outlive the call.
        unsafe { ShellExecuteW(Some(self.hwnd), None, &HSTRING::from(program.as_os_str()), None, &HSTRING::from(program.parent().unwrap_or(&program).as_os_str()), SW_SHOWNORMAL); }
    }

    fn open(&self, address: PCWSTR) {
        if self.answers.is_some() { return; }
        // SAFETY: the address is a constant.
        unsafe { ShellExecuteW(Some(self.hwnd), None, address, None, None, SW_SHOWNORMAL); }
    }

    // ------------------------------------------------------------ questions

    /// Volume changes that arrive during a dialog are lost, so ask for them again.
    /// Nothing else can be clicked while a dialog is open. Gives the window the dialog belongs to.
    fn dialog_start(&self) -> HWND {
        // SAFETY: plain window calls.
        unsafe {
            let active = GetActiveWindow();
            let front = self.panels.iter().map(|p| p.hwnd).find(|h| *h == active).unwrap_or(self.hwnd);
            for h in self.panels.iter().map(|p| p.hwnd).chain([self.hwnd]).filter(|h| *h != front) { let _ = EnableWindow(h, false); }
            front
        }
    }

    fn dialog_done(&self) {
        // SAFETY: plain window calls.
        for h in self.panels.iter().map(|p| p.hwnd).chain([self.hwnd]) { unsafe { let _ = EnableWindow(h, true); } }
        self.audio.tell(Command::DefaultDevice);
    }

    fn message_box(&mut self, text: &str, style: MESSAGEBOX_STYLE) -> bool {
        if let Some(a) = &mut self.answers { return !a.is_empty() && a.remove(0) == "yes"; }
        // SAFETY: the strings outlive the call.
        let answer = unsafe { MessageBoxW(Some(self.dialog_start()), &HSTRING::from(text), w!("Peace-rs"), style) };
        self.dialog_done();
        answer == IDYES || answer == IDOK
    }

    /// A short message at the mouse that goes away by itself.
    fn notice(&mut self, text: &str) {
        if self.answers.is_some() { return; }
        self.end_notice();
        let text = HSTRING::from(text);
        // SAFETY: plain window calls; the text is copied.
        unsafe {
            let Ok(h) = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_BALLOON), 0, 0, 0, 0, Some(self.hwnd), None, Some(win::instance()), None) else { return };
            let tool = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_TRACK | TTF_ABSOLUTE, hwnd: self.hwnd, lpszText: PWSTR(text.as_ptr() as _), ..Default::default() };
            win::send(h, TTM_ADDTOOLW, 0, &tool as *const _ as isize);
            let p = win::cursor();
            win::send(h, TTM_TRACKPOSITION, 0, (p.y as i16 as u16 as isize) << 16 | p.x as i16 as u16 as isize);
            win::send(h, TTM_TRACKACTIVATE, 1, &tool as *const _ as isize);
            self.notice = h;
            SetTimer(Some(self.hwnd), NOTICE_TIMER, 3000, None);
        }
    }

    fn end_notice(&mut self) {
        // SAFETY: a window and a timer of this program.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), NOTICE_TIMER);
            if !self.notice.is_invalid() { let _ = DestroyWindow(std::mem::take(&mut self.notice)); }
        }
    }

    /// What a second start of the program wants.
    fn request(&mut self, l: isize) -> bool {
        // SAFETY: Windows copied the data for the time of this message.
        let data = unsafe {
            let copy = &*(l as *const COPYDATASTRUCT);
            if copy.dwData != REQUEST || copy.lpData.is_null() || copy.cbData < 2 { return false; }
            std::slice::from_raw_parts(copy.lpData as *const u16, copy.cbData as usize / 2).to_vec()
        };
        let name = String::from_utf16_lossy(&data[1..]);
        if self.state.presets.contains(&name) { self.activate(&name); }
        match data[0] {
            1 => self.reveal(),
            2 => self.hide(),
            3 => self.close(),
            _ => {}
        }
        true
    }

    fn ask(&mut self, text: &str) -> bool {
        self.message_box(text, MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2)
    }

    /// The same with yes and no.
    fn ask_yes(&mut self, text: &str) -> bool { self.message_box(text, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) }

    fn tell(&mut self, text: &str) {
        self.message_box(text, MB_OK | MB_ICONINFORMATION);
    }

    /// Asks for one line of text.
    fn ask_line(&mut self, title: &str, label: &str, text: &str) -> Option<String> { self.ask_text(title, label, text, false) }

    /// The same without showing what is typed.
    fn ask_secret(&mut self, label: &str) -> Option<String> { self.ask_text(SHORT, label, "", true) }

    fn ask_text(&mut self, title: &str, label: &str, text: &str, secret: bool) -> Option<String> {
        if let Some(a) = &mut self.answers { return (!a.is_empty()).then(|| a.remove(0)); }
        let mut answer = String::new();
        let mut act = |h: HWND, control: u16, _| { if control == form::OK { answer = win::text(form::item(h, 100)); } control == form::OK };
        let mut f = Form::new(&self.fonts, title, (420, 100), &mut act);
        f.label(0, 15, 15, 390, label);
        if secret { f.secret(100, 15, 35, 390); } else { f.edit(100, 15, 35, 390, text); }
        f.button(form::OK, 220, 65, "OK");
        f.button(form::CANCEL, 317, 65, self.texts.get(2360));
        let done = f.show(self.dialog_start());
        self.dialog_done();
        done.then_some(answer)
    }

    fn save_dialog(&mut self) {
        if self.answers.as_ref().is_none_or(|a| a.is_empty()) { return self.open_save(); }
        let old = self.state.selected.clone();
        if let Some(name) = self.ask_line("", "", &old) {
            let key = self.state.keys.get(&name).cloned();
            self.save_as(&name, key.as_deref());
        }
    }

    /// True when the file was written.
    fn save_as(&mut self, name: &str, key: Option<&str>) -> bool {
        let name = name.trim();
        if !State::can_save(name) {
            self.tell(self.texts.own("This name cannot be used for a file.", "Такое имя нельзя использовать для файла."));
            return false;
        }
        if !self.state.allowed() {
            self.fill_message();
            return false;
        }
        if self.state.exists(name) && !self.ask(&self.texts.with(224, name)) { return false; }
        let result = self.state.save_as(name, key);
        let done = result.is_ok();
        self.after_file(name, result);
        done
    }

    fn after_file(&mut self, name: &str, result: std::io::Result<()>) {
        self.problem = result.err().map(|e| format!("{name}: {e}"));
        self.presets_changed();
        self.fill_message();
        self.fill_title();
    }

    fn rename_dialog(&mut self) {
        let old = self.state.selected.clone();
        if old.is_empty() || !self.state.presets.contains(&old) { return self.tell(self.texts.get(244)); }
        if !self.state.allowed() { return self.fill_message(); }
        let Some(new) = self.ask_line(self.texts.get(240), &self.texts.with(242, &old), &old) else { return };
        let new = new.trim();
        if new == old { return; }
        if !State::can_save(new) { return self.tell(self.texts.own("This name cannot be used for a file.", "Такое имя нельзя использовать для файла.")); }
        let result = self.state.rename(&old, new);
        self.after_file(new, result);
    }

    /// Deleted configurations go to the recycle bin.
    fn delete(&mut self) {
        let name = self.state.selected.clone();
        if name.is_empty() || !self.state.presets.contains(&name) { return self.tell(self.texts.get(264)); }
        if !self.state.allowed() { return self.fill_message(); }
        if !self.ask(&self.texts.with(262, &name)) { return; }
        let result = store::recycle(&self.state.store.path(&name));
        self.state.list_presets();
        if result.is_ok() {
            self.state.forget(&name);
            self.state.selected.clear();
            self.state.changed = false;
            self.state.save_current();
        }
        self.after_file(&name, result);
    }

    /// `filter` holds names and patterns, each with a zero behind it.
    fn choose_a_file(&mut self, title: &str, filter: &str) -> Option<PathBuf> {
        if let Some(a) = &mut self.answers { return (!a.is_empty()).then(|| a.remove(0).into()); }
        let (title, filter) = (HSTRING::from(title), HSTRING::from(filter));
        let mut file = [0u16; 1024];
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: self.dialog_start(), lpstrFile: PWSTR(file.as_mut_ptr()), nMaxFile: file.len() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()), lpstrTitle: if title.is_empty() { PCWSTR::null() } else { PCWSTR(title.as_ptr()) }, Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR, ..Default::default()
        };
        // SAFETY: the buffers outlive the call.
        let chosen = unsafe { GetOpenFileNameW(&mut o) }.as_bool();
        self.dialog_done();
        let length = file.iter().position(|c| *c == 0).unwrap_or(0);
        chosen.then(|| PathBuf::from(String::from_utf16_lossy(&file[..length])))
    }

    /// Asks where to save. An existing file is only overwritten when that was confirmed.
    fn choose_new_file(&mut self, title: &str, filter: &str, before: &str) -> Option<PathBuf> {
        if let Some(a) = &mut self.answers { return (!a.is_empty()).then(|| a.remove(0).into()); }
        let (title, filter) = (HSTRING::from(title), HSTRING::from(filter));
        // The ending of the first kind of files in the filter.
        let ending = HSTRING::from(filter.to_string_lossy().split('\0').nth(1).map_or(String::new(), |f| f.trim_start_matches("*.").to_string()));
        let mut file = [0u16; 1024];
        for (to, from) in file[..1000].iter_mut().zip(before.encode_utf16()) { *to = from; }
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: self.dialog_start(), lpstrFile: PWSTR(file.as_mut_ptr()), nMaxFile: file.len() as u32, lpstrDefExt: PCWSTR(ending.as_ptr()),
            lpstrFilter: PCWSTR(filter.as_ptr()), lpstrTitle: PCWSTR(title.as_ptr()), Flags: OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_NOCHANGEDIR, ..Default::default()
        };
        // SAFETY: the buffers outlive the call.
        let chosen = unsafe { GetSaveFileNameW(&mut o) }.as_bool();
        self.dialog_done();
        let length = file.iter().position(|c| *c == 0).unwrap_or(0);
        chosen.then(|| PathBuf::from(String::from_utf16_lossy(&file[..length])))
    }

    fn remove_speaker(&mut self) {
        if self.state.config.speakers.len() <= 1 { return self.tell(self.texts.get(2312)); }
        let text = format!("{} {} {}", self.texts.get(2310), self.state.speaker().name, self.texts.get(2311));
        if !self.ask(&text) { return; }
        self.state.config.speakers.remove(self.state.speaker);
        self.state.speaker = 0;
        self.state.edited();
        self.reload();
        self.save_later();
    }

    fn speaker_dialog(&mut self, add: bool) {
        const NAME: u16 = 100;
        const ALL: u16 = 101;
        const SOME: u16 = 102;
        const COPY: u16 = 103;
        const RULE: u16 = 104;
        const FIRST: u16 = 110;
        let (name, targets) = if add { (String::new(), "all".to_string()) } else { (self.state.speaker().name.clone(), self.state.speaker().targets.clone()) };
        let answer = if let Some(a) = &mut self.answers {
            if a.len() < 2 { return; }
            Some((a.remove(0), a.remove(0)))
        } else {
            let t = |n| self.texts.get(n);
            let mut result = (String::new(), String::new());
            let mode = std::cell::Cell::new(if targets.contains('=') { COPY } else if targets.is_empty() || targets.split(' ').any(|w| w == "all") { ALL } else { SOME });
            let chosen: Vec<&str> = targets.split(' ').collect();
            let mut act = |h: HWND, control: u16, code: u16| {
                match control {
                    0 => for (i, part) in EFFECT_PARTS.iter().enumerate() { form::set_checked(h, FIRST + i as u16, mode.get() == SOME && chosen.contains(part)); },
                    ALL | SOME | COPY if code == 0 => mode.set(control),
                    form::OK => {
                        result.0 = win::text(form::item(h, NAME)).trim().to_string();
                        let parts: Vec<&str> = EFFECT_PARTS.iter().enumerate().filter(|(i, _)| form::checked(h, FIRST + *i as u16)).map(|p| *p.1).collect();
                        let rule: String = win::text(form::item(h, RULE)).split_whitespace().collect();
                        let rule_ok = rule.split_once('=').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty());
                        result.1 = if mode.get() == SOME && !parts.is_empty() { parts.join(" ") } else if mode.get() == COPY && rule_ok { rule } else { "all".into() };
                        return !result.0.is_empty();
                    }
                    _ => return false,
                }
                for c in [ALL, SOME, COPY] { form::set_checked(h, c, mode.get() == c); }
                for i in 0..9 { win::enable(form::item(h, FIRST + i), mode.get() == SOME); }
                win::enable(form::item(h, RULE), mode.get() == COPY);
                false
            };
            let mut f = Form::new(&self.fonts, t(2300), (450, 320), &mut act);
            f.label(0, 10, 13, 0, t(2330));
            f.edit(NAME, 110, 10, 330, &name);
            f.label(0, 10, 42, 430, &self.texts.with(2340, if self.state.config.device.is_empty() { t(195) } else { &self.state.config.device }));
            f.check(ALL, 10, 72, t(160));
            f.check(SOME, 10, 97, t(170));
            for (i, (text, column, row)) in [(161, 0, 0), (163, 1, 0), (162, 2, 0), (164, 1, 1), (167, 0, 2), (168, 2, 2), (165, 0, 3), (169, 1, 3), (166, 2, 3)].into_iter().enumerate() {
                f.check(FIRST + i as u16, 30 + column * 140, 122 + row * 25, t(text));
            }
            f.check(COPY, 10, 222, t(171));
            f.edit(RULE, 30, 247, 400, if targets.contains('=') { &targets } else { "" });
            f.button(form::OK, 10, 285, t(2350));
            f.button(form::CANCEL, 108, 285, t(2360));
            let done = f.show(self.dialog_start());
            self.dialog_done();
            done.then_some(result)
        };
        let Some((name, targets)) = answer else { return };
        if add { self.state.speaker = self.state.config.insert_speaker(self.state.speaker, name, targets); }
        else { let s = self.state.current(); (s.name, s.targets) = (name, targets); }
        self.state.edited();
        self.reload();
        self.save_later();
    }

    // ------------------------------------------------------------ sound

    fn watch(&self) {
        let seen = win::style(self.hwnd) & (WS_VISIBLE.0 | WS_MINIMIZE.0) == WS_VISIBLE.0;
        self.watch_visible(seen);
    }

    /// The level is only read while somebody can see it or needs it.
    fn watch_visible(&self, seen: bool) {
        self.audio.tell(Command::Watch { bars: seen && !self.small, clip: self.anticlip && self.state.on, taskbar: self.taskbar.is_some() });
    }

    fn clip(&mut self, clipping: bool) {
        self.show(id::PEAK, clipping);
        self.show(id::NO_PEAK, !clipping);
        if let Some(t) = &self.taskbar { unsafe { let _ = t.SetProgressState(self.hwnd, if clipping { TBPF_ERROR } else { TBPF_NORMAL }); } }
        if clipping && self.anticlip && self.state.on && self.state.allowed() && self.state.speaker().targets == "all" {
            self.state.set_preamp(self.state.speaker().preamp - self.clip_step, true);
            self.fill_speaker();
            self.changed();
        }
    }

    fn toggle_taskbar(&mut self) {
        // SAFETY: COM is used on this thread only.
        unsafe {
            if let Some(t) = self.taskbar.take() {
                let _ = t.SetProgressState(self.hwnd, TBPF_NOPROGRESS);
            } else {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                self.taskbar = CoCreateInstance(&TaskbarList, None, CLSCTX_ALL).ok();
                if let Some(t) = &self.taskbar { let _ = t.SetProgressState(self.hwnd, TBPF_NORMAL); }
            }
        }
        if let Some(h) = self.item(id::TASKBAR) { win::send(h, BM_SETCHECK, self.taskbar.is_some() as usize, 0); }
        self.watch();
    }

    // ------------------------------------------------------------ tray and closing

    pub fn close(&mut self) {
        crate::log::write("Program closed");
        self.finish_edit();
        self.stop_editor();
        while let Some(kind) = self.panels.last().map(|p| p.kind) { self.close_panel(kind); }
        if self.state.unsaved { self.state.save_current(); }
        if self.state.store.live && self.state.allowed() {
            let r = win::window_rect(self.hwnd);
            // A minimised window is far outside the screen.
            if r.left > -32000 && self.state.settings.number("General", "Save Window Positions", 1.0) != 0.0 {
                self.state.store.set("Window Main X Position", &r.left.to_string());
                self.state.store.set("Window Main Y Position", &r.top.to_string());
            }
        }
        if self.state.settings.number("General", "Empty on Leave", 0.0) == 1.0 { self.state.leave_empty(); }
        self.hide_tray();
        self.hotkeys.release(self.hwnd);
        RESTART.set(self.restart);
        self.quit = true;
    }

    /// What only the running program does, not the windows of the tests.
    fn go_live(&mut self) {
        if self.state.store.live { mark(self.hwnd, LIVE); }
        self.hotkeys.live = true;
        self.hotkeys.take(self.hwnd);
        if self.state.settings.number("General", "Volume Show", 0.0) == 1.0 { self.open_volume(); }
        self.fill_detached();
        self.install_configurations();
        if self.state.store.live { let _ = self.keep_copies(); }
        self.listen();
        self.start_midi();
        self.take_effect();
    }

    /// Equalizer APO shall do what the window shows from the start. Its file can be gone or empty,
    /// after Peace was uninstalled for example. A file that is right already stays untouched.
    pub fn take_effect(&mut self) { if self.state.store.dir.is_dir() { self.state.send(); } }

    /// The same when somebody takes the files away while the window is open.
    pub fn keep_effect(&mut self) {
        if self.quiet && self.answers.is_none() || !self.state.allowed() { return; }
        let free = self.state.store.included() == store::Included::Free;
        if free { if let Err(e) = self.state.store.include() { crate::log::write(format_args!("config.txt: {e}")); } }
        if free || self.state.store.emptied() { self.take_effect(); }
    }

    /// Every half second: moves the pre amplifying of a copy of the settings, then reports and ends.
    fn measure_step(&mut self) {
        let status = self.state.write_delay();
        let Some((length, file, delays)) = &mut self.measure else { return };
        delays.extend(status.map(|d| d.as_secs_f64() * 1000.0));
        if delays.len() as u32 * 500 >= length.as_millis() as u32 {
            let _ = std::fs::write(file, measure::report(*length, delays));
            self.quit = true;
            return;
        }
        if !self.state.store.live {
            let v = self.state.speaker().preamp;
            self.state.set_preamp(if v > -10.0 { v - 0.1 } else { 0.0 }, true);
            self.fill_speaker();
            self.changed();
        }
    }

    // ------------------------------------------------------------ hints

    fn tool(&self, control: HWND) -> TTTOOLINFOW {
        TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND | TTF_SUBCLASS, hwnd: self.hwnd, uId: control.0 as usize, lpszText: PWSTR(TEXT_CALLBACK), ..Default::default() }
    }

    fn add_tip(&self, control: HWND) {
        win::send(self.tips, TTM_ADDTOOLW, 0, &self.tool(control) as *const _ as isize);
    }

    fn notify(&mut self, l: isize) -> Option<isize> {
        // SAFETY: Windows passes a valid structure of the kind its code says.
        unsafe {
            let header = &*(l as *const NMHDR);
            match header.code {
                TTN_GETDISPINFOW => {
                    // SAFETY: the control lives in this window.
                    let id = GetDlgCtrlID(HWND(header.idFrom as _)) as u16;
                    self.tip = self.tip_text(id).encode_utf16().chain([0]).collect();
                    (*(l as *mut NMTTDISPINFOW)).lpszText = PWSTR(self.tip.as_mut_ptr());
                }
                UDN_DELTAPOS => {
                    let up = (*(l as *const NMUPDOWN)).iDelta;
                    self.finish_edit();
                    self.state.current().delay = (self.state.speaker().delay + up as f64).max(0.0);
                    self.after_shape();
                    return Some(1);
                }
                _ => return None,
            }
        }
        Some(0)
    }

    pub fn tip_text(&self, control: u16) -> String {
        let t = |n| self.texts.get(n);
        let s = self.state.speaker();
        if let Some((i, part)) = band_of(control) {
            let (b, n) = (&s.bands[i], i + 1);
            let own = self.own_tip(i, match part { id::FREQ => 0, id::Q => 2, _ => 1 });
            return match part {
                id::FREQ => format!("{} {} Hz {} {n}{own}", t(34), num::text(b.freq), t(35)),
                id::GAIN | id::SLIDER => format!("{} {} dB {} {n}{own}", t(36), num::text(b.gain), t(35)),
                id::Q => format!("{} {} {} {n}{own}", if b.filter.is_cascade() { t(47) } else { t(38) }, num::text(b.q), t(35)),
                _ if b.disabled => t(43).into(),
                _ => format!("{} {} {n}, {}\r\n{}", t(3200 + b.filter as u16), t(35), t(41), t(42)),
            };
        }
        let volume = || format!("{} {}%", t(573), self.volume.map_or(0, |v| v.0));
        match control {
            id::ICON => TITLE.into(),
            id::EXPERT => self.texts.with(771, SHORT),
            id::SWITCH_ON => self.texts.with(27, "Peace"),
            id::SWITCH_OFF => self.texts.with(28, "Peace"),
            id::PREAMP | id::PREAMP_SLIDER => format!("{} {} dB {}{}", t(32), num::text(s.preamp), s.name, if self.anticlip { format!("\r\n{}", t(562)) } else { String::new() }),
            id::NO_EFFECT => self.texts.own("Finds out why the equalizer changes nothing", "Выясняет, почему эквалайзер ничего не меняет").into(),
            id::SPEAKER_ON | id::MAIN_SPEAKER => t(26).into(),
            id::SPEAKER_OFF | id::MAIN_MUTED => t(25).into(),
            id::DETACH => t(24).into(),
            id::ATTACH => t(23).into(),
            id::ALL_GAIN => t(45).into(),
            id::ALL_Q => t(46).into(),
            id::DELAY | id::DELAY_ARROWS => t(72).into(),
            id::DELAY_UNIT => t(73).into(),
            id::GEQ_OFF | id::GEQ_ON => t(58).into(),
            id::IMPORT => t(56).into(),
            id::AUTOEQ => t(57).into(),
            id::SET1..=id::SET4 => {
                let list: Vec<String> = edit::FREQUENCY_SETS[(control - id::SET1) as usize].iter().map(|f| num::text(f.0)).collect();
                format!("{} {}\r\n{}", t(51), list.join(", "), t(52))
            }
            id::FLATTEN => t(81).into(),
            id::UP => format!("+{} dB {}", num::text(self.shape.0), t(83)),
            id::DOWN => format!("-{} dB {}", num::text(self.shape.0), t(85)),
            id::LEFT => t(87).into(),
            id::RIGHT => t(89).into(),
            id::EXPAND => t(91).into(),
            id::COMPRESS => t(93).into(),
            id::SPEAKER_TOGGLE => format!("{}, Ctrl+T", t(157)),
            id::SPEAKERS => t(151).into(),
            id::SPEAKER_CHANGE => t(152).into(),
            id::SPEAKER_ADD => t(153).into(),
            id::SPEAKER_REMOVE => t(154).into(),
            id::SPEAKER_COPY => self.texts.with(185, &s.name),
            id::SPEAKER_PASTE => t(188).replace("$1", self.state.copied.as_ref().map_or("", |c| &c.name)).replace("$2", &s.name),
            id::DEVICES => t(196).into(),
            id::CONFIGURATOR => t(2038).into(),
            id::EFFECTS | id::EFFECTS_ON => t(76).into(),
            id::COMMANDS | id::COMMANDS_ON => t(199).into(),
            id::GRAPH => t(197).into(),
            id::TEST => t(6501).into(),
            id::MORE => format!("{}, Ctrl+=", t(60)),
            id::LESS => format!("{}, Ctrl+-", t(62)),
            id::BAND_LEFT => self.selected_band.map_or(String::new(), |i| format!("{} {} {}", t(64), i + 1, t(65))),
            id::BAND_RIGHT => self.selected_band.map_or(String::new(), |i| format!("{} {} {}", t(66), i + 1, t(67))),
            id::PREDEFINED => t(279).into(),
            id::METER => format!("{}\r\n{}\r\n{}", t(551), t(553), t(552)),
            id::METER_LABEL | id::NO_PEAK | id::PEAK => t(551).into(),
            id::NOT_FORCED => t(5881).into(),
            id::FORCED => t(5882).into(),
            id::ANTICLIP | id::ANTICLIP_LABEL if !self.easy => format!("{}\r\n{}", t(561), t(5798)),
            id::ANTICLIP | id::ANTICLIP_LABEL => t(561).into(),
            id::VOLUME_METER => volume().replace(t(573), t(570)),
            id::VOLUME | id::VOLUME_LABEL => volume(),
            id::TASKBAR | id::TASKBAR_LABEL => t(566).into(),
            id::SAVE => format!("{}, Ctrl+S", t(221)),
            id::HOTKEY => t(231).into(),
            id::RENAME => t(241).into(),
            id::DELETE => t(261).into(),
            id::SHORTCUT => t(321).into(),
            id::EXPORT => t(301).into(),
            id::AUTOMATION => format!("{}\r\n{}\r\n{}", t(350), t(351), self.automation_text()),
            id::MIDI => t(7952).into(),
            id::SETTINGS => self.texts.with(801, SHORT),
            id::HELP => "github.com/pleechka/peace-rs".into(),
            id::TRAY => t(901).into(),
            id::DONE => self.texts.with(1001, SHORT),
            id::WIDE_LIST => t(if self.wide_list { 612 } else { 611 }).into(),
            id::SMALL => t(if self.small { 602 } else { 601 }).into(),
            id::PRESETS => if self.state.config.description.is_empty() { String::new() } else { self.state.config.description.replace('|', "\r\n") },
            _ => String::new(),
        }
    }
}

/// Marks the window that works on the real settings, not on a copy of them.
pub const LIVE: PCWSTR = w!("PeaceRsLive");

/// Lets a second start find this window.
pub fn mark(hwnd: HWND, name: PCWSTR) {
    // SAFETY: a window of this thread and a constant name. Windows forgets the mark together with the window.
    unsafe { let _ = SetPropW(hwnd, name, Some(HANDLE(1 as _))); }
}

/// The number of our WM_COPYDATA messages: what to do with the window, then the name of a configuration.
const REQUEST: usize = 0x5045_4143;

/// Passes the wish of a second start on. False when no other peace-rs works on the real settings.
pub fn tell_running(preset: &str, show: Show) -> bool { tell_marked(LIVE, preset, show) }

pub fn tell_marked(mark: PCWSTR, preset: &str, show: Show) -> bool {
    // SAFETY: plain window calls; the data outlives the call that sends it.
    unsafe {
        let mut before = None;
        loop {
            let Ok(h) = FindWindowExW(None, before, CLASS, None) else { return false };
            before = Some(h);
            if GetPropW(h, mark).is_invalid() { continue; }
            let mut process = 0;
            GetWindowThreadProcessId(h, Some(&mut process));
            // The other program may take the foreground only if this one lets it.
            let _ = AllowSetForegroundWindow(process);
            let data: Vec<u16> = [show as u16].into_iter().chain(preset.encode_utf16()).collect();
            let copy = COPYDATASTRUCT { dwData: REQUEST, cbData: data.len() as u32 * 2, lpData: data.as_ptr() as _ };
            let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&copy as *const _ as isize), SMTO_ABORTIFHUNG, 5000, None);
            return true;
        }
    }
}

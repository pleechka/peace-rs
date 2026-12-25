//! The icon in the notification area with its menu, and what hides and shows the windows.
use super::*;
use crate::panel::Kind;

/// What the notification area shows at the moment.
pub struct Tray { icon: &'static str, tip: String }

/// Peace's colours of a configuration. Its blue icon is red here.
pub const COLORS: [&str; 13] = ["red", "yellow", "red", "green", "cyan", "purple", "orange", "yellowgreen", "redpurple", "broken1", "broken2", "broken3", "broken4"];

/// What the menu offers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item { Settings = 1, Effects, Mute, Preamp, Devices, Configurator, Positions, Window, Switch, KeepWindows, Startup, Restart, Exit }
const ITEMS: [Item; 13] = [Item::Settings, Item::Effects, Item::Mute, Item::Preamp, Item::Devices, Item::Configurator, Item::Positions, Item::Window, Item::Switch, Item::KeepWindows, Item::Startup, Item::Restart, Item::Exit];
const PRESETS: usize = 1000;

impl App {
    pub(super) fn tray_active(&self) -> bool { self.state.settings.number("General", "Tray Active", 1.0) != 0.0 }
    pub(super) fn setting(&self, key: &str, default: f64) -> bool { self.state.settings.number("General", key, default) == 1.0 }

    /// The colour the current configuration wants.
    pub(super) fn color(&self) -> &'static str { COLORS.get(self.state.config.icon as usize).copied().unwrap_or(COLORS[0]) }

    fn tray_now(&self) -> Tray {
        let icon = picture::icon_name(if self.state.on { self.color() } else { "off" }, self.state.muted);
        let mut tip = format!("{SHORT} {}\r\n{}", env!("CARGO_PKG_VERSION"), self.state.title());
        if self.setting("Tray Pre Amp Show", 0.0) { tip += &format!("\r\n{} {} dB", self.texts.get(21), num::text(self.state.config.speakers[0].preamp)); }
        Tray { icon, tip }
    }

    fn notify_icon(&self, message: NOTIFY_ICON_MESSAGE, note: Option<&str>) {
        let Some(tray) = &self.tray else { return };
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: TRAY, ..Default::default() };
        // SAFETY: plain call.
        let icon = Icon::new(tray.icon, unsafe { GetSystemMetrics(SM_CXSMICON) });
        d.hIcon = icon.0;
        let fill = |to: &mut [u16], text: &str| { let last = to.len() - 1; for (to, from) in to[..last].iter_mut().zip(text.encode_utf16()) { *to = from; } };
        fill(&mut d.szTip, &tray.tip);
        if let Some(note) = note {
            d.uFlags |= NIF_INFO;
            d.dwInfoFlags = NIIF_NOSOUND;
            fill(&mut d.szInfoTitle, SHORT);
            fill(&mut d.szInfo, note);
        }
        // SAFETY: the structure knows its size; Windows copies the icon.
        unsafe { let _ = Shell_NotifyIconW(message, &d); }
    }

    pub(super) fn show_tray(&mut self) {
        if self.tray.is_some() { return; }
        self.tray = Some(self.tray_now());
        self.notify_icon(NIM_ADD, None);
    }

    pub(super) fn hide_tray(&mut self) {
        self.notify_icon(NIM_DELETE, None);
        self.tray = None;
    }

    /// The taskbar was started again and has forgotten the icon.
    pub(super) fn tray_again(&mut self) {
        if self.tray.take().is_some() { self.show_tray(); }
    }

    pub(super) fn update_tray(&mut self) {
        let Some(old) = &self.tray else { return };
        let new = self.tray_now();
        if old.icon == new.icon && old.tip == new.tip { return; }
        self.tray = Some(new);
        self.notify_icon(NIM_MODIFY, None);
    }

    /// The icon has the same name, but another theme brings another picture.
    pub(super) fn tray_look(&self) { if self.tray.is_some() { self.notify_icon(NIM_MODIFY, None); } }

    /// A message beside the icon, if the user wants them.
    pub(super) fn tray_note(&mut self, text: &str) {
        if self.setting("Show Tray Message", 1.0) { self.notify_icon(NIM_MODIFY, Some(text)); }
    }

    pub(super) fn visible(&self) -> bool { win::style(self.hwnd) & WS_VISIBLE.0 != 0 }

    pub(super) fn hide(&mut self) {
        self.finish_edit();
        if self.answers.is_some() { return; }
        self.show_tray();
        crate::log::write("Windows hidden");
        // SAFETY: plain window calls.
        unsafe {
            if !self.graph.is_invalid() { let _ = ShowWindow(self.graph, SW_HIDE); }
            for p in self.panels.iter().filter(|p| !p.kind.floating()) { let _ = ShowWindow(p.hwnd, SW_HIDE); }
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.watch_visible(false);
    }

    pub(super) fn reveal(&mut self) {
        if self.answers.is_some() { return; }
        crate::log::write("Windows shown");
        // SAFETY: plain window calls.
        unsafe {
            let _ = ShowWindow(self.hwnd, if IsIconic(self.hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
            if !self.graph.is_invalid() { let _ = ShowWindow(self.graph, SW_SHOWNA); }
            for p in self.panels.iter().filter(|p| !p.kind.floating()) { let _ = ShowWindow(p.hwnd, SW_SHOWNA); }
            let _ = SetForegroundWindow(self.hwnd);
        }
        if !self.tray_active() { self.hide_tray(); }
        self.check_original();
        self.watch();
    }

    pub(super) fn toggle(&mut self) {
        if self.visible() { self.hide() } else { self.reveal() }
    }

    pub(super) fn tray_message(&mut self, event: u32) {
        let (menu_on_left, slider_on_left) = (self.setting("Former Tray Mouse", 0.0), self.setting("Tray Pre Amp Show", 0.0));
        let window = |a: &mut App| if a.setting("Tray Show GUI", 1.0) { a.reveal() } else { a.toggle() };
        match event {
            WM_LBUTTONUP if menu_on_left => self.tray_menu(),
            WM_LBUTTONUP if slider_on_left => self.tray_volume(),
            WM_LBUTTONUP => window(self),
            WM_LBUTTONDBLCLK if menu_on_left || slider_on_left => window(self),
            WM_RBUTTONUP => self.tray_menu(),
            _ => {}
        }
    }

    fn tray_menu(&mut self) {
        self.check_original();
        let named = |n| self.texts.with(n, SHORT);
        let text = |n| self.texts.get(n).to_string();
        let startup = self.startup_file().is_some_and(|f| f.exists());
        // SAFETY: the menu is destroyed at the end, together with its submenu.
        let choice = unsafe {
            let (Ok(menu), Ok(presets)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
            let add = |item: Item, text: String, checked: bool| { let _ = AppendMenuW(menu, if checked { MF_CHECKED } else { MF_STRING }, item as usize, &HSTRING::from(text)); };
            let line = || { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None); };
            add(Item::Settings, text(2017), false);
            line();
            add(Item::Effects, text(2018), false);
            line();
            add(Item::Mute, text(if self.state.muted { 2023 } else { 2020 }), self.state.muted);
            add(Item::Preamp, text(2030), false);
            line();
            add(Item::Devices, text(2036), false);
            add(Item::Configurator, text(2038), false);
            line();
            add(Item::Positions, named(2016), false);
            add(Item::Window, named(if self.visible() { 2003 } else { 2000 }), false);
            add(Item::Switch, named(if self.state.on { 2011 } else { 2010 }), false);
            add(Item::KeepWindows, named(2006), !self.setting("Hide interfaces", 1.0));
            add(Item::Startup, named(2080), startup);
            add(Item::Restart, named(2090), false);
            line();
            for (i, p) in self.state.presets.iter().enumerate() {
                let _ = AppendMenuW(presets, if *p == self.state.selected { MF_CHECKED } else { MF_STRING }, PRESETS + i, &HSTRING::from(self.preset_line(p).replace('&', "&&")));
            }
            let _ = AppendMenuW(menu, MF_POPUP, presets.0 as usize, &HSTRING::from(text(2040)));
            line();
            add(Item::Exit, text(2100), false);
            let p = win::cursor();
            // Without this the menu stays when something else is clicked.
            let _ = SetForegroundWindow(self.hwnd);
            let choice = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, self.hwnd, None).0 as usize;
            let _ = DestroyMenu(menu);
            choice
        };
        if let Some(item) = ITEMS.into_iter().find(|i| *i as usize == choice) { return self.tray_choice(item); }
        if let Some(name) = choice.checked_sub(PRESETS).and_then(|i| self.state.presets.get(i)).cloned() { self.tray_preset(&name); }
    }

    fn tray_preset(&mut self, name: &str) {
        self.activate(name);
        let mut note = name.to_string();
        if self.setting("Hide interfaces", 1.0) && self.visible() {
            note += &format!(", {SHORT} {}", self.texts.get(2050));
            self.hide();
        }
        self.tray_note(&note);
    }

    pub fn tray_choice(&mut self, item: Item) {
        match item {
            Item::Settings => { self.reveal(); self.click(id::SETTINGS) }
            Item::Effects => { self.reveal(); self.click(id::EFFECTS) }
            Item::Mute => self.act(Action::Mute),
            Item::Preamp => self.tray_volume(),
            // SAFETY: constant strings.
            Item::Devices => unsafe { ShellExecuteW(None, None, w!("control.exe"), w!("mmsys.cpl,,0"), None, SW_SHOWNORMAL); },
            Item::Configurator => self.configurator(),
            Item::Positions => self.reset_positions(),
            Item::Window => self.toggle(),
            Item::Switch => self.act(Action::OnOff),
            Item::KeepWindows => {
                let hide = !self.setting("Hide interfaces", 1.0);
                self.state.remember("General", "Hide interfaces", if hide { "1" } else { "0" });
                self.tell(self.texts.get(if hide { 2007 } else { 2008 }));
            }
            Item::Startup => self.toggle_startup(),
            Item::Restart => { self.restart = true; self.close() }
            Item::Exit => self.close(),
        }
    }

    /// Brings all windows back to the middle of the main monitor.
    pub(super) fn reset_positions(&mut self) {
        const WINDOWS: [&str; 25] = [
            "Main", "Commands", "Graph", "Graph Settings", "Effects", "Midi", "Midi Settings", "Routing", "Surround", "Upmix", "Midside", "Effects Settings", "Test", "Use", "Automation",
            "Save", "Export", "Import", "Hotkey", "Peak Meters", "Settings", "Sliders Keys Settings", "Themes Settings", "Shortcut", "Force Mute",
        ];
        if !self.message_box(&self.texts.with(2014, SHORT), MB_YESNO | MB_ICONWARNING) || !self.state.allowed() { return; }
        let open: Vec<Kind> = self.panels.iter().map(|p| p.kind).collect();
        for kind in open { self.close_panel(kind); }
        for name in WINDOWS {
            for axis in ["X", "Y"] {
                let key = format!("Window {name} {axis} Position");
                if self.state.settings.get("General", &key).is_some() { self.state.remember("General", &key, "-1"); }
            }
        }
        for key in ["Volume X", "Volume Y"] { self.state.remember("General", key, "-1"); }
        let (r, area) = (win::window_rect(self.hwnd), win::work_area(POINT::default()));
        let (x, y) = ((area.left + area.right - r.right + r.left) / 2, (area.top + area.bottom - r.bottom + r.top) / 2);
        // SAFETY: plain window call.
        unsafe { let _ = SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    }
}

//! The windows for colours, sliders and themes. Everything chosen here counts at once.
use super::*;
use crate::{
    data, panel::{Event, Kind, Panel, Shown, SCROLL},
    skin::{Skin, BACK, BUTTON, BUTTON_TEXT, DISABLED, HOVER, INPUT, LINK, LIST, LIST_TEXT, SUPPORT, TEXT, TICKS, TICK_0},
};
use peace_core::ini::{self, Ini};
use std::path::Path;

pub mod look_id {
    pub const HIDE: u16 = 2;
    pub const THEMES: u16 = 101;
    pub const SCHEME: u16 = 102;
    pub const RESET: u16 = 103;
    pub const HELP: u16 = 104;
    pub const SAVE_AS: u16 = 105;
    pub const READ: u16 = 106;
    pub const NOTE: u16 = 107;
    pub const FOLLOW: u16 = 108;
    /// The button of a colour and the field that shows it, with the numbers of `skin`.
    pub const COLORS: u16 = 200;
    pub const FIELDS: u16 = 220;
    pub const WINDOWS_BUTTONS: u16 = 240;
    pub const OWN_BUTTONS: u16 = 241;
    pub const OWN_LIST: u16 = 242;
    pub const LEVEL: u16 = 243;
    pub const DEFAULT_THUMB: u16 = 250;
    pub const THUMBS: u16 = 251;
    pub const THUMB_PICTURES: u16 = 281;
    pub const THUMB_AT: u16 = 310;
    pub const PREAMP_AT: u16 = 311;
    pub const SIZE: u16 = 312;
    pub const TINTS: u16 = 313;
    pub const RAILS: u16 = 320;
    pub const TICKS_ON: u16 = 330;
    pub const SUPPORT_ON: u16 = 331;
    pub const SWITCHES: u16 = 340;
    pub const SWITCH_PICTURES: u16 = 350;

    // The themes window.
    pub const THEME_LIST: u16 = 101;
    pub const ADD: u16 = 102;
    pub const CLEAN: u16 = 103;
    pub const README: u16 = 104;
    pub const PREVIEW: u16 = 105;
    pub const INSTALL: u16 = 106;
    pub const REMOVE: u16 = 107;
    pub const VIEW: u16 = 108;
    pub const THEME_HELP: u16 = 109;
}
use look_id::*;

/// Texts of the buttons that choose a colour; their hints are the last number.
const COLOR_TEXTS: [(usize, u16, u16); 11] = [
    (BACK, 1650, 1652), (TEXT, 1660, 1662), (DISABLED, 1664, 1665), (LINK, 1667, 1668), (BOX_COLOR, 1670, 1672), (INPUT, 1680, 1682),
    (BUTTON, 1653, 1654), (HOVER, 1655, 1656), (BUTTON_TEXT, 1657, 1658), (LIST, 1677, 1678), (LIST_TEXT, 1679, 1683),
];
const BOX_COLOR: usize = crate::skin::BOX;
const TICK_TEXTS: [(usize, u16, u16); 3] = [(TICKS, 1721, 1722), (TICK_0, 1723, 1724), (SUPPORT, 1727, 1728)];
const ROW: usize = 9;
const M: i32 = 10;
const G: &str = "General";
const FOLDER: &str = "Theme Settings Save Folder";
const PREVIEW_SIZE: (i32, i32) = (750, 500);

impl App {
    // ------------------------------------------------------------ colours and sliders

    pub fn open_look(&mut self) {
        let title = format!("{SHORT} {}", self.texts.get(1600));
        self.open_panel(Kind::Look, &title, (905, 577), |a, p| a.build_look(p));
        self.fill_look();
    }

    fn build_look(&self, p: &Panel) {
        const H: i32 = 577;
        const FIELD: i32 = 20;
        let t = |n| self.texts.get(n);
        // Long texts make the left part and the window wider.
        let widest = |texts: &[u16], least: i32| texts.iter().map(|n| p.width(t(*n))).max().unwrap_or(0).max(least);
        let left = widest(&COLOR_TEXTS.map(|c| c.1), 160) + 15;
        let end = M + left + 5 + FIELD;
        let checks = widest(&[1687, 1673, 1675, 1684], 0).max(p.width(self.follow_text())) + M + 16;
        let x = end.max(checks) + 20;
        let color = |i: usize, x: i32, y: i32, w: i32, text: u16, tip: u16| {
            p.button(COLORS + i as u16, x, y, w, t(text), t(tip));
            p.field(FIELDS + i as u16, (x + w + 5, y, FIELD, 25), true, t(tip));
        };
        p.bold(NOTE, M, 5, t(1414));
        p.button(THEMES, M, 25, end - M, t(1606), t(1607));
        p.label(0, M, 70, 0, t(1610));
        let combo = M + p.width(t(1610)) + 2;
        let schemes: Vec<&str> = (1615..=1627).map(t).collect();
        p.combo(SCHEME, combo, 66, end - combo, &schemes, 0, t(1612));
        let follow = self.follow_text();
        p.check(FOLLOW, M, 90, follow, "", false);
        let mut y = 112;
        for (i, text, tip) in &COLOR_TEXTS[..6] { color(*i, M, y, left, *text, *tip); y += 30; }
        y += 5;
        p.check(WINDOWS_BUTTONS, M, y, t(1687), t(1688), false);
        y += 25;
        p.check(OWN_BUTTONS, M, y, t(1673), t(1674), false);
        y += 20;
        for (i, text, tip) in &COLOR_TEXTS[6..9] { color(*i, M, y, left, *text, *tip); y += 30; }
        p.check(OWN_LIST, M, y, t(1675), t(1676), false);
        y += 20;
        for (i, text, tip) in &COLOR_TEXTS[9..] { color(*i, M, y, left, *text, *tip); y += 30; }
        p.check(LEVEL, M, H - 60, t(1684), t(1685), false);

        // Knobs: three rows of pictures.
        let labels = widest(&[1750, 1700, 1730, 1710], 110) + 5;
        let rails = widest(&[1711, 1712, 1713, 1714, 1715, 1716], 66) + 24;
        let ticks = [p.width(t(1720)) + 26, p.width(t(1726)) + 26].into_iter().max().unwrap_or(0);
        let tick_w = widest(&[1721, 1723, 1727], 150) + 10;
        let bottom = 3 * (87 + M) + p.width_bold(t(1604)) + 2 * (widest(&[1784, 1794], 114) + 16 + M);
        let need = [labels + 6 * rails, ticks + 2 * (tick_w + 5 + FIELD + 10), 9 * 76 + 5, 6 * 108].into_iter().max().unwrap_or(0) + x + M + 5;
        let width = need.max(bottom + M).max(905);
        p.group((x, 25, width - x - M, 160), t(1690));
        let x = x + 8;
        p.radio(DEFAULT_THUMB, x, 43, t(1691), "", false, true);
        for n in 0..skin::THUMBS.len() {
            let (cx, cy) = (x + 76 * (n % ROW) as i32, 70 + 38 * (n / ROW) as i32);
            p.radio(THUMBS + n as u16, cx, cy, "", "", false, false);
            p.field(THUMB_PICTURES + n as u16, (cx + 18, cy - 7, 54, 34), false, "");
        }
        let mut y = 195;
        p.label(0, x, y + 4, 0, t(1750));
        p.combo(THUMB_AT, x + labels, y, 120, &[t(1752), t(1753), t(1754)], 0, t(1751));
        p.combo(PREAMP_AT, x + labels + 150, y, 120, &[t(1756), t(1757), t(1758)], 0, t(1755));
        y += 31;
        let slider = |id: u16, y: i32, limit: i32, tip: &str| {
            let h = p.slider(id, (x + labels - 5, y - 2, width - x - labels - 10, 28), 0x401, (-limit, limit), (50, 18, 10));
            p.tip(h, tip);
        };
        p.label(0, x, y + 2, 0, t(1700));
        slider(SIZE, y, 50, t(1702));
        y += 36;
        p.label(0, x, y + 2, 0, t(1730));
        for n in 0..3 { slider(TINTS + n, y, 100, t(1731 + n)); y += 28; }
        y += 8;
        p.label(0, x, y + 1, 0, t(1710));
        for n in 0..6 { p.radio(RAILS + n, x + labels + n as i32 * rails, y, t(1711 + n), "", false, n == 0); }
        y += 25;
        p.check(TICKS_ON, x, y + 4, t(1720), "", false);
        color(TICKS, x + ticks, y, tick_w, TICK_TEXTS[0].1, TICK_TEXTS[0].2);
        color(TICK_0, x + ticks + tick_w + 5 + FIELD + 10, y, tick_w, TICK_TEXTS[1].1, TICK_TEXTS[1].2);
        y += 35;
        p.check(SUPPORT_ON, x, y + 4, t(1726), "", false);
        color(SUPPORT, x + ticks, y, tick_w, TICK_TEXTS[2].1, TICK_TEXTS[2].2);
        y += 32;
        p.group((x - 8, y, width - x + 8 - M, 70), t(1740));
        for n in 0..6 {
            p.radio(SWITCHES + n, x + 4 + n as i32 * 108, y + 32, "", "", false, n == 0);
            p.field(SWITCH_PICTURES + n, (x + 22 + n as i32 * 108, y + 16, 78, 50), false, "");
        }

        let (y, wide) = (H - 35, widest(&[1784, 1794], 114) + 16);
        p.button(HIDE, M, y, 87, t(1790), t(1792));
        p.button(RESET, M + 97, y, 87, t(1776), t(1777));
        p.button(HELP, M + 194, y, 87, t(1780), t(1782));
        p.bold(0, M + 291, y + 5, t(1604));
        p.button(SAVE_AS, width - 2 * (wide + M), y, wide, t(1784), &self.texts.with(1785, "theme.ini"));
        p.button(READ, width - wide - M, y, wide, t(1794), &self.texts.with(1795, "theme.ini"));
        p.widen(width);
    }

    fn follow_text(&self) -> &'static str { self.texts.own("Dark while Windows is dark", "Тёмный вид, когда тёмная Windows") }

    /// Windows may have become dark or light.
    pub(super) fn follow_windows(&mut self) {
        if !skin::look().outdated() { return; }
        self.new_look();
        self.fill_look();
    }

    pub fn fill_look(&self) {
        let Some(p) = self.panel(Kind::Look) else { return };
        let look = skin::look();
        let s = &look.skin;
        let own = s.kind == 1;
        // The note is about the theme's settings; its pictures alone change nothing here.
        win::show(p.item(NOTE), look.has_theme());
        p.choose(SCHEME, s.kind);
        for i in 0..s.colors.len() {
            let on = match i { BUTTON..=HOVER => own && s.own_buttons && !s.windows_buttons, LIST | LIST_TEXT => own && s.own_list, TICKS.. => true, _ => own };
            p.enable(COLORS + i as u16, on);
            p.enable(FIELDS + i as u16, on);
            // Windows' own colours are not ours to show.
            if look.colored() || i >= TICKS { p.show_in(FIELDS + i as u16, Shown::Color(s.colors[i])); } else { p.show_in(FIELDS + i as u16, Shown::Nothing); }
        }
        p.enable(WINDOWS_BUTTONS, s.kind > 0);
        p.enable(FOLLOW, s.kind == 0);
        p.enable(OWN_BUTTONS, own && !s.windows_buttons);
        p.enable(OWN_LIST, own);
        let check = |id, on: bool| { win::send(p.item(id), BM_SETCHECK, on as usize, 0); };
        for (id, on) in [(FOLLOW, s.follow), (WINDOWS_BUTTONS, s.windows_buttons), (OWN_BUTTONS, s.own_buttons), (OWN_LIST, s.own_list), (TICKS_ON, s.ticks), (SUPPORT_ON, s.support), (LEVEL, self.setting("Graphic Peak Meter", 0.0)), (DEFAULT_THUMB, !s.graphic)] { check(id, on); }
        p.choose(THUMB_AT, (s.thumb_at + 1) as usize);
        p.choose(PREAMP_AT, (s.preamp_at + 1) as usize);
        p.slide(SIZE, s.size - 100);
        for n in 0..6 { check(RAILS + n, s.rail == n as usize); }
        for n in 0..6 {
            check(SWITCHES + n, s.switch == n as usize + 1);
            if let Some(picture) = look.sample(skin::SWITCHES[n as usize]) { p.show_in(SWITCH_PICTURES + n, Shown::Picture(picture)); }
        }
        self.fill_thumbs(p);
    }

    /// The knobs in the chosen size and colour.
    fn fill_thumbs(&self, p: &Panel) {
        let (_gdi, look) = (picture::GdiPlus::start(), skin::look());
        let s = &look.skin;
        p.retip(SIZE, &format!("{} {}%", self.texts.get(1702), s.size));
        for n in 0..3 {
            let v = (s.tint[n as usize] * 100.0).round() as i32;
            p.slide(TINTS + n, v);
            p.retip(TINTS + n, &format!("{} {v}", self.texts.get(1731 + n)));
        }
        for n in 0..skin::THUMBS.len() {
            win::send(p.item(THUMBS + n as u16), BM_SETCHECK, (s.graphic && s.thumb == n) as usize, 0);
            if let Some(picture) = look.sample_thumb(n) { p.show_in(THUMB_PICTURES + n as u16, Shown::Picture(picture)); }
        }
    }

    /// Changes the look, stores it and shows it everywhere. `sliders` says that nothing else is different.
    fn change_look(&mut self, sliders: bool, change: impl FnOnce(&mut Skin)) {
        let mut s = skin::look().skin.clone();
        change(&mut s);
        if let Err(e) = self.store_look(&s) { return self.tell(&e.to_string()); }
        if !sliders {
            self.new_look();
            return self.fill_look();
        }
        skin::choose(Look::new(&self.state.settings, &self.state.store.dir));
        for h in (0..MAX_BANDS).map(|i| band(i, id::SLIDER)).chain([id::PREAMP_SLIDER]).filter_map(|i| self.item(i)) {
            // SAFETY: plain window call.
            unsafe { let _ = InvalidateRect(Some(h), None, true); }
        }
        if let Some(p) = self.panel(Kind::Look) { self.fill_thumbs(p); }
    }

    /// Settings go into the theme's file as long as a theme is installed that has one.
    fn store_look(&mut self, s: &Skin) -> std::io::Result<()> {
        let theme = skin::theme_folder(&self.state.store.dir).join("theme.ini");
        if theme.is_file() { return if self.state.allowed() { skin::save(&theme, s) } else { Ok(()) }; }
        for (key, value) in s.entries() { self.state.remember("Skin", &key, &value); }
        Ok(())
    }

    /// Peace's window for choosing a colour.
    pub(super) fn choose_color(&mut self, now: u32) -> Option<u32> {
        thread_local! { static OWN: RefCell<[COLORREF; 16]> = const { RefCell::new([COLORREF(0x00FF_FFFF); 16]) }; }
        if let Some(a) = &mut self.answers { return if a.is_empty() { None } else { skin::color(&a.remove(0)) }; }
        let owner = self.dialog_start();
        let chosen = OWN.with_borrow_mut(|own| {
            let mut c = CHOOSECOLORW { lStructSize: size_of::<CHOOSECOLORW>() as u32, hwndOwner: owner, rgbResult: skin::rgb(now), lpCustColors: own.as_mut_ptr(), Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR, ..Default::default() };
            // SAFETY: the structure and the colours outlive the call.
            unsafe { ChooseColorW(&mut c) }.as_bool().then_some(skin::rgb(COLORREF(c.rgbResult.0).0).0)
        });
        self.dialog_done();
        chosen
    }

    pub(super) fn look_event(&mut self, e: Event) {
        const CHOSEN: u16 = CBN_SELCHANGE as u16;
        if e.kind == Kind::Themes { return self.theme_event(e); }
        let Some(p) = self.panel(Kind::Look) else { return };
        let (chosen, checked) = (p.chosen(e.id), p.checked(e.id));
        let position = if e.code == SCROLL { p.position(e.id) } else { 0 };
        match (e.id, e.code) {
            (THEMES, 0) => self.open_themes(),
            (SCHEME, CHOSEN) => self.change_look(false, |s| {
                s.kind = chosen;
                if chosen > 0 { s.windows_buttons = false; }
                // Own colours begin with the ones that are there.
            }),
            (id, 0) if (COLORS..COLORS + 14).contains(&id) || (FIELDS..FIELDS + 14).contains(&id) => {
                let i = if id < FIELDS { id - COLORS } else { id - FIELDS } as usize;
                let now = skin::look().skin.colors[i];
                if let Some(c) = self.choose_color(now) { self.change_look(i >= TICKS, |s| s.colors[i] = c); }
                if i >= TICKS { self.fill_look(); }
            }
            (FOLLOW, 0) => self.change_look(false, |s| s.follow = checked),
            (WINDOWS_BUTTONS, 0) => self.change_look(false, |s| s.windows_buttons = checked),
            (OWN_BUTTONS, 0) => self.change_look(false, |s| s.own_buttons = checked),
            (OWN_LIST, 0) => self.change_look(false, |s| s.own_list = checked),
            (LEVEL, 0) => {
                self.state.remember(G, "Graphic Peak Meter", if checked { "1" } else { "0" });
                self.change_look(false, |_| ());
            }
            (DEFAULT_THUMB, 0) => self.change_look(false, |s| s.graphic = false),
            (id, 0) if (THUMBS..THUMBS + 21).contains(&id) || (THUMB_PICTURES..THUMB_PICTURES + 21).contains(&id) => {
                let n = if id < THUMB_PICTURES { id - THUMBS } else { id - THUMB_PICTURES } as usize;
                self.change_look(false, |s| (s.graphic, s.thumb) = (true, n));
            }
            (THUMB_AT, CHOSEN) => self.change_look(true, |s| s.thumb_at = chosen as i32 - 1),
            (PREAMP_AT, CHOSEN) => self.change_look(true, |s| s.preamp_at = chosen as i32 - 1),
            (SIZE, SCROLL) if skin::look().skin.size != position + 100 => self.change_look(true, |s| s.size = position + 100),
            (id, SCROLL) if (TINTS..TINTS + 3).contains(&id) => {
                let (i, v) = ((id - TINTS) as usize, position as f64 / 100.0);
                if skin::look().skin.tint[i] != v { self.change_look(true, |s| s.tint[i] = v); }
            }
            (id, 0) if (RAILS..RAILS + 6).contains(&id) => self.change_look(true, |s| s.rail = (id - RAILS) as usize),
            (TICKS_ON, 0) => self.change_look(true, |s| s.ticks = checked),
            (SUPPORT_ON, 0) => self.change_look(true, |s| s.support = checked),
            (id, 0) if (SWITCHES..SWITCHES + 6).contains(&id) => self.change_look(false, |s| s.switch = (id - SWITCHES) as usize + 1),
            (id, 0) if (SWITCH_PICTURES..SWITCH_PICTURES + 6).contains(&id) => self.change_look(false, |s| s.switch = (id - SWITCH_PICTURES) as usize + 1),
            (RESET, 0) => if self.ask(self.texts.get(1778).to_string().as_str()) {
                self.state.remember(G, "Graphic Peak Meter", "0");
                self.change_look(false, |s| *s = Skin::default());
            },
            (HELP, 0) => self.help("settingscolors.htm"),
            (SAVE_AS, 0) => self.save_theme(),
            (READ, 0) => self.read_theme(),
            _ => {}
        }
    }

    fn theme_folder_chosen(&mut self, title: u16) -> Option<PathBuf> {
        let start = self.state.settings.string(G, FOLDER);
        let folder = self.choose_folder(self.texts.get(title).to_string().as_str(), Path::new(&start))?;
        self.state.remember(G, FOLDER, &folder.display().to_string());
        Some(folder)
    }

    fn save_theme(&mut self) {
        let Some(folder) = self.theme_folder_chosen(1786) else { return };
        let look = skin::look();
        let file = folder.join("theme.ini");
        let saved = skin::save(&file, &look.skin).and_then(|_| {
            // The colours of messages on the screen belong to a theme as well.
            let mut ini = Ini::parse(&ini::decode(&std::fs::read(&file)?));
            for key in ["Own Colors", "Background Color", "Info Color", "Enabled Color", "Disabled Color"] {
                if let Some(v) = look.setting("OSD", key).or_else(|| self.state.settings.get("OSD", key)) { ini.set("OSD", key, v); }
            }
            std::fs::write(&file, ini::encode(&ini.text()))
        });
        let text = match saved { Ok(()) => self.texts.with(1787, "theme.ini").replace("$2", &folder.display().to_string()), Err(e) => e.to_string() };
        self.tell(&text);
    }

    fn read_theme(&mut self) {
        let Some(folder) = self.theme_folder_chosen(1796) else { return };
        match std::fs::read(folder.join("theme.ini")) {
            Ok(b) => {
                let new = Skin::read(&Ini::default(), Some(&Ini::parse(&ini::decode(&b))));
                self.change_look(false, |s| *s = new);
            }
            Err(_) => self.tell(&self.texts.with(1797, "theme.ini")),
        }
    }

    // ------------------------------------------------------------ themes

    pub fn open_themes(&mut self) {
        let title = self.texts.with(2200, SHORT);
        self.open_panel(Kind::Themes, &title, (1050, 700), |a, p| {
            const W: i32 = 1050;
            const H: i32 = 700;
            const X: i32 = 2 * M + 270;
            let t = |n| a.texts.get(n);
            p.label(0, M, 10, 0, t(2210));
            let names: Vec<&str> = skin::THEME_TEXTS.iter().map(|n| t(*n)).collect();
            win::send(p.list(THEME_LIST, (M, 25, 270, H - 110), &names, t(2211)), LB_SETCURSEL, 0, 0);
            p.check(ADD, M, H - 81, t(2215), t(2216), false);
            p.check(CLEAN, M, H - 61, &a.texts.with(2217, SHORT), &a.texts.with(2218, SHORT), false);
            p.label(0, X, 10, 0, t(2230));
            p.lines(README, (X, 25, PREVIEW_SIZE.0, 100), true, "");
            p.label(0, X, 135, 0, t(2231));
            p.field(PREVIEW, (X, 155, PREVIEW_SIZE.0, PREVIEW_SIZE.1), false, t(2233));
            // The buttons are as wide as their texts need.
            let w = |n: u16| p.width(t(n)).max(80) + 7;
            let y = H - 35;
            p.button(INSTALL, M, y, w(2225), t(2225), t(2226));
            p.button(REMOVE, X - 10, y, w(2220), t(2220), &a.texts.with(2221, SHORT));
            p.button(VIEW, (X + W - w(2232)) / 2, y, w(2232), t(2232), t(2233));
            p.button(THEME_HELP, W - 2 * M - w(2205) - w(2208), y, w(2208), t(2208), t(2209));
            p.button(2, W - M - w(2205), y, w(2205), t(2205), t(2206));
        });
        self.fill_theme();
    }

    fn theme_chosen(&self) -> Option<usize> {
        let i = win::send(self.panel(Kind::Themes)?.item(THEME_LIST), LB_GETCURSEL, 0, 0);
        usize::try_from(i).ok().filter(|i| *i < skin::THEMES.len())
    }

    fn fill_theme(&self) {
        let (Some(p), Some(i)) = (self.panel(Kind::Themes), self.theme_chosen()) else { return };
        let gone = || self.texts.own("$1 is missing. Please install Peace-rs again.", "Нет файла $1. Установите Peace-rs ещё раз.").replace("$1", data::FILE);
        let text = skin::preview(i, "readme.txt").map(|b| ini::decode(&b)).unwrap_or_else(gone);
        p.set(README, &text.lines().collect::<Vec<_>>().join("\r\n"));
        let fit = |(w, h): (i32, i32)| {
            let by = (PREVIEW_SIZE.0 as f64 / w as f64).min(PREVIEW_SIZE.1 as f64 / h as f64).min(1.0);
            ((w as f64 * by) as i32, (h as f64 * by) as i32)
        };
        let picture = skin::preview(i, "Theme Screenshot.png").and_then(|b| picture::scaled(&b, fit, [0.0; 3], false));
        p.show_in(PREVIEW, picture.map_or(Shown::Nothing, |b| Shown::Picture(Rc::new(b))));
    }

    fn theme_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Themes) else { return };
        let (add, clean) = (p.checked(ADD), p.checked(CLEAN));
        match (e.id, e.code as u32) {
            (THEME_LIST, LBN_SELCHANGE) => self.fill_theme(),
            (INSTALL, 0) | (THEME_LIST, LBN_DBLCLK) => {
                let Some(i) = self.theme_chosen() else { return };
                let mut question = self.texts.with(2227, self.texts.get(skin::THEME_TEXTS[i]));
                if !add { question += &format!("\n\n{}", self.texts.get(2229)); }
                if self.ask(&question) { self.new_theme(Some((i, add)), clean); }
            }
            (REMOVE, 0) => {
                let folder = skin::theme_folder(&self.state.store.dir);
                if !std::fs::read_dir(folder).is_ok_and(|mut d| d.next().is_some()) { return self.tell(self.texts.get(2224).to_string().as_str()); }
                let question = format!("{}\n\n{}", self.texts.with(2222, SHORT), self.texts.get(2223));
                if self.ask(&question) { self.new_theme(None, false); }
            }
            (VIEW, 0) | (PREVIEW, 0) => {
                let Some(b) = self.theme_chosen().and_then(|i| skin::preview(i, "Theme Screenshot.png")) else { return };
                let file = std::env::temp_dir().join("Peace-rs theme.png");
                if self.answers.is_none() && std::fs::write(&file, b).is_ok() {
                    // SAFETY: the name outlives the call.
                    unsafe { ShellExecuteW(Some(self.hwnd), None, &HSTRING::from(file.as_os_str()), None, None, SW_SHOWNORMAL); }
                }
            }
            (THEME_HELP, 0) => self.help("themesinstall.htm"),
            _ => {}
        }
    }

    /// Installs a theme, also in addition to the last one, or removes it.
    fn new_theme(&mut self, theme: Option<(usize, bool)>, clean: bool) {
        if !self.state.allowed() { return self.fill_message(); }
        let dir = self.state.store.dir.clone();
        let done = match theme { Some((i, add)) => skin::install(&dir, i, add), None => skin::remove(&dir) };
        if let Err(e) = done { return self.tell(&e.to_string()); }
        if clean {
            for (key, value) in Skin::default().entries() { self.state.remember("Skin", &key, &value); }
            self.state.remember(G, "Graphic Peak Meter", "0");
        }
        self.new_look();
        self.fill_look();
    }
}

//! Colours, sliders and buttons of the program: those of Windows, a scheme of Peace, own colours or a theme.
//!
//! Every window procedure asks `message` first. While Windows' own look is chosen that does nothing at all.
use crate::{data, picture::{self, Picture}, win};
use peace_core::ini::Ini;
use std::{cell::{Cell, RefCell}, collections::HashMap, path::{Path, PathBuf}, rc::Rc};
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE}, Gdi::*},
        UI::{Controls::*, Input::KeyboardAndMouse::{EnableWindow, GetFocus}, Shell::{DefSubclassProc, SetWindowSubclass}, WindowsAndMessaging::*},
    },
};

/// The themes that come with Peace, without the two whose graphics are meant for Peace only.
pub const THEMES: [&str; 26] = [
    "ThemeDark01", "ThemeDark02", "ThemeDark03", "ThemeDarkAlternatingSliders", "ThemeGreenEffectsPanel", "ThemeVaporWave", "ThemeMintBlue",
    "ThemeLightWeight", "ThemeWindows11Blues", "ThemeLightPastel", "ThemeClassic", "ThemeAlternatingSliders", "ThemeIcons01", "ThemeIcons02",
    "ThemeIconsClassic", "ThemeEffectsPanel01", "ThemeEffectsPanel02", "ThemePeakMeter01", "ThemePeakMeter02", "ThemePeakMeter03", "ThemePeakMeter04",
    "ThemePeakMeter05", "ThemePeakMeter06", "ThemePeakMeter07", "ThemePeakMeter08", "ThemePeakMeterBlackWhite",
];
/// The texts that name them.
pub const THEME_TEXTS: [u16; 26] = [
    2250, 2251, 2252, 2253, 2254, 2255, 2277, 2256, 2257, 2274, 2258, 2259, 2260, 2261, 2262, 2263, 2264, 2265, 2266, 2267, 2268, 2269, 2270, 2271, 2272, 2273,
];

macro_rules! sliders { ($($name:literal)*) => { [$(include_bytes!(concat!("../assets/sliders/slider", $name, ".png")) as &[u8]),*] }; }
pub static THUMBS: [&[u8]; 21] = sliders![
    "thumb3d1" "thumb3d2" "thumb3d3" "thumblg3" "thumblg1" "thumblg2" "thumbb6" "thumbm6" "thumbs6" "thumbb5" "thumbm5" "thumbs5"
    "thumblg4" "thumbo1" "thumbo2" "thumbc7" "thumboh7" "thumbov7" "thumbwhite1" "thumbwhite2" "thumbwhite3"
];
macro_rules! switches { ($($name:literal)*) => { [$(include_bytes!(concat!("../assets/sliders/onoffswitch", $name, ".png")) as &[u8]),*] }; }
/// The switches one can choose from, half on and half off.
pub static SWITCHES: [&[u8]; 6] = switches!["1" "2" "3" "4" "5" "6"];
static RAILS: [&[u8]; 5] = sliders!["backb" "backg" "backw" "backgb" "backr"];

pub const BACK: usize = 0;
pub const TEXT: usize = 1;
pub const BOX: usize = 2;
pub const INPUT: usize = 3;
pub const LINK: usize = 4;
pub const DISABLED: usize = 5;
pub const BUTTON: usize = 6;
pub const BUTTON_TEXT: usize = 7;
pub const HOVER: usize = 8;
pub const LIST: usize = 9;
pub const LIST_TEXT: usize = 10;
pub const TICKS: usize = 11;
pub const TICK_0: usize = 12;
pub const SUPPORT: usize = 13;
const KEYS: [&str; 14] = [
    "Background Color", "Text Color", "Box Color", "Input Color", "Link Text Color", "Disabled Text Color", "Button Background Color", "Button Text Color", "Button Hover Color",
    "List Color", "List Text Color", "Ticks Color", "Tick 0 Color", "Support Tick Color",
];
/// Background, text, boxes, their text, links, disabled text. The names are the texts from 1617 on.
const SCHEMES: [[u32; 6]; 11] = [
    [0x232536, 0xFFFFFF, 0xF0F0F0, 0x000040, 0x5B91FF, 0xA7A7A7], [0xFAFAFA, 0x000000, 0xF7F7F7, 0x000000, 0x0060A0, 0x808080], [0xEAE7E3, 0x000000, 0xFCFAF7, 0x000000, 0x005EBA, 0x808080],
    [0x200F66, 0xFFFFFF, 0xF4F4F4, 0x140F31, 0x80B0FF, 0x808080], [0x202020, 0xFFFFFF, 0xFFFFFF, 0x000000, 0x489AFF, 0x808080], [0x202020, 0xFFFFFF, 0x323232, 0xFFFFFF, 0x489AFF, 0x808080],
    [0xFFFAF0, 0x300000, 0xFFEAD5, 0x300000, 0x840240, 0xC09090], [0x262F0D, 0xF8FFE8, 0xF1FFCC, 0x101C00, 0x489AFF, 0x809080], [0x910000, 0xFFFFDD, 0xF0F000, 0x480000, 0xEDE1FF, 0xC0C080],
    [0x202020, 0x70EC00, 0x383838, 0xC9FE10, 0x3EFF9E, 0x387001], [0x005182, 0xFFFFFF, 0x004A77, 0xFFFFFF, 0x05D9FE, 0x1A8CFF],
];

/// All colours are 0xRRGGBB, as Peace stores them.
#[derive(Clone, PartialEq, Debug)]
pub struct Skin {
    /// 0 is Windows, 1 the own colours, 2 and above the schemes.
    pub kind: usize,
    /// With the colours of Windows: dark ones as long as Windows is dark.
    pub follow: bool,
    /// That is the case now.
    pub night: bool,
    pub windows_buttons: bool,
    pub own_buttons: bool,
    pub own_list: bool,
    pub colors: [u32; 14],
    /// Drawn sliders instead of those of Windows.
    pub graphic: bool,
    pub thumb: usize,
    /// Left, middle or right, and for the lying slider top, middle or bottom: -1, 0, 1.
    pub thumb_at: i32,
    pub preamp_at: i32,
    pub rail: usize,
    pub ticks: bool,
    pub support: bool,
    /// Percent.
    pub size: i32,
    pub tint: [f64; 3],
    pub switch: usize,
}

/// A colour as Peace writes it: decimal, or hexadecimal with 0x.
pub fn color(text: &str) -> Option<u32> {
    let t = text.trim();
    let v = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) { u32::from_str_radix(hex, 16).ok()? } else { t.parse().ok()? };
    (v <= 0xFF_FFFF).then_some(v)
}

fn brighter(c: u32, by: i32) -> u32 { [16, 8, 0].iter().fold(0, |all, s| all | (((c >> s & 0xFF) as i32 + by).clamp(0, 255) as u32) << s) }
pub fn rgb(c: u32) -> COLORREF { COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF) }
/// The scheme that takes the place of Windows' colours when Windows is dark.
const NIGHT: usize = 5;

/// Whether Windows wants programs to be dark. With its high contrast the colours stay those of Windows.
#[cfg(not(test))]
fn windows_dark() -> bool {
    use windows::Win32::{System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD}, UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW}};
    let (mut light, mut size) = (1u32, 4u32);
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: both buffers have the stated sizes. Without an answer Windows is light.
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut u32 as _), Some(&mut size));
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some(&mut contrast as *mut _ as _), Default::default());
    }
    light == 0 && !contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

#[cfg(test)]
thread_local! { pub static DARK: Cell<bool> = const { Cell::new(false) }; }
#[cfg(test)]
fn windows_dark() -> bool { DARK.get() }

fn dark(c: u32) -> bool { (c >> 16 & 0xFF) * 3 + (c >> 8 & 0xFF) * 6 + (c & 0xFF) < 1280 }

impl Default for Skin {
    fn default() -> Self { Skin::read(&Ini::default(), None) }
}

impl Skin {
    /// A theme's file goes before the settings of the program.
    pub fn read(settings: &Ini, theme: Option<&Ini>) -> Self {
        const S: &str = "Skin";
        let get = |key: &str| theme.and_then(|t| t.get(S, key)).or_else(|| settings.get(S, key));
        let number = |key: &str, default: f64| get(key).map_or(default, peace_core::num::parse);
        let own_kind = theme.and_then(|t| t.get(S, "Skin"));
        let kind = own_kind.or_else(|| settings.get(S, "Skin")).map_or(0.0, peace_core::num::parse).clamp(0.0, SCHEMES.len() as f64 + 1.0) as usize;
        // A theme with colours of its own knows better.
        let follow = settings.number(S, "Follow Windows", 1.0) == 1.0;
        let night = kind == 0 && follow && own_kind.is_none() && windows_dark();
        let windows_buttons = match (kind, theme.filter(|_| own_kind.is_some())) {
            (0, _) => !night,
            (1, Some(t)) => t.number(S, "Buttons", 1.0) == 1.0,
            (_, Some(_)) => false,
            _ => settings.number(S, "Buttons", 0.0) == 1.0,
        };
        let on = |key: &str, default: f64| number(key, default) == 1.0;
        let scheme = SCHEMES[if night { NIGHT } else { kind.saturating_sub(2) }];
        let stored = |i: usize, default: u32| if kind == 1 { get(KEYS[i]).and_then(color).unwrap_or(default) } else { default };
        let mut colors = [0; 14];
        for i in 0..6 { colors[i] = stored(i, scheme[i]); }
        let (own_buttons, own_list) = (kind == 1 && on("Buttons Colors", 0.0), kind == 1 && on("List Colors", 0.0));
        let mut buttons = [brighter(colors[BACK], 30), colors[TEXT], brighter(colors[BACK], 20)];
        // On white there is nothing brighter.
        if buttons[0] == 0xFF_FFFF { (buttons[0], buttons[2]) = (brighter(colors[BACK], -10), brighter(colors[BACK], -20)); }
        for i in 0..3 { colors[BUTTON + i] = if own_buttons { stored(BUTTON + i, buttons[i]) } else { buttons[i] }; }
        for (i, default) in [(LIST, colors[BOX]), (LIST_TEXT, colors[INPUT])] { colors[i] = if own_list { stored(i, default) } else { default }; }
        for (i, default) in [(TICKS, 0xA0A0A0), (TICK_0, 0x606060), (SUPPORT, 0x800000)] { colors[i] = get(KEYS[i]).and_then(color).unwrap_or(default); }
        let place = |key| number(key, 0.0).clamp(-1.0, 1.0) as i32;
        Skin {
            kind, follow, night, windows_buttons, own_buttons, own_list, colors, graphic: on("Graphic Sliders", 0.0), thumb: (number("Slider Thumb", 0.0) as usize).min(THUMBS.len() - 1),
            thumb_at: place("Slider Thumb Position"), preamp_at: place("Pre Amp Slider Thumb Position"), rail: number("Slider Background", 2.0).clamp(0.0, 5.0) as usize,
            ticks: on("Slider Tick", 1.0), support: on("Slider Support Tick", 0.0), size: number("Thumb Size", 100.0).clamp(50.0, 150.0) as i32,
            tint: ["Red", "Green", "Blue"].map(|c| number(&format!("Thumb Color {c}"), 0.0).clamp(-1.0, 1.0)), switch: number("On Off Switch", 1.0).clamp(1.0, 6.0) as usize,
        }
    }

    /// All settings, with the names Peace gives them.
    pub fn entries(&self) -> Vec<(String, String)> {
        let bit = |b: bool| if b { "1".to_string() } else { "0".into() };
        let mut all: Vec<(String, String)> = vec![("Skin".into(), self.kind.to_string())];
        if self.kind == 1 { all.extend((0..11).map(|i| (KEYS[i].to_string(), self.colors[i].to_string()))); }
        let more = [
            ("Follow Windows", bit(self.follow)), ("Buttons", bit(self.kind > 0 && self.windows_buttons)), ("Buttons Colors", bit(self.own_buttons)), ("List Colors", bit(self.own_list)), ("Graphic Sliders", bit(self.graphic)),
            ("Slider Thumb", self.thumb.to_string()), ("Slider Thumb Position", self.thumb_at.to_string()), ("Pre Amp Slider Thumb Position", self.preamp_at.to_string()),
            ("Slider Background", self.rail.to_string()), ("Slider Tick", bit(self.ticks)), ("Slider Support Tick", bit(self.support)), ("Thumb Size", self.size.to_string()),
            ("Thumb Color Red", peace_core::num::text(self.tint[0])), ("Thumb Color Green", peace_core::num::text(self.tint[1])), ("Thumb Color Blue", peace_core::num::text(self.tint[2])),
            ("On Off Switch", self.switch.to_string()),
        ];
        all.extend(more.into_iter().map(|(k, v)| (k.to_string(), v)));
        all.extend((TICKS..=SUPPORT).map(|i| (KEYS[i].to_string(), self.colors[i].to_string())));
        all
    }
}

/// Where a theme is installed.
pub fn theme_folder(dir: &Path) -> PathBuf { dir.join("Theme") }

/// The skin with everything that is needed to paint it.
pub struct Look {
    pub skin: Skin,
    theme: PathBuf,
    /// Background and thumb of single sliders, from the theme.
    sliders: Vec<(Option<u32>, Option<u32>)>,
    file: Option<Ini>,
    /// Colours of the graph that belong to the theme.
    graph: RefCell<Option<Ini>>,
    /// The level bar is drawn from pictures.
    pub level: bool,
    brushes: RefCell<HashMap<u32, HBRUSH>>,
    pictures: RefCell<HashMap<String, Option<Rc<Picture>>>>,
    own_thumb: bool,
}

thread_local! {
    static LOOK: RefCell<Rc<Look>> = RefCell::new(Rc::new(Look::new(&Ini::default(), Path::new(""))));

    /// The colours the configuration in use gives single sliders.
    static OWN: RefCell<Vec<(usize, u8, u32)>> = const { RefCell::new(Vec::new()) };
}

pub fn look() -> Rc<Look> { LOOK.with_borrow(Rc::clone) }
pub fn choose(look: Look) { LOOK.with_borrow_mut(|l| *l = Rc::new(look)); }

/// Takes the colours of sliders from the properties in a configuration. True when they are others now.
pub fn slider_colors(properties: &[(String, String)]) -> bool {
    let new: Vec<_> = properties.iter().filter_map(|(k, v)| {
        let (number, property) = k.strip_prefix("Slider")?.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, property.parse().ok().filter(|p| matches!(p, 3 | 4))?, color(v)?))
    }).collect();
    OWN.with_borrow_mut(|own| { let changed = *own != new; *own = new; changed })
}

/// The file of a theme with the colours of the graph.
const GRAPH: &str = "graphtheme.ini";

impl Look {
    pub fn new(settings: &Ini, dir: &Path) -> Self {
        let theme = if dir.as_os_str().is_empty() { PathBuf::new() } else { theme_folder(dir) };
        let read = |name: &str| std::fs::read(theme.join(name)).ok().filter(|_| !theme.as_os_str().is_empty()).map(|b| Ini::parse(&peace_core::ini::decode(&b)));
        let file = read("theme.ini");
        let graph = RefCell::new(read(GRAPH));
        let has = |name: &str| !theme.as_os_str().is_empty() && theme.join(name).is_file();
        let part = |i: usize, n: u8| file.as_ref().and_then(|f| f.get("Sliders", &format!("Slider{} {n}", i + 1))).and_then(color);
        Look {
            skin: Skin::read(settings, file.as_ref()), sliders: (0..peace_core::model::MAX_BANDS).map(|i| (part(i, 3), part(i, 4))).collect(),
            level: settings.number("General", "Graphic Peak Meter", 0.0) == 1.0 || has("peakmeterfront.png"), own_thumb: has("sliderthumb.png"),
            file, graph, theme, brushes: RefCell::default(), pictures: RefCell::default(),
        }
    }

    /// The colour of a link in the main window.
    pub fn link(&self) -> COLORREF { rgb(if self.colored() { self.skin.colors[LINK] } else { 0x00_60A0 }) }
    /// Whether anything is different from plain Windows.
    pub fn colored(&self) -> bool { self.skin.kind > 0 || self.skin.night }
    /// Windows became dark or light, and this look doesn't show it yet.
    pub fn outdated(&self) -> bool { self.skin.kind == 0 && self.skin.follow && self.setting("Skin", "Skin").is_none() && self.skin.night != windows_dark() }
    /// Background and knob of a slider: the configuration goes before the theme.
    fn slider(&self, i: usize) -> (Option<u32>, Option<u32>) {
        let own = |property: u8| OWN.with_borrow(|o| o.iter().find(|c| (c.0, c.1) == (i, property)).map(|c| c.2));
        let theme = self.sliders.get(i).copied().unwrap_or_default();
        (own(3).or(theme.0), own(4).or(theme.1))
    }
    pub fn draws_sliders(&self) -> bool { self.skin.graphic || self.own_thumb }
    pub fn has_theme(&self) -> bool { self.file.is_some() }
    /// A setting of the installed theme.
    pub fn setting(&self, section: &str, key: &str) -> Option<&str> { self.file.as_ref()?.get(section, key) }

    /// A colour of the graph, if the theme has a file for them.
    pub fn graph_setting(&self, section: &str, key: &str) -> Option<String> { self.graph.borrow().as_ref()?.get(section, key).map(String::from) }
    pub fn has_graph(&self) -> bool { self.graph.borrow().is_some() }
    /// Changes one in the theme's file.
    pub fn set_graph(&self, section: &str, key: &str, value: &str) -> std::io::Result<()> {
        let mut graph = self.graph.borrow_mut();
        let Some(ini) = graph.as_mut() else { return Ok(()) };
        ini.set(section, key, value);
        std::fs::write(self.theme.join(GRAPH), peace_core::ini::encode(&ini.text()))
    }

    /// A picture or icon of the installed theme.
    pub fn theme_file(&self, name: &str) -> Option<Vec<u8>> {
        if self.theme.as_os_str().is_empty() { return None; }
        std::fs::read(self.theme.join(name)).ok()
    }

    pub fn color(&self, i: usize) -> COLORREF { rgb(self.skin.colors[i]) }
    /// The background of windows.
    pub fn back(&self) -> HBRUSH {
        // SAFETY: plain call.
        if self.colored() { self.brush(self.skin.colors[BACK]) } else { unsafe { GetSysColorBrush(COLOR_BTNFACE) } }
    }
    /// As 0xRRGGBB.
    pub fn back_color(&self) -> u32 {
        // SAFETY: plain call. `rgb` turns the order of the colours around, in both directions.
        if self.colored() { self.skin.colors[BACK] } else { rgb(unsafe { GetSysColor(COLOR_BTNFACE) }).0 }
    }
    pub fn brush(&self, c: u32) -> HBRUSH {
        // SAFETY: freed in `drop`.
        *self.brushes.borrow_mut().entry(c).or_insert_with(|| unsafe { CreateSolidBrush(rgb(c)) })
    }

    /// Everything is dark, boxes too: background, lines and boxes for parts that Windows would paint nearly white.
    pub fn all_dark(&self) -> Option<[u32; 3]> {
        let (back, box_) = (self.skin.colors[BACK], self.skin.colors[BOX]);
        (self.colored() && dark(back) && dark(box_)).then(|| [back, brighter(back, 64), box_])
    }

    /// The colour black pictures need to be seen, if black would not do.
    pub fn ink(&self, on_button: bool) -> Option<u32> {
        if !self.colored() || on_button && self.skin.windows_buttons { return None; }
        Some(self.skin.colors[if on_button { BUTTON_TEXT } else { TEXT }]).filter(|c| *c != 0)
    }

    fn picture(&self, name: String, make: impl FnOnce() -> Option<Picture>) -> Option<Rc<Picture>> {
        if let Some(p) = self.pictures.borrow().get(&name) { return p.clone(); }
        let p = make().map(Rc::new);
        self.pictures.borrow_mut().insert(name, p.clone());
        p
    }

    /// The knob of a slider. `tint` is what each colour gets added, from -1 to 1.
    fn thumb(&self, upright: bool, tint: [f64; 3]) -> Option<Rc<Picture>> {
        self.picture(format!("thumb {upright} {tint:?}"), || {
            let own = (!upright).then(|| self.theme_file("preampsliderthumb.png")).flatten().filter(|_| self.own_thumb);
            let turned = !upright && own.is_none();
            let theme = own.or_else(|| self.own_thumb.then(|| self.theme_file("sliderthumb.png")).flatten());
            picture::scaled(theme.as_deref().unwrap_or(THUMBS[self.skin.thumb]), |(w, h)| (w * self.skin.size / 100, h * self.skin.size / 100), tint, turned)
        })
    }

    /// A knob to choose from, in the chosen size and colour.
    pub fn sample_thumb(&self, n: usize) -> Option<Rc<Picture>> {
        let (s, t) = (self.skin.size, self.skin.tint);
        self.picture(format!("sample {n} {s} {t:?}"), || picture::scaled(THUMBS[n], |(w, h)| (w * s / 100, h * s / 100), t, false))
    }
    pub fn sample(&self, data: &'static [u8]) -> Option<Rc<Picture>> {
        self.picture(format!("sample {:p}", data.as_ptr()), || picture::scaled(data, |s| s, [0.0; 3], false))
    }

    fn rail(&self, upright: bool, length: i32) -> Option<Rc<Picture>> {
        if self.skin.rail == 0 { return None; }
        self.picture(format!("rail {upright} {length}"), || {
            let theme = self.theme_file("sliderback.png");
            picture::scaled(theme.as_deref().unwrap_or(RAILS[self.skin.rail - 1]), |(w, _)| (w, length), [0.0; 3], !upright)
        })
    }

    /// Both states of a level bar: empty and full.
    pub fn level_pictures(&self, size: (i32, i32)) -> Option<[Rc<Picture>; 2]> {
        if !self.level { return None; }
        let part = |name: &str, own: &'static [u8]| self.picture(format!("{name} {size:?}"), || {
            picture::scaled(self.theme_file(name).as_deref().unwrap_or(own), |_| size, [0.0; 3], false)
        });
        Some([part("peakmeterback.png", include_bytes!("../assets/images/peakmeterback.png"))?, part("peakmeterfront.png", include_bytes!("../assets/images/peakmeterfront.png"))?])
    }

    /// Colours and themes a control needs once.
    pub fn dress(&self, h: HWND) {
        let class = class(h);
        if class == "Static" {
            if painted(h) { return; }
            // SAFETY: the procedure only draws, and only as long as everything is dark.
            if self.all_dark().is_some() && win::style(h) & 0x1F == ETCHED { unsafe { let _ = SetWindowSubclass(h, Some(frame), 1, 0); } }
            // SAFETY: as in `enable`.
            let grey = win::style(h) & WS_DISABLED.0 != 0 || unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, 0) } == GREY;
            if grey { win::enable(h, true); win::enable(h, false); }
            return;
        }
        if class == "SysListView32" {
            // SAFETY: plain calls without pointers.
            let (back, text) = if self.colored() { (self.color(LIST).0, self.color(LIST_TEXT).0) } else { unsafe { (GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_WINDOWTEXT)) } };
            for (message, color) in [(LVM_SETBKCOLOR, back), (LVM_SETTEXTBKCOLOR, back), (LVM_SETTEXTCOLOR, text)] { win::send(h, message, 0, color as isize); }
            let night = self.colored() && dark(self.skin.colors[LIST]);
            let head = HWND(win::send(h, LVM_GETHEADER, 0, 0) as _);
            // SAFETY: plain calls for an own control.
            unsafe {
                for h in [h, head] { allow_dark(h, night); }
                if night { let _ = SetWindowSubclass(h, Some(headings), 1, 0); }
                let _ = SetWindowTheme(h, if night { w!("DarkMode_Explorer") } else { PCWSTR::null() }, PCWSTR::null());
                let _ = SetWindowTheme(head, if night { w!("DarkMode_ItemsView") } else { PCWSTR::null() }, PCWSTR::null());
            }
            return;
        }
        let kind = win::style(h) & 0xF;
        let night = self.colored() && dark(self.skin.colors[BOX]);
        let theme: Option<(PCWSTR, PCWSTR)> = match class.as_str() {
            "ComboBox" if night => Some((w!("DarkMode_CFD"), PCWSTR::null())),
            // Only this one has dark scroll bars.
            "Edit" if night && win::style(h) & ES_MULTILINE as u32 != 0 => Some((w!("DarkMode_Explorer"), PCWSTR::null())),
            "Edit" if night => Some((w!("DarkMode_CFD"), PCWSTR::null())),
            "ComboBox" if self.colored() => Some((w!(" "), w!(" "))),
            "ListBox" if self.colored() && dark(self.skin.colors[LIST]) => {
                // SAFETY: the procedure only draws, and only as long as the list is dark.
                unsafe { let _ = SetWindowSubclass(h, Some(lines), 2, 1); }
                Some((w!("DarkMode_Explorer"), PCWSTR::null()))
            }
            "msctls_updown32" => Some((if night { w!("DarkMode_Explorer") } else { PCWSTR::null() }, PCWSTR::null())),
            // Windows' own group box writes in black on everything.
            "Button" if kind == BS_GROUPBOX as u32 && self.colored() => Some((w!(" "), w!(" "))),
            "ComboBox" | "Edit" | "ListBox" => Some((PCWSTR::null(), PCWSTR::null())),
            "Button" if kind == BS_GROUPBOX as u32 => Some((PCWSTR::null(), PCWSTR::null())),
            _ => None,
        };
        // SAFETY: plain calls for an own control.
        unsafe {
            allow_dark(h, night);
            if let Some((app, id)) = theme { let _ = SetWindowTheme(h, app, id); }
        }
    }

    /// The title bar, on Windows 11.
    pub fn dress_window(&self, h: HWND) {
        const DEFAULT: u32 = 0xFFFF_FFFF;
        let (back, text) = if self.colored() { (self.color(BACK).0, self.color(TEXT).0) } else { (DEFAULT, DEFAULT) };
        let night = BOOL::from(self.colored() && dark(self.skin.colors[BACK]));
        // SAFETY: the values outlive the calls; older systems refuse them.
        unsafe {
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &night as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &back as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_TEXT_COLOR, &text as *const _ as _, 4);
        }
    }

    /// After another choice of colours.
    pub fn dress_all(&self, h: HWND) {
        self.dress_window(h);
        for c in win::children(h) { self.dress(c); }
        // SAFETY: plain window call.
        unsafe { let _ = RedrawWindow(Some(h), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN); }
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: created in `brush`.
        for b in self.brushes.borrow().values() { unsafe { let _ = DeleteObject((*b).into()); } }
    }
}

/// Windows writes the headings of a table in black, even on dark ones. They ask the table about it.
unsafe extern "system" fn headings(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_NOTIFY && (*(l.0 as *const NMHDR)).code == NM_CUSTOMDRAW {
        let (d, look) = (&*(l.0 as *const NMCUSTOMDRAW), look());
        if look.colored() && dark(look.skin.colors[LIST]) {
            if d.dwDrawStage == CDDS_PREPAINT { return LRESULT(CDRF_NOTIFYITEMDRAW as isize); }
            SetTextColor(d.hdc, look.color(LIST_TEXT));
            return LRESULT(CDRF_DODEFAULT as isize);
        }
    }
    DefSubclassProc(h, msg, w, l)
}

/// Windows paints the chosen lines of a dark list white, with white letters. They are painted again, in the colours of Windows.
/// `on` is 0 while the list is filled and shall not be seen.
unsafe extern "system" fn lines(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, on: usize) -> LRESULT {
    let result = DefSubclassProc(h, msg, w, l);
    let drawn = match msg {
        WM_SETREDRAW => { let _ = SetWindowSubclass(h, Some(lines), 2, w.0); w.0 != 0 }
        WM_PAINT | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_KEYDOWN | WM_CHAR | WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_TIMER | WM_VSCROLL | WM_MOUSEWHEEL | LB_SETCURSEL | LB_SETSEL
            | LB_SELECTSTRING | LB_SELITEMRANGE | LB_SELITEMRANGEEX | LB_SETTOPINDEX | LB_SETCARETINDEX | LB_INSERTSTRING | LB_DELETESTRING => on != 0,
        // Dragging over the lines.
        WM_MOUSEMOVE => on != 0 && w.0 & 1 != 0,
        _ => false,
    };
    let look = look();
    if !drawn || !look.colored() || !dark(look.skin.colors[LIST]) || win::style(h) & WS_VISIBLE.0 == 0 { return result; }
    let (inner, count) = (win::client(h), win::send(h, LB_GETCOUNT, 0, 0));
    let off = win::style(h) & WS_DISABLED.0 != 0;
    let (back, text) = if off { (look.brush(brighter(look.skin.colors[LIST], 30)), look.color(DISABLED)) } else { (GetSysColorBrush(COLOR_HIGHLIGHT), COLORREF(GetSysColor(COLOR_HIGHLIGHTTEXT))) };
    let dc = GetDC(Some(h));
    let font = SelectObject(dc, HGDIOBJ(win::send(h, WM_GETFONT, 0, 0) as _));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, text);
    for i in win::send(h, LB_GETTOPINDEX, 0, 0)..count {
        let mut r = RECT::default();
        if win::send(h, LB_GETITEMRECT, i as usize, &mut r as *mut _ as isize) < 0 || r.top >= inner.bottom { break; }
        if win::send(h, LB_GETSEL, i as usize, 0) <= 0 { continue; }
        FillRect(dc, &r, back);
        let mut line = vec![0u16; win::send(h, LB_GETTEXTLEN, i as usize, 0).max(0) as usize + 1];
        let n = win::send(h, LB_GETTEXT, i as usize, line.as_mut_ptr() as isize).max(0) as usize;
        let _ = TextOutW(dc, r.left + 2, r.top, &line[..n]);
    }
    SelectObject(dc, font);
    ReleaseDC(Some(h), dc);
    result
}

/// The style of a label that is only a frame.
const ETCHED: u32 = 0x12;

/// Etched frames have a white edge. Only the edge is painted: other controls are inside.
unsafe extern "system" fn frame(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let look = look();
    let Some([_, line, _]) = look.all_dark().filter(|_| msg == WM_PAINT) else { return DefSubclassProc(h, msg, w, l) };
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    FrameRect(dc, &win::client(h), look.brush(line));
    let _ = EndPaint(h, &ps);
    LRESULT(0)
}

/// A new control or window. Windows' own look needs nothing.
pub fn dress_new(h: HWND) {
    let look = look();
    if look.colored() { look.dress(h); }
}
pub fn dress_new_window(h: HWND) {
    let look = look();
    if look.colored() { look.dress_window(h); }
}

pub fn class(h: HWND) -> String {
    let mut name = [0u16; 32];
    // SAFETY: the buffer knows its length.
    let n = unsafe { GetClassNameW(h, &mut name) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}

/// Dark scroll bars and lists exist since Windows 10, but only without a name.
unsafe fn allow_dark(h: HWND, on: bool) {
    use windows::{core::PCSTR, Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW}};
    thread_local! { static ALLOW: Option<(usize, usize)> = {
        // SAFETY: the numbers are those of Windows 10 1903 and later; `dark_modes` checks that.
        unsafe { LoadLibraryW(w!("uxtheme.dll")).ok().filter(|_| dark_modes()).and_then(|m| Some((GetProcAddress(m, PCSTR(133 as _))? as usize, GetProcAddress(m, PCSTR(135 as _))? as usize))) }
    }; }
    thread_local! { static ASKED: Cell<bool> = const { Cell::new(false) }; }
    let Some((window, app)) = ALLOW.with(|a| *a) else { return };
    if !on && !ASKED.get() { return; }
    if !ASKED.replace(true) { std::mem::transmute::<usize, unsafe extern "system" fn(i32) -> i32>(app)(1); }
    std::mem::transmute::<usize, unsafe extern "system" fn(HWND, bool) -> bool>(window)(h, on);
}

/// Windows 10 build 18362 or later.
fn dark_modes() -> bool { win::windows_build().0 >= 18362 }

/// The sliders of the main window, before `message`: `band` says which one it is, and `drawn` whether pictures may replace it.
///
/// # Safety
/// Only for window procedures, with their own parameters.
pub unsafe fn slider_message(msg: u32, l: LPARAM, which: impl FnOnce(HWND) -> Option<(Option<usize>, bool)>) -> Option<LRESULT> {
    match msg {
        WM_NOTIFY if (*(l.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
            let look = look();
            if !look.draws_sliders() { return None; }
            let d = &*(l.0 as *const NMCUSTOMDRAW);
            let h = d.hdr.hwndFrom;
            if d.dwDrawStage != CDDS_PREPAINT || class(h) != "msctls_trackbar32" { return None; }
            let (band, true) = which(h)? else { return None };
            Some(LRESULT(slider(&look, d, band)))
        }
        WM_CTLCOLORSTATIC => {
            let h = HWND(l.0 as _);
            if class(h) != "msctls_trackbar32" { return None; }
            let look = look();
            let back = look.slider(which(h)?.0?).0?;
            Some(LRESULT(look.brush(back).0 as isize))
        }
        _ => None,
    }
}

/// Fields of `Panel` store what they show where labels have their mark.
fn painted(h: HWND) -> bool { win::style(h) & 0x1F == crate::panel::SS_OWNERDRAW }

/// Marks a label as disabled. Windows draws those with a shadow made for its own grey.
const GREY: isize = 0x6772_6579;

/// Labels keep taking part and only change their colour, everything else is disabled as usual.
pub fn enable(h: HWND, on: bool) -> bool {
    if !look().colored() || class(h) != "Static" || painted(h) { return false; }
    // SAFETY: labels of this program store nothing else there.
    unsafe {
        let _ = EnableWindow(h, true);
        if SetWindowLongPtrW(h, GWLP_USERDATA, if on { 0 } else { GREY }) != if on { 0 } else { GREY } { let _ = InvalidateRect(Some(h), None, true); }
    }
    true
}

/// Answers what the colours need, for every window with controls. The numbers in `links` look like links,
/// and `flat` tells which picture buttons have no face.
///
/// # Safety
/// Only for window procedures, with their own parameters.
pub unsafe fn message(h: HWND, msg: u32, w: WPARAM, l: LPARAM, links: std::ops::Range<u16>, flat: fn(u16) -> bool) -> Option<LRESULT> {
    let look = look();
    if !look.colored() { return None; }
    let paint = |text: usize, back: usize| {
        let dc = HDC(w.0 as _);
        SetTextColor(dc, look.color(text));
        SetBkColor(dc, look.color(back));
        Some(LRESULT(look.brush(look.skin.colors[back]).0 as isize))
    };
    let control = HWND(l.0 as _);
    match msg {
        WM_ERASEBKGND => {
            FillRect(HDC(w.0 as _), &win::client(h), look.back());
            Some(LRESULT(1))
        }
        WM_CTLCOLORDLG => paint(TEXT, BACK),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => match class(control).as_str() {
            // A field that is only read asks like a label.
            "Edit" => paint(if win::style(control) & WS_DISABLED.0 != 0 { DISABLED } else { INPUT }, BOX),
            _ if links.contains(&(GetDlgCtrlID(control) as u16)) => paint(LINK, BACK),
            _ => paint(if GetWindowLongPtrW(control, GWLP_USERDATA) == GREY { DISABLED } else { TEXT }, BACK),
        },
        WM_CTLCOLOREDIT => paint(INPUT, BOX),
        WM_CTLCOLORLISTBOX => if class(control) == "ListBox" { paint(LIST_TEXT, LIST) } else { paint(INPUT, BOX) },
        WM_NOTIFY if (*(l.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
            let d = &*(l.0 as *const NMCUSTOMDRAW);
            // The rail of a slider is nearly white.
            if let Some([_, line, _]) = look.all_dark().filter(|_| class(d.hdr.hwndFrom) == "msctls_trackbar32") {
                if d.dwDrawStage == CDDS_PREPAINT { return Some(LRESULT(CDRF_NOTIFYITEMDRAW as isize)); }
                if d.dwDrawStage != CDDS_ITEMPREPAINT || d.dwItemSpec != TBCD_CHANNEL as usize { return None; }
                FillRect(d.hdc, &d.rc, look.brush(line));
                return Some(LRESULT(CDRF_SKIPDEFAULT as isize));
            }
            if class(d.hdr.hwndFrom) != "Button" || d.dwDrawStage != CDDS_PREPAINT { return None; }
            button(&look, d, flat(GetDlgCtrlID(d.hdr.hwndFrom) as u16)).map(|r| LRESULT(r as isize))
        }
        _ => None,
    }
}

/// Buttons in the chosen colours, and switches with a text that is not black.
unsafe fn button(look: &Look, d: &NMCUSTOMDRAW, flat: bool) -> Option<u32> {
    let (h, dc) = (d.hdr.hwndFrom, d.hdc);
    let kind = win::style(h) & 0xF;
    let state = |s: NMCUSTOMDRAW_DRAW_STATE_FLAGS| d.uItemState.0 & s.0 != 0;
    let (disabled, hot, pressed) = (win::style(h) & WS_DISABLED.0 != 0, state(CDIS_HOT), state(CDIS_SELECTED));
    let mut r = win::client(h);
    let size = (r.right, r.bottom);
    let text = win::text(h);
    let font = SelectObject(dc, HGDIOBJ(win::send(h, WM_GETFONT, 0, 0) as _));
    SetBkMode(dc, TRANSPARENT);
    let mut letters: Vec<u16> = text.encode_utf16().collect();
    // Long texts of some buttons have two lines.
    let lines = if win::style(h) & BS_MULTILINE as u32 != 0 { DT_WORDBREAK } else { DT_SINGLELINE | DT_VCENTER };
    let mut write = |mut r: RECT, format: DRAW_TEXT_FORMAT| {
        // Windows reads from an empty text all the same.
        if letters.is_empty() { return; }
        let format = format | lines | DT_HIDEPREFIX;
        if lines == DT_WORDBREAK {
            let mut need = r;
            DrawTextW(dc, &mut letters, &mut need, format | DT_CALCRECT);
            r.top += ((r.bottom - need.bottom) / 2).max(0);
        }
        DrawTextW(dc, &mut letters, &mut r, format);
    };
    let done = match kind as i32 {
        BS_PUSHBUTTON | BS_DEFPUSHBUTTON if flat && !look.skin.windows_buttons => {
            FillRect(dc, &r, look.back());
            let picture = win::send(h, BM_GETIMAGE, IMAGE_BITMAP.0 as usize, 0);
            picture::show(dc, HBITMAP(picture as _), size, if disabled || pressed { 90 } else if hot { 160 } else { 255 });
            if state(CDIS_FOCUS) && state(CDIS_SHOWKEYBOARDCUES) { let _ = DrawFocusRect(dc, &r); }
            true
        }
        BS_PUSHBUTTON | BS_DEFPUSHBUTTON if !look.skin.windows_buttons => {
            FillRect(dc, &r, look.back());
            let face = if pressed { brighter(look.skin.colors[HOVER], -15) } else { look.skin.colors[if hot { HOVER } else { BUTTON }] };
            let edge = CreatePen(PS_SOLID, 1, rgb(brighter(face, if dark(face) { 35 } else { -35 })));
            let old = (SelectObject(dc, edge.into()), SelectObject(dc, look.brush(face).into()));
            let _ = RoundRect(dc, 0, 0, r.right, r.bottom, 6, 6);
            SelectObject(dc, old.0);
            SelectObject(dc, old.1);
            let _ = DeleteObject(edge.into());
            let picture = win::send(h, BM_GETIMAGE, IMAGE_BITMAP.0 as usize, 0);
            let only = win::style(h) & BS_BITMAP as u32 != 0;
            // With a text, the picture stands in front of it and both are in the middle.
            let mut need = RECT::default();
            if picture != 0 && !only && !text.is_empty() { DrawTextW(dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut need, DT_CALCRECT | DT_SINGLELINE); }
            if picture != 0 { r.left = picture::show(dc, HBITMAP(picture as _), (size.0 - need.right, size.1), if disabled { 90 } else { 255 }) + 2; }
            if picture == 0 || need.right > 0 {
                if picture != 0 { r.right = r.left + need.right; }
                SetTextColor(dc, look.color(if disabled { DISABLED } else { BUTTON_TEXT }));
                write(r, DT_CENTER);
            }
            if state(CDIS_FOCUS) && state(CDIS_SHOWKEYBOARDCUES) { let _ = DrawFocusRect(dc, &RECT { left: 3, top: 3, right: size.0 - 3, bottom: size.1 - 3 }); }
            true
        }
        BS_CHECKBOX | BS_AUTOCHECKBOX | BS_RADIOBUTTON | BS_AUTORADIOBUTTON => {
            let round = matches!(kind as i32, BS_RADIOBUTTON | BS_AUTORADIOBUTTON);
            let theme = OpenThemeData(Some(h), w!("BUTTON"));
            if !theme.is_invalid() {
                FillRect(dc, &r, look.back());
                let on = win::send(h, BM_GETCHECK, 0, 0) == 1;
                let look_of = if on { 4 } else { 0 } + if disabled { 4 } else if pressed { 3 } else if hot { 2 } else { 1 };
                let part = if round { BP_RADIOBUTTON.0 } else { BP_CHECKBOX.0 };
                let s = GetThemePartSize(theme, Some(dc), part, look_of, None, TS_TRUE).unwrap_or(SIZE { cx: 13, cy: 13 });
                let top = (r.bottom - s.cy) / 2;
                let _ = DrawThemeBackground(theme, dc, part, look_of, &RECT { left: 0, top, right: s.cx, bottom: top + s.cy }, None);
                let _ = CloseThemeData(theme);
                SetTextColor(dc, look.color(if disabled { DISABLED } else { TEXT }));
                r.left = s.cx + 3;
                write(r, DT_LEFT);
                if state(CDIS_FOCUS) && state(CDIS_SHOWKEYBOARDCUES) { let _ = DrawFocusRect(dc, &r); }
            }
            !theme.is_invalid()
        }
        _ => false,
    };
    SelectObject(dc, font);
    done.then_some(CDRF_SKIPDEFAULT)
}

/// Draws a slider like Peace does, instead of Windows.
unsafe fn slider(look: &Look, d: &NMCUSTOMDRAW, band: Option<usize>) -> isize {
    let (h, k) = (d.hdr.hwndFrom, &look.skin);
    let r = win::client(h);
    let upright = r.bottom > r.right;
    let (back, own) = band.map_or((None, None), |i| look.slider(i));
    // The slider the arrow keys move stands out.
    let back = if GetFocus() == h { let c = brighter(back.unwrap_or_else(|| look.back_color()), -20); Some(if c == 0 { brighter(c, 20) } else { c }) } else { back };
    let part = |msg| win::send(h, msg, 0, 0);
    let (low, high) = (part(TBM_GETRANGEMIN), part(TBM_GETRANGEMAX));
    let value = (part(crate::window::TBM_GETPOS) - low) as f64 / (high - low).max(1) as f64;
    let ticks = ((part(TBM_GETNUMTICS) - 1) / 2).max(1) as i32;
    let on = win::style(h) & WS_DISABLED.0 == 0;
    let hot = k.tint != [0.0; 3] && WindowFromPoint(win::cursor()) == h;
    let tint = match own { Some(c) => [16, 8, 0].map(|b| (c >> b & 0xFF) as f64 / 255.0 * 2.0 - 1.0), None => k.tint.map(|t| if hot { t + 0.05 } else { t }) };
    let Some(thumb) = look.thumb(upright, tint) else { return CDRF_DODEFAULT as isize };
    let dc = CreateCompatibleDC(Some(d.hdc));
    let bitmap = CreateCompatibleBitmap(d.hdc, r.right.max(1), r.bottom.max(1));
    let old = SelectObject(dc, bitmap.into());
    FillRect(dc, &r, back.map_or_else(|| look.back(), |c| look.brush(c)));
    // Peace leaves 4 pixels more than the knob is long.
    let (long, across) = if upright { (r.bottom, r.right) } else { (r.right, r.bottom) };
    let (length, width) = if upright { (thumb.h + 4, thumb.w) } else { (thumb.w + 4, thumb.h) };
    let place = if upright { k.thumb_at } else { k.preamp_at };
    let at = ((long - length) as f64 * value).round() as i32 + 2;
    // The rail and the knob are at one side or in the middle; ticks go where there is space.
    let side = |size: i32| match place { 0 => (across - size) / 2, 1 => across - width / 2 - size / 2, _ => width / 2 - size / 2 };
    let line = |from: i32, to: i32, y: i32, thick: i32, c: usize| {
        let area = if upright { RECT { left: from, right: to, top: y - thick / 2, bottom: y - thick / 2 + thick } } else { RECT { top: from, bottom: to, left: y - thick / 2, right: y - thick / 2 + thick } };
        FillRect(dc, &area, look.brush(k.colors[c]));
    };
    if k.ticks {
        let more = across - width - 16;
        let parts: Vec<(i32, i32)> = match place { 0 => vec![(across / 2 - 12, 4), (across / 2 + 7, 4)], 1 => vec![(8.max(across / 2 - 8 - more), more)], _ => vec![(width + 4, more)] };
        for n in 0..=2 * ticks {
            let y = length / 2 + (n as f64 * (long - length) as f64 / (2 * ticks) as f64).round() as i32;
            for (from, w) in &parts { line(*from, from + (*w).max(3), y, 1, if n == ticks { TICK_0 } else { TICKS }); }
        }
        if k.support && on { for (from, w) in &parts { line(*from, from + (*w).max(3), at + length / 2 - 2, 3, SUPPORT); } }
    }
    if let Some(rail) = look.rail(upright, long - length) {
        let (x, y) = if upright { (side(rail.w), length / 2) } else { (length / 2, side(rail.h)) };
        rail.draw(dc, x, y, 255);
    }
    if on {
        let across_at = match place { 0 => (across - width) / 2, 1 => across - width, _ => 0 };
        if upright { thumb.draw(dc, across_at, at, 255) } else { thumb.draw(dc, at, across_at, 255) }
    }
    let _ = BitBlt(d.hdc, 0, 0, r.right, r.bottom, Some(dc), 0, 0, SRCCOPY);
    SelectObject(dc, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(dc);
    CDRF_SKIPDEFAULT as isize
}

/// Puts the files of a theme into the theme folder. `keep` adds them to those of the last theme.
pub fn install(dir: &Path, theme: usize, keep: bool) -> std::io::Result<()> {
    let folder = theme_folder(dir);
    let new = packed(theme).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, data::FILE))?;
    let read = |name: &str| std::fs::read(folder.join(name)).ok().filter(|_| keep);
    let before = ["theme.ini", "graphtheme.ini"].map(|n| (n, read(n)));
    if !keep { remove(dir)?; }
    std::fs::create_dir_all(&folder)?;
    for f in crate::zip::entries(&new) {
        // No theme has folders, so a path is a mistake.
        if f.name.contains(['/', '\\', ':']) { continue; }
        if let Some(data) = f.read() { std::fs::write(folder.join(&f.name), data)?; }
    }
    // Settings of both themes; the new one wins.
    for (name, old) in before {
        let (Some(old), Ok(new)) = (old, std::fs::read(folder.join(name))) else { continue };
        let mut all = Ini::parse(&peace_core::ini::decode(&old));
        for (section, key, value) in Ini::parse(&peace_core::ini::decode(&new)).all() { all.set(section, key, value); }
        std::fs::write(folder.join(name), peace_core::ini::encode(&all.text()))?;
    }
    Ok(())
}

/// Takes the installed theme away. Folders inside belong to somebody else.
pub fn remove(dir: &Path) -> std::io::Result<()> {
    let Ok(files) = std::fs::read_dir(theme_folder(dir)) else { return Ok(()) };
    for f in files.flatten().filter(|f| f.path().is_file()) { std::fs::remove_file(f.path())?; }
    let _ = std::fs::remove_dir(theme_folder(dir));
    Ok(())
}

/// The archive of a theme.
pub fn packed(theme: usize) -> Option<Vec<u8>> { data::read(&format!("{}.zip", THEMES[theme])) }

/// A file of a theme that is not installed.
pub fn preview(theme: usize, file: &str) -> Option<Vec<u8>> {
    crate::zip::entries(&packed(theme)?).iter().find(|f| f.name.eq_ignore_ascii_case(file))?.read()
}

pub fn save(theme: &Path, skin: &Skin) -> std::io::Result<()> {
    let mut ini = std::fs::read(theme).map(|b| Ini::parse(&peace_core::ini::decode(&b))).unwrap_or_default();
    for (key, value) in skin.entries() { ini.set("Skin", &key, &value); }
    std::fs::write(theme, peace_core::ini::encode(&ini.text()))
}

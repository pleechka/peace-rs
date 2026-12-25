//! The settings window. Its fields are tables: where they are, what they mean and how Peace stores them.
use super::*;
use crate::{hotkey::{self, program_keys}, panel::{Event, Kind, Panel}, password, sound};
use std::path::Path;

/// Fields of tab `n` have numbers from `1000 * n`.
pub mod settings_id {
    pub const SAVE: u16 = 101;
    pub const CANCEL: u16 = 2;
    pub const HELP: u16 = 102;
    pub const SHORTCUT: u16 = 104;
    pub const STARTUP: u16 = 105;
    pub const LANGUAGE: u16 = 106;
    pub const TRANSLATE: u16 = 107;
    pub const LOOK: u16 = 108;
    pub const DEFAULTS: u16 = 109;
    /// The buttons of the tabs, their titles while they are open and the lines beside those.
    pub const TABS: u16 = 110;
    pub const TITLES: u16 = 120;
    pub const LINES: [u16; 2] = [130, 140];
    pub const FRAME: u16 = 150;

    pub const SHOW_MODE: u16 = 1001;
    pub const NEWER: u16 = 1002;
    pub const NEWER_WHEN: u16 = 1003;
    pub const WINDOWS_UPDATED: u16 = 1004;
    pub const TIPS_SHOW: u16 = 1005;
    pub const TIPS_DELAY: u16 = 1006;
    pub const CONFIRM: u16 = 1007;
    pub const LYING: u16 = 1008;
    pub const UPRIGHT: u16 = 1009;
    pub const VOLUME_RESET: u16 = 1010;
    pub const LEVEL: u16 = 1011;
    pub const POSITIONS: u16 = 1012;
    pub const INSTALL: u16 = 1013;
    pub const HIDE_FIXED: u16 = 1014;
    pub const REFRESH: u16 = 1015;
    pub const EMPTY: u16 = 1016;
    pub const DEVICE_WARNING: u16 = 1017;
    pub const PASSWORD: u16 = 1018;
    pub const FOLDER: u16 = 1019;
    pub const FOLDER_SHOWN: u16 = 1020;
    pub const COPIES: u16 = 1021;
    pub const IMPAIRED: u16 = 1022;
    pub const COPIES_SHOWN: u16 = 1023;
    pub const TRAY_ON: u16 = 2001;
    pub const NUMBERS: u16 = 3001;
    pub const FONT: u16 = 3020;
    /// Shift, Ctrl, Alt and the key of row `n` have the numbers `KEYS_AT + 10 * n + part`.
    pub const KEYS_AT: u16 = 4000;
    pub const PREAMP_STEP: u16 = 4101;
    pub const PREAMP_SHOWN: u16 = 4102;
    pub const PREAMP_TIME: u16 = 4103;
    pub const BALANCE_STEP: u16 = 4105;
    pub const BALANCE_SHOWN: u16 = 4106;
    pub const BALANCE_TIME: u16 = 4107;
    pub const SLIDER_KEYS: u16 = 4109;
    pub const PREAMP_WHEN: u16 = 4110;
    /// Switch, sounds and volume of group `n` have the numbers `SOUNDS + 10 * n + part`.
    pub const SOUNDS: u16 = 4200;
    pub const CONFIGURATOR: u16 = 5001;
    pub const RESTART_AUDIO: u16 = 5002;
    pub const WRITE_ALL: u16 = 5003;
    pub const TRACE: u16 = 5004;
    pub const LOG: u16 = 5005;
    pub const GUID: u16 = 5006;
    pub const ABOVE: u16 = 5007;
    pub const OUTPUT: u16 = 5008;
    pub const BACKUP_FOLDER: u16 = 6001;
    pub const BACKUP_SHOWN: u16 = 6002;
    pub const BACKUP: u16 = 6003;
    pub const BACKUP_SETTINGS: u16 = 6004;
    pub const BACKUP_FILES: u16 = 6005;
    pub const RESTORE: u16 = 6006;
    pub const RESTORE_SETTINGS: u16 = 6007;
    pub const RESTORE_FILES: u16 = 6008;
    // In the window with the keys of the sliders.
    pub const STEP: u16 = 150;
    pub const ZERO: u16 = 151;
    pub const HIDE: u16 = 152;
    pub const UP_WITH: u16 = 153;
    pub const DOWN_WITH: u16 = 156;
    pub const SLIDER: u16 = 160;
}
use settings_id::*;

struct Check { id: u16, at: (i32, i32), text: u16, tip: u16, key: &'static str, on: bool }
const fn check(id: u16, x: i32, y: i32, text: u16, tip: u16, key: &'static str, on: bool) -> Check { Check { id, at: (x, y), text, tip, key, on } }

const CHECKS: [Check; 27] = [
    check(SHOW_MODE, 15, 51, 1360, 1361, "Show Program Mode", true),
    check(NEWER, 465, 51, 1285, 1286, "Check Newer Version", true),
    check(WINDOWS_UPDATED, 15, 81, 1362, 1363, "Check Windows Updated", true),
    check(LEVEL, 15, 171, 1385, 1386, "Show Peak Meter", true),
    check(POSITIONS, 465, 171, 1350, 1351, "Save Window Positions", true),
    check(INSTALL, 15, 200, 1280, 1281, "Install Configurations", false),
    check(HIDE_FIXED, 465, 200, 1288, 1289, "Hide Non-deletables", false),
    check(REFRESH, 15, 230, 1365, 1366, "Refresh Message", true),
    check(EMPTY, 465, 230, 1283, 1284, "Empty on Leave", false),
    check(DEVICE_WARNING, 15, 260, 1382, 1383, "Show Device Installed", true),
    check(COPIES, 15, 317, 1356, 1357, "Back up Configurations", true),
    check(IMPAIRED, 15, 344, 1213, 1214, "Visual Impaired", false),
    check(TRAY_ON, 15, 54, 1260, 1261, "Tray Active", true),
    // The setting says the opposite: whether the window is shown at the start.
    check(TRAY_ON + 1, 15, 84, 1270, 1271, "Show Main GUI", true),
    check(TRAY_ON + 2, 15, 114, 1275, 1276, "Tray Show GUI", true),
    check(TRAY_ON + 3, 15, 143, 1380, 1381, "Esc To Tray", false),
    check(TRAY_ON + 4, 15, 173, 1368, 1369, "Show Tray Message", true),
    check(TRAY_ON + 5, 15, 203, 1262, 1263, "Tray Pre Amp Show", false),
    check(PREAMP_SHOWN, 685, 206, 1225, 1226, "Show Pre Amplifying Slider", false),
    check(BALANCE_SHOWN, 685, 278, 1268, 1269, "Show Balance Window", true),
    check(WRITE_ALL, 15, 84, 1180, 1181, "Write All", false),
    check(TRACE, 15, 114, 1398, 1399, "Trace Log", false),
    check(GUID, 15, 143, 1378, 1379, "Write Device GUID", true),
    check(ABOVE, 15, 173, 1358, 1359, "Allow above 22050", false),
    check(BACKUP_SETTINGS, 210, 112, 1462, 0, "Backup Settings", true),
    check(BACKUP_FILES, 210, 129, 1463, 0, "Backup Configurations", true),
    check(RESTORE_SETTINGS, 210, 171, 1472, 0, "Restore Settings", true),
];
const RESTORE_CONFIGURATIONS: Check = check(RESTORE_FILES, 210, 188, 1473, 0, "Restore Configurations", true);
const INVERTED: u16 = TRAY_ON + 1;
fn checks() -> impl Iterator<Item = &'static Check> { CHECKS.iter().chain([&RESTORE_CONFIGURATIONS]) }

struct Number {
    id: u16, label: (u16, i32, i32), at: (i32, i32), tip: u16, more: u16, section: &'static str, key: &'static str,
    default: f64, limits: (f64, f64),
    /// The least value, as it stands behind the field.
    hint: (u16, &'static str),
    /// What the button with the defaults enters, if that is something else.
    fresh: Option<f64>,
}
#[allow(clippy::too_many_arguments)]
const fn number(id: u16, label: (u16, i32, i32), at: (i32, i32), tip: u16, more: u16, (section, key): (&'static str, &'static str), default: f64, limits: (f64, f64), hint: (u16, &'static str)) -> Number {
    Number { id, label, at, tip, more, section, key, default, limits, hint, fresh: None }
}
const fn fresh(n: Number, v: f64) -> Number { Number { fresh: Some(v), ..n } }
const G: &str = "General";
const C: &str = "Changing Sliders";
const ANY: (f64, f64) = (0.0, 99999.0);

const NUMBERS_SHOWN: [Number; 21] = [
    number(TIPS_SHOW, (1277, 465, 78), (690, 78), 1278, 0, (G, "Tooltips Show"), 10000.0, ANY, (0, "")),
    fresh(number(TIPS_DELAY, (0, 0, 0), (770, 78), 1279, 0, (G, "Tooltips Delay"), 200.0, ANY, (0, "")), 100.0),
    number(NUMBERS, (1210, 15, 54), (225, 51), 1211, 0, (G, "Font Size"), 8.5, (4.0, 15.0), (0, "")),
    number(NUMBERS + 1, (1310, 20, 106), (225, 103), 1312, 1301, (G, "Slider X Space"), 2.0, (0.0, 25.0), (1311, "0")),
    number(NUMBERS + 2, (1320, 465, 106), (690, 103), 1322, 1301, (G, "Slider Thumb Width"), 22.0, (10.0, 40.0), (1321, "10")),
    number(NUMBERS + 3, (1330, 20, 135), (225, 132), 1332, 1301, (G, "Device List Width"), 185.0, (185.0, 999.0), (1331, "185")),
    number(NUMBERS + 4, (1186, 465, 135), (690, 132), 1188, 1301, (G, "Configurations Width"), 200.0, (100.0, 900.0), (1187, "100")),
    number(NUMBERS + 5, (1340, 20, 195), (225, 192), 1342, 1303, (G, "dB Slider Height"), 300.0, (230.0, 1000.0), (1341, "230")),
    number(NUMBERS + 6, (1190, 465, 195), (690, 192), 1192, 1303, (G, "Configurations Height"), 165.0, (153.0, 1000.0), (1191, "153")),
    number(NUMBERS + 7, (1120, 15, 233), (225, 230), 1122, 0, ("GUI", "dB Limit"), 30.0, (1.0, 99.0), (1121, "0")),
    number(NUMBERS + 8, (0, 0, 0), (345, 230), 1123, 0, ("GUI", "dB Pre Amp Limit"), 30.0, (1.0, 99.0), (1121, "0")),
    fresh(number(NUMBERS + 9, (1230, 465, 233), (690, 230), 1232, 0, (C, "dB Snap Value"), 0.1, (0.01, 10.0), (1231, "0")), 0.5),
    number(NUMBERS + 10, (1110, 15, 263), (225, 260), 1112, 0, (C, "Mousewheel Value"), 1.0, (0.1, 10.0), (1111, "")),
    number(NUMBERS + 11, (1130, 465, 263), (690, 260), 1133, 0, ("GUI", "Tick Ratio"), 6.0, (1.0, 99.0), (1131, "1")),
    number(NUMBERS + 12, (1140, 15, 292), (225, 289), 1142, 0, (G, "Quality Default Value"), 1.41, (0.01, 999.99), (1141, "0")),
    number(NUMBERS + 13, (1150, 465, 292), (690, 289), 1152, 0, (C, "Add dB Value"), 0.5, (0.01, 99.99), (1151, "0")),
    number(NUMBERS + 14, (1160, 15, 322), (225, 319), 1162, 0, (C, "Expand dB Ratio"), 1.25, (1.01, 99.99), (1161, "1")),
    number(NUMBERS + 15, (1170, 465, 322), (690, 319), 1172, 0, (C, "Compress dB Ratio"), 0.8, (0.01, 0.99), (1171, "1")),
    number(PREAMP_STEP, (1246, 15, 227), (240, 224), 1247, 0, (G, "Pre Amplifying Hotkey Step"), 1.0, (0.1, 10.0), (0, "")),
    number(PREAMP_TIME, (1227, 465, 227), (690, 224), 1228, 0, (G, "Show Pre Amplifying Slider Time"), 3.0, (0.0, 999.9), (0, "")),
    number(BALANCE_STEP, (1266, 15, 298), (240, 295), 1267, 0, (G, "Balance Hotkey Step"), 0.1, (0.02, 1.0), (0, "")),
];
const BALANCE_SECONDS: Number = number(BALANCE_TIME, (1272, 465, 298), (690, 295), 1273, 0, (G, "Show Balance Time"), 2.0, (0.0, 99.9), (0, ""));
fn numbers() -> impl Iterator<Item = &'static Number> { NUMBERS_SHOWN.iter().chain([&BALANCE_SECONDS]) }

/// Rows with a hotkey: label, tip, height and the settings with it.
const HOTKEYS: [(u16, u16, i32, &[&str]); 6] = [
    (1250, 0, 45, &["Hotkey Combination"]), (1255, 1256, 96, &["Show/Hide Hotkey"]), (1236, 1237, 126, &["On/Off Hotkey"]), (1240, 1242, 176, &["Mute Hotkey"]),
    (1243, 1244, 206, &["Pre Amplifying Up Hotkey", "Pre Amplifying Down Hotkey"]), (1264, 1265, 278, &["Balance Right Hotkey", "Balance Left Hotkey"]),
];
/// Keys that belong together, for more and for less.
const PAIRS: [(&str, &str, &str); 4] = [("{UP}", "{DOWN}", "Arrow Up & Down"), ("{RIGHT}", "{LEFT}", "Arrow Right & Left"), ("{NUMPADADD}", "{NUMPADSUB}", "Numpad + & -"), ("{PGUP}", "{PGDN}", "Page Up & Down")];
const MODIFIERS: [(char, u16); 3] = [('+', 910), ('^', 912), ('!', 914)];

/// Groups of sounds: label, tip, height, the switch, the volume, and the start of the settings of each sound.
type SoundGroup = (u16, u16, i32, &'static str, &'static str, &'static [(&'static str, f64)]);
const SOUND_GROUPS: [SoundGroup; 3] = [
    (1372, 1373, 66, "Beep on Hotkey Switch", "Beep on Hotkey Switch Volume", &[("Beep on Hotkey Switch", 0.0)]),
    (1238, 1239, 146, "Beep On/Off", "Beep On/Off Volume", &[("Beep On", 0.0), ("Beep Off", 1.0)]),
    (1251, 1252, 248, "Beep Pre Amp", "Beep Pre Amp Volume", &[("Beep Pre Amp", 0.0)]),
];
const SOUND_NAMES: std::ops::Range<u16> = 950..962;
const FONTS: [&str; 27] = [
    "Arial", "Bahnschrift", "Calibri", "Candara", "Comic Sans MS", "Consolas", "Constantia", "Courier New", "Ebrima", "Franklin Gothic Medium", "Gadugi", "Georgia", "Javanese Text",
    "Lucida Console", "Lucida Sans", "Lucida Sans Typewriter", "Microsoft Sans Serif", "Nirmala UI", "Palatino Linotype", "Segoe Print", "Segoe UI", "Sitka Banner", "Sylfaen", "Tahoma", "Times New Roman", "Trebuchet MS", "Verdana",
];
/// What is not there yet is shown, but cannot be used.
const KEPT: &str = "Peace-rs automatic configurations backup";

/// What the window knows beyond its fields.
#[derive(Default)]
pub struct Shown {
    tab: u16,
    /// The own sound files.
    files: [String; 4],
    /// The keys of the sliders, once their window was used.
    slider_keys: Option<Vec<Entry>>,
}

/// Section, key, value and what counts when the setting is missing.
type Entry = (&'static str, String, String, String);

/// A setting is the same if it only looks different, like 1.0 and 1.
fn same(a: &str, b: &str) -> bool {
    let is_number = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-'));
    a == b || is_number(a) && is_number(b) && num::parse(a) == num::parse(b)
}

/// The place of a sound among all of them.
fn sound_place(group: usize, i: usize) -> usize { SOUND_GROUPS[..group].iter().map(|g| g.5.len()).sum::<usize>() + i }

/// Left aligned, and a path that is too long loses its middle part.
const PATH: u32 = 0x8100;

/// Peace's places are made for English. Where a text is longer than the space for it, everything
/// at its right moves, column by column, and the window grows.
fn make_room(p: &Panel) {
    struct Part { h: HWND, id: u16, area: RECT, end: i32 }
    let mut parts: Vec<Part> = win::children(p.hwnd).into_iter().map(|h| {
        // SAFETY: a control of this window.
        let id = unsafe { GetDlgCtrlID(h) } as u16;
        let area = win::area_in(p.hwnd, h);
        Part { h, id, area, end: area.right }
    }).collect();
    let page = |id: u16| match id { SAVE | CANCEL | HELP | SHORTCUT..=DEFAULTS => 100, 1000.. if id != 3999 => id / 1000, _ => 0 };
    for tab in [1, 2, 3, 4, 5, 6, 100] {
        // Every step moves something to the right, so this ends.
        for _ in 0..60 {
            let of_tab: Vec<&Part> = parts.iter().filter(|i| page(i.id) == tab).collect();
            let tight = of_tab.iter().flat_map(|a| of_tab.iter().map(move |b| (a, b))).filter(|(a, b)| {
                a.area.left < b.area.left && a.area.top < b.area.top + 14 && b.area.top < a.area.top + 14 && a.end + 4 > b.area.left && !matches!(a.id, COPIES_SHOWN | FOLDER_SHOWN)
            }).map(|(a, b)| (b.area.left, a.end + 4 - b.area.left)).min();
            let Some((from, by)) = tight else { break };
            for i in parts.iter_mut().filter(|i| page(i.id) == tab && i.area.left >= from) { i.area.left += by; i.area.right += by; i.end += by; }
        }
    }
    let paths = [FOLDER_SHOWN, BACKUP_SHOWN, COPIES_SHOWN];
    let fields = parts.iter().filter(|i| page(i.id) != 0 && !paths.contains(&i.id)).map(|i| i.end + if page(i.id) == 100 { 10 } else { 16 });
    let tabs = parts.iter().filter(|i| (TABS..TABS + 10).contains(&i.id)).map(|i| i.end + 14);
    let width = fields.chain(tabs).max().unwrap_or(0).max(900);
    for i in &mut parts {
        match i.id {
            FRAME => i.area.right = width - 10,
            3999 if i.area.bottom - i.area.top > 30 => i.area.right = width - 15,
            id if (LINES[1]..LINES[1] + 10).contains(&id) => i.area.right = width - 10,
            id if paths.contains(&id) => i.area.right = width - 15,
            _ => {}
        }
        // SAFETY: a control of this window.
        unsafe { let _ = SetWindowPos(i.h, None, i.area.left, i.area.top, i.area.right - i.area.left, i.area.bottom - i.area.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW); }
    }
    p.widen(width);
}

impl App {
    pub(super) fn open_settings(&mut self) {
        if self.panel(Kind::Settings).is_some() { return self.open_panel(Kind::Settings, "", (0, 0), |_, _| ()); }
        self.shown = Shown { tab: 1, ..Shown::default() };
        let title = format!("{SHORT} {}", self.texts.get(1100));
        self.open_panel(Kind::Settings, &title, (900, 405), |a, p| {
            a.build_tabs(p);
            a.build_fields(p);
            a.build_hotkeys(p);
            a.build_buttons(p);
            make_room(p);
        });
        let ini = self.state.settings.clone();
        self.fill_settings(&|section, key, default| ini.get(section, key).unwrap_or(default).to_string());
        self.show_tab(1);
    }

    fn build_tabs(&self, p: &Panel) {
        let mut x = 12;
        for (i, (text, tip)) in [(1102, 1103), (805, 806), (1104, 1105), (1106, 1107), (1108, 1109), (1450, 1451)].into_iter().enumerate() {
            let (text, i) = (self.texts.get(text), i as u16 + 1);
            let w = p.width(text) + 6;
            p.button(TABS + i, x, 12, w, text, &self.texts.with(tip, SHORT));
            p.label(TITLES + i, x + 3 + (i == 1) as i32, 18, 0, text);
            let frame = |id, x, w: i32| if w > 0 { p.add(id + i, win::STATIC, (x, 10, w, 30), 0x12, 0, Font::Normal, "", ""); };
            frame(LINES[0], 10, x - 12);
            frame(LINES[1], x + w, (890 - x - w).max(1));
            x += w + 5;
        }
        p.add(FRAME, win::STATIC, (10, 38, 880, 329), 0x12, 0, Font::Normal, "", "");
    }

    fn build_fields(&self, p: &Panel) {
        let t = |n| self.texts.with(n, SHORT);
        let label = |tab: u16, n: u16, x, y| p.label(1000 * tab + 999, x, y, 0, &t(n));
        for c in checks() { p.check(c.id, c.at.0, c.at.1, &t(c.text), &if c.tip == 0 { String::new() } else { t(c.tip) }, false); }
        for n in numbers() {
            let tab = n.id / 1000;
            // The labels of the times disappear together with their fields.
            if n.label.0 != 0 { p.label(if matches!(n.id, PREAMP_TIME | BALANCE_TIME) { n.id + 1 } else { 1000 * tab + 999 }, n.label.1, n.label.2, 0, &t(n.label.0)); }
            let tip = if n.more == 0 { t(n.tip) } else { format!("{}, {}", t(n.tip), t(n.more)) };
            p.edit(n.id, n.at.0, n.at.1, 70, "", &tip);
            if n.hint.0 != 0 {
                let text = if n.hint.1.is_empty() { format!("{} {}", t(n.hint.0), t(1230)) } else { format!("{} {}", t(n.hint.0), n.hint.1) };
                p.label(1000 * tab + 999, n.at.0 + 80, n.at.1 + 3, 0, &text);
            }
        }
        // General
        let x = 465 + 16 + p.width(&t(1285)) + 8;
        p.combo(NEWER_WHEN, x, 48, (880 - x).max(60), &[&t(1295), &t(1296), &t(1297)], 0, &t(1287));
        label(1, 1290, 15, 111);
        p.combo(CONFIRM, 325, 107, 400, &[&t(1292), &t(1293), &t(1294)], 0, &t(1291));
        label(1, 1220, 15, 141);
        p.radio(LYING, 285, 141, &t(1221), &t(1222), true, true);
        p.radio(UPRIGHT, (285 + p.width(&t(1221)) + 30).max(385), 141, &t(1223), &t(1224), false, false);
        p.button(VOLUME_RESET, 465, 138, 277.max(p.width(&t(1200))), &t(1200), &t(1201));
        label(1, 1376, 465, 260);
        p.edit(PASSWORD, 690, 257, 150, "", &t(1377));
        p.button(FOLDER, 15, 287, 185.max(p.width(&t(1353))), &t(1353), &t(1354));
        p.add(FOLDER_SHOWN, win::STATIC, (210, 293, 675, 20), PATH, 0, Font::Normal, "", "");
        let x = 31 + p.width(&t(1356)) + 10;
        p.add(COPIES_SHOWN, win::STATIC, (x, 317, 885 - x, 20), PATH, 0, Font::Normal, &self.documents().join(KEPT).display().to_string(), "");
        // Sizes
        label(3, 1207, 465, 54);
        p.combo(FONT, 690, 51, 160, &[&[self.texts.get(1209)], &FONTS[..]].concat(), 0, &t(1208));
        for (area, text) in [((15, 81, 870, 79), 1300), ((15, 170, 870, 50), 1302)] { p.add(3999, win::BUTTON, area, 7, 0, Font::Normal, &t(text), ""); }
        // Testing
        p.button(CONFIGURATOR, 15, 51, 370, "Equalizer APO's Device selector / Configurator", "");
        p.button(RESTART_AUDIO, 405, 51, 185.max(p.width(&t(1387)) + 10), &t(1387), &t(1388));
        p.button(LOG, 185.max(40 + p.width(&t(1398))), 109, 185.max(p.width(&t(1397))), &t(1397), "");
        p.button(OUTPUT, 15, 200, 185.max(p.width(&t(1348))), &t(1348), &t(1349));
        // Backups
        p.button(BACKUP_FOLDER, 15, 51, 185.max(p.width(&t(1453))), &t(1453), &t(1454));
        p.add(BACKUP_SHOWN, win::STATIC, (210, 57, 675, 20), PATH, 0, Font::Normal, "", "");
        p.button(BACKUP, 15, 111, 185.max(p.width(&t(1460))), &t(1460), &t(1461));
        p.button(RESTORE, 15, 170, 185.max(p.width(&t(1470))), &t(1470), &t(1471));
    }

    fn build_hotkeys(&self, p: &Panel) {
        let t = |n| self.texts.get(n);
        let keys: Rc<[String]> = [t(1245).to_string()].into_iter().chain(program_keys().iter().map(|k| hotkey::name(k))).collect();
        let pairs: Vec<&str> = [t(1245)].into_iter().chain(PAIRS.iter().map(|k| k.2)).collect();
        for (row, (text, tip, y, names)) in HOTKEYS.into_iter().enumerate() {
            let id = KEYS_AT + 10 * row as u16;
            p.label(4999, 15, y, 0, t(text));
            for (i, (_, name)) in MODIFIERS.into_iter().enumerate() { p.check(id + i as u16, 240 + 70 * i as i32, y, t(name), "", false); }
            if names.len() == 2 { p.combo(id + 3, 465, y - 4, 200, &pairs, 0, t(tip)); } else if row > 0 { p.late_combo(id + 3, 465, y - 4, 200, &keys, 0, t(tip)); }
        }
        // A list is as wide as its longest line and the arrow need.
        let fit = |least: i32, lines: &mut dyn Iterator<Item = u16>| lines.map(|n| p.width(t(n)) + 18).max().unwrap_or(0).max(least);
        let wide = fit(130, &mut SOUND_NAMES.clone());
        for (group, (text, tip, y, _, _, sounds)) in SOUND_GROUPS.into_iter().enumerate() {
            let id = SOUNDS + 10 * group as u16;
            p.check(id, 15, y, t(text), t(tip), false);
            let mut x = 15 + 16 + p.width(t(text)) + 10;
            if group == 2 {
                p.combo(PREAMP_WHEN, 240, y - 3, fit(200, &mut [1253, 1254].into_iter()), &[t(1253), t(1254)], 0, t(tip));
                x = 465;
            }
            for (i, _) in sounds.iter().enumerate() {
                p.combo(id + 1 + i as u16, x, y - 3, wide, &[], 0, t(if group == 1 { 1234 + i as u16 } else { tip }));
                win::send(p.item(id + 1 + i as u16), CB_SETDROPPEDWIDTH, 250, 0);
                x += wide + 10;
            }
            p.label(id + 9, x, y, 0, t(1374));
            p.slider(id + 8, (x + p.width(t(1374)) + 5, y - 3, 170, 25), 0x401, (0, 100), (10, 15, 10));
            p.tip(p.item(id + 8), t(1375));
        }
        p.button(SLIDER_KEYS, 15, 325, 277.max(p.width(t(1248))), t(1248), "");
        p.add(4998, win::STATIC, (332, 320, 552, 40), 0, 0, Font::Normal, t(1249), "");
    }

    fn build_buttons(&self, p: &Panel) {
        let t = |n| self.texts.get(n);
        let two = |a, b| format!("{}\r\n{}", t(a), t(b));
        for (id, x, text, tip) in [
            (SAVE, 10, 1500, t(1502).into()), (CANCEL, 104, 1510, t(1512).into()), (HELP, 198, 1550, two(1552, 702)), (SHORTCUT, 295, 1420, self.texts.with(1421, SHORT)),
            (STARTUP, 389, 1430, self.texts.with(1431, SHORT)), (TRANSLATE, 609, 1440, t(1441).into()), (LOOK, 706, 1410, t(1412).into()), (DEFAULTS, 803, 1400, t(1402).into()),
        ] { p.button(id, x, 375, 87.max(p.width(t(text)) + 4), t(text), &tip); }
        let names = self.languages();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let current = names.iter().position(|n| *n == self.texts.language()).unwrap_or(0);
        p.combo(LANGUAGE, 487, 376, 114, &names, current, t(501));
    }

    /// Fills all fields with the settings that `get` knows, or with their defaults.
    fn fill_settings(&mut self, get: &dyn Fn(&str, &str, &str) -> String) {
        let Some(p) = self.panels.iter().find(|p| p.kind == Kind::Settings) else { return };
        let on = |key: &str, default: bool| num::parse(&get(G, key, if default { "1" } else { "0" })) > 0.0;
        let tick = |id, on: bool| { win::send(p.item(id), BM_SETCHECK, on as usize, 0); };
        for c in checks() { tick(c.id, on(c.key, c.on) != (c.id == INVERTED)); }
        for n in numbers() { p.set(n.id, &num::text(num::parse(&get(n.section, n.key, &num::text(n.default))))); }
        p.choose(NEWER_WHEN, num::parse(&get(G, "Check Newer Version When", "0")) as usize);
        p.choose(CONFIRM, num::parse(&get(G, "Confirm Configuration", "2")) as usize);
        let upright = on("Volume Orientation", false);
        tick(LYING, !upright);
        tick(UPRIGHT, upright);
        p.set(PASSWORD, &password::decrypt(&get(G, "Startup Password", "")));
        p.set(FOLDER_SHOWN, &self.state.store.folder.display().to_string());
        p.choose(FONT, FONTS.iter().position(|f| *f == get(G, "Configuration Font", "")).map_or(0, |i| i + 1));
        p.set(BACKUP_SHOWN, &get(G, "Backup Folder", &self.backup_folder()));
        for (row, (_, _, _, names)) in HOTKEYS.into_iter().enumerate() {
            let id = KEYS_AT + 10 * row as u16;
            let value = get(G, names[0], if row == 0 { "^!" } else { "" });
            let key = value.trim_start_matches(['+', '^', '!']);
            let before = &value[..value.len() - key.len()];
            // Without a hotkey Ctrl and Alt are proposed.
            for (i, (c, _)) in MODIFIERS.into_iter().enumerate() { tick(id + i as u16, before.contains(c) || value.is_empty() && i > 0); }
            let place = if names.len() == 2 { PAIRS.iter().position(|k| k.0 == key) } else { program_keys().iter().position(|k| k == key) };
            if row > 0 { p.choose(id + 3, place.map_or(0, |i| i + 1)); }
        }
        let mut files = <[String; 4]>::default();
        for (group, (_, _, _, switch, volume, sounds)) in SOUND_GROUPS.into_iter().enumerate() {
            let id = SOUNDS + 10 * group as u16;
            tick(id, on(switch, false));
            if group == 2 { p.choose(PREAMP_WHEN, (num::parse(&get(G, switch, "0")) as usize).saturating_sub(1).min(1)); }
            p.slide(id + 8, num::parse(&get(G, volume, "50")) as i32);
            for (i, (name, default)) in sounds.iter().enumerate() {
                let file = get(G, &format!("{name} File"), "");
                self.fill_sounds(p, id + 1 + i as u16, &file, num::parse(&get(G, &format!("{name} Beep"), &num::text(*default))) as i32 + 1);
                files[sound_place(group, i)] = file;
            }
        }
        self.shown.files = files;
        self.fill_dependent();
    }

    /// The first line of a list of sounds is the user's own file.
    fn fill_sounds(&self, p: &Panel, id: u16, file: &str, chosen: i32) {
        let h = p.item(id);
        let own = Path::new(file).file_stem().map_or(self.texts.get(949).to_string(), |f| self.texts.with(948, &f.to_string_lossy()));
        crate::panel::fill(h, std::iter::once(own.as_str()).chain(SOUND_NAMES.map(|n| self.texts.get(n))));
        p.choose(id, chosen.max(0) as usize);
    }

    /// Whether a field of the open tab makes sense at the moment.
    fn makes_sense(p: &Panel, id: u16) -> bool {
        match id {
            PREAMP_TIME | 4104 => p.checked(PREAMP_SHOWN),
            BALANCE_TIME | 4108 => p.checked(BALANCE_SHOWN),
            PREAMP_WHEN => p.checked(SOUNDS + 20),
            i if (SOUNDS..SOUNDS + 30).contains(&i) && i % 10 != 0 => p.checked(i - i % 10),
            _ => true,
        }
    }

    fn show_tab(&mut self, tab: u16) {
        self.shown.tab = tab;
        let Some(p) = self.panel(Kind::Settings) else { return };
        for h in win::children(p.hwnd) {
            // SAFETY: a control of this window.
            let id = unsafe { GetDlgCtrlID(h) } as u16;
            let shown = match id {
                i if (TABS + 1..TABS + 7).contains(&i) => i - TABS != tab,
                i if (TITLES..LINES[1] + 10).contains(&i) => i % 10 == tab,
                1000.. => id / 1000 == tab && Self::makes_sense(p, id),
                _ => true,
            };
            // SAFETY: a control of this window.
            unsafe { let _ = ShowWindow(h, if shown { SW_SHOWNA } else { SW_HIDE }); }
        }
    }

    fn fill_dependent(&self) {
        let Some(p) = self.panel(Kind::Settings) else { return };
        for i in 1..6 { p.enable(TRAY_ON + i, p.checked(TRAY_ON)); }
    }

    fn documents(&self) -> PathBuf {
        if self.state.store.live { crate::shortcut::known_folder(&FOLDERID_Documents) } else { None }.unwrap_or_else(|| self.state.store.dir.clone())
    }

    fn backup_folder(&self) -> String {
        self.state.settings.get(G, "Backup Folder").filter(|f| !f.is_empty()).map_or_else(|| self.documents().join(format!("{SHORT} backup")).display().to_string(), str::to_string)
    }

    // ------------------------------------------------------------ from the fields to the file

    /// All settings as the fields say.
    fn entries(&self) -> Vec<Entry> {
        let Some(p) = self.panel(Kind::Settings) else { return Vec::new() };
        let mut all: Vec<Entry> = Vec::new();
        let mut add = |section, key: &str, value: String, default: &str| all.push((section, key.to_string(), value, default.to_string()));
        let bit = |b: bool| if b { "1".to_string() } else { "0".into() };
        for c in checks() { add(G, c.key, bit(p.checked(c.id) != (c.id == INVERTED)), &bit(c.on)); }
        for n in numbers() {
            let v = num::parse(&p.text(n.id).replace(',', ".")).clamp(n.limits.0, n.limits.1);
            add(n.section, n.key, num::text(v), &num::text(n.default));
        }
        add(G, "Check Newer Version When", p.chosen(NEWER_WHEN).to_string(), "0");
        add(G, "Confirm Configuration", p.chosen(CONFIRM).to_string(), "2");
        add(G, "Volume Orientation", bit(p.checked(UPRIGHT)), "0");
        add(G, "Configuration Font", p.chosen(FONT).checked_sub(1).map_or(String::new(), |i| FONTS[i].into()), "");
        for (row, (_, _, _, names)) in HOTKEYS.into_iter().enumerate() {
            let id = KEYS_AT + 10 * row as u16;
            let before: String = MODIFIERS.into_iter().enumerate().filter(|(i, _)| p.checked(id + *i as u16)).map(|(_, m)| m.0).collect();
            let keys = program_keys();
            let chosen = if row == 0 { None } else { p.chosen(id + 3).checked_sub(1) };
            for (i, name) in names.iter().enumerate() {
                let key = chosen.map(|k| if names.len() == 1 { keys[k].as_str() } else if i == 0 { PAIRS[k].0 } else { PAIRS[k].1 });
                add(G, name, if row == 0 { before.clone() } else { key.map_or(String::new(), |k| format!("{before}{k}")) }, if row == 0 { "^!" } else { "" });
            }
        }
        for (group, (_, _, _, switch, volume, sounds)) in SOUND_GROUPS.into_iter().enumerate() {
            let id = SOUNDS + 10 * group as u16;
            let on = p.checked(id) as usize * if group == 2 { p.chosen(PREAMP_WHEN) + 1 } else { 1 };
            add(G, switch, on.to_string(), "0");
            add(G, volume, p.position(id + 8).to_string(), "50");
            for (i, (name, default)) in sounds.iter().enumerate() {
                add(G, &format!("{name} Beep"), (p.chosen(id + 1 + i as u16) as i32 - 1).to_string(), &num::text(*default));
                add(G, &format!("{name} File"), self.shown.files[sound_place(group, i)].clone(), "");
            }
        }
        // It is encrypted, so only another password makes a difference.
        let word = p.text(PASSWORD).trim_end().to_string();
        let stored = self.state.settings.string(G, "Startup Password");
        add(G, "Startup Password", if password::decrypt(&stored) == word { stored } else { password::encrypt(&word) }, "");
        all.extend(self.shown.slider_keys.iter().flatten().cloned());
        all
    }

    /// The settings that are different from the stored ones.
    fn changes(&self) -> Vec<Entry> {
        self.entries().into_iter().filter(|(section, key, value, default)| !same(value, self.state.settings.get(section, key).unwrap_or(default))).collect()
    }

    fn save_settings(&mut self) {
        if !self.state.allowed() { return self.fill_message(); }
        if self.panel(Kind::SliderKeys).is_some() { self.take_slider_keys(); }
        let changes = self.changes();
        let changed = |name: &str| changes.iter().any(|c| c.1 == name);
        let (turned, forget) = (changed("Volume Orientation"), changed("Save Window Positions"));
        for (section, key, value, _) in &changes { self.state.remember(section, key, value); }
        self.close_panel(Kind::Settings);
        if turned { self.forget_volume(); }
        if forget && self.state.settings.number(G, "Save Window Positions", 1.0) == 0.0 {
            for name in Kind::names().chain(["Main"]) { for axis in ["X", "Y"] { self.state.remember(G, &format!("Window {name} {axis} Position"), "-1"); } }
        }
        if !changes.is_empty() { self.settings_changed(); }
    }

    fn forget_volume(&mut self) {
        for (key, value) in [("X", "-1"), ("Y", "-1"), ("Width", "300")] { self.state.remember(G, &format!("Volume {key}"), value); }
        if self.panel(Kind::Volume).is_some() {
            self.panels.retain(|p| p.kind != Kind::Volume);
            self.open_volume();
        }
    }

    /// Everything the running program keeps from the settings.
    pub fn read_settings(&mut self) {
        let ini = &self.state.settings;
        self.sizes = Sizes::from_settings(ini);
        self.wheel = ini.number(C, "Mousewheel Value", 1.0);
        self.shape = (ini.number(C, "Add dB Value", 0.5), ini.number(C, "Expand dB Ratio", 1.25), ini.number(C, "Compress dB Ratio", 0.8));
        self.clip_step = ini.number(G, "Pre Amplifying Hotkey Step", 1.0).abs().max(0.1);
        self.confirm = ini.number(G, "Confirm Configuration", 2.0) as i32;
        self.esc_to_tray = ini.number(G, "Esc To Tray", 0.0) == 1.0;
        self.easy = ini.number(G, "Program Mode", 0.0) == 1.0;
        self.spoken = ini.number(G, "Visual Impaired", 0.0) == 1.0;
        let trace = ini.number(G, "Trace Log", 0.0) == 1.0;
        if std::mem::replace(&mut self.trace, trace) != trace { crate::log::switch(trace); }
        let font = (ini.number(G, "Font Size", 8.5).clamp(4.0, 15.0), ini.string(G, "Configuration Font"));
        if font != self.font {
            self.fonts = Rc::new(Fonts::new(font.0, &font.1));
            self.font = font;
            // Controls keep the font they were made with.
            for (_, h) in self.controls.drain(..) {
                // SAFETY: a control of this window that nothing uses any more.
                unsafe { let _ = DestroyWindow(h); }
            }
            self.items.clear();
        }
        self.read_graph();
    }

    /// Lets the windows look and work as the settings say now.
    fn settings_changed(&mut self) {
        self.state.read_settings();
        self.state.list_presets();
        self.read_settings();
        self.rebuild();
        self.fill_presets();
        self.tip_times(self.tips);
        self.set_keys();
        if self.hotkeys.live {
            match (self.tray_active(), self.tray.is_some()) {
                (true, false) => self.show_tray(),
                (false, true) => { self.hide_tray(); if !self.visible() { self.reveal(); } }
                _ => {}
            }
        }
        self.state.send();
    }

    /// How long a tip is shown and how soon.
    pub(super) fn tip_times(&self, tips: HWND) {
        for (which, key, default) in [(TTDT_AUTOPOP, "Tooltips Show", 10000.0), (TTDT_INITIAL, "Tooltips Delay", 200.0)] {
            win::send(tips, TTM_SETDELAYTIME, which as usize, self.state.settings.number(G, key, default).clamp(0.0, 32767.0) as isize);
        }
    }

    // ------------------------------------------------------------ what the buttons do

    /// Asks before changes are lost. The window closes when this says so.
    pub(super) fn settings_may_close(&mut self) -> bool {
        self.changes().is_empty() || self.ask(self.texts.get(1513))
    }

    pub(super) fn settings_event(&mut self, e: Event) {
        const CHOSEN: u16 = CBN_SELCHANGE as u16;
        const LEFT: u16 = EN_KILLFOCUS as u16;
        if e.kind == Kind::SliderKeys {
            if (e.id, e.code) == (HIDE, 0) { self.take_slider_keys(); }
            return;
        }
        match (e.id, e.code) {
            (id, 0) if (TABS + 1..TABS + 7).contains(&id) => self.show_tab(id - TABS),
            (SAVE, 0) => self.save_settings(),
            (HELP, 0) => self.click(id::HELP),
            (SHORTCUT, 0) => self.desktop_shortcut(),
            (STARTUP, 0) => self.toggle_startup(),
            (DEFAULTS, 0) => self.default_settings(),
            (LOOK, 0) => self.open_look(),
            (TRANSLATE, 0) => self.open_translate(),
            (LOG, 0) => if let Some(f) = crate::log::path().filter(|f| f.exists()) { self.open(PCWSTR(HSTRING::from(f.as_os_str()).as_ptr())) },
            (LANGUAGE, CHOSEN) => self.choose_language(),
            (TRAY_ON, 0) => self.fill_dependent(),
            (id, 0 | CHOSEN) if (KEYS_AT + 10..KEYS_AT + 60).contains(&id) => self.keep_modifier((id - KEYS_AT) / 10),
            (PREAMP_SHOWN | BALANCE_SHOWN, 0) => self.show_tab(self.shown.tab),
            (VOLUME_RESET, 0) => if self.ask(self.texts.get(1201)) {
                self.state.remember(G, "Volume Orientation", "0");
                self.forget_volume();
                if let Some(p) = self.panel(Kind::Settings) { for (id, on) in [(LYING, 1), (UPRIGHT, 0)] { win::send(p.item(id), BM_SETCHECK, on, 0); } }
            },
            (FOLDER, 0) => self.choose_configurations(),
            (SLIDER_KEYS, 0) => self.open_slider_keys(),
            (CONFIGURATOR, 0) => self.configurator(),
            (RESTART_AUDIO, 0) => self.restart_audio(),
            (OUTPUT, 0) => self.open(PCWSTR(HSTRING::from(self.state.store.dir.join("peace.txt").as_os_str()).as_ptr())),
            (BACKUP_FOLDER, 0) => self.choose_backup(),
            (BACKUP, 0) => self.back_up(),
            (RESTORE, 0) => self.restore(),
            (BACKUP_SETTINGS | BACKUP_FILES | RESTORE_SETTINGS | RESTORE_FILES, 0) => {
                // Peace stores these at once.
                let Some((key, on)) = self.panel(Kind::Settings).and_then(|p| Some((checks().find(|c| c.id == e.id)?.key, p.checked(e.id)))) else { return };
                self.state.remember(G, key, if on { "1" } else { "0" });
            }
            (id, LEFT) => if let (Some(n), Some(p)) = (numbers().find(|n| n.id == id), self.panel(Kind::Settings)) {
                let v = num::parse(&p.text(id).replace(',', ".")).clamp(n.limits.0, n.limits.1);
                p.set(id, &num::text(v));
            },
            (id, code) if (SOUNDS..SOUNDS + 30).contains(&id) => self.sound_event(id, code),
            _ => {}
        }
    }

    /// A key alone would be taken away from every other program, so one modifier has to stay.
    fn keep_modifier(&self, row: u16) {
        let (Some(p), id) = (self.panel(Kind::Settings), KEYS_AT + 10 * row) else { return };
        let keys = program_keys();
        let alone = row < 4 && p.chosen(id + 3).checked_sub(1).is_some_and(|k| matches!(keys[k].as_str(), "{SCROLLLOCK}" | "{CAPSLOCK}" | "{NUMLOCK}"));
        if !alone && (0..3).all(|i| !p.checked(id + i)) { win::send(p.item(id + 2), BM_SETCHECK, 1, 0); }
    }

    fn sound_event(&mut self, id: u16, code: u16) {
        let (group, part) = (((id - SOUNDS) / 10) as usize, id % 10);
        if part == 0 && code == 0 { return self.show_tab(self.shown.tab); }
        if !(1..3).contains(&part) || code != CBN_SELCHANGE as u16 { return; }
        let place = sound_place(group, part as usize - 1);
        let Some(p) = self.panel(Kind::Settings) else { return };
        let (chosen, volume) = (p.chosen(id), p.position(SOUNDS + 10 * group as u16 + 8) as f64);
        if chosen == 0 {
            let title = self.texts.get(945).to_string();
            if let Some(file) = self.choose_a_file(&title, &format!("{} (*.wav)\0*.wav\0", self.texts.get(946))) { self.shown.files[place] = file.display().to_string(); }
            let file = self.shown.files[place].clone();
            let Some(p) = self.panels.iter().find(|p| p.kind == Kind::Settings) else { return };
            self.fill_sounds(p, id, &file, 0);
        }
        if self.answers.is_none() { sound::play(chosen as i32 - 1, &self.shown.files[place], volume, false, false); }
    }

    fn default_settings(&mut self) {
        if !self.ask(self.texts.get(1401)) { return; }
        self.fill_settings(&|section, key, default| numbers().find(|n| n.section == section && n.key == key).and_then(|n| n.fresh).map_or(default.to_string(), num::text));
        let none = |key: String, default: &str| (G, key, default.to_string(), default.to_string());
        let mut keys = vec![none("Sliders Keys Combi".into(), "^!"), none("Sliders Keys Combi Down".into(), "+^!"), none("Sliders Keys Step".into(), "1"), none("Sliders Keys Reset HotKey".into(), "")];
        keys.extend((0..MAX_BANDS).map(|i| ("Sliders Keys", format!("Key Slider {i}"), String::new(), String::new())));
        self.close_panel(Kind::SliderKeys);
        self.shown.slider_keys = Some(keys);
        self.show_tab(self.shown.tab);
    }

    fn choose_language(&mut self) {
        let names = self.languages();
        let Some(name) = self.panel(Kind::Settings).and_then(|p| names.get(p.chosen(LANGUAGE))) else { return };
        let before = names.iter().position(|n| n == self.texts.language()).unwrap_or(0);
        if *name == names[before] { return; }
        let question = format!("{}\n\n{}", self.texts.with(502, name).replace("$2", SHORT), self.texts.get(503));
        if !self.changes().is_empty() && !self.ask(&question) {
            if let Some(p) = self.panel(Kind::Settings) { p.choose(LANGUAGE, before); }
            return;
        }
        self.state.remember(G, "Language", name);
        // Texts in the open windows would stay in the old language.
        while let Some(kind) = self.panels.iter().map(|p| p.kind).find(|k| *k != Kind::Volume) { self.close_panel(kind); }
        self.texts = Texts::open(name, &self.state.store.dir);
        self.rebuild();
        self.open_settings();
    }

    fn desktop_shortcut(&mut self) {
        let Some(file) = self.shortcut_folder(false).map(|f| f.join(format!("{SHORT}.lnk"))) else { return };
        if file.exists() {
            if self.ask(&format!("{}\n\n{}", self.texts.with(1425, SHORT), self.texts.get(1427))) { let _ = std::fs::remove_file(&file); }
        } else if self.ask(&self.texts.with(1422, SHORT)) {
            if let Err(e) = (crate::shortcut::Shortcut { arguments: "", description: SHORT }).save(&file) { self.tell(&e.message()); }
        }
    }

    fn restart_audio(&mut self) {
        if !self.ask(self.texts.get(1389)) || self.answers.is_some() { return; }
        // SAFETY: constant strings. Windows asks for the rights of an administrator itself.
        unsafe { ShellExecuteW(Some(self.hwnd), w!("runas"), w!("cmd.exe"), w!("/c net stop audiosrv /y & net stop AudioEndpointBuilder /y & net start audiosrv"), None, SW_SHOWNORMAL); }
    }

    // ------------------------------------------------------------ folders and backups

    pub(super) fn choose_folder(&mut self, title: &str, start: &Path) -> Option<PathBuf> {
        if let Some(a) = &mut self.answers { return (!a.is_empty()).then(|| a.remove(0).into()); }
        let owner = self.dialog_start();
        // SAFETY: plain COM calls; the strings outlive them.
        let chosen = unsafe {
            use windows::Win32::System::Com::*;
            (|| -> windows::core::Result<PathBuf> {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
                dialog.SetTitle(&HSTRING::from(title))?;
                if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None) { let _ = dialog.SetFolder(&item); }
                dialog.Show(Some(owner))?;
                let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = PathBuf::from(name.to_string().unwrap_or_default());
                CoTaskMemFree(Some(name.0 as _));
                Ok(path)
            })()
        };
        self.dialog_done();
        chosen.ok()
    }

    fn choose_configurations(&mut self) {
        let old = self.state.store.folder.clone();
        let Some(folder) = self.choose_folder(self.texts.get(1353).to_string().as_str(), &old).filter(|f| f.is_dir() && *f != old) else { return };
        if !self.state.allowed() { return self.fill_message(); }
        if !self.ask(&format!("{}\n{}", self.texts.get(1355), folder.display())) { return; }
        if self.state.unsaved { self.state.save_current(); }
        // The configuration in use is written by another thread; it goes along with its values.
        let result = copy_configurations(&old, &folder);
        if let Err(e) = result { return self.tell(&e.to_string()); }
        self.state.remember(G, "Configurations Path", &format!("{}\\", folder.display()));
        self.state.store.folder = folder;
        self.state.unsaved = true;
        self.state.save_current();
        self.state.list_presets();
        self.fill_presets();
        if let Some(p) = self.panel(Kind::Settings) { p.set(FOLDER_SHOWN, &self.state.store.folder.display().to_string()); }
    }

    fn choose_backup(&mut self) {
        let old = PathBuf::from(self.backup_folder());
        let Some(folder) = self.choose_folder(self.texts.get(1453).to_string().as_str(), &old) else { return };
        let text = folder.display().to_string();
        self.state.remember(G, "Backup Folder", &text);
        if let Some(p) = self.panel(Kind::Settings) { p.set(BACKUP_SHOWN, &text); }
    }

    /// The question for what was chosen: both, only the settings or only the configurations.
    fn backup_question(&mut self, settings: u16, texts: [u16; 4]) -> Option<(bool, bool)> {
        let chosen = self.panel(Kind::Settings).map(|p| (p.checked(settings), p.checked(settings + 1)))?;
        let text = self.texts.get(match chosen { (true, true) => texts[0], (true, false) => texts[1], (false, true) => texts[2], _ => texts[3] });
        if chosen == (false, false) { self.tell(text); return None; }
        self.ask(text).then_some(chosen)
    }

    fn back_up(&mut self) {
        let folder = PathBuf::from(self.backup_folder());
        if folder == self.state.store.folder { return self.tell(self.texts.get(1456)); }
        let Some((settings, files)) = self.backup_question(BACKUP_SETTINGS, [1464, 1465, 1466, 1467]) else { return };
        let store = &self.state.store;
        let result = std::fs::create_dir_all(&folder)
            .and_then(|()| if settings { std::fs::copy(store.dir.join("peace.ini"), folder.join("peace.ini")).map(|_| ()) } else { Ok(()) })
            .and_then(|()| if files { copy_configurations(&store.folder, &folder) } else { Ok(()) });
        let text = match result { Ok(()) => self.texts.with(1468, &folder.display().to_string()), Err(e) => e.to_string() };
        self.tell(&text);
    }

    fn restore(&mut self) {
        let folder = PathBuf::from(self.backup_folder());
        if !self.state.allowed() { return self.fill_message(); }
        let Some((settings, files)) = self.backup_question(RESTORE_SETTINGS, [1474, 1475, 1476, 1477]) else { return };
        let store = &self.state.store;
        let result = if settings { std::fs::copy(folder.join("peace.ini"), store.dir.join("peace.ini")).map(|_| ()) } else { Ok(()) }
            .and_then(|()| if files { copy_configurations(&folder, &store.folder) } else { Ok(()) });
        if let Err(e) = result { return self.tell(&format!("{e}\n\n{}", folder.display())); }
        self.tell(&self.texts.with(1478, &folder.display().to_string()));
        self.close_panel(Kind::Settings);
        self.state.reload();
        self.texts = Texts::open(self.state.settings.get(G, "Language").unwrap_or("English"), &self.state.store.dir);
        self.settings_changed();
        self.reload();
    }

    /// Keeps copies of everything in the user's documents, like Peace does at every start.
    pub fn keep_copies(&self) -> Option<std::thread::JoinHandle<()>> {
        if self.state.settings.number(G, "Back up Configurations", 1.0) != 1.0 { return None; }
        let (dir, from, to) = (self.state.store.dir.clone(), self.state.store.folder.clone(), self.documents().join(KEPT));
        std::thread::Builder::new().name("copies".into()).spawn(move || {
            if std::fs::create_dir_all(&to).is_err() { return; }
            let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
            for file in configurations(&from).into_iter().chain([dir.join("peace.ini")]) {
                let Some(copy) = file.file_name().map(|n| to.join(n)) else { continue };
                if time(&copy) < time(&file) { let _ = std::fs::copy(&file, &copy); }
            }
        }).ok()
    }

    /// Three tries for the password, if there is one.
    pub fn password_known(&mut self) -> bool {
        let wanted = password::decrypt(&self.state.settings.string(G, "Startup Password"));
        if wanted.is_empty() { return true; }
        for left in (0..3).rev() {
            let Some(word) = self.ask_secret(&self.texts.with(650, SHORT)).filter(|w| !w.is_empty()) else { return false };
            if word.trim_end() == wanted { return true; }
            self.tell(&if left == 0 { self.texts.with(652, "3") } else { self.texts.with(651, &left.to_string()) });
        }
        false
    }

    // ------------------------------------------------------------ keys of the sliders

    fn slider_key(&self, section: &str, key: &str, default: &str) -> String {
        let pending = self.shown.slider_keys.iter().flatten().find(|e| e.0 == section && e.1 == key).map(|e| e.2.clone());
        pending.unwrap_or_else(|| self.state.settings.get(section, key).unwrap_or(default).to_string())
    }

    fn open_slider_keys(&mut self) {
        let title = format!("{SHORT} {}", self.texts.get(1570));
        self.open_panel(Kind::SliderKeys, &title, (800, 445), |a, p| {
            let t = |n| a.texts.get(n);
            for (y, text, id, key, default) in [(7, 1571, UP_WITH, "Sliders Keys Combi", "^!"), (34, 1572, DOWN_WITH, "Sliders Keys Combi Down", "+^!")] {
                p.label(0, 15, y, 270, t(text));
                let value = a.slider_key(G, key, default);
                for (i, (c, name)) in MODIFIERS.into_iter().enumerate() { p.check(id + i as u16, 290 + 70 * i as i32, y, t(name), "", value.contains(c)); }
            }
            p.add(0, win::STATIC, (510, 7, 280, 93), 0, 0, Font::Normal, t(1249), "");
            p.label(0, 15, 59, 270, t(1573));
            p.edit(STEP, 290, 55, 70, &a.slider_key(G, "Sliders Keys Step", "1"), t(1574));
            let all = hotkey::slider_keys();
            let keys: Rc<[String]> = [t(1578).to_string()].into_iter().chain(all.iter().map(|k| hotkey::name(k))).collect();
            let place = |stored: String| all.iter().position(|k| *k == stored).map_or(0, |i| i + 1);
            p.label(0, 15, 86, 270, t(1575));
            p.late_combo(ZERO, 290, 82, 150, &keys, place(a.slider_key(G, "Sliders Keys Reset HotKey", "")), t(1576));
            for i in 0..MAX_BANDS {
                let (x, y) = (15 + 260 * (i as i32 / 11), 120 + (26.6 * (i % 11) as f64) as i32);
                let text = t(1577).replace('$', &(i + 1).to_string());
                p.label(0, x, y, 0, &text);
                p.late_combo(SLIDER + i as u16, x + 8 + p.width(&t(1577).replace('$', "31")), y - 4, 150, &keys, place(a.slider_key("Sliders Keys", &format!("Key Slider {i}"), "")), "");
            }
            p.button(HIDE, 15, 415, 87, t(1590), t(1591));
        });
    }

    /// Closing this window only keeps its values; the settings window saves them.
    pub(super) fn take_slider_keys(&mut self) {
        let Some(p) = self.panel(Kind::SliderKeys) else { return };
        let with = |id: u16| MODIFIERS.into_iter().enumerate().filter(|(i, _)| p.checked(id + *i as u16)).map(|(_, m)| m.0).collect::<String>();
        let key = |id| p.chosen(id).checked_sub(1).map_or(String::new(), |i| hotkey::slider_keys().swap_remove(i));
        let step = num::text(num::parse(&p.text(STEP).replace(',', ".")).clamp(0.0, 5.0));
        let mut all: Vec<Entry> = vec![
            (G, "Sliders Keys Combi".into(), with(UP_WITH), "^!".into()), (G, "Sliders Keys Combi Down".into(), with(DOWN_WITH), "+^!".into()),
            (G, "Sliders Keys Step".into(), step, "1".into()), (G, "Sliders Keys Reset HotKey".into(), key(ZERO), String::new()),
        ];
        all.extend((0..MAX_BANDS).map(|i| ("Sliders Keys", format!("Key Slider {i}"), key(SLIDER + i as u16), String::new())));
        self.shown.slider_keys = Some(all);
        self.close_panel(Kind::SliderKeys);
    }
}

fn configurations(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("peace"))).collect()
}

fn copy_configurations(from: &Path, to: &Path) -> std::io::Result<()> {
    for file in configurations(from) { if let Some(name) = file.file_name() { std::fs::copy(&file, to.join(name))?; } }
    Ok(())
}

//! Opens real windows on a temporary folder and uses them through the same
//! messages that Windows sends.
use crate::{layout::id::{self, band, BANDS}, level, panel::Kind, store::LAST, win, window::{self, control, with, App, Options}};
use peace_core::{apo, ini, model::{Filter, MAX_BANDS, MIN_BANDS}, num, preset::{self, Limits}};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::{RwLock, RwLockReadGuard}, time::{Duration, Instant}};
use windows::Win32::{
    Foundation::*,
    System::{DataExchange::COPYDATASTRUCT, Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS}},
    UI::{Controls::*, WindowsAndMessaging::*},
};

struct Window {
    dir: PathBuf,
    h: HWND,
    _others: Option<RwLockReadGuard<'static, ()>>,
}

/// Counting and timing need all windows but one to be closed.
static ALONE: RwLock<()> = RwLock::new(());

const PRESETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../peace-core/tests/fixtures");

fn presets(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "peace"))
}

impl Window {
    fn open(name: &str) -> Self {
        // A failed test must not make the others fail.
        let others = ALONE.read().unwrap_or_else(|e| e.into_inner());
        let mut w = Self::open_alone(name);
        w._others = Some(others);
        w
    }

    fn open_alone(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("peace-rs-window-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for f in presets(Path::new(PRESETS)) { fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap(); }
        fs::copy(dir.join("Rock.peace"), dir.join(format!("{LAST}.peace"))).unwrap();
        fs::write(dir.join("config.txt"), "Include: peace.txt\r\n").unwrap();
        fs::write(dir.join("peace.ini"), "[General]\r\nSelected Configuration=Rock\r\nOther=kept\r\n").unwrap();
        let mut w = Window { dir, h: HWND::default(), _others: None };
        w.start("English");
        w
    }

    /// Opening the sound devices takes most of the time a window needs, so only one test does it.
    fn start(&mut self, language: &str) {
        self.start_with(language, 0.0);
    }

    fn start_with(&mut self, language: &str, fps: f32) {
        self.h = window::create(Options { dir: Some(self.dir.clone()), fps, demo: false, measure: None, language: Some(language.into()), preset: None, hidden: false });
        self.app(|a| a.answers = Some(Vec::new()));
    }

    /// Ends the window like its X does; everything is on disk afterwards.
    fn close(&mut self) {
        win::send(self.h, WM_CLOSE, 0, 0);
        assert!(with(self.h, |_| ()).is_none(), "still open");
    }

    fn app<R>(&self, f: impl FnOnce(&mut App) -> R) -> R {
        with(self.h, f).expect("window is busy")
    }

    fn item(&self, id: u16) -> HWND {
        self.app(|a| a.item(id)).unwrap_or_else(|| panic!("no control {id}"))
    }

    fn command(&self, id: u16, code: u32) {
        win::send(self.h, WM_COMMAND, id as usize | (code as usize) << 16, 0);
    }

    fn click(&self, id: u16) {
        self.command(id, BN_CLICKED);
    }

    fn answer(&self, answers: &[&str]) {
        self.app(|a| a.answers = Some(answers.iter().map(|s| s.to_string()).collect()));
    }

    /// Types into a field and leaves it.
    fn enter(&self, id: u16, text: &str) {
        self.command(id, EN_SETFOCUS);
        win::set_text(self.item(id), text);
        self.command(id, EN_KILLFOCUS);
    }

    fn text(&self, id: u16) -> String {
        win::text(self.item(id))
    }

    fn slide(&self, id: u16, position: i32, code: u32) {
        let h = self.item(id);
        win::send(h, TBM_SETPOS, 1, position as isize);
        win::send(self.h, WM_VSCROLL, code as usize, h.0 as isize);
    }

    /// Delivers what the other windows posted.
    fn pump(&self) {
        let mut m = MSG::default();
        // SAFETY: the plain message loop of this thread.
        unsafe { while PeekMessageW(&mut m, None, WM_APP, WM_APP + 100, PM_REMOVE).as_bool() { DispatchMessageW(&m); } }
    }

    /// A control in another window.
    fn part(&self, kind: Kind, id: u16) -> HWND {
        let h = self.app(|a| a.panels.iter().find(|p| p.kind == kind).unwrap_or_else(|| panic!("{kind:?} is closed")).item(id));
        assert!(!h.is_invalid(), "no control {id} in {kind:?}");
        h
    }

    fn press(&self, kind: Kind, id: u16) {
        win::send(self.part(kind, id), BM_CLICK, 0, 0);
        self.pump();
    }

    fn pick(&self, kind: Kind, id: u16, i: usize) {
        self.app(|a| a.panels.iter().find(|p| p.kind == kind).unwrap().choose(id, i));
    }

    /// Tells the window that another line of a list was chosen.
    fn choose_in(&self, kind: Kind, id: u16) {
        let h = self.part(kind, id);
        win::send(win::parent(h), WM_COMMAND, id as usize | (CBN_SELCHANGE as usize) << 16, h.0 as isize);
        self.pump();
    }

    /// Turns a knob by hand.
    fn turn(&self, kind: Kind, id: u16, up: i32) {
        let h = self.part(kind, id);
        let at = |y: i32| ((y as i16 as u16 as isize) << 16) | 5;
        win::send(h, WM_LBUTTONDOWN, 1, at(10));
        win::send(h, WM_MOUSEMOVE, 1, at(10 - up));
        win::send(h, WM_LBUTTONUP, 0, at(10 - up));
        self.pump();
    }

    fn choose(&self, preset: &str) {
        let i = self.app(|a| a.state.presets.iter().position(|p| p == preset)).unwrap();
        win::send(self.item(id::PRESETS), LB_SETCURSEL, i, 0);
        self.command(id::PRESETS, LBN_SELCHANGE);
    }

    fn speaker(&self, i: usize) {
        let h = self.item(id::SPEAKERS);
        win::send(h, LB_SETSEL, 0, -1);
        win::send(h, LB_SETSEL, 1, i as isize);
        self.command(id::SPEAKERS, LBN_SELCHANGE);
    }

    fn read(&self, file: &str) -> String {
        ini::decode(&fs::read(self.dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}")))
    }

    /// What Peace writes for a stored configuration.
    fn expected(&self, preset: &str) -> String {
        apo::build(&preset::read(&self.read(&format!("{preset}.peace")), &Limits::default()), "", false)
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fs::read_dir(&self.dir).unwrap().map(|f| f.unwrap().path()).map(|p| (p.clone(), fs::read(p).unwrap())).collect()
    }

    /// Every field shows what the state says.
    fn check(&self, after: &str) {
        self.app(|a| {
            let s = a.state.speaker().clone();
            let text = |id| win::text(a.item(id).unwrap_or_else(|| panic!("no control {id} after {after}")));
            let enabled = |id| win::style(a.item(id).unwrap()) & WS_DISABLED.0 == 0;
            assert!((MIN_BANDS..=MAX_BANDS).contains(&a.state.shown), "{after}");
            assert!(!a.items.contains_key(&band(a.state.shown, id::FREQ)), "too many sliders after {after}");
            assert_eq!(text(id::PREAMP), num::text(s.preamp), "pre amplifying after {after}");
            assert_eq!(win::send(a.item(id::PREAMP_SLIDER).unwrap(), WM_USER, 0, 0), (s.preamp * 100.0).round() as isize, "{after}");
            assert!(s.preamp.abs() <= a.state.limits.preamp);
            for (i, b) in s.bands[..a.state.shown].iter().enumerate() {
                assert_eq!(text(band(i, id::FREQ)), num::text(b.freq), "frequency {i} after {after}");
                assert_eq!(text(band(i, id::GAIN)), num::text(b.gain), "gain {i} after {after}");
                assert_eq!(text(band(i, id::Q)), num::text(b.q), "quality {i} after {after}");
                assert_eq!(win::send(a.item(band(i, id::SLIDER)).unwrap(), WM_USER, 0, 0), -(b.gain * 100.0).round() as isize, "slider {i} after {after}");
                assert_eq!(enabled(band(i, id::SLIDER)), a.state.has_gain(i), "slider {i} after {after}");
                assert_eq!(enabled(band(i, id::FREQ)), !b.disabled, "frequency {i} after {after}");
                assert!(b.gain.abs() <= a.state.limits.gain && b.freq.is_finite() && b.q.is_finite(), "{after}");
            }
            assert_eq!(win::send(a.item(id::SPEAKERS).unwrap(), LB_GETCOUNT, 0, 0) as usize, a.state.config.speakers.len(), "{after}");
        });
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: a window of this thread; one that is gone is refused.
        unsafe { let _ = DestroyWindow(self.h); }
        // Of the files only the folder made for this test is removed.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn opening_and_closing_writes_nothing() {
    let mut w = Window::open("idle");
    let before = w.files();
    w.check("start");
    w.close();
    assert!(w.files() == before);
}

/// A visible window gets more messages while it closes than a hidden one.
#[test]
fn sound_devices_open_and_close() {
    let mut w = Window::open("sound");
    w.close();
    w.start_with("English", 60.0);
    std::thread::sleep(Duration::from_millis(500));
    w.app(|a| a.audio.tell(crate::audio::Command::DefaultDevice));
    // The window with all channels has as many lines as the device has channels. Nothing here is loud enough for 200 percent.
    w.app(|a| { a.open_meters(); a.audio.tell(crate::audio::Command::Force(crate::audio::Force { on: true, limit: 200.0, listener: true, include: "none".into() })); });
    std::thread::sleep(Duration::from_millis(500));
    w.pump();
    if let Some((_, channels)) = crate::audio::peaks() {
        use crate::window::meters::meters_id::*;
        let window = win::parent(w.part(Kind::Meters, BARS));
        assert_eq!(win::client(window).bottom, 16 * channels.len().clamp(1, 8) as i32);
    }
    w.close();
}

#[test]
fn a_visible_window_closes() {
    let mut w = Window::open("visible");
    // SAFETY: plain window calls; far outside the screen it bothers nobody.
    unsafe {
        let _ = SetWindowPos(w.h, None, -20000, -20000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(w.h, SW_SHOWNOACTIVATE);
    }
    w.click(id::MORE);
    w.check("one more slider in a visible window");
    w.close();
    // SAFETY: plain window call.
    assert!(!unsafe { IsWindow(Some(w.h)) }.as_bool());
}

#[test]
fn choosing_a_preset_applies_it() {
    let mut w = Window::open("choose");
    w.choose("Vocal");
    w.check("choosing");
    w.close();
    assert_eq!(w.read("peace.txt"), w.expected("Vocal"));
    assert!(w.read("peace.ini").contains("Selected Configuration=Vocal\r\n") && w.read("peace.ini").contains("Other=kept"));
    assert_eq!(w.expected(LAST), w.expected("Vocal"));
    w.start("English");
    assert_eq!(w.app(|a| a.state.title()), "Vocal");
    assert!(win::text(w.h).contains(" - Vocal - speaker "), "{}", win::text(w.h));
}

#[test]
fn off_and_mute() {
    for (off, on, content) in [(id::SWITCH_ON, id::SWITCH_OFF, ""), (id::SPEAKER_ON, id::SPEAKER_OFF, "Preamp: -1000 dB")] {
        let mut w = Window::open(if content.is_empty() { "off" } else { "mute" });
        w.click(off);
        w.close();
        assert_eq!(w.read("peace.txt"), content);
        w.start("English");
        w.click(on);
        w.close();
        assert_eq!(w.read("peace.txt"), w.expected("Rock"));
    }
}

#[test]
fn an_edit_marks_the_preset_and_leaves_its_file_alone() {
    let mut w = Window::open("edit");
    let before = w.read("Rock.peace");
    w.enter(band(0, id::GAIN), "3,3");
    w.check("typing");
    assert!(win::text(w.h).contains("Rock* - "));
    w.close();
    assert!(w.read("peace.txt").contains("Gain 3.3 dB"));
    assert!(w.read("peace.ini").contains("Selected Configuration=Rock*\r\n"));
    assert_eq!(w.read("Rock.peace"), before);
    w.start("English");
    assert_eq!(w.app(|a| (a.state.speaker().bands[0].gain, a.state.title())), (3.3, "Rock*".into()));
}

#[test]
fn unsaved_changes_are_not_lost_without_asking() {
    let w = Window::open("ask");
    w.enter(band(0, id::GAIN), "4");
    w.answer(&["no"]);
    w.choose("Vocal");
    assert_eq!(w.app(|a| a.state.title()), "Rock*");
    assert_eq!(win::send(w.item(id::PRESETS), LB_GETCURSEL, 0, 0) as usize, w.app(|a| a.state.presets.iter().position(|p| p == "Rock")).unwrap());
    w.answer(&["yes"]);
    w.choose("Vocal");
    assert_eq!(w.app(|a| a.state.title()), "Vocal");
}

/// Showing a value rounds it for the eye only. Every preset, every speaker,
/// and the cursor in every field once.
#[test]
fn showing_a_preset_never_changes_it() {
    let mut w = Window::open("show");
    let before = w.files();
    let mut shown = 0;
    for path in presets(Path::new(PRESETS)).chain(presets(&Path::new(PRESETS).join("golden"))) {
        let config = preset::read(&ini::decode(&fs::read(&path).unwrap()), &Limits::default());
        w.app(|a| {
            a.state.speaker = 0;
            a.state.shown = config.bands_shown();
            a.state.config = config.clone();
            a.rebuild();
        });
        for speaker in 0..config.speakers.len() {
            w.speaker(speaker);
            for i in 0..config.bands_shown() {
                for part in [id::FREQ, id::GAIN, id::Q] {
                    w.command(band(i, part), EN_SETFOCUS);
                    w.command(band(i, part), EN_KILLFOCUS);
                }
            }
            assert_eq!(w.app(|a| a.state.speaker), speaker);
            assert!(w.app(|a| a.state.config == config && !a.state.changed), "{} speaker {speaker}", path.display());
        }
        shown += 1;
    }
    assert_eq!(shown, 24 + 40);
    w.close();
    assert!(w.files() == before);
}

#[test]
fn saving() {
    let w = Window::open("save");
    w.answer(&["Mine"]);
    w.click(id::SAVE);
    assert!(w.app(|a| a.state.presets.contains(&"Mine".to_string())));
    assert_eq!(w.expected("Mine"), w.expected("Rock"));
    // An existing preset is only overwritten after a yes, whatever the case of its letters.
    let before = w.read("Vocal.peace");
    w.answer(&["vocal", "no"]);
    w.click(id::SAVE);
    assert_eq!(w.read("Vocal.peace"), before);
    for bad in ["", "..\\outside", "a/b", "Last Configuration", "a:b"] {
        w.answer(&[bad, "yes", "yes"]);
        let files = w.files().len();
        w.click(id::SAVE);
        assert_eq!(w.files().len(), files, "{bad}");
    }
    assert!(!w.dir.parent().unwrap().join("outside.peace").exists());
}

#[test]
fn renaming_and_a_refused_delete() {
    let w = Window::open("rename");
    let content = w.read("Rock.peace");
    w.answer(&["Vocal"]);
    w.click(id::RENAME);
    assert_eq!(w.read("Rock.peace"), content);
    w.answer(&["Stone"]);
    w.click(id::RENAME);
    assert_eq!(w.read("Stone.peace"), content);
    assert!(!w.dir.join("Rock.peace").exists());
    assert_eq!(w.app(|a| a.state.title()), "Stone");
    w.answer(&["no"]);
    w.click(id::DELETE);
    assert!(w.dir.join("Stone.peace").exists());
}

#[test]
fn sliders_and_fields() {
    let w = Window::open("sliders");
    // The window counts downwards and in hundredths, and values snap to 0.1 dB.
    w.slide(band(2, id::SLIDER), -523, TB_THUMBTRACK);
    assert_eq!(w.text(band(2, id::GAIN)), "5.2");
    w.slide(band(2, id::SLIDER), -523, TB_ENDTRACK);
    w.check("dragging a slider");
    w.slide(id::PREAMP_SLIDER, -650, TB_ENDTRACK);
    assert_eq!(w.text(id::PREAMP), "-6.5");
    // Far too large values stop at the limit, nonsense brings the old value back.
    for (field, typed, shown) in [(band(0, id::GAIN), "9999", "30"), (band(0, id::GAIN), "-9999", "-30"), (band(0, id::GAIN), "abc", "-30"), (band(0, id::GAIN), "", "-30"),
        (id::PREAMP, "-12,5", "-12.5"), (id::PREAMP, "1e999", "30"), (band(1, id::FREQ), "440", "440"), (band(1, id::Q), "2.5", "2.5")] {
        w.enter(field, typed);
        assert_eq!(w.text(field), shown, "typed {typed:?}");
        w.check(typed);
    }
    // The fields behind the last slider set all sliders at once.
    w.enter(id::ALL_GAIN, "1.5");
    w.enter(id::ALL_Q, "3");
    w.check("setting all");
    w.app(|a| assert!(a.state.speaker().bands[..a.state.shown].iter().all(|b| b.gain == 1.5 && b.q == 3.0)));
    // Right click on a slider and on a filter button.
    win::send(w.h, WM_APP + 10, band(3, id::SLIDER) as usize, 0);
    win::send(w.h, WM_APP + 10, band(4, id::FILTER) as usize, 0);
    w.check("right clicks");
    w.app(|a| assert!(a.state.speaker().bands[3].gain == 0.0 && a.state.speaker().bands[4].disabled));
    w.click(band(4, id::FILTER));
    w.app(|a| assert!(!a.state.speaker().bands[4].disabled));
    // One notch of the wheel is 1 dB.
    win::send(w.h, WM_APP + 11, band(3, id::SLIDER) as usize, 120);
    win::send(w.h, WM_APP + 11, band(3, id::SLIDER) as usize, 120);
    assert_eq!(w.text(band(3, id::GAIN)), "2");
}

#[test]
fn speakers() {
    let w = Window::open("speakers");
    let count = w.app(|a| a.state.config.speakers.len());
    w.answer(&["Front", "L R"]);
    w.click(id::SPEAKER_ADD);
    w.check("adding");
    w.enter(id::PREAMP, "-4");
    w.app(|a| assert_eq!((a.state.config.speakers.len(), a.state.speaker().name.as_str(), a.state.speaker().targets.as_str()), (count + 1, "Front", "L R")));
    // Copy, go to another one, paste.
    w.click(id::SPEAKER_COPY);
    w.speaker(0);
    w.click(id::SPEAKER_PASTE);
    assert_eq!(w.text(id::PREAMP), "-4");
    w.app(|a| assert_ne!(a.state.speaker().name, "Front"));
    w.click(id::SPEAKER_TOGGLE);
    w.app(|a| assert!(a.state.speaker().off));
    w.click(id::SPEAKER_TOGGLE);
    // The last speaker stays.
    for _ in 0..count + 5 {
        w.answer(&["yes"]);
        w.click(id::SPEAKER_REMOVE);
        w.check("removing");
    }
    assert_eq!(w.app(|a| a.state.config.speakers.len()), 1);
}

impl Window {
    /// Opens the import window, chooses what to import and a file with this content.
    fn choose_import(&self, what: u16, file: &str, text: &str) {
        use crate::window::import::import_id::*;
        let file = self.dir.join(file);
        if !text.is_empty() { fs::write(&file, text).unwrap(); }
        self.click(id::IMPORT);
        self.press(Kind::Import, WHAT + what);
        self.answer(&[file.to_str().unwrap()]);
        self.press(Kind::Import, SELECT);
    }
    fn import_says(&self) -> (String, String, bool) {
        use crate::window::import::import_id::*;
        (win::text(self.part(Kind::Import, TYPE)), win::text(self.part(Kind::Import, NOTE)), win::style(self.part(Kind::Import, IMPORT)) & WS_DISABLED.0 == 0)
    }
}

#[test]
fn importing() {
    use crate::window::import::import_id::*;
    let w = Window::open("import");
    let filters = "Preamp: -6.1 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\nFilter 2: ON PK Fc 2000 Hz Gain -2.4 dB Q 1.41\n";
    // Into the selected speaker: everything else stays.
    let speakers = w.app(|a| { a.state.speaker = 1; a.state.config.speakers.clone() });
    w.choose_import(0, "ParametricEQ.txt", filters);
    assert_eq!(w.import_says(), ("Equalizer APO commands".into(), "-".into(), true));
    w.press(Kind::Import, WAYS + 1);
    w.press(Kind::Import, IMPORT);
    w.check("importing to a speaker");
    w.app(|a| {
        let s = a.state.speaker();
        assert_eq!((a.state.speaker, s.preamp, s.bands[0].freq, s.bands[0].gain, s.bands[1].q), (1, -6.1, 105.0, 5.5, 1.41));
        assert!(s.bands[2..a.state.shown].iter().all(|b| b.gain == 0.0 && b.freq == 1000.0));
        assert!(a.state.config.speakers[0] == speakers[0] && a.state.config.speakers.len() == speakers.len() && a.state.selected == "Rock" && a.importing.is_none());
    });
    // A new configuration.
    w.choose_import(0, "ParametricEQ.txt", "");
    w.press(Kind::Import, IMPORT);
    w.check("importing filters");
    w.app(|a| assert_eq!((a.state.config.speakers.len(), a.state.speaker().name.as_str(), a.state.title().as_str(), a.state.shown, a.state.speaker().bands[1].gain), (1, "All", "ParametricEQ*", MIN_BANDS, -2.4)));
    // Several speakers can only become a new one.
    w.choose_import(0, "many.txt", "Channel: L\nFilter 1: ON PK Fc 100 Hz Gain 1 dB Q 1\nChannel: RL RR\nGraphicEQ: 20 1; 30 2; 40 3; 50 4; 60 5; 70 6; 80 7; 90 8\n");
    assert_eq!(w.import_says(), ("Equalizer APO commands".into(), "2 'Channel:' commands found. The current configuration will need to be replaced.".into(), true));
    assert!(win::style(w.part(Kind::Import, WAYS + 1)) & WS_DISABLED.0 != 0);
    w.press(Kind::Import, IMPORT);
    w.check("importing channels");
    w.app(|a| assert_eq!(a.state.config.speakers.iter().map(|s| (s.name.as_str(), s.targets.as_str(), s.graphic_eq)).collect::<Vec<_>>(), [("All", "all", false), ("Left", "L", false), ("Left rear Right rear", "RL RR", true)]));
    assert_eq!(w.app(|a| a.state.shown), 8);
    // Nothing useful, and a file for two devices.
    let before = w.app(|a| a.state.config.clone());
    for (text, says) in [("nothing to see here", "No equalization commands were found. There's nothing that can be imported."), ("Device: a\nFilter 1: ON PK Fc 9 Hz\nDevice: b\n", "2 'Device:' commands found. The equalizations of only 1 device can be imported.")] {
        w.choose_import(0, "bad.txt", text);
        let (kind, _, usable) = w.import_says();
        assert_eq!((kind.as_str(), usable), (says, false));
    }
    // Plugins go to the commands.
    w.choose_import(1, "bad.txt", "");
    assert_eq!(w.import_says().0, "There aren't any VST plugins in the selected file.");
    w.choose_import(1, "plugins.txt", "x\nVSTPlugin: Library \"C:\\Some Dir\\a.dll\"\nVSTPlugin: Library b.dll\n");
    assert!(w.import_says().2);
    w.press(Kind::Import, WAYS + 3);
    w.press(Kind::Import, IMPORT);
    assert_eq!(w.app(|a| a.state.commands()), ["".to_string(), "".into(), "VSTPlugin: Library \"C:\\Some Dir\\a.dll\"\r\nVSTPlugin: Library b.dll".into()]);
    assert!(w.app(|a| a.state.config.speakers == before.speakers));
    w.check("importing plugins");
    // Configurations: from their own folder there is nothing to do.
    w.choose_import(2, "Dance.peace", "");
    assert_eq!(w.import_says(), ("Peace-rs configuration".into(), "Can't import the configuration file as you've selected it in the Peace-rs configurations folder.".into(), false));
    let other = w.dir.join("other");
    fs::create_dir_all(&other).unwrap();
    let text = fs::read_to_string(w.dir.join("Dance.peace")).unwrap();
    for (way, name) in [(4, "Rock 01"), (4, "Rock 02"), (5, "Rock")] {
        w.choose_import(2, "other/Rock.peace", &text);
        w.press(Kind::Import, WAYS + way);
        w.press(Kind::Import, IMPORT);
        assert_eq!(w.app(|a| (a.state.selected.clone(), a.state.presets.iter().any(|p| p == name))), (name.to_string(), true));
        assert_eq!(fs::read_to_string(w.dir.join(format!("{name}.peace"))).unwrap(), text);
        w.check(name);
    }
    w.click(id::IMPORT);
    w.press(Kind::Import, CANCEL);
    assert!(w.app(|a| a.panels.is_empty()));
}

#[test]
fn equalizations_of_headphones() {
    use crate::window::{autoeq::autoeq_id::*, commands::command_id};
    let w = Window::open("autoeq");
    let use_as = |usage: usize| { w.pick(Kind::AutoEq, USAGE, usage); w.choose_in(Kind::AutoEq, USAGE); w.press(Kind::AutoEq, USE); };
    let rows = |a: &App| win::send(a.panels.iter().find(|p| p.kind == Kind::AutoEq).unwrap().item(LIST), LVM_GETITEMCOUNT, 0, 0);
    w.click(id::AUTOEQ);
    assert_eq!(w.app(|a| rows(a)), 8853);
    assert!(win::text(w.part(Kind::AutoEq, INFO)).starts_with("8853 headphones equalizations in the list - Peace-rs AutoEQ equalization files version 5.1"));
    // Without headphones there is nothing to use.
    assert!(win::style(w.part(Kind::AutoEq, USE)) & WS_DISABLED.0 != 0);
    let type_in = |id: u16, text: &str| { win::set_text(w.part(Kind::AutoEq, id), text); w.pump(); };
    let name = || w.app(|a| { let p = a.panels.iter().find(|p| p.kind == Kind::AutoEq).unwrap(); p.row(LIST).map(|r| a.headphones.base.as_ref().unwrap().name(r).to_string()) });
    type_in(SEARCH, "sennheiser hd 6");
    assert!(name().unwrap().starts_with("Sennheiser HD 6"), "{:?}", name());
    type_in(INSIDE, "K701");
    let first = name().unwrap();
    assert!(first.contains("K701"));
    let row = w.app(|a| a.panels[0].row(LIST));
    w.press(Kind::AutoEq, NEXT);
    assert!(name().unwrap().contains("K701") && w.app(|a| a.panels[0].row(LIST)) != row);
    w.press(Kind::AutoEq, PREVIOUS);
    assert_eq!(w.app(|a| a.panels[0].row(LIST)), row);
    // The table asks this program for its texts.
    let mut text = [0u16; 100];
    let mut item = LVITEMW { iSubItem: 0, pszText: windows::core::PWSTR(text.as_mut_ptr()), cchTextMax: 100, ..Default::default() };
    let n = win::send(w.part(Kind::AutoEq, LIST), LVM_GETITEMTEXTW, row.unwrap(), &mut item as *mut _ as isize);
    assert_eq!(String::from_utf16_lossy(&text[..n as usize]), first);
    let commands = win::text(w.part(Kind::AutoEq, RESULT));
    assert!(commands.starts_with("Preamp: -") && commands.contains("Filter 1: ON "), "{commands}");
    w.press(Kind::AutoEq, COPY);

    // A new configuration.
    use_as(0);
    w.check("headphones");
    w.app(|a| {
        assert_eq!((a.state.title(), a.state.config.speakers.len()), (format!("{first}*"), 3));
        let s = a.state.speaker();
        assert!(s.preamp < 0.0 && s.bands[0].freq > 0.0 && a.state.config.speakers[1].bands.iter().all(|b| b.gain == 0.0));
        assert!(s.bands[..a.state.shown].windows(2).all(|b| b[1].freq == 0.0 || b[0].freq <= b[1].freq));
    });
    // The window remembers what was chosen. A new first speaker, then in place of it.
    w.click(id::AUTOEQ);
    assert_eq!(name().as_ref(), Some(&first));
    use_as(2);
    w.check("one more speaker");
    w.app(|a| assert!(a.state.config.speakers.len() == 4 && a.state.config.speakers[0].bands == a.state.config.speakers[1].bands));
    w.click(id::AUTOEQ);
    w.pick(Kind::AutoEq, TYPE, 1);
    w.choose_in(Kind::AutoEq, TYPE);
    use_as(1);
    w.check("in place of the first speaker");
    w.app(|a| assert_eq!((a.state.config.speakers.len(), a.state.speaker().bands[..10].iter().map(|b| b.freq).collect::<Vec<_>>()), (4, vec![31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0])));
    // A graphic equalizer needs more sliders than there are.
    w.click(id::AUTOEQ);
    w.pick(Kind::AutoEq, TYPE, 2);
    w.choose_in(Kind::AutoEq, TYPE);
    assert!(win::text(w.part(Kind::AutoEq, RESULT)).contains("GraphicEQ: 20 "));
    let before = w.app(|a| a.state.config.clone());
    use_as(1);
    assert!(w.app(|a| a.state.config == before && a.panels.len() == 1));
    use_as(0);
    w.check("graphic equalizer");
    w.app(|a| assert_eq!((a.state.shown, a.state.speaker().graphic_eq, a.state.config.speakers.len()), (MAX_BANDS, true, 3)));
    // All points: five speakers.
    w.click(id::AUTOEQ);
    w.press(Kind::AutoEq, REDUCE);
    use_as(0);
    w.check("all points");
    w.app(|a| {
        assert_eq!(a.state.config.speakers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["All 1 - 26", "All 27 - 52", "All 53 - 78", "All 79 - 104", "All 105 - 127"]);
        assert!(a.state.shown == 26 && a.state.config.speakers.iter().all(|s| s.targets == "all" && s.graphic_eq));
    });
    // As commands, twice; the window with the commands opens.
    for (usage, count) in [(3, 1), (4, 2)] {
        w.click(id::AUTOEQ);
        use_as(usage);
        let text = win::text(w.part(Kind::Commands, command_id::FIELD + 1));
        assert_eq!((text.matches("Channel: all\r\n").count(), text.matches("GraphicEQ: ").count()), (count, count));
        w.check("commands for headphones");
    }
    // OPRA only has filters.
    w.click(id::AUTOEQ);
    w.pick(Kind::AutoEq, SOURCE, 3);
    w.choose_in(Kind::AutoEq, SOURCE);
    assert!(w.app(|a| rows(a)) > 9000 && name().is_none());
    type_in(SEARCH, "akg");
    assert!(win::text(w.part(Kind::AutoEq, RESULT)).contains("Filter 1: ON "));
    w.press(Kind::AutoEq, CLOSE);
    assert!(w.app(|a| a.headphones.base.is_none()));
}

#[test]
fn the_import_windows_have_room_in_every_language() {
    use crate::window::{autoeq::autoeq_id::LIST, import::import_id::WHAT};
    let w = Window::open("import room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); });
        w.click(id::IMPORT);
        for i in 0..3 {
            w.press(Kind::Import, WHAT + i);
            tight.extend(tight_texts(win::parent(w.part(Kind::Import, WHAT)), &fonts).into_iter().map(|t| format!("{language} import {i}: {t}")));
        }
        w.app(|a| a.close_panel(Kind::Import));
        // Reading the equalizations takes its time, and they are the same in every language.
        w.app(|a| { a.build_autoeq(); });
        tight.extend(tight_texts(win::parent(w.part(Kind::AutoEq, LIST)), &fonts).into_iter().map(|t| format!("{language} headphones: {t}")));
        w.app(|a| a.close_panel(Kind::AutoEq));
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

/// The hearing test from the first message to the equalization it leads to.
#[test]
fn hearing_test() {
    use crate::window::hearing::hearing_id::*;
    let w = Window::open("hearing");
    let dir = w.app(|a| a.state.store.dir.clone());
    let test = |f: &dyn Fn(&crate::window::hearing::Hearing) -> bool| w.app(|a| f(a.hearing.as_ref().unwrap()));
    let open = |kind| w.app(|a| a.panels.iter().any(|p| p.kind == kind));
    let slide = |id: u16, v: f64| {
        let h = w.part(Kind::Hearing, id);
        win::send(h, TBM_SETPOS, 1, (v * 100.0) as isize);
        win::send(win::parent(h), WM_HSCROLL, TB_THUMBTRACK as usize, h.0 as isize);
        w.pump();
    };
    // An equalization would spoil the result, so there is a word about it first, once.
    w.app(|a| a.state.set_gain(3, 4.0, false));
    w.click(id::TEST);
    assert!(open(Kind::Introduction) && !open(Kind::Hearing));
    w.press(Kind::Introduction, UNDERSTOOD);
    w.press(Kind::Introduction, PROCEED);
    assert!(open(Kind::Introduction) && !open(Kind::Hearing));
    w.press(Kind::Introduction, PROCEED);
    assert!(!open(Kind::Introduction) && open(Kind::Hearing));
    assert_eq!(w.app(|a| (a.state.settings.string("GUI test", "Hide Equalized"), a.state.settings.string("GUI test", "Hide Introduction"))), ("1".into(), String::new()));

    // The noise sets the start for all tones, and the tone cannot be changed yet.
    let count = w.app(|a| a.hearing.as_ref().unwrap().test.tones.len());
    slide(NOISE, -40.2);
    assert!(test(&|h| h.test.noise == -40.0 && h.volume() == -40.0));
    slide(TONE, -60.0);
    assert!(test(&|h| h.volume() == -40.0 && h.test.tested(0) == 0));
    assert_eq!(win::text(w.part(Kind::Hearing, NOISE_DB)), "-40 dB");
    w.press(Kind::Hearing, START);
    slide(TONE, -60.3);
    slide(NOISE, -20.0);
    assert!(test(&|h| h.test.noise == -40.0 && h.volume() == -60.5 && h.test.tested(0) == 1));
    // The wheel and keys go one step, however far the slider jumped.
    let tone = w.part(Kind::Hearing, TONE);
    win::send(tone, TBM_SETPOS, 1, -5500);
    for _ in 0..3 { win::send(win::parent(tone), WM_HSCROLL, TB_LINEDOWN as usize, tone.0 as isize); }
    w.pump();
    assert!(test(&|h| h.volume() == -60.0));
    assert_eq!(win::text(w.part(Kind::Hearing, RESULT)), "Both ears*");
    let key = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| w.app(|a| { let h = a.panels.iter().find(|p| p.kind == Kind::Hearing).unwrap().hwnd; a.panel_key(h, k) });
    assert!(key(windows::Win32::UI::Input::KeyboardAndMouse::VK_LEFT) && test(&|h| h.test.current == h.test.tones.len() / 2 - 1 && h.volume() == -40.0));
    slide(TONE, -45.0);
    for _ in 0..count { w.press(Kind::Hearing, HIGHER); }
    assert!(test(&|h| h.test.current == h.test.tones.len() - 1));
    assert!(win::style(w.part(Kind::Hearing, HIGHER)) & WS_DISABLED.0 != 0);
    w.press(Kind::Hearing, STOP);
    assert!(win::style(w.part(Kind::Hearing, NOISE)) & WS_DISABLED.0 != 0, "the noise stays as it was during the test");

    // The curve can be moved and drawn in every way.
    let picture = |id: u16| { let h = w.part(Kind::Hearing, id); win::send(win::parent(h), WM_COMMAND, id as usize, h.0 as isize); w.pump(); };
    picture(UP);
    assert_eq!(w.app(|a| a.state.settings.string("GUI test", "Contour Offset")), "0.5");
    picture(BACK);
    assert_eq!(w.app(|a| a.state.settings.string("GUI test", "Contour Offset")), "0");
    picture(MUTE_TONE);
    assert!(win::style(w.part(Kind::Hearing, UNMUTE_TONE)) & WS_VISIBLE.0 != 0);
    for id in [FINE, SHOW_DIFFERENCE, ON_ZERO] { w.press(Kind::Hearing, id); }
    assert_ne!(win::style(w.part(Kind::Hearing, ON_ZERO)) & WS_VISIBLE.0, 0);
    let plot = w.app(|a| a.hearing_plot().unwrap());
    for (name, whole) in [("whole", true), ("curve", false)] {
        let file = dir.join(format!("{name}.png"));
        crate::graph::save_shown(plot, whole, false, &file).unwrap();
        assert!(std::fs::metadata(&file).unwrap().len() > 1000);
    }
    w.pick(Kind::Hearing, CONTOUR, 6);
    w.choose_in(Kind::Hearing, CONTOUR);

    // Nothing is made of a result that would be lost.
    w.press(Kind::Hearing, USE);
    assert!(win::style(w.part(Kind::UseResult, EACH)) & WS_DISABLED.0 != 0);
    w.press(Kind::UseResult, CREATE);
    assert!(open(Kind::Hearing));
    let file = dir.join("My ears");
    w.answer(&[file.to_str().unwrap()]);
    w.press(Kind::Hearing, SAVE_TEST);
    assert_eq!(win::text(w.part(Kind::Hearing, RESULT)), "Both ears - My ears");
    let saved = w.app(|a| a.hearing.as_ref().unwrap().test.clone());
    assert_eq!(saved.contour, 6);

    // A new test beside the saved one.
    w.answer(&["yes"]);
    w.press(Kind::Hearing, RESET);
    assert!(test(&|h| h.test.tested(0) == 0));
    let file = dir.join("My ears.peacetest");
    w.answer(&[file.to_str().unwrap()]);
    w.press(Kind::Hearing, COMPARE);
    assert_eq!(win::text(w.part(Kind::Hearing, OTHER)), "Both ears - My ears");
    w.press(Kind::Hearing, REMOVE);
    assert_eq!(win::text(w.part(Kind::Hearing, OTHER)), "");
    w.pick(Kind::Hearing, EAR, 1);
    w.choose_in(Kind::Hearing, EAR);
    w.press(Kind::Hearing, START);
    slide(TONE, -70.0);
    w.press(Kind::Hearing, STOP);
    assert_eq!((win::text(w.part(Kind::Hearing, RESULT)), win::text(w.part(Kind::Hearing, OTHER))), ("Left ear*".into(), "Right ear".into()));
    // Closing asks, and without an answer the window stays.
    win::send(win::parent(tone), WM_CLOSE, 0, 0);
    w.pump();
    assert!(open(Kind::Hearing));
    w.answer(&["yes", file.to_str().unwrap()]);
    w.press(Kind::Hearing, LOAD);
    assert!(w.app(|a| a.hearing.as_ref().unwrap().test == saved));
    w.answer(&[dir.join("peace.ini").to_str().unwrap()]);
    w.press(Kind::Hearing, LOAD);
    assert!(w.app(|a| a.hearing.as_ref().unwrap().test == saved), "a file without a test changes nothing");

    // From the result to a configuration.
    w.press(Kind::Hearing, USE);
    win::set_text(w.part(Kind::UseResult, HIGH), "3000");
    win::send(win::parent(w.part(Kind::UseResult, HIGH)), WM_COMMAND, HIGH as usize | (EN_KILLFOCUS as usize) << 16, 0);
    w.pump();
    w.press(Kind::UseResult, PEAKS);
    w.answer(&["yes"]);
    w.press(Kind::UseResult, CREATE);
    w.check("equalization from the hearing test");
    w.app(|a| {
        assert!(a.panels.is_empty() && a.hearing.is_none());
        assert_eq!((a.state.title(), a.state.config.speakers.len(), a.state.speaker().graphic_eq), ("My ears*".into(), 1, false));
        let bands = &a.state.speaker().bands[..count];
        assert_eq!(bands.iter().map(|b| b.freq).collect::<Vec<_>>(), saved.tones.iter().map(|t| t.freq).collect::<Vec<_>>());
        assert!(bands.iter().any(|b| b.gain > 0.0) && bands.iter().any(|b| b.gain < 0.0) && bands.iter().all(|b| b.gain == 0.0 || (200.0..=3000.0).contains(&b.freq)));
    });
}

/// No text of the hearing test touches its neighbour.
#[test]
fn the_hearing_test_has_room_in_every_language() {
    use crate::window::hearing::hearing_id::*;
    let w = Window::open("hearing room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); });
        let mut look = |what: &str, kind, id| tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {what}: {t}")));
        w.app(|a| a.state.set_gain(3, 4.0, false));
        w.click(id::TEST);
        look("equalized", Kind::Introduction, PROCEED);
        w.press(Kind::Introduction, PROCEED);
        look("introduction", Kind::Introduction, PROCEED);
        w.press(Kind::Introduction, PROCEED);
        w.press(Kind::Hearing, SHOW_DIFFERENCE);
        w.pick(Kind::Hearing, EAR, 1);
        w.choose_in(Kind::Hearing, EAR);
        look("test", Kind::Hearing, START);
        w.press(Kind::Hearing, USE);
        w.press(Kind::UseResult, PEAKS);
        look("use", Kind::UseResult, CREATE);
        w.press(Kind::UseResult, GRAPHIC);
        w.app(|a| a.close_panel(Kind::Hearing));
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

/// Thousands of random clicks and values: the window always shows its state,
/// and at the end the files hold exactly that state.
#[test]
fn random_use() {
    let mut w = Window::open("random");
    let mut seed = 20260521u64;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    const BUTTONS: [u16; 28] = [
        id::SWITCH_ON, id::SWITCH_OFF, id::SPEAKER_ON, id::SPEAKER_OFF, id::FLATTEN, id::UP, id::DOWN, id::LEFT, id::RIGHT, id::EXPAND, id::COMPRESS, id::SET1, id::SET2, id::SET3, id::SET4,
        id::GEQ_OFF, id::GEQ_ON, id::DELAY_UNIT, id::MORE, id::LESS, id::BAND_LEFT, id::BAND_RIGHT, id::SPEAKER_TOGGLE, id::SPEAKER_REMOVE, id::SPEAKER_COPY, id::SPEAKER_PASTE, id::WIDE_LIST, id::SETTINGS,
    ];
    let names = w.app(|a| a.state.presets.clone());
    for step in 0..1500 {
        let shown = w.app(|a| a.state.shown);
        let i = next(shown);
        let after = match next(12) {
            0..=4 => {
                let b = BUTTONS[next(BUTTONS.len())];
                w.answer(&[["yes", "no"][next(2)]]);
                w.click(b);
                format!("button {b}")
            }
            5 | 6 => {
                w.slide(band(i, id::SLIDER), next(6001) as i32 - 3000, TB_ENDTRACK);
                format!("slider {i}")
            }
            7 | 8 => {
                let (part, typed) = ([id::FREQ, id::GAIN, id::Q][next(3)], ["0", "-3.25", "17", "1000000", "-1", "0.001", "x", "1,5"][next(8)]);
                w.enter(band(i, part), typed);
                format!("{typed} in part {part} of {i}")
            }
            9 => {
                let f = next(Filter::ALL.len() + 1);
                w.app(|a| { a.select_band(Some(i)); a.choose_filter_of(i, f) });
                format!("filter {f} for {i}")
            }
            10 => {
                let s = next(w.app(|a| a.state.config.speakers.len()));
                w.speaker(s);
                format!("speaker {s}")
            }
            _ => {
                let name = &names[next(names.len())];
                w.answer(&["yes"]);
                w.choose(name);
                name.clone()
            }
        };
        w.check(&format!("step {step}: {after}"));
    }
    let (config, on, muted) = w.app(|a| (a.state.config.clone(), a.state.on, a.state.muted));
    w.close();
    let expected = if muted { apo::build_mute("") } else if !on { apo::build_off("") } else { apo::build(&config, "", false) };
    assert_eq!(w.read("peace.txt"), expected);
    assert_eq!(w.expected(LAST), apo::build(&config, "", false));
    // No preset was touched.
    for f in presets(Path::new(PRESETS)) { assert!(fs::read(&f).unwrap() == fs::read(w.dir.join(f.file_name().unwrap())).unwrap()); }
}

fn count_children(h: HWND) -> usize {
    // SAFETY: plain window calls.
    unsafe { std::iter::successors(GetWindow(h, GW_CHILD).ok(), |c| GetWindow(*c, GW_HWNDNEXT).ok()).count() }
}

#[test]
fn nothing_leaks() {
    // SAFETY: plain calls about this process.
    let objects = || unsafe { (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS)) };
    let _alone = ALONE.write().unwrap_or_else(|e| e.into_inner());
    let w = Window::open_alone("leak");
    w.app(|a| a.rebuild());
    let before = objects();
    let children = w.app(|a| a.controls.len());
    let start = Instant::now();
    for i in 0..100 { w.click(if i % 2 == 0 { id::MORE } else { id::LESS }); }
    println!("one slider more or less takes {:?}", start.elapsed() / 100);
    let start = Instant::now();
    for _ in 0..20 { w.click(id::SMALL); }
    println!("changing the view takes {:?}", start.elapsed() / 20);
    // The delay field is the only one that is replaced each time.
    let after = objects();
    assert_eq!(count_children(w.h), children);
    // One lost object per change would be more than 120.
    assert!(after.0 < before.0 + 10 && after.1 < before.1 + 10, "{before:?} -> {after:?}");
    let start = Instant::now();
    for i in 0..40 {
        w.answer(&["yes"]);
        w.choose(["Vocal", "Rock"][i % 2]);
    }
    assert_eq!(w.app(|a| a.state.title()), "Rock");
    println!("choosing a configuration takes {:?}", start.elapsed() / 40);
}

#[test]
fn the_level_bar_only_paints_changes() {
    let w = Window::open("level");
    w.app(|a| a.audio.tell(crate::audio::Command::Bars(0, 0, 0)));
    std::thread::sleep(Duration::from_millis(50));
    let bar = w.item(id::METER);
    let paints = || win::send(bar, PBM_GETSTEP, 0, 0);
    win::send(bar, level::LENGTH, 100, 0);
    let before = paints();
    for _ in 0..50 { win::send(bar, level::LENGTH, 100, 0); }
    assert_eq!(paints(), before);
    win::send(bar, level::LENGTH, 101, 0);
    assert_eq!((paints(), win::send(bar, PBM_GETPOS, 0, 0)), (before + 1, 101));
}

#[test]
fn every_language_and_view_opens() {
    for (language, _) in crate::lang::LANGUAGES {
        let mut w = Window::open("language");
        w.close();
        w.start(language);
        w.check(language);
        for _ in 0..2 {
            w.click(id::WIDE_LIST);
            let bar = w.item(id::METER);
            assert_eq!(win::send(bar, PBM_GETRANGE, 0, 0), win::client(bar).right as isize);
            let [text, switch] = [id::EXPLANATION, id::SWITCH_ON].map(|i| win::window_rect(w.item(i)));
            assert!(text.right <= switch.left + 60, "{language}");
        }
        w.click(id::SMALL);
        assert!(!w.app(|a| a.items.contains_key(&BANDS)), "{language}");
        w.choose("Vocal");
        w.click(id::SMALL);
        w.check(language);
        // A hint must not fail for any control.
        w.app(|a| for i in a.items.keys() { a.tip_text(*i); });
    }
}

/// Every control that Peace shows is there, in the same place and size.
#[test]
fn the_window_is_the_one_of_peace() {
    let mut w = Window::open("same");
    w.close();
    w.start("Russian UTF8");
    w.app(|a| { a.state.shown = 13; a.rebuild(); });
    let origin = { let mut p = POINT::default(); unsafe { let _ = windows::Win32::Graphics::Gdi::ClientToScreen(w.h, &mut p); } p };
    let mut ours: Vec<(String, [i32; 4])> = w.app(|a| a.controls.iter().map(|c| c.1).filter(|h| win::style(*h) & WS_VISIBLE.0 != 0).map(|h| {
        let mut class = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut class) } as usize;
        let r = win::window_rect(h);
        let class = String::from_utf16_lossy(&class[..n]).to_lowercase().replace("peacerslevel", "msctls_progress32");
        (class, [r.left - origin.x, r.top - origin.y, r.right - r.left, r.bottom - r.top])
    }).collect());
    // Only the link that finds out why nothing changes is new.
    let link = win::area_in(w.h, w.item(id::NO_EFFECT));
    ours.retain(|(_, q)| *q != [link.left, link.top, link.right - link.left, link.bottom - link.top]);
    let size = win::client(w.h);
    let mut missing = Vec::new();
    // Left out on purpose: the link for donations and the pictures beside it.
    let left_out = |l: &str| l.ends_with("с помощью пожертвования") || l.starts_with("static\t557\t618\t103\t14");
    for line in include_str!("../tests/fixtures/peace-window.tsv").lines().filter(|l| !l.starts_with('#') && !left_out(l)) {
        let v: Vec<&str> = line.split('\t').collect();
        let p: Vec<i32> = v[1..5].iter().map(|n| n.parse().unwrap()).collect();
        if v[0] == "window" {
            assert_eq!([size.right, size.bottom], p[2..4]);
            continue;
        }
        // The version of Windows decides the width of texts and of the small arrows.
        // Two texts are moved on purpose: in Peace one touches the "50%" behind it, the other runs under a slider.
        let moved = if line.ends_with("Индикатор пиковых значений") { 12 } else if line.ends_with("Уровень -30 dB") { 4 } else { 2 };
        // The translator is thanked in the README instead of the first line of the window.
        let shorter = line.contains("Пользовательский интерфейс");
        // Peace has no Russian for this one.
        let longer = line.ends_with("On taskbar");
        let same = |q: &[i32; 4]| q[1] == p[1] && q[3] == p[3] && (q[0] - p[0]).abs() <= moved && ((q[2] - p[2]).abs() <= 4 || shorter && q[2] < p[2] || longer && q[2] > p[2]);
        match ours.iter().position(|(class, q)| class == v[0] && same(q)) {
            Some(i) => { ours.swap_remove(i); }
            None => missing.push(line),
        }
    }
    assert!(missing.is_empty() && ours.is_empty(), "missing: {missing:#?}\nadditional: {ours:#?}");
}

/// Every knob and switch reaches the configuration and comes back from its file.
#[test]
fn effects() {
    use crate::window::effects::effect_id::*;
    let w = Window::open("effects");
    // What a configuration does after it was stored and read again.
    let stored = |w: &Window| preset::read(&preset::write(&w.app(|a| a.state.config.clone())), &Limits::default());
    let written = |w: &Window| apo::build(&stored(w), "", false);
    let plain = written(&w);
    w.click(id::EFFECTS);
    w.pump();
    assert_eq!(written(&w), plain, "opening the window changed something");
    // Knobs that need another one come after it.
    for knob in WHEN..=STAGE {
        let before = written(&w);
        w.turn(Kind::Effects, knob, if knob == DAMPEN_LEFT || knob == DAMPEN_RIGHT || knob == CROSSFEED { -30 } else { 30 });
        // These three only matter together with another setting, or only in the file.
        if ![WHEN, SPATIAL_SETUP, STAGE].contains(&knob) { assert_ne!(written(&w), before, "knob {knob} does nothing"); }
    }
    let all = w.app(|a| a.state.config.effects.clone());
    assert_eq!((all.stereo_balance, all.stereo_amplifying, all.crossfeed, all.bass_gain, all.echo_count, all.stereo_shift), (0.3, 1.3, 0.85, 3.0, 3.0, 0.016));
    assert_eq!((all.upmix, all.downmix_51, all.downmix_71, all.reverse), (2.0, 1.0, 0.0, 1.0));
    assert_eq!(stored(&w).effects, all);
    assert!(!w.item(id::EFFECTS_ON).is_invalid());
    // Off and on again with Ctrl.
    let bass = w.part(Kind::Effects, BASS);
    for expected in [0.0, 3.0] {
        win::send(bass, WM_LBUTTONDOWN, 9, 0);
        win::send(bass, WM_LBUTTONUP, 8, 0);
        w.pump();
        assert_eq!(w.app(|a| a.state.config.effects.bass_gain), expected);
        let enabled = win::style(w.part(Kind::Effects, BASS_FREQ)) & WS_DISABLED.0 == 0;
        assert_eq!(enabled, expected != 0.0);
    }
    // The table of channels.
    let cell = |row: u16, column: u16| win::send(win::parent(bass), WM_COMMAND, (TABLE + row * 8 + column) as usize, 0);
    cell(0, 0);
    cell(0, 1);
    win::send(win::parent(bass), WM_COMMAND, MUTE as usize + 2, 0);
    w.pump();
    assert_eq!(w.app(|a| (a.state.config.effects.routing.clone(), a.state.config.effects.muting.clone())), ("L=0.500*L+0.500*R".into(), "C".into()));
    w.press(Kind::Effects, DETAILS);
    assert_eq!(win::text(w.part(Kind::Routing, TABLE + 1)), "0.500");
    win::set_text(w.part(Kind::Routing, TABLE + 1), "-6 dB");
    w.press(Kind::Routing, SAVE);
    assert_eq!(w.app(|a| a.state.config.effects.routing.clone()), "L=0.500*L+-6.0dB*R");
    assert!(w.app(|a| !a.panels.iter().any(|p| p.kind == Kind::Routing)));
    w.press(Kind::Effects, CLEAR);
    w.press(Kind::Effects, RESET);
    assert_eq!(written(&w), plain, "reset leaves something behind");
    // The X closes the window, and what it opened.
    w.press(Kind::Effects, SURROUND);
    win::send(win::parent(bass), WM_CLOSE, 0, 0);
    w.pump();
    assert!(w.app(|a| a.panels.is_empty()));
}

#[test]
fn surround_and_upmix() {
    use crate::window::effects::effect_id::*;
    let w = Window::open("surround");
    w.click(id::EFFECTS);
    w.press(Kind::Effects, SURROUND);
    w.press(Kind::Effects, FILL);
    let defaults = w.app(|a| a.state.config.surround.clone());
    assert_eq!((defaults.side_delay, defaults.rear_delay), ([11.0, 10.0, 9.0, 11.0, 12.0, 10.0, 9.0, 8.0], [15.0, 14.0, 15.0, 16.0, 17.0, 18.0, 17.0, 16.0]));
    for knob in SURROUND_ON..=REAR_WIDTH { w.turn(Kind::Surround, knob, 10); }
    let s = w.app(|a| a.state.config.surround.clone());
    assert_eq!((s.on, s.way, s.front_delay, s.sub_delay, s.bass_freq, s.width), (1.0, 0.0, 10.0, 9.0, 450.0, [0.1, 0.5, 0.7]));
    let slider = w.part(Kind::Surround, DELAYS + 9);
    win::send(slider, TBM_SETPOS, 1, 200 - 125);
    win::send(win::parent(slider), WM_VSCROLL, SB_THUMBTRACK.0 as usize, slider.0 as isize);
    w.pump();
    assert_eq!((w.app(|a| a.state.config.surround.side_delay[1]), win::text(w.part(Kind::Surround, DELAY_FIELDS + 9))), (12.5, "12.5".into()));
    w.press(Kind::Surround, RESET);
    assert_eq!(w.app(|a| a.state.config.surround.clone()), peace_core::model::Surround { on: 1.0, ..defaults });

    w.turn(Kind::Upmix, FILL_ON, 0);
    let list = w.part(Kind::Upmix, FILL_TYPE);
    win::send(list, CB_SETCURSEL, 2, 0);
    win::send(win::parent(list), WM_COMMAND, FILL_TYPE as usize | (CBN_SELCHANGE as usize) << 16, list.0 as isize);
    w.pump();
    for knob in FILL_WAY..=LEFT_RIGHT { w.turn(Kind::Upmix, knob, -10); }
    let u = w.app(|a| a.state.config.upmix.clone());
    assert_eq!((u.on, u.way, u.speakers, u.bass_redirect, u.front_rear, u.left_right), (1.0, 1.0, 1.0, 0.9, -1.0, -1.0));
    // Another configuration shows its own effects.
    w.answer(&["no"]);
    w.choose("Vocal");
    assert_eq!(win::text(w.part(Kind::Surround, DELAY_FIELDS + 9)), "10");
}

#[test]
fn effects_in_the_main_window() {
    use crate::window::effects::effect_id::*;
    let mut w = Window::open("rows");
    let height = win::client(w.h).bottom;
    w.click(id::EFFECTS);
    for row in [BALANCE_ROW, BASS_ROW, TREBLE_ROW] { w.press(Kind::Effects, row); }
    assert_eq!(win::client(w.h).bottom, height + 3 * 28);
    w.enter(id::BALANCE, "0.5");
    w.enter(id::BASS, "99");
    w.slide(id::TREBLE_SLIDER, -350, SB_THUMBTRACK.0 as u32);
    let e = w.app(|a| a.state.config.effects.clone());
    assert_eq!((e.stereo_balance, e.bass_gain, e.treble_gain), (0.25, 20.0, -3.5));
    assert_eq!((w.text(id::BASS), w.text(id::TREBLE)), ("20".into(), "-3.5".into()));
    w.check("rows");
    w.close();
    w.start("English");
    assert_eq!((w.text(id::BALANCE), win::client(w.h).bottom), ("0.5".into(), height + 3 * 28));
}

/// Tells a window what one of its lists or menus would.
fn notify(control: HWND, code: u32) {
    // SAFETY: plain window call.
    let id = unsafe { GetDlgCtrlID(control) } as u16;
    win::send(win::parent(control), WM_COMMAND, id as usize | (code as usize) << 16, control.0 as isize);
}

#[test]
fn own_commands() {
    use crate::window::commands::command_id::*;
    let w = Window::open("commands");
    let output = |w: &Window| { w.app(|a| a.state.send()); let mut last = String::new(); for _ in 0..100 { std::thread::sleep(Duration::from_millis(10)); let now = w.read("peace.txt"); if now == last { break; } last = now; } last };
    let plain = output(&w);
    w.click(id::COMMANDS);
    // An example goes to where the cursor is.
    let list = w.part(Kind::Commands, EXAMPLES);
    assert_eq!(win::send(list, LB_GETCOUNT, 0, 0), 12);
    win::send(list, LB_SETCURSEL, 0, 0);
    w.answer(&["yes"]);
    notify(list, LBN_SELCHANGE);
    w.pump();
    assert_eq!(win::text(w.part(Kind::Commands, FIELD)), "Copy: L2=L\r\nCopy: R2=R");
    win::set_text(w.part(Kind::Commands, FIELD + 2), "  Preamp: -1 dB\r\n\r\n");
    // Trying out stores nothing.
    w.press(Kind::Commands, TEST);
    assert_eq!(output(&w), format!("Copy: L2=L\r\nCopy: R2=R\r\n{plain}Preamp: -1 dB\r\n"));
    assert!(w.app(|a| !a.state.changed && !a.state.has_commands()));
    w.press(Kind::Commands, PANIC);
    assert!(output(&w).starts_with("Channel: All\r\nPreamp: -30 dB\r\nDevice: all\r\n"));
    w.press(Kind::Commands, RESET);
    assert_eq!((output(&w), win::text(w.part(Kind::Commands, FIELD))), (plain.clone(), String::new()));
    assert!(plain.ends_with(&win::text(w.part(Kind::Commands, PROGRAM))) && plain.starts_with(&win::text(w.part(Kind::Commands, DEVICE))));
    // Closing the window ends the trial.
    win::set_text(w.part(Kind::Commands, FIELD + 1), "Delay: 5 ms");
    w.press(Kind::Commands, TEST);
    w.press(Kind::Commands, CANCEL);
    assert_eq!(output(&w), plain);
    w.click(id::COMMANDS);
    win::set_text(w.part(Kind::Commands, FIELD + 1), "Delay: 5 ms");
    w.press(Kind::Commands, SAVE);
    assert!(output(&w).starts_with("Device: all\r\nDelay: 5 ms\r\n"));
    assert!(w.app(|a| a.state.changed && a.state.has_commands() && a.panels.is_empty()));
    assert_eq!(w.app(|a| preset::read(&preset::write(&a.state.config), &Limits::default()).commands_after_device), "Delay: 5 ms");
    // Another size moves the controls and is remembered.
    w.click(id::COMMANDS_ON);
    assert_eq!(win::text(w.part(Kind::Commands, FIELD + 1)), "Delay: 5 ms");
    let window = win::parent(w.part(Kind::Commands, FIELD));
    unsafe { SetWindowPos(window, None, 0, 0, 1000, 700, SWP_NOMOVE | SWP_NOZORDER).unwrap(); }
    w.pump();
    let (inner, button) = (win::client(window), win::window_rect(w.part(Kind::Commands, PANIC)));
    assert_eq!(win::window_rect(window).right - button.right, 5 + (1000 - inner.right) / 2);
    w.press(Kind::Commands, CANCEL);
    assert!(w.read("peace.ini").contains(&format!("Commands Window Width={}", inner.right)));
}

#[test]
fn predefined_configurations() {
    use crate::window::extras::extra_id::*;
    let w = Window::open("predefined");
    fs::remove_file(w.dir.join("Vocal.peace")).unwrap();
    w.app(|a| a.state.presets.retain(|p| p != "Vocal"));
    let choose = |name: &str| {
        w.click(id::PREDEFINED);
        let list = w.part(Kind::Predefined, LIST);
        let text: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let i = win::send(list, LB_FINDSTRINGEXACT, usize::MAX, text.as_ptr() as isize);
        assert!(i >= 0 && win::send(list, LB_GETCOUNT, 0, 0) > 80);
        win::send(list, LB_SETCURSEL, i as usize, 0);
        notify(list, LBN_SELCHANGE);
        w.pump();
    };
    choose("Vocal");
    assert!(w.app(|a| a.panels.is_empty() && a.state.presets.contains(&"Vocal".into())));
    let original = fs::read(w.dir.join("Vocal.peace")).unwrap();
    // Existing ones are only replaced after a question.
    for (answer, same) in [("no", false), ("yes", true)] {
        fs::write(w.dir.join("Vocal.peace"), "mine").unwrap();
        w.answer(&[answer]);
        choose("Vocal");
        assert_eq!(fs::read(w.dir.join("Vocal.peace")).unwrap() == original, same);
    }
}

#[test]
fn shortcuts() {
    use crate::window::extras::extra_id::*;
    let w = Window::open("shortcut");
    w.click(id::SHORTCUT);
    let enabled = |id| win::style(w.part(Kind::Shortcut, id)) & WS_DISABLED.0 == 0;
    assert!(enabled(PRESET) && !enabled(REMOVE));
    w.press(Kind::Shortcut, CREATE);
    // The texts in these files are UTF-16; without the zeros plain ones can be read.
    let link = |name: &str| String::from_utf8_lossy(&fs::read(w.dir.join(name)).unwrap().into_iter().filter(|b| *b != 0).collect::<Vec<_>>()).into_owned();
    assert!(link("Peace-rs - Rock.lnk").contains("\"Rock\" \"start\" \"stay\" --config-dir"));
    w.click(id::SHORTCUT);
    w.press(Kind::Shortcut, STARTUP);
    assert!(!enabled(PRESET) && enabled(REMOVE));
    w.press(Kind::Shortcut, CREATE);
    assert!(link("Peace-rs.lnk").contains("\"\" \"start\" \"hide\""));
    w.click(id::SHORTCUT);
    w.press(Kind::Shortcut, STARTUP);
    w.press(Kind::Shortcut, REMOVE);
    assert!(!w.dir.join("Peace-rs.lnk").exists());
}

#[test]
fn exporting() {
    use crate::window::extras::extra_id::*;
    let w = Window::open("export");
    w.click(id::EXPORT);
    let file = w.dir.join("curve");
    w.answer(&[&file.to_string_lossy()]);
    w.press(Kind::Export, FILE);
    w.press(Kind::Export, EXPORT);
    assert!(w.read("curve.txt").starts_with("FilterCurve:f0=\"10\""));
    let version = w.part(Kind::Export, VERSION);
    win::send(version, CB_SETCURSEL, 1, 0);
    notify(version, CBN_SELCHANGE);
    w.pump();
    w.press(Kind::Export, EXPORT);
    assert!(w.read("curve.xml").contains("<curve name=\"curve\">"));
    assert!(w.read("peace.ini").contains("Audacity Version=1"));
}

/// The window reacts to a second start with a configuration.
#[test]
fn a_second_start() {
    let w = Window::open("second");
    let data: Vec<u16> = [0].into_iter().chain("Vocal".encode_utf16()).collect();
    let ask = |number: usize| {
        let copy = windows::Win32::System::DataExchange::COPYDATASTRUCT { dwData: number, cbData: data.len() as u32 * 2, lpData: data.as_ptr() as _ };
        win::send(w.h, WM_COPYDATA, 0, &copy as *const _ as isize)
    };
    assert_eq!((ask(7), w.app(|a| a.state.title())), (0, "Rock".into()));
    assert_eq!((ask(0x5045_4143), w.app(|a| a.state.title())), (1, "Vocal".into()));
}

#[test]
fn hotkeys() {
    use crate::{hotkey::Action, window::keys::key_id::*};
    let w = Window::open("hotkeys");
    let line = |i: usize| { let h = w.item(id::PRESETS); let mut b = [0u16; 100]; let n = win::send(h, LB_GETTEXT, i, b.as_mut_ptr() as isize); String::from_utf16_lossy(&b[..n as usize]) };
    let rock = w.app(|a| a.state.presets.iter().position(|p| p == "Rock").unwrap());
    w.click(id::HOTKEY);
    let list = w.part(Kind::Hotkey, KEY);
    assert_eq!(win::send(list, CB_GETCOUNT, 0, 0), 74);
    let f1 = crate::hotkey::KEYS.iter().position(|k| k.0 == "F1").unwrap() + 1;
    win::send(list, CB_SETCURSEL, f1, 0);
    w.press(Kind::Hotkey, SAVE);
    assert_eq!((line(rock), w.app(|a| a.state.store.key("Rock"))), ("Rock <F1>".into(), Some("F1".into())));
    assert_eq!(w.app(|a| a.hotkeys.wanted.clone()), [("^!{F1}".to_string(), Action::Preset("Rock".into()))]);
    // The key reaches the configuration, and nothing happens when that one is active already.
    w.app(|a| a.activate("Vocal"));
    for _ in 0..2 { win::send(w.h, WM_HOTKEY, 1, 0); }
    assert_eq!(w.app(|a| a.state.title()), "Rock");
    win::send(w.h, WM_HOTKEY, 99, 0);
    // It stays with its file when the values are saved under another name.
    w.answer(&["Copy"]);
    w.click(id::SAVE);
    assert_eq!(w.app(|a| (a.state.store.key("Copy"), a.state.store.key("Rock"))), (None, Some("F1".into())));
    w.app(|a| a.activate("Rock"));
    w.click(id::HOTKEY);
    win::send(w.part(Kind::Hotkey, KEY), CB_SETCURSEL, 0, 0);
    w.press(Kind::Hotkey, SAVE);
    assert_eq!((line(rock + 1).contains('<'), w.app(|a| (a.state.store.key("Rock"), a.hotkeys.wanted.len()))), (false, (None, 0)));
}

#[test]
fn keys_from_the_settings() {
    let mut w = Window::open("keys");
    w.close();
    let keys = [("On/Off", 1), ("Mute", 2), ("Pre Amplifying Up", 3), ("Pre Amplifying Down", 4), ("Balance Right", 5), ("Balance Left", 6)].map(|(k, n)| format!("{k} Hotkey=^!{n}\r\n")).concat();
    fs::write(w.dir.join("peace.ini"), format!("[General]\r\nSelected Configuration=Rock\r\n{keys}Sliders Keys Reset HotKey=0\r\nPre Amplifying Hotkey Step=2\r\nShow Pre Amplifying Slider=1\r\n[Sliders Keys]\r\nKey Slider 2={{F5}}\r\n")).unwrap();
    w.start("English");
    let key = |text: &str| { let n = w.app(|a| a.hotkeys.wanted.iter().position(|k| k.0 == text)).unwrap_or_else(|| panic!("{text}")); win::send(w.h, WM_HOTKEY, n + 1, 0); };
    let state = |f: fn(&crate::state::State) -> f64| w.app(|a| f(&a.state));
    let on = state(|s| s.on as u8 as f64);
    key("^!1");
    assert_ne!(state(|s| s.on as u8 as f64), on);
    key("^!2");
    assert_eq!(state(|s| s.muted as u8 as f64), 1.0);
    key("^!2");
    let before = state(|s| s.speaker().preamp);
    key("^!3");
    assert_eq!(state(|s| s.speaker().preamp), before + 2.0);
    // The slider appears beside the change.
    assert_eq!(win::text(w.part(Kind::TrayVolume, crate::window::volume::volume_id::DB)), format!("{} dB", before + 2.0));
    key("^!4");
    assert_eq!(state(|s| s.speaker().preamp), before);
    key("^!5");
    assert_eq!(state(|s| s.config.effects.stereo_balance), 0.05);
    assert_eq!(win::text(w.part(Kind::Balance, crate::window::volume::volume_id::BALANCE)), "Stereo balance 0.1");
    for _ in 0..2 { key("^!6"); }
    assert_eq!(state(|s| s.config.effects.stereo_balance), -0.05);
    let gain = state(|s| s.speaker().bands[2].gain);
    key("^!{F5}");
    assert_eq!(state(|s| s.speaker().bands[2].gain), gain + 1.0);
    for _ in 0..3 { key("+^!{F5}"); }
    assert_eq!(state(|s| s.speaker().bands[2].gain), gain - 2.0);
    key("^!0");
    assert_eq!(state(|s| s.speaker().bands[2].gain), 0.0);
    // The small windows go away by themselves.
    for timer in [5, 6] { win::send(w.h, WM_TIMER, timer, 0); }
    assert!(w.app(|a| a.panels.is_empty()));
}

/// A key nobody has on their keyboard, taken for a moment.
#[test]
fn windows_reports_keys() {
    use crate::hotkey::{Action, Hotkeys};
    let w = Window::open("report");
    let wanted = vec![("+^!{F23}".to_string(), Action::Mute)];
    let mut first = Hotkeys { live: true, ..Default::default() };
    first.set(w.h, wanted.clone());
    assert!(first.refused.is_empty());
    let other = Window::open("report2");
    let mut second = Hotkeys { live: true, ..Default::default() };
    second.set(other.h, wanted.clone());
    assert_eq!(second.refused, ["+^!{F23}"]);
    first.set(w.h, Vec::new());
    second.take(other.h);
    assert!(second.refused.is_empty());
    second.release(other.h);
}

#[test]
fn detached_pre_amplifying() {
    use crate::window::volume::volume_id::*;
    let mut w = Window::open("detached");
    w.click(id::DETACH);
    let slider = w.part(Kind::Volume, SLIDER);
    let shown = |id| win::style(w.item(id)) & WS_VISIBLE.0 != 0;
    assert_eq!((shown(id::DETACH), shown(id::ATTACH)), (false, true));
    win::send(slider, TBM_SETPOS, 1, -450);
    win::send(win::parent(slider), WM_HSCROLL, TB_ENDTRACK as usize, slider.0 as isize);
    w.pump();
    assert_eq!((w.app(|a| a.state.speaker().preamp), win::text(w.item(id::PREAMP))), (-4.5, "-4.5".into()));
    // Both sliders follow each other.
    w.enter(id::PREAMP, "3");
    assert_eq!(win::send(slider, WM_USER, 0, 0), 300);
    w.press(Kind::Volume, MUTE);
    assert!(w.app(|a| a.state.muted) && win::style(slider) & WS_DISABLED.0 != 0);
    w.press(Kind::Volume, MUTE);
    assert!(w.read("peace.ini").contains("Volume Show=1"));
    w.press(Kind::Volume, CLOSE);
    assert!(w.app(|a| a.panels.is_empty()) && w.read("peace.ini").contains("Volume Show=0"));
    // Upright it has zero in the middle as well, and up is louder.
    w.close();
    fs::write(w.dir.join("peace.ini"), "[General]\r\nVolume Orientation=1\r\nVolume Width=400\r\n").unwrap();
    w.start("English");
    w.click(id::DETACH);
    let slider = w.part(Kind::Volume, SLIDER);
    let inner = win::client(win::parent(slider));
    assert_eq!((inner.right, inner.bottom), (28, 400));
    win::send(slider, TBM_SETPOS, 1, -600);
    win::send(win::parent(slider), WM_VSCROLL, TB_ENDTRACK as usize, slider.0 as isize);
    w.pump();
    assert_eq!(w.app(|a| a.state.speaker().preamp), 6.0);
}

#[test]
fn tray_menu_choices() {
    use crate::window::tray::Item;
    let mut w = Window::open("tray");
    let choose = |item| w.app(|a| a.tray_choice(item));
    choose(Item::Mute);
    choose(Item::Switch);
    assert!(w.app(|a| a.state.muted && !a.state.on));
    choose(Item::Effects);
    choose(Item::Preamp);
    assert_eq!(w.app(|a| a.panels.iter().map(|p| p.kind).collect::<Vec<_>>()), [Kind::Effects, Kind::TrayVolume]);
    for text in ["Hide interfaces=0", "Hide interfaces=1"] {
        choose(Item::KeepWindows);
        assert!(w.read("peace.ini").contains(text));
    }
    choose(Item::Startup);
    assert!(w.dir.join("Peace-rs.lnk").exists());
    choose(Item::Startup);
    assert!(!w.dir.join("Peace-rs.lnk").exists());
    w.answer(&["yes"]);
    choose(Item::Positions);
    choose(Item::Exit);
    win::send(w.h, WM_NULL, 0, 0);
    assert!(with(w.h, |_| ()).is_none());
    w.start("English");
}

#[test]
fn saving_with_all_details() {
    use crate::window::keys::key_id::*;
    let w = Window::open("details");
    w.click(id::SAVE);
    let p = |id| w.part(Kind::Save, id);
    assert_eq!(win::text(p(NAME)), "Rock");
    win::set_text(p(NAME), " Loud ");
    win::set_text(p(NUMBER), "42");
    win::set_text(p(NOTES), "First\r\nSecond");
    win::set_text(p(PAGE), "https://example.org");
    win::send(p(KEY), CB_SETCURSEL, 1, 0);
    notify(p(ICONS + 3), STN_CLICKED);
    w.pump();
    w.press(Kind::Save, SAVE);
    let c = w.app(|a| { assert!(a.panels.is_empty()); a.state.store.load("Loud", &a.state.limits).unwrap() });
    assert_eq!((c.id.as_str(), c.description.as_str(), c.web_page.as_str(), c.icon, c.hotkey.as_str()), ("42", "First|Second", "https://example.org", 3.0, "a"));
    assert_eq!(w.app(|a| (a.state.title(), a.hotkeys.wanted.len())), ("Loud".into(), 1));
    // A name that exists is only used after a question.
    for (answer, open) in [("no", true), ("yes", false)] {
        if !w.app(|a| a.panels.iter().any(|p| p.kind == Kind::Save)) { w.answer(&[]); w.click(id::SAVE); }
        win::set_text(p(NAME), "Vocal");
        w.answer(&[answer]);
        w.press(Kind::Save, SAVE);
        assert_eq!(w.app(|a| a.panels.iter().any(|p| p.kind == Kind::Save)), open, "{answer}");
    }
}

#[test]
fn messages_on_the_screen() {
    let w = Window::open("osd");
    w.app(|a| { a.message_on_screen("Balance", "0.1", false, None); a.message_on_screen("Volume", "7%", true, None); a.message_on_screen("Balance", "0.2", false, None) });
    assert_eq!(w.app(|a| a.osd.as_ref().unwrap().text()), "Balance 0.2\nVolume 7%\n");
    win::send(w.h, WM_TIMER, 7, 0);
    assert!(w.app(|a| a.osd.is_none()));
}

#[test]
fn arrow_keys_move_the_sliders() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let w = Window::open("arrows");
    let key = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| w.app(|a| a.key(k));
    let n = w.app(|a| a.state.shown);
    assert!(key(windows::Win32::UI::Input::KeyboardAndMouse::VK_LEFT));
    assert_eq!(w.app(|a| a.selected_band), Some(n - 1));
    key(VK_RIGHT);
    let gain = w.app(|a| a.state.speaker().bands[0].gain);
    key(VK_UP);
    assert_eq!(w.app(|a| (a.selected_band, a.state.speaker().bands[0].gain)), (Some(0), gain + 0.5));
}

/// Opens the settings window and one of its tabs.
fn settings_tab(w: &Window, tab: u16) {
    use crate::window::settings::settings_id::*;
    w.click(id::SETTINGS);
    if tab > 1 { w.press(Kind::Settings, TABS + tab); }
}

#[test]
fn settings_are_stored_and_used() {
    use crate::window::{settings::settings_id::*, tabs::TITLES};
    let w = Window::open("settings");
    let p = |id| w.part(Kind::Settings, id);
    // Looking changes nothing, and closing asks nothing then.
    let before = w.read("peace.ini");
    settings_tab(&w, 4);
    w.press(Kind::Settings, SAVE);
    assert_eq!(w.read("peace.ini"), before);
    // Every tab shows its own fields only.
    for tab in 1..=6 {
        settings_tab(&w, tab);
        let shown: Vec<u16> = win::children(win::parent(p(SAVE))).into_iter().filter(|h| win::style(*h) & WS_VISIBLE.0 != 0).map(|h| unsafe { GetDlgCtrlID(h) } as u16).collect();
        assert!(shown.iter().filter(|i| **i >= 1000).all(|i| i / 1000 == tab) && shown.iter().any(|i| i / 1000 == tab), "{tab}: {shown:?}");
        assert!(shown.contains(&(TITLES + tab)) && !shown.contains(&(TABS + tab)), "{tab}");
    }
    for id in [LEVEL, HIDE_FIXED, WRITE_ALL, GUID, TRAY_ON + 1, SOUNDS, PREAMP_SHOWN] { w.press(Kind::Settings, id); }
    win::set_text(p(NUMBERS + 5), "350");
    win::set_text(p(NUMBERS + 9), "0,25");
    win::set_text(p(NUMBERS + 7), "500");
    w.pick(Kind::Settings, KEYS_AT + 13, 1);
    win::send(p(KEYS_AT + 43), CB_SETCURSEL, 1, 0);
    win::send(p(KEYS_AT + 40), BM_SETCHECK, 1, 0);
    win::send(p(SOUNDS + 1), CB_SETCURSEL, 4, 0);
    win::send(p(SOUNDS + 8), TBM_SETPOS, 1, 80);
    let height = win::client(w.h).bottom;
    // No is the answer to the question about lost changes, so the window stays.
    w.answer(&["no"]);
    win::send(win::parent(p(SAVE)), WM_CLOSE, 0, 0);
    w.pump();
    w.press(Kind::Settings, SAVE);
    let ini = w.read("peace.ini");
    for line in ["Show Peak Meter=0", "Hide Non-deletables=1", "Write All=1", "Write Device GUID=0", "Show Main GUI=0", "Beep on Hotkey Switch=1", "Beep on Hotkey Switch Beep=3", "Beep on Hotkey Switch Volume=80",
        "Show Pre Amplifying Slider=1", "dB Slider Height=350", "dB Snap Value=0.25", "dB Limit=99", "Pre Amplifying Up Hotkey=+^!{UP}", "Pre Amplifying Down Hotkey=+^!{DOWN}"] {
        assert!(ini.lines().any(|l| l == line), "{line}\n{ini}");
    }
    assert!(!ini.contains("Tooltips Show"), "unchanged settings stay away");
    assert_eq!(win::client(w.h).bottom, height + 50);
    w.app(|a| {
        assert!(!a.items.contains_key(&id::METER));
        assert!(!a.state.presets.contains(&"Equalizer Default".to_string()));
        assert_eq!((a.state.snap, a.state.limits.gain, a.state.write_all), (0.25, 99.0, true));
        assert!(a.hotkeys.wanted.iter().any(|k| k.0 == "+^!{UP}"));
    });
    w.check("after the settings");
    // The fields come back as they were left.
    settings_tab(&w, 3);
    assert_eq!((win::text(p(NUMBERS + 5)), win::text(p(NUMBERS + 9)), win::send(p(KEYS_AT + 43), CB_GETCURSEL, 0, 0)), ("350".into(), "0.25".into(), 1));
    // The defaults are only proposed until they are saved.
    w.answer(&["yes"]);
    w.press(Kind::Settings, DEFAULTS);
    assert_eq!((win::text(p(NUMBERS + 5)), win::text(p(NUMBERS + 9))), ("300".into(), "0.5".into()));
    assert!(w.read("peace.ini").contains("dB Slider Height=350"));
    w.press(Kind::Settings, SAVE);
    assert_eq!((win::client(w.h).bottom, w.app(|a| a.items.contains_key(&id::METER))), (height, true));
}

#[test]
fn fonts_languages_and_passwords() {
    use crate::window::settings::settings_id::*;
    let mut w = Window::open("fonts");
    let p = |w: &Window, id| w.part(Kind::Settings, id);
    settings_tab(&w, 3);
    win::set_text(p(&w, NUMBERS), "10");
    win::send(p(&w, FONT), CB_SETCURSEL, 3, 0);
    win::set_text(p(&w, PASSWORD), "only a test");
    w.press(Kind::Settings, SAVE);
    w.check("larger font");
    let ini = w.read("peace.ini");
    assert!(ini.contains("Configuration Font=Calibri") && ini.contains("Startup Password=0x") && !ini.contains("only a test"));
    for (words, known) in [(&["wrong", "", "only a test"][..], true), (&[], false), (&["1", "", "2", "", "3", ""], false)] {
        w.answer(words);
        assert_eq!(w.app(|a| a.password_known()), known, "{words:?}");
    }
    settings_tab(&w, 1);
    let german = crate::lang::LANGUAGES.iter().position(|l| l.0 == "German").unwrap();
    win::send(p(&w, LANGUAGE), CB_SETCURSEL, german, 0);
    notify(p(&w, LANGUAGE), CBN_SELCHANGE);
    w.pump();
    assert_eq!((win::text(w.item(id::SAVE)), win::text(p(&w, SAVE))), ("Speichern...".into(), "Speichern".into()));
    w.close();
    w.start("German");
    w.check("German with a larger font");
}

#[test]
fn backups_and_folders() {
    use crate::window::settings::settings_id::*;
    let w = Window::open("backups");
    let (copy, other) = (w.dir.join("copy"), w.dir.join("other"));
    fs::create_dir_all(&other).unwrap();
    settings_tab(&w, 6);
    w.answer(&[copy.to_str().unwrap()]);
    w.press(Kind::Settings, BACKUP_FOLDER);
    assert_eq!(win::text(w.part(Kind::Settings, BACKUP_SHOWN)), copy.to_str().unwrap());
    w.answer(&["yes", ""]);
    w.press(Kind::Settings, BACKUP);
    assert!(copy.join("peace.ini").exists() && copy.join("Rock.peace").exists());
    // What is lost afterwards comes back.
    fs::remove_file(w.dir.join("Vocal.peace")).unwrap();
    w.app(|a| { a.state.remember("General", "Font Size", "12"); a.state.list_presets(); });
    w.answer(&["yes", ""]);
    w.press(Kind::Settings, RESTORE);
    assert!(w.app(|a| a.panels.is_empty() && a.state.presets.iter().any(|p| p == "Vocal")));
    assert!(!w.read("peace.ini").contains("Font Size=12"));
    // Another folder takes the configurations along.
    settings_tab(&w, 1);
    w.answer(&[other.to_str().unwrap(), "yes"]);
    w.press(Kind::Settings, FOLDER);
    w.press(Kind::Settings, SAVE);
    assert!(other.join("Rock.peace").exists() && w.read("peace.ini").contains("Configurations Path="));
    w.app(|a| { a.state.save_as("Elsewhere", None).unwrap(); });
    assert!(other.join("Elsewhere.peace").exists() && !w.dir.join("Elsewhere.peace").exists());
    // The copies of every start.
    let kept = w.dir.join("Peace-rs automatic configurations backup");
    w.app(|a| a.keep_copies()).unwrap().join().unwrap();
    assert!(kept.join("Elsewhere.peace").exists() && kept.join("peace.ini").exists());
}

/// No text of the settings runs into its neighbour or out of the window, whatever the language.
#[test]
fn settings_have_room_in_every_language() { room_in_languages(0); }
#[test]
fn settings_have_room_in_the_other_languages() { room_in_languages(1); }

fn room_in_languages(half: usize) {
    use crate::window::{settings::settings_id::*, tabs::TITLES};
    let w = Window::open(if half == 0 { "room" } else { "room 2" });
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES.iter().skip(half).step_by(2) {
        w.app(|a| a.texts = crate::lang::Texts::new(language));
        w.click(id::SETTINGS);
        let panel = win::parent(w.part(Kind::Settings, SAVE));
        let inner = win::client(panel).right;
        assert!((900..1500).contains(&inner), "{language}: {inner}");
        // Fields that only show up when they are needed have to fit as well.
        let all: Vec<(u16, RECT, String, HWND)> = win::children(panel).into_iter().map(|h| (unsafe { GetDlgCtrlID(h) } as u16, win::area_in(panel, h), win::text(h), h)).collect();
        for tab in 1..=6 {
            let shown: Vec<(RECT, String, i32)> = all.iter().filter_map(|(id, r, text, h)| {
                let (id, r, h) = (*id, *r, *h);
                if (LINES[0]..=FRAME).contains(&id) || id == 3999 && r.bottom - r.top > 30 || id == TABS + tab || id >= 1000 && id / 1000 != tab { return None; }
                if (TITLES..TITLES + 10).contains(&id) && id != TITLES + tab { return None; }
                // The space for the box of a switch belongs to the text.
                let own = fonts.width(text, crate::layout::Font::Normal) + if win::style(h) & 0xF == 3 || win::style(h) & 0xF == 9 { 16 } else { 0 };
                let end = if [FOLDER_SHOWN, BACKUP_SHOWN, COPIES_SHOWN, 4998].contains(&id) || id == 0 { r.right } else { r.right.max(r.left + own) };
                Some((r, format!("{id} {text}"), end))
            }).collect();
            for (a, text, end) in &shown {
                if *end > inner { tight.push(format!("{language}/{tab}: {text} leaves the window")); }
                for (b, other, _) in &shown {
                    if a.left < b.left && a.top < b.top + 14 && b.top < a.top + 14 && *end > b.left { tight.push(format!("{language}/{tab}: {text} | {other} {}", b.left - end)); }
                }
            }
        }
        w.app(|a| a.close_panel(Kind::Settings));
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

#[test]
fn keys_of_the_sliders() {
    use crate::window::settings::settings_id::*;
    let w = Window::open("slider keys");
    settings_tab(&w, 4);
    let open = || { w.press(Kind::Settings, SLIDER_KEYS); };
    open();
    let p = |id| w.part(Kind::SliderKeys, id);
    let f5 = crate::hotkey::slider_keys().iter().position(|k| k == "{F5}").unwrap() + 1;
    w.pick(Kind::SliderKeys, SLIDER + 2, f5);
    win::set_text(p(STEP), "2");
    w.press(Kind::SliderKeys, HIDE);
    // The values wait for the settings window, also when this one is opened again.
    assert!(!w.read("peace.ini").contains("Key Slider"));
    open();
    // The list is filled as soon as it is used.
    let lines = || win::send(p(SLIDER + 2), CB_GETCOUNT, 0, 0) as usize;
    assert_eq!((lines(), win::text(p(SLIDER + 2)).as_str()), (1, "F5"));
    win::send(win::parent(p(SLIDER + 2)), WM_COMMAND, (CBN_SETFOCUS as usize) << 16 | (SLIDER + 2) as usize, p(SLIDER + 2).0 as isize);
    assert_eq!((lines(), win::send(p(SLIDER + 2), CB_GETCURSEL, 0, 0), win::text(p(SLIDER + 2)).as_str()), (crate::hotkey::slider_keys().len() + 1, f5 as isize, "F5"));
    w.press(Kind::Settings, SAVE);
    assert!(w.app(|a| a.panels.is_empty() && a.hotkeys.wanted.iter().any(|k| k == &("^!{F5}".to_string(), crate::hotkey::Action::Slider(2, 2.0)))));
    assert!(w.read("peace.ini").contains("Key Slider 2={F5}"));
}

#[test]
fn the_first_start_brings_configurations() {
    let w = Window::open("first");
    for f in ["Voice.peace", "Rock.peace"] { let _ = fs::remove_file(w.dir.join(f)); }
    w.app(|a| { a.state.remember("General", "Install Configurations", "1"); a.install_configurations(); });
    assert!(w.dir.join("Voice.peace").exists() && w.app(|a| a.state.presets.iter().any(|p| p == "Voice")));
    // Nothing is left for Equalizer APO at the end if that is wanted.
    let mut w = w;
    w.app(|a| { a.state.remember("General", "Empty on Leave", "1"); a.state.send(); });
    w.close();
    assert_eq!(w.read("peace.txt"), "");
    w.start("English");
}

/// What a file of settings says, or nothing.
fn stored(file: &Path, section: &str, key: &str) -> Option<String> {
    let all = ini::Ini::parse(&ini::decode(&fs::read(file).ok()?));
    all.get(section, key).map(str::to_string)
}

#[test]
fn the_window_is_dark_while_windows_is() {
    use crate::{skin, window::look::look_id::*};
    let mut w = Window::open("night");
    let file = w.dir.join("peace.ini");
    let windows = |w: &Window, dark: bool| { skin::DARK.set(dark); win::send(w.h, WM_SETTINGCHANGE, 0, 0); };
    let night = || (skin::look().colored(), skin::look().skin.night);
    let back = || skin::look().skin.colors[skin::BACK];
    assert_eq!(night(), (false, false));
    windows(&w, true);
    assert_eq!((night(), back()), ((true, true), 0x20_2020));
    windows(&w, false);
    assert_eq!(night(), (false, false));
    // It starts like that, too, and nothing about it is stored.
    w.close();
    skin::DARK.set(true);
    w.start("English");
    assert_eq!((night(), stored(&file, "Skin", "Skin")), ((true, true), None));
    // Another knob changes nothing about the colours.
    w.app(|a| a.open_look());
    let on = |id: u16| win::style(w.part(Kind::Look, id)) & WS_DISABLED.0 == 0;
    let checked = || win::send(w.part(Kind::Look, FOLLOW), BM_GETCHECK, 0, 0) == 1;
    w.press(Kind::Look, THUMBS + 2);
    assert_eq!((night(), stored(&file, "Skin", "Skin").as_deref(), on(FOLLOW), checked()), ((true, true), Some("0"), true, true));
    // Whoever doesn't want it gets the light window at once.
    w.press(Kind::Look, FOLLOW);
    assert_eq!((night(), checked(), stored(&file, "Skin", "Follow Windows").as_deref()), ((false, false), false, Some("0")));
    windows(&w, false);
    windows(&w, true);
    assert_eq!(night(), (false, false));
    w.press(Kind::Look, FOLLOW);
    assert_eq!(night(), (true, true));
    // A chosen scheme stays, whatever Windows does.
    let scheme = w.part(Kind::Look, SCHEME);
    w.pick(Kind::Look, SCHEME, 3);
    win::send(win::parent(scheme), WM_COMMAND, SCHEME as usize | (CBN_SELCHANGE as usize) << 16, scheme.0 as isize);
    w.pump();
    let light = back();
    assert_eq!((night(), on(FOLLOW), light), ((true, false), false, 0xFA_FAFA));
    windows(&w, false);
    assert_eq!((night(), back()), ((true, false), light));
}

#[test]
fn colors_and_sliders_are_chosen_and_kept() {
    use crate::{skin, window::look::look_id::*};
    let w = Window::open("look");
    let file = w.dir.join("peace.ini");
    let own = |key: &str| stored(&file, "Skin", key);
    let combo = |id: u16, i: usize| {
        let h = w.part(Kind::Look, id);
        win::send(h, CB_SETCURSEL, i, 0);
        win::send(win::parent(h), WM_COMMAND, id as usize | (CBN_SELCHANGE as usize) << 16, h.0 as isize);
        w.pump();
    };
    w.app(|a| a.open_look());
    let on = |id: u16| win::style(w.part(Kind::Look, id)) & WS_DISABLED.0 == 0;
    assert!(!skin::look().colored() && !on(COLORS), "colours of Windows cannot be changed");
    // Own colours of everything.
    combo(SCHEME, 1);
    assert!(skin::look().colored() && on(COLORS) && !on(COLORS + skin::BUTTON as u16));
    w.answer(&["0x102030"]);
    w.press(Kind::Look, COLORS);
    assert_eq!(skin::look().skin.colors[skin::BACK], 0x10_2030);
    // Nothing is changed when no colour was chosen.
    w.answer(&[]);
    w.press(Kind::Look, COLORS + skin::TEXT as u16);
    w.press(Kind::Look, OWN_BUTTONS);
    assert!(on(COLORS + skin::BUTTON as u16) && !on(COLORS + skin::LIST as u16));
    w.press(Kind::Look, OWN_LIST);
    assert!(on(COLORS + skin::LIST as u16));
    // Pictures of sliders and switches.
    w.press(Kind::Look, THUMBS + 6);
    combo(THUMB_AT, 2);
    combo(PREAMP_AT, 0);
    let slider = |id: u16, v: i32| {
        let h = w.part(Kind::Look, id);
        win::send(h, TBM_SETPOS, 1, v as isize);
        win::send(win::parent(h), WM_HSCROLL, TB_THUMBTRACK as usize, h.0 as isize);
        w.pump();
    };
    slider(SIZE, 25);
    slider(TINTS + 2, -40);
    w.press(Kind::Look, RAILS + 3);
    w.press(Kind::Look, TICKS_ON);
    w.press(Kind::Look, SWITCHES + 4);
    w.press(Kind::Look, LEVEL);
    let now = skin::look().skin.clone();
    assert_eq!((now.kind, now.graphic, now.thumb, now.thumb_at, now.preamp_at, now.size, now.tint[2], now.rail, now.ticks, now.switch), (1, true, 6, 1, -1, 125, -0.4, 3, false, 5));
    assert_eq!(stored(&file, "General", "Graphic Peak Meter").as_deref(), Some("1"));
    assert!(own("Background Color").is_some(), "{}", fs::read_to_string(&file).unwrap());
    // The next start reads the same, and the original has no other names for it.
    let read = skin::Skin::read(&ini::Ini::parse(&ini::decode(&fs::read(&file).unwrap())), None);
    assert_eq!(read.entries(), now.entries());
    // Saved as a theme and read back.
    let folder = w.dir.join("mine");
    fs::create_dir_all(&folder).unwrap();
    w.answer(&[folder.to_str().unwrap()]);
    w.press(Kind::Look, SAVE_AS);
    w.answer(&["no"]);
    w.press(Kind::Look, RESET);
    assert_eq!(skin::look().skin.kind, 1, "reset without a yes");
    w.answer(&["yes"]);
    w.press(Kind::Look, RESET);
    assert_eq!(skin::look().skin.entries(), skin::Skin::default().entries());
    w.answer(&[folder.to_str().unwrap()]);
    w.press(Kind::Look, READ);
    assert_eq!(skin::look().skin.entries(), now.entries());
    // A folder without a theme changes nothing.
    w.answer(&[w.dir.to_str().unwrap()]);
    w.press(Kind::Look, READ);
    assert_eq!(skin::look().skin.entries(), now.entries());
    assert_eq!(stored(&file, "General", "Other").as_deref(), Some("kept"));
    // A scheme of the program brings its own buttons.
    combo(SCHEME, 4);
    let s = skin::look().skin.clone();
    assert!(s.kind == 4 && !s.windows_buttons && !on(COLORS));
}

#[test]
fn themes_are_installed_and_removed() {
    use crate::{skin, window::look::look_id::*};
    let w = Window::open("themes");
    let folder = w.dir.join("Theme");
    let theme = |name: &str| skin::THEMES.iter().position(|t| t.contains(name)).unwrap_or_else(|| panic!("{name}"));
    let choose = |i: usize| {
        let h = w.part(Kind::Themes, THEME_LIST);
        win::send(h, LB_SETCURSEL, i, 0);
        win::send(win::parent(h), WM_COMMAND, THEME_LIST as usize | (LBN_SELCHANGE as usize) << 16, h.0 as isize);
        w.pump();
    };
    w.app(|a| a.open_themes());
    // Every theme has something to say and a picture.
    for i in 0..skin::THEMES.len() {
        choose(i);
        assert!(!win::text(w.part(Kind::Themes, README)).is_empty(), "{}", skin::THEMES[i]);
        assert!(skin::preview(i, "Theme Screenshot.png").is_some(), "{}", skin::THEMES[i]);
    }
    choose(theme("Dark02"));
    w.answer(&["no"]);
    w.press(Kind::Themes, INSTALL);
    assert!(!folder.exists(), "installed without a yes");
    w.answer(&["yes"]);
    w.press(Kind::Themes, INSTALL);
    assert!(folder.join("theme.ini").is_file() && skin::look().colored());
    let dark = skin::look().skin.clone();
    let files = fs::read_dir(&folder).unwrap().count();
    // Changes go into the theme, not into the settings of the program.
    w.app(|a| a.open_look());
    w.press(Kind::Look, SWITCHES + 2);
    assert_eq!(skin::look().skin.switch, 3);
    assert_eq!(stored(&w.dir.join("peace.ini"), "Skin", "On-Off Switch Picture"), None);
    // Another level bar in addition.
    choose(theme("PeakMeter01"));
    win::send(w.part(Kind::Themes, ADD), BM_SETCHECK, 1, 0);
    w.answer(&["yes"]);
    w.press(Kind::Themes, INSTALL);
    assert_eq!(skin::look().skin.colors[..6], dark.colors[..6], "the colours of the first theme are gone");
    assert!(fs::read_dir(&folder).unwrap().count() >= files);
    // The effects have knobs of the theme, and everything still works.
    w.click(id::EFFECTS);
    w.slide(band(2, id::SLIDER), -300, TB_ENDTRACK);
    w.check("with a theme");
    // Without adding, only the new one is left.
    win::send(w.part(Kind::Themes, ADD), BM_SETCHECK, 0, 0);
    w.answer(&["yes"]);
    w.press(Kind::Themes, INSTALL);
    assert!(!skin::look().colored());
    w.answer(&["yes"]);
    w.press(Kind::Themes, REMOVE);
    assert!(!folder.exists() && !skin::look().colored());
    // There is nothing to remove a second time, so nothing is asked.
    w.answer(&["yes", "left"]);
    w.press(Kind::Themes, REMOVE);
    w.check("without a theme");
}

#[test]
fn changing_the_look_leaks_nothing() {
    use crate::{skin, window::look::look_id::*};
    // SAFETY: plain calls about this process.
    let objects = || unsafe { (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS)) };
    let _alone = ALONE.write().unwrap_or_else(|e| e.into_inner());
    let w = Window::open_alone("look leak");
    w.app(|a| { a.open_look(); a.open_effects(); });
    let round = || for n in [3, 9] {
        w.app(|a| { let _ = skin::install(&a.state.store.dir, n, false); a.new_look(); a.fill_look(); });
        w.press(Kind::Look, THUMBS + n as u16);
        w.app(|a| { let _ = skin::remove(&a.state.store.dir); a.new_look(); a.fill_look(); });
    };
    round();
    round();
    let before = objects();
    let start = Instant::now();
    for _ in 0..8 { round(); }
    println!("another look takes {:?}", start.elapsed() / 48);
    let after = objects();
    assert!(after.0 < before.0 + 12 && after.1 < before.1 + 12, "{before:?} -> {after:?}");
}

/// Texts of the visible controls that run into their neighbours or out of the window.
fn tight_texts(panel: HWND, fonts: &win::Fonts) -> Vec<String> {
    let inner = win::client(panel).right;
    let shown: Vec<(RECT, String, i32)> = win::children(panel).into_iter().filter(|h| win::style(*h) & WS_VISIBLE.0 != 0).filter_map(|h| {
        let (r, kind) = (win::area_in(panel, h), win::style(h) & 0xF);
        let class = crate::skin::class(h);
        // Little arrows overlap the border of their field.
        if class == "Button" && kind == 7 || class == "msctls_updown32" { return None; }
        // Frames lie around other things.
        if class == "Static" && win::style(h) & 0x1F == 0x12 { return None; }
        // Buttons with a picture only have a text for screen readers.
        let text = if matches!(class.as_str(), "Button" | "Static") && !(class == "Button" && win::style(h) & 0x80 != 0) { win::text(h) } else { String::new() };
        let own = text.lines().map(|l| fonts.width(l, crate::layout::Font::Normal)).max().unwrap_or(0) + if class == "Button" && matches!(kind, 3 | 9) { 16 } else { 0 };
        // Texts with several lines or a fixed width wrap by themselves.
        let end = if r.bottom - r.top > 26 { r.right } else { r.right.max(r.left + own) };
        Some((r, if text.is_empty() { class } else { text }, end))
    }).collect();
    let mut tight = Vec::new();
    for (a, text, end) in &shown {
        if *end > inner { tight.push(format!("{text} leaves the window")); }
        for (b, other, _) in &shown {
            if a.left < b.left && a.top < b.top + 14 && b.top < a.top + 14 && *end > b.left { tight.push(format!("{text} | {other} {}", b.left - end)); }
        }
    }
    tight
}

/// Texts of a window that are cut off, or that touch another text or control. Measures what is really drawn.
fn touching(panel: HWND) -> Vec<String> {
    use windows::Win32::Graphics::Gdi::*;
    let inner = win::client(panel);
    // What the control covers, what its text covers, its name and its number.
    let shown: Vec<(RECT, Option<RECT>, String, i32)> = win::children(panel).into_iter().filter(|h| win::style(*h) & WS_VISIBLE.0 != 0).filter_map(|h| {
        let (r, class, text, style) = (win::area_in(panel, h), crate::skin::class(h), win::text(h), win::style(h));
        // SAFETY: plain window call.
        let id = unsafe { GetDlgCtrlID(h) };
        let name = if text.is_empty() { format!("{class} {id}") } else { text.clone() };
        if !matches!(class.as_str(), "Static" | "Button") { return Some((r, None, name, id)); }
        // Lines and empty cells.
        if text.is_empty() { return None; }
        let (wide, mut d) = (r.right - r.left, RECT { right: r.right - r.left, ..Default::default() });
        // SAFETY: the device context is released with its old font.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, HGDIOBJ(win::send(h, WM_GETFONT, 0, 0) as _));
            let wrap = if class == "Static" && r.bottom - r.top > 26 { DT_WORDBREAK } else { DT_SINGLELINE };
            DrawTextW(dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut d, DT_CALCRECT | wrap | if class == "Static" { DT_NOPREFIX } else { DT_LEFT });
            SelectObject(dc, old);
            ReleaseDC(None, dc);
        }
        let (check, push) = (class == "Button" && style & 0xF == 3, class == "Button" && style & 0xF != 3);
        let x = r.left + if check { 16 } else { match if push { 1 } else { style & 3 } { 1 => (wide - d.right) / 2, 2 => wide - d.right, _ => 0 } };
        let y = r.top + if class == "Button" { (r.bottom - r.top - d.bottom) / 2 } else { 0 };
        let drawn = RECT { left: x, top: y, right: x + d.right, bottom: y + d.bottom };
        Some((r, Some(drawn), name, id))
    }).collect();
    let mut found = Vec::new();
    let fonts = win::Fonts::new(8.5, "");
    for h in win::children(panel).into_iter().filter(|h| crate::skin::class(*h) == "ComboBox") {
        let (text, r) = (win::text(h), win::area_in(panel, h));
        // The arrow and the border take 26 pixels.
        if fonts.width(&text, crate::layout::Font::Normal) + 26 > r.right - r.left { found.push(format!("the list {text} is cut off")); }
    }
    for (i, (r, drawn, name, id)) in shown.iter().enumerate() {
        let Some(d) = drawn else { continue };
        if d.left < r.left || d.right > r.right || d.bottom > r.bottom + 2 { found.push(format!("{name} is cut off by {}", (r.left - d.left).max(d.right - r.right))); }
        if d.left < 3 || d.right > inner.right - 3 || d.bottom > inner.bottom { found.push(format!("{name} leaves the window")); }
        for (j, (other, theirs, name2, id2)) in shown.iter().enumerate() {
            // The two ends of a dial lie close to its round edge.
            if i == j || *id > 10000 && id % 10000 == *id2 { continue; }
            let hits = |o: &RECT, room: i32| d.left < o.right + room && o.left < d.right + room && d.top + 1 < o.bottom - 1 && o.top + 1 < d.bottom - 1;
            if hits(theirs.as_ref().unwrap_or(other), 3) { found.push(format!("{name} touches {name2}")); } else if hits(other, 0) { found.push(format!("{name} is covered by {name2}")); }
        }
    }
    found
}

#[test]
fn nothing_touches_in_the_effects_windows() {
    use crate::window::effects::effect_id::*;
    let w = Window::open("effects room");
    let mut found = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.open_effects(); });
        for button in [SURROUND, FILL, SETTINGS, DETAILS] { w.press(Kind::Effects, button); }
        for (kind, id) in [(Kind::Effects, HELP), (Kind::Surround, HELP), (Kind::Upmix, HELP), (Kind::EffectSettings, CLOSE), (Kind::Routing, HELP)] {
            let panel = win::parent(w.part(kind, id));
            found.extend(touching(panel).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            println!("{language} {kind:?} is {} wide", win::client(panel).right);
            // In English everything stays where Peace has it.
            if *language == "English" && kind == Kind::Effects {
                let usual = w.app(|a| a.effect_knobs());
                for s in usual.iter().flatten() { let r = win::area_in(panel, w.part(kind, s.id)); assert_eq!((r.left, r.top), s.at, "{}", s.title); }
            }
        }
        for kind in [Kind::Routing, Kind::EffectSettings, Kind::Upmix, Kind::Surround, Kind::Effects] { w.app(|a| a.close_panel(kind)); }
    }
    assert!(found.is_empty(), "{}\n{}", found.len(), found.join("\n"));
}

#[test]
fn the_look_windows_have_room_in_every_language() {
    let w = Window::open("look room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.open_look(); a.open_themes(); });
        for (kind, id) in [(Kind::Look, 101), (Kind::Themes, 101)] {
            tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            w.app(|a| a.close_panel(kind));
        }
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

#[test]
fn the_simple_interface() {
    let mut w = Window::open("easy");
    let full = win::client(w.h);
    w.close();
    fs::write(w.dir.join("peace.ini"), "[General]\r\nSelected Configuration=Rock\r\nProgram Mode=1\r\n").unwrap();
    w.start("English");
    let easy = win::client(w.h);
    assert!(easy.right < full.right && easy.bottom < full.bottom);
    w.app(|a| {
        assert!(a.easy && a.item(id::SPEAKERS).is_none() && a.item(id::SETTINGS).is_none());
        for i in a.items.keys() { a.tip_text(*i); }
    });
    // Frequencies are only shown.
    assert!(win::style(w.item(band(0, id::FREQ))) & WS_DISABLED.0 != 0 && win::style(w.item(band(0, id::GAIN))) & WS_DISABLED.0 == 0);
    w.choose("Dance");
    assert_eq!(w.app(|a| a.state.selected.clone()), "Dance");
    w.slide(band(1, id::SLIDER), -400, TB_THUMBPOSITION);
    assert_eq!(w.text(band(1, id::GAIN)), "4");
    w.click(id::SWITCH_ON);
    assert!(!w.app(|a| a.state.on));
    assert!(!win::text(w.h).contains("speaker") && win::text(w.h).contains("Dance"));
    // Back to everything.
    w.click(id::EXPERT);
    w.check("the full interface");
    assert_eq!((win::client(w.h).right, stored(&w.dir.join("peace.ini"), "General", "Program Mode").as_deref()), (full.right, Some("0")));
    w.close();
    w.start("English");
    assert!(!w.app(|a| a.easy));
}

#[test]
fn choosing_the_interface() {
    use crate::window::notes::notes_id::*;
    let mut w = Window::open("mode");
    let ini = w.dir.join("peace.ini");
    let value = |key: &str| stored(&ini, "General", key);
    assert!(w.app(|a| a.choose_mode()));
    w.press(Kind::Mode, CHECK);
    w.press(Kind::Mode, EASY);
    assert_eq!((w.app(|a| (a.easy, a.panels.len())), value("Program Mode").as_deref(), value("Check Newer Version").as_deref()), ((true, 0), Some("1"), Some("0")));
    // The question comes again until it is switched off.
    assert!(w.app(|a| a.choose_mode()));
    w.press(Kind::Mode, HIDE);
    w.press(Kind::Mode, FULL);
    w.check("the full interface");
    assert_eq!((value("Program Mode").as_deref(), value("Show Program Mode").as_deref()), (Some("0"), Some("0")));
    assert!(!w.app(|a| a.choose_mode()));
    // Closing it without a choice ends the program.
    w.app(|a| { a.state.remember("General", "Show Program Mode", "1"); a.choose_mode() });
    win::send(win::parent(w.part(Kind::Mode, EASY)), WM_CLOSE, 0, 0);
    w.pump();
    assert!(with(w.h, |_| ()).is_none(), "still open");
    w.h = HWND::default();
}

#[test]
fn news_about_windows_and_devices() {
    use crate::window::notes::notes_id::*;
    let w = Window::open("notes");
    let ini = w.dir.join("peace.ini");
    let open = |kind| w.app(|a| a.panels.iter().any(|p| p.kind == kind));
    // The first start only remembers the version.
    w.app(|a| a.check_windows((26100, 1)));
    assert!(!open(Kind::Updated) && stored(&ini, "General", "Windows Build Number").as_deref() == Some("26100"));
    w.app(|a| a.check_windows((26100, 1)));
    assert!(!open(Kind::Updated));
    w.app(|a| a.check_windows((26100, 2)));
    let window = win::parent(w.part(Kind::Updated, HIDE));
    assert!(win::children(window).iter().any(|h| win::text(*h).contains("26100.1") && win::text(*h).contains("26100.2")));
    w.press(Kind::Updated, HIDE);
    win::send(window, WM_CLOSE, 0, 0);
    w.pump();
    w.app(|a| a.check_windows((26200, 1)));
    assert!(!open(Kind::Updated) && stored(&ini, "General", "Windows UBR Number").as_deref() == Some("1"));
    // A device nobody has, so Equalizer APO is not there either.
    let device = |guid: &str| w.app(|a| { (a.state.config.device, a.state.config.device_guid) = ("Phones".into(), guid.into()); a.check_device(); });
    device("");
    assert!(!open(Kind::NotInstalled));
    device("{0}");
    let window = win::parent(w.part(Kind::NotInstalled, HIDE));
    assert!(win::children(window).iter().any(|h| win::text(*h).contains("Phones")));
    w.press(Kind::NotInstalled, HIDE);
    device("{0}");
    assert!(!open(Kind::NotInstalled));
    let now = win::windows_build();
    assert!(now.0 > 10_000, "{now:?}");
}

#[test]
fn a_newer_version() {
    use crate::window::notes::{notes_id::*, Release};
    let w = Window::open("newer");
    let asset = |name: &str, digest: &str| format!(r#"{{"name":"{name}","digest":{digest},"browser_download_url":"https://github.com/pleechka/peace-rs/releases/download/v9.1/{name}"}}"#);
    let hash = "ab".repeat(32);
    let json = |assets: &[String]| format!(r#"{{"tag_name":"v9.1","assets":[{}],"body":"First line\nSecond line"}}"#, assets.join(","));
    let r = Release::read(&json(&[asset("source.zip", "null"), asset("Peace-rs-Setup.exe", &format!("\"sha256:{hash}\"")), asset("notes.txt", "null")])).unwrap();
    assert_eq!((r.version.as_str(), r.setup.as_ref().map(|s| (s.0.ends_with("/Peace-rs-Setup.exe"), s.1.as_str()))), ("9.1", Some((true, hash.as_str()))));
    // Without a checksum or from elsewhere there is nothing to install.
    assert!(Release::read(&json(&[asset("Peace-rs-Setup.exe", "null")])).unwrap().setup.is_none());
    assert!(Release::read(&json(&[asset("Peace-rs-Setup.exe", &format!("\"sha256:{hash}\"")).replace("pleechka", "someone")])).unwrap().setup.is_none());
    assert!(Release::read("{}").is_none() && Release::read("no answer").is_none());
    w.app(|a| a.show_release(r));
    assert_eq!(win::text(w.part(Kind::NewVersion, NOTES)), "First line\r\nSecond line");
    w.press(Kind::NewVersion, DOWNLOAD);
    let enabled = || win::style(w.part(Kind::NewVersion, DOWNLOAD)) & WS_DISABLED.0 == 0;
    assert!(!enabled());
    w.app(|a| { a.updates.tell(crate::window::notes::News::Progress(500, 1000)); a.read_news(); });
    assert_eq!(win::send(w.part(Kind::NewVersion, BAR), PBM_GETPOS, 0, 0), 50);
    assert!(win::text(w.part(Kind::NewVersion, STATUS)).contains("500"));
    w.app(|a| { a.updates.tell(crate::window::notes::News::Failed); a.read_news(); });
    assert!(enabled());
    w.press(Kind::NewVersion, HIDE);
    assert_eq!(stored(&w.dir.join("peace.ini"), "General", "Check Newer Version").as_deref(), Some("0"));
    w.app(|a| { a.updates.tell(crate::window::notes::News::Ready("setup.exe".into())); a.read_news(); });
    assert!(w.app(|a| a.panels.is_empty()));
}

#[test]
fn properties_of_a_slider() {
    use crate::window::notes::notes_id::*;
    let mut w = Window::open("slider");
    let type_in = |w: &Window, n: u16, text: &str| { win::set_text(w.part(Kind::Slider, TIPS + n), text); notify(w.part(Kind::Slider, TIPS + n), EN_KILLFOCUS); w.pump(); };
    // Ctrl and a click on the slider.
    win::send(w.item(band(2, id::SLIDER)), WM_LBUTTONDOWN, 9, 0);
    w.pump();
    type_in(&w, 0, "bass drum");
    type_in(&w, 1, "\"");
    w.answer(&["0x112233"]);
    w.press(Kind::Slider, COLORS);
    let tips = |w: &Window, i| [id::FREQ, id::SLIDER, id::Q].map(|p| w.app(|a| a.tip_text(band(i, p))).lines().nth(1).unwrap_or("").to_string());
    assert_eq!((tips(&w, 2), tips(&w, 1)), (["bass drum".into(), "bass drum".into(), String::new()], Default::default()));
    assert_eq!(w.app(|a| a.state.config.slider_props.clone()), [("Slider3 0", "bass drum"), ("Slider3 1", "\""), ("Slider3 3", "1122867")].map(|(k, v)| (k.to_string(), v.to_string())));
    // They move with the slider and are still there the next time.
    w.app(|a| { a.close_panel(Kind::Slider); a.select_band(Some(2)); });
    w.click(id::BAND_RIGHT);
    assert_eq!(tips(&w, 3)[0], "bass drum");
    w.close();
    w.start("English");
    assert_eq!(tips(&w, 3), ["bass drum", "bass drum", ""]);
    win::send(w.item(band(3, id::SLIDER)), WM_LBUTTONDOWN, 9, 0);
    w.pump();
    assert_eq!(win::text(w.part(Kind::Slider, TIPS)), "bass drum");
    w.press(Kind::Slider, COLORS + 10);
    type_in(&w, 0, "");
    type_in(&w, 1, "");
    assert!(w.app(|a| a.state.config.slider_props.is_empty()));
}

#[test]
fn translating() {
    use crate::window::{settings::settings_id::LANGUAGE, translate::translate_id::*};
    let w = Window::open("translate");
    settings_tab(&w, 1);
    let start = Instant::now();
    w.press(Kind::Settings, crate::window::settings::settings_id::TRANSLATE);
    println!("the translation window opens in {:?}", start.elapsed());
    let p = |id| w.part(Kind::Translate, id);
    let count = |id| win::send(p(id), LB_GETCOUNT, 0, 0);
    assert!(count(LINES_FROM) > 1500 && count(LINES_TO) == 0);
    assert!(win::style(p(NEW)) & WS_DISABLED.0 != 0);
    w.answer(&["Kling/on"]);
    w.press(Kind::Translate, CREATE);
    assert_eq!((win::text(p(TO)), win::send(w.part(Kind::Settings, LANGUAGE), CB_GETCOUNT, 0, 0)), ("Klingon".into(), crate::lang::LANGUAGES.len() as isize + 1));
    // Finds the text and translates it.
    let find = |words: &str, which: u16| { win::set_text(p(WORDS), words); w.press(Kind::Translate, SEARCH + which); win::text(p(CURRENT)) };
    assert_eq!(find("0033 freq", 0), "Frequencies");
    win::set_text(p(NEW), " Hz mey' ");
    assert_eq!(find("done", 0), "Done");
    assert_eq!((count(LINES_TO), w.read("Klingon.plf")), (1, "33 = Hz mey'\r\n".into()));
    let (next, back) = (find("done", 1), find("done", 2));
    assert!(next.to_lowercase().contains("done") && back == "Done");
    // Another line of the left list, then the one that is translated already.
    win::send(p(LINES_FROM), LB_SETCURSEL, 3, 0);
    notify(p(LINES_FROM), LBN_SELCHANGE);
    w.pump();
    win::set_text(p(NEW), "four");
    win::send(p(LINES_TO), LB_SETCURSEL, 0, 0);
    notify(p(LINES_TO), LBN_SELCHANGE);
    w.pump();
    assert_eq!((win::text(p(CURRENT)), win::text(p(NEW)), count(LINES_TO)), ("Frequencies".into(), "Hz mey'".into(), 2));
    w.press(Kind::Translate, CHECK);
    // Copies keep everything, and a name is only given once.
    w.answer(&["Klingon"]);
    w.press(Kind::Translate, COPY);
    w.answer(&["Klingon 2"]);
    w.press(Kind::Translate, COPY);
    assert_eq!(w.read("Klingon 2.plf"), w.read("Klingon.plf"));
    // Those of the program stay as they are.
    w.pick(Kind::Translate, TO, 6);
    notify(p(TO), CBN_SELCHANGE);
    w.pump();
    assert!(count(LINES_TO) > 1000 && win::style(p(NEW)) & WS_DISABLED.0 != 0);
    w.app(|a| a.close_panel(Kind::Translate));
    assert_eq!(stored(&w.dir.join("peace.ini"), "General", "Translation Language").as_deref(), Some("German"));
    // The new language can be chosen at once.
    let i = (0..).find(|i| { win::send(w.part(Kind::Settings, LANGUAGE), CB_SETCURSEL, *i, 0); win::text(w.part(Kind::Settings, LANGUAGE)) == "Klingon" }).unwrap();
    assert_eq!(i, crate::lang::LANGUAGES.len());
    notify(w.part(Kind::Settings, LANGUAGE), CBN_SELCHANGE);
    w.pump();
    assert!(w.app(|a| a.texts.get(33) == "Hz mey'" && a.controls.iter().any(|c| c.0.text == "Hz mey'")));
    // What is translated in the language of the program shows up when the window closes.
    w.app(|a| { a.state.remember("General", "Translation Language", "Klingon"); a.open_translate(); });
    assert_eq!(find("0033", 0), "Hz mey'");
    win::set_text(p(NEW), "Hz");
    w.app(|a| a.close_panel(Kind::Translate));
    assert!(w.app(|a| a.controls.iter().any(|c| c.0.text == "Hz")));
}

#[test]
fn a_window_for_screen_readers() {
    let mut w = Window::open("spoken");
    w.close();
    fs::write(w.dir.join("peace.ini"), "[General]\r\nSelected Configuration=Rock\r\nVisual Impaired=1\r\n").unwrap();
    w.start("English");
    w.check("texts instead of pictures");
    assert_eq!((w.text(id::SWITCH_ON), win::text(w.h)), ("Peace-rs is on".into(), "Peace-rs".into()));
    let filter = band(0, id::FILTER);
    assert_eq!(w.text(filter), w.app(|a| a.texts.get(3200)));
    win::send(w.h, WM_APP + 10, filter as usize, 0);
    assert_eq!(w.text(filter), "Disabled");
    w.click(id::SWITCH_ON);
    assert!(!w.app(|a| a.state.on) && win::style(w.item(id::SWITCH_OFF)) & WS_VISIBLE.0 != 0);
    // No button without a text.
    w.app(|a| for (i, h) in &a.controls { if i.class == crate::layout::Class::Button { assert!(!win::text(*h).is_empty(), "{i:?}"); } });
    w.app(|a| { a.state.remember("General", "Visual Impaired", "0"); a.read_settings(); a.rebuild(); });
    w.check("pictures again");
    assert!(win::send(w.item(filter), BM_GETIMAGE, 0, 0) != 0 && win::send(w.item(id::GRAPH), BM_GETIMAGE, 0, 0) != 0);
}

#[test]
fn the_trace_log() {
    use crate::window::settings::settings_id::*;
    let w = Window::open("trace");
    let file = crate::log::path().unwrap();
    let set = |on: usize| { settings_tab(&w, 5); win::send(w.part(Kind::Settings, TRACE), BM_SETCHECK, on, 0); w.press(Kind::Settings, SAVE); };
    set(1);
    w.choose("Vocal");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.lines().any(|l| l.ends_with("Selected configuration Vocal")), "{text}");
    set(0);
    assert!(!file.exists());
}

#[test]
fn small_windows_have_room_in_every_language() {
    use crate::window::notes::{notes_id::*, Release};
    let w = Window::open("notes room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| {
            a.texts = crate::lang::Texts::new(language);
            a.state.remember("General", "Windows Build Number", "1");
            a.choose_mode();
            a.check_windows((26200, 12345));
            (a.state.config.device, a.state.config.device_guid) = ("Headphones (a sound device)".into(), "{0}".into());
            a.check_device();
            a.show_release(Release { version: "10.20".into(), notes: String::new(), setup: None });
            a.open_slider(0);
            a.open_translate();
        });
        for (kind, id) in [(Kind::Mode, EASY), (Kind::Updated, HIDE), (Kind::NotInstalled, HIDE), (Kind::NewVersion, HIDE), (Kind::Slider, TIPS), (Kind::Translate, 101)] {
            tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            w.app(|a| a.close_panel(kind));
        }
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

/// The mouse over the graph, in its own coordinates.
fn at((x, y): (i32, i32)) -> isize { (y as i16 as u16 as isize) << 16 | x as i16 as u16 as isize }

impl Window {
    fn plot(&self) -> HWND { self.part(Kind::Graph, crate::window::graph::graph_id::PLOT) }
    fn dot(&self, band: usize) -> (i32, i32) { crate::graph::dot(self.plot(), band) }
    fn mouse(&self, msg: u32, w: usize, p: (i32, i32)) { win::send(self.plot(), msg, w, at(p)); self.pump(); }
    fn drag(&self, from: (i32, i32), to: (i32, i32)) {
        self.mouse(WM_LBUTTONDOWN, 1, from);
        self.mouse(WM_MOUSEMOVE, 1, ((from.0 + to.0) / 2, (from.1 + to.1) / 2));
        self.mouse(WM_MOUSEMOVE, 1, to);
        self.mouse(WM_LBUTTONUP, 0, to);
    }
    fn band(&self, i: usize) -> peace_core::model::Band { self.app(|a| a.state.speaker().bands[i]) }
    fn graph_key(&self, key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
        self.app(|a| { let h = a.panels.iter().find(|p| p.kind == Kind::Graph).unwrap().hwnd; a.panel_key(h, key) })
    }
}

#[test]
fn the_graph_moves_filters() {
    use crate::{graph::{FREQUENCIES, GAINS, PREAMP}, window::graph::graph_id::*};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut w = Window::open("graph");
    let ini = w.dir.join("peace.ini");
    w.click(id::GRAPH);
    assert_eq!(stored(&ini, "General", "Graph Show").as_deref(), Some("1"));
    // Without the two switches there are no dots.
    let nobody = w.dot(3);
    w.mouse(WM_LBUTTONDOWN, 1, nobody);
    w.mouse(WM_LBUTTONUP, 0, nobody);
    assert!(w.app(|a| a.graph.chosen.is_empty()));
    w.press(Kind::Graph, SWITCHES + GAINS as u16);
    assert_eq!(stored(&ini, "GUI graph", "Adjust Gains").as_deref(), Some("1"));
    // Up by 2 dB; the frequency stays.
    let (before, from) = (w.band(3), w.dot(3));
    let height = w.app(|a| crate::graph::frame(a.plot().unwrap()).unwrap().size().1 / a.state.limits.gain);
    w.drag(from, (from.0 + 40, from.1 - height.round() as i32));
    let after = w.band(3);
    // A pixel is a little more than 0.1 dB.
    assert!((after.gain - before.gain - 2.0).abs() < 0.15 && after.freq == before.freq, "{} {}", before.gain, after.gain);
    assert!(w.app(|a| a.graph.chosen.iter().copied().eq([3]) && a.selected_band == Some(3)));
    // The fields of the main window have the colour of the dot.
    assert_eq!((crate::window::graph::marked(band(3, id::GAIN)), crate::window::graph::marked(band(3, id::FREQ)), crate::window::graph::marked(0)), (Some(0xA0A000), None, None));
    w.check("dragging a dot");
    // Two at once, now with frequencies.
    w.press(Kind::Graph, SWITCHES + FREQUENCIES as u16);
    let (a, b) = (w.band(3), w.band(5));
    let from = w.dot(5);
    w.drag(from, (from.0 + 30, from.1));
    let (a2, b2) = (w.band(3), w.band(5));
    assert!(a2.freq > a.freq && b2.freq > b.freq && (a2.gain, b2.gain) == (a.gain, b.gain));
    assert!((a2.freq / a.freq - b2.freq / b.freq).abs() < 0.03, "{} {}", a2.freq / a.freq, b2.freq / b.freq);
    // A click takes one of them out again, a click beside all of them the rest.
    w.drag(w.dot(3), w.dot(3));
    assert!(w.app(|a| a.graph.chosen.iter().copied().eq([5])));
    w.mouse(WM_LBUTTONDOWN, 1, (60, 60));
    w.mouse(WM_LBUTTONUP, 0, (60, 60));
    assert!(w.app(|a| a.graph.chosen.is_empty() && a.graph.last.is_none()) && crate::window::graph::marked(band(5, id::GAIN)).is_none());
    // The right button, the wheel and the wheel with Ctrl.
    w.mouse(WM_RBUTTONDOWN, 2, w.dot(3));
    assert_eq!(w.band(3).gain, 0.0);
    w.mouse(WM_MOUSEWHEEL, 120 << 16, w.dot(3));
    assert_eq!(w.band(3).gain, 1.0);
    let q = w.band(3).q;
    w.mouse(WM_MOUSEWHEEL, 120 << 16 | 8, w.dot(3));
    assert_eq!(w.band(3).q, (q * 110.0).round() / 100.0);
    w.mouse(WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16 | 8, w.dot(3));
    assert!((w.band(3).q - q).abs() < 0.02);
    // Keys.
    let freq = w.band(3).freq;
    assert!(w.graph_key(VK_UP) && w.graph_key(VK_RIGHT) && !w.graph_key(VK_TAB));
    assert_eq!(w.band(3).gain, 2.0);
    assert!(w.band(3).freq > freq);
    assert!(w.graph_key(VK_LEFT) && w.graph_key(VK_DOWN));
    assert!((w.band(3).freq - freq).abs() <= 1.0 && w.band(3).gain == 1.0);
    w.check("keys in the graph");
    // The dots follow the pre amplifying when it is in the graph.
    let before = w.dot(3).1;
    w.enter(id::PREAMP, "-6");
    assert_eq!(w.dot(3).1, before);
    w.press(Kind::Graph, SWITCHES + PREAMP as u16);
    assert!(w.dot(3).1 > before);
    // Nothing leaves the limits.
    w.drag(w.dot(3), (w.dot(3).0 - 3000, -3000));
    assert_eq!((w.band(3).freq, w.band(3).gain), (10.0, w.app(|a| a.state.limits.gain)));
    w.check("leaving the graph");
    // Closing the program keeps the graph for the next start, its own button does not.
    w.close();
    assert_eq!(stored(&ini, "General", "Graph Show").as_deref(), Some("1"));
    w.start("English");
    w.app(|a| a.graph_at_start());
    assert!(w.app(|a| a.graph.settings.on[GAINS] && a.plot().is_some()));
    w.press(Kind::Graph, 2);
    // WM_CLOSE of a panel is posted, not one of our messages.
    w.app(|a| { let h = a.plot().map(win::parent); if let Some(h) = h { win::send(h, WM_CLOSE, 0, 0); } });
    w.pump();
    assert!(w.app(|a| a.plot().is_none()));
    assert_eq!(stored(&ini, "General", "Graph Show").as_deref(), Some("0"));
}

#[test]
fn settings_of_the_graph() {
    use crate::{graph::*, window::graph::graph_id::*};
    let mut w = Window::open("graph settings");
    let ini = w.dir.join("peace.ini");
    w.click(id::GRAPH);
    w.press(Kind::Graph, SETTINGS);
    let n = |i: usize| w.app(|a| a.graph.settings.n[i]);
    let list = |i: u16, line: usize| { w.pick(Kind::GraphSettings, LISTS + i, line); win::send(win::parent(w.part(Kind::GraphSettings, LISTS + i)), WM_COMMAND, (LISTS + i) as usize | (CBN_SELCHANGE as usize) << 16, 0); w.pump(); };
    for (i, setting, line, value) in [(0, STEP, 0, 1.0), (3, PEN, 4, 5.0), (6, FONT, 7, 11.0), (7, LIMIT, 2, -10.0), (8, SCALE, 2, 3.0), (9, DOT, 13, 20.0), (10, SET, 5, 6.0)] {
        list(i, line);
        assert_eq!(n(setting), value, "list {i}");
    }
    assert_eq!((stored(&ini, "GUI graph", "Font Size").as_deref(), stored(&ini, "GUI graph", "Gain Limit").as_deref(), stored(&ini, "GUI graph", "Frequencies Set").as_deref()), (Some("11"), Some("-10"), Some("6")));
    // The gain scale of a measurement stays inside.
    assert!(n(MEASURE_RANGE) + n(MEASURE_OFFSET) <= w.app(|a| a.state.limits.gain) - 10.0);
    let field = |id: u16, text: &str| { let h = w.part(Kind::GraphSettings, id); win::set_text(h, text); win::send(win::parent(h), WM_COMMAND, id as usize | (EN_KILLFOCUS as usize) << 16, 0); w.pump(); };
    // Turned round and too close together.
    field(LOW, "500");
    field(HIGH, "50");
    let span = w.app(|a| a.graph.settings.span());
    assert_eq!((span.0.round(), span.1.round()), (50.0, 500.0));
    field(HIGH, "60");
    assert_eq!(w.app(|a| a.graph.settings.span().1.round()), 150.0);
    field(DELTAS, "0");
    field(DELTAS + 2, "25");
    assert_eq!((n(GAIN_DELTA), w.app(|a| a.graph.settings.quality_delta)), (0.01, 25.0));
    // Colours: first in the settings, with a theme that has some in its file.
    w.answer(&["0x123456"]);
    w.press(Kind::GraphSettings, COLORS + CURVE as u16);
    assert_eq!((w.app(|a| a.graph.settings.colors[CURVE]), stored(&ini, "GUI graph", "Color").as_deref()), (0x123456, Some("1193046")));
    w.press(Kind::GraphSettings, SWITCHES + GRID as u16);
    assert_eq!(stored(&ini, "GUI graph", "Show Grid").as_deref(), Some("0"));
    w.close();
    fs::create_dir_all(w.dir.join("Theme")).unwrap();
    fs::write(w.dir.join("Theme").join("graphtheme.ini"), "[GUI graph]\r\nColor=255\r\n").unwrap();
    w.start("English");
    w.app(|a| a.new_look());
    w.click(id::GRAPH);
    assert_eq!(w.app(|a| (a.graph.settings.colors[CURVE], a.graph.settings.on[GRID], a.graph.settings.n[FONT])), (255, false, 11.0));
    w.press(Kind::Graph, SETTINGS);
    w.answer(&["0x000100"]);
    w.press(Kind::GraphSettings, COLORS + LABELS as u16);
    assert_eq!((stored(&w.dir.join("Theme").join("graphtheme.ini"), "GUI graph", "Label Color").as_deref(), stored(&ini, "GUI graph", "Label Color")), (Some("256"), None));
    w.press(Kind::GraphSettings, RESET);
    assert_eq!(w.app(|a| a.graph.settings.colors[CURVE]), 0x00C000);
    assert_eq!(stored(&ini, "GUI graph", "Color").as_deref(), Some("1193046"));
    // Closing the graph takes its settings along.
    w.click(id::GRAPH);
    assert!(w.app(|a| a.panels.is_empty()));
}

#[test]
fn measurements_pictures_and_saving() {
    use crate::{graph::*, window::graph::graph_id::*};
    let w = Window::open("graph files");
    let enabled = |id: u16| win::style(w.part(Kind::Graph, id)) & WS_DISABLED.0 == 0;
    w.click(id::GRAPH);
    assert!(!enabled(CLEAR) && !enabled(FIELDS) && !enabled(FIELDS + VEIL as u16));
    let (good, bad) = (w.dir.join("rew.txt"), w.dir.join("other.txt"));
    fs::write(&good, "* Measured by REW V5.20\r\n20 60\r\n200 65\r\n2000 70\r\n20000 60\r\n").unwrap();
    fs::write(&bad, "20 60\r\n").unwrap();
    w.answer(&[bad.to_str().unwrap()]);
    w.press(Kind::Graph, IMPORT);
    assert!(!enabled(CLEAR));
    w.answer(&[good.to_str().unwrap()]);
    w.press(Kind::Graph, IMPORT);
    assert!(enabled(CLEAR) && enabled(FIELDS) && enabled(FIELDS + 1) && !enabled(FIELDS + VEIL as u16));
    let field = |id: u16, text: &str| { let h = w.part(Kind::Graph, id); win::set_text(h, text); win::send(win::parent(h), WM_COMMAND, id as usize | (EN_KILLFOCUS as usize) << 16, 0); w.pump(); win::text(h) };
    let limit = w.app(|a| a.state.limits.gain);
    assert_eq!(field(FIELDS, "10"), "10");
    assert_eq!(field(FIELDS + 1, "999"), num::text(limit - 10.0));
    assert_eq!(field(FIELDS + 1, "-5"), "-5");
    assert_eq!(field(FIELDS, "999"), num::text(limit + 5.0));
    // Saved: everything, and only the curve, which knows where it belongs.
    let folder = w.dir.join("Peace-rs graph saves");
    let saved = |kind: &str| -> Vec<PathBuf> { let mut all: Vec<_> = fs::read_dir(&folder).map(|d| d.map(|f| f.unwrap().path()).filter(|p| p.extension().unwrap() == kind).collect()).unwrap_or_default(); all.sort(); all };
    let save = |whole: bool| {
        let h = w.part(Kind::Graph, PLOT);
        win::post(win::parent(h), WM_NULL, 0, 0);
        w.app(|a| a.open_graph_save());
        w.press(Kind::GraphSave, if whole { WHOLE } else { ONLY_CURVE });
        w.press(Kind::GraphSave, SAVE_BUTTON);
    };
    save(true);
    save(true);
    save(false);
    let (png, curve) = (saved("png"), saved(CURVE_FILE));
    assert_eq!((png.len(), curve.len()), (2, 1), "{png:?} {curve:?}");
    assert!(png[1].file_name().unwrap().to_str().unwrap().ends_with("002.png"));
    assert!(png.iter().chain(&curve).all(|f| fs::read(f).unwrap().starts_with(b"\x89PNG")));
    let picture = Overlay::open(&curve[0]).unwrap();
    assert_eq!((picture.tag("MinFreq"), picture.tag("MaxFreq"), picture.tag("GainRange"), picture.tag("nothing")), (Some(10.0), Some(20893.0), Some(limit), None));
    // It lies exactly over this graph, also when that shows other gains.
    w.app(|a| { a.graph.settings.n[LIMIT] = 5.0; assert!(a.open_picture(&curve[0])); });
    let s = w.app(|a| a.graph.settings.clone());
    assert!(!s.on[FLIP] && s.n[VEIL] == 0.0 && s.n[SIZE_X] == 1.0 && (s.n[SIZE_Y] - limit / (limit + 5.0)).abs() < 1e-9 && (s.n[MOVE_Y] * 2.0 + s.n[SIZE_Y] - 1.0).abs() < 1e-9, "{s:?}");
    // Other pictures are chosen in the window; no picture is an error.
    w.answer(&[bad.to_str().unwrap()]);
    w.press(Kind::Graph, PICTURE);
    w.answer(&[png[0].to_str().unwrap()]);
    w.press(Kind::Graph, PICTURE);
    assert!(enabled(FIELDS + VEIL as u16));
    assert_eq!(field(FIELDS + VEIL as u16, "200"), "95");
    assert_eq!(field(FIELDS + MOVE_X as u16, "-12,5"), "-12.5");
    assert_eq!(w.app(|a| a.graph.settings.n[MOVE_X]), -0.125);
    assert_eq!(field(FIELDS + SIZE_Y as u16, "0"), "1");
    w.press(Kind::Graph, SWITCHES + FLIP as u16);
    // A curve with straight frequencies is not saved.
    w.app(|a| a.graph.settings.n[SET] = 3.0);
    save(false);
    assert_eq!(saved(CURVE_FILE).len(), 1);
    save(true);
    assert_eq!(saved("png").len(), 3);
    w.press(Kind::Graph, CLEAR);
    assert!(!enabled(CLEAR) && !enabled(FIELDS));
}

#[test]
fn the_graph_windows_have_room_in_every_language() {
    use crate::window::graph::graph_id::*;
    let w = Window::open("graph room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); });
        w.click(id::GRAPH);
        w.app(|a| { a.open_graph_settings(); a.open_graph_save(); });
        for (kind, id) in [(Kind::GraphSettings, 2), (Kind::GraphSave, 2), (Kind::Graph, PLOT)] {
            tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            w.app(|a| a.close_panel(kind));
        }
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

/// Waits until Equalizer APO gets exactly this.
#[track_caller]
fn sends(w: &Window, wanted: &str) {
    let start = Instant::now();
    loop {
        let now = fs::read(w.dir.join("peace.txt")).map(|b| ini::decode(&b)).unwrap_or_default();
        if now == wanted { return; }
        assert!(start.elapsed() < Duration::from_secs(5), "{now}\n--- instead of\n{wanted}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn lines_of(w: &Window, kind: Kind, id: u16) -> Vec<String> {
    let h = w.part(kind, id);
    (0..win::send(h, LB_GETCOUNT, 0, 0).max(0) as usize).map(|i| {
        let mut text = vec![0u16; win::send(h, LB_GETTEXTLEN, i, 0) as usize + 1];
        let n = win::send(h, LB_GETTEXT, i, text.as_mut_ptr() as isize) as usize;
        String::from_utf16_lossy(&text[..n])
    }).collect()
}

/// Closes a window like its X does. `id` is any of its controls.
fn close_window(w: &Window, kind: Kind, id: u16) {
    win::send(win::parent(w.part(kind, id)), WM_CLOSE, 0, 0);
    w.pump();
}

/// Clicks on a line of a list.
fn click_line(w: &Window, kind: Kind, id: u16, text: &str) {
    let i = lines_of(w, kind, id).iter().position(|l| l == text).unwrap_or_else(|| panic!("no {text} in {id}: {:?}", lines_of(w, kind, id)));
    let h = w.part(kind, id);
    win::send(h, LB_SETCURSEL, i, 0);
    win::send(win::parent(h), WM_COMMAND, id as usize | (LBN_SELCHANGE as usize) << 16, h.0 as isize);
    w.pump();
}

#[test]
fn configurations_beside_the_chosen_one() {
    use crate::window::automation::automation_id::*;
    const K: Kind = Kind::Automation;
    let mut w = Window::open("automation");
    let names = w.app(|a| a.state.presets.clone());
    let others: Vec<String> = names.iter().filter(|n| *n != "Rock").cloned().collect();
    let (one, two) = (others[0].as_str(), others[1].as_str());
    let (one_text, rock) = (w.expected(one), w.expected("Rock"));
    w.click(id::AUTOMATION);
    assert_eq!(lines_of(&w, K, FOR_ALWAYS), names);

    // Always active: its commands come first, and the main list has a plus.
    click_line(&w, K, FOR_ALWAYS, one);
    w.press(K, ADD_ALWAYS);
    assert_eq!(lines_of(&w, K, ALWAYS), [one]);
    sends(&w, &format!("{one_text}\r\n{rock}"));
    let main_list = || w.app(|a| { let h = a.item(id::PRESETS).unwrap(); let i = a.state.presets.iter().position(|p| p == one).unwrap(); let mut t = [0u16; 200]; let n = win::send(h, LB_GETTEXT, i, t.as_mut_ptr() as isize) as usize; String::from_utf16_lossy(&t[..n]) });
    assert!(main_list().starts_with(&format!("+{one}")), "{}", main_list());
    // It can only be there once.
    w.press(K, ADD_ALWAYS);
    assert_eq!(lines_of(&w, K, ALWAYS), [one]);
    // The chosen one counts once, unless the user wants it twice.
    click_line(&w, K, FOR_ALWAYS, "Rock");
    w.press(K, ADD_ALWAYS);
    sends(&w, &format!("{one_text}\r\n{rock}"));
    w.press(K, ONCE);
    sends(&w, &format!("{one_text}\r\n{rock}\r\n{rock}"));
    w.press(K, ONCE);
    click_line(&w, K, ALWAYS, "Rock");
    assert_eq!(lines_of(&w, K, ALWAYS), [one]);

    // A set remembers them together with the chosen one.
    w.press(K, SAVE_SET);
    win::set_text(w.part(Kind::Set, NAME), "Evening");
    w.pick(Kind::Set, crate::window::keys::key_id::KEY, 5);
    w.press(Kind::Set, WITH_MAIN);
    w.press(Kind::Set, SAVE);
    assert!(w.dir.join("Evening.peaceset").exists());
    let key = w.app(|a| a.state.sets[0].1.key.clone());
    assert_eq!(lines_of(&w, K, SETS), [format!("Evening <{key}>")]);
    click_line(&w, K, ALWAYS, one);
    sends(&w, &rock);
    assert_eq!(win::text(w.part(K, SAVE_SET)), "* Save");
    w.app(|a| a.activate(two));
    click_line(&w, K, SETS, &format!("Evening <{key}>"));
    assert_eq!((lines_of(&w, K, ALWAYS), w.app(|a| a.state.selected.clone())), (vec![one.to_string()], "Rock".to_string()));
    sends(&w, &format!("{one_text}\r\n{rock}"));
    assert_eq!(win::text(w.part(K, SAVE_SET)), "Save");

    // Configurations that a key switches.
    let two_text = w.expected(two);
    click_line(&w, K, FOR_KEYS, two);
    w.press(K, ADD_OFF);
    assert_eq!((lines_of(&w, K, KEYS_OFF), lines_of(&w, K, KEYS_ON).len()), (vec![two.to_string()], 0));
    sends(&w, &format!("{one_text}\r\n{rock}"));
    w.app(|a| a.act(crate::hotkey::Action::Preset(two.into())));
    assert_eq!((lines_of(&w, K, KEYS_ON), w.app(|a| a.state.selected.clone())), (vec![two.to_string()], "Rock".to_string()));
    sends(&w, &format!("{one_text}\r\n{two_text}\r\n{rock}"));
    // Without automation everything beside the chosen one is silent, and the key does nothing.
    w.app(|a| a.set_automatic(false));
    sends(&w, &rock);
    w.app(|a| a.act(crate::hotkey::Action::Preset(two.into())));
    assert_eq!(lines_of(&w, K, KEYS_ON), [two]);
    w.app(|a| a.set_automatic(true));

    // The menu in the notification area says and does the same.
    use crate::window::tray::Line;
    let menu = |w: &Window| w.app(|a| a.tray_submenus());
    let titles = |w: &Window| menu(w).into_iter().map(|s| s.0).collect::<Vec<_>>();
    assert_eq!(titles(&w), ["3 active configurations", "Configurations", "Hotkey configurations", "Sets of configurations"]);
    assert_eq!(menu(&w)[0].1.iter().map(|l| l.0.clone()).collect::<Vec<_>>(), ["Main screen: Rock".to_string(), format!("Always active: {one}"), format!("Hotkey active: {two}")]);
    assert_eq!(menu(&w)[1].1.iter().filter(|l| l.1).map(|l| l.2.clone()).collect::<Vec<_>>(), [Line::Preset("Rock".into())]);
    w.app(|a| a.tray_line(Line::Switch(two.into())));
    assert_eq!(menu(&w)[2].1, [(two.to_string(), false, Line::Switch(two.into()))]);
    w.app(|a| a.tray_line(Line::Switch(two.into())));
    w.app(|a| a.tray_line(Line::Set("Evening".into())));
    assert!(menu(&w)[3].1[0].1);
    let about = w.app(|a| a.about_preset("Rock").unwrap());
    assert!(about.starts_with("Rock\r\nDevice: All devices\r\nSpeaker All is equalized"), "{about}");
    w.app(|a| a.set_automatic(false));
    assert_eq!(titles(&w), ["Configurations", "Sets of configurations"]);
    w.app(|a| a.set_automatic(true));

    // Everything is there again after the next start, also what was renamed.
    w.app(|a| { a.state.rename(one, "Renamed").unwrap(); a.fill_presets(); });
    w.close();
    w.start("English");
    let auto = w.app(|a| a.state.auto.clone());
    assert_eq!((auto.always, auto.keys), (vec!["Renamed".to_string()], vec![(two.to_string(), true)]));
    assert_eq!(w.app(|a| a.state.sets[0].1.clone()).presets, ["Renamed"]);
    sends(&w, &format!("{one_text}\r\n{two_text}\r\n{rock}"));
    // A deleted one is gone everywhere.
    w.app(|a| a.activate(two));
    w.answer(&["yes"]);
    w.click(id::DELETE);
    assert!(w.app(|a| a.state.auto.keys.is_empty()));
    // The set can go, too.
    w.click(id::AUTOMATION);
    click_line(&w, K, SETS, &format!("Evening <{key}>"));
    w.answer(&["yes"]);
    w.press(K, DELETE_SET);
    assert!(!w.dir.join("Evening.peaceset").exists() && lines_of(&w, K, SETS).is_empty());
}

#[test]
fn programs_and_devices_choose_a_configuration() {
    use crate::{audio::Device, window::automation::automation_id::*};
    const K: Kind = Kind::Automation;
    let w = Window::open("rules");
    let two = w.app(|a| a.state.presets.iter().find(|n| *n != "Rock").cloned().unwrap());
    let device = |name: &str, guid: &str, default, input| Device { guid: guid.into(), name: name.into(), rate: 48000, default, input };
    let devices = |all: Vec<Device>| w.app(|a| { *a.audio.devices.lock().unwrap() = all; a.follow_devices(); a.state.selected.clone() });
    let all = |first: bool, input: bool| vec![device("Speakers", "{1}", first, false), device("Headphones", "{2}", !first, false), device("Microphone", "{3}", input, true), device("Other microphone", "{4}", !input, true)];
    assert_eq!(devices(all(true, true)), "Rock");

    // This very program is in the list of all of them.
    w.app(|a| a.show_automation());
    w.press(K, SHOW_ALL);
    let own = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    click_line(&w, K, FOR_PROGRAM, &two);
    click_line(&w, K, PROGRAMS, &own);
    w.press(K, ADD_PROGRAM);
    assert_eq!(lines_of(&w, K, PROGRAM_RULES), [format!("{own} activates {two}")]);
    // With numbers the rule still only has the name.
    w.press(K, SHOW_NUMBERS);
    let line = lines_of(&w, K, PROGRAMS).into_iter().find(|l| l.starts_with(&own)).unwrap();
    assert!(line.ends_with(&format!(" - {}", std::process::id())), "{line}");

    let run = |all: &[(u32, &str)]| w.app(|a| { a.follow_programs(&all.iter().map(|(n, s)| (*n, s.to_string())).collect::<Vec<_>>()); a.state.selected.clone() });
    let name = own.to_uppercase();
    assert_eq!(run(&[(5, "other.exe")]), "Rock");
    assert_eq!(run(&[(5, "other.exe"), (7, &name)]), two);
    // The first one ends, but there is a second one.
    assert_eq!(run(&[(9, &name)]), two);
    // What the user chooses meanwhile stays.
    w.app(|a| a.activate("Rock"));
    assert_eq!(run(&[(9, &name)]), "Rock");
    w.app(|a| a.activate(&two));
    assert_eq!(run(&[(5, "other.exe")]), "Rock");
    // Nothing to go back to when the configuration was chosen before.
    w.app(|a| a.activate(&two));
    assert_eq!(run(&[(9, &name)]), two);
    assert_eq!(run(&[]), two);

    // Devices: only a change counts, also of microphones.
    click_line(&w, K, FOR_DEVICE, "Rock");
    click_line(&w, K, DEVICES, "Headphones");
    w.press(K, ADD_DEVICE);
    click_line(&w, K, FOR_DEVICE, &two);
    click_line(&w, K, DEVICES, "Other microphone");
    w.press(K, ADD_DEVICE);
    assert_eq!(lines_of(&w, K, DEVICE_RULES), ["Headphones selection activates Rock".to_string(), format!("Other microphone selection activates {two}")]);
    assert_eq!(devices(all(true, true)), two);
    assert_eq!(devices(all(false, true)), "Rock");
    assert_eq!(devices(all(false, false)), two);
    w.app(|a| a.set_automatic(false));
    assert_eq!(devices(all(true, false)), two);
    assert_eq!(devices(all(false, false)), two);
    w.app(|a| a.set_automatic(true));
    // A device got another name, and an old rule has no number.
    w.app(|a| { a.state.auto.devices[1].guid.clear(); a.state.store_automation(); });
    let mut renamed = all(false, false);
    renamed[1].name = "New headphones".into();
    devices(renamed);
    let rules = w.app(|a| a.state.auto.devices.clone());
    assert_eq!((rules[0].name.as_str(), rules[1].guid.as_str()), ("New headphones", "{4}"));

    // A line only goes after a question if the user wants one.
    w.press(K, CONFIRM);
    click_line(&w, K, PROGRAM_RULES, &format!("{own} activates {two}"));
    assert_eq!(lines_of(&w, K, PROGRAM_RULES).len(), 1);
    w.answer(&["yes"]);
    click_line(&w, K, PROGRAM_RULES, &format!("{own} activates {two}"));
    assert!(lines_of(&w, K, PROGRAM_RULES).is_empty());

    // The settings of the sounds.
    w.press(K, SOUNDS);
    assert_eq!(w.app(|a| a.state.settings.string("General", "Automation Sound Hotkey Configuration")), "0");
    w.pick(K, SOUNDS + 21, 4);
    w.choose_in(K, SOUNDS + 21);
    assert_eq!(w.app(|a| a.state.settings.string("General", "Automation Sound Device Sound")), "3");
}

#[test]
fn the_message_about_loud_configurations() {
    use crate::window::automation::automation_id::*;
    let w = Window::open("gain");
    w.app(|a| a.state.remember("General", "Automation Hide Message", "0"));
    w.click(id::AUTOMATION);
    let open = |kind| w.app(|a| a.panels.iter().any(|p| p.kind == kind));
    assert!(open(Kind::AboutGain) && !open(Kind::Automation));
    w.press(Kind::AboutGain, UNDERSTOOD);
    close_window(&w, Kind::AboutGain, UNDERSTOOD);
    assert!(!open(Kind::AboutGain) && open(Kind::Automation));
    assert_eq!(w.app(|a| a.state.settings.string("General", "Automation Hide Message")), "1");
}

#[test]
fn automation_has_room_in_every_language() {
    use crate::window::{automation::automation_id::*, tabs::TABS};
    let w = Window::open("automation room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.state.remember("General", "Automation Hide Message", "0"); });
        w.click(id::AUTOMATION);
        let mut look = |kind, id, name: &str| tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {name}: {t}")));
        look(Kind::AboutGain, UNDERSTOOD, "message");
        close_window(&w, Kind::AboutGain, UNDERSTOOD);
        for tab in 1..6 {
            if tab > 1 { w.press(Kind::Automation, TABS + tab); }
            look(Kind::Automation, HELP, &format!("tab {tab}"));
        }
        w.press(Kind::Automation, TABS + 1);
        w.press(Kind::Automation, SAVE_SET);
        look(Kind::Set, SAVE, "set");
        w.app(|a| a.close_panel(Kind::Automation));
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

/// Another program that sends messages to the window with the known name.
struct Remote(HWND);

impl Remote {
    fn ask(&self, group: u32, what: usize, value: isize) -> isize { win::send(self.0, WM_APP + group, what, value) }

    fn name(&self, what: usize, number: usize, name: &str) -> isize {
        let data: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let copy = COPYDATASTRUCT { dwData: number, cbData: data.len() as u32 * 2, lpData: data.as_ptr() as _ };
        win::send(self.0, WM_COPYDATA, what, &copy as *const _ as isize)
    }
}

#[test]
fn other_programs_control_everything() {
    let w = Window::open("control");
    fs::write(w.dir.join("Rock.peace"), ini::encode(&w.read("Rock.peace").replacen("[General]", "[General]\r\nId=7", 1))).unwrap();
    fs::write(w.dir.join("Evening.peaceset"), "[General]\r\nId=12\r\n[Always]\r\n").unwrap();
    w.app(|a| a.state.list_presets());
    let r = Remote(control::listen(w.h, windows::core::w!("Peace window messages, a test")));

    // Configurations by name and by number.
    assert_eq!((r.name(0, 0, "vocal"), r.name(0, 0, "No such"), r.name(0, 0, ""), r.name(9, 0, "x")), (1, -6, -10, -5));
    assert_eq!(win::send(r.0, WM_COPYDATA, 0, 0), -7);
    w.check("Vocal by name");
    sends(&w, &w.expected("Vocal"));
    assert_eq!((r.ask(2, 0, 7), r.ask(2, 0, 8), r.ask(2, 0, 0), r.ask(2, 5, 0)), (1, -6, -6, 7));
    assert_eq!(w.app(|a| a.state.title()), "Rock");
    sends(&w, &w.expected("Rock"));
    assert_eq!((r.ask(2, 4, 30), r.ask(2, 3, 0), r.ask(2, 0, 30)), (1, 1, 1));
    assert_eq!((r.name(3, 31, "Мой бас"), r.name(3, 0, r"..\bad"), r.ask(2, 0, 31)), (1, -6, 1));
    assert!(w.read("Мой бас.peace").contains("Id=31") && !w.dir.parent().unwrap().join("bad.peace").exists());
    assert_eq!((r.ask(2, 10, 31), r.ask(2, 20, 12), r.ask(2, 20, 13), r.ask(2, 99, 0)), (-7, 1, -6, -5));
    w.app(|a| a.state.auto.keys.push(("Rock".into(), false)));
    assert_eq!([13, 10, 13, 12, 12, 11, 13].map(|what| r.ask(2, what, 30)), [1, 1, 2, 1, 2, 1, 1]);

    // The switch and the mute, with their answers.
    assert_eq!([3, 0, 1, 3, 2, 3].map(|what| r.ask(3, what, 0)), [1, 2, 2, 2, 1, 1]);
    assert_eq!([9, 7, 6, 6, 9, 8].map(|what| r.ask(5, what, 0)), [2, 2, 1, 2, 1, 2]);
    assert!(w.app(|a| a.state.on && !a.state.muted));

    // Values, also negative ones the way programs with 32 bits send them.
    assert_eq!((r.ask(5, 0, -6), r.ask(5, 4, 0), r.ask(5, 3, 0xFFFF_FA24), r.ask(5, 5, 0)), (1, -6, 1, -7500));
    assert_eq!((r.ask(21, 1, 2500), r.ask(21, 5, 0), r.ask(5, 5, 0)), (1, 2500, 2500));
    assert_eq!((r.ask(5, 0, 900), r.ask(5, 4, 0)), (1, 30));
    w.check("pre amplifying");
    assert_eq!((r.ask(103, 1, 4500), r.ask(103, 2, -2), r.ask(103, 5, 0)), (1, 1, 2500));
    assert_eq!((r.ask(103, 6, 440), r.ask(103, 7, 10), r.ask(103, 8, 0)), (1, 1, 450));
    assert_eq!((r.ask(103, 9, 1410), r.ask(103, 11, 0)), (1, 1410));
    assert_eq!([12, 13, 13, 14, 15].map(|what| r.ask(103, what, 0)), [2, 1, 2, 1, 1]);
    assert_eq!((r.ask(103, 16, 3), r.ask(103, 16, 3), r.ask(103, 17, 0), r.ask(103, 16, 19)), (1, 2, 3, -7));
    w.check("one slider");
    let count = r.ask(22, 13, 0);
    assert_eq!((r.ask(22, 14, 0), r.ask(22, 13, 0), r.ask(22, 15, 0), r.ask(22, 13, 0), r.ask(101 + count as u32, 0, 1)), (1, count + 1, 1, count, -6));
    assert_eq!((r.ask(22, 0, 3), r.ask(22, 2, 1), r.ask(101, 4, 0), r.ask(22, 8, 1), r.ask(101, 17, 0)), (1, 1, 4, 1, 1));
    assert_eq!([12, 10, 10, 11, 9].map(|what| r.ask(22, what, 0)), [1, 1, 2, 1, 2]);
    w.check("all sliders");

    // Speakers: which one is shown and what it is for.
    assert_eq!((r.ask(20, 1, 0), r.ask(20, 0, 1), r.ask(20, 0, 99)), (1, 2, -6));
    let targets = || w.app(|a| a.state.speaker().targets.clone());
    assert_eq!((r.ask(20, 3, 0), r.ask(20, 8, 1), targets().as_str(), r.ask(20, 4, 1), targets().as_str()), (1, 1, "R", 1, "L R"));
    assert_eq!((r.ask(20, 9, 0), r.ask(20, 3, 0), r.ask(20, 8, 0), r.ask(20, 4, 0), targets().as_str()), (1, 2, 1, 1, "all"));

    // Effects.
    assert_eq!((r.ask(6, 5, 3250), r.ask(6, 9, 0), r.ask(6, 6, -30), r.ask(6, 8, 0), r.ask(6, 10, 123), r.ask(6, 12, 0)), (1, 3250, 1, -20, 1, 125));
    assert_eq!([39, 38, 38, 38, 36, 36, 39, 35, 39].map(|what| r.ask(6, what, 0)), [1, 2, 3, 1, 1, 2, 2, 1, 1]);
    assert_eq!([30, 29, 29, 29, 28, 30].map(|what| r.ask(6, what, 0)), [1, 2, 3, 1, 1, 3]);
    assert_eq!([3, 0, 0, 3, 2, 1].map(|what| r.ask(6, what, 0)), [2, 1, 2, 1, 2, 2]);

    // The settings window stops everything but the way back.
    assert_eq!((r.ask(0, 0, 0), r.ask(0, 3, 0), r.ask(0, 0, 0), r.ask(3, 3, 0), r.name(0, 0, "Vocal"), r.ask(0, 2, 0), r.ask(0, 2, 0)), (1, 1, 2, -2, -2, 1, 2));
    assert_eq!([7, 4, 4, 7, 6, 11, 9, 8].map(|what| r.ask(1, what, 0)), [1, 1, 2, 2, 1, 1, 1, 1]);
    assert_eq!([13, 10, 10, 12, 12, 11, 11].map(|what| r.ask(4, what, 0)), [2, 1, 2, 2, 1, 1, 2]);
    assert_eq!((r.name(10, 0, "All devices"), r.name(10, 0, "No such device")), (1, -6));

    // Nothing a program can send breaks anything. The device selector stays closed.
    for group in (1..=7).chain(20..=22).chain([101, 118, 199]) {
        for what in 0..60 {
            for value in [-5, 0, 1, 3, 20_001, isize::MAX] { if (group, what) != (7, 1) { r.ask(group, what, value); } }
        }
        if !w.app(|a| a.small) { w.check(&format!("messages of group {group}")); }
    }
    assert_eq!(r.ask(0, 1, 0), 1);
    assert!(with(w.h, |_| ()).is_none(), "still open");
}

#[test]
fn the_control_file_chooses_a_configuration() {
    let w = Window::open("wish");
    let file = w.dir.join("Peace runtime control.ini");
    let wish = |text: &str| {
        fs::write(&file, text).unwrap();
        w.app(|a| a.read_wish());
        w.app(|a| a.state.title())
    };
    assert_eq!(wish("[General]\r\nSelected Configuration=Vocal\r\nShow Main GUI=0\r\n"), "Vocal");
    assert!(!file.exists());
    assert_eq!(wish("[General]\r\nSelected Configuration=Gone\r\n"), "Vocal");
    assert!(!file.exists());
    // Not finished yet.
    assert_eq!(wish("[General]\r\n"), "Vocal");
    assert!(file.exists());
}

#[test]
fn the_levels_of_all_channels() {
    use crate::window::meters::meters_id::*;
    let mut w = Window::open("meters");
    let area = |w: &Window| win::client(win::parent(w.part(Kind::Meters, BARS)));
    win::send(w.item(id::METER), WM_LBUTTONDOWN, 1, 0);
    let mut m = MSG::default();
    // SAFETY: a message of this thread.
    unsafe { if PeekMessageW(&mut m, None, WM_COMMAND, WM_COMMAND, PM_REMOVE).as_bool() { DispatchMessageW(&m); } }
    assert_eq!((area(&w).bottom, win::client(w.part(Kind::Meters, BARS)).right), (32, 310));
    let seen = |w: &Window, id: u16| win::style(w.part(Kind::Meters, id)) & WS_VISIBLE.0 != 0;
    win::send(w.h, crate::audio::CHANNELS, 6, 0);
    assert_eq!((area(&w).bottom, seen(&w, NAMES + 5), seen(&w, NAMES + 6)), (96, true, false));
    win::send(w.h, crate::audio::CHANNEL_CLIP, 3, 1);
    assert_eq!([LOUD, QUIET, LOUD + 3, QUIET + 3].map(|id| seen(&w, id)), [false, true, true, false]);
    win::send(w.h, crate::audio::CHANNEL_CLIP, 3, 0);
    win::send(w.h, crate::audio::CHANNEL_CLIP, 300, 1);
    assert!(seen(&w, QUIET + 3));

    // A mark stays where the level was, and only what changed is painted.
    let bar = w.part(Kind::Meters, BARS);
    let paints = |l: usize, m: isize| { let before = win::send(bar, PBM_GETSTEP, 0, 0); win::send(bar, level::LENGTH, l, m); win::send(bar, PBM_GETSTEP, 0, 0) - before };
    assert_eq!((paints(100, 100), paints(50, 100), paints(50, 100), paints(50, 90), paints(0, 0)), (1, 1, 0, 1, 1));

    // The bars follow the width of the window, which is remembered. The height belongs to the channels.
    let window = win::parent(bar);
    let r = win::window_rect(window);
    // SAFETY: plain window call.
    unsafe { let _ = SetWindowPos(window, None, 0, 0, r.right - r.left + 90, 700, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
    w.pump();
    assert_eq!((area(&w).bottom, win::client(bar).right), (96, 400));
    w.app(|a| a.close_panel(Kind::Meters));
    w.click(id::METER);
    assert_eq!(win::client(w.part(Kind::Meters, BARS)).right, 400);
    w.close();
    assert!(w.read("peace.ini").contains("Peak Meters Width=400"));
}

#[test]
fn forced_muting() {
    use crate::window::meters::meters_id::*;
    let mut w = Window::open("forced");
    let muted = |w: &Window, volume: usize, on: bool| { win::send(w.h, crate::audio::VOLUME, volume, on as isize); };
    let lights = |w: &Window| [id::NOT_FORCED, id::FORCED].map(|i| win::style(w.item(i)) & WS_VISIBLE.0 != 0);
    assert_eq!(lights(&w), [false, false]);
    win::send(w.h, WM_CONTEXTMENU, w.item(id::ANTICLIP).0 as usize, 0);
    let seen = |w: &Window, id: u16| win::style(w.part(Kind::ForceMute, id)) & WS_VISIBLE.0 != 0;
    let picture = |w: &Window, id: u16| { win::send(win::parent(w.part(Kind::ForceMute, id)), WM_COMMAND, id as usize, 0); w.pump(); };
    picture(&w, OFF);
    assert_eq!((seen(&w, ON), seen(&w, OFF), lights(&w)), (true, false, [true, false]));
    let slider = w.part(Kind::ForceMute, LIMIT);
    win::send(slider, TBM_SETPOS, 1, 70);
    win::send(win::parent(slider), WM_HSCROLL, TB_ENDTRACK as usize, slider.0 as isize);
    w.pump();
    w.press(Kind::ForceMute, FLASH);
    w.press(Kind::ForceMute, LISTENER);
    assert!(seen(&w, INPUT) && !seen(&w, OTHERS) && !seen(&w, OTHERS + 2));
    win::send(w.h, crate::audio::OTHER, 0, 40 | 256);
    assert_eq!([0, 1, 2].map(|n| seen(&w, OTHERS + n)), [false, true, true]);
    assert_eq!(win::text(w.part(Kind::ForceMute, OTHERS + 3)), "40%");
    win::send(w.h, crate::audio::OTHER, 0, -1);
    assert!(!seen(&w, OTHERS + 2));
    win::send(w.h, crate::audio::OTHER, 9, 40);

    // It happens, and ends as soon as somebody switches the sound on again.
    muted(&w, 80, false);
    win::send(w.h, crate::audio::FORCED, 0, 0);
    muted(&w, 80, true);
    assert_eq!((lights(&w), w.text(id::MUTED_LABEL).as_str()), ([false, true], "volume forced muted"));
    assert!(win::text(w.part(Kind::ForceMute, LAST)).starts_with("Last forced muting at "));
    muted(&w, 80, false);
    assert_eq!((lights(&w), w.text(id::MUTED_LABEL).as_str()), ([true, false], ""));
    muted(&w, 80, true);
    assert_eq!(w.text(id::MUTED_LABEL), "volume muted");
    w.close();
    let ini = w.read("peace.ini");
    for line in ["Enabled=1", "Volume=70", "Flash Taskbar=0", "Secondary Device=1", "Last Time=", "Last Date="] { assert!(ini.contains(line), "{line}: {ini}"); }
}

#[test]
fn the_level_windows_have_room_in_every_language() {
    use crate::window::meters::meters_id::*;
    let w = Window::open("level room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| {
            a.texts = crate::lang::Texts::new(language);
            for (key, value) in [("Secondary Device", "1"), ("Include Device", "x"), ("Last Time", "23:59:59"), ("Last Date", "28.12.2026")] { a.state.remember("Forced Muting", key, value); }
            a.open_force_mute();
            a.open_meters();
        });
        for which in 0..2 { win::send(w.h, crate::audio::OTHER, which, 100); }
        win::send(w.h, crate::audio::CHANNELS, 8, 0);
        for (kind, id) in [(Kind::ForceMute, HELP), (Kind::Meters, BARS)] {
            tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            w.app(|a| a.close_panel(kind));
        }
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

impl Window {
    /// Sends something as a MIDI device would.
    fn midi(&self, kind: u8, number: u8, value: u8) {
        win::post(self.h, windows::Win32::Media::MM_MIM_DATA, 0, (kind as u32 | (number as u32) << 8 | (value as u32) << 16) as isize);
        let mut m = MSG::default();
        // SAFETY: a message of this thread.
        unsafe { while PeekMessageW(&mut m, None, windows::Win32::Media::MM_MIM_DATA, windows::Win32::Media::MM_MIM_DATA, PM_REMOVE).as_bool() { DispatchMessageW(&m); } }
        self.pump();
    }
    fn link(&self) -> peace_core::midi::Link { self.app(|a| a.midi.settings.links.last().unwrap().clone()) }
}

#[test]
fn midi_knobs_are_linked_and_turned() {
    use crate::window::midi::midi_id::*;
    use peace_core::midi::{CONTROL, NOTE};
    let mut w = Window::open("midi");
    w.answer(&[]);
    w.click(id::MIDI);
    let on = |w: &Window, id: u16| win::style(w.part(Kind::Midi, id)) & WS_DISABLED.0 == 0;
    let seen = |w: &Window, id: u16| win::style(w.part(Kind::Midi, id)) & WS_VISIBLE.0 != 0;
    assert_eq!([DETECT, KNOBS, LINKS, LOW, REMOVE].map(|i| on(&w, i)), [false; 5]);
    // Nothing happens while it is off.
    w.midi(CONTROL, 7, 100);
    assert_eq!(win::text(w.part(Kind::Midi, DATA)), "");
    let window = win::parent(w.part(Kind::Midi, OFF));
    win::send(window, WM_COMMAND, OFF as usize, 0);
    w.pump();
    assert!(on(&w, DETECT) && seen(&w, ON) && !seen(&w, OFF));

    // A knob for the gain of the second slider.
    let feature = |w: &Window, list: u16, text: &str| {
        let h = w.part(Kind::Midi, list);
        let i = win::send_text(h, CB_FINDSTRINGEXACT, usize::MAX, text);
        assert!(i >= 0, "no {text}");
        w.pick(Kind::Midi, list, i as usize);
    };
    feature(&w, KNOBS, "Gain 2");
    w.press(Kind::Midi, DETECT);
    assert_eq!(win::text(w.part(Kind::Midi, DETECT)), "Stop detecting");
    w.midi(CONTROL, 21, 64);
    assert_eq!(win::text(w.part(Kind::Midi, DATA)), "176 1 21 64");
    assert_eq!(lines_of(&w, Kind::Midi, LINKS), ["Gain 2 - Controller 21, channel 1, minimum -30 maximum 30"]);
    assert_eq!([LOW, HIGH, STEP, DELTA, POSITIONS, MID, PRESET, ANY_CHANNEL, DISABLE].map(|i| on(&w, i)), [true, true, false, true, true, false, false, true, true]);
    // It rests for a moment, so that the same movement changes nothing yet.
    let gain = |w: &Window| w.app(|a| a.state.speaker().bands[1].gain);
    let before = gain(&w);
    w.midi(CONTROL, 21, 127);
    assert_eq!(gain(&w), before);
    w.app(|a| a.state.settings.set("Midi", "Detection Cool Down Delay", "0"));
    let rest = |w: &Window| { w.press(Kind::Midi, DETECT); w.midi(CONTROL, 99, 1); w.press(Kind::Midi, REMOVE); };
    rest(&w);
    click_line(&w, Kind::Midi, LINKS, "Gain 2 - Controller 21, channel 1, minimum -30 maximum 30");
    let set = |w: &Window, id: u16, text: &str| {
        let h = w.part(Kind::Midi, id);
        win::set_text(h, text);
        win::send(win::parent(h), WM_COMMAND, id as usize | (EN_KILLFOCUS as usize) << 16, h.0 as isize);
        w.pump();
    };
    set(&w, LOW, "-12");
    set(&w, HIGH, "99");
    assert_eq!((w.link().low, w.link().high), (-12.0, 30.0));
    set(&w, HIGH, "12");
    w.midi(CONTROL, 21, 127);
    assert_eq!((gain(&w), w.text(band(1, id::GAIN)).as_str()), (12.0, "12"));
    assert_eq!(w.app(|a| a.osd.as_ref().unwrap().text()), "Gain 02: 12 dB\n");
    w.midi(CONTROL, 21, 0);
    assert_eq!(gain(&w), -12.0);
    // Another channel does not count until it is told to.
    w.midi(CONTROL | 3, 21, 127);
    assert_eq!(gain(&w), -12.0);
    w.press(Kind::Midi, ANY_CHANNEL);
    w.midi(CONTROL | 3, 21, 127);
    assert_eq!(gain(&w), 12.0);
    w.press(Kind::Midi, POSITIONS);
    assert!(on(&w, MID) && on(&w, LOWER) && on(&w, HIGHER));
    set(&w, LOWER, "0");
    assert_eq!(w.link().lower, 1.0);
    w.press(Kind::Midi, DELTA);
    assert!(on(&w, STEP) && !on(&w, MID) && !on(&w, POSITIONS));
    set(&w, STEP, "2");
    for v in [10, 11, 9] { w.midi(CONTROL, 21, v); }
    assert_eq!(gain(&w), 8.0, "2 up at the limit, then 4 down");
    w.press(Kind::Midi, DISABLE);
    w.midi(CONTROL, 21, 1);
    assert_eq!(gain(&w), 8.0);
    assert_eq!(lines_of(&w, Kind::Midi, LINKS), ["*Disabled: Gain 2 - Controller 21, channel 1 ignored, minimum -12 maximum 12 delta step 2"]);
    assert!(seen(&w, ENABLE) && !seen(&w, DISABLE));

    // A key for a step.
    w.press(Kind::Midi, STEPWISE);
    assert!(seen(&w, KEYS) && !seen(&w, KNOBS));
    feature(&w, KEYS, "Main volume up");
    w.press(Kind::Midi, DETECT);
    w.midi(NOTE, 61, 90);
    assert_eq!(lines_of(&w, Kind::Midi, LINKS)[1], "Main volume up - Note C# 5, channel 1, maximum 100 step 1");
    win::send(w.h, crate::audio::VOLUME, 40, 0);
    for _ in 0..3 { w.midi(NOTE, 61, 90); w.midi(NOTE, 61, 0); }
    assert_eq!(w.app(|a| a.volume), Some((43, false)));
    w.close();

    // Everything is there again after the next start.
    let ini = w.read("midisettings.ini");
    assert!(ini.contains("Feature Controllers Count=2") && ini.contains("Use Delta=1") && ini.contains("Midi Message=144"), "{ini}");
    assert!(w.read("peace.ini").contains("Midi On=1"));
}

#[test]
fn midi_can_change_everything() {
    use peace_core::midi::{features, Action, Link, Message, Target, CONTROL};
    let mut w = Window::open("midi all");
    win::send(w.h, crate::audio::VOLUME, 40, 0);
    let all = features(&Limits::default());
    let message = |value| Message { kind: CONTROL, channel: 1, number: 1, value };
    for f in &all {
        for value in [127, 30] {
            let action = Link::new(f, &message(0)).act(&message(value), false).unwrap();
            w.app(|a| a.midi_does(action));
        }
    }
    w.pump();
    w.check("all MIDI features");
    let does = |w: &Window, kind: u16, sub: u16, value: i32| {
        let f = all.iter().find(|f| (f.kind, f.sub) == (kind, sub)).unwrap();
        let action = Link::new(f, &message(0)).act(&message(value), false).unwrap();
        w.app(|a| { a.osd = None; a.midi_does(action); a.osd.as_ref().map_or(String::new(), |o| o.text()) })
    };
    w.app(|a| { if !a.state.on { a.midi_does(Action::Power(Some(true))); } a.state.speaker = 0; });
    assert_eq!(does(&w, 50, 1, 1), "Equalizer and Effects off\n");
    assert_eq!(does(&w, 1, 0, 127), "Equalizer and Effects off\nGain 01: 30 dB\n");
    assert_eq!(does(&w, 50, 2, 1), "Equalizer and Effects on\n");
    assert_eq!(does(&w, 0, 0, 0), "Main pre amplifying -30 dB\n");
    assert_eq!(does(&w, 100, 0, 1), "Main pre amplifying -29 dB\n");
    assert_eq!(does(&w, 21, 0, 127), "Crossfeed 1\n");
    assert_eq!(does(&w, 121, 1, 1), "Crossfeed 0.95\n");
    assert_eq!(w.app(|a| a.state.config.effects.crossfeed), 0.975);
    assert_eq!(does(&w, 122, 1, 1), format!("Bass gain {} dB\n", num::text(w.app(|a| a.state.config.effects.bass_gain))));
    assert_eq!(does(&w, 23, 1, 127), "Treble frequency 20000 Hz\n");
    assert_eq!(does(&w, 2, 0, 127), "Frequency 01: 22050 Hz\n");
    assert_eq!(does(&w, 108, 0, 1), "Filter 01 off\n");
    assert_eq!(does(&w, 109, 0, 1), "Filter 01 on\n");
    assert_eq!(does(&w, 51, 0, 127), "Main volume 100%\n");
    assert_eq!(does(&w, 151, 1, 127), "Main volume 99%\n");
    assert_eq!(does(&w, 51, 1, 127), "Main volume muted\n");
    // Balance has a window of its own, unless that is switched off.
    assert_eq!(does(&w, 20, 0, 127), "");
    assert_eq!(w.app(|a| a.state.config.effects.stereo_balance), 0.5);
    w.app(|a| a.state.settings.set("General", "Show Balance Window", "0"));
    assert_eq!(does(&w, 120, 1, 127), "Balance 0.95\n");
    // No messages, or only for the hidden window, which it is here.
    w.app(|a| a.state.settings.set("Midi", "Show OSD", "0"));
    assert_eq!(does(&w, 51, 0, 0), "");
    w.app(|a| a.state.settings.set("Midi", "Show OSD", "1"));
    assert_eq!(does(&w, 51, 0, 0), "Main volume 0%\n");

    // Limits that were typed the wrong way round.
    let f = all.iter().find(|f| (f.kind, f.sub) == (51, 0)).unwrap();
    let mut l = Link::new(f, &message(0));
    (l.low, l.high) = (80.0, 20.0);
    let action = l.act(&message(127), false).unwrap();
    assert!(matches!(action, Action::Value(Target::Volume, ..)));
    w.app(|a| a.midi_does(action));
    assert_eq!(w.app(|a| a.volume.unwrap().0), 20);
    // A configuration by its number.
    w.click(id::SAVE);
    w.app(|a| { let name = a.state.presets[0].clone(); a.state.store.set_file(&a.state.store.path(&name), "General", "Id", "7"); });
    w.app(|a| a.midi_does(Action::Preset("7".into())));
    assert_eq!(w.app(|a| (a.state.selected.clone(), a.state.presets[0].clone())).0, w.app(|a| a.state.presets[0].clone()));
    w.app(|a| a.midi_does(Action::Preset(String::new())));
    w.close();
}

#[test]
fn midi_files_are_opened_one_after_the_other() {
    use crate::window::midi::midi_id::*;
    let mut w = Window::open("midi files");
    let folder = w.dir.join("knobs");
    fs::create_dir(&folder).unwrap();
    let link = |kind: u16| format!("[General]\r\nInput Device=Somewhere else\r\nFeature Controllers Count=1\r\n[Controller1]\r\nType={kind}\r\nSubtype=0\r\nMidi Message=176\r\nController Number=5\r\nMinimum Value=0\r\nMaximum Value=1\r\n");
    for (name, kind) in [("a.pms", 20), ("B.pms", 21), ("c.pms", 70)] { fs::write(folder.join(name), link(kind)).unwrap(); }
    fs::write(folder.join("b.txt"), "").unwrap();
    w.app(|a| { a.state.remember("Midi", "Midi On", "1"); a.start_midi(); a.midi.settings.device = "Keys".into(); });
    let path = |name: &str| folder.join(name).display().to_string();
    let title = |w: &Window| win::text(win::parent(w.part(Kind::Midi, OPEN)));
    w.click(id::MIDI);
    w.answer(&[&path("a.pms")]);
    w.press(Kind::Midi, OPEN);
    assert_eq!((title(&w), w.link().kind), (format!("MIDI panel - {}", path("a.pms")), 20));
    w.press(Kind::Midi, NEXT);
    assert_eq!(w.link().kind, 21);
    w.press(Kind::Midi, PREVIOUS);
    w.press(Kind::Midi, PREVIOUS);
    assert_eq!((w.link().kind, title(&w)), (70, format!("MIDI panel - {}", path("c.pms"))));
    // The knob itself goes on to the next file. The device stays, as the one in the file is not there.
    w.midi(peace_core::midi::CONTROL, 5, 1);
    assert_eq!((w.link().kind, w.app(|a| a.midi.settings.device.clone())), (20, "Keys".into()));
    w.answer(&[&path("B.pms")]);
    w.press(Kind::Midi, ADD);
    assert_eq!(lines_of(&w, Kind::Midi, LINKS).len(), 2);
    w.answer(&[&path("new.pms")]);
    w.press(Kind::Midi, SAVE);
    assert!(fs::read_to_string(folder.join("new.pms")).is_ok_and(|t| t.contains("Count=2")) || ini::decode(&fs::read(folder.join("new.pms")).unwrap()).contains("Count=2"));
    w.answer(&[&path("missing.pms")]);
    w.press(Kind::Midi, OPEN);
    assert_eq!(lines_of(&w, Kind::Midi, LINKS).len(), 2);
    w.answer(&["yes"]);
    w.press(Kind::Midi, CLEAR);
    assert_eq!((lines_of(&w, Kind::Midi, LINKS).len(), title(&w)), (0, "MIDI panel".into()));

    // The general settings, with the look of the messages.
    w.press(Kind::Midi, OPTIONS);
    let field = |w: &Window, id: u16, text: &str| {
        let h = w.part(Kind::MidiOptions, id);
        win::set_text(h, text);
        win::send(win::parent(h), WM_COMMAND, id as usize | (EN_KILLFOCUS as usize) << 16, h.0 as isize);
        w.pump();
    };
    for (id, text) in [(PAUSE, "700"), (DELAY, "5"), (SIZE, "20")] { field(&w, id, text); }
    assert_eq!(win::text(w.part(Kind::MidiOptions, DELAY)), "100");
    w.pick(Kind::MidiOptions, WHEN, 1);
    w.choose_in(Kind::MidiOptions, WHEN);
    w.press(Kind::MidiOptions, BORDER);
    w.answer(&["0xFF8000"]);
    w.press(Kind::MidiOptions, COLORS + 2);
    let ini = w.read("peace.ini");
    for line in ["Detection Cool Down Delay=700", "Show OSD=1", "Show Delay=100", "Font Size=20", "Show Border=0", "Enabled Color=16744448"] { assert!(ini.contains(line), "{line}: {ini}"); }
    w.press(Kind::MidiOptions, OWN_COLORS);
    assert!(win::style(w.part(Kind::MidiOptions, COLORS)) & WS_DISABLED.0 != 0);
    w.answer(&["yes"]);
    w.press(Kind::MidiOptions, DEFAULTS);
    let ini = w.read("peace.ini");
    for line in ["Detection Cool Down Delay=2000", "Show OSD=2", "Show Border=1", "Enabled Color=40960", "Own Colors=0"] { assert!(ini.contains(line), "{line}: {ini}"); }
    w.close();
}

#[test]
fn the_midi_windows_have_room_in_every_language() {
    use crate::window::midi::midi_id::*;
    let w = Window::open("midi room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.open_midi(); a.open_midi_options(); });
        for (kind, id) in [(Kind::MidiOptions, WHEN), (Kind::Midi, INPUT)] {
            tight.extend(tight_texts(win::parent(w.part(kind, id)), &fonts).into_iter().map(|t| format!("{language} {kind:?}: {t}")));
            w.app(|a| a.close_panel(kind));
        }
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

#[test]
fn config_txt_is_set_up() {
    use crate::store::{Included, Store};
    let mut w = Window::open("set up");
    let config = |w: &Window| w.read("config.txt");
    let state = |w: &Window| Store::open(Some(w.dir.clone())).included();
    w.answer(&[]);
    w.app(|a| a.set_up());
    assert_eq!((state(&w), config(&w).as_str()), (Included::Ready, "Include: peace.txt\r\n"));

    // Nobody is asked about a missing or empty file or about the example.
    let example = "Preamp: -6 dB\r\nInclude: example.txt\r\nGraphicEQ: 25 0; 40 0; 63 0; 100 0; 160 0; 250 0; 400 0; 630 0; 1000 0; 1600 0; 2500 0; 4000 0; 6300 0; 10000 0; 16000 0";
    for text in [None, Some(" \r\n"), Some(example)] {
        fs::remove_file(w.dir.join("config.txt")).unwrap();
        if let Some(t) = text { fs::write(w.dir.join("config.txt"), t).unwrap(); }
        assert_eq!(state(&w), Included::Free, "{text:?}");
        w.app(|a| a.set_up());
        assert_eq!((state(&w), config(&w).as_str()), (Included::Ready, "Include: peace.txt\r\n"));
    }
    assert!(!w.dir.join("configbeforePeace-rs.txt").exists());

    // Own commands stay unless the user agrees, and then in a copy.
    for (i, copy) in ["configbeforePeace-rs.txt", "configbeforePeace-rs1.txt"].into_iter().enumerate() {
        let own = format!("Preamp: -{i} dB\r\n# Include: peace.txt\r\n");
        fs::write(w.dir.join("config.txt"), &own).unwrap();
        w.app(|a| a.set_up());
        assert_eq!((state(&w), config(&w)), (Included::Taken, own.clone()));
        w.answer(&["yes"]);
        w.app(|a| a.set_up());
        assert_eq!((state(&w), w.read(copy)), (Included::Ready, own));
    }
    // Other ways to write the same line.
    for text in ["Device: all\r\ninclude :  PEACE.txt \r\n", "Include: C:\\somewhere\\peace.txt"] {
        fs::write(w.dir.join("config.txt"), text).unwrap();
        assert_eq!(state(&w), Included::Ready);
    }
    assert_eq!(Store::open(Some(w.dir.join("missing"))).included(), Included::NotInstalled);
    w.close();
}

/// The uninstaller of Peace takes `peace.txt` away and empties `config.txt`, but the window still shows its last configuration.
#[test]
fn the_equalizer_works_after_peace_was_uninstalled() {
    let mut w = Window::open("after peace");
    w.choose("Rock");
    w.close();
    let right = w.read("peace.txt");
    assert!(right.contains("Filter 6: ON PK Fc 333 Hz Gain -7 dB"), "{right}");
    let take_away = |w: &Window, empty: bool| {
        if empty { fs::write(w.dir.join("peace.txt"), "").unwrap(); } else { fs::remove_file(w.dir.join("peace.txt")).unwrap(); }
        fs::write(w.dir.join("config.txt"), "").unwrap();
    };
    for empty in [false, true] {
        // Before the start.
        take_away(&w, empty);
        w.start("English");
        w.app(|a| { a.set_up(); a.take_effect(); });
        w.close();
        assert_eq!((w.read("peace.txt"), w.read("config.txt").as_str()), (right.clone(), "Include: peace.txt\r\n"));
        // While the window is open. It notices when somebody comes back to it.
        w.start("English");
        take_away(&w, empty);
        win::send(w.h, WM_ACTIVATE, 1, 0);
        w.close();
        assert_eq!((w.read("peace.txt"), w.read("config.txt").as_str()), (right.clone(), "Include: peace.txt\r\n"));
    }
    // A file that is right isn't written again.
    let time = |w: &Window| fs::metadata(w.dir.join("peace.txt")).unwrap().modified().unwrap();
    let before = time(&w);
    w.start("English");
    w.app(|a| a.take_effect());
    win::send(w.h, WM_ACTIVATE, 1, 0);
    w.close();
    assert_eq!(time(&w), before);
    // Whoever switched it off finds it switched off.
    w.start("English");
    w.app(|a| a.state.set_on(false));
    w.close();
    take_away(&w, false);
    w.start("English");
    w.app(|a| a.take_effect());
    w.close();
    assert!(!w.read("peace.txt").contains("Filter"));
}

#[test]
fn settings_keep_letters_of_every_alphabet() {
    use crate::store::Store;
    let w = Window::open("letters");
    let store = Store::open(Some(w.dir.clone()));
    for name in ["Концерт", "音楽", "Ελληνικά"] {
        store.set("Selected Configuration", name);
        assert_eq!(store.settings().string("General", "Selected Configuration"), name);
    }
    assert_eq!(store.settings().string("General", "Other"), "kept");
    store.set_file(&w.dir.join("new.ini"), "Ключи", "音", "é");
    assert_eq!(ini::Ini::parse(&ini::decode(&fs::read(w.dir.join("new.ini")).unwrap())).get("Ключи", "音"), Some("é"));
}

#[test]
fn the_setup_installs_and_uninstalls() {
    use crate::window::setup::{listed, setup_id::*};
    let w = Window::open("setup");
    let source = w.dir.join("downloaded.exe");
    fs::write(&source, "a new program").unwrap();
    let program = w.dir.join("peace-rs.exe");
    fs::write(&program, "an old program").unwrap();
    w.answer(&[]);
    w.app(|a| { a.setup_from = Some(source.clone()); a.open_setup(1); });
    let key = w.app(|a| a.list_key());
    let text = |w: &Window, id: u16| win::text(w.part(Kind::Setup, id));
    let seen = |w: &Window, id: u16| win::style(w.part(Kind::Setup, id)) & WS_VISIBLE.0 != 0;
    assert!(seen(&w, INSTALL) && !seen(&w, REMOVE));
    w.press(Kind::Setup, ON_DESKTOP);
    w.press(Kind::Setup, INSTALL);
    assert_eq!((fs::read_to_string(&program).unwrap().as_str(), text(&w, DONE).as_str()), ("a new program", "Done. Peace-rs is ready to start."));
    assert!(!w.dir.join("peace-rs.new").exists());
    // What is too big for the program lies beside it.
    assert_eq!(fs::metadata(w.dir.join("peace-rs.dat")).unwrap().len(), crate::data::PARTS.last().unwrap().1.end as u64 + 8);
    // Only the start menu was wanted. The settings say which language the program starts with.
    assert!(!w.dir.join("Desktop/Peace-rs.lnk").exists() && w.dir.join("Start menu/Peace-rs.lnk").exists());
    assert!(w.read("peace.ini").contains("Language=English"));
    assert_eq!(listed(&key, "DisplayVersion").as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(listed(&key, "UninstallString").unwrap(), format!("\"{}\" --setup uninstall", program.display()));

    // Everything goes that belongs to the program, and nothing else.
    fs::create_dir_all(w.dir.join("Startup")).unwrap();
    for name in ["Desktop/Peace-rs - Rock.lnk", "Desktop/Peace.lnk", "Desktop/Peace-rs notes.txt", "Startup/Peace-rs.lnk"] { fs::write(w.dir.join(name), "").unwrap(); }
    fs::write(w.dir.join("configbeforePeace-rs.txt"), "Preamp: -3 dB\r\n").unwrap();
    win::send(win::parent(w.part(Kind::Setup, REMOVE)), WM_COMMAND, window::tabs::TABS as usize + 2, 0);
    w.pump();
    assert!(!seen(&w, INSTALL) && seen(&w, REMOVE));
    w.answer(&["no"]);
    w.press(Kind::Setup, REMOVE);
    assert!(program.exists());
    w.answer(&["yes"]);
    w.press(Kind::Setup, REMOVE);
    assert_eq!((program.exists(), text(&w, REMOVED).as_str(), listed(&key, "DisplayName")), (false, "Peace-rs has been removed.", None));
    let there = ["peace-rs.dat", "Desktop/Peace-rs - Rock.lnk", "Startup/Peace-rs.lnk", "Start menu/Peace-rs.lnk", "Desktop/Peace.lnk", "Desktop/Peace-rs notes.txt", "Rock.peace", "peace.ini"].map(|n| w.dir.join(n).exists());
    assert_eq!(there, [false, false, false, false, true, true, true, true]);
    assert_eq!(w.read("config.txt"), "Preamp: -3 dB\r\n");
    close_window(&w, Kind::Setup, REMOVE);
    assert!(with(w.h, |_| ()).is_none(), "the setup is still open");
}

#[test]
fn the_setup_leaves_the_files_of_the_original_alone() {
    use crate::window::setup::setup_id::*;
    let w = Window::open("setup original");
    fs::write(w.dir.join("Peace.exe"), "").unwrap();
    fs::write(w.dir.join("peace-rs.exe"), "").unwrap();
    fs::write(w.dir.join("configbeforePeace-rs.txt"), "").unwrap();
    w.app(|a| a.open_setup(2));
    let off = |w: &Window, id: u16| win::style(w.part(Kind::Setup, id)) & WS_DISABLED.0 != 0;
    assert!(off(&w, DROP_SETTINGS) && off(&w, DROP_FILES) && !off(&w, REMOVE));
    w.app(|a| for id in [DROP_SETTINGS, DROP_FILES] { a.panels[0].check_on(id, true); });
    w.answer(&["yes"]);
    w.press(Kind::Setup, REMOVE);
    assert!(!w.dir.join("peace-rs.exe").exists() && w.dir.join("Rock.peace").exists() && w.dir.join("peace.ini").exists());
    assert_eq!(w.read("config.txt"), "Include: peace.txt\r\n");
    close_window(&w, Kind::Setup, REMOVE);
}

#[test]
fn the_setup_keeps_copies_and_changes_settings() {
    use crate::window::setup::setup_id::*;
    let w = Window::open("setup pages");
    let copy = w.dir.join("kept");
    w.app(|a| a.open_setup(3));
    w.answer(&[copy.to_str().unwrap(), "yes"]);
    w.press(Kind::Setup, CHOOSE);
    assert_eq!(win::text(w.part(Kind::Setup, FOLDER + 1000)), copy.to_str().unwrap());
    w.press(Kind::Setup, BACK_UP);
    assert!(copy.join("Rock.peace").exists() && copy.join("peace.ini").exists());
    fs::remove_file(w.dir.join("Rock.peace")).unwrap();
    w.press(Kind::Setup, COPY_BACK);
    w.answer(&["yes"]);
    w.press(Kind::Setup, RESTORE);
    assert!(w.dir.join("Rock.peace").exists());
    for id in [SIMPLE, LARGE, PICTURES] { w.press(Kind::Setup, id); }
    w.pick(Kind::Setup, LANGUAGE, crate::lang::LANGUAGES.iter().position(|l| l.0 == "German").unwrap());
    w.choose_in(Kind::Setup, LANGUAGE);
    let ini = w.read("peace.ini");
    for line in ["Program Mode=1", "Show Program Mode=0", "dB Slider Height=450", "Configurations Height=300", "Graphic Sliders=1", "Language=German"] { assert!(ini.contains(line), "{line}: {ini}"); }
    w.press(Kind::Setup, MEDIUM);
    assert!(w.read("peace.ini").contains("dB Slider Height=300"));
    fs::remove_file(w.dir.join("Vocal.peace")).unwrap();
    click_line(&w, Kind::Setup, MORE, "Vocal");
    w.press(Kind::Setup, ADD);
    assert!(w.dir.join("Vocal.peace").exists());
    close_window(&w, Kind::Setup, ADD);
}

/// Before Equalizer APO is there the setup only offers to install it.
#[test]
fn the_setup_brings_equalizer_apo() {
    use crate::window::{effect::Fetch, notes::News, setup::setup_id::*, tabs::TABS};
    let mut w = Window::open("setup apo");
    let later = w.dir.join("later");
    w.close();
    w.h = window::create(Options { dir: Some(later.clone()), fps: 0.0, demo: false, measure: None, language: Some("English".into()), preset: None, hidden: false });
    w.app(|a| { a.answers = Some(Vec::new()); a.open_setup(1); });
    let text = |id: u16| win::text(w.part(Kind::Setup, id));
    let seen = |id: u16| win::style(w.part(Kind::Setup, id)) & WS_VISIBLE.0 != 0;
    let on = |id: u16| win::style(w.part(Kind::Setup, id)) & WS_DISABLED.0 == 0;
    let tell = |f| { w.app(|a| { a.updates.tell(News::Apo(f)); a.read_news(); }); };
    assert!(seen(GET_APO) && on(GET_APO) && !on(INSTALL) && text(APO_THERE) == "No" && text(NOTE).contains("MB"), "{}", text(NOTE));
    // The other pages don't show the button, and it comes back.
    for (page, there) in [(2, false), (1, true)] {
        win::send(win::parent(w.part(Kind::Setup, INSTALL)), WM_COMMAND, (TABS + page) as usize, 0);
        w.pump();
        assert_eq!(seen(GET_APO), there);
    }
    w.press(Kind::Setup, GET_APO);
    assert!(!on(GET_APO) && text(NOTE).starts_with("Downloading Equalizer APO: 0.0 of "), "{}", text(NOTE));
    tell(Fetch::Progress(5_250_000));
    assert!(text(NOTE).starts_with("Downloading Equalizer APO: 5.2 of "), "{}", text(NOTE));
    for (f, words) in [(Fetch::Failed, "failed"), (Fetch::Refused, "administrator"), (Fetch::Ended, "not there")] {
        tell(f);
        assert!(on(GET_APO) && seen(GET_APO) && !on(INSTALL) && text(NOTE).contains(words), "{f:?}: {}", text(NOTE));
    }
    tell(Fetch::Opened);
    assert!(!on(GET_APO) && text(NOTE).contains("Tick your headphones"));
    fs::create_dir_all(&later).unwrap();
    tell(Fetch::Ended);
    assert!(!seen(GET_APO) && on(INSTALL) && text(APO_THERE) == "Yes" && text(NOTE).contains("Now install Peace-rs"), "{}", text(NOTE));
    close_window(&w, Kind::Setup, INSTALL);
}

#[test]
fn the_reason_for_no_effect() {
    use crate::{audio::Device, window::effect::{effect_id::*, Facts, Trouble}};
    let w = Window::open("no effect");
    let text = |id: u16| win::text(w.part(Kind::NoEffect, id));
    let seen = |id: u16| win::style(w.part(Kind::NoEffect, id)) & WS_VISIBLE.0 != 0;
    w.click(id::NO_EFFECT);
    // A device nobody has, chosen by Windows, while the configuration is for all of them.
    w.app(|a| a.audio.devices.lock().unwrap().push(Device { guid: "{0}".into(), name: "Phones".into(), rate: 48000, default: true, input: false }));
    let look = || { win::send(w.h, WM_TIMER, 12, 0); };
    look();
    assert_eq!([LINES, LINES + 1, LINES + 4, LINES + 5, LINES + 6].map(text), ["Equalizer APO is installed", "It reads the commands of Peace-rs", "Windows plays on: Phones", "Equalizer APO is not connected to this device", ""]);
    assert!(text(ADVICE).contains("Phones") && seen(ACT) && seen(MARKS + 5) && !seen(MARKS + 6));
    // The configuration is for another one: the button makes it count for all.
    w.app(|a| (a.state.config.device, a.state.config.device_guid) = ("Speakers".into(), "{1}".into()));
    look();
    assert!(text(LINES + 4).ends_with("only for Speakers") && text(LINES + 5).is_empty());
    w.press(Kind::NoEffect, ACT);
    assert!(w.app(|a| a.state.config.device_guid.is_empty()) && text(LINES + 4) == "Windows plays on: Phones");
    // Flat, muted and switched off.
    w.app(|a| { let s = a.state.current(); s.preamp = 0.0; for b in s.bands.iter_mut() { b.gain = 0.0; } });
    look();
    assert!(text(LINES + 3).contains("leaves the sound") && !seen(ACT));
    w.choose("Vocal");
    w.click(id::SPEAKER_ON);
    w.click(id::SWITCH_ON);
    look();
    for (line, field) in [("Peace-rs is switched off", id::SWITCH_ON), ("Peace-rs mutes the sound", id::SPEAKER_ON)] {
        assert_eq!(text(LINES + 2), line);
        w.press(Kind::NoEffect, ACT);
        assert!(win::style(w.item(field)) & WS_VISIBLE.0 != 0, "{line}");
    }
    assert_eq!(text(LINES + 2), "Peace-rs is switched on");
    // Somebody else's commands are kept in a copy.
    fs::write(w.dir.join("config.txt"), "Preamp: -3 dB\r\n").unwrap();
    look();
    assert!(text(LINES + 1).contains("does not read"));
    w.answer(&["yes"]);
    w.press(Kind::NoEffect, ACT);
    assert_eq!((w.read("config.txt").as_str(), w.read("configbeforePeace-rs.txt").as_str(), text(LINES + 1).as_str()), ("Include: peace.txt\r\n", "Preamp: -3 dB\r\n", "It reads the commands of Peace-rs"));
    // At the end it says whether Equalizer APO is at work.
    let fine = Facts { installed: true, included: true, original: false, on: true, muted: false, changes: true, device: Some("Phones".into()), only: None, connected: true, enhanced: true, allowed: true, working: None };
    for (working, line, button) in [(None, "Nothing is playing, so it can't be seen at work", false), (Some(true), "It is at work right now", false), (Some(false), "Sound is playing, but Equalizer APO is not at work", true)] {
        w.app(|a| a.show_facts(&Facts { working, ..fine.clone() }));
        assert_eq!((text(LINES + 7).as_str(), seen(ACT)), (line, button));
    }
    assert_eq!(Facts { working: Some(false), ..fine }.trouble(), Some(Trouble::NotWorking));
    close_window(&w, Kind::NoEffect, ACT);
}

#[test]
fn the_check_window_has_room_in_every_language() {
    use crate::window::effect::{effect_id::*, Facts, Fetch};
    let w = Window::open("no effect room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    let fine = Facts { installed: true, included: true, original: false, on: true, muted: false, changes: true, device: Some("Headphones (a sound device)".into()), only: None, connected: true, enhanced: true, allowed: true, working: Some(true) };
    let all = [
        fine.clone(), Facts { working: None, ..fine.clone() }, Facts { working: Some(false), ..fine.clone() }, Facts { allowed: false, ..fine.clone() }, Facts { enhanced: false, ..fine.clone() }, Facts { connected: false, ..fine.clone() },
        Facts { only: Some("Speakers (another device)".into()), ..fine.clone() }, Facts { changes: false, ..fine.clone() }, Facts { muted: true, ..fine.clone() }, Facts { on: false, ..fine.clone() }, Facts { original: true, ..fine.clone() },
        Facts { included: false, ..fine.clone() }, Facts { installed: false, ..fine.clone() },
    ];
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.open_no_effect(); });
        let advice = w.part(Kind::NoEffect, ADVICE);
        for f in &all {
            for fetch in [None, Some(Fetch::Progress(1)), Some(Fetch::Opened), Some(Fetch::Ended), Some(Fetch::Failed), Some(Fetch::Refused)] {
                if fetch.is_some() && f.installed { continue; }
                w.app(|a| { a.updates.set_apo(fetch); a.show_facts(f); });
                tight.extend(tight_texts(win::parent(advice), &fonts).into_iter().map(|t| format!("{language}: {t}")));
                // Three lines at most, with some room for breaks between words.
                let (text, room) = (win::text(advice), win::client(advice));
                if fonts.width(&text, crate::layout::Font::Normal) > room.right * 5 / 2 { tight.push(format!("{language}: {text}")); }
            }
        }
        w.app(|a| { a.updates.set_apo(None); a.close_panel(Kind::NoEffect); });
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

#[test]
fn a_second_start_finds_the_first() {
    use crate::{start::Show, window::{mark, tell_marked}};
    let w = Window::open("second start");
    let name = windows::core::w!("PeaceRsTest");
    assert!(!tell_marked(name, "Classic", Show::Stay));
    mark(w.h, name);
    assert!(tell_marked(name, "Classic", Show::Stay));
    assert_eq!(w.app(|a| a.state.selected.clone()), "Classic");
    w.answer(&[]);
    assert!(tell_marked(name, "", Show::Quit));
    assert!(with(w.h, |_| ()).is_none(), "still open");
}

#[test]
fn the_setup_has_room_in_every_language() {
    use crate::window::{setup::setup_id::*, tabs};
    let w = Window::open("setup room");
    let fonts = win::Fonts::new(8.5, "");
    let mut tight = Vec::new();
    fs::write(w.dir.join("Peace.exe"), "").unwrap();
    for (language, _) in crate::lang::LANGUAGES {
        for page in 1..=6 {
            w.app(|a| { a.texts = crate::lang::Texts::new(language); a.open_setup(page); });
            assert_eq!(win::text(w.part(Kind::Setup, tabs::TITLES + 1)), if language.starts_with("Russian") { "Установка" } else { "Install" });
            tight.extend(tight_texts(win::parent(w.part(Kind::Setup, INSTALL)), &fonts).into_iter().map(|t| format!("{language} {page}: {t}")));
            w.app(|a| { a.close_panel(Kind::Setup); a.quit = false; });
        }
    }
    // Without Equalizer APO there is one button more and a text of two lines.
    use crate::window::effect::Fetch;
    w.app(|a| a.state.store.dir = w.dir.join("later"));
    for (language, _) in crate::lang::LANGUAGES {
        w.app(|a| { a.texts = crate::lang::Texts::new(language); a.updates.set_apo(None); a.open_setup(1); });
        let note = w.part(Kind::Setup, NOTE);
        for fetch in [None, Some(Fetch::Progress(1)), Some(Fetch::Opened), Some(Fetch::Ended), Some(Fetch::Failed), Some(Fetch::Refused)] {
            w.app(|a| { a.updates.set_apo(fetch); a.fill_setup(); });
            tight.extend(tight_texts(win::parent(note), &fonts).into_iter().map(|t| format!("{language} {fetch:?}: {t}")));
            if fonts.width(&win::text(note), crate::layout::Font::Normal) > win::client(note).right * 9 / 5 { tight.push(format!("{language}: {}", win::text(note))); }
        }
        w.app(|a| { a.close_panel(Kind::Setup); a.quit = false; });
    }
    assert!(tight.is_empty(), "{}\n{}", tight.len(), tight.join("\n"));
}

//! Small windows: which interface to use, news about Windows, devices and newer versions, and the properties of a slider.
use super::*;
use crate::{log, net, panel::{Event, Kind}, picture, window::effect::Fetch};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_ANY};

pub mod notes_id {
    pub const HIDE: u16 = 101;
    pub const HELP: u16 = 102;
    pub const EASY: u16 = 103;
    pub const FULL: u16 = 104;
    pub const CHECK: u16 = 105;
    pub const CONFIGURATOR: u16 = 106;
    pub const NOTES: u16 = 107;
    pub const BAR: u16 = 108;
    pub const STATUS: u16 = 109;
    pub const DOWNLOAD: u16 = 110;
    pub const README: u16 = 111;
    pub const WEBSITE: u16 = 112;
    /// Own hints for frequency, gain and quality of a slider.
    pub const TIPS: u16 = 120;
    /// Choosing and clearing the colours behind a slider and of its knob.
    pub const COLORS: u16 = 130;
}
use notes_id::*;

const G: &str = "General";
const EASY_PICTURE: &[u8] = include_bytes!("../../assets/images/easymode.png");
const FULL_PICTURE: &[u8] = include_bytes!("../../assets/images/fullmode.png");
const DEVICES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio";
/// Equalizer APO before and after the effects of the device.
const APO: [&str; 2] = ["{EACD2258-FCAC-4FF4-B36D-419E924A6D79}", "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"];
const RELEASES: &str = "https://api.github.com/repos/pleechka/peace-rs/releases/latest";
const FILES: &str = "https://github.com/pleechka/peace-rs/releases/download/";

/// Something the download thread has to say.
pub enum News { Release(Release), Progress(usize, usize), Ready(PathBuf), Failed, /** About the equalizations of headphones: the number of a text and what it needs. */ Headphones(u16, String), NewHeadphones, /** About the setup of Equalizer APO. */ Apo(Fetch) }

pub struct Release { pub version: String, pub notes: String, pub setup: Option<(String, String)> }

#[derive(Default)]
pub struct Updates {
    pub(super) news: Arc<Mutex<Vec<News>>>,
    stop: Arc<AtomicBool>,
    release: Option<Release>,
    /// The day of the last check.
    day: u64,
    pub(super) apo: Option<Fetch>,
}

impl Updates {
    /// What a thread needs that downloads something. The one before it stops.
    pub(super) fn begin(&mut self, window: HWND) -> (isize, Arc<Mutex<Vec<News>>>, Arc<AtomicBool>) {
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        (window.0 as isize, self.news.clone(), self.stop.clone())
    }
}

#[cfg(test)]
impl Updates {
    pub fn tell(&self, news: News) { self.news.lock().unwrap().push(news); }
    pub fn set_apo(&mut self, f: Option<Fetch>) { self.apo = f; }
}

impl Release {
    /// What GitHub says about the newest release. Setups from other places are ignored.
    pub fn read(json: &str) -> Option<Release> {
        let version = net::text_of(json, "tag_name")?;
        let mut setup = None;
        let mut rest = json.split_once("\"assets\":").map_or("", |r| r.1);
        while let Some((before, after)) = rest.split_once("\"browser_download_url\":") {
            let address = net::text_of(&format!("\"a\":{after}"), "a")?;
            let hash = before.rfind("\"digest\":").and_then(|i| net::text_of(&before[i..], "digest")).and_then(|d| d.strip_prefix("sha256:").map(str::to_string));
            if let Some(hash) = hash.filter(|_| address.starts_with(FILES) && address.to_lowercase().ends_with("setup.exe")) { setup = Some((address, hash)); }
            rest = after;
        }
        Some(Release { version: version.trim_start_matches('v').into(), notes: net::text_of(json, "body").unwrap_or_default(), setup })
    }
}

/// The largest size with the same proportions.
fn fitting((w, h): (i32, i32), (most_w, most_h): (i32, i32)) -> (i32, i32) {
    if w * most_h > h * most_w { (most_w, h * most_w / w.max(1)) } else { (w * most_h / h.max(1), most_h) }
}

fn today() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) }

/// Tells the window something and repeats it while a dialog keeps the window from listening.
pub(super) fn report(hwnd: isize, news: &Mutex<Vec<News>>, what: News) {
    let last = !matches!(what, News::Progress(..) | News::Headphones(..) | News::Apo(Fetch::Progress(_)));
    news.lock().unwrap_or_else(|e| e.into_inner()).push(what);
    for _ in 0..600 {
        win::post(HWND(hwnd as _), NEWS, 0, 0);
        if !last { return; }
        std::thread::sleep(Duration::from_secs(1));
        if news.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return; }
    }
}

/// Whether Equalizer APO works on a device. The names of its effects are lists on newer versions of Windows.
pub fn apo_installed(guid: &str) -> bool {
    ["Render", "Capture"].iter().any(|kind| {
        let key = HSTRING::from(format!(r"{DEVICES}\{kind}\{guid}\FxProperties"));
        [1, 2, 5, 6, 7, 13, 14, 15].iter().any(|n| {
            let (mut text, mut size) = ([0u16; 2048], 4096u32);
            // SAFETY: the size of the buffer in bytes is passed along.
            let result = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, &HSTRING::from(format!("{{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}},{n}")), RRF_RT_ANY, None, Some(text.as_mut_ptr() as _), Some(&mut size)) };
            let text = String::from_utf16_lossy(&text[..size as usize / 2]).to_uppercase();
            result.is_ok() && APO.iter().any(|a| text.contains(a))
        })
    })
}

impl App {
    pub(super) fn notes_event(&mut self, e: Event) {
        match e.kind {
            Kind::Mode => self.mode_event(e),
            Kind::Updated => self.updated_event(e),
            Kind::NotInstalled => self.device_event(e),
            Kind::NewVersion => self.version_event(e),
            _ => self.slider_event(e),
        }
    }

    fn remember_on(&mut self, key: &str, on: bool) { self.state.remember(G, key, if on { "1" } else { "0" }); }

    // ------------------------------------------------------------ simple or full

    /// Asks for the interface before the main window appears. False when nobody wants to be asked.
    pub fn choose_mode(&mut self) -> bool {
        if !self.setting("Show Program Mode", 1.0) { return false; }
        const PICTURE: (i32, i32) = (350, 290);
        self.open_panel(Kind::Mode, self.texts.get(1800), (760, 430), |a, p| {
            let t = |n| a.texts.get(n);
            let second = 10 + PICTURE.0 + 40;
            p.bold(0, 10, 12, t(1802));
            p.label(0, 10, 40, 0, t(1810));
            p.label(0, second, 40, 0, t(1823));
            let _gdi = picture::GdiPlus::start();
            for (id, x, data, text, tip) in [(EASY, 10, EASY_PICTURE, 1810, 1813), (FULL, second, FULL_PICTURE, 1823, 1820)] {
                if let Some(photo) = picture::scaled(data, |s| fitting(s, (PICTURE.0 - 8, PICTURE.1 - 8)), [0.0; 3], false) { p.photo_button(id, (x, 60, PICTURE.0, PICTURE.1), t(text), photo, t(tip)); }
            }
            p.wrapped(0, (10, 355, PICTURE.0, 30), t(1816));
            p.wrapped(0, (second, 355, PICTURE.0, 30), t(1826));
            p.check(HIDE, 10, 397, t(1850), "", false);
            let check = a.texts.with(1285, SHORT);
            p.check(CHECK, 10 + p.width(t(1850)) + 30, 397, &check, "", a.setting("Check Newer Version", 1.0));
            let (w, end) = (p.width(t(1860)).max(80) + 8, 10 + p.width(t(1850)) + 46 + p.width(&check));
            let width = (end + 10 + w + 10).max(760);
            p.button(HELP, width - w - 10, 393, w, t(1860), t(1862));
            p.widen(width);
        });
        true
    }

    fn mode_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Mode) else { return };
        let on = p.checked(e.id);
        match (e.id, e.code) {
            (HIDE, 0) => self.remember_on("Show Program Mode", !on),
            (CHECK, 0) => self.remember_on("Check Newer Version", on),
            (HELP, 0) => self.help("modeselection.htm"),
            (EASY | FULL, 0) => {
                self.set_easy(e.id == EASY);
                self.close_panel(Kind::Mode);
                if self.answers.is_none() {
                    self.reveal();
                    self.start_checks();
                }
            }
            _ => {}
        }
    }

    pub(super) fn set_easy(&mut self, easy: bool) {
        self.easy = easy;
        self.small &= !easy;
        self.remember_on("Program Mode", easy);
        self.rebuild();
    }

    // ------------------------------------------------------------ after the start

    pub(super) fn start_checks(&mut self) {
        let (build, revision) = win::windows_build();
        log::write(format_args!("{SHORT} {} started on Windows {build}.{revision}, folder {}", env!("CARGO_PKG_VERSION"), self.state.store.dir.display()));
        self.check_windows((build, revision));
        let when = self.state.settings.number(G, "Check Newer Version When", 0.0);
        if when <= 1.0 { self.check_version(); } else { self.updates.day = today(); }
        // SAFETY: a timer of this window.
        unsafe { SetTimer(Some(self.hwnd), DAY_TIMER, 3_600_000, None); }
    }

    /// Every hour: another day has begun?
    pub(super) fn day_passes(&mut self) {
        if self.state.settings.number(G, "Check Newer Version When", 0.0) >= 1.0 && self.updates.day != today() { self.check_version(); }
    }

    /// Updates of Windows can take Equalizer APO away from the devices.
    pub fn check_windows(&mut self, now: (u32, u32)) {
        let number = |key| self.state.settings.number(G, key, 0.0) as u32;
        let before = (number("Windows Build Number"), number("Windows UBR Number"));
        if now == before || now.0 == 0 { return; }
        for (key, v) in [("Windows Version Number", 10), ("Windows Build Number", now.0), ("Windows UBR Number", now.1)] { self.state.remember(G, key, &v.to_string()); }
        if before.0 == 0 || !self.setting("Check Windows Updated", 1.0) { return; }
        log::write(format_args!("Windows was updated from {}.{}", before.0, before.1));
        self.open_panel(Kind::Updated, self.texts.get(4), (550, 165), |a, p| {
            let t = |n| a.texts.get(n);
            let news = t(5).replace("$1", &format!("{}.{}", before.0, before.1)).replace("$2", &format!("{}.{}", now.0, now.1)).replace("$3", SHORT);
            let ends = [p.width(t(9)).max(80) + 8, p.width(t(8)).max(80) + 8];
            let width = [p.width(&news) + 20, p.width(t(374)) + 40, p.width(t(7)) + 36 + ends[0] + ends[1] + 30, 550].into_iter().max().unwrap_or(550);
            p.label(0, 10, 10, 0, &news);
            p.wrapped(0, (10, 32, width - 20, 58), &a.texts.with(6, SHORT));
            p.button(CONFIGURATOR, 10, 95, (p.width(t(374)) + 16).max(300), t(374), t(375));
            p.check(HIDE, 10, 134, t(7), "", false);
            p.button(HELP, width - ends[0] - ends[1] - 20, 130, ends[0], t(9), "");
            p.button(2, width - ends[1] - 10, 130, ends[1], t(8), "");
            p.widen(width);
        });
    }

    fn updated_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Updated) else { return };
        let on = p.checked(e.id);
        match (e.id, e.code) {
            (HIDE, 0) => self.remember_on("Check Windows Updated", !on),
            (HELP, 0) => self.help("Windows10issues.htm"),
            (CONFIGURATOR, 0) => self.configurator(),
            _ => {}
        }
    }

    // ------------------------------------------------------------ a device without Equalizer APO

    /// After another device was chosen.
    pub fn check_device(&mut self) {
        let c = &self.state.config;
        let (name, guid) = (c.device.clone(), c.device_guid.clone());
        self.close_panel(Kind::NotInstalled);
        if guid.is_empty() || !self.setting("Show Device Installed", 1.0) || apo_installed(&guid) { return; }
        log::write(format_args!("Equalizer APO is not installed on {name} {guid}"));
        self.open_panel(Kind::NotInstalled, self.texts.get(370), (500, 180), |a, p| {
            let t = |n| a.texts.get(n);
            let first = a.texts.with(371, &name);
            let close = p.width(t(380)).max(80) + 8;
            let width = [&first, t(372), t(376)].iter().map(|s| p.width(s) + 30).chain([p.width(t(378)) + 16 + 45 + close, p.width(t(374)) + 46, 500]).max().unwrap_or(500);
            p.label(0, 15, 15, 0, &first);
            p.label(0, 15, 42, 0, t(372));
            p.button(CONFIGURATOR, 15, 66, (p.width(t(374)) + 16).max(300), t(374), t(375));
            p.label(0, 15, 106, 0, t(376));
            p.check(HIDE, 15, 145, t(378), "", false);
            p.button(2, width - 15 - close, 141, close, t(380), "");
            p.widen(width);
        });
        let there = crate::store::install_path().is_some();
        if let Some(p) = self.panel(Kind::NotInstalled) { win::show(p.item(CONFIGURATOR), there); }
    }

    fn device_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::NotInstalled) else { return };
        let on = p.checked(e.id);
        match (e.id, e.code) {
            (HIDE, 0) => self.remember_on("Show Device Installed", !on),
            (CONFIGURATOR, 0) => {
                self.close_panel(Kind::NotInstalled);
                self.configurator();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ newer versions

    fn check_version(&mut self) {
        self.updates.day = today();
        if !self.setting("Check Newer Version", 1.0) || self.answers.is_some() || self.panel(Kind::NewVersion).is_some() { return; }
        let (hwnd, news) = (self.hwnd.0 as isize, self.updates.news.clone());
        std::thread::spawn(move || {
            // Without internet, or before the first release, there is nothing to say.
            let Ok(json) = net::fetch(RELEASES, |_, _| true) else { return log::write("No answer about newer versions") };
            let Some(release) = Release::read(&String::from_utf8_lossy(&json)) else { return };
            log::write(format_args!("The newest version is {}", release.version));
            if net::newer(&release.version, env!("CARGO_PKG_VERSION")) { report(hwnd, &news, News::Release(release)); }
        });
    }

    /// Reads what the download thread left.
    pub fn read_news(&mut self) {
        let news = std::mem::take(&mut *self.updates.news.lock().unwrap_or_else(|e| e.into_inner()));
        for n in news {
            match n {
                News::Release(r) => self.show_release(r),
                News::Headphones(text, value) => self.headphones_info(text, &value),
                News::NewHeadphones => self.load_headphones(),
                News::Apo(f) => self.apo_news(f),
                News::Progress(there, whole) => if let Some(p) = self.panel(Kind::NewVersion) {
                    if let Some(done) = (there * 100).checked_div(whole) { win::send(p.item(BAR), PBM_SETPOS, done, 0); }
                    p.set(STATUS, &self.texts.with(1062, &there.to_string()));
                },
                News::Ready(setup) => {
                    if let Some(p) = self.panel(Kind::NewVersion) { p.set(STATUS, &self.texts.with(1063, SHORT)); }
                    // SAFETY: the name outlives the call.
                    if self.answers.is_none() { unsafe { ShellExecuteW(Some(self.hwnd), None, &HSTRING::from(setup.as_os_str()), None, None, SW_SHOWNORMAL); } }
                    self.close_panel(Kind::NewVersion);
                }
                News::Failed => if let Some(p) = self.panel(Kind::NewVersion) {
                    p.set(STATUS, self.texts.get(1060));
                    p.enable(DOWNLOAD, true);
                },
            }
        }
    }

    pub fn show_release(&mut self, r: Release) {
        self.open_panel(Kind::NewVersion, self.texts.get(1050), (900, 400), |a, p| {
            const W: i32 = 900;
            const H: i32 = 400;
            let t = |n| a.texts.get(n);
            p.bold(0, 10, 10, &t(1052).replace("$1", &r.version).replace("$2", SHORT));
            p.lines(NOTES, (10, 32, W - 20, H - 105), true, "");
            p.set(NOTES, &r.notes.lines().collect::<Vec<_>>().join("\r\n"));
            let bar = p.add(BAR, PROGRESS_CLASSW, (10, 45, W - 20, 30), 0, 0, Font::Normal, "", "");
            p.label(STATUS, 10, 90, W - 20, "");
            for h in [bar, p.item(STATUS)] { win::show(h, false); }
            p.check(HIDE, 10, H - 66, t(1058), "", false);
            let (y, w) = (H - 35, |n| p.width(t(n)).max(80) + 8);
            p.button(DOWNLOAD, 10, y, w(1054), t(1054), &a.texts.with(1055, &r.version));
            p.button(README, W / 2 - w(1047) - 20, y, w(1047), t(1047), &a.texts.with(1048, &r.version));
            p.button(WEBSITE, W / 2 + 20, y, w(1045), t(1045), &a.texts.with(1046, SHORT));
            p.button(2, W - 10 - w(1056), y, w(1056), t(1056), t(1057));
            p.enable(DOWNLOAD, r.setup.is_some());
        });
        self.updates.release = Some(r);
    }

    fn version_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::NewVersion) else { return };
        let on = p.checked(e.id);
        match (e.id, e.code) {
            (HIDE, 0) => self.remember_on("Check Newer Version", !on),
            (README, 0) => self.open(w!("https://github.com/pleechka/peace-rs/releases/latest")),
            (WEBSITE, 0) => self.open(HOME),
            (DOWNLOAD, 0) => {
                win::show(p.item(NOTES), false);
                for id in [BAR, STATUS] { win::show(p.item(id), true); }
                p.enable(DOWNLOAD, false);
                p.set(STATUS, &self.texts.with(1061, SHORT));
                self.download();
            }
            _ => {}
        }
    }

    /// Fetches the setup. It is only started when it is the file GitHub knows.
    fn download(&mut self) {
        let Some((address, hash)) = self.updates.release.as_ref().and_then(|r| r.setup.clone()) else { return };
        if self.answers.is_some() { return; }
        let (hwnd, news, stop) = self.updates.begin(self.hwnd);
        std::thread::spawn(move || {
            let shown = std::cell::Cell::new(std::time::Instant::now());
            let progress = |there, whole| {
                if shown.get().elapsed() > Duration::from_millis(100) {
                    shown.set(std::time::Instant::now());
                    report(hwnd, &news, News::Progress(there, whole));
                }
                !stop.load(Ordering::Relaxed)
            };
            let file = std::env::temp_dir().join("Peace-rs-setup.exe");
            let ready = net::fetch(&address, progress).is_ok_and(|data| net::sha256(&data) == hash && std::fs::write(&file, data).is_ok());
            log::write(if ready { "The setup was downloaded" } else { "The setup could not be downloaded" });
            if !stop.load(Ordering::Relaxed) { report(hwnd, &news, if ready { News::Ready(file) } else { News::Failed }); }
        });
    }

    pub(super) fn stop_download(&mut self) { self.updates.stop.store(true, Ordering::Relaxed); }

    // ------------------------------------------------------------ a slider

    /// A property the configuration has for a slider: 0 to 2 are hints, 3 and 4 colours.
    pub(super) fn slider_property(&self, i: usize, n: u16) -> Option<&str> {
        let key = format!("Slider{} {n}", i + 1);
        self.state.config.slider_props.iter().find(|p| p.0 == key).map(|p| p.1.as_str())
    }

    fn set_slider_property(&mut self, i: usize, n: u16, value: &str) {
        if self.slider_property(i, n).unwrap_or("") == value { return; }
        let key = format!("Slider{} {n}", i + 1);
        let all = &mut self.state.config.slider_props;
        all.retain(|p| p.0 != key);
        if !value.is_empty() { all.push((key, value.into())); }
        let place = |k: &str| k.trim_start_matches("Slider").split_once(' ').and_then(|(i, n)| Some((i.parse::<u32>().ok()?, n.parse::<u32>().ok()?)));
        all.sort_by_key(|p| place(&p.0));
        self.state.edited();
        self.changed();
    }

    /// The own hint of a part of a slider. A quotation mark repeats the one before.
    pub(super) fn own_tip(&self, i: usize, part: u16) -> String {
        let mut tip = "";
        for n in 0..=part { match self.slider_property(i, n) { Some("\"") => {} t => tip = t.unwrap_or("") } }
        if tip.is_empty() { String::new() } else { format!("\r\n{tip}") }
    }

    pub fn open_slider(&mut self, i: usize) {
        self.close_panel(Kind::Slider);
        self.select_band(Some(i));
        let drawn = skin::look().draws_sliders();
        self.open_panel(Kind::Slider, "", (250, 72 + if drawn { 58 } else { 29 }), |a, p| {
            let t = |n| a.texts.get(n);
            for n in 0..3 { p.edit(TIPS + n, 0, 24 * n as i32, 250, a.slider_property(i, n).unwrap_or(""), t(100 + 2 * n)); }
            for (n, text, tip, clear, clear_tip) in [(0, 106, 107, 108, 109), (1, 111, 112, 113, 114)].into_iter().take(1 + drawn as usize) {
                let (y, w) = (72 + 29 * n as i32, (p.width(t(clear)) + 8).max(80));
                p.button(COLORS + n, 0, y, 246 - w, t(text), t(tip));
                p.button(COLORS + 10 + n, 250 - w, y, w, t(clear), t(clear_tip));
            }
        });
    }

    fn slider_event(&mut self, e: Event) {
        let (Some(p), Some(i)) = (self.panel(Kind::Slider), self.selected_band) else { return };
        match (e.id, e.code as u32) {
            (id, EN_KILLFOCUS | EN_CHANGE) if (TIPS..TIPS + 3).contains(&id) => {
                let text = p.text(id).trim().to_string();
                self.set_slider_property(i, id - TIPS, &text);
            }
            (COLORS, 0) | (131, 0) => {
                let n = 3 + e.id - COLORS;
                let now = self.slider_property(i, n).and_then(skin::color).unwrap_or(0xC0_C0C0);
                if let Some(c) = self.choose_color(now) { self.set_slider_property(i, n, &c.to_string()); }
                self.fill_speaker();
            }
            (id, 0) if (COLORS + 10..COLORS + 12).contains(&id) => {
                self.set_slider_property(i, 3 + id - COLORS - 10, "");
                self.fill_speaker();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the internet: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn the_latest_release_can_be_installed() {
        let release = Release::read(&String::from_utf8(net::fetch(RELEASES, |_, _| true).unwrap()).unwrap()).unwrap();
        assert!(net::newer(&release.version, "0.2.0") && !release.notes.is_empty(), "{}", release.version);
        let (address, hash) = release.setup.unwrap();
        assert_eq!(net::sha256(&net::fetch(&address, |_, _| true).unwrap()), hash);
    }
}

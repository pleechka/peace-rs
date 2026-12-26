//! "No effect?": looks for everything that can keep Equalizer APO from changing the sound and says what to do.
//! It also fetches the setup of Equalizer APO, for this window and for the program's own setup.
use super::*;
use crate::{audio, log, net, panel::{Event, Kind, Shown}};
use std::{path::Path, sync::atomic::Ordering};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_MORE_DATA},
    System::{
        Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
        Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD},
        RestartManager::{RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY, RM_PROCESS_INFO},
        SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64},
        Threading::{GetCurrentProcess, IsWow64Process2, WaitForSingleObject, INFINITE},
    },
    UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
};

pub mod effect_id {
    pub const ADVICE: u16 = 101;
    pub const ACT: u16 = 102;
    /// The colour of a line and the line itself, from the first on.
    pub const MARKS: u16 = 110;
    pub const LINES: u16 = 130;
}
use effect_id::*;

const APO_FILES: &str = "https://sourceforge.net/projects/equalizerapo/files/1.4.2/";
/// The setups of Equalizer APO 1.4.2 for both kinds of processors: name, SHA-256 and size.
/// Only these files are ever started, whatever a server sends.
const APO_SETUPS: [(&str, &str, usize); 2] = [
    ("EqualizerAPO-x64-1.4.2.exe", "7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa", 11_980_366),
    ("EqualizerAPO-ARM64-1.4.2.exe", "0dbfc64dee60f94cf77b297feb1f54d2633d49669bb474086fffb8db23e8f066", 8_870_288),
];

/// How far the setup of Equalizer APO is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fetch { Progress(usize), /** Its window is open. */ Opened, Ended, Failed, /** Windows or the user didn't let it start. */ Refused }

impl Fetch {
    pub fn busy(self) -> bool { matches!(self, Fetch::Progress(_) | Fetch::Opened) }
}

/// Everything the sound depends on, in the order in which it is looked at.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub installed: bool,
    pub included: bool,
    /// The original program is running, too.
    pub original: bool,
    pub on: bool,
    pub muted: bool,
    /// The configuration does something.
    pub changes: bool,
    /// What Windows plays on, if that is known.
    pub device: Option<String>,
    /// The device the configuration is for, when that is another one.
    pub only: Option<String>,
    pub connected: bool,
    /// The sound enhancements of the device, of which Equalizer APO is one.
    pub enhanced: bool,
    /// Windows accepts enhancements that have no signature of Microsoft.
    pub allowed: bool,
    /// Whether Windows uses Equalizer APO at this moment. Without sound nobody knows.
    pub working: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble { Missing, NotIncluded, Original, Off, Muted, Flat, OtherDevice, NotConnected, NotEnhanced, Forbidden, NotWorking }

/// The number of lines in the window.
const COUNT: usize = 8;

impl Trouble {
    const ALL: [Trouble; 11] = [
        Trouble::Missing, Trouble::NotIncluded, Trouble::Original, Trouble::Off, Trouble::Muted, Trouble::Flat, Trouble::OtherDevice, Trouble::NotConnected, Trouble::NotEnhanced, Trouble::Forbidden,
        Trouble::NotWorking,
    ];
    fn line(self) -> usize {
        match self {
            Trouble::Missing => 0, Trouble::NotIncluded => 1, Trouble::Original | Trouble::Off | Trouble::Muted => 2, Trouble::Flat => 3, Trouble::OtherDevice => 4, Trouble::NotConnected => 5,
            Trouble::NotEnhanced | Trouble::Forbidden => 6, Trouble::NotWorking => 7,
        }
    }
}

impl Facts {
    /// The first thing that has to be put right.
    pub fn trouble(&self) -> Option<Trouble> {
        [
            (!self.installed, Trouble::Missing), (!self.included, Trouble::NotIncluded), (self.original, Trouble::Original), (!self.on, Trouble::Off), (self.muted, Trouble::Muted),
            (!self.changes, Trouble::Flat), (self.only.is_some(), Trouble::OtherDevice), (!self.connected, Trouble::NotConnected), (!self.enhanced, Trouble::NotEnhanced),
            (!self.allowed, Trouble::Forbidden), (self.working == Some(false), Trouble::NotWorking),
        ].into_iter().find(|t| t.0).map(|t| t.1)
    }

    /// Something is wrong that nobody chose: worth a hint without being asked.
    fn broken(&self) -> bool { !self.installed || !self.included || self.device.is_some() && !(self.connected && self.enhanced && self.allowed) }
}

fn number(key: &str, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: a number of four bytes.
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as _), Some(&mut size)).is_ok().then_some(value) }
}

/// Whether nobody switched the enhancements of a device off.
fn enhanced(guid: &str) -> bool {
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{guid}\FxProperties");
    number(&key, w!("{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5")).unwrap_or(0) == 0
}

fn allowed() -> bool { number(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Audio", w!("DisableProtectedAudioDG")) == Some(1) }

/// Whether any program uses a file. Windows knows this for updates; here it tells that its sound engine has loaded Equalizer APO.
fn in_use(file: &Path) -> Option<bool> {
    let name = HSTRING::from(file.as_os_str());
    let (mut session, mut key) = (0u32, [0u16; CCH_RM_SESSION_KEY as usize + 1]);
    // SAFETY: the buffers have the sizes Windows asks for, and the session ends here.
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())).is_err() { return None; }
        let (mut needed, mut count, mut reasons, mut all) = (0u32, 4u32, 0u32, [RM_PROCESS_INFO::default(); 4]);
        let result = RmRegisterResources(session, Some(&[PCWSTR(name.as_ptr())]), None, None).ok().map(|()| RmGetList(session, &mut needed, &mut count, Some(all.as_mut_ptr()), &mut reasons));
        let _ = RmEndSession(session);
        match result { Ok(r) if r.is_ok() || r == ERROR_MORE_DATA => Some(needed > 0), _ => None }
    }
}

/// The setup of Equalizer APO for this processor. A program for the other kind would still see its own here.
fn apo_setup() -> (&'static str, &'static str, usize) {
    let (mut process, mut machine) = (IMAGE_FILE_MACHINE::default(), IMAGE_FILE_MACHINE::default());
    // SAFETY: plain call with two numbers.
    let known = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut machine)) }.is_ok();
    APO_SETUPS[(known && machine == IMAGE_FILE_MACHINE_ARM64) as usize]
}

/// Starts a program and waits for its end. False when it didn't start.
fn run_setup(file: &Path, started: impl FnOnce()) -> bool {
    let name = HSTRING::from(file.as_os_str());
    let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, lpFile: PCWSTR(name.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    // SAFETY: the structure and the name outlive the call; the process belongs to us until it is closed. Shell calls want COM.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let ok = ShellExecuteExW(&mut i).is_ok();
        if ok {
            started();
            if !i.hProcess.is_invalid() {
                WaitForSingleObject(i.hProcess, INFINITE);
                let _ = CloseHandle(i.hProcess);
            }
        }
        if com { CoUninitialize(); }
        ok
    }
}

/// The colour of a line: right, wrong or not known.
const COLORS: [u32; 3] = [0x2E_A043, 0xD0_3A2B, 0x9A_9A9A];

thread_local! { static BROKEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Whether the link in the main window shall be noticed.
pub(super) fn broken() -> bool { BROKEN.get() }

impl App {
    // ------------------------------------------------------------ fetching Equalizer APO

    /// Fetches the setup of Equalizer APO and starts it. It is only started when it is the file this program knows.
    pub fn get_apo(&mut self) {
        if self.updates.apo.is_some_and(Fetch::busy) { return; }
        self.apo_news(Fetch::Progress(0));
        if self.answers.is_some() { return; }
        let (hwnd, news, stop) = self.updates.begin(self.hwnd);
        std::thread::spawn(move || {
            let tell = |f| notes::report(hwnd, &news, notes::News::Apo(f));
            let (name, hash, _) = apo_setup();
            let shown = std::cell::Cell::new(std::time::Instant::now());
            let progress = |there, _| {
                if shown.get().elapsed() > Duration::from_millis(100) {
                    shown.set(std::time::Instant::now());
                    tell(Fetch::Progress(there));
                }
                !stop.load(Ordering::Relaxed)
            };
            let file = std::env::temp_dir().join(name);
            let fetched = net::fetch(&format!("{APO_FILES}{name}"), progress).is_ok_and(|data| net::sha256(&data) == hash && std::fs::write(&file, data).is_ok());
            if stop.load(Ordering::Relaxed) { return; }
            log::write(if fetched { "The setup of Equalizer APO was downloaded" } else { "The setup of Equalizer APO could not be downloaded" });
            if !fetched { return tell(Fetch::Failed); }
            let ran = run_setup(&file, || tell(Fetch::Opened));
            let _ = std::fs::remove_file(&file);
            tell(if ran { Fetch::Ended } else { Fetch::Refused });
        });
    }

    pub(super) fn apo_news(&mut self, f: Fetch) {
        self.updates.apo = Some(f);
        if f == Fetch::Ended {
            log::write("The setup of Equalizer APO has ended");
            if self.panel(Kind::Setup).is_some() {
                // Only now it is known where its folder is.
                if self.state.store.live { self.state.store = Store::open(None); }
                self.state.reload();
            } else if self.apo_there() && self.answers.is_none() {
                // Everything about files begins anew.
                self.restart = true;
                return self.close();
            }
        }
        self.fill_setup();
        self.fill_effect();
    }

    pub(super) fn apo_there(&self) -> bool { self.state.store.dir.is_dir() && (!self.state.store.live || store::install_path().is_some()) }

    /// What happens with the setup of Equalizer APO, in words.
    pub(super) fn apo_text(&self) -> String {
        let own = |en, ru| self.texts.own(en, ru);
        let mb = |n: usize| format!("{:.1}", n as f64 / 1e6);
        match self.updates.apo {
            None => own("Equalizer APO is the free program that changes the sound. Peace-rs fetches it from its website ($1 MB) and starts its setup.",
                "Equalizer APO — бесплатная программа, которая меняет звук. Peace-rs скачает её с официальной страницы ($1 МБ) и запустит установку.").replace("$1", &mb(apo_setup().2)),
            Some(Fetch::Progress(n)) => own("Downloading Equalizer APO: $1 of $2 MB", "Скачивается Equalizer APO: $1 из $2 МБ").replace("$1", &mb(n)).replace("$2", &mb(apo_setup().2)),
            Some(Fetch::Opened) => own("The setup of Equalizer APO is open. Tick your headphones and speakers there. Should it want to restart Windows, choose \"later\" and finish here first.",
                "Открыта установка Equalizer APO. Отметьте в ней свои наушники и колонки. Если она предложит перезагрузить Windows, выберите «позже» и сначала закончите здесь.").into(),
            Some(Fetch::Ended) if self.apo_there() => own("Equalizer APO is installed. Now install Peace-rs, then restart Windows once.", "Equalizer APO установлен. Теперь установите Peace-rs, а потом один раз перезагрузите Windows.").into(),
            Some(Fetch::Ended) => own("The setup has ended, but Equalizer APO is not there. Please try again.", "Установка закончилась, но Equalizer APO не появился. Попробуйте ещё раз.").into(),
            Some(Fetch::Failed) => own("The download failed. Try again, or get Equalizer APO from its website: sourceforge.net/projects/equalizerapo",
                "Скачать не удалось. Попробуйте ещё раз или возьмите Equalizer APO на его сайте: sourceforge.net/projects/equalizerapo").into(),
            Some(Fetch::Refused) => own("The setup of Equalizer APO was not started. It needs the rights of an administrator.", "Установка Equalizer APO не запустилась. Ей нужны права администратора.").into(),
        }
    }

    // ------------------------------------------------------------ looking for the reason

    /// `all` also asks who uses Equalizer APO, which takes a moment.
    fn facts(&self, all: bool) -> Facts {
        let (state, c) = (&self.state, &self.state.config);
        let device = self.audio.devices.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.default && !d.input).cloned();
        let guid = device.as_ref().map_or("", |d| &d.guid);
        let working = || {
            let used = in_use(&store::install_path()?.join("EqualizerAPO.dll"))?;
            // Silence says nothing: without sound Windows doesn't load it.
            if used { Some(true) } else { audio::peaks().filter(|p| p.0 > 0.0).map(|_| false) }
        };
        Facts {
            installed: self.apo_there(), included: state.store.included() == store::Included::Ready, original: state.blocked, on: state.on, muted: state.muted,
            changes: !peace_core::apo::build(c, "", false).trim().is_empty(),
            only: (device.is_some() && !c.device_guid.is_empty() && !c.device_guid.eq_ignore_ascii_case(guid)).then(|| c.device.clone()),
            // A device nobody knows is not to blame.
            connected: device.is_none() || notes::apo_installed(guid), enhanced: device.is_none() || enhanced(guid), allowed: allowed(),
            working: if all { working() } else { None }, device: device.map(|d| d.name),
        }
    }

    /// A quick look without being asked: the link in the window turns red when Equalizer APO can't work.
    pub(super) fn look_for_trouble(&mut self) {
        if self.answers.is_some() { return; }
        self.show_broken(self.facts(false).broken() && self.setting("Show Device Installed", 1.0));
    }

    pub fn show_broken(&self, broken: bool) {
        if BROKEN.replace(broken) == broken { return; }
        // SAFETY: plain window call.
        if let Some(h) = self.item(id::NO_EFFECT) { unsafe { let _ = InvalidateRect(Some(h), None, true); } }
    }

    fn effect_line(&self, line: usize, f: &Facts, t: Option<Trouble>) -> String {
        let own = |en, ru| self.texts.own(en, ru);
        let device = f.device.as_deref().unwrap_or("");
        let text = match (line, t) {
            (0, None) => own("Equalizer APO is installed", "Equalizer APO установлен"),
            (0, _) => own("Equalizer APO is not installed", "Equalizer APO не установлен"),
            (1, None) => own("It reads the commands of Peace-rs", "Он читает команды Peace-rs"),
            (1, _) => own("It does not read the commands of Peace-rs", "Он не читает команды Peace-rs"),
            (2, None) => own("Peace-rs is switched on", "Peace-rs включён"),
            (2, Some(Trouble::Off)) => own("Peace-rs is switched off", "Peace-rs выключен"),
            (2, Some(Trouble::Muted)) => own("Peace-rs mutes the sound", "Peace-rs заглушает звук"),
            (2, _) => own("The original Peace is running, too", "Одновременно запущен исходный Peace"),
            (3, None) => own("The configuration changes the sound", "Конфигурация меняет звук"),
            (3, _) => own("The configuration leaves the sound as it is", "Конфигурация ничего не меняет в звуке"),
            (4, None) if f.device.is_none() => own("Windows has no device to play on", "В Windows нет устройства вывода звука"),
            (4, None) => own("Windows plays on: $1", "Windows играет на: $1"),
            (4, _) => own("Windows plays on $1, the configuration is only for $2", "Windows играет на $1, а конфигурация только для $2"),
            (5, None) => own("Equalizer APO is connected to this device", "Equalizer APO подключён к этому устройству"),
            (5, _) => own("Equalizer APO is not connected to this device", "Equalizer APO не подключён к этому устройству"),
            (6, None) => own("Windows lets it change the sound", "Windows разрешает ему менять звук"),
            (6, Some(Trouble::NotEnhanced)) => own("The sound enhancements of this device are switched off in Windows", "Улучшения звука для этого устройства выключены в Windows"),
            (6, _) => own("Windows does not let it change the sound", "Windows не разрешает ему менять звук"),
            (_, Some(_)) => own("Sound is playing, but Equalizer APO is not at work", "Звук идёт, но Equalizer APO не работает"),
            _ if f.working == Some(true) => own("It is at work right now", "Прямо сейчас он работает"),
            _ => own("Nothing is playing, so it can't be seen at work", "Сейчас ничего не играет, поэтому его работу не проверить"),
        };
        text.replace("$1", device).replace("$2", f.only.as_deref().unwrap_or(""))
    }

    /// What to do, and the words on the button that does it.
    fn advice(&self, f: &Facts, t: Option<Trouble>) -> (String, &str) {
        let own = |en, ru| self.texts.own(en, ru);
        let selector = own("Open the Device Selector", "Открыть Device Selector");
        let (text, button) = match t {
            Some(Trouble::Missing) => return (self.apo_text(), own("Install Equalizer APO", "Установить Equalizer APO")),
            Some(Trouble::NotIncluded) => (own("Its file config.txt has to name peace.txt. Peace-rs can write that line for you.", "В его файле config.txt должен быть указан peace.txt. Peace-rs может вписать эту строку сам."), own("Put it right", "Исправить")),
            Some(Trouble::Original) => (own("Both programs write the same files, so only one may run. Close Peace, then this window looks again.", "Обе программы пишут одни и те же файлы, поэтому работать должна только одна. Закройте Peace, и это окно проверит всё снова."), ""),
            Some(Trouble::Off) => (own("The switch at the top right of the window is off.", "Переключатель справа вверху окна выключен."), own("Switch on", "Включить")),
            Some(Trouble::Muted) => (own("The small speaker beside the pre amplifying is crossed out.", "Маленький динамик рядом с предусилением перечёркнут."), own("Switch the sound on", "Включить звук")),
            Some(Trouble::Flat) => (own("All sliders are at 0 dB. Click a configuration in the list, for example \"Bass Boost\", or move a slider.", "Все ползунки стоят на 0 дБ. Выберите в списке конфигурацию, например «Bass Boost», или сдвиньте ползунок."), ""),
            Some(Trouble::OtherDevice) => (own("The list at the right says which device the configuration is for.", "В списке справа указано, для какого устройства эта конфигурация."), own("Use it for all devices", "Применять ко всем устройствам")),
            Some(Trouble::NotConnected) => (own("Tick \"$1\" in the Device Selector of Equalizer APO and confirm. If nothing changes then, restart Windows.", "Отметьте «$1» в Device Selector программы Equalizer APO и подтвердите. Если ничего не изменится, перезагрузите Windows."), selector),
            Some(Trouble::NotEnhanced) => (own("Equalizer APO is such an enhancement. In the sound settings of Windows choose the device and switch \"Audio enhancements\" on.", "Equalizer APO — одно из таких улучшений. В настройках звука Windows выберите устройство и включите «Улучшения звука»."), own("Open the sound settings", "Открыть настройки звука")),
            Some(Trouble::Forbidden) => (own("An update of Windows can cause this. The Device Selector of Equalizer APO notices it and offers to put it right.", "Так бывает после обновления Windows. Device Selector программы Equalizer APO заметит это и предложит исправить."), selector),
            Some(Trouble::NotWorking) => (own("Restart the sound of Windows or the computer. Programs that use the device alone (ASIO, exclusive mode) go past every equalizer.", "Перезапустите звук Windows или компьютер. Программы, занявшие устройство целиком (ASIO, монопольный режим), обходят любой эквалайзер."), own("Restart the sound", "Перезапустить звук")),
            None if f.working == Some(true) => (own("Everything is right. Click the switch at the top right while music plays to hear the difference.", "Всё в порядке. Чтобы услышать разницу, щёлкните переключатель справа вверху, пока играет музыка."), ""),
            None => (own("Everything is set up. Play some music: the last line then says whether Equalizer APO is at work.", "Всё настроено. Включите музыку, и последняя строка покажет, работает ли Equalizer APO."), ""),
        };
        (text.replace("$1", f.device.as_deref().unwrap_or("")), button)
    }

    pub fn open_no_effect(&mut self) {
        let title = self.texts.own("Why don't I hear anything change?", "Почему не слышно эффекта?");
        self.open_panel(Kind::NoEffect, title, (560, 290), |a, p| {
            // As wide as the widest line can get, apart from the names of devices.
            let none = Facts { installed: true, included: true, original: false, on: true, muted: false, changes: true, device: Some(String::new()), only: None, connected: true, enhanced: true, allowed: true, working: None };
            let lines = Trouble::ALL.iter().map(|t| a.effect_line(t.line(), &none, Some(*t))).chain((0..COUNT).map(|l| a.effect_line(l, &none, None)));
            let close = p.width(a.texts.get(2205)).max(80) + 8;
            let act = Trouble::ALL.iter().map(|t| p.width(a.advice(&none, Some(*t)).1)).max().unwrap_or(0) + 20;
            let width = lines.map(|l| p.width(&l) + 60).chain([560, 45 + act + close]).max().unwrap_or(560);
            for i in 0..COUNT as u16 {
                let y = 14 + 22 * i as i32;
                p.mark(MARKS + i, (15, y + 2, 10, 10), COLORS[2] as i32);
                p.add(LINES + i, win::STATIC, (35, y, width - 50, 18), 0x4080, 0, Font::Normal, "", "");
            }
            p.wrapped(ADVICE, (15, 198, width - 30, 48), "");
            p.button(ACT, 15, 254, act, "", "");
            p.button(2, width - 15 - close, 254, close, a.texts.get(2205), "");
            p.widen(width);
        });
        self.fill_effect();
        // SAFETY: a timer of this window. What is put right elsewhere shows up by itself.
        if self.answers.is_none() { unsafe { SetTimer(Some(self.hwnd), EFFECT_TIMER, 2000, None); } }
    }

    pub(super) fn no_effect_closed(&self) {
        // SAFETY: as above.
        unsafe { let _ = KillTimer(Some(self.hwnd), EFFECT_TIMER); }
    }

    pub(super) fn fill_effect(&self) {
        if self.panel(Kind::NoEffect).is_none() { return; }
        let facts = self.facts(true);
        self.show_facts(&facts);
        if self.answers.is_none() { self.show_broken(facts.broken() && self.setting("Show Device Installed", 1.0)); }
    }

    pub fn show_facts(&self, f: &Facts) {
        let Some(p) = self.panel(Kind::NoEffect) else { return };
        let trouble = f.trouble();
        let last = trouble.map_or(COUNT, Trouble::line);
        let set = |id, text: &str| if p.text(id) != text { p.set(id, text) };
        for i in 0..COUNT {
            // What comes after the first trouble depends on it.
            let (text, color) = if i < last { (self.effect_line(i, f, None), if i == 7 && f.working.is_none() || i == 4 && f.device.is_none() { 2 } else { 0 }) }
                else if i == last { (self.effect_line(i, f, trouble), 1) } else { (String::new(), 2) };
            set(LINES + i as u16, &text);
            win::show(p.item(MARKS + i as u16), !text.is_empty());
            p.show_in(MARKS + i as u16, Shown::Color(COLORS[color]));
        }
        let (text, button) = self.advice(f, trouble);
        set(ADVICE, &text);
        set(ACT, button);
        win::show(p.item(ACT), !button.is_empty());
        p.enable(ACT, !(trouble == Some(Trouble::Missing) && self.updates.apo.is_some_and(Fetch::busy)));
    }

    pub(super) fn effect_event(&mut self, e: Event) {
        if (e.id, e.code) == (ACT, 0) { if let Some(t) = self.facts(true).trouble() { self.put_right(t); } }
    }

    pub fn put_right(&mut self, t: Trouble) {
        match t {
            Trouble::Missing => self.get_apo(),
            Trouble::NotIncluded => { self.set_up(); self.take_effect(); self.fill_message(); }
            Trouble::Off => self.click(id::SWITCH_OFF),
            Trouble::Muted => self.click(id::SPEAKER_OFF),
            Trouble::OtherDevice => self.use_device(String::new(), String::new()),
            Trouble::NotConnected | Trouble::Forbidden => self.configurator(),
            Trouble::NotEnhanced => self.open(w!("ms-settings:sound")),
            Trouble::NotWorking => self.restart_audio(),
            Trouble::Original | Trouble::Flat => {}
        }
        self.fill_effect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fine() -> Facts {
        Facts { installed: true, included: true, original: false, on: true, muted: false, changes: true, device: Some("Speakers".into()), only: None, connected: true, enhanced: true, allowed: true, working: Some(true) }
    }

    #[test]
    fn the_first_trouble_counts() {
        assert_eq!(fine().trouble(), None);
        assert_eq!(Facts { working: None, ..fine() }.trouble(), None);
        let all = [
            (Facts { installed: false, included: false, connected: false, ..fine() }, Trouble::Missing), (Facts { included: false, on: false, ..fine() }, Trouble::NotIncluded),
            (Facts { original: true, on: false, ..fine() }, Trouble::Original), (Facts { on: false, muted: true, ..fine() }, Trouble::Off), (Facts { muted: true, changes: false, ..fine() }, Trouble::Muted),
            (Facts { changes: false, connected: false, ..fine() }, Trouble::Flat), (Facts { only: Some("Headset".into()), connected: false, ..fine() }, Trouble::OtherDevice),
            (Facts { connected: false, working: Some(false), ..fine() }, Trouble::NotConnected), (Facts { enhanced: false, allowed: false, ..fine() }, Trouble::NotEnhanced),
            (Facts { allowed: false, working: Some(false), ..fine() }, Trouble::Forbidden), (Facts { working: Some(false), ..fine() }, Trouble::NotWorking),
        ];
        for (facts, trouble) in &all { assert_eq!(facts.trouble(), Some(*trouble)); }
        assert_eq!(all.map(|a| a.1), Trouble::ALL);
        // What somebody chose is no reason for a red link.
        for (i, broken) in [true, true, false, false, false, false, true, true, true, true, false].into_iter().enumerate() { assert_eq!(all_of(i).broken(), broken, "{i}"); }
        fn all_of(i: usize) -> Facts {
            match i { 0 => Facts { installed: false, ..fine() }, 1 => Facts { included: false, ..fine() }, 2 => Facts { on: false, ..fine() }, 3 => Facts { muted: true, ..fine() }, 4 => Facts { changes: false, ..fine() },
                5 => Facts { only: Some(String::new()), ..fine() }, 6 => Facts { connected: false, ..fine() }, 7 => Facts { enhanced: false, ..fine() }, 8 => Facts { allowed: false, ..fine() },
                9 => Facts { connected: false, only: Some(String::new()), ..fine() }, _ => Facts { device: None, connected: false, ..fine() } }
        }
    }

    #[test]
    fn a_configuration_without_changes() {
        let limits = peace_core::preset::Limits::default();
        assert!(peace_core::apo::build(&peace_core::preset::read("", &limits), "", false).trim().is_empty());
    }

    #[test]
    fn who_uses_a_file() {
        let file = std::env::temp_dir().join(format!("peace-rs-in-use-{}", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        assert_eq!(in_use(&file), Some(false));
        let open = std::fs::File::open(&file).unwrap();
        assert_eq!(in_use(&file), Some(true));
        drop(open);
        std::fs::remove_file(&file).unwrap();
    }

    /// Needs the internet: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn equalizer_apo_can_be_fetched() {
        for (name, hash, size) in APO_SETUPS {
            let data = net::fetch(&format!("{APO_FILES}{name}"), |_, _| true).unwrap();
            assert_eq!((data.len(), net::sha256(&data).as_str()), (size, hash), "{name}");
        }
    }
}

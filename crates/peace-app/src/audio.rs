//! Sound level, volume and playback devices.
//!
//! Windows reports volume and device changes by itself. Only the level has to be
//! read again and again, and that stops while nobody can see it.
use crate::{level, meter::Bar, win};
use std::{
    sync::{atomic::{AtomicU32, Ordering::Relaxed}, mpsc::{self, Receiver, RecvTimeoutError, Sender}, Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Interface, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, PROPERTYKEY},
        Media::Audio::{
            eAll, eCapture, eMultimedia, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, IMMEndpoint, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
            AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, WAVEFORMATEX, DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED,
            Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl, IAudioMeterInformation},
        },
        System::Variant::VT_BLOB,
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ},
        UI::WindowsAndMessaging::WM_APP,
    },
};

/// Percent and mute state of Windows' volume, or `usize::MAX` without a device.
pub const VOLUME: u32 = WM_APP + 2;
/// The list of devices may have changed.
pub const DEVICES: u32 = WM_APP + 3;
/// The sound reached its maximum (1) or no longer does (0).
pub const CLIP: u32 = WM_APP + 4;
/// Level in percent, for the taskbar.
pub const TASKBAR: u32 = WM_APP + 5;

/// The number of channels of the default device, for the window with all of them.
pub const CHANNELS: u32 = WM_APP + 7;
/// The sound was switched off because it was too loud.
pub const FORCED: u32 = WM_APP + 9;
/// Volume in percent and mute state (256) of one of the `OTHERS`, or -1 without it.
pub const OTHER: u32 = WM_APP + 15;
/// The number of a channel that reached its maximum (1) or no longer does (0).
pub const CHANNEL_CLIP: u32 = WM_APP + 16;

/// Devices that are switched off together with the default one: the output an input is also played on, and a chosen one.
pub const OTHERS: usize = 2;

/// Time between two looks at the level: while sound plays, and in silence.
const SILENT: Duration = Duration::from_millis(60);
/// How long the clip light stays on, and the time between two steps of the clipping protection.
const CLIP_TIME: Duration = Duration::from_millis(80);

pub enum Command {
    Volume(f32),
    Mute(bool),
    /// The bars to move: their window handles and the width they can fill.
    Bars(isize, isize, i32),
    /// Whether the bars can be seen, and whether clipping or the taskbar need the level anyway.
    Watch { bars: bool, clip: bool, taskbar: bool },
    /// The bars of all channels and the width they can fill. Without bars the channels are left alone.
    Meters(Vec<isize>, i32),
    Force(Force),
    OtherVolume(usize, f32),
    OtherMute(usize, bool),
    DefaultDevice,
    Quit,
}

/// When sound is switched off by force, and what else then is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Force {
    pub on: bool,
    /// Percent of the full level behind Windows' volume.
    pub limit: f32,
    /// Also the output that the default input is played on.
    pub listener: bool,
    /// The GUID of one more device, or nothing.
    pub include: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// The GUID without its prefix, as Peace stores it.
    pub guid: String,
    /// "Name, connection" as shown in the list.
    pub name: String,
    /// Samples a second.
    pub rate: u32,
    /// Used by programs that do not ask for a certain device.
    pub default: bool,
    /// A microphone or another input.
    pub input: bool,
}

impl Force {
    /// `volume` is 0 while the sound is off.
    fn applies(&self, peak: f32, volume: f32) -> bool { self.on && peak * volume * 100.0 > self.limit }
}

pub struct Audio {
    commands: Sender<Command>,
    pub devices: Arc<Mutex<Vec<Device>>>,
    /// The GUID of the output that the default input is played on.
    pub listener: Arc<Mutex<String>>,
    thread: Option<JoinHandle<()>>,
}

impl Audio {
    /// `demo` moves the bars without sound, for measurements and pictures.
    /// Without any frames (`fps` is 0) the sound devices are left alone.
    pub fn start(window: HWND, fps: f32, demo: bool) -> Self {
        let (commands, rx) = mpsc::channel();
        let devices = Arc::new(Mutex::new(Vec::new()));
        let listener = Arc::new(Mutex::new(String::new()));
        if fps == 0.0 { return Audio { commands, devices, listener, thread: None }; }
        let (tx, list, window) = (commands.clone(), (devices.clone(), listener.clone()), window.0 as isize);
        let thread = thread::Builder::new().name("audio".into()).spawn(move || {
            // SAFETY: COM is initialised for this thread and all its objects are gone when `run` returns.
            unsafe {
                let ready = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let _ = run(window, &rx, &tx, &list, Duration::from_secs_f32(1.0 / fps), demo);
                if ready { CoUninitialize(); }
            }
        }).ok();
        Audio { commands, devices, listener, thread }
    }

    pub fn tell(&self, c: Command) {
        let _ = self.commands.send(c);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.tell(Command::Quit);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}

/// Something like music: two beats a second that fade away over a moving ground.
fn beat(t: f32) -> f32 {
    0.35 + 0.08 * (t * 1.7).sin() + 0.05 * (t * 23.0).sin() + 0.4 * (-6.0 * (t * 2.0).fract()).exp()
}

/// Told by Windows about new, removed and default devices.
#[implement(IMMNotificationClient)]
struct Watcher {
    window: isize,
    commands: Sender<Command>,
}

impl Watcher_Impl {
    fn changed(&self) -> Result<()> {
        win::post(hwnd(self.window), DEVICES, 0, 0);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { self.changed() }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { self.changed() }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { self.changed() }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        let _ = flow;
        if role == eMultimedia { let _ = self.commands.send(Command::DefaultDevice); }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if key.fmtid == LISTENER.fmtid { let _ = self.commands.send(Command::DefaultDevice); }
        Ok(())
    }
}

/// Told by Windows about every change of the volume, whoever makes it.
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeWatcher(isize, Scale);

impl IAudioEndpointVolumeCallback_Impl for VolumeWatcher_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows passes valid data for the time of the call.
        if let Some(d) = unsafe { data.as_ref() } { tell_volume(self.0, &self.1, d.fMasterVolume, d.bMuted.as_bool()); }
        Ok(())
    }
}

/// The same for a device that is switched off together with the default one.
#[implement(IAudioEndpointVolumeCallback)]
struct OtherWatcher(isize, usize);

impl IAudioEndpointVolumeCallback_Impl for OtherWatcher_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows passes valid data for the time of the call.
        if let Some(d) = unsafe { data.as_ref() } { tell_other(self.0, self.1, d.fMasterVolume, d.bMuted.as_bool()); }
        Ok(())
    }
}

fn tell_other(window: isize, which: usize, volume: f32, muted: bool) {
    win::post(hwnd(window), OTHER, which, (volume * 100.0).round() as isize | if muted { 256 } else { 0 });
}

struct Other { volume: IAudioEndpointVolume, callback: IAudioEndpointVolumeCallback }

impl Other {
    unsafe fn open(devices: &IMMDeviceEnumerator, id: &str, window: isize, which: usize) -> Result<Self> {
        let volume: IAudioEndpointVolume = devices.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
        let callback: IAudioEndpointVolumeCallback = OtherWatcher(window, which).into();
        volume.RegisterControlChangeNotify(&callback)?;
        tell_other(window, which, volume.GetMasterVolumeLevelScalar()?, volume.GetMute()?.as_bool());
        Ok(Other { volume, callback })
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        // SAFETY: registered in `open`.
        unsafe { let _ = self.volume.UnregisterControlChangeNotify(&self.callback); }
    }
}

/// "Listen to this device" of an input: the device it is played on.
const LISTENER: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x24dbb0fc_9311_4b3d_9cf0_18ff155639d4), pid: 0 };

unsafe fn find_listener(devices: &IMMDeviceEnumerator) -> Option<String> {
    let id = devices.GetDefaultAudioEndpoint(eCapture, eMultimedia).ok()?.OpenPropertyStore(STGM_READ).ok()?.GetValue(&LISTENER).ok()?.to_string();
    id.contains("}.").then_some(id)
}

/// The channels of the window that shows all of them.
#[derive(Default)]
struct Meters { bars: Vec<isize>, width: i32, now: Vec<Bar>, shown: Vec<(i32, i32)>, clipped: Vec<Option<Instant>>, levels: Vec<f32> }

impl Meters {
    unsafe fn open(&mut self, endpoint: Option<&Endpoint>, window: isize) {
        let count = endpoint.and_then(|e| e.meter.GetMeteringChannelCount().ok()).unwrap_or(0) as usize;
        (self.now, self.shown, self.clipped, self.levels) = (vec![Bar::default(); count], vec![(0, 0); count], vec![None; count], vec![0.0; count]);
        if self.bars.is_empty() { return; }
        for b in &self.bars { win::post(hwnd(*b), level::LENGTH, 0, 0); }
        win::post(hwnd(window), CHANNELS, count, 0);
    }

    unsafe fn step(&mut self, meter: &IAudioMeterInformation, seconds: f32, demo: Option<f32>, window: isize) {
        if self.levels.is_empty() || meter.GetChannelsPeakValues(&mut self.levels).is_err() { return; }
        for (i, bar) in self.bars.iter().enumerate().take(self.levels.len()) {
            let level = demo.map_or(self.levels[i], |t| beat(t + i as f32 * 0.11) * (1.0 - 0.1 * i as f32)).clamp(0.0, 1.0);
            self.now[i].step(level, seconds);
            let pixels = |v: f32| (v * self.width as f32).round() as i32;
            let new = (pixels(self.now[i].level), pixels(self.now[i].peak));
            if new != self.shown[i] {
                self.shown[i] = new;
                win::post(hwnd(*bar), level::LENGTH, new.0 as usize, new.1 as isize);
            }
            if let Some(on) = light(&mut self.clipped[i], level) { win::post(hwnd(window), CHANNEL_CLIP, i, on as isize); }
        }
    }
}

/// Whether the light for the maximum has to change. It stays on for a moment.
fn light(since: &mut Option<Instant>, level: f32) -> Option<bool> {
    let old = since.is_none_or(|t| t.elapsed() >= CLIP_TIME);
    if level > 0.999_999 && old { *since = Some(Instant::now()); Some(true) }
    else if level <= 0.999_999 && old && since.take().is_some() { Some(false) }
    else { None }
}

/// What Windows lets through, 0 to 1, as the bits of an `f32`. Reading it here
/// saves asking the audio service in every frame.
type Scale = Arc<AtomicU32>;

fn tell_volume(window: isize, scale: &Scale, volume: f32, muted: bool) {
    scale.store(if muted { 0.0 } else { volume }.to_bits(), Relaxed);
    win::post(hwnd(window), VOLUME, (volume * 100.0).round() as usize, muted as isize);
}

struct Endpoint {
    meter: IAudioMeterInformation,
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    scale: Scale,
}

impl Endpoint {
    unsafe fn open(devices: &IMMDeviceEnumerator, window: isize) -> Result<Self> {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let scale = Scale::default();
        let callback: IAudioEndpointVolumeCallback = VolumeWatcher(window, scale.clone()).into();
        volume.RegisterControlChangeNotify(&callback)?;
        tell_volume(window, &scale, volume.GetMasterVolumeLevelScalar()?, volume.GetMute()?.as_bool());
        Ok(Endpoint { meter: device.Activate(CLSCTX_ALL, None)?, volume, callback, scale })
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // SAFETY: registered in `open`.
        unsafe { let _ = self.volume.UnregisterControlChangeNotify(&self.callback); }
    }
}

/// The level of the default device and of each of its channels, for other programs that ask.
pub fn peaks() -> Option<(f32, Vec<f32>)> {
    // SAFETY: COM calls on this thread; the list has as many places as the device has channels.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let meter: IAudioMeterInformation = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        let mut all = vec![0f32; meter.GetMeteringChannelCount().ok()? as usize];
        meter.GetChannelsPeakValues(&mut all).ok()?;
        Some((meter.GetPeakValue().ok()?, all))
    }
}

unsafe fn list_devices(devices: &IMMDeviceEnumerator) -> Result<Vec<Device>> {
    const DESCRIPTION: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
    const INTERFACE: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };
    const FORMAT: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xf19f064d_082c_4e27_bc73_6882a1bb8e4c), pid: 0 };
    let name_of = |device: &IMMDevice| -> Result<String> {
        let raw: PWSTR = device.GetId()?;
        let id = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as _));
        Ok(id)
    };
    let default = [eRender, eCapture].map(|flow| devices.GetDefaultAudioEndpoint(flow, eMultimedia).and_then(|d| name_of(&d)).unwrap_or_default());
    let all = devices.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
    let mut list = Vec::new();
    for i in 0..all.GetCount()? {
        let device: IMMDevice = all.Item(i)?;
        let id = name_of(&device)?;
        let guid = id.split_once("}.").map_or(id.as_str(), |s| s.1).to_string();
        let properties = device.OpenPropertyStore(STGM_READ)?;
        let read = |key: &PROPERTYKEY| properties.GetValue(key).map(|v| v.to_string().trim().to_string()).unwrap_or_default();
        // The format Windows mixes in, a WAVEFORMATEX.
        let rate = properties.GetValue(&FORMAT).ok().and_then(|v| {
            let v = &v.Anonymous.Anonymous;
            let blob = v.Anonymous.blob;
            (v.vt == VT_BLOB && blob.cbSize as usize >= size_of::<WAVEFORMATEX>()).then(|| (blob.pBlobData as *const WAVEFORMATEX).read_unaligned().nSamplesPerSec)
        }).filter(|r| *r > 0).unwrap_or(48000);
        let input = device.cast::<IMMEndpoint>().and_then(|e| e.GetDataFlow()).is_ok_and(|flow| flow == eCapture);
        list.push(Device { default: id == default[input as usize], input, rate, guid, name: format!("{}, {}", read(&DESCRIPTION), read(&INTERFACE)) });
    }
    Ok(list)
}

unsafe fn run(window: isize, commands: &Receiver<Command>, tx: &Sender<Command>, (list, listener): &(Arc<Mutex<Vec<Device>>>, Arc<Mutex<String>>), frame: Duration, demo: bool) -> Result<()> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let watcher: IMMNotificationClient = Watcher { window, commands: tx.clone() }.into();
    devices.RegisterEndpointNotificationCallback(&watcher)?;
    let refresh = || {
        let new = list_devices(&devices).unwrap_or_default();
        let mut old = list.lock().unwrap();
        if *old != new {
            *old = new;
            drop(old);
            win::post(hwnd(window), DEVICES, 1, 0);
        }
    };
    refresh();
    let mut endpoint = Endpoint::open(&devices, window).ok();
    if endpoint.is_none() { win::post(hwnd(window), VOLUME, usize::MAX, 0); }
    let (mut bars, mut watch) = ((0, 0, 0), (true, false, false));
    let (mut bar, mut last, mut shown) = (Bar::default(), Instant::now(), (0, 0, 0));
    let started = Instant::now();
    let (mut clipped, mut heard): (Option<Instant>, Instant) = (None, Instant::now());
    let (mut meters, mut force) = (Meters::default(), Force::default());
    let mut others: [Option<Other>; OTHERS] = [None, None];
    let open_others = |force: &Force, others: &mut [Option<Other>; OTHERS]| {
        *others = [None, None];
        let id = if force.listener { find_listener(&devices) } else { None };
        *listener.lock().unwrap() = id.as_ref().and_then(|id| Some(id.split_once("}.")?.1.to_string())).unwrap_or_default();
        let chosen = list.lock().unwrap().iter().find(|d| d.guid == force.include).map(|d| format!("{{0.0.{}.00000000}}.{}", d.input as u8, d.guid));
        for (i, id) in [id, chosen].into_iter().enumerate() {
            others[i] = id.and_then(|id| Other::open(&devices, &id, window, i).ok());
            if others[i].is_none() && (force.listener || !force.include.is_empty()) { win::post(hwnd(window), OTHER, i, -1); }
        }
    };
    loop {
        // Without anything to watch the thread sleeps until somebody has news.
        let pause = if endpoint.is_none() || !(watch.0 || watch.1 || watch.2 || force.on || !meters.bars.is_empty()) { None }
            else if heard.elapsed() > Duration::from_secs(1) { Some(SILENT) }
            else { Some(frame.saturating_sub(last.elapsed())) };
        let mut command = match pause {
            None => match commands.recv() { Ok(c) => Some(c), Err(_) => break },
            Some(time) => {
                // A plain sleep keeps time to the millisecond, waiting for a message does not.
                thread::sleep(time);
                match commands.recv_timeout(Duration::ZERO) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => None, Err(_) => break }
            }
        };
        let (mut volume, mut quit) = (None, false);
        while let Some(c) = command {
            match c {
                Command::Volume(v) => volume = Some(v),
                Command::Mute(m) => if let Some(e) = &endpoint { let _ = e.volume.SetMute(m, std::ptr::null()); },
                Command::Bars(level, volume, width) => (bars, shown) = ((level, volume, width), (0, 0, 0)),
                Command::Meters(bars, width) => {
                    let new = bars.len() != meters.bars.len();
                    (meters.bars, meters.width) = (bars, width);
                    // A new width moves all bars, also in silence.
                    for (i, b) in meters.bars.iter().enumerate() { if let Some(s) = meters.shown.get_mut(i) { *s = (0, 0); win::post(hwnd(*b), level::LENGTH, 0, 0); } }
                    if new { meters.open(endpoint.as_ref(), window); last = Instant::now(); }
                }
                Command::Force(f) => {
                    let again = (f.listener, &f.include) != (force.listener, &force.include);
                    if f.on && !force.on { last = Instant::now(); }
                    force = f;
                    if again { open_others(&force, &mut others); }
                }
                Command::OtherVolume(i, v) => if let Some(o) = &others[i] { let _ = o.volume.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()); },
                Command::OtherMute(i, m) => if let Some(o) = &others[i] { let _ = o.volume.SetMute(m, std::ptr::null()); },
                Command::Watch { bars, clip, taskbar } => {
                    watch = (bars, clip, taskbar);
                    last = Instant::now();
                }
                Command::DefaultDevice => {
                    // The old callbacks go first.
                    drop(endpoint.take());
                    endpoint = Endpoint::open(&devices, window).ok();
                    if endpoint.is_none() { win::post(hwnd(window), VOLUME, usize::MAX, 0); }
                    refresh();
                    meters.open(endpoint.as_ref(), window);
                    if force.listener || !force.include.is_empty() { open_others(&force, &mut others); }
                }
                Command::Quit => quit = true,
            }
            command = commands.try_recv().ok();
        }
        if quit { break; }
        let Some(e) = &endpoint else { continue };
        // Only the last of many moves of the volume slider counts.
        if let Some(v) = volume { let _ = e.volume.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()); }
        if pause.is_none() { continue; }

        let Ok(peak) = e.meter.GetPeakValue() else {
            endpoint = None;
            continue;
        };
        // The volume is 0 while the sound is off, so this happens once.
        if !demo && force.applies(peak, f32::from_bits(e.scale.load(Relaxed))) && e.volume.SetMute(true, std::ptr::null()).is_ok() {
            e.scale.store(0f32.to_bits(), Relaxed);
            for o in others.iter().flatten() { let _ = o.volume.SetMute(true, std::ptr::null()); }
            win::post(hwnd(window), FORCED, 0, 0);
        }
        let peak = if demo { beat(started.elapsed().as_secs_f32()) } else { peak.clamp(0.0, 1.0) };
        let now = Instant::now();
        let seconds = (now - last).as_secs_f32().min(0.25);
        bar.step(peak, seconds);
        if !meters.bars.is_empty() { meters.step(&e.meter, seconds, demo.then(|| started.elapsed().as_secs_f32()), window); }
        last = now;
        if bar.moving(peak) { heard = now; }
        if watch.0 {
            let length = (bar.level * bars.2 as f32).round() as i32;
            // The second bar is what is left of the level after Windows' volume.
            let left = (bar.level * f32::from_bits(e.scale.load(Relaxed)) * bars.2 as f32).round() as i32;
            for (window, old, new) in [(bars.0, &mut shown.0, length), (bars.1, &mut shown.1, left)] {
                if *old != new {
                    *old = new;
                    win::post(hwnd(window), level::LENGTH, new as usize, 0);
                }
            }
        }
        let percent = (bar.level * 100.0) as i32;
        if watch.2 && (percent - shown.2).abs() >= 2 {
            shown.2 = percent;
            win::post(hwnd(window), TASKBAR, percent as usize, 0);
        }
        if let Some(on) = light(&mut clipped, peak) { win::post(hwnd(window), CLIP, on as usize, 0); }
    }
    let _ = devices.UnregisterEndpointNotificationCallback(&watcher);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loud_sound_is_switched_off() {
        let force = Force { on: true, limit: 60.0, ..Default::default() };
        assert!(force.applies(1.0, 0.7) && !force.applies(1.0, 0.5) && !force.applies(0.8, 0.7));
        // It is off already, or nobody asked for it.
        assert!(!force.applies(1.0, 0.0) && !Force { on: false, ..force }.applies(1.0, 1.0));
        assert!(!Force { on: true, limit: 0.0, ..Default::default() }.applies(0.0, 1.0));
    }

    #[test]
    fn the_light_stays_on_for_a_moment() {
        let mut since = None;
        assert_eq!([0.5, 1.0, 1.0, 0.5].map(|v| light(&mut since, v)), [None, Some(true), None, None]);
        thread::sleep(CLIP_TIME);
        assert_eq!([0.5, 0.5].map(|v| light(&mut since, v)), [Some(false), None]);
    }
}

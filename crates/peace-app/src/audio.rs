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
    core::{implement, Interface, Result, PCWSTR, PWSTR},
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
    DefaultDevice,
    Quit,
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

pub struct Audio {
    commands: Sender<Command>,
    pub devices: Arc<Mutex<Vec<Device>>>,
    thread: Option<JoinHandle<()>>,
}

impl Audio {
    /// `demo` moves the bars without sound, for measurements and pictures.
    /// Without any frames (`fps` is 0) the sound devices are left alone.
    pub fn start(window: HWND, fps: f32, demo: bool) -> Self {
        let (commands, rx) = mpsc::channel();
        let devices = Arc::new(Mutex::new(Vec::new()));
        if fps == 0.0 { return Audio { commands, devices, thread: None }; }
        let (tx, list, window) = (commands.clone(), devices.clone(), window.0 as isize);
        let thread = thread::Builder::new().name("audio".into()).spawn(move || {
            // SAFETY: COM is initialised for this thread and all its objects are gone when `run` returns.
            unsafe {
                let ready = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let _ = run(window, &rx, &tx, &list, Duration::from_secs_f32(1.0 / fps), demo);
                if ready { CoUninitialize(); }
            }
        }).ok();
        Audio { commands, devices, thread }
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
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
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

unsafe fn run(window: isize, commands: &Receiver<Command>, tx: &Sender<Command>, list: &Mutex<Vec<Device>>, frame: Duration, demo: bool) -> Result<()> {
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
    loop {
        // Without anything to watch the thread sleeps until somebody has news.
        let pause = if endpoint.is_none() || !(watch.0 || watch.1 || watch.2) { None }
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
        let peak = if demo { beat(started.elapsed().as_secs_f32()) } else { peak.clamp(0.0, 1.0) };
        let now = Instant::now();
        bar.step(peak, (now - last).as_secs_f32().min(0.25));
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
        if peak > 0.999_999 {
            if clipped.is_none_or(|t| t.elapsed() >= CLIP_TIME) {
                win::post(hwnd(window), CLIP, 1, 0);
                clipped = Some(now);
            }
        } else if clipped.is_some_and(|t| t.elapsed() >= CLIP_TIME) {
            win::post(hwnd(window), CLIP, 0, 0);
            clipped = None;
        }
    }
    let _ = devices.UnregisterEndpointNotificationCallback(&watcher);
    Ok(())
}

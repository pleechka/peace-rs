//! Level and volume of the default playback device, read on its own thread.
use std::{
    sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Result, HSTRING, PWSTR},
    Win32::{
        Media::Audio::{eMultimedia, eRender, Endpoints::{IAudioEndpointVolume, IAudioMeterInformation}, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator},
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED},
    },
};

pub const CHANNELS: usize = 8;

pub enum Command {
    Volume(f32),
    Mute(bool),
}

#[derive(Default)]
pub struct Levels {
    channels: [AtomicU32; CHANNELS],
    count: AtomicU32,
    volume: AtomicU32,
    muted: AtomicBool,
    online: AtomicBool,
    /// Set while the window is not visible: the level is then read rarely.
    pub hidden: AtomicBool,
}

impl Levels {
    pub fn channels(&self) -> Vec<f32> {
        self.channels.iter().take(self.count.load(Relaxed) as usize).map(|c| f32::from_bits(c.load(Relaxed))).collect()
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Relaxed))
    }
    pub fn muted(&self) -> bool {
        self.muted.load(Relaxed)
    }
    pub fn online(&self) -> bool {
        self.online.load(Relaxed)
    }
}

/// `wake` is called when sound starts or the volume changes, so an idle window can sleep.
pub fn start(wake: impl Fn() + Send + 'static) -> (Arc<Levels>, mpsc::Sender<Command>) {
    let levels = Arc::new(Levels::default());
    let (tx, rx) = mpsc::channel();
    let shared = levels.clone();
    thread::Builder::new().name("audio".into()).spawn(move || run(&shared, &rx, &wake)).expect("audio thread");
    (levels, tx)
}

struct Endpoint {
    id: HSTRING,
    meter: IAudioMeterInformation,
    volume: IAudioEndpointVolume,
}

fn id_of(device: &IMMDevice) -> Result<HSTRING> {
    // SAFETY: GetId returns a string that is ours to free.
    unsafe {
        let raw: PWSTR = device.GetId()?;
        let id = HSTRING::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as _));
        Ok(id)
    }
}

fn default_device(e: &IMMDeviceEnumerator) -> Result<IMMDevice> {
    // SAFETY: plain COM call.
    unsafe { e.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}

fn connect(e: &IMMDeviceEnumerator) -> Result<Endpoint> {
    let device = default_device(e)?;
    // SAFETY: plain COM calls on a live device.
    unsafe { Ok(Endpoint { id: id_of(&device)?, meter: device.Activate(CLSCTX_ALL, None)?, volume: device.Activate(CLSCTX_ALL, None)? }) }
}

fn run(levels: &Levels, commands: &mpsc::Receiver<Command>, wake: &dyn Fn()) {
    // SAFETY: COM is initialised once for this thread, which owns all COM objects below.
    let enumerator: IMMDeviceEnumerator = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            Ok(e) => e,
            Err(_) => return,
        }
    };
    let mut endpoint: Option<Endpoint> = None;
    let mut checked: Option<Instant> = None;
    let mut volume_read: Option<Instant> = None;
    let due = |t: &Option<Instant>, ms: u64| t.is_none_or(|t| t.elapsed() >= Duration::from_millis(ms));
    loop {
        if due(&checked, 1000) {
            checked = Some(Instant::now());
            let current = default_device(&enumerator).and_then(|d| id_of(&d)).ok();
            if endpoint.as_ref().map(|e| &e.id) != current.as_ref() {
                endpoint = connect(&enumerator).ok();
                volume_read = None;
            }
        }
        let mut wanted = None;
        loop {
            match commands.try_recv() {
                Ok(Command::Volume(v)) => wanted = Some(v),
                Ok(Command::Mute(m)) => {
                    // SAFETY: plain COM call; a null context is allowed.
                    if let Some(e) = &endpoint { unsafe { let _ = e.volume.SetMute(m, std::ptr::null()); } }
                    volume_read = None;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        if let (Some(v), Some(e)) = (wanted, &endpoint) {
            // SAFETY: as above.
            unsafe { let _ = e.volume.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()); }
            volume_read = None;
        }
        let read_volume = due(&volume_read, 50);
        let state = || (levels.channels().iter().any(|c| *c > 0.0), levels.volume.load(Relaxed), levels.muted(), levels.online());
        let before = state();
        let ok = endpoint.as_ref().is_some_and(|e| read(e, levels, read_volume).is_ok());
        if read_volume { volume_read = Some(Instant::now()); }
        if !ok {
            endpoint = None;
            for c in &levels.channels { c.store(0, Relaxed); }
        }
        levels.online.store(ok, Relaxed);
        if state() != before { wake(); }
        thread::sleep(Duration::from_millis(if !ok { 200 } else if levels.hidden.load(Relaxed) { 100 } else { 8 }));
    }
}

fn read(e: &Endpoint, levels: &Levels, volume: bool) -> Result<()> {
    let mut peaks = [0f32; CHANNELS];
    // SAFETY: the slice passed to GetChannelsPeakValues has the length it is told.
    unsafe {
        let count = (e.meter.GetMeteringChannelCount()? as usize).min(CHANNELS);
        e.meter.GetChannelsPeakValues(&mut peaks[..count])?;
        levels.count.store(count as u32, Relaxed);
        for (shared, v) in levels.channels.iter().zip(peaks) { shared.store(v.to_bits(), Relaxed); }
        if volume {
            levels.volume.store(e.volume.GetMasterVolumeLevelScalar()?.to_bits(), Relaxed);
            levels.muted.store(e.volume.GetMute()?.as_bool(), Relaxed);
        }
    }
    Ok(())
}

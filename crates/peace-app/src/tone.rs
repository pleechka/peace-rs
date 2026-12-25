//! Plays the noise and the tones of the hearing test.
use std::{f64::consts::TAU, sync::{mpsc, Arc, Mutex}, thread::{self, JoinHandle}, time::Duration};
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Media::{Audio::*, KernelStreaming::WAVE_FORMAT_EXTENSIBLE, Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT},
        System::{Com::*, Threading::*},
    },
};

const RATE: u32 = 48000;
/// Volumes change within about this time, as a jump would be heard as a click.
const GLIDE: f64 = 0.005;
/// The tremolo goes down and up again in this time.
const TREMOLO: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wanted {
    /// Volumes in dB, none for silence.
    pub noise: Option<f64>,
    pub tone: Option<f64>,
    pub freq: f64,
    /// Both, left or right.
    pub ear: usize,
    pub tremolo: bool,
}

impl Default for Wanted {
    fn default() -> Self { Wanted { noise: None, tone: None, freq: 1000.0, ear: 0, tremolo: false } }
}

fn factor(db: Option<f64>) -> f64 { db.map_or(0.0, |v| 10f64.powf(v.min(0.0) / 20.0)) }

/// Makes the samples.
struct Mixer { seed: u32, phase: f64, swing: f64, /** Noise left and right, tone left and right. */ now: [f64; 4] }

impl Mixer {
    fn new() -> Mixer { Mixer { seed: 0x9E37_79B9, phase: 0.0, swing: 0.0, now: [0.0; 4] } }

    /// Fills pairs of left and right.
    fn fill(&mut self, w: &Wanted, out: &mut [f32]) {
        let rate = RATE as f64;
        let (left, right) = ((w.ear != 2) as u8 as f64, (w.ear != 1) as u8 as f64);
        let (noise, step, glide) = (factor(w.noise), w.freq / rate, 1.0 / (GLIDE * rate));
        for pair in out.as_chunks_mut::<2>().0 {
            // In the original the tone gets a fifth louder in dB. Here it gets softer, so it is never above the chosen volume.
            let tone = match w.tone {
                Some(v) if w.tremolo => {
                    self.swing = (self.swing + 1.0 / (TREMOLO * rate)).fract();
                    factor(Some(v * (1.0 + 0.2 * (1.0 - (2.0 * self.swing - 1.0).abs()))))
                }
                v => factor(v),
            };
            for (now, target) in self.now.iter_mut().zip([noise * left, noise * right, tone * left, tone * right]) { *now += (target - *now) * glide; }
            self.phase = (self.phase + step).fract();
            // Xorshift, good enough for white noise.
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let (white, sine) = (self.seed as f64 / 2_147_483_648.0 - 1.0, (TAU * self.phase).sin());
            *pair = [(self.now[0] * white + self.now[2] * sine) as f32, (self.now[1] * white + self.now[3] * sine) as f32];
        }
    }
}

/// What is wanted now, or nothing when the player shall end.
type Order = Mutex<Option<Wanted>>;

pub struct Player { wanted: Arc<Order>, thread: Option<JoinHandle<()>> }

impl Player {
    /// The number of the error if the sound device cannot be used.
    pub fn start() -> std::result::Result<Player, i32> {
        let wanted = Arc::new(Order::new(Some(Wanted::default())));
        let (told, answer) = mpsc::channel();
        let shared = wanted.clone();
        let thread = thread::Builder::new().name("tone".into()).spawn(move || {
            // SAFETY: COM is initialised for this thread and all its objects are gone when `play` returns.
            unsafe {
                let ready = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let mut first = Some(told);
                let mut mixer = Mixer::new();
                loop {
                    let result = play(&shared, &mut mixer, &mut first);
                    if let Some(told) = first.take() {
                        let _ = told.send(result.as_ref().err().map(|e| e.code().0));
                        break;
                    }
                    if result.is_ok() { break; }
                    // The device is gone; Windows needs a moment to name another one.
                    thread::sleep(Duration::from_millis(500));
                    if read(&shared).is_none() { break; }
                }
                if ready { CoUninitialize(); }
            }
        }).map_err(|_| -1)?;
        match answer.recv_timeout(Duration::from_secs(5)) {
            Ok(None) => Ok(Player { wanted, thread: Some(thread) }),
            Ok(Some(e)) => Err(e),
            Err(_) => Err(-1),
        }
    }

    pub fn want(&self, w: Wanted) { *self.wanted.lock().unwrap_or_else(|e| e.into_inner()) = Some(w); }
}

fn read(order: &Order) -> Option<Wanted> { *order.lock().unwrap_or_else(|e| e.into_inner()) }

impl Drop for Player {
    fn drop(&mut self) {
        *self.wanted.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

struct Signal(HANDLE);
impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: an own handle.
        unsafe { let _ = CloseHandle(self.0); }
    }
}

/// Plays until the end is wanted (Ok) or the device fails. `told` hears about the successful start.
unsafe fn play(wanted: &Order, mixer: &mut Mixer, told: &mut Option<mpsc::Sender<Option<i32>>>) -> Result<()> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    let format = WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX { wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 22 },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: 3,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    };
    // 40 ms are enough for a quiet processor and too short to notice a delay at the slider.
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 400_000, 0, &format as *const _ as _, None)?;
    let signal = Signal(CreateEventW(None, false, false, None)?);
    client.SetEventHandle(signal.0)?;
    let render: IAudioRenderClient = client.GetService()?;
    let size = client.GetBufferSize()?;
    client.Start()?;
    if let Some(told) = told.take() { let _ = told.send(None); }
    loop {
        WaitForSingleObject(signal.0, 1000);
        let w = read(wanted);
        let free = size - client.GetCurrentPadding()?;
        if free > 0 {
            let data = render.GetBuffer(free)?;
            mixer.fill(&w.unwrap_or_default(), std::slice::from_raw_parts_mut(data as *mut f32, free as usize * 2));
            render.ReleaseBuffer(free, 0)?;
        }
        if w.is_none() {
            // The end has faded out in this buffer.
            thread::sleep(Duration::from_millis(40));
            let _ = client.Stop();
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second after the volumes have settled, left and right.
    fn second(w: Wanted) -> [Vec<f64>; 2] {
        let mut m = Mixer::new();
        m.fill(&w, &mut [0.0; 9600]);
        let mut out = vec![0f32; 2 * RATE as usize];
        m.fill(&w, &mut out);
        [0, 1].map(|side| out.iter().skip(side).step_by(2).map(|v| *v as f64).collect())
    }
    fn peak(v: &[f64]) -> f64 { 20.0 * v.iter().fold(1e-12f64, |a, b| a.max(b.abs())).log10() }

    #[test]
    fn a_tone_has_its_frequency_and_volume() {
        for (freq, volume) in [(440.0, -20.0), (15000.0, -50.0)] {
            let [left, right] = second(Wanted { tone: Some(volume), freq, ..Default::default() });
            assert_eq!(left, right);
            assert!((peak(&left) - volume).abs() < 0.1, "{}", peak(&left));
            let up = left.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count() as f64;
            assert!((up - freq).abs() <= 1.0, "{up}");
        }
    }

    #[test]
    fn noise_is_as_loud_as_wanted_and_even() {
        let [left, _] = second(Wanted { noise: Some(-30.0), ..Default::default() });
        assert!((peak(&left) + 30.0).abs() < 0.1);
        // Evenly spread values have a power of a third of their peak, and an average of zero.
        let n = left.len() as f64;
        let (mean, power) = (left.iter().sum::<f64>() / n, left.iter().map(|v| v * v).sum::<f64>() / n);
        assert!(mean.abs() < 0.001 && (power / 1e-3 - 1.0 / 3.0).abs() < 0.01, "{mean} {power}");
    }

    #[test]
    fn only_the_chosen_ear_hears_something() {
        for (ear, loud, silent) in [(1, 0, 1), (2, 1, 0)] {
            let both = second(Wanted { tone: Some(-10.0), noise: Some(-10.0), ear, ..Default::default() });
            assert!(peak(&both[loud]) > -11.0 && peak(&both[silent]) < -200.0);
        }
    }

    #[test]
    fn tremolo_stays_below_the_volume() {
        let [left, _] = second(Wanted { tone: Some(-50.0), tremolo: true, ..Default::default() });
        let peaks: Vec<f64> = left.chunks(480).map(peak).collect();
        let (low, high) = peaks.iter().fold((0f64, -200f64), |(l, h), p| (l.min(*p), h.max(*p)));
        assert!((-50.6..=-49.9).contains(&high) && (-60.1..-59.0).contains(&low), "{low} {high}");
    }

    #[test]
    fn changes_do_not_click() {
        let mut m = Mixer::new();
        let mut out = [0f32; 960];
        m.fill(&Wanted { tone: Some(0.0), freq: 100.0, ..Default::default() }, &mut out);
        let mut last = 0.0;
        for w in [Wanted { tone: Some(0.0), freq: 100.0, ..Default::default() }, Wanted { freq: 100.0, ..Default::default() }] {
            last = if w.tone.is_some() { out[958] } else { last };
            m.fill(&w, &mut out);
            for v in out.iter().step_by(2) { assert!((v - last).abs() < 0.03); last = *v; }
        }
    }

    /// Opens the real sound device but plays nothing. Computers without sound cannot run it.
    #[test]
    #[ignore]
    fn the_device_takes_the_stream() {
        let start = std::time::Instant::now();
        let player = Player::start().unwrap();
        player.want(Wanted::default());
        thread::sleep(Duration::from_millis(500));
        assert!(player.thread.as_ref().is_some_and(|t| !t.is_finished()));
        drop(player);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}

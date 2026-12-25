//! The short sounds that tell something was switched.
use std::{sync::atomic::{AtomicU32, Ordering::SeqCst}, thread, time::Duration};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::Media::Audio::*,
};

macro_rules! sounds { ($($name:literal)*) => { [$(include_bytes!(concat!("../assets/sounds/", $name, ".wav")) as &[u8]),*] }; }
const SOUNDS: [&[u8]; 12] = sounds!["steeldrumhigh" "steeldrummedium" "steeldrumlow" "twotones" "twotonesecho" "metalpop" "metalbeat" "chainlock" "woodsnap" "shortcymbal" "synthflute" "synthbass"];
/// Wakes up devices that swallow the beginning.
const SILENCE: &[u8] = include_bytes!("../assets/sounds/silence.wav");


/// Counts the sounds, odd while one is playing.
static PLAYING: AtomicU32 = AtomicU32::new(0);

/// Number of an own sound, or -1 for a file. Half a second is enough for everything.
pub fn play(number: i32, file: &str, volume: f64, wait_for_last: bool, silence: bool) {
    if wait_for_last && PLAYING.load(SeqCst) & 1 == 1 { return; }
    let own = usize::try_from(number).ok().and_then(|i| SOUNDS.get(i)).copied();
    if own.is_none() && !std::path::Path::new(file).is_file() { return; }
    let file = HSTRING::from(file);
    let turn = PLAYING.load(SeqCst) | 1;
    let turn = turn.wrapping_add(2);
    PLAYING.store(turn, SeqCst);
    let level = (volume.clamp(0.0, 100.0) / 100.0 * 65535.0) as u32;
    let _ = thread::Builder::new().name("sound".into()).spawn(move || {
        // SAFETY: the own sounds are part of the program, the name of a file outlives the thread's waiting.
        unsafe {
            waveOutSetVolume(None, level << 16 | level);
            if silence { let _ = PlaySoundW(PCWSTR(SILENCE.as_ptr() as _), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT); }
            let _ = match own {
                Some(data) => PlaySoundW(PCWSTR(data.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT),
                None => PlaySoundW(&file, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT),
            };
            thread::sleep(Duration::from_millis(500));
            // A newer sound goes on.
            if PLAYING.compare_exchange(turn, turn + 1, SeqCst, SeqCst).is_ok() { let _ = PlaySoundW(None, None, SND_FLAGS(0)); }
        }
    });
}

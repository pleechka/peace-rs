//! What the buttons of the main window do to a configuration.
use crate::model::{Band, Config, Filter, Speaker, MAX_BANDS, MIN_BANDS};

/// The four frequency sets: frequencies and the quality of each band.
pub const FREQUENCY_SETS: [&[(f64, f64)]; 4] = [
    &[(10.0, 1.41), (21.0, 1.41), (42.0, 1.41), (83.0, 1.41), (166.0, 1.41), (333.0, 1.41), (577.0, 1.64), (1000.0, 1.41), (2000.0, 1.41), (4000.0, 1.41), (8000.0, 1.41), (16000.0, 1.41), (20000.0, 2.99)],
    &[(16.0, 1.41), (32.0, 1.41), (63.0, 1.41), (125.0, 1.41), (250.0, 1.41), (500.0, 1.41), (1000.0, 1.41), (2000.0, 1.41), (4000.0, 1.41), (8000.0, 1.41), (16000.0, 1.41)],
    &[(20.0, 1.41), (39.0, 1.41), (78.0, 1.41), (156.0, 1.41), (313.0, 1.41), (625.0, 1.41), (1250.0, 1.41), (2500.0, 1.41), (5000.0, 1.41), (10000.0, 1.41), (20000.0, 1.41)],
    &[(20.0, 4.32), (25.0, 4.32), (32.0, 4.32), (40.0, 4.32), (50.0, 4.32), (63.0, 4.32), (80.0, 4.32), (100.0, 4.32), (125.0, 4.32), (160.0, 4.32), (200.0, 4.32), (250.0, 4.32), (315.0, 4.32), (400.0, 4.32), (500.0, 4.32), (630.0, 4.32), (800.0, 4.32), (1000.0, 4.32), (1250.0, 4.32), (1600.0, 4.32), (2000.0, 4.32), (2500.0, 4.32), (3150.0, 4.32), (4000.0, 4.32), (5000.0, 4.32), (6300.0, 4.32), (8000.0, 4.32), (10000.0, 4.32), (12500.0, 4.32), (16000.0, 4.32), (20000.0, 4.32)],
];

/// Rounds to a number of decimals, halves away from zero.
pub fn round(v: f64, decimals: i32) -> f64 {
    let p = 10f64.powi(decimals);
    (v * p).round() / p
}

/// The nearest multiple of `step`, without the noise of binary fractions.
pub fn snap(v: f64, step: f64) -> f64 {
    round((v / step).round() * step, 6)
}

/// A quality the filter accepts: even orders for the cascaded filters, otherwise above zero.
pub fn quality(filter: Filter, q: f64) -> f64 {
    let least = match filter {
        Filter::ButterworthLow | Filter::ButterworthHigh => 2.0,
        Filter::LinkwitzLow | Filter::LinkwitzHigh => 4.0,
        // Loading a configuration stops at the same limit.
        _ => return if q <= 0.0 { 0.01 } else { q.min(100_000.0) },
    };
    (q.clamp(least, 100.0) / 2.0).ceil() * 2.0
}

impl Band {
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.disabled = false;
        if filter.is_cascade() { self.q = quality(filter, self.q); }
    }
}

/// `shown` is the number of sliders in the window; the others are left alone.
impl Speaker {
    pub fn flatten(&mut self, shown: usize) {
        for b in &mut self.bands[..shown] { b.gain = 0.0; }
    }

    pub fn add_gain(&mut self, shown: usize, db: f64, limit: f64) {
        for b in &mut self.bands[..shown] { b.gain = round(b.gain + db, 2).clamp(-limit, limit); }
    }

    pub fn scale_gain(&mut self, shown: usize, ratio: f64, limit: f64) {
        for b in &mut self.bands[..shown] { b.gain = round(b.gain * ratio, 2).clamp(-limit, limit); }
    }

    /// Moves the gains one slider; the slider at the open end keeps its gain.
    pub fn shift_gain(&mut self, shown: usize, left: bool) {
        if left {
            for i in 0..shown - 1 { self.bands[i].gain = self.bands[i + 1].gain; }
        } else {
            for i in (1..shown).rev() { self.bands[i].gain = self.bands[i - 1].gain; }
        }
    }

    /// `set` counts from 0. Sliders beyond the set go out of use.
    pub fn set_frequencies(&mut self, shown: usize, set: usize) {
        for (i, b) in self.bands[..shown].iter_mut().enumerate() {
            match FREQUENCY_SETS[set].get(i) {
                Some(&(freq, q)) => (b.freq, b.q) = (freq, q),
                None => (b.freq, b.gain, b.q) = (0.0, 0.0, 0.0),
            }
        }
    }

    /// Whether the list marks the speaker with a star. A disabled filter ends the search, as in Peace.
    pub fn equalized(&self, shown: usize) -> bool {
        if self.preamp != 0.0 || self.delay > 0.0 { return true; }
        for b in &self.bands[..shown] {
            if b.disabled { return false; }
            if b.gain != 0.0 || matches!(b.filter as u8, 1..=3 | 6..=7 | 10..=13) { return true; }
        }
        false
    }

    /// Takes over everything but the name and the targets.
    pub fn paste(&mut self, from: &Speaker) {
        *self = Speaker { targets: std::mem::take(&mut self.targets), name: std::mem::take(&mut self.name), ..from.clone() };
    }
}

impl Config {
    /// Adds a slider at 1 kHz for every speaker; returns the new number of sliders.
    pub fn add_band(&mut self, shown: usize) -> usize {
        if shown >= MAX_BANDS { return shown; }
        for s in &mut self.speakers { s.bands[shown].freq = 1000.0; }
        shown + 1
    }

    pub fn remove_band(&mut self, shown: usize, default_quality: f64) -> usize {
        if shown <= MIN_BANDS { return shown; }
        for s in &mut self.speakers {
            s.bands[shown - 1] = Band { freq: 0.0, gain: 0.0, q: default_quality, filter: Filter::Peak, disabled: false };
        }
        shown - 1
    }

    /// Swaps two sliders for every speaker, with their names and colours.
    pub fn swap_bands(&mut self, a: usize, b: usize) {
        for s in &mut self.speakers { s.bands.swap(a, b); }
        for (key, _) in &mut self.slider_props {
            let Some((number, property)) = key.strip_prefix("Slider").and_then(|k| k.split_once(' ')) else { continue };
            let new = match number.parse::<usize>() {
                Ok(n) if n == a + 1 => b + 1,
                Ok(n) if n == b + 1 => a + 1,
                _ => continue,
            };
            *key = format!("Slider{new} {property}");
        }
    }

    /// Adds a speaker with the given targets after `current`, with flat gains on the same frequencies.
    pub fn insert_speaker(&mut self, current: usize, name: String, targets: String) -> usize {
        let mut s = self.speakers[current].clone();
        for b in &mut s.bands { (b.gain, b.filter, b.disabled) = (0.0, Filter::Peak, false); }
        self.speakers.insert(current + 1, Speaker { name, targets, preamp: 0.0, delay: 0.0, delay_in_samples: false, graphic_eq: false, off: false, bands: s.bands });
        current + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::{self, Limits};

    fn config() -> Config {
        preset::read("[Frequencies]\nFrequency1=100\nFrequency2=200\nFrequency3=300\n[Gains]\nGain1=1\nGain2=-2\nGain3=3.5\n[Qualities]\nQuality1=1\nQuality2=1\nQuality3=1\n", &Limits::default())
    }
    fn gains(c: &Config) -> Vec<f64> {
        c.speakers[0].bands[..7].iter().map(|b| b.gain).collect()
    }

    #[test]
    fn shape_buttons() {
        let mut c = config();
        c.speakers[0].add_gain(7, 0.5, 3.0);
        assert_eq!(gains(&c), [1.5, -1.5, 3.0, 0.5, 0.5, 0.5, 0.5]);
        c.speakers[0].scale_gain(7, 1.25, 30.0);
        assert_eq!(gains(&c), [1.88, -1.88, 3.75, 0.63, 0.63, 0.63, 0.63]);
        c.speakers[0].shift_gain(7, true);
        assert_eq!(gains(&c), [-1.88, 3.75, 0.63, 0.63, 0.63, 0.63, 0.63]);
        c.speakers[0].shift_gain(7, false);
        assert_eq!(gains(&c), [-1.88, -1.88, 3.75, 0.63, 0.63, 0.63, 0.63]);
        c.speakers[0].flatten(7);
        assert_eq!(gains(&c), [0.0; 7]);
    }

    #[test]
    fn bands_come_and_go() {
        let mut c = config();
        assert_eq!(c.add_band(7), 8);
        assert_eq!(c.speakers[0].bands[7].freq, 1000.0);
        assert_eq!(c.remove_band(8, 1.41), 7);
        assert_eq!(c.speakers[0].bands[7].freq, 0.0);
        assert_eq!(c.remove_band(MIN_BANDS, 1.41), MIN_BANDS);
        assert_eq!(c.add_band(MAX_BANDS), MAX_BANDS);
        c.slider_props = vec![("Slider1 0".into(), "bass".into()), ("Slider2 3".into(), "7".into())];
        c.swap_bands(0, 1);
        assert_eq!((c.speakers[0].bands[0].freq, c.speakers[0].bands[1].freq), (200.0, 100.0));
        assert_eq!(c.slider_props, [("Slider2 0".into(), "bass".to_string()), ("Slider1 3".into(), "7".to_string())]);
    }

    #[test]
    fn sets_turn_unused_sliders_off() {
        let mut c = config();
        c.speakers[0].set_frequencies(13, 1);
        let b = &c.speakers[0].bands;
        assert_eq!((b[0].freq, b[10].freq, b[10].q, b[11].freq, b[12].q), (16.0, 16000.0, 1.41, 0.0, 0.0));
        for set in FREQUENCY_SETS { assert!(set.windows(2).all(|w| w[0].0 < w[1].0)); }
    }

    #[test]
    fn stars_and_speakers() {
        let mut c = config();
        assert!(c.speakers[0].equalized(7));
        assert_eq!(c.insert_speaker(0, "Left".into(), "L".into()), 1);
        assert!(!c.speakers[1].equalized(7));
        assert_eq!(c.speakers[1].bands[2].freq, 300.0);
        let all = c.speakers[0].clone();
        c.speakers[1].paste(&all);
        assert_eq!((c.speakers[1].name.as_str(), c.speakers[1].bands[2].gain), ("Left", 3.5));
    }

    #[test]
    fn numbers() {
        assert_eq!(snap(3.3000000000000043, 0.1), 3.3);
        assert_eq!(snap(-12.34, 0.1), -12.3);
        assert_eq!(quality(Filter::Peak, -1.0), 0.01);
        assert_eq!(quality(Filter::ButterworthLow, 3.0), 4.0);
        assert_eq!(quality(Filter::LinkwitzHigh, 0.7), 4.0);
    }
}

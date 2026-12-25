//! The headphones and hearing test: how loud a tone has to be to be heard, and the equalization that makes up for the differences.
use crate::{edit::round, import::Part, ini::Ini, model::{Band, Filter}, num};

/// Human hearing, ISO 226 of 2003, as Peace draws it: frequency and loudness.
/// The first is the hearing threshold corrected for headphones, then come 100, 80, 60, 40, 20 and 0 phon.
#[rustfmt::skip]
pub const CONTOURS: [&[(f64, f64)]; 7] = [
    &[(10.0, 58.5), (100.0, 36.5), (200.0, 29.5), (300.0, 26.5), (400.0, 24.5), (500.0, 22.5), (600.0, 21.3), (700.0, 20.5), (800.0, 20.0), (900.0, 20.2), (1000.0, 20.5), (1250.0, 22.5), (1400.0, 22.5), (1600.0, 20.5), (1900.0, 17.5), (2000.0, 16.5), (2100.0, 15.5), (3000.0, 12.5), (4000.0, 13.5), (5000.0, 16.5), (6000.0, 19.0), (7000.0, 21.5), (8000.0, 23.5), (9000.0, 25.5), (10000.0, 27.0), (11000.0, 27.5), (13000.0, 27.0), (15000.0, 26.5), (20000.0, 25.5)],
    &[(10.0, 60.0), (20.0, 48.0), (30.0, 42.0), (40.0, 38.0), (50.0, 35.6), (60.0, 34.0), (70.0, 32.5), (80.0, 31.0), (90.0, 30.2), (100.0, 29.4), (200.0, 26.0), (300.0, 24.5), (400.0, 23.5), (500.0, 22.8), (600.0, 22.1), (700.0, 21.5), (800.0, 20.7), (900.0, 20.5), (1000.0, 20.5), (1250.0, 21.4), (1400.0, 22.1), (1600.0, 21.4), (1900.0, 18.7), (2000.0, 18.3), (2100.0, 18.0), (3000.0, 16.8), (4000.0, 18.0), (5000.0, 22.5), (6000.0, 26.5), (6850.0, 29.0), (7500.0, 32.0), (8200.0, 34.0), (9100.0, 35.0), (9200.0, 35.2), (11200.0, 34.5), (15000.0, 33.0), (16000.0, 32.5), (17000.0, 33.0), (18000.0, 35.0), (20000.0, 50.0)],
    &[(10.0, 64.0), (20.0, 55.0), (30.0, 51.0), (40.0, 48.0), (50.0, 45.5), (60.0, 43.5), (70.0, 42.0), (80.0, 40.5), (90.0, 39.0), (100.0, 38.0), (200.0, 30.0), (300.0, 26.0), (400.0, 24.5), (500.0, 23.0), (600.0, 22.5), (700.0, 21.5), (800.0, 20.7), (900.0, 20.5), (1000.0, 20.5), (1250.0, 21.7), (1400.0, 22.5), (1600.0, 21.7), (1900.0, 18.7), (2000.0, 18.3), (2100.0, 18.0), (3000.0, 16.8), (4000.0, 18.0), (5000.0, 22.5), (6000.0, 26.5), (6900.0, 29.0), (7600.0, 32.0), (8300.0, 34.0), (9200.0, 35.0), (9400.0, 35.2), (11500.0, 34.5), (15000.0, 33.0), (16000.0, 32.5), (17000.0, 33.0), (18000.0, 35.0), (20000.0, 50.0)],
    &[(10.0, 80.0), (20.0, 68.0), (30.0, 61.0), (40.0, 56.5), (50.0, 53.0), (60.0, 50.0), (70.0, 47.0), (80.0, 45.0), (90.0, 43.0), (100.0, 41.0), (200.0, 31.0), (300.0, 26.7), (400.0, 24.7), (500.0, 23.5), (600.0, 22.5), (700.0, 21.5), (800.0, 20.7), (900.0, 20.5), (1000.0, 20.5), (1250.0, 22.0), (1400.0, 23.0), (1600.0, 22.0), (1900.0, 18.0), (2000.0, 17.5), (2100.0, 17.0), (3000.0, 16.0), (4000.0, 18.0), (5000.0, 22.0), (6000.0, 25.0), (6900.0, 28.0), (7800.0, 32.0), (8400.0, 34.0), (9600.0, 35.0), (10200.0, 35.2), (12000.0, 34.5), (15000.0, 33.0), (16000.0, 32.5), (17000.0, 33.0), (18000.0, 35.0), (20000.0, 50.0)],
    &[(10.0, 100.0), (20.0, 80.0), (30.0, 69.0), (40.0, 62.0), (50.0, 56.5), (60.0, 52.5), (70.0, 49.0), (80.0, 47.0), (90.0, 45.0), (100.0, 43.0), (200.0, 32.0), (300.0, 27.0), (400.0, 25.0), (500.0, 23.5), (600.0, 22.5), (700.0, 21.5), (800.0, 20.7), (900.0, 20.5), (1000.0, 20.5), (1250.0, 22.0), (1400.0, 23.0), (1600.0, 22.0), (1900.0, 18.0), (2000.0, 17.5), (2100.0, 17.0), (3000.0, 15.5), (4000.0, 17.0), (5000.0, 20.0), (6000.0, 24.0), (6900.0, 28.0), (7800.0, 32.0), (8700.0, 34.0), (9800.0, 35.0), (10600.0, 35.2), (12500.0, 34.5), (15000.0, 33.0), (16000.0, 32.5), (17000.0, 33.0), (18000.0, 35.0), (20000.0, 50.0)],
    &[(10.0, 110.0), (20.0, 90.0), (30.0, 78.0), (40.0, 70.0), (50.0, 63.5), (60.0, 58.5), (70.0, 54.5), (80.0, 51.0), (90.0, 48.5), (100.0, 46.0), (200.0, 34.0), (300.0, 27.5), (400.0, 25.0), (500.0, 23.5), (600.0, 22.5), (700.0, 21.5), (800.0, 20.7), (900.0, 20.5), (1000.0, 20.5), (1250.0, 21.5), (1400.0, 22.5), (1600.0, 21.0), (1900.0, 18.0), (2000.0, 17.5), (2100.0, 17.0), (3000.0, 14.5), (4000.0, 15.0), (5000.0, 18.0), (6000.0, 23.0), (7000.0, 28.0), (8000.0, 32.0), (9000.0, 34.0), (10000.0, 35.0), (11000.0, 35.2), (13000.0, 34.5), (15000.0, 33.0), (16000.0, 32.5), (17000.0, 33.0), (18000.0, 35.0), (20000.0, 50.0)],
    &[(10.0, 113.5), (20.0, 91.5), (30.0, 78.5), (40.0, 68.5), (50.0, 60.5), (60.0, 55.5), (70.0, 51.5), (80.0, 48.5), (90.0, 45.5), (100.0, 43.5), (200.0, 31.5), (300.0, 26.5), (400.0, 24.5), (500.0, 22.5), (600.0, 21.3), (700.0, 20.5), (800.0, 20.0), (900.0, 20.2), (1000.0, 20.5), (1250.0, 22.5), (1400.0, 22.5), (1600.0, 20.5), (1900.0, 17.5), (2000.0, 16.5), (2100.0, 15.5), (3000.0, 12.5), (4000.0, 13.5), (5000.0, 17.5), (6000.0, 22.5), (7000.0, 26.5), (8000.0, 29.5), (9000.0, 31.5), (10000.0, 32.5), (11000.0, 33.0), (13000.0, 32.5), (15000.0, 31.5), (16000.0, 31.0), (17000.0, 30.5), (18000.0, 32.5), (20000.0, 48.5)],
];
/// A result says which contour was used; this one if it does not.
pub const USUAL_CONTOUR: usize = 3;
/// Volumes go from here to 0 dB.
pub const LOWEST: f64 = -100.0;

/// The ears in the order of Peace's list, as sections in a file.
const EARS: [&str; 3] = ["Both", "Left", "Right"];

/// The volume at which a tone is just not heard any more.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level { pub volume: f64, pub tested: bool }

#[derive(Debug, Clone, PartialEq)]
pub struct Tone { pub freq: f64, /** Both, left and right. */ pub ears: [Level; 3] }

#[derive(Debug, Clone, PartialEq)]
pub struct Test { pub tones: Vec<Tone>, pub noise: f64, pub current: usize, pub contour: usize }

/// How a result becomes an equalization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage { /** Only these frequencies. */ pub span: (f64, f64), /** 0 to 6. */ pub strength: usize, /** Peak filters instead of a curve. */ pub peaks: bool, /** 0 to 4. */ pub quality: usize }

/// The value of a curve, which goes on level at both ends.
fn at(points: &[(f64, f64)], freq: f64) -> f64 {
    let i = points.partition_point(|p| p.0 < freq);
    match (i.checked_sub(1).map(|i| points[i]), points.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (freq - a.0) / (b.0 - a.0),
        (Some(p), None) => p.1,
        (None, Some(p)) => p.1,
        (None, None) => 0.0,
    }
}

impl Test {
    pub fn new(freqs: impl IntoIterator<Item = f64>, volume: f64) -> Test {
        let mut freqs: Vec<f64> = freqs.into_iter().filter(|f| *f > 0.0).collect();
        freqs.sort_by(f64::total_cmp);
        freqs.dedup();
        let level = Level { volume, tested: false };
        Test { current: freqs.len() / 2, tones: freqs.into_iter().map(|freq| Tone { freq, ears: [level; 3] }).collect(), noise: volume, contour: USUAL_CONTOUR }
    }

    /// None if there is no test in the text.
    pub fn read(text: &str) -> Option<Test> {
        let ini = Ini::parse(text);
        let noise = ini.number("General", "Noise Volume", -30.0).clamp(LOWEST, 0.0);
        let tones: Vec<Tone> = (0..).map_while(|n| {
            let freq = ini.number("Frequencies", &format!("Frequency {n}"), -1.0);
            let level = |ear| Level { volume: ini.number(ear, &format!("Volume {n}"), noise).clamp(LOWEST, 0.0), tested: ini.number(ear, &format!("Tested {n}"), 0.0) == 1.0 };
            (freq > 0.0).then(|| Tone { freq, ears: EARS.map(level) })
        }).collect();
        if tones.is_empty() { return None; }
        let number = |key, default: usize, count: usize| (ini.number("General", key, default as f64).max(0.0) as usize).min(count - 1);
        Some(Test { current: number("Current Frequency", tones.len() / 2, tones.len()), contour: number("Selected Contour", USUAL_CONTOUR, CONTOURS.len()), noise, tones })
    }

    pub fn text(&self) -> String {
        let mut ini = Ini::default();
        ini.set("General", "Selected Contour", &self.contour.to_string());
        ini.set("General", "Noise Volume", &num::text(self.noise));
        ini.set("General", "Current Frequency", &self.current.to_string());
        for (n, t) in self.tones.iter().enumerate() {
            ini.set("Frequencies", &format!("Frequency {n}"), &num::text(t.freq));
            for (ear, level) in EARS.iter().zip(t.ears) {
                ini.set(ear, &format!("Volume {n}"), &num::text(level.volume));
                ini.set(ear, &format!("Tested {n}"), if level.tested { "1" } else { "0" });
            }
        }
        ini.text()
    }

    /// All tones as loud as the noise.
    pub fn level_with_noise(&mut self) {
        for l in self.tones.iter_mut().flat_map(|t| &mut t.ears) { l.volume = self.noise; }
    }
    pub fn forget(&mut self) {
        for l in self.tones.iter_mut().flat_map(|t| &mut t.ears) { *l = Level { volume: self.noise, tested: false }; }
    }
    /// How many tones were tested with an ear.
    pub fn tested(&self, ear: usize) -> usize { self.tones.iter().filter(|t| t.ears[ear].tested).count() }

    /// The tested frequencies and their volumes.
    pub fn curve(&self, ear: usize) -> Vec<(f64, f64)> { self.tones.iter().filter(|t| t.ears[ear].tested).map(|t| (t.freq, t.ears[ear].volume)).collect() }

    /// What is missing to the contour at the tested frequencies: around the average, or above the lowest.
    pub fn difference(&self, ear: usize, span: (f64, f64), above_lowest: bool) -> Vec<(f64, f64)> {
        let contour = CONTOURS[self.contour.min(CONTOURS.len() - 1)];
        let end = contour.last().map_or(0.0, |p| p.0);
        let mut points = self.curve(ear);
        points.retain(|p| p.0 <= end);
        for p in &mut points { p.1 -= at(contour, p.0); }
        let base = if above_lowest {
            points.iter().map(|p| p.1).fold(f64::MAX, f64::min)
        } else {
            let (count, sum) = points.iter().filter(|p| (span.0..=span.1).contains(&p.0)).fold((0, 0.0), |(n, sum), p| (n + 1, sum + p.1));
            sum / f64::from(count.max(1))
        };
        for p in &mut points { p.1 -= base; }
        points
    }

    /// The width of a filter follows from the distance to its neighbours.
    fn quality(&self, i: usize, usage: &Usage) -> f64 {
        let ratio = |i: usize| self.tones[i].freq / self.tones[i + 1].freq;
        let last = self.tones.len() - 1;
        let ratio = if last == 0 { 0.5 } else if i == 0 { ratio(0) } else if i == last { ratio(last - 1) } else { (ratio(i - 1) + ratio(i)) / 2.0 };
        round(2f64.powf(ratio) / 2f64.sqrt().powf(usage.quality as f64 - 2.0), 3)
    }

    fn part(&self, targets: &str, ear: Option<usize>, usage: &Usage) -> Part {
        // Peace found this factor by listening.
        const GAIN: f64 = 0.65;
        let points = ear.map(|e| self.difference(e, usage.span, false)).unwrap_or_default();
        let bands = self.tones.iter().enumerate().map(|(i, t)| {
            let inside = (usage.span.0..=usage.span.1).contains(&t.freq);
            let gain = if inside { round(at(&points, t.freq) * 1.25f64.powf(usage.strength as f64 - 3.0) * GAIN, 1) } else { 0.0 };
            Band { freq: t.freq.round(), gain, q: self.quality(i, usage), filter: Filter::Peak, disabled: false }
        }).collect();
        Part { targets: targets.into(), preamp: 0.0, graphic: ear.is_some() && !usage.peaks, bands }
    }

    /// The equalization for all channels, or for all, the left and the right one.
    pub fn parts(&self, both: bool, usage: &Usage) -> Vec<Part> {
        if both { return vec![self.part("all", Some(0), usage)]; }
        vec![self.part("all", None, usage), self.part("L", Some(1), usage), self.part("R", Some(2), usage)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Usage = Usage { span: (200.0, 12000.0), strength: 3, peaks: false, quality: 0 };

    #[test]
    fn frequencies_are_sorted_and_single() {
        let t = Test::new([1000.0, 0.0, 500.0, 1000.0, 2000.0], -50.0);
        assert_eq!(t.tones.iter().map(|t| t.freq).collect::<Vec<_>>(), [500.0, 1000.0, 2000.0]);
        assert_eq!((t.current, t.noise, t.tested(0)), (1, -50.0, 0));
        assert_eq!(Test::new([], -50.0).parts(true, &ALL)[0].bands.len(), 0);
    }

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let mut t = Test::new([500.0, 1000.0, 2000.5], -42.5);
        (t.contour, t.current) = (6, 2);
        t.tones[1].ears[2] = Level { volume: -61.5, tested: true };
        assert_eq!(Test::read(&t.text()), Some(t));
        assert_eq!(Test::read("[General]\r\nNoise Volume=-20"), None);
        // What is missing or too large does no harm.
        let t = Test::read("[General]\r\nCurrent Frequency=99\r\nSelected Contour=9\r\n[Frequencies]\r\nFrequency 0=100\r\n[Left]\r\nVolume 0=50\r\nTested 0=1").unwrap();
        assert_eq!((t.current, t.contour, t.noise), (0, 6, -30.0));
        assert_eq!(t.tones[0].ears, [Level { volume: -30.0, tested: false }, Level { volume: 0.0, tested: true }, Level { volume: -30.0, tested: false }]);
    }

    #[test]
    fn hearing_like_the_contour_needs_no_equalization() {
        let mut t = Test::new([100.0, 250.0, 1000.0, 3500.0, 8000.0], -50.0);
        for tone in &mut t.tones { tone.ears[0] = Level { volume: at(CONTOURS[USUAL_CONTOUR], tone.freq) - 90.0, tested: true }; }
        assert!(t.difference(0, ALL.span, false).iter().all(|p| p.1.abs() < 1e-9));
        assert!(t.parts(true, &ALL)[0].bands.iter().all(|b| b.gain == 0.0));
    }

    #[test]
    fn a_weak_frequency_is_raised() {
        let mut t = Test::new([1000.0, 2000.0, 3000.0, 4000.0, 15000.0], -50.0);
        let contour = |f| at(CONTOURS[USUAL_CONTOUR], f);
        for (i, more) in [(0, 0.0), (1, 10.0), (3, 2.0)] { t.tones[i].ears[0] = Level { volume: contour(t.tones[i].freq) - 80.0 + more, tested: true }; }
        // The average is 4; what was not tested lies between its neighbours or continues the last one.
        assert_eq!(t.difference(0, ALL.span, false).iter().map(|p| round(p.1, 6)).collect::<Vec<_>>(), [-4.0, 6.0, -2.0]);
        assert_eq!(t.difference(0, ALL.span, true).iter().map(|p| round(p.1, 6)).collect::<Vec<_>>(), [0.0, 10.0, 2.0]);
        let p = &t.parts(true, &ALL)[0];
        assert_eq!(p.bands.iter().map(|b| b.gain).collect::<Vec<_>>(), [-2.6, 3.9, 1.3, -1.3, 0.0]);
        assert!(p.graphic && p.targets == "all");
        assert_eq!(p.bands[0].q, round(2f64.powf(0.5) * 2.0, 3));
        // Twice as strong is about three steps, and the middle quality is not widened.
        let p = &t.parts(true, &Usage { strength: 6, peaks: true, quality: 2, ..ALL })[0];
        assert_eq!((p.bands[1].gain, p.bands[0].q, p.graphic), (7.6, 1.414, false));
    }

    #[test]
    fn each_ear_gets_its_own() {
        let mut t = Test::new([1000.0, 2000.0], -50.0);
        t.tones[0].ears[1] = Level { volume: -40.0, tested: true };
        let parts = t.parts(false, &ALL);
        assert_eq!(parts.iter().map(|p| (p.targets.as_str(), p.graphic)).collect::<Vec<_>>(), [("all", false), ("L", true), ("R", true)]);
        // One tone alone has nothing to be compared with.
        assert!(parts.iter().flat_map(|p| &p.bands).all(|b| b.gain == 0.0));
        t.forget();
        assert_eq!(t.tones[0].ears[1], Level { volume: -50.0, tested: false });
    }
}

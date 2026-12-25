//! Equalizations of headphones from the AutoEq project and OPRA, in the short form Peace keeps them.
//!
//! Each line starts with a letter: M who measured, W for which target, D the headphones. The lines
//! after that hold up to three equalizations, such as `A-6M105G5.5Q0.7P180G-3.3Q0.57`.
use crate::{import::{condense, Part}, model::{Band, Filter, MAX_BANDS}, num};
use std::{fmt::Write, ops::Range};

/// Files in the archive, the website and the folder with the headphones there.
pub const SOURCES: [(&str, &str, &str); 4] = [
    ("AutoEQCompressedHarman5.txt", "https://github.com/jaakkopasanen/AutoEq", "tree/master/results"),
    ("AutoEQCompressedIEF5.txt", "https://github.com/iwalton3/AutoEq", "tree/master/results_ief"),
    ("AutoEQCompressedIEFBass5.txt", "https://github.com/iwalton3/AutoEq", "tree/master/results_ief_with_bass"),
    ("OPRAEQCompressed5.txt", "https://github.com/opra-project/OPRA", "tree/main/database/vendors"),
];
/// The only one with other folders, and without other kinds of equalizations.
pub const OPRA: usize = 3;

const FIXED: [f64; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const FIXED_Q: f64 = 1.41;
const GRAPHIC: [u16; 127] = [
    20, 21, 22, 23, 24, 26, 27, 29, 30, 32, 34, 36, 38, 40, 43, 45, 48, 50, 53, 56, 59, 63, 66, 70, 74, 78, 83, 87, 92, 97, 103, 109, 115, 121, 128, 136,
    143, 151, 160, 169, 178, 188, 199, 210, 222, 235, 248, 262, 277, 292, 309, 326, 345, 364, 385, 406, 429, 453, 479, 506, 534, 565, 596, 630, 665,
    703, 743, 784, 829, 875, 924, 977, 1032, 1090, 1151, 1216, 1284, 1357, 1433, 1514, 1599, 1689, 1784, 1885, 1991, 2103, 2221, 2347, 2479,
    2618, 2766, 2921, 3086, 3260, 3443, 3637, 3842, 4058, 4287, 4528, 4783, 5052, 5337, 5637, 5955, 6290, 6644, 7018, 7414, 7831, 8272, 8738,
    9230, 9749, 10298, 10878, 11490, 12137, 12821, 13543, 14305, 15110, 15961, 16860, 17809, 18812, 19871,
];

struct Device { name: Range<usize>, measurer: Range<usize>, method: Range<usize>, lines: Range<usize> }

pub struct Database { text: String, pub version: String, devices: Vec<Device> }

enum Equalization { Filters(Vec<Band>), Points(Vec<(f64, f64)>) }

impl Database {
    pub fn read(text: String) -> Option<Database> {
        let version = version(&text)?.to_string();
        let (mut name, mut measurer, mut method, mut devices) = (0..0, 0..0, 0..0, Vec::<Device>::new());
        let (mut at, mut open) = (0, false);
        for line in text.split_inclusive('\n') {
            let own = at..at + line.trim_end().len();
            at += line.len();
            let rest = own.start + 1..own.end;
            match line.as_bytes()[0] {
                b'D' => (name, open) = (rest, false),
                b'W' => (method, open) = (rest, false),
                b'M' => (measurer, open) = (rest, false),
                b'A' | b'G' | b'R' | b'O' if open => if let Some(d) = devices.last_mut() { d.lines.end = own.end; },
                b'A' | b'G' | b'R' => {
                    devices.push(Device { name: name.clone(), measurer: measurer.clone(), method: method.clone(), lines: own });
                    open = true;
                }
                // Several equalizations for the same headphones have an empty line between them.
                _ => open = false,
            }
        }
        Some(Database { text, version, devices })
    }

    pub fn count(&self) -> usize { self.devices.len() }
    fn part(&self, i: usize, part: impl Fn(&Device) -> &Range<usize>) -> &str { self.devices.get(i).map_or("", |d| &self.text[part(d).clone()]) }
    pub fn name(&self, i: usize) -> &str { self.part(i, |d| &d.name) }
    pub fn measurer(&self, i: usize) -> &str { self.part(i, |d| &d.measurer) }
    pub fn method(&self, i: usize) -> &str { self.part(i, |d| &d.method) }

    /// The next headphones with this text in their name, from `from` on, or backwards. Starts again at the other end.
    pub fn find(&self, text: &str, from: usize, back: bool, start_only: bool) -> Option<usize> {
        let (n, text) = (self.count(), text.trim().to_lowercase());
        if text.is_empty() { return None; }
        (0..n).map(|i| if back { (from + n - i) % n } else { (from + i) % n }).find(|i| {
            let name = self.name(*i).to_lowercase();
            if start_only { name.starts_with(&text) } else { name.contains(&text) }
        })
    }

    /// The page about these headphones.
    pub fn page(&self, i: usize, source: usize) -> String {
        let (_, site, folder) = SOURCES[source];
        let own = if source == OPRA { self.part(i, |d| &d.lines).lines().find_map(|l| l.strip_prefix('O')).unwrap_or("").replace('\\', "/") } else { format!("{}/{}/{}", self.measurer(i), self.method(i), self.name(i)) };
        let safe: String = own.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        format!("{site}/{folder}/{safe}")
    }

    /// `kind` is 0 for filters anywhere, 1 for ten fixed frequencies and 2 for a graphic equalizer.
    fn equalization(&self, i: usize, kind: usize) -> Option<(f64, Equalization)> {
        // A few headphones do not have all three, so the letters tell which one a line is.
        let line = self.part(i, |d| &d.lines).lines().find(|l| !l.starts_with('O') && !l.is_empty() && kind == if l.contains('F') { 1 } else if l.contains('R') || l.starts_with('G') { 2 } else { 0 })?;
        let mut parts = Vec::new();
        for (at, c) in line.char_indices().filter(|(_, c)| c.is_ascii_uppercase()) {
            let rest = &line[at + 1..];
            parts.push((c, &rest[..rest.find(|c: char| c.is_ascii_uppercase()).unwrap_or(rest.len())]));
        }
        let (mut preamp, mut filters, mut points, mut fixed) = (0.0, Vec::new(), Vec::new(), 0);
        let mut next = parts.into_iter().peekable();
        while let Some((c, value)) = next.next() {
            let v = num::parse(value);
            match c {
                'A' => preamp = v,
                'F' => {
                    filters.push(Band { freq: *FIXED.get(fixed)?, gain: v, q: FIXED_Q, filter: Filter::Peak, disabled: false });
                    fixed += 1;
                }
                'R' => points.push((*GRAPHIC.get(points.len())? as f64, v)),
                'G' => points.push((v, num::parse(value.split_once(' ').map_or("", |s| s.1)))),
                'P' | 'L' | 'H' | 'M' | 'I' => {
                    let gain = next.next_if(|p| p.0 == 'G').map_or(0.0, |p| num::parse(p.1));
                    let q = next.next_if(|p| p.0 == 'Q').map(|p| num::parse(p.1));
                    let filter = match (c, q) {
                        ('P', _) => Filter::Peak, ('M', _) => Filter::LowShelfCenterQ, ('I', _) => Filter::HighShelfCenterQ,
                        ('L', None) => Filter::LowShelf, ('L', _) => Filter::LowShelfQ, (_, None) => Filter::HighShelf, _ => Filter::HighShelfQ,
                    };
                    filters.push(Band { freq: v, gain, q: q.unwrap_or(FIXED_Q), filter, disabled: false });
                }
                _ => return None,
            }
        }
        match (filters.is_empty(), points.is_empty()) { (false, _) => Some((preamp, Equalization::Filters(filters))), (_, false) => Some((preamp, Equalization::Points(points))), _ => None }
    }

    /// As commands for Equalizer APO; empty if there is no such equalization.
    pub fn commands(&self, i: usize, kind: usize) -> String {
        let Some((preamp, e)) = self.equalization(i, kind) else { return String::new() };
        let mut out = format!("Preamp: {} dB\r\n", num::text(preamp));
        match e {
            Equalization::Filters(all) => for (i, b) in all.iter().enumerate() {
                let _ = write!(out, "Filter {}: ON {} Fc {} Hz Gain {:.1} dB", i + 1, b.filter.spec().0, num::text(b.freq), b.gain);
                if b.filter.spec().2 { let _ = write!(out, " Q {:.2}", b.q); }
                out += "\r\n";
            },
            Equalization::Points(all) => {
                let points: Vec<String> = all.iter().map(|(f, g)| format!("{} {g:.1}", num::text(*f))).collect();
                let _ = write!(out, "GraphicEQ: {}\r\n", points.join("; "));
            }
        }
        out
    }

    /// For the sliders. A graphic equalizer has more points than there are: either they are
    /// condensed, or it takes several speakers with a part of them each.
    pub fn parts(&self, i: usize, kind: usize, reduce: bool) -> Vec<Part> {
        /// Points for each of the speakers.
        const EACH: usize = 26;
        let Some((preamp, e)) = self.equalization(i, kind) else { return Vec::new() };
        let part = |graphic: bool, bands: Vec<Band>| Part { targets: "all".into(), preamp, graphic, bands };
        match e {
            Equalization::Filters(mut all) => {
                all.sort_by(|a, b| a.freq.total_cmp(&b.freq));
                all.truncate(MAX_BANDS);
                vec![part(false, all)]
            }
            Equalization::Points(all) if reduce || all.len() <= MAX_BANDS => vec![part(true, condense(all, 1))],
            Equalization::Points(all) => all.chunks(EACH).map(|c| part(true, c.iter().map(|(freq, gain)| Band { freq: *freq, gain: *gain, q: FIXED_Q, filter: Filter::Peak, disabled: false }).collect())).collect(),
        }
    }
}

/// The first word of the file: its version.
pub fn version(text: &str) -> Option<&str> {
    let word = text.trim_start_matches('\u{FEFF}').split_whitespace().next()?;
    word.starts_with(|c: char| c.is_ascii_digit()).then_some(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "5.1 3\r\nMcrinacle\r\nW711 in-ear\r\nDCustom #1\r\nA-6M105G5.5Q0.7P180G-3.3Q0.57L30G2H9000G-1Q0.8\r\nA-6.7F6.3F2.8F-0.6F-3.4F-1.1F1.9F-3.7F4.4F1.6F-1.6\r\nR-0.3R1\r\nDOther\r\nA-1P50G1Q2\r\nO1more\\products\\x y\\eq\r\n\r\nMoratory1990\r\nDothers\r\nA-2P60G2Q3\r\n";

    #[test]
    fn a_short_database() {
        let d = Database::read(TEXT.into()).unwrap();
        assert_eq!((d.version.as_str(), d.count()), ("5.1", 3));
        assert_eq!((d.name(0), d.measurer(0), d.method(0), d.name(2), d.measurer(2), d.method(2), d.name(9)), ("Custom #1", "crinacle", "711 in-ear", "others", "oratory1990", "711 in-ear", ""));
        assert_eq!(d.commands(0, 0), "Preamp: -6 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\r\nFilter 2: ON PK Fc 180 Hz Gain -3.3 dB Q 0.57\r\nFilter 3: ON LS Fc 30 Hz Gain 2.0 dB\r\nFilter 4: ON HS Fc 9000 Hz Gain -1.0 dB Q 0.80\r\n");
        assert!(d.commands(0, 1).contains("Filter 10: ON PK Fc 16000 Hz Gain -1.6 dB Q 1.41"));
        assert_eq!(d.commands(0, 2), "Preamp: 0 dB\r\nGraphicEQ: 20 -0.3; 21 1.0\r\n");
        assert_eq!((d.commands(1, 1), d.commands(1, 2), d.commands(7, 0)), Default::default());
        // Sorted for the sliders.
        assert_eq!(d.parts(0, 0, true)[0].bands.iter().map(|b| b.freq).collect::<Vec<_>>(), [30.0, 105.0, 180.0, 9000.0]);
        assert_eq!(d.page(0, 0), "https://github.com/jaakkopasanen/AutoEq/tree/master/results/crinacle/711%20in-ear/Custom%20%231");
        assert_eq!(d.page(1, OPRA), "https://github.com/opra-project/OPRA/tree/main/database/vendors/1more/products/x%20y/eq");
        // Searching goes on at the other end.
        assert_eq!((d.find("OTHER", 0, false, true), d.find("other", 2, false, false), d.find("other", 1, true, false), d.find("#1", 1, true, false), d.find("#1", 0, false, true), d.find(" ", 0, false, false)), (Some(1), Some(2), Some(1), Some(0), None, None));
        assert!(Database::read("<html>".into()).is_none() && Database::read(String::new()).is_none());
    }

    #[test]
    fn everything_that_comes_with_peace_can_be_used() {
        let data = include_bytes!("../../peace-app/assets/autoeq/AutoEQCompressed5.7z");
        let archive = crate::sevenz::Archive::open(data).unwrap();
        for (source, (file, ..)) in SOURCES.iter().enumerate() {
            let text = String::from_utf8(archive.read(file).unwrap()).unwrap();
            let promised: usize = text.lines().next().unwrap().split_once(' ').unwrap().1.trim().parse().unwrap();
            let d = Database::read(text).unwrap();
            // Two lines of OPRA have nothing in them.
            assert!(d.count() == promised || source == OPRA && promised - d.count() < 5, "{file}: {} of {promised}", d.count());
            let whole = |i: usize| source == OPRA || !d.commands(i, 0).is_empty();
            assert!((0..d.count()).filter(|i| !whole(*i)).count() <= 3);
            for i in (0..d.count()).filter(|i| whole(*i)) {
                for kind in 0..if source == OPRA { 1 } else { 3 } {
                    let parts = d.parts(i, kind, true);
                    assert!(parts.len() == 1 && (1..=MAX_BANDS).contains(&parts[0].bands.len()) && parts[0].bands.iter().all(|b| b.freq > 0.0 && b.gain.abs() < 100.0 && b.q > 0.0), "{file} {} {kind} {parts:?}", d.name(i));
                }
            }
            if source != OPRA { assert_eq!(d.parts(0, 2, false).iter().map(|p| p.bands.len()).collect::<Vec<_>>(), [26, 26, 26, 26, 23]); }
        }
    }
}

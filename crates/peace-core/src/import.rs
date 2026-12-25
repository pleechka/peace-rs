//! Filters from text files: Equalizer APO, AutoEq and Room EQ Wizard all write
//! lines such as `Filter 1: ON PK Fc 105 Hz Gain 5.1 dB Q 0.70`.
use crate::{model::{Band, Filter, MAX_BANDS}, num};

#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    pub preamp: f64,
    pub bands: Vec<Band>,
}

/// `None` when the text holds no filter.
pub fn filters(text: &str) -> Option<Imported> {
    let mut found = Imported::default();
    for line in text.lines() {
        let line = line.trim().to_ascii_lowercase();
        if let Some(v) = line.strip_prefix("preamp:") {
            found.preamp = number(v.trim());
        } else if let Some((_, rest)) = line.strip_prefix("filter").and_then(|l| l.split_once(':')) {
            if found.bands.len() < MAX_BANDS { found.bands.extend(filter(rest)); }
        }
    }
    (!found.bands.is_empty()).then_some(found)
}

fn number(s: &str) -> f64 {
    num::parse(&s.replace(',', "."))
}

fn filter(line: &str) -> Option<Band> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let after = |key: &str| words.iter().position(|w| *w == key).and_then(|i| words.get(i + 1)).map(|w| number(w));
    if words.first() != Some(&"on") { return None; }
    let freq = after("fc").filter(|f| *f > 0.0)?;
    let slope = words.get(3).is_some_and(|w| *w == "db").then(|| number(words[2]));
    let q = after("q").or_else(|| words.windows(2).position(|w| w == ["bw", "oct"]).and_then(|i| words.get(i + 2)).map(|w| {
        let octaves = 2f64.powf(number(w));
        octaves.sqrt() / (octaves - 1.0)
    }));
    let (filter, default_q) = match *words.get(1)? {
        "pk" | "modal" | "peq" => (Filter::Peak, 1.41),
        "lp" | "lpq" => (Filter::LowPass, 0.707),
        "hp" | "hpq" => (Filter::HighPass, 0.707),
        "bp" => (Filter::BandPass, 0.707),
        "ls" => (if q.is_some() { Filter::LowShelfQ } else { Filter::LowShelf }, 1.41),
        "hs" => (if q.is_some() { Filter::HighShelfQ } else { Filter::HighShelf }, 1.41),
        "lsc" if slope.is_some() => (Filter::LowShelfSlope, 1.41),
        "hsc" if slope.is_some() => (Filter::HighShelfSlope, 1.41),
        "lsc" => (Filter::LowShelfCenterQ, 0.707),
        "hsc" => (Filter::HighShelfCenterQ, 0.707),
        "no" => (Filter::Notch, 30.0),
        "ap" => (Filter::AllPass, 0.707),
        _ => return None,
    };
    let gain = if filter.spec().1 { after("gain").unwrap_or(0.0) } else { 0.0 };
    Some(Band { freq, gain, q: slope.or(q).filter(|q| *q > 0.0).unwrap_or(default_q), filter, disabled: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoeq_file() {
        let i = filters("Preamp: -6.2 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain 5.1 dB Q 0.70\r\nFilter 2: ON PK Fc 2,5 Hz Gain -3,25 dB Q 1.42\r\nFilter 3: OFF PK Fc 10 Hz Gain 1 dB Q 1\r\n").unwrap();
        assert_eq!(i.preamp, -6.2);
        assert_eq!(i.bands, [
            Band { freq: 105.0, gain: 5.1, q: 0.7, filter: Filter::LowShelfCenterQ, disabled: false },
            Band { freq: 2.5, gain: -3.25, q: 1.42, filter: Filter::Peak, disabled: false },
        ]);
    }

    #[test]
    fn other_filters() {
        let i = filters("Filter: ON HP Fc 30 Hz\nFilter: ON LSC 12 dB Fc 80 Hz Gain 4 dB\nFilter: ON PK Fc 1000 Hz Gain 2 dB BW Oct 1").unwrap();
        assert_eq!((i.bands[0].filter, i.bands[0].q), (Filter::HighPass, 0.707));
        assert_eq!((i.bands[1].filter, i.bands[1].q), (Filter::LowShelfSlope, 12.0));
        assert!((i.bands[2].q - std::f64::consts::SQRT_2).abs() < 0.001);
    }

    #[test]
    fn nonsense_is_refused() {
        for text in ["", "hello", "Filter 1: ON None", "Filter 1: ON PK", "Filter 1: ON PK Fc -5 Hz", "[General]\nPreAmp=5", "Filter 1: ON XX Fc 5 Hz"] { assert_eq!(filters(text), None, "{text}"); }
    }
}

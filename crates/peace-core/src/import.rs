//! Equalizations from text files: Equalizer APO, AutoEq and Room EQ Wizard all write
//! lines such as `Filter 1: ON PK Fc 105 Hz Gain 5.1 dB Q 0.70`; Audacity writes points of a curve.
use crate::{edit::round, model::{Band, Filter, MAX_BANDS}, num};

/// What a file holds, in the order of Peace's texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind { Curve, AudacityGraphic, Graphic, /** With commas instead of decimal points. */ RewComma, Rew, Commands }

/// The equalization of one speaker.
#[derive(Debug, Clone, PartialEq)]
pub struct Part { pub targets: String, pub preamp: f64, pub graphic: bool, pub bands: Vec<Band> }

/// The rest of a line that starts like this, in any case.
fn after<'a>(line: &'a str, start: &str) -> Option<&'a str> {
    let line = line.trim();
    line.get(..start.len()).filter(|s| s.eq_ignore_ascii_case(start)).map(|_| line[start.len()..].trim())
}

/// How many lines start like this.
pub fn count(text: &str, start: &str) -> usize { text.lines().filter(|l| after(l, start).is_some()).count() }
/// The plugins in a file, as commands.
pub fn plugins(text: &str) -> Vec<&str> { text.lines().map(str::trim).filter(|l| after(l, "vstplugin:").is_some()).collect() }

/// The kind of a file, and the version of Room EQ Wizard. The first line that says something counts.
pub fn kind(text: &str) -> Option<(Kind, String)> {
    text.lines().find_map(|line| {
        let plain = |k| Some((k, String::new()));
        if after(line, "filtercurve:").is_some() { return plain(Kind::Curve); }
        if let Some(rest) = after(line, "graphiceq:") { return plain(if rest.starts_with(['f', 'F']) { Kind::AudacityGraphic } else { Kind::Graphic }); }
        if let Some(rest) = after(line, "room").and_then(|r| after(r, "eq")) {
            let version = rest.trim_start_matches(['v', 'V']).split_whitespace().next().unwrap_or("");
            return Some(if version.contains(',') { (Kind::RewComma, version.replacen(',', ".", 1)) } else { (Kind::Rew, version.into()) });
        }
        if after(line, "filter").is_some_and(|r| !r.to_ascii_lowercase().contains("settings")) { plain(Kind::Commands) } else { None }
    })
}

/// The equalizations in a text: one, or one for every `Channel:`. None if there is nothing to import.
pub fn parts(text: &str) -> Vec<Part> {
    let part = |targets: &str| Part { targets: targets.into(), preamp: 0.0, graphic: false, bands: Vec::new() };
    let Some((kind, _)) = kind(text) else { return Vec::new() };
    if matches!(kind, Kind::Curve | Kind::AudacityGraphic) {
        let line = text.lines().find_map(|l| after(l, "filtercurve:").or(after(l, "graphiceq:"))).unwrap_or("");
        let points = curve(line);
        return if points.is_empty() { Vec::new() } else { vec![Part { graphic: true, bands: condense(points, 2), ..part("all") }] };
    }
    let commas = kind == Kind::RewComma;
    let mut all = vec![part("all")];
    let mut first = true;
    for line in text.lines() {
        let last = all.last_mut().expect("never empty");
        if let Some(targets) = after(line, "channel:") {
            if !(std::mem::take(&mut first) && targets.eq_ignore_ascii_case("all")) {
                let targets = if targets.eq_ignore_ascii_case("all") { "all".into() } else { targets.to_uppercase() };
                all.push(part(&targets));
            }
        } else if let Some(v) = after(line, "preamp:") {
            last.preamp = number(v, commas);
        } else if let Some(points) = after(line, "graphiceq:") {
            let points: Vec<(f64, f64)> = points.split(';').filter_map(|p| p.trim().split_once(char::is_whitespace)).map(|(f, g)| (num::parse(f), num::parse(g))).filter(|p| p.0 > 0.0).collect();
            if points.is_empty() { continue; }
            // Sliders are either filters or points.
            if !last.bands.is_empty() { let new = part(&last.targets.clone()); all.push(new); }
            let last = all.last_mut().expect("never empty");
            (last.graphic, last.bands) = (true, condense(points, 2));
        } else if let Some((_, rest)) = after(line, "filter").and_then(|l| l.split_once(':')) {
            let Some(b) = filter(&rest.to_ascii_lowercase(), commas) else { continue };
            if last.graphic { let new = part(&last.targets.clone()); all.push(new); }
            let last = all.last_mut().expect("never empty");
            if last.bands.len() < MAX_BANDS { last.bands.push(b); }
        }
    }
    if all.iter().all(|p| p.bands.is_empty() && p.preamp == 0.0) || all.len() == 1 && all[0].bands.is_empty() { Vec::new() } else { all }
}

/// `f0="20" f1="30" … v0="1.5" v1="2"`
fn curve(line: &str) -> Vec<(f64, f64)> {
    let line = line.to_ascii_lowercase();
    let value = |key: char, i: usize| {
        let key = format!("{key}{i}=");
        let at = line.match_indices(&key).map(|m| m.0).find(|at| *at == 0 || !line.as_bytes()[at - 1].is_ascii_alphanumeric())?;
        Some(num::parse(&line[at + key.len()..].trim_start_matches('"').replace(',', ".")))
    };
    (0..100_000).map_while(|i| Some((value('f', i)?, value('v', i).unwrap_or(0.0)))).filter(|p| p.0 > 0.0).collect()
}

/// Points of a curve for the sliders; the mean of neighbours when there are too many.
pub fn condense(mut points: Vec<(f64, f64)>, decimals: i32) -> Vec<Band> {
    let band = |freq: f64, gain: f64| Band { freq: round(freq, 0).max(1.0), gain: round(gain, decimals), q: 1.41, filter: Filter::Peak, disabled: false };
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if points.len() <= MAX_BANDS { return points.into_iter().map(|p| band(p.0, p.1)).collect(); }
    let last = points.len() - 1;
    let group = last as f64 / MAX_BANDS as f64;
    (0..MAX_BANDS).map(|i| {
        let from = round(i as f64 * group, 0) as usize;
        let part = &points[from..=(round(i as f64 * group + group, 0) as usize).min(last)];
        let mean = |f: fn(&(f64, f64)) -> f64| part.iter().map(f).sum::<f64>() / part.len() as f64;
        band(mean(|p| p.0), mean(|p| p.1))
    }).collect()
}

/// A comma is a decimal point in files with `commas`. In others it stands between thousands,
/// but only if three digits follow: people write by hand as well.
fn number(s: &str, commas: bool) -> f64 {
    let s = s.trim();
    let thousands = !commas && s.split_once(',').is_some_and(|(a, b)| {
        let digits = b.bytes().take_while(u8::is_ascii_digit).count();
        digits == 3 && !matches!(a.trim_start_matches(['-', '+']), "" | "0")
    });
    num::parse(&s.replace(',', if thousands { "" } else { "." }))
}

fn filter(line: &str, commas: bool) -> Option<Band> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |w: &str| number(w, commas);
    let after = |key: &str| words.iter().position(|w| *w == key).and_then(|i| words.get(i + 1)).map(|w| number(w));
    if words.first() != Some(&"on") { return None; }
    let freq = after("fc").filter(|f| *f > 0.0)?;
    let slope = if words.get(3).is_some_and(|w| *w == "db") { Some(number(words[2])) } else { words.get(2).and_then(|w| w.strip_suffix("db")).map(number) };
    let q = after("q").or_else(|| words.windows(2).position(|w| w == ["bw", "oct"]).and_then(|i| words.get(i + 2)).map(|w| {
        let octaves = 2f64.powf(number(w));
        octaves.sqrt() / (octaves - 1.0)
    }));
    let (filter, default_q) = match *words.get(1)? {
        "pk" | "modal" | "peq" => (Filter::Peak, 1.41),
        "lp" | "lpq" => (Filter::LowPass, 0.707),
        "hp" | "hpq" => (Filter::HighPass, 0.707),
        "bp" => (Filter::BandPass, 0.707),
        "ls" | "lsc" if slope.is_some() => (Filter::LowShelfSlope, 1.41),
        "hs" | "hsc" if slope.is_some() => (Filter::HighShelfSlope, 1.41),
        "ls" => (if q.is_some() { Filter::LowShelfQ } else { Filter::LowShelf }, 1.41),
        "hs" => (if q.is_some() { Filter::HighShelfQ } else { Filter::HighShelf }, 1.41),
        "lsc" => (Filter::LowShelfCenterQ, 0.9),
        "hsc" => (Filter::HighShelfCenterQ, 0.9),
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

    fn one(text: &str) -> Part { let mut all = parts(text); assert_eq!(all.len(), 1, "{text}"); all.remove(0) }

    #[test]
    fn autoeq_file() {
        let i = one("Preamp: -6.2 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain 5.1 dB Q 0.70\r\nFilter 2: ON PK Fc 2,5 Hz Gain -3,25 dB Q 1.42\r\nFilter 3: OFF PK Fc 10 Hz Gain 1 dB Q 1\r\n");
        assert_eq!((i.preamp, i.graphic, i.targets.as_str()), (-6.2, false, "all"));
        assert_eq!(i.bands, [
            Band { freq: 105.0, gain: 5.1, q: 0.7, filter: Filter::LowShelfCenterQ, disabled: false },
            Band { freq: 2.5, gain: -3.25, q: 1.42, filter: Filter::Peak, disabled: false },
        ]);
    }

    #[test]
    fn other_filters() {
        let i = one("Filter: ON HP Fc 30 Hz\nFilter: ON LSC 12 dB Fc 80 Hz Gain 4 dB\nFilter: ON PK Fc 1000 Hz Gain 2 dB BW Oct 1\nFilter 4: ON LS 6dB Fc 90 Hz Gain 1 dB");
        assert_eq!((i.bands[0].filter, i.bands[0].q), (Filter::HighPass, 0.707));
        assert_eq!((i.bands[1].filter, i.bands[1].q), (Filter::LowShelfSlope, 12.0));
        assert!((i.bands[2].q - std::f64::consts::SQRT_2).abs() < 0.001);
        assert_eq!((i.bands[3].filter, i.bands[3].q, i.bands[3].gain), (Filter::LowShelfSlope, 6.0, 1.0));
    }

    #[test]
    fn room_eq_wizard() {
        let new = "Filter Settings file\n\nRoom EQ V5.20.13\nDated: today\n\nEqualiser: Generic\nFilter  1: ON  PK       Fc   1,063 Hz  Gain  -5.0 dB  Q  4.00\nFilter  2: ON  None\n";
        assert_eq!(kind(new), Some((Kind::Rew, "5.20.13".into())));
        assert_eq!((one(new).bands.len(), one(new).bands[0].freq, one(new).bands[0].gain), (1, 1063.0, -5.0));
        let old = "Room EQ V5,19\nFilter  1: ON  PK       Fc   63,125 Hz  Gain  -5,5 dB  Q  4,00\n";
        assert_eq!(kind(old), Some((Kind::RewComma, "5.19".into())));
        assert_eq!((one(old).bands[0].freq, one(old).bands[0].gain, one(old).bands[0].q), (63.125, -5.5, 4.0));
    }

    #[test]
    fn curves() {
        let a = "FilterCurve:f0=\"20\" f1=\"100,5\" f10=\"9\" FilterLength=\"8191\" v0=\"-3.257\" v1=\"4\" v10=\"1\"";
        assert_eq!(kind(a).unwrap().0, Kind::Curve);
        assert_eq!(one(a).bands.iter().map(|b| (b.freq, b.gain)).collect::<Vec<_>>(), [(20.0, -3.26), (101.0, 4.0)]);
        assert_eq!(kind("GraphicEQ:f0=\"20\" v0=\"1\"").unwrap().0, Kind::AudacityGraphic);
        let g = one("Preamp: -1 dB\nGraphicEQ: 100 1; 20 -2.5; 1000 0");
        assert_eq!((g.preamp, g.graphic, g.bands.iter().map(|b| (b.freq, b.gain)).collect::<Vec<_>>()), (-1.0, true, vec![(20.0, -2.5), (100.0, 1.0), (1000.0, 0.0)]));
        // Too many points: the means keep the shape.
        let many = condense((1..=127).map(|i| (i as f64 * 10.0, i as f64)).collect(), 1);
        assert_eq!((many.len(), many[0].freq, many[0].gain), (MAX_BANDS, 30.0, 3.0));
        assert!(many.windows(2).all(|w| w[0].freq < w[1].freq && w[0].gain < w[1].gain));
    }

    #[test]
    fn channels() {
        let text = "Channel: all\nPreamp: -3 dB\nFilter 1: ON PK Fc 100 Hz Gain 1 dB Q 1\nChannel: l r\nFilter 1: ON PK Fc 200 Hz Gain 2 dB Q 1\nGraphicEQ: 20 1; 30 2\nChannel: C\nPreamp: 2 dB\n";
        assert_eq!(count(text, "Channel:"), 3);
        assert_eq!(parts(text).iter().map(|p| (p.targets.as_str(), p.preamp, p.graphic, p.bands.len())).collect::<Vec<_>>(), [("all", -3.0, false, 1), ("L R", 0.0, false, 1), ("L R", 0.0, true, 2), ("C", 2.0, false, 0)]);
        assert_eq!(parts("Channel: L\nFilter 1: ON PK Fc 200 Hz Gain 2 dB Q 1").iter().map(|p| p.targets.as_str()).collect::<Vec<_>>(), ["all", "L"]);
        assert_eq!(plugins("  VSTPlugin: Library a.dll \nother\nvstplugin: x"), ["VSTPlugin: Library a.dll", "vstplugin: x"]);
    }

    #[test]
    fn nonsense_is_refused() {
        for text in ["", "hello", "Filter 1: ON None", "Filter 1: ON PK", "Filter 1: ON PK Fc -5 Hz", "[General]\nPreAmp=5", "Filter 1: ON XX Fc 5 Hz", "GraphicEQ:", "FilterCurve: x", "ф", "Preamp: -5 dB"] { assert!(parts(text).is_empty(), "{text}"); }
    }
}

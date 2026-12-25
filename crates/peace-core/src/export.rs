//! Curves for the equalizers of Audacity.
use crate::{dsp, model::Speaker, num};
use std::fmt::Write;

const LOWEST: f64 = 10.0;
const HIGHEST: f64 = 22050.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format { FilterCurve, GraphicEq, Xml }

/// The points of a graphic equalizer, or `count` points along the curve. The
/// pre amplifying is no part of it, as in Peace.
fn points(s: &Speaker, count: usize, rate: f64) -> Vec<(f64, f64)> {
    if s.graphic_eq { return s.bands.iter().filter(|b| !b.disabled && b.freq > 0.0).map(|b| (b.freq, b.gain)).collect(); }
    let (low, range) = (LOWEST.log10(), HIGHEST.log10() - LOWEST.log10());
    let freqs: Vec<f64> = (0..count).map(|i| (10f64.powf(low + i as f64 * range / count as f64) * 10.0).round() / 10.0).collect();
    let gains = dsp::response(s, &freqs, rate);
    freqs.into_iter().zip(gains).map(|(f, g)| (f, ((g - s.preamp) * 1000.0).round() / 1000.0)).collect()
}

/// `name` is the name of the curve; only the old XML files have one.
pub fn audacity(s: &Speaker, format: Format, count: usize, rate: f64, name: &str) -> String {
    let points = points(s, count, rate);
    let mut o = String::new();
    if format == Format::Xml {
        let name = name.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        let _ = write!(o, "<equalizationeffect>\r\n\t<curve name=\"{name}\">\r\n");
        for (f, g) in points { let _ = write!(o, "\t\t<point f=\"{}\" d=\"{}\"/>\r\n", num::text(f), num::text(g)); }
        return o + "\t</curve>\r\n</equalizationeffect>\r\n";
    }
    o += if format == Format::FilterCurve { "FilterCurve:" } else { "GraphicEq:" };
    for (i, (f, _)) in points.iter().enumerate() { let _ = write!(o, "f{i}=\"{}\" ", num::text(*f)); }
    o += "FilterLength=\"8191\" InterpolateLin=\"0\" InterpolationMethod=\"B-spline\" ";
    for (i, (_, g)) in points.iter().enumerate() { let _ = write!(o, "v{i}=\"{}\" ", num::text(*g)); }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::{self, Limits};

    #[test]
    fn curves() {
        let mut s = preset::read("[General]\r\nPreAmp=-6\r\n[Frequencies]\r\nFrequency1=1000\r\n[Gains]\r\nGain1=5\r\n[Qualities]\r\nQuality1=1\r\n", &Limits::default()).speakers.remove(0);
        let text = audacity(&s, Format::FilterCurve, 50, 48000.0, "");
        assert!(text.starts_with("FilterCurve:f0=\"10\" f1=\"11.7\" ") && text.contains(" v49=\""), "{text}");
        // Near 1000 Hz the curve has the gain of the slider, without the pre amplifying.
        let top = points(&s, 200, 48000.0).into_iter().fold(0.0, |m: f64, p| m.max(p.1));
        assert!((top - 5.0).abs() < 0.01, "{top}");
        s.graphic_eq = true;
        let xml = audacity(&s, Format::Xml, 50, 48000.0, "a<b");
        assert!(xml.contains("<curve name=\"a&lt;b\">") && xml.contains("<point f=\"1000\" d=\"5\"/>"), "{xml}");
    }
}

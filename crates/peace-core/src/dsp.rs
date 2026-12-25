//! Frequency response of the filters, for the graph (CalculateCoefficient).
use crate::model::*;
use std::f64::consts::PI;

/// Normalised biquad: b0, b1, b2, a1, a2.
#[derive(Debug, Clone, Copy)]
pub struct Biquad([f64; 5]);

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Biquad([b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]])
    }
    /// Gain in dB, with `phi` = sin²(pi·f/rate).
    fn gain(&self, phi: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.0;
        let num = (b0 + b1 + b2).powi(2) - 4.0 * (b0 * b1 + 4.0 * b0 * b2 + b1 * b2) * phi + 16.0 * b0 * b2 * phi * phi;
        let den = (1.0 + a1 + a2).powi(2) - 4.0 * (a1 + 4.0 * a2 + a1 * a2) * phi + 16.0 * a2 * phi * phi;
        10.0 * (num.max(1e-30) / den.max(1e-30)).log10()
    }
}

fn pass(low: bool, w: f64, q: f64) -> Biquad {
    let (c, alpha) = (w.cos(), w.sin() / (2.0 * q));
    let edge = if low { 1.0 - c } else { 1.0 + c };
    let mid = if low { edge } else { -edge };
    Biquad::new([edge / 2.0, mid, edge / 2.0], [1.0 + alpha, -2.0 * c, 1.0 - alpha])
}

fn shelf(low: bool, w: f64, g: f64, alpha: f64) -> Biquad {
    let (c, beta) = (w.cos(), 2.0 * g.sqrt() * alpha);
    // The high shelf is the low shelf mirrored around the cosine.
    let s = if low { 1.0 } else { -1.0 };
    let (p, m) = (g + 1.0, (g - 1.0) * c * s);
    Biquad::new(
        [g * (p - m + beta), 2.0 * g * s * ((g - 1.0) - p * c * s), g * (p - m - beta)],
        [p + m + beta, -2.0 * s * ((g - 1.0) + p * c * s), p + m - beta],
    )
}

fn slope_alpha(w: f64, g: f64, slope: f64) -> f64 {
    w.sin() / 2.0 * ((g + 1.0 / g) * (1.0 / slope - 1.0) + 2.0).max(0.0).sqrt()
}

/// The sections of one slider at the given sample rate.
pub fn sections(b: &Band, rate: f64) -> Vec<Biquad> {
    use Filter::*;
    if b.freq <= 0.0 || b.q <= 0.0 || b.disabled { return Vec::new(); }
    let w = 2.0 * PI * b.freq / rate;
    let g = 10f64.powf(b.gain / 40.0);
    let (c, alpha) = (w.cos(), w.sin() / (2.0 * b.q));
    let poles = [1.0 + alpha, -2.0 * c, 1.0 - alpha];
    let low = matches!(b.filter, LowShelf | LowShelfSlope | LowShelfCenterQ | LowShelfQ | LowPass | ButterworthLow | LinkwitzLow);
    let slope = || 1.0 / ((1.0 / (b.q * b.q) - 2.0) / (g + 1.0 / g) + 1.0);
    vec![match b.filter {
        Peak => Biquad::new([1.0 + alpha * g, -2.0 * c, 1.0 - alpha * g], [1.0 + alpha / g, -2.0 * c, 1.0 - alpha / g]),
        LowPass | HighPass => pass(low, w, b.q),
        BandPass => Biquad::new([alpha, 0.0, -alpha], poles),
        Notch => Biquad::new([1.0, -2.0 * c, 1.0], poles),
        AllPass => Biquad::new([1.0 - alpha, -2.0 * c, 1.0 + alpha], poles),
        LowShelf | HighShelf => shelf(low, w, g, slope_alpha(w, g, 0.9)),
        LowShelfSlope | HighShelfSlope => shelf(low, w, g, slope_alpha(w, g, b.q / 12.0)),
        LowShelfCenterQ | HighShelfCenterQ => shelf(low, w, g, slope_alpha(w, g, slope())),
        LowShelfQ | HighShelfQ => {
            // Given as a corner frequency: move it to the centre of the slope.
            let shift = 10f64.powf(b.gain.abs() / 80.0 / slope());
            let w = 2.0 * PI * (if low { b.freq * shift } else { b.freq / shift }) / rate;
            shelf(low, w, g, w.sin() / (2.0 * b.q))
        }
        _ => {
            let (cascades, count, first_order, order) = b.filter.cascade(b.q);
            let mut v = Vec::new();
            if first_order { v.push(pass(low, w, 0.5)); }
            for k in 1..=count { v.extend(vec![pass(low, w, butterworth_q(k, order)); cascades]); }
            return v;
        }
    }]
}

/// Total gain in dB of a speaker at each frequency, without effects.
pub fn response(s: &Speaker, freqs: &[f64], rate: f64) -> Vec<f64> {
    gains(&s.bands, freqs, rate).into_iter().map(|g| s.preamp + g).collect()
}

/// What the filters of some sliders add up to at each frequency.
pub fn gains(bands: &[Band], freqs: &[f64], rate: f64) -> Vec<f64> {
    let all: Vec<Biquad> = bands.iter().flat_map(|b| sections(b, rate)).collect();
    freqs.iter().map(|f| {
        let phi = (PI * f / rate).sin().powi(2);
        all.iter().map(|q| q.gain(phi)).sum::<f64>()
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(filter: Filter, freq: f64, gain: f64, q: f64, f: f64) -> f64 {
        let phi = (PI * f / 48000.0).sin().powi(2);
        sections(&Band { freq, gain, q, filter, disabled: false }, 48000.0).iter().map(|b| b.gain(phi)).sum()
    }
    #[track_caller]
    fn near(a: f64, b: f64, tol: f64) { assert!((a - b).abs() < tol, "{a} != {b}"); }
    #[test]
    fn known_responses() {
        near(at(Filter::Peak, 1000.0, 6.0, 1.0, 1000.0), 6.0, 1e-6);
        near(at(Filter::Peak, 1000.0, 6.0, 1.0, 20.0), 0.0, 0.01);
        for f in [Filter::LowShelf, Filter::LowShelfCenterQ, Filter::LowShelfQ] { near(at(f, 1000.0, 6.0, 0.7, 5.0), 6.0, 0.01); near(at(f, 1000.0, 6.0, 0.7, 20000.0), 0.0, 0.1); }
        for f in [Filter::HighShelf, Filter::HighShelfCenterQ, Filter::HighShelfQ] { near(at(f, 1000.0, 6.0, 0.7, 5.0), 0.0, 0.01); near(at(f, 1000.0, 6.0, 0.7, 22000.0), 6.0, 0.1); }
        near(at(Filter::LowShelf, 1000.0, 6.0, 1.0, 1000.0), 3.0, 1e-6);
        near(at(Filter::AllPass, 1000.0, 0.0, 1.0, 700.0), 0.0, 1e-9);
        for order in [2.0, 4.0, 8.0] { near(at(Filter::ButterworthLow, 1000.0, 0.0, order, 1000.0), -3.0103, 0.001); }
        for order in [4.0, 8.0] { near(at(Filter::LinkwitzHigh, 1000.0, 0.0, order, 1000.0), -6.0206, 0.001); }
        assert!(at(Filter::Notch, 1000.0, 0.0, 1.0, 1000.0) < -100.0);
    }
}

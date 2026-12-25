//! Measurements of Room EQ Wizard, exported as text (ImportREWMeasurement).

/// Neighbours that differ more than this are taken for errors of the measurement.
const JUMP: f64 = 20.0;

pub struct Measurement {
    /// Frequency in Hz and level in dB, by frequency.
    points: Vec<(f64, f64)>,
    low: f64,
    high: f64,
}

impl Measurement {
    /// Nothing if the text does not come from Room EQ Wizard.
    pub fn read(text: &str) -> Option<Measurement> {
        let mut version = None;
        let mut all = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if line.contains('*') {
                let line = line.to_lowercase();
                if let Some((_, v)) = line.split_once("rew v") { version = version.or(Some(release(v))); }
                continue;
            }
            // From 5.17 on a comma stands between thousands, before that it depended on the country.
            let commas = version? >= (5, 17);
            let mut parts = line.split(|c: char| c.is_whitespace() || c == ';').filter(|p| !p.is_empty()).map(|p| number(p, commas));
            if let (Some(Some(f)), Some(Some(db))) = (parts.next(), parts.next()) { all.push((f, db)); }
        }
        version?;
        let near = |a: usize, b: usize| (all[a].1 - all[b].1).abs() < JUMP;
        let last = all.len().checked_sub(1).filter(|n| *n > 0)?;
        let points: Vec<(f64, f64)> = (0..=last).filter(|i| if *i < last { near(*i, i + 1) } else { near(last, last - 1) }).map(|i| all[i]).collect();
        let (low, high) = points.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.1), h.max(p.1)));
        (points.len() > 1).then_some(Measurement { points, low, high })
    }

    /// 0 for the lowest measured level and 1 for the highest one, averaged over as many
    /// values as belong to one of `steps` places. Nothing where was not measured.
    pub fn at(&self, frequency: f64, steps: usize) -> Option<f64> {
        let n = self.points.len();
        let i = self.points.partition_point(|p| p.0 < frequency);
        if i == n || i == 0 && self.points[0].0 > frequency { return None; }
        let half = n / steps.max(1) / 2;
        let part = &self.points[i.saturating_sub(half)..(i + half.max(1)).min(n)];
        let mean = part.iter().map(|p| p.1).sum::<f64>() / part.len() as f64;
        Some(if self.high > self.low { (mean - self.low) / (self.high - self.low) } else { 0.0 })
    }
}

fn release(text: &str) -> (u32, u32) {
    let mut parts = text.split(|c: char| !c.is_ascii_digit()).map(|p| p.parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

fn number(text: &str, thousands: bool) -> Option<f64> {
    let decimal = if thousands { '.' } else { text.chars().rev().find(|c| matches!(c, '.' | ',')).unwrap_or('.') };
    let plain: String = text.chars().filter(|c| *c == decimal || !matches!(c, '.' | ',')).map(|c| if c == decimal { '.' } else { c }).collect();
    plain.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    const HEAD: &str = "* Measurement data measured by REW V5.20.13\r\n* Source: Speakers\r\n*\r\n* Freq(Hz) SPL(dB) Phase(degrees)\r\n\r\n";
    #[test]
    fn a_measurement() {
        let m = Measurement::read(&format!("{HEAD}20.0 60.0 -12.5\r\n100.0 70.0 1\r\n1,000.0 80.0 1\r\n2000.0 5.0 1\r\n10,000.0 75.0 1\r\n20,000.0 70.0 1\r\n")).unwrap();
        // The error at 2 kHz is left out, and the value before it.
        assert_eq!(m.points.iter().map(|p| p.0).collect::<Vec<_>>(), [20.0, 100.0, 10000.0, 20000.0]);
        assert_eq!((m.low, m.high), (60.0, 75.0));
        assert_eq!((m.at(20.0, 1000), m.at(10000.0, 1000), m.at(10.0, 1000), m.at(21000.0, 1000)), (Some(0.0), Some(1.0), None, None));
        // Few steps: the mean of what belongs to one.
        assert!(m.at(100.0, 1).is_some_and(|v| v > 0.3 && v < 0.7));
    }
    #[test]
    fn old_and_foreign_files() {
        let old = Measurement::read("* measured by REW V5.0\n20,5 60,5 0\n1.000,0 70,5 0\n").unwrap();
        assert_eq!(old.points, [(20.5, 60.5), (1000.0, 70.5)]);
        for text in ["", "20 60\n30 70\n", HEAD, "* a comment\n20 60\n30 70\n"] { assert!(Measurement::read(text).is_none(), "{text}"); }
    }
}

//! Records frames and visible meter movement, for comparison with Peace.
use std::{path::PathBuf, time::{Duration, Instant}};

pub struct Measure {
    length: Duration,
    file: PathBuf,
    start: Option<Instant>,
    frames: Vec<Instant>,
    /// Moments when the bar became at least one pixel longer or shorter.
    moves: Vec<Instant>,
    pixels: i32,
    edited: Option<Instant>,
    delays: Vec<f64>,
}

impl Measure {
    pub fn new(length: Duration, file: PathBuf) -> Self {
        Measure { length, file, start: None, frames: Vec::new(), moves: Vec::new(), pixels: -1, edited: None, delays: Vec::new() }
    }

    /// On a copy of the settings: asks for an edit every half second and notes
    /// how long the previous one took to reach the disk.
    pub fn edit_due(&mut self, delay: Option<Duration>) -> bool {
        if self.edited.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) { return false; }
        if self.edited.replace(Instant::now()).is_some() {
            self.delays.extend(delay.map(|d| d.as_secs_f64() * 1000.0));
        }
        true
    }

    /// Call once per frame with the bar length in pixels; true when finished.
    pub fn frame(&mut self, pixels: i32) -> bool {
        let now = Instant::now();
        // The first second belongs to starting up.
        let start = *self.start.get_or_insert(now + Duration::from_secs(1));
        if now < start { return false; }
        self.frames.push(now);
        if pixels != self.pixels {
            self.pixels = pixels;
            self.moves.push(now);
        }
        if now - start < self.length { return false; }
        self.delays.sort_by(f64::total_cmp);
        let (middle, worst) = (self.delays.get(self.delays.len() / 2), self.delays.last());
        let text = format!("frames: {}\nmeter moves: {}\nwrites: {}, median {:.1} ms, max {:.1} ms\n", stats(&self.frames, self.length), stats(&self.moves, self.length),
            self.delays.len(), middle.unwrap_or(&0.0), worst.unwrap_or(&0.0));
        let _ = std::fs::write(&self.file, text);
        true
    }
}

fn stats(times: &[Instant], length: Duration) -> String {
    let mut gaps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
    if gaps.is_empty() { return "none".into(); }
    gaps.sort_by(f64::total_cmp);
    let at = |p: f64| gaps[((gaps.len() - 1) as f64 * p) as usize];
    format!("{:.1}/s, gap median {:.1} ms, p95 {:.1} ms, max {:.1} ms", times.len() as f64 / length.as_secs_f64(), at(0.5), at(0.95), at(1.0))
}

//! `--measure`: records when the level bar moved and how long changes took to
//! reach the disk, for comparison with Peace.
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex}, time::{Duration, Instant}};

static ON: AtomicBool = AtomicBool::new(false);
static MOVES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

pub fn start() {
    MOVES.lock().unwrap().clear();
    ON.store(true, Relaxed);
}

/// The bar became at least one pixel longer or shorter.
pub fn moved() {
    if ON.load(Relaxed) { MOVES.lock().unwrap().push(Instant::now()); }
}

pub fn report(length: Duration, delays: &mut [f64]) -> String {
    ON.store(false, Relaxed);
    delays.sort_by(f64::total_cmp);
    let (middle, worst) = (delays.get(delays.len() / 2), delays.last());
    format!("meter moves: {}\nwrites: {}, median {:.1} ms, max {:.1} ms\n", stats(&MOVES.lock().unwrap(), length),
        delays.len(), middle.unwrap_or(&0.0), worst.unwrap_or(&0.0))
}

fn stats(times: &[Instant], length: Duration) -> String {
    let mut gaps: Vec<f64> = times.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
    if gaps.is_empty() { return "none".into(); }
    gaps.sort_by(f64::total_cmp);
    let at = |p: f64| gaps[((gaps.len() - 1) as f64 * p) as usize];
    format!("{:.1}/s, gap median {:.1} ms, p95 {:.1} ms, max {:.1} ms", times.len() as f64 / length.as_secs_f64(), at(0.5), at(0.95), at(1.0))
}

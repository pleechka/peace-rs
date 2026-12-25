//! Window of peace-rs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod audio;
mod measure;
mod meter;
mod store;
mod text;
mod writer;

use eframe::egui;
use std::{path::PathBuf, time::Duration};

/// `--config-dir <folder>` works on a copy of the Equalizer APO folder.
/// `--fps <n>` changes how often the moving level bars are drawn.
/// `--measure <seconds> <file>` writes how smoothly the window ran and exits.
fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let (mut dir, mut measure, mut fps) = (None, None, app::FPS);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--config-dir") => dir = args.next().map(PathBuf::from),
            Some("--fps") => fps = args.next().and_then(|s| s.to_str()?.parse().ok()).filter(|f| *f >= 1.0).unwrap_or(app::FPS),
            Some("--measure") => {
                let seconds = args.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(20);
                measure = args.next().map(|f| measure::Measure::new(Duration::from_secs(seconds), f.into()));
            }
            _ => {}
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1210.0, 720.0]).with_min_inner_size([760.0, 560.0]).with_title(app::TITLE),
        ..Default::default()
    };
    eframe::run_native("peace-rs", options, Box::new(move |cc| Ok(Box::new(app::App::new(&cc.egui_ctx, store::Store::open(dir), fps, measure)))))
}

//! Peace-rs: the main window of Peace for Equalizer APO, rewritten in Rust.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(unsafe_op_in_unsafe_fn)]
mod audio;
mod data;
mod editor;
mod form;
mod graph;
mod hotkey;
mod knob;
mod lang;
mod layout;
mod level;
mod log;
mod measure;
mod meter;
mod net;
mod osd;
mod panel;
mod password;
mod picture;
mod process;
mod shortcut;
mod skin;
mod sound;
mod start;
mod state;
mod store;
#[cfg(test)]
mod tests;
mod tone;
mod win;
mod window;
mod writer;
mod zip;

use std::{path::PathBuf, time::Duration};

/// How often the level is read while sound plays.
const FPS: f32 = 60.0;

/// `--config-dir <folder>` works on a copy of the Equalizer APO folder.
/// `--language <name>` overrides the language set in Peace, e.g. `German`.
/// `--fps <n>` changes how often the level bars may move.
/// `--demo` moves the level bars without sound.
/// `--measure <seconds> <file>` writes how smoothly the window ran and exits.
/// `--setup` or a name with "setup" in it opens the setup, `--setup uninstall` its second page.
/// Everything else is read like Peace does: `"Configuration" "start" "hide"`.
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut options = window::Options { dir: None, fps: FPS, demo: false, measure: None, language: None, preset: None, hidden: false };
    let mut others = Vec::new();
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--config-dir") => options.dir = args.next().map(PathBuf::from),
            Some("--language") => options.language = args.next().and_then(|s| s.into_string().ok()),
            Some("--fps") => options.fps = args.next().and_then(|s| s.to_str()?.parse().ok()).filter(|f| (1.0..=1000.0).contains(f)).unwrap_or(FPS),
            Some("--demo") => options.demo = true,
            Some("--measure") => {
                let seconds = args.next().and_then(|s| s.to_str()?.parse().ok()).unwrap_or(20);
                options.measure = args.next().map(|f| (Duration::from_secs(seconds), f.into()));
            }
            _ => others.push(a.to_string_lossy().into_owned()),
        }
    }
    let program = std::env::current_exe().unwrap_or_default();
    if let Some(page) = window::setup::wanted(&program, &others) { return window::setup::run(options, page); }
    let folder = options.dir.clone();
    if start::Request::new(&others).act(&mut options) && window::run(options) {
        let mut again = std::process::Command::new(program);
        if let Some(f) = folder { again.arg("--config-dir").arg(f); }
        let _ = again.spawn();
    }
}

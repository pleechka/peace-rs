//! The window with equalizations for thousands of headphones.
use super::{notes::{report, News}, *};
use crate::{data, log, net, panel::{Event, Kind, NOTIFY}};
use peace_core::{autoeq::{self, Database, OPRA, SOURCES}, import::Part, ini, sevenz};
use std::{path::Path, sync::{atomic::{AtomicBool, Ordering}, Arc}};

pub mod autoeq_id {
    pub const SOURCE: u16 = 101;
    pub const WEBSITE: u16 = 102;
    pub const SEARCH: u16 = 103;
    pub const INSIDE: u16 = 104;
    pub const NEXT: u16 = 105;
    pub const PREVIOUS: u16 = 106;
    pub const LIST: u16 = 107;
    pub const TYPE: u16 = 108;
    pub const COPY: u16 = 109;
    pub const RESULT: u16 = 110;
    pub const REDUCE: u16 = 111;
    pub const INFO: u16 = 112;
    pub const USE: u16 = 113;
    pub const USAGE: u16 = 114;
    pub const PAGE: u16 = 115;
    pub const HELP: u16 = 116;
    pub const CLOSE: u16 = 117;
}
use autoeq_id::*;

/// The files Peace 1.7.0.12 comes with.
const ARCHIVE: &str = "AutoEQCompressed5.7z";
pub const VERSION: &str = "5.1";
/// Peter Verbeek keeps newer ones here.
const FILES: &str = "https://sourceforge.net/projects/peace-equalizer-apo-extension/files/AutoEQ/AutoEQCompressed";
const SITE: &str = "SourceForge";
/// The parts of a graphic equalizer with all its points.
const RANGES: [&str; 5] = ["1 - 26", "27 - 52", "53 - 78", "79 - 104", "105 - 127"];

/// What was chosen in the window, for the next time it opens.
#[derive(Default)]
pub struct Headphones {
    pub base: Option<Rc<Database>>,
    row: Option<usize>,
    source: usize,
    /// Filters anywhere, at fixed frequencies or a graphic equalizer.
    kind: usize,
    usage: usize,
    /// Keep all points of a graphic equalizer.
    every_point: bool,
    /// Newer files are only looked for once.
    asked: bool,
    stop: Arc<AtomicBool>,
}

/// Peace writes the unpacked files beside its settings; those count if they are newer than the own ones.
fn read_source(dir: &Path, source: usize) -> Option<Database> {
    let name = SOURCES[source].0;
    let newer = |text: &String| autoeq::version(text).is_some_and(|v| net::newer(v, VERSION));
    if let Some(d) = std::fs::read(dir.join(name)).ok().map(|b| ini::decode(&b)).filter(newer).and_then(Database::read).filter(|d| d.count() > 0) { return Some(d); }
    Database::read(String::from_utf8(sevenz::Archive::open(&data::read(ARCHIVE)?)?.read(name)?).ok()?)
}

/// Unpacks newer files beside the settings. Fails with the name of the file that cannot be read.
fn unpack(dir: &Path, data: &[u8]) -> Result<(), &'static str> {
    let archive = sevenz::Archive::open(data).ok_or(SOURCES[0].0)?;
    let mut files = Vec::new();
    for (name, ..) in SOURCES {
        let text = archive.read(name).and_then(|d| String::from_utf8(d).ok()).ok_or(name)?;
        files.push((name, Database::read(text.clone()).filter(|d| d.count() > 0).map(|_| text).ok_or(name)?));
    }
    // Nothing is written before all of them could be read.
    for (name, text) in files { std::fs::write(dir.join(name), text).map_err(|_| name)?; }
    Ok(())
}

impl App {
    pub fn open_autoeq(&mut self) {
        let new = self.panel(Kind::AutoEq).is_none();
        self.build_autoeq();
        if !new { return; }
        self.load_headphones();
        self.look_for_headphones();
    }

    /// The window without its content.
    pub fn build_autoeq(&mut self) {
        self.open_panel(Kind::AutoEq, &self.texts.with(7000, SHORT), (1031, 500), |a, p| {
            const M: i32 = 10;
            const LIST_W: i32 = 711;
            const LIST_Y: i32 = 65;
            const LIST_H: i32 = 350;
            const RIGHT: i32 = LIST_W + 20;
            let t = |n| a.texts.get(n);
            let button = |text: &str| 88.max(p.width(text) + 8);
            let h = &a.headphones;
            p.label(0, M, M - 1, 0, t(7030));
            let x = M + p.width(t(7030));
            p.combo(SOURCE, x, M - 5, LIST_W - x, &[t(7033), t(7034), t(7035), t(7036)], h.source, t(7031));
            p.button(WEBSITE, LIST_W + 10, M - 6, button(t(7222)), t(7222), t(7223));
            let w = button(t(7134));
            p.button(COPY, 1031 - M - w, M - 6, w, t(7134), &a.texts.with(7135, SHORT));
            let mut x = M;
            for (text, id, tip) in [(7040, SEARCH, 7041), (7046, INSIDE, 7047)] {
                p.label(0, x, M + 28, 0, t(text));
                x += p.width(t(text));
                p.edit(id, x, M + 25, 150, "", t(tip));
                x += 160;
            }
            for (id, text) in [(NEXT, 7052), (PREVIOUS, 7056)] {
                p.button(id, x, M + 22, button(t(text)), t(text), t(text + 1));
                x += button(t(text)) + 10;
            }
            p.combo(TYPE, RIGHT, M + 25, 150, &["Parametric EQ", "FixedBand EQ", "Graphic EQ"], h.kind, t(7131));
            p.table(LIST, (M, LIST_Y, LIST_W, LIST_H), &[(t(7106), 260), (t(7109), 195), (t(7112), 234)], t(7100));
            p.lines(RESULT, (RIGHT, LIST_Y, 1031 - M - RIGHT, LIST_H), true, t(7146));
            p.check(REDUCE, RIGHT, LIST_Y + LIST_H + 4, t(7150), t(7151), !h.every_point);
            p.label(INFO, M, LIST_Y + LIST_H + 5, LIST_W, "");
            p.label(0, M, LIST_Y + LIST_H + 25, 0, t(7160));
            let y = 500 - M - 25;
            p.button(USE, M, y, button(t(7180)), t(7180), &a.texts.with(7181, SHORT));
            let ways = [7190, 7191, 7192, 7193, 7194].map(|n| a.texts.with(n, SHORT));
            p.combo(USAGE, M + 10 + button(t(7180)), y + 2, 410, &ways.each_ref().map(String::as_str), h.usage, t(7183));
            let w = button(t(7210));
            p.button(PAGE, LIST_W + 10 - w, y, w, t(7210), t(7211));
            let w = button(t(7246));
            p.button(CLOSE, 1031 - M - w, y, w, t(7246), t(7247));
            p.button(HELP, 1031 - 2 * M - w - button(t(7242)), y, button(t(7242)), t(7242), t(7243));
            // SAFETY: plain window call.
            unsafe { let _ = SetFocus(Some(p.item(SEARCH))); }
        });
    }

    pub(super) fn autoeq_closed(&mut self) {
        // Several megabytes nobody needs any more.
        self.headphones.base = None;
        self.headphones.stop.store(true, Ordering::Relaxed);
    }

    pub(super) fn load_headphones(&mut self) {
        if self.panel(Kind::AutoEq).is_none() { return; }
        let base = read_source(&self.state.store.dir, self.headphones.source).map(Rc::new);
        self.headphones.base = base.clone();
        let count = base.as_ref().map_or(0, |b| b.count());
        self.headphones.row = self.headphones.row.filter(|r| *r < count);
        let row = self.headphones.row;
        let Some(p) = self.panel(Kind::AutoEq) else { return };
        p.rows(LIST, count, Rc::new(move |row, column| base.as_ref().map_or("", |b| match column { 0 => b.name(row), 1 => b.measurer(row), _ => b.method(row) }).into()));
        p.select_row(LIST, row);
        match &self.headphones.base {
            Some(b) => p.set(INFO, &self.texts.with_all(7004, &[&count.to_string(), SHORT, &b.version])),
            None => p.set(INFO, &self.texts.with(7010, if data::read(ARCHIVE).is_none() { data::FILE } else { SOURCES[self.headphones.source].0 })),
        }
        self.show_headphones();
    }

    /// The commands for the chosen headphones.
    fn show_headphones(&self) {
        let Some(p) = self.panel(Kind::AutoEq) else { return };
        let h = &self.headphones;
        let text = h.base.as_ref().zip(h.row).map_or(String::new(), |(b, row)| b.commands(row, h.kind));
        p.set(RESULT, &text);
        for id in [USE, COPY] { p.enable(id, !text.is_empty()); }
        p.enable(PAGE, h.row.is_some());
    }

    pub(super) fn headphones_info(&self, text: u16, value: &str) {
        let values = if text == 7012 { [SITE, value] } else { [value, ""] };
        if let Some(p) = self.panel(Kind::AutoEq) { p.set(INFO, &self.texts.with_all(text, &values)); }
    }

    /// Asks once whether there are newer files and fetches them.
    fn look_for_headphones(&mut self) {
        if self.answers.is_some() || self.headphones.asked || !self.setting("Check Newer Version", 1.0) || !self.state.allowed() { return; }
        self.headphones.asked = true;
        self.headphones.stop = Arc::default();
        let now = self.headphones.base.as_ref().map_or(VERSION.to_string(), |b| b.version.clone());
        let (hwnd, news, stop, dir) = (self.hwnd.0 as isize, self.updates.news.clone(), self.headphones.stop.clone(), self.state.store.dir.clone());
        std::thread::spawn(move || {
            let say = |text: u16, value: &str| if !stop.load(Ordering::Relaxed) { report(hwnd, &news, News::Headphones(text, value.into())) };
            let Ok(answer) = net::fetch(&format!("{FILES}Version5.txt"), |_, _| !stop.load(Ordering::Relaxed)) else { return log::write("No answer about newer equalizations of headphones") };
            // Anything but a number is some other page.
            let answer = String::from_utf8_lossy(&answer).trim().to_string();
            if answer.len() > 10 || !answer.bytes().all(|b| b.is_ascii_digit() || b == b'.') || !net::newer(&answer, &now) { return; }
            say(7007, SITE);
            let shown = std::cell::Cell::new(std::time::Instant::now());
            let data = net::fetch(&format!("{FILES}5.7z"), |there, whole| {
                if shown.get().elapsed() > Duration::from_millis(200) {
                    shown.set(std::time::Instant::now());
                    if let Some(part) = (there * 100).checked_div(whole) { say(7012, &part.to_string()); }
                }
                !stop.load(Ordering::Relaxed)
            });
            let Ok(data) = data else { return say(7008, SITE) };
            say(7009, "");
            match unpack(&dir, &data) {
                Ok(()) => { log::write(format_args!("Equalizations of headphones, version {answer}")); report(hwnd, &news, News::NewHeadphones) }
                Err(file) => say(7010, file),
            }
        });
    }

    /// Looks for the text in one of the fields: 0 from the start, 1 further down, -1 further up.
    fn find_headphones(&mut self, field: u16, way: i32) {
        let (Some(p), Some(b)) = (self.panel(Kind::AutoEq), &self.headphones.base) else { return };
        let (count, now) = (b.count().max(1), self.headphones.row.unwrap_or(0));
        let from = match way { 0 => 0, 1 if self.headphones.row.is_some() => (now + 1) % count, 1 => 0, _ => (now + count - 1) % count };
        let Some(found) = b.find(&p.text(field), from, way < 0, field == SEARCH) else { return };
        p.select_row(LIST, Some(found));
        self.headphones.row = Some(found);
        self.show_headphones();
    }

    pub(super) fn autoeq_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::AutoEq) else { return };
        match (e.id, e.code as u32) {
            (LIST, code) if code == NOTIFY as u32 => {
                let row = p.row(LIST);
                if self.headphones.row != row {
                    self.headphones.row = row;
                    self.show_headphones();
                }
            }
            (SOURCE, CBN_SELCHANGE) => {
                let source = p.chosen(SOURCE);
                // OPRA has nothing else.
                if source == OPRA { p.choose(TYPE, 0); self.headphones.kind = 0; }
                self.headphones.source = source;
                // The same line belongs to other headphones there.
                self.headphones.row = None;
                self.load_headphones();
            }
            (TYPE, CBN_SELCHANGE) => { self.headphones.kind = p.chosen(TYPE); self.show_headphones(); }
            (USAGE, CBN_SELCHANGE) => self.headphones.usage = p.chosen(USAGE),
            (REDUCE, BN_CLICKED) => self.headphones.every_point = !p.checked(REDUCE),
            (SEARCH | INSIDE, EN_CHANGE) => self.find_headphones(e.id, 0),
            (NEXT | PREVIOUS, BN_CLICKED) => {
                let field = if p.text(INSIDE).trim().is_empty() { SEARCH } else { INSIDE };
                self.find_headphones(field, if e.id == NEXT { 1 } else { -1 });
            }
            (COPY, BN_CLICKED) => {
                if self.answers.is_none() {
                    let h = p.item(RESULT);
                    win::send(h, EM_SETSEL, 0, -1);
                    win::send(h, WM_COPY, 0, 0);
                    win::send(h, EM_SETSEL, 0, 0);
                }
                self.tell(self.texts.get(7136));
            }
            (WEBSITE, BN_CLICKED) => self.visit(SOURCES[self.headphones.source].1),
            (PAGE, BN_CLICKED) => if let Some((b, row)) = self.headphones.base.as_ref().zip(self.headphones.row) { self.visit(&b.page(row, self.headphones.source)); },
            (HELP, BN_CLICKED) => self.help("AutoEQ.htm"),
            (CLOSE, BN_CLICKED) => self.close_panel(Kind::AutoEq),
            (USE, BN_CLICKED) => self.use_headphones(),
            _ => {}
        }
    }

    fn visit(&self, address: &str) {
        if self.answers.is_none() { self.open(PCWSTR(HSTRING::from(address).as_ptr())); }
    }

    fn use_headphones(&mut self) {
        let Some((base, row)) = self.headphones.base.clone().zip(self.headphones.row) else { return self.tell(self.texts.get(7184)) };
        let (kind, usage) = (self.headphones.kind, self.headphones.usage);
        let parts = base.parts(row, kind, !self.headphones.every_point);
        let Some(first) = parts.first() else { return };
        let name = |n| self.texts.get(n).to_string();
        let changed = match usage {
            0 => {
                let empty = |targets: &str| Part { targets: targets.into(), preamp: 0.0, graphic: false, bands: Vec::new() };
                let speakers: Vec<(String, Part)> = if parts.len() > 1 { RANGES.iter().zip(&parts).map(|(r, p)| (format!("{} {r}", name(160)), p.clone())).collect() }
                    else { vec![(name(160), first.clone()), (name(161), empty("L")), (name(162), empty("R"))] };
                self.start_over(base.name(row), &speakers);
                true
            }
            1 | 2 => {
                let needed = parts.iter().map(|p| p.bands.len()).sum::<usize>();
                if needed > self.state.shown {
                    let text = format!("{}\n\n{}", self.texts.get(7186), self.texts.with_all(7188, &[&self.state.shown.to_string(), &needed.to_string()]));
                    return self.tell(&text);
                }
                if usage == 1 { self.state.equalize(0, first, 0.0); } else { self.state.equalize_new(&name(160), first); }
                self.after_import();
                true
            }
            _ => {
                let text = format!("Channel: all\r\n{}", base.commands(row, kind));
                let mut all = self.state.commands();
                let before = all[1].trim_end();
                all[1] = if usage == 3 || before.is_empty() { text } else { format!("{before}\r\n{text}") };
                self.take_commands(all);
                self.open_commands();
                false
            }
        };
        log::write(format_args!("AutoEQ for {} used", base.name(row)));
        if changed || self.answers.is_some() { self.close_panel(Kind::AutoEq); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_files_count() {
        let dir = std::env::temp_dir().join(format!("peace-rs-autoeq-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = read_source(&dir, OPRA).unwrap();
        assert_eq!(own.version, VERSION);
        unpack(&dir, &data::read(ARCHIVE).unwrap()).unwrap();
        assert!(SOURCES.iter().all(|s| dir.join(s.0).exists()));
        let file = dir.join(SOURCES[OPRA].0);
        for (text, version, count) in [("5.0 1\r\nMa\r\nWb\r\nDc\r\nA-1P50G1Q1\r\n", VERSION, own.count()), ("5.2 1\r\nMa\r\nWb\r\nDc\r\nA-1P50G1Q1\r\n", "5.2", 1), ("5.2 0\r\n", VERSION, own.count()), ("nonsense", VERSION, own.count())] {
            std::fs::write(&file, text).unwrap();
            let d = read_source(&dir, OPRA).unwrap();
            assert_eq!((d.version.as_str(), d.count()), (version, count), "{text}");
        }
        assert_eq!(unpack(&dir, b"<html>"), Err(SOURCES[0].0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! The headphones and hearing test, and the window that turns its result into an equalization.
use super::*;
use crate::{
    graph::{self, Results, Scene, SAVE},
    log,
    panel::{Event, Kind, Panel, HELD, SCROLL},
    tone::{Player, Wanted},
};
use std::path::Path;
use peace_core::{hearing::{Test, Usage, CONTOURS, LOWEST}, import::Part, model::Filter};

pub mod hearing_id {
    // The messages before the test.
    pub const UNDERSTOOD: u16 = 101;
    pub const PROCEED: u16 = 102;

    pub const SITE: u16 = 90;
    pub const PLOT: u16 = 110;
    pub const INTRODUCTION: u16 = 111;
    pub const FINE: u16 = 112;
    pub const COMPARE: u16 = 113;
    pub const REMOVE: u16 = 114;
    pub const UP: u16 = 115;
    pub const DOWN: u16 = 116;
    pub const BACK: u16 = 117;
    pub const CONTOUR: u16 = 118;
    pub const SHOW_DIFFERENCE: u16 = 119;
    pub const ON_ZERO: u16 = 120;
    pub const RESULT: u16 = 121;
    pub const OTHER: u16 = 122;
    pub const OTHER_COLOR: u16 = 123;
    pub const START: u16 = 124;
    pub const STOP: u16 = 125;
    pub const RESET: u16 = 126;
    pub const MUTE_NOISE: u16 = 127;
    pub const UNMUTE_NOISE: u16 = 128;
    pub const NOISE: u16 = 129;
    pub const NOISE_DB: u16 = 130;
    pub const EAR: u16 = 131;
    pub const LOWER: u16 = 132;
    pub const FREQUENCY: u16 = 133;
    pub const HIGHER: u16 = 134;
    pub const TREMOLO: u16 = 135;
    pub const STEP: u16 = 136;
    pub const MUTE_TONE: u16 = 137;
    pub const UNMUTE_TONE: u16 = 138;
    pub const TONE: u16 = 139;
    pub const TONE_DB: u16 = 140;
    pub const USE: u16 = 141;
    pub const LOAD: u16 = 142;
    pub const SAVE_TEST: u16 = 143;
    pub const HELP: u16 = 144;
    pub const CONTOUR_COLOR: u16 = 145;
    pub const RESULT_COLOR: u16 = 146;

    // The window for the equalization.
    pub const LOW: u16 = 101;
    pub const HIGH: u16 = 102;
    pub const STRENGTH: u16 = 103;
    pub const GRAPHIC: u16 = 104;
    pub const PEAKS: u16 = 105;
    pub const QUALITY_LABEL: u16 = 106;
    pub const QUALITY: u16 = 107;
    pub const BOTH: u16 = 108;
    pub const EACH: u16 = 109;
    pub const CREATE: u16 = 110;
}
use hearing_id::*;

const SECTION: &str = "GUI test";
const SITE_URL: PCWSTR = w!("https://www.beautifulaudio.biz");
const SITE_TEXT: &str = "https://www.beautifulaudio.biz";
const FILES: &str = "*.peacetest";
/// The volume everything starts with.
const START_VOLUME: f64 = -50.0;
/// The curve of human hearing starts this far down in the graph.
const CONTOUR_BASE: f64 = -90.0;
/// Names of the colours in the settings and their usual values: result, comparison and human hearing.
const COLORS: [(&str, i32); 3] = [("Result Color", 0x00C000), ("Comparison Color", 0x0040E0), ("Contour Color", 0xFF8000)];

/// Everything about a running test.
pub struct Hearing {
    pub test: Test,
    /// The file it was read from or written to.
    file: Option<PathBuf>,
    changed: bool,
    compare: Option<(PathBuf, Test)>,
    ear: usize,
    testing: bool,
    muted: (bool, bool),
    /// The noise keeps its volume once something was tested.
    fixed: bool,
    step: f64,
    offset: f64,
    contour: bool,
    difference: bool,
    on_zero: bool,
    fine: bool,
    tremolo: bool,
    colors: [i32; 3],
    player: Option<Player>,
    /// Windows that come back after the test.
    away: Vec<HWND>,
}

impl Hearing {
    fn tone(&mut self) -> &mut peace_core::hearing::Level {
        let (n, ear) = (self.test.current, self.ear);
        &mut self.test.tones[n].ears[ear]
    }
    pub fn volume(&self) -> f64 { self.test.tones[self.test.current].ears[self.ear].volume }

    /// Tells the other thread what is to be heard now.
    fn sound(&self) {
        let Some(p) = &self.player else { return };
        p.want(Wanted {
            noise: (!self.muted.0).then_some(self.test.noise), tone: (self.testing && !self.muted.1).then_some(self.volume()),
            freq: self.test.tones[self.test.current].freq, ear: self.ear, tremolo: self.tremolo,
        });
    }

    /// The curves in the graph, the most important one last.
    fn curves(&self, span: (f64, f64)) -> Vec<(i32, Vec<(f64, f64)>)> {
        let points = |t: &Test, ear| if self.difference {
            // Both are compared with the same curve.
            Test { contour: self.test.contour, ..t.clone() }.difference(ear, span, self.on_zero)
        } else { t.curve(ear) };
        let mut all = Vec::new();
        if self.contour && !self.difference { all.push((self.colors[2], CONTOURS[self.test.contour].iter().map(|p| (p.0, p.1 + CONTOUR_BASE + self.offset)).collect())); }
        match (&self.compare, self.ear) {
            (Some((_, t)), ear) => all.push((self.colors[1], points(t, ear))),
            (None, 0) => {}
            (None, ear) => all.push((self.colors[1], points(&self.test, 3 - ear))),
        }
        all.push((self.colors[0], points(&self.test, self.ear)));
        all.retain(|c| !c.1.is_empty());
        all
    }
}

fn decibels(v: f64) -> String { format!("{} dB", num::text(v)) }
fn stem(p: &Path) -> String { p.file_stem().unwrap_or_default().to_string_lossy().into_owned() }
/// The nearest volume a slider can have.
fn snapped(position: i32, step: f64) -> f64 { ((position as f64 / PER_DB / step).round() * step).clamp(LOWEST, 0.0) }

impl App {
    fn remember_test(&mut self, key: &str, value: &str) { self.state.remember(SECTION, key, value); }
    fn test_setting(&self, key: &str, default: f64) -> f64 { self.state.settings.number(SECTION, key, default) }

    fn usage(&self) -> Usage {
        let n = |key, default| self.test_setting(key, default);
        Usage {
            span: (n("Equalization Frequency Minimum", 200.0), n("Equalization Frequency Maximum", 12000.0)),
            strength: n("Equalization Strength", 3.0).clamp(0.0, 6.0) as usize, peaks: n("Equalization Type", 0.0) == 1.0, quality: n("Equalization Peak Quality", 0.0).clamp(0.0, 4.0) as usize,
        }
    }

    // ------------------------------------------------------------ before the test

    /// Whether anything changes the sound now, apart from pre amplifying.
    fn equalized(&self) -> bool {
        self.state.has_effects() || self.state.config.speakers.iter().any(|s| {
            s.delay > 0.0 || s.bands[..self.state.shown].iter().any(|b| b.freq > 0.0 && !b.disabled && (b.gain != 0.0 || matches!(b.filter,
                Filter::LowPass | Filter::HighPass | Filter::BandPass | Filter::Notch | Filter::AllPass | Filter::ButterworthLow | Filter::ButterworthHigh | Filter::LinkwitzLow | Filter::LinkwitzHigh)))
        })
    }

    pub fn open_hearing(&mut self) {
        self.finish_edit();
        if self.equalized() && self.test_setting("Hide Equalized", 0.0) != 1.0 { return self.introduce(false); }
        self.second_introduction();
    }

    fn second_introduction(&mut self) {
        if self.test_setting("Hide Introduction", 0.0) == 1.0 { self.start_hearing() } else { self.introduce(true) }
    }

    /// Shows one of the two messages: about the current equalization, or about the test itself.
    fn introduce(&mut self, last: bool) {
        self.about_test = last;
        self.close_panel(Kind::Introduction);
        self.open_panel(Kind::Introduction, SHORT, (700, 160), |a, p| {
            const M: i32 = 15;
            let t = |n| a.texts.get(n);
            let ends = [t(6493), t(6496)].map(|s| p.width(s).max(92) + 8);
            let lines: &[u16] = if last { &[6489, 6492, 6490] } else { &[6485, 6486] };
            // Longer sentences than the English ones take another line.
            let heights: Vec<i32> = lines.iter().map(|n| (p.width(t(*n)) * 21 / 20 / (700 - 2 * M) + 1) * 14 + 14).collect();
            let height = (M + heights.iter().sum::<i32>() + 25 + M).max(160);
            let mut y = M;
            for (n, h) in lines.iter().zip(&heights) { p.wrapped(0, (M, y, 700 - 2 * M, h - 14), t(*n)); y += h; }
            let y = height - M - 25;
            p.check(UNDERSTOOD, M, y + 4, t(6495), "", false);
            let width = (M + p.width(t(6495)) + 16 + 20 + ends[0] + M + ends[1] + M).max(700);
            p.button(2, width - ends[0] - ends[1] - 2 * M, y, ends[0], t(6493), t(6494));
            p.button(PROCEED, width - ends[1] - M, y, ends[1], t(6496), t(6497));
            p.size((width, height));
        });
    }

    fn introduction_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::Introduction) else { return };
        if (e.id, e.code) != (PROCEED, 0) { return; }
        let hide = p.checked(UNDERSTOOD);
        let about_test = self.about_test;
        self.close_panel(Kind::Introduction);
        if hide { self.remember_test(if about_test { "Hide Introduction" } else { "Hide Equalized" }, "1"); }
        if about_test { self.start_hearing() } else { self.second_introduction() }
    }

    // ------------------------------------------------------------ the test

    fn start_hearing(&mut self) {
        let shown = self.state.shown;
        let freqs = |c: &peace_core::model::Config| -> Vec<f64> { c.speakers[0].bands[..shown.min(c.speakers[0].bands.len())].iter().map(|b| b.freq).collect() };
        let mut test = Test::new(freqs(&self.state.config), START_VOLUME);
        if test.tones.is_empty() { test = Test::new(freqs(&self.state.defaults()), START_VOLUME); }
        let player = if self.quiet { None } else {
            match Player::start() {
                Ok(p) => Some(p),
                Err(e) => return self.tell(&self.texts.with(6502, &format!("0x{e:08X}"))),
            }
        };
        self.stop_editor();
        let look = skin::look();
        let on = |key, default| self.test_setting(key, default) == 1.0;
        let colors = COLORS.map(|(key, default)| look.graph_setting(SECTION, key).or_else(|| self.state.settings.get(SECTION, key).map(String::from)).and_then(|t| skin::color(t.trim())).map_or(default, |c| c as i32 & 0xFF_FFFF));
        self.hearing = Some(Box::new(Hearing {
            test, file: None, changed: false, compare: None, ear: 0, testing: false, muted: (false, false), fixed: false, step: 0.5, offset: self.test_setting("Contour Offset", 0.0).clamp(-30.0, 80.0),
            contour: on("Show Contour", 1.0), difference: false, on_zero: false, fine: on("5 dB scale", 0.0), tremolo: on("Tremolo", 0.0), colors, player, away: Vec::new(),
        }));
        self.open_panel(Kind::Hearing, self.texts.get(6503), (830, 644), |a, p| a.build_hearing(p));
        self.fill_hearing();
        self.windows_away();
        log::write("Hearing test opened");
    }

    fn build_hearing(&self, p: &Panel) {
        const M: i32 = 10;
        const PLOT_TOP: i32 = M + 22 + 30;
        let Some(h) = &self.hearing else { return };
        let t = |n| self.texts.get(n);
        let button = |n| p.width(t(n)).max(80) + 8;
        let check = |n| p.width(t(n)) + 16;
        // The widths of what stands in the same line decide how wide the window has to be.
        let labels = [t(6544), t(6610)].iter().map(|s| p.width(s) + 6).chain([p.width(t(6560)) + 34, p.width(t(6565)) + 34, 90]).max().unwrap_or(90);
        let curve = 26 + 21 + 2 * 13 + 10 + 10;
        let contour = curve + p.width(t(6537)) + 5;
        let phons: Vec<String> = [("0", t(6540)), ("100", ""), ("80", ""), ("60", ""), ("40", ""), ("20", ""), ("0", t(6541))].iter().map(|(n, more)| format!("{n} Phon {more}").trim_end().to_string()).collect();
        let list = phons.iter().map(|s| p.width(s) + 30).max().unwrap_or(0).max(150);
        let views = contour + list + 20;
        let right = check(6553).max(button(6525) + M + button(6529));
        let ears = [6575, 6576, 6577].iter().map(|n| p.width(t(*n)) + 30).max().unwrap_or(0).max(labels);
        let tones = M + ears + 30 + p.width(t(6590)) + 5;
        let step = p.width(t(6827)) + 5 + 40 + 5 + 20;
        let bottom = M + button(6512) + 30 + button(6515) + 20 + button(6520) + 30 + button(6508) + M + button(6506) + M;
        let introduction = check(6504);
        let site = p.width(t(6498)) + 5;
        let width = [
            830, M + site + p.width(SITE_TEXT) + 12 + M, M + p.width(t(6505)) * 11 / 20 + 20 + introduction + M, views + check(6542).max(check(6548)) + 20 + right + M,
            tones + 120 + 30 + check(6600) + 20 + step + M, bottom,
        ].into_iter().max().unwrap_or(830);
        p.widen(width);

        p.label(0, M, M, 0, t(6498));
        p.link(SITE, M + site, M, SITE_TEXT, &self.texts.with(6499, SITE_TEXT));
        p.wrapped(0, (M, M + 18, width - 2 * M - introduction - 20, 32), t(6505));
        p.check(INTRODUCTION, width - M - introduction, M + 17, t(6504), "", self.test_setting("Hide Introduction", 0.0) == 1.0);
        let font = self.graph.settings.n[graph::FONT] / 7.0;
        let plot = 250 + 2 * (18.0 * font).round() as i32;
        p.add(PLOT, graph::CLASS, (0, PLOT_TOP, width, plot), 0, 0, Font::Normal, "", "");
        // A larger font in the graph moves everything below it down.
        let y = PLOT_TOP + plot + 3;
        p.size((width, y + 293));
        p.check(FINE, width - M - right, y + 2, t(6553), "", h.fine);
        p.button(COMPARE, width - M - right, y + 23, button(6525), t(6525), t(6526));
        p.button(REMOVE, width - M - button(6529), y + 23, button(6529), t(6529), t(6530));
        if h.contour {
            p.mark(CONTOUR_COLOR, (26, y + 7, 18, 4), h.colors[2]);
            for (id, x, dy, (w, tall), picture, tip) in [(UP, 47, 1, (11, 17), "arrowup", 6534), (DOWN, 60, 2, (11, 17), "arrowdown", 6535), (BACK, 73, 0, (10, 20), "resetcontour", 6536)] { p.image(id, (x, y + dy, w, tall), self.pictures.get(picture), t(tip), true); }
        }
        p.tip(p.label(0, curve, y + 2, 0, t(6537)), t(6538));
        p.combo(CONTOUR, contour, y - 1, list, &phons.iter().map(String::as_str).collect::<Vec<_>>(), h.test.contour, t(6539));
        p.check(SHOW_DIFFERENCE, views, y + 2, t(6542), t(6543), h.difference);
        p.check(ON_ZERO, views, y + 24, t(6548), t(6549), h.on_zero);
        let y = y + 48;
        p.mark(RESULT_COLOR, (26, y + 5, 18, 4), h.colors[0]);
        p.label(RESULT, 48, y, 296, "");
        p.mark(OTHER_COLOR, (348, y + 5, 18, 4), h.colors[1]);
        p.label(OTHER, 370, y, 296, "");
        let y = y + 32;
        for (id, n, picture) in [(START, 6560, "play"), (STOP, 6565, "stop")] {
            let b = p.button(id, M, y, labels, &format!(" {}", t(n)), t(n + 1));
            win::send(b, BM_SETIMAGE, IMAGE_BITMAP.0 as usize, self.pictures.get(picture));
        }
        p.wrapped(0, (M + labels + 10, y - 2, width - labels - button(6580) - 4 * M - 10, 45), t(6510));
        p.button(RESET, width - M - button(6580), y, button(6580), t(6580), t(6581));
        let volume = |y: i32, [mute, unmute, slider, db]: [u16; 4], [name, on, off]: [u16; 3], tip: &str| {
            p.label(0, M, y + 13, 0, t(name));
            p.image(mute, (M + labels, y + 9, 19, 21), self.pictures.get("speakeron"), t(on), false);
            p.image(unmute, (M + labels, y + 9, 19, 21), self.pictures.get("speakeroff"), t(off), false);
            let x = M + labels + 24;
            let s = p.slider(slider, (x, y, width - x - 65, 45), TBS_DOWNISLEFT | TBS_BOTH | TBS_AUTOTICKS, ((LOWEST * PER_DB) as i32, 0), (1000, 20, 50));
            win::send(s, TBM_SETLINESIZE, 0, 50);
            p.tip(s, tip);
            p.label(db, width - 60, y + 13, 58, "");
        };
        let y = y + 45;
        volume(y, [MUTE_NOISE, UNMUTE_NOISE, NOISE, NOISE_DB], [6544, 6545, 6546], t(6550));
        let y = y + 50;
        p.combo(EAR, M, y + 2, ears, &[t(6575), t(6576), t(6577)], h.ear, "");
        p.label(0, M + ears + 30, y + 6, 0, t(6590));
        p.picture_button(LOWER, (tones, y, 30, 25), t(6596), self.pictures.get("bandleft"), t(6596));
        p.add(FREQUENCY, win::STATIC, (tones + 30, y + 6, 60, 16), 1, 0, Font::Normal, "", "");
        p.picture_button(HIGHER, (tones + 90, y, 30, 25), t(6598), self.pictures.get("bandright"), t(6598));
        let end = width - M - step;
        p.check(TREMOLO, ((tones + 120 + end - check(6600)) / 2).max(tones + 150), y + 4, t(6600), t(6601), h.tremolo);
        p.tip(p.label(0, end, y + 4, 0, t(6827)), t(6828));
        p.edit(STEP, end + p.width(t(6827)) + 5, y + 2, 40, &num::text(h.step), t(6828));
        p.label(0, width - M - 20, y + 4, 0, "dB");
        volume(y + 30, [MUTE_TONE, UNMUTE_TONE, TONE, TONE_DB], [6610, 6615, 6616], &format!("{}\r\n{}", t(6620), t(6621)));
        let y = y + 30 + 53;
        p.button(USE, M, y, button(6512), t(6512), t(6513));
        p.button(LOAD, M + button(6512) + 30, y, button(6515), t(6515), t(6516));
        p.button(SAVE_TEST, M + button(6512) + 30 + button(6515) + 20, y, button(6520), t(6520), t(6521));
        p.button(HELP, width - 2 * M - button(6506) - button(6508), y, button(6508), t(6508), t(6509));
        p.button(2, width - M - button(6506), y, button(6506), t(6506), t(6507));
    }

    /// Hides everything else, as it would only disturb the test.
    fn windows_away(&mut self) {
        if self.answers.is_some() { return; }
        let seen = |h: HWND| win::style(h) & WS_VISIBLE.0 != 0;
        let away: Vec<HWND> = self.panels.iter().filter(|p| p.kind != Kind::Hearing).map(|p| p.hwnd).chain([self.hwnd]).filter(|h| seen(*h)).collect();
        // SAFETY: windows of this thread.
        for h in &away { unsafe { let _ = ShowWindow(*h, SW_HIDE); } }
        self.watch_visible(false);
        if let Some(h) = &mut self.hearing { h.away = away; }
    }

    /// After its window is gone.
    pub(super) fn hearing_closed(&mut self) {
        self.close_panel(Kind::UseResult);
        self.close_panel(Kind::GraphSave);
        let Some(h) = self.hearing.take() else { return };
        for w in h.away.iter().filter(|w| **w == self.hwnd || self.panels.iter().any(|p| p.hwnd == **w)) {
            // SAFETY: windows of this thread that still exist.
            unsafe { let _ = ShowWindow(*w, if *w == self.hwnd { SW_SHOW } else { SW_SHOWNA }); }
        }
        if h.away.contains(&self.hwnd) {
            // SAFETY: plain window call.
            unsafe { let _ = SetForegroundWindow(self.hwnd); }
            self.watch();
        }
        log::write("Hearing test closed");
    }

    pub(super) fn close_hearing(&mut self) {
        if self.hearing.as_ref().is_some_and(|h| h.changed) && !self.ask_yes(self.texts.get(6808)) { return; }
        self.close_panel(Kind::Hearing);
    }

    /// Shows the state of the test in all controls.
    fn fill_hearing(&self) {
        let (Some(p), Some(h)) = (self.panel(Kind::Hearing), &self.hearing) else { return };
        let name = |ear: usize, file: Option<&PathBuf>, changed: bool| format!("{}{}{}", self.texts.get(6575 + ear as u16), file.map_or(String::new(), |f| format!(" - {}", stem(f))), if changed { "*" } else { "" });
        let other = match (&h.compare, h.ear) {
            (Some((f, _)), ear) => name(ear, Some(f), false),
            (None, 0) => String::new(),
            (None, ear) => name(3 - ear, h.file.as_ref(), false),
        };
        p.set(RESULT, &name(h.ear, h.file.as_ref(), h.changed));
        p.set(OTHER, &other);
        p.show_part(OTHER_COLOR, !other.is_empty());
        for (id, on) in [
            (START, !h.testing), (STOP, h.testing), (ON_ZERO, h.difference), (MUTE_NOISE, !h.muted.0), (UNMUTE_NOISE, h.muted.0), (MUTE_TONE, !h.muted.1), (UNMUTE_TONE, h.muted.1),
        ] { p.show_part(id, on); }
        for (id, on) in [
            (NOISE, !h.testing && !h.fixed), (TONE, h.testing), (MUTE_NOISE, !h.testing), (UNMUTE_NOISE, !h.testing), (TREMOLO, !h.testing), (USE, !h.testing), (RESET, !h.testing), (REMOVE, h.compare.is_some()),
            (LOWER, h.test.current > 0), (HIGHER, h.test.current + 1 < h.test.tones.len()),
        ] { p.enable(id, on); }
        for (slider, label, v) in [(NOISE, NOISE_DB, h.test.noise), (TONE, TONE_DB, h.volume())] {
            p.slide(slider, (v * PER_DB).round() as i32);
            p.set(label, &decibels(v));
        }
        p.set(FREQUENCY, &format!("{} Hz", num::text(h.test.tones[h.test.current].freq)));
        if p.chosen(EAR) != h.ear { p.choose(EAR, h.ear); }
        if p.chosen(CONTOUR) != h.test.contour { p.choose(CONTOUR, h.test.contour); }
        let mut settings = self.graph.settings.clone();
        settings.n[graph::SCALE] = if h.fine { 5.0 } else { 10.0 };
        let results = Results { middle: if h.difference { 0.0 } else { LOWEST / 2.0 }, curves: h.curves(self.usage().span) };
        graph::show(p.item(PLOT), Scene { settings, limit: -LOWEST / 2.0, results: Some(results), ..Default::default() });
        self.fill_use();
        h.sound();
    }

    /// The graph of the test, while there is one.
    pub fn hearing_plot(&self) -> Option<HWND> { self.panel(Kind::Hearing).map(|p| p.item(PLOT)) }

    /// Changes the volume of the current tone, which counts as tested then.
    fn set_tone(&mut self, volume: f64) {
        let Some(h) = &mut self.hearing else { return };
        if !h.testing || volume == h.volume() { return; }
        *h.tone() = peace_core::hearing::Level { volume, tested: true };
        (h.changed, h.fixed) = (true, true);
        self.fill_hearing();
    }

    fn set_noise(&mut self, volume: f64) {
        let Some(h) = &mut self.hearing else { return };
        if h.testing || h.fixed || volume == h.test.noise { return; }
        h.test.noise = volume;
        h.test.level_with_noise();
        self.fill_hearing();
    }

    /// The thumb of a slider goes along with the mouse; keys and the wheel move one step.
    fn slide_hearing(&mut self, id: u16, code: i32) {
        let (Some(p), Some(h)) = (self.panel(Kind::Hearing), &self.hearing) else { return };
        let (before, position) = (if id == NOISE { h.test.noise } else { h.volume() }, p.position(id));
        let old = (before * PER_DB).round() as i32;
        let new = if matches!(code as u32, TB_THUMBTRACK | TB_THUMBPOSITION) { snapped(position, h.step) } else {
            (before + h.step * f64::from((position - old).signum())).clamp(LOWEST, 0.0)
        };
        if new == before { return; }
        if id == NOISE { self.set_noise(new) } else { self.set_tone(new) }
    }

    fn move_contour(&mut self, by: f64) {
        let Some(h) = &mut self.hearing else { return };
        h.offset = if by == 0.0 { 0.0 } else { (h.offset + by).clamp(-30.0, 80.0) };
        let offset = num::text(h.offset);
        self.remember_test("Contour Offset", &offset);
        self.fill_hearing();
    }

    /// Changes something and shows it.
    fn change_test(&mut self, f: impl FnOnce(&mut Hearing)) {
        if let Some(h) = &mut self.hearing { f(h); }
        self.fill_hearing();
    }

    fn next_tone(&mut self, by: isize) {
        self.change_test(|h| h.test.current = h.test.current.saturating_add_signed(by).min(h.test.tones.len() - 1));
    }

    pub(super) fn hearing_key(&mut self, key: VIRTUAL_KEY) -> bool {
        // SAFETY: plain window call.
        let focus = skin::class(unsafe { GetFocus() });
        if win::pressed(VK_CONTROL) || win::pressed(VK_MENU) { return false; }
        match key {
            VK_LEFT | VK_RIGHT if focus.eq_ignore_ascii_case("edit") => return false,
            VK_LEFT => self.next_tone(-1),
            VK_RIGHT => self.next_tone(1),
            VK_M | VK_SPACE => self.change_test(|h| h.muted.1 = !h.muted.1),
            VK_S => self.save_hearing(),
            VK_L => self.load_hearing(),
            _ => return false,
        }
        true
    }

    fn hearing_files(&self) -> String { format!("{SHORT} {} ({FILES})\0{FILES}\0*.*\0*.*\0", self.texts.get(6514)) }

    fn read_test(&mut self, title: u16) -> Option<(PathBuf, Test)> {
        let path = self.choose_a_file(self.texts.get(title), &self.hearing_files())?;
        let test = std::fs::read(&path).ok().and_then(|b| Test::read(&peace_core::ini::decode(&b)));
        if test.is_none() { self.tell(&self.texts.own("There is no test result in this file.", "В этом файле нет результата проверки.").to_string()); }
        Some((path, test?))
    }

    fn load_hearing(&mut self) {
        if self.hearing.as_ref().is_some_and(|h| h.changed) && !self.ask_yes(self.texts.get(6808)) { return; }
        let Some((path, test)) = self.read_test(6517) else { return };
        self.change_test(|h| {
            let count = [0, 1, 2].map(|ear| test.tested(ear));
            h.ear = if count[1] + count[2] > count[0] { if count[1] > 0 { 1 } else { 2 } } else { 0 };
            h.fixed = count.iter().any(|n| *n > 0);
            (h.test, h.file, h.changed, h.compare, h.testing) = (test, Some(path), false, None, false);
        });
    }

    fn save_hearing(&mut self) {
        let Some(h) = &self.hearing else { return };
        let (before, text) = (h.file.as_deref().map(stem).unwrap_or_default(), h.test.text());
        let Some(path) = self.choose_new_file(self.texts.get(6522), &self.hearing_files(), &before) else { return };
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("peacetest")) { path } else { let mut p = path.into_os_string(); p.push(".peacetest"); p.into() };
        match std::fs::write(&path, peace_core::ini::encode(&text)) {
            Ok(()) => self.change_test(|h| (h.file, h.changed) = (Some(path), false)),
            Err(e) => self.tell(&format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn hearing_event(&mut self, e: Event) {
        match e.kind {
            Kind::Introduction => return self.introduction_event(e),
            Kind::UseResult => return self.use_event(e),
            _ => {}
        }
        let Some(p) = self.panel(Kind::Hearing) else { return };
        let on = p.checked(e.id);
        match (e.id, e.code) {
            (NOISE | TONE, SCROLL) => self.slide_hearing(e.id, e.value as i32 & 0xFFFF),
            (UP, 0 | HELD) => self.move_contour(0.5),
            (DOWN, 0 | HELD) => self.move_contour(-0.5),
            (PLOT, SAVE) => if self.hearing.as_ref().is_some_and(|h| h.difference) { self.open_graph_save() } else if let Some(plot) = self.hearing_plot() { self.save_picture(plot, true, false) },
            (CONTOUR, _) if e.code as u32 == CBN_SELCHANGE => { let n = p.chosen(CONTOUR); self.change_test(|h| h.test.contour = n.min(CONTOURS.len() - 1)) }
            (EAR, _) if e.code as u32 == CBN_SELCHANGE => { let n = p.chosen(EAR); self.change_test(|h| h.ear = n.min(2)) }
            (STEP, _) if e.code as u32 == EN_KILLFOCUS => {
                let v = (num::parse(&p.text(STEP)) * 10.0).round() / 10.0;
                self.change_test(|h| if (0.1..=9.9).contains(&v) { h.step = v });
                if let (Some(p), Some(h)) = (self.panel(Kind::Hearing), &self.hearing) { p.set(STEP, &num::text(h.step)); }
            }
            (SITE, 0) => self.open(SITE_URL),
            (BACK, 0) => self.move_contour(0.0),
            (INTRODUCTION, 0) => {
                self.remember_test("Hide Introduction", if on { "1" } else { "0" });
                if !on { self.remember_test("Hide Equalized", "0"); }
            }
            (FINE, 0) => { self.remember_test("5 dB scale", if on { "1" } else { "0" }); self.change_test(|h| h.fine = on) }
            (TREMOLO, 0) => { self.remember_test("Tremolo", if on { "1" } else { "0" }); self.change_test(|h| h.tremolo = on) }
            (SHOW_DIFFERENCE, 0) => self.change_test(|h| h.difference = on),
            (ON_ZERO, 0) => self.change_test(|h| h.on_zero = on),
            (MUTE_NOISE | UNMUTE_NOISE, 0) => self.change_test(|h| h.muted.0 = e.id == MUTE_NOISE),
            (MUTE_TONE | UNMUTE_TONE, 0) => self.change_test(|h| h.muted.1 = e.id == MUTE_TONE),
            (START | STOP, 0) => {
                self.change_test(|h| h.testing = e.id == START);
                // The hidden one of the two buttons cannot keep the keyboard.
                if let Some(p) = self.panel(Kind::Hearing).filter(|_| self.answers.is_none()) { unsafe { let _ = SetFocus(Some(p.item(if e.id == START { TONE } else { START }))); } }
            }
            (LOWER, 0) => self.next_tone(-1),
            (HIGHER, 0) => self.next_tone(1),
            (RESET, 0) => if self.ask_yes(self.texts.get(6582)) {
                self.change_test(|h| { h.test.forget(); (h.file, h.changed, h.compare, h.fixed) = (None, false, None, false); });
            },
            (COMPARE, 0) => if let Some(other) = self.read_test(6527) { self.change_test(|h| h.compare = Some(other)) },
            (REMOVE, 0) => self.change_test(|h| h.compare = None),
            (LOAD, 0) => self.load_hearing(),
            (SAVE_TEST, 0) => self.save_hearing(),
            (USE, 0) => self.open_use(),
            (HELP, 0) => self.help("test.htm"),
            _ => {}
        }
    }

    // ------------------------------------------------------------ from the result to an equalization

    fn open_use(&mut self) {
        self.close_panel(Kind::UseResult);
        let usage = self.usage();
        self.open_panel(Kind::UseResult, self.texts.get(6800), (460, 190), |a, p| {
            const M: i32 = 10;
            let t = |n| a.texts.get(n);
            let button = |n| p.width(t(n)).max(80) + 8;
            let x = M + [6820, 6830, 6849, 6880].iter().map(|n| p.width(t(*n)) + 6).max().unwrap_or(0).max(90);
            for (y, n, tip) in [(M, 6820, 6821), (45, 6830, 6831), (80, 6849, 0), (115, 6880, 0)] {
                let h = p.label(0, M, y, 0, t(n));
                if tip != 0 { p.tip(h, t(tip)); }
            }
            p.edit(LOW, x, M - 3, 50, &num::text(usage.span.0), t(6823));
            p.label(0, x + 60, M, 0, "Hz -");
            p.edit(HIGH, x + 90, M - 3, 50, &num::text(usage.span.1), t(6825));
            p.label(0, x + 145, M, 0, "Hz");
            let list = |first: u16, count: u16| (first..first + count).map(&t).collect::<Vec<_>>();
            let room = |lines: &[&str]| lines.iter().map(|s| p.width(s) + 30).max().unwrap_or(0).max(125);
            let (strengths, qualities) = (list(6833, 7), list(6859, 5));
            p.combo(STRENGTH, x, 41, room(&strengths), &strengths, usage.strength, t(6831));
            p.radio(GRAPHIC, x, 80, t(6850), t(6851), !usage.peaks, true);
            let second = x + (p.width(t(6850)) + 16 + 15).max(100);
            p.radio(PEAKS, second, 80, t(6853), t(6854), usage.peaks, false);
            let third = second + p.width(t(6853)) + 16 + 10;
            p.label(QUALITY_LABEL, third, 80, 0, t(6856));
            let fourth = third + p.width(t(6856)) + 5;
            p.combo(QUALITY, fourth, 76, room(&qualities), &qualities, usage.quality, t(6857));
            let each = a.hearing.as_ref().is_some_and(|h| h.ear > 0);
            p.radio(BOTH, x, 115, t(6881), t(6882), !each, true);
            let next = x + p.width(t(6881)) + 16 + 10;
            p.radio(EACH, next, 115, t(6883), t(6884), each, false);
            let width = [460, fourth + room(&qualities) + M, next + p.width(t(6883)) + 16 + M, button(6810) + button(6804) + button(6806) + 5 * M].into_iter().max().unwrap_or(460);
            let y = 190 - 25 - M;
            p.button(CREATE, M, y, button(6810), t(6810), t(6811));
            p.button(HELP, width - 2 * M - button(6806) - button(6804), y, button(6804), t(6804), t(6805));
            p.button(2, width - M - button(6806), y, button(6806), t(6806), t(6807));
            p.widen(width);
        });
        self.fill_use();
    }

    fn fill_use(&self) {
        let (Some(p), Some(h)) = (self.panel(Kind::UseResult), &self.hearing) else { return };
        let (both, each) = (h.test.tested(0) > 0, h.test.tested(1) + h.test.tested(2) > 0);
        for (id, on) in [(BOTH, both), (EACH, each), (CREATE, (both || each) && !h.testing)] { p.enable(id, on); }
        for id in [QUALITY_LABEL, QUALITY] { p.show_part(id, p.checked(PEAKS)); }
    }

    fn use_event(&mut self, e: Event) {
        let Some(p) = self.panel(Kind::UseResult) else { return };
        match (e.id, e.code) {
            (LOW | HIGH, _) if e.code as u32 == EN_KILLFOCUS => {
                let (typed, now) = (num::parse(&p.text(e.id)).round(), self.usage().span);
                let (key, old, right) = if e.id == LOW { ("Equalization Frequency Minimum", now.0, typed < now.1) } else { ("Equalization Frequency Maximum", now.1, typed > now.0) };
                if right && (0.0..=99999.0).contains(&typed) { self.remember_test(key, &num::text(typed)); } else { p.set(e.id, &num::text(old)); }
                self.fill_hearing();
            }
            (STRENGTH | QUALITY, _) if e.code as u32 == CBN_SELCHANGE => {
                let n = p.chosen(e.id).to_string();
                self.remember_test(if e.id == STRENGTH { "Equalization Strength" } else { "Equalization Peak Quality" }, &n);
            }
            (GRAPHIC | PEAKS, 0) => {
                self.remember_test("Equalization Type", if e.id == PEAKS { "1" } else { "0" });
                self.fill_use();
            }
            (CREATE, 0) => self.use_result(),
            (HELP, 0) => self.help("useresult.htm"),
            _ => {}
        }
    }

    fn use_result(&mut self) {
        let (Some(p), Some(h)) = (self.panel(Kind::UseResult), &self.hearing) else { return };
        let both = p.checked(BOTH);
        let tested = if both { h.test.tested(0) } else { h.test.tested(1) + h.test.tested(2) };
        if tested == 0 { return self.tell(self.texts.get(6813)); }
        if h.changed { return self.tell(self.texts.get(6812)); }
        let name = h.file.as_deref().map(stem).unwrap_or_else(|| self.texts.get(6511).into());
        let parts: Vec<(String, Part)> = h.test.parts(both, &self.usage()).into_iter().zip([160, 161, 162]).map(|(part, n)| (self.texts.get(n).to_string(), part)).collect();
        if !self.ask_yes(&format!("{}\r\n\r\n{}", self.texts.get(6814), self.texts.get(6815))) { return; }
        self.close_panel(Kind::Hearing);
        log::write(format_args!("Equalization made from the hearing test {name}"));
        self.start_over(&name, &parts);
    }
}

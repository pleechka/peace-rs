//! The graph window: filters that are moved with the mouse, measurements, pictures under the curve.
use super::*;
use crate::{
    graph::{self, Handle, Overlay, Scene, Settings, *},
    panel::{Event, Kind, Panel, RESIZED, SCROLL},
};
use peace_core::{model::Band, rew::Measurement};
use std::{cell::Cell, collections::BTreeSet, path::Path, rc::Rc};

/// Controls of these windows.
pub mod graph_id {
    pub const PLOT: u16 = 100;
    /// In the order of the switches in the settings: pre amplifying, gains, frequencies, bass, inverse measurement, flipped picture, grid.
    pub const SWITCHES: u16 = 110;
    pub const SETTINGS: u16 = 120;
    pub const HELP: u16 = 121;
    pub const IMPORT: u16 = 122;
    pub const CLEAR: u16 = 123;
    pub const PICTURE: u16 = 124;
    /// Fields for the first seven numbers of the settings, their arrows and their texts.
    pub const FIELDS: u16 = 130;
    pub const SPINS: u16 = 140;
    pub const TEXTS: u16 = 150;

    // The window for the settings.
    pub const COLORS: u16 = 160;
    pub const RESET: u16 = 170;
    pub const LISTS: u16 = 180;
    pub const LOW: u16 = 200;
    pub const HIGH: u16 = 201;
    pub const DELTAS: u16 = 210;

    pub const NUMBER: u16 = 101;
    pub const WHOLE: u16 = 102;
    pub const ONLY_CURVE: u16 = 103;
    pub const WITH_PICTURE: u16 = 104;
    pub const SAVE_BUTTON: u16 = 105;
}
use graph_id::*;

const SHOWN: &str = "Graph Show";
const DEFAULT_SIZE: (i32, i32) = (900, 400);
const M: i32 = 10;

/// What a drag began with.
enum Drag {
    /// The slider under the mouse, whether it was chosen by this press, and frequency and gain of all that move.
    Handles { at: (i32, i32), band: usize, added: bool, moved: bool, from: Vec<(usize, f64, f64)> },
    /// Place and size of the picture.
    Picture { at: (i32, i32), from: [f64; 4] },
}

#[derive(Default)]
pub struct Graph {
    pub settings: Settings,
    /// The sliders that move together, and the last one of them.
    pub chosen: BTreeSet<usize>,
    pub last: Option<usize>,
    drag: Option<Drag>,
    measurement: Option<Rc<Measurement>>,
    overlay: Option<Rc<Overlay>>,
}

thread_local! {
    /// Fields of the main window that belong to the chosen slider, and their colour.
    static MARKED: Cell<([u16; 2], u32)> = const { Cell::new(([0; 2], 0)) };
}

/// The colour of a field that belongs to the chosen slider.
pub fn marked(field: u16) -> Option<u32> {
    let (fields, color) = MARKED.get();
    (field != 0 && fields.contains(&field)).then_some(color)
}

/// Places everything for a window of this size. The texts may need more room than Peace has for them.
/// Gives the smallest width.
fn arrange(p: &Panel, (w, h): (i32, i32)) -> i32 {
    let width = |id: u16| p.width(&p.text(id));
    let widest = |ids: &[u16]| ids.iter().map(|i| width(*i)).max().unwrap_or(0);
    let button = |id: u16| width(id).max(88);
    let row = h - 25;
    let checks = [FREQUENCIES, GAINS, PREAMP, BASS].map(|i| SWITCHES + i as u16);
    let (inverse, flip) = (SWITCHES + INVERSE as u16, SWITCHES + FLIP as u16);
    let texts = |i: usize| TEXTS + i as u16;
    let help = 2 * M + button(SETTINGS);
    let left = (M + 16 + widest(&checks) + M).max(help + button(HELP) + M);
    let middle_w = (60 + widest(&[texts(MEASURE_RANGE), texts(MEASURE_OFFSET)])).max(16 + width(inverse)) + M;
    let buttons = button(IMPORT) + M + button(CLEAR) + M;
    let right_w = (120 + widest(&[texts(MOVE_X), texts(SIZE_X)])).max(60 + width(texts(VEIL))).max(16 + width(flip)).max(button(PICTURE) + M + button(2)) + M;
    let gap = middle_w.max(buttons);
    let least = (left + gap + right_w).max(2 * (M + button(IMPORT) + right_w)).max(600);
    p.at_least((least, 250));
    let w = w.max(least);
    let middle = (w / 2 - M - button(IMPORT)).max(left);
    let right = (w / 2 + M + button(CLEAR)).max(middle + gap);
    p.place(PLOT, (0, 0, w, h - 74 - 25 - 10));
    for (i, id) in checks.into_iter().enumerate() { p.place(id, (M, row - 78 + 18 * i as i32, 16 + width(id), 18)); }
    let spin = |i: usize, x: i32, y: i32| {
        p.place(FIELDS + i as u16, (x, y, 55, 18));
        // The arrows lie on the field again.
        win::send(p.item(SPINS + i as u16), UDM_SETBUDDY, p.item(FIELDS + i as u16).0 as usize, 0);
    };
    let text = |i: usize, x: i32, y: i32| p.place(texts(i), (x, y + 2, width(texts(i)), 15));
    p.place(inverse, (middle, row - 72, 16 + width(inverse), 16));
    for (i, y) in [(MEASURE_RANGE, 52), (MEASURE_OFFSET, 28)] { spin(i, middle, row - y); text(i, middle + 60, row - y); }
    p.place(flip, (right, row - 83, 16 + width(flip), 16));
    for (i, y) in [(MOVE_X, 66), (SIZE_X, 47)] {
        spin(i, right, row - y);
        spin(i + 1, right + 60, row - y);
        text(i, right + 120, row - y);
    }
    spin(VEIL, right, row - 28);
    text(VEIL, right + 60, row - 28);
    for (id, x) in [(SETTINGS, M), (HELP, help), (IMPORT, middle), (CLEAR, (w / 2).max(middle + button(IMPORT) + M)), (PICTURE, right), (2, w - M - button(2))] { p.place(id, (x, row - 5, button(id), 25)); }
    least
}

/// A number with at most one decimal.
fn short(v: f64) -> String { num::text((v * 10.0).round() / 10.0) }

/// Percent in the window, parts of one in the file.
fn factor(i: usize) -> f64 { if (VEIL..=SIZE_Y).contains(&i) { 100.0 } else { 1.0 } }

/// Texts and hints of the seven fields.
const FIELD_TEXTS: [(u16, u16, u16); 7] = [(3520, 3522, 0), (3524, 3526, 0), (3564, 3566, 0), (3568, 3570, 3569), (0, 3572, 3569), (3574, 3576, 3575), (0, 3578, 3575)];
const SWITCH_TEXTS: [u16; 6] = [3420, 3410, 3415, 3425, 3530, 3580];
/// The buttons for colours: number of the colour, text, hint; first the left column.
const COLOR_TEXTS: [(usize, u16, u16); 9] = [(CURVE, 3710, 3712), (MEASURE, 3714, 3716), (LABELS, 3730, 3732), (BACK, 3750, 3752), (GAIN_HANDLE, 3760, 3762), (AXIS, 3720, 3722), (LINES, 3740, 3742), (CHOSEN, 3880, 3882), (FREQUENCY_HANDLE, 3765, 3767)];
/// The lists: which number they set, its lowest and highest value, and their hint.
const LIST_VALUES: [(usize, i32, i32, u16); 11] = [
    (STEP, 1, 30, 3792), (STEP_DRAGGING, 1, 30, 3794), (STEP_MEASURE, 1, 30, 3793), (PEN, 1, 10, 3802), (PEN_MEASURE, 1, 10, 3803), (PEN_AXIS, 1, 10, 3812), (FONT, 4, 15, 3822),
    (LIMIT, -4, 6, 3832), (SCALE, 1, 15, 3842), (DOT, 7, 20, 3852), (SET, 1, 6, 3862),
];
/// The gain limit is chosen in steps of 5 dB.
fn step(i: usize) -> f64 { if i == LIMIT { 5.0 } else { 1.0 } }

impl App {
    pub(super) fn read_graph(&mut self) {
        let look = skin::look();
        self.graph.settings = Settings::read(&self.state.settings, |section, key| look.graph_setting(section, key), self.state.limits.gain);
    }

    pub fn plot(&self) -> Option<HWND> { self.panel(Kind::Graph).map(|p| p.item(PLOT)) }

    /// The device that is equalized: its name and sample rate.
    pub(super) fn playing(&self) -> (String, f64) {
        let devices = self.audio.devices.lock().unwrap();
        let guid = &self.state.config.device_guid;
        let found = devices.iter().find(|d| if guid.is_empty() { d.default && !d.input } else { d.guid == *guid });
        found.map_or((String::new(), RATE), |d| (d.name.clone(), d.rate as f64))
    }

    // ------------------------------------------------------------ the window

    /// At the start the graph is there if it was at the end.
    pub fn graph_at_start(&mut self) { if self.setting(SHOWN, 0.0) { self.open_graph(); } }

    pub(super) fn toggle_graph(&mut self) {
        if self.panel(Kind::Graph).is_some() { self.close_graph(); } else { self.open_graph(); }
    }

    fn open_graph(&mut self) {
        self.state.remember("General", SHOWN, "1");
        let size = |key, default: i32, least: i32| (self.state.settings.number("General", key, default as f64) as i32).clamp(least, 8000);
        let size = (size("Graph Window Width", DEFAULT_SIZE.0, 600), size("Graph Window Height", DEFAULT_SIZE.1, 250));
        self.open_panel(Kind::Graph, "", size, |a, p| {
            let t = |n: u16| if n == 0 { "" } else { a.texts.get(n) };
            let area = (0, 0, 10, 10);
            p.add(PLOT, graph::CLASS, area, 0, 0, Font::Normal, "", "");
            for i in [FREQUENCIES, GAINS, PREAMP, BASS, INVERSE, FLIP] {
                p.check(SWITCHES + i as u16, 0, 0, t(SWITCH_TEXTS[i]), t(SWITCH_TEXTS[i] + 2), false);
            }
            for (i, (text, hint, more)) in FIELD_TEXTS.into_iter().enumerate() {
                let (id, n) = (i as u16, i);
                let hint = if more == 0 { t(hint).to_string() } else { format!("{}\r\n{}", t(hint), t(more)) };
                p.edit(FIELDS + id, 0, 0, 55, "", &hint);
                let range = match n { VEIL => (0, 95), MOVE_X | MOVE_Y => (-999, 999), SIZE_X | SIZE_Y => (1, 9999), _ => (0, 0) };
                p.spin(SPINS + id, FIELDS + id, matches!(n, MOVE_X | SIZE_X), range);
                if text != 0 { p.label(TEXTS + id, 0, 0, 0, t(text)); }
            }
            p.button(SETTINGS, 0, 0, 88, t(3480), t(3482));
            p.button(graph_id::HELP, 0, 0, 88, t(3470), t(3472));
            p.button(IMPORT, 0, 0, 88, t(3500), t(3502));
            p.button(CLEAR, 0, 0, 88, t(3590), t(3592));
            p.button(PICTURE, 0, 0, 88, t(3560), t(3562));
            p.button(2, 0, 0, 88, t(3490), t(3492));
            let least = arrange(p, size);
            if least > size.0 { p.widen(least); }
        });
        self.fill_graph();
        self.update_graph();
    }

    pub(super) fn close_graph(&mut self) {
        self.state.remember("General", SHOWN, "0");
        self.close_panel(Kind::Graph);
    }

    /// The window is about to go.
    pub(super) fn graph_closed(&mut self) {
        for kind in [Kind::GraphSettings, Kind::GraphSelect, Kind::GraphSave] { self.close_panel(kind); }
        for key in ["Graph Window Width", "Graph Window Height"] {
            let v = self.state.settings.string("General", key);
            if !v.is_empty() { self.state.remember("General", key, &v); }
        }
        self.graph.drag = None;
        self.choose_handles(None);
    }

    /// Shows the settings in both windows.
    pub(super) fn fill_graph(&self) {
        let s = &self.graph.settings;
        let check = |p: &Panel, i: usize| { win::send(p.item(SWITCHES + i as u16), BM_SETCHECK, s.on[i] as usize, 0); };
        if let Some(p) = self.panel(Kind::Graph) {
            for i in 0..GRID { check(p, i); }
            let limit = self.graph_limit();
            let ranges = [(1.0, limit - s.n[MEASURE_OFFSET]), (-limit, limit - s.n[MEASURE_RANGE])];
            for (i, (low, high)) in ranges.into_iter().enumerate() { win::send(p.item(SPINS + i as u16), UDM_SETRANGE32, low as i32 as usize, high as i32 as isize); }
            let (measured, picture) = (self.graph.measurement.is_some(), self.graph.overlay.is_some());
            for (i, v) in s.n[..FIELD_TEXTS.len()].iter().enumerate() {
                p.set(FIELDS + i as u16, &short(v * factor(i)));
                for id in [FIELDS, SPINS, TEXTS] { p.enable(id + i as u16, if i < VEIL { measured } else { picture }); }
            }
            p.enable(SWITCHES + INVERSE as u16, measured);
            p.enable(SWITCHES + FLIP as u16, picture);
            p.enable(CLEAR, measured || picture);
        }
        if let Some(p) = self.panel(Kind::GraphSettings) {
            check(p, GRID);
            for (n, (i, low, _, _)) in LIST_VALUES.into_iter().enumerate() { p.choose(LISTS + n as u16, ((s.n[i] / step(i)).round() as i32 - low).max(0) as usize); }
            let (low, high) = s.span();
            for (id, v) in [(LOW, low.round()), (HIGH, high.round()), (DELTAS, s.n[GAIN_DELTA]), (DELTAS + 1, s.n[FREQUENCY_DELTA]), (DELTAS + 2, s.quality_delta)] { p.set(id, &num::text(v)); }
        }
    }

    /// The highest gain in the graph.
    fn graph_limit(&self) -> f64 { self.state.limits.gain + self.graph.settings.n[LIMIT] }

    /// Whether the gain of a slider counts. Peace also moves those of filters that are switched off.
    fn moves(&self, band: usize) -> bool { let s = self.state.speaker(); s.graphic_eq || s.bands[band].filter.spec().1 }

    fn scene(&self) -> Scene {
        let (s, settings) = (self.state.speaker(), self.graph.settings.clone());
        let mut bands = s.bands[..self.state.shown].to_vec();
        let mut base = if settings.on[PREAMP] { s.preamp } else { 0.0 };
        let shift = base;
        let handles = bands.iter().enumerate().filter(|(_, b)| b.freq > 0.0).map(|(i, b)| {
            let has_gain = self.moves(i);
            Handle { band: i, freq: b.freq, gain: if has_gain { b.gain } else { 0.0 } + shift, has_gain, chosen: self.graph.chosen.contains(&i) }
        }).collect();
        if settings.on[BASS] && !s.graphic_eq {
            let e = &self.state.config.effects;
            let knob = |freq, gain, filter| Band { freq, gain, q: 1.0, filter, disabled: false };
            // Bass that only the subwoofer plays is not heard on the other speakers.
            if e.bass_target == 0.0 || s.targets.contains("SUB") {
                bands.push(knob(e.bass_freq, e.bass_gain, Filter::LowShelf));
                // What Peace takes away so nothing gets too loud.
                base += -0.4 * e.bass_gain - 0.2 * e.treble_gain;
            }
            bands.push(knob(e.treble_freq, e.treble_gain, Filter::HighShelf));
        }
        let (name, rate) = self.playing();
        Scene {
            limit: self.graph_limit(), graphic: s.graphic_eq, base, rate, handles, bands, dragging: matches!(self.graph.drag, Some(Drag::Handles { moved: true, .. })),
            off: if self.state.on { "" } else { self.texts.get(3403) }, device: format!("{name}{}{}kHz", if name.is_empty() { "" } else { " - " }, num::text(rate / 1000.0)),
            measurement: self.graph.measurement.clone(), overlay: self.graph.overlay.clone(), results: None, settings,
        }
    }

    pub(super) fn update_graph(&self) {
        let Some(p) = self.panel(Kind::Graph) else { return };
        win::set_text(p.hwnd, &format!("{} - {} {}", self.texts.get(3400), self.texts.get(3402), self.state.speaker().name));
        graph::show(p.item(PLOT), self.scene());
    }

    // ------------------------------------------------------------ choosing and moving

    /// Chooses only this slider, or none. Its fields in the main window get the colour of its dot.
    pub(super) fn choose_handles(&mut self, band: Option<usize>) {
        self.graph.chosen = band.into_iter().collect();
        self.mark(band);
    }

    fn mark(&mut self, last: Option<usize>) {
        let on = self.graph.settings.on;
        let fields = last.map_or([0; 2], |i| [if on[GAINS] && self.moves(i) { band(i, id::GAIN) } else { 0 }, if on[FREQUENCIES] { band(i, id::FREQ) } else { 0 }]);
        self.graph.last = last.filter(|_| fields != [0; 2]);
        if let Some(i) = self.graph.last { self.select_band(Some(i)); }
        let (old, _) = MARKED.replace((fields, self.graph.settings.colors[CHOSEN] as u32));
        for h in old.into_iter().chain(fields).filter(|f| *f != 0).filter_map(|f| self.item(f)) {
            // SAFETY: plain window call.
            unsafe { let _ = InvalidateRect(Some(h), None, true); }
        }
    }

    fn press_graph(&mut self, at: (i32, i32)) {
        let Some(plot) = self.plot() else { return };
        self.finish_edit();
        if let Some(band) = graph::hit(plot, at) {
            let added = self.graph.chosen.insert(band);
            let s = self.state.speaker();
            let from = self.graph.chosen.iter().map(|i| (*i, s.bands[*i].freq, s.bands[*i].gain)).collect();
            self.graph.drag = Some(Drag::Handles { at, band, added, moved: false, from });
            self.mark(Some(band));
        } else {
            self.choose_handles(None);
            let inside = graph::frame(plot).is_some_and(|f| f.holds(at.0 as f64, at.1 as f64));
            let n = &self.graph.settings.n;
            if inside && self.graph.overlay.is_some() { self.graph.drag = Some(Drag::Picture { at, from: [n[MOVE_X], n[MOVE_Y], n[SIZE_X], n[SIZE_Y]] }); }
        }
        self.update_graph();
    }

    fn drag_graph(&mut self) {
        let Some(plot) = self.plot() else { return };
        let (now, Some(frame)) = (graph::mouse(plot), graph::frame(plot)) else { return };
        let (on, limits, low) = (self.graph.settings.on, self.state.limits, self.graph.settings.span().0.round());
        match &mut self.graph.drag {
            Some(Drag::Handles { at, moved, from, .. }) => {
                let (dx, dy) = ((now.0 - at.0) as f64, (now.1 - at.1) as f64);
                if dx == 0.0 && dy == 0.0 && !*moved { return; }
                *moved = true;
                let from = from.clone();
                for (i, freq, gain) in &from {
                    let has_gain = self.moves(*i);
                    let b = &mut self.state.current().bands[*i];
                    if on[GAINS] && has_gain { b.gain = ((gain + frame.gain_per(dy)) * 100.0).round() / 100.0; b.gain = b.gain.clamp(-limits.gain, limits.gain); }
                    if on[FREQUENCIES] && dx != 0.0 { b.freq = frame.freq_at(frame.x_of(*freq) + dx).round().clamp(low, limits.max_freq); } else { b.freq = *freq; }
                }
                self.state.edited();
                for (i, ..) in from { self.fill_band(i); }
                self.changed();
            }
            Some(Drag::Picture { at, from }) => {
                let (w, h) = frame.size();
                let by = [(now.0 - at.0) as f64 / w, (now.1 - at.1) as f64 / h].map(|v| (v * 1000.0).round() / 1000.0);
                let from = *from;
                if win::pressed(VK_SHIFT) { self.move_picture([from[0] + by[0], from[1] + by[1], from[2], from[3]]); }
                else if win::pressed(VK_CONTROL) { self.move_picture([from[0], from[1], from[2] + by[0], from[3] + by[1]]); }
            }
            None => {}
        }
    }

    pub fn move_picture(&mut self, [x, y, w, h]: [f64; 4]) {
        let n = &mut self.graph.settings.n;
        (n[MOVE_X], n[MOVE_Y], n[SIZE_X], n[SIZE_Y]) = (x.clamp(-9.99, 9.99), y.clamp(-9.99, 9.99), w.clamp(0.01, 99.99), h.clamp(0.01, 99.99));
        self.fill_graph();
        self.update_graph();
    }

    fn release_graph(&mut self) {
        match self.graph.drag.take() {
            Some(Drag::Handles { band, added, moved: false, .. }) => {
                // Another click takes a slider out of the choice.
                if !added {
                    self.graph.chosen.remove(&band);
                    let next = self.graph.chosen.last().copied();
                    self.mark(next);
                }
                self.update_graph();
            }
            Some(Drag::Handles { from, .. }) => {
                let on = self.graph.settings.on;
                for (i, ..) in from {
                    let gain = self.state.speaker().bands[i].gain;
                    if on[GAINS] && self.moves(i) { self.state.set_gain(i, gain, true); }
                    self.fill_band(i);
                }
                self.changed();
            }
            Some(Drag::Picture { from, .. }) => {
                let mut before = self.graph.settings.clone();
                (before.n[MOVE_X], before.n[MOVE_Y], before.n[SIZE_X], before.n[SIZE_Y]) = from.into();
                self.store_graph(&before);
            }
            None => {}
        }
    }

    /// Changes all chosen sliders at once.
    fn move_chosen(&mut self, change: impl Fn(&mut Band)) {
        for i in self.graph.chosen.clone() {
            change(&mut self.state.current().bands[i]);
            self.fill_band(i);
        }
        self.state.edited();
        self.changed();
    }

    fn add_gain(&mut self, step: f64) {
        let limit = self.state.limits.gain;
        let chosen: Vec<usize> = self.graph.chosen.iter().copied().filter(|i| self.moves(*i)).collect();
        for i in chosen {
            let b = &mut self.state.current().bands[i];
            b.gain = (b.gain + step).clamp(-limit, limit);
            self.fill_band(i);
        }
        self.state.edited();
        self.changed();
    }

    /// Orders of cascaded filters are even; everything else is changed by a factor.
    fn change_quality(&mut self, up: bool, factor: f64) {
        let Some(i) = self.graph.last else { return };
        let b = &mut self.state.current().bands[i];
        let by = if up { factor } else { 1.0 / factor };
        let new = if b.filter.is_cascade() { b.q + if up { 2.0 } else { -2.0 } } else { let new = (b.q * by * 100.0).round() / 100.0; if new == b.q { b.q + if up { 0.01 } else { -0.01 } } else { new }.clamp(0.01, 100.0) };
        b.q = edit::quality(b.filter, new);
        self.state.edited();
        self.fill_band(i);
        self.changed();
    }

    /// Keys while the graph window is in front; `true` when used.
    pub(super) fn graph_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let (shift, control) = (win::pressed(VK_SHIFT), win::pressed(VK_CONTROL));
        // SAFETY: plain window call.
        let typing = skin::class(unsafe { GetFocus() }).eq_ignore_ascii_case("edit");
        let (on, s) = (self.graph.settings.on, &self.graph.settings);
        let (gain, freq, quality) = (s.n[GAIN_DELTA], s.n[FREQUENCY_DELTA] / 100.0, 1.0 + s.quality_delta / 100.0);
        let ((low, high), most) = (s.span(), self.state.limits.max_freq);
        match key {
            VK_F if control && self.spoken => self.switch_graph(FREQUENCIES),
            VK_G if control && self.spoken => self.switch_graph(GAINS),
            VK_S if control && self.spoken => self.open_graph_select(),
            VK_D if control && self.spoken => { self.choose_handles(None); self.update_graph() }
            VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT if typing => return false,
            VK_UP | VK_DOWN if self.graph.last.is_none() || !shift && !on[GAINS] => {}
            VK_UP | VK_DOWN if shift => self.change_quality(key == VK_UP, quality),
            VK_UP | VK_DOWN => self.add_gain(if key == VK_UP { gain } else { -gain }),
            VK_LEFT | VK_RIGHT if self.graph.last.is_none() || !on[FREQUENCIES] => {}
            // At least 1 Hz.
            VK_LEFT => self.move_chosen(|b| b.freq = (b.freq * 10f64.powf(-freq)).min(b.freq - 1.0).max(low).round()),
            VK_RIGHT => self.move_chosen(|b| b.freq = (b.freq * 10f64.powf(freq)).max(b.freq + 1.0).min(high - 1.0).round().min(most)),
            _ => return false,
        }
        true
    }

    /// Asks for the number of a slider, for those who do not use the mouse.
    fn open_graph_select(&mut self) {
        self.open_panel(Kind::GraphSelect, "", (100, 25), |_, p| { p.edit(NUMBER, 2, 2, 96, "", ""); });
        // SAFETY: plain window call.
        if let Some(p) = self.panel(Kind::GraphSelect) { unsafe { let _ = SetFocus(Some(p.item(NUMBER))); } }
    }

    fn graph_hint(&self, band: isize) {
        let Some(plot) = self.plot() else { return };
        let Ok(i) = usize::try_from(band) else { return graph::tip(plot, "") };
        let b = &self.state.speaker().bands[i];
        let filter = self.texts.get(if b.disabled { 3198 } else { 3200 + b.filter as u16 });
        graph::tip(plot, &format!("{} {filter}\r\n{}", self.texts.with(3405, &(i + 1).to_string()), self.texts.get(3407)));
    }

    // ------------------------------------------------------------ settings

    fn store_graph(&mut self, before: &Settings) {
        let look = skin::look();
        for ((key, value, color), (_, old, _)) in self.graph.settings.entries().into_iter().zip(before.entries()) {
            if value == old { continue; }
            if !color || !look.has_graph() { self.state.remember(Settings::section(), key, &value); }
            else if self.state.allowed() { if let Err(e) = look.set_graph(Settings::section(), key, &value) { return self.tell(&e.to_string()); } }
        }
    }

    fn change_graph(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.graph.settings.clone();
        change(&mut self.graph.settings);
        self.store_graph(&before);
        self.fill_graph();
        self.mark(self.graph.last);
        self.update_graph();
    }

    fn switch_graph(&mut self, i: usize) {
        self.change_graph(|s| s.on[i] = !s.on[i]);
        if i == FLIP { if let Some(o) = &self.graph.overlay { o.flip(); } }
    }

    /// Takes over what is in one of the seven fields.
    fn take_field(&mut self, i: usize) {
        let Some(p) = self.panel(Kind::Graph) else { return };
        let typed = p.text(FIELDS + i as u16);
        let (limit, n) = (self.graph_limit(), &self.graph.settings.n);
        if short(n[i] * factor(i)) == typed { return; }
        let v = num::parse(&typed.trim().replace(',', "."));
        let v = match i {
            MEASURE_RANGE => v.min(limit - n[MEASURE_OFFSET]).max(1.0),
            MEASURE_OFFSET => v.max(-limit).min(limit - n[MEASURE_RANGE]),
            VEIL => v.clamp(0.0, 95.0),
            MOVE_X | MOVE_Y => v.clamp(-999.0, 999.0),
            _ => v.clamp(1.0, 9999.0),
        };
        self.change_graph(|s| s.n[i] = v / factor(i));
    }

    pub fn open_graph_settings(&mut self) {
        if self.panel(Kind::GraphSettings).is_some() { return self.close_panel(Kind::GraphSettings); }
        self.open_panel(Kind::GraphSettings, self.texts.get(3700), (450, 580), |a, p| a.build_graph_settings(p));
        self.fill_graph();
        if skin::look().has_graph() { self.tell(self.texts.get(3702)); }
    }

    fn build_graph_settings(&self, p: &Panel) {
        const H: i32 = 580;
        const ROW: i32 = 30;
        let t = |n: u16| self.texts.get(n);
        let widest = |texts: &[u16]| texts.iter().map(|n| p.width(t(*n))).max().unwrap_or(0);
        let button = widest(&COLOR_TEXTS.map(|c| c.1)).max(widest(&[3770])).max(150);
        let x = (M + widest(&[3790, 3800, 3810, 3820, 3830, 3840, 3850, 3860, 3870, 3930, 3935, 3940]) + 5).max(190);
        // A list, the unit behind it and the next list.
        let next = |x: i32, w: i32, unit: u16| x + w + 5 + p.width(t(unit)) + 3;
        let steps = next(next(next(x, 40, 3791), 40, 3791), 40, 3791);
        let width = steps.max(2 * M + 2 * button + M).max(x + 250 + M).max(450);
        p.widen(width);
        let right = width - M - button;
        for (n, (i, text, hint)) in COLOR_TEXTS.into_iter().enumerate() {
            let (x, row) = if n < 5 { (M, n) } else { (right, n - 5) };
            p.button(COLORS + i as u16, x, 5 + ROW * row as i32, button, t(text), t(hint));
        }
        p.button(RESET, right, 5 + 4 * ROW, button, t(3770), t(3772));
        p.check(SWITCHES + GRID as u16, M, 158, t(3780), t(3782), false);
        let list = |n: usize, x: i32, y: i32, w: i32, unit: u16| {
            let (i, low, high, hint) = LIST_VALUES[n];
            let lines: Vec<String> = (low..=high).map(|v| match i {
                LIMIT => match v { 0 => t(3833).into(), v => format!("{}{:+}", t(3833), 5 * v) },
                SET => t(3862 + v as u16).into(),
                _ => v.to_string(),
            }).collect();
            p.combo(LISTS + n as u16, x, y, w, &lines.iter().map(String::as_str).collect::<Vec<_>>(), 0, t(hint));
            if unit != 0 { p.label(0, x + w + 5, y + 3, 0, t(unit)); }
        };
        let label = |row: i32, text: u16| p.label(0, M, 188 + ROW * row, 0, t(text));
        let y = |row: i32| 185 + ROW * row;
        label(0, 3790);
        let (second, third) = (next(x, 40, 3791), next(next(x, 40, 3791), 40, 3791));
        for (n, x) in [x, second, third].into_iter().enumerate() { list(n, x, y(0), 40, 3791); }
        label(1, 3800);
        list(3, x, y(1), 50, 3801);
        list(4, next(x, 50, 3801), y(1), 50, 3801);
        for (row, n, w, text, unit) in [(2, 5, 50, 3810, 3811), (3, 6, 50, 3820, 3821), (4, 7, 150, 3830, 3831), (5, 8, 150, 3840, 3841), (6, 9, 150, 3850, 3851)] {
            label(row, text);
            list(n, x, y(row), w, unit);
        }
        label(7, 3860);
        list(10, x, y(7), width - x - M, 0);
        win::send(p.item(LISTS + 10), CB_SETDROPPEDWIDTH, 300, 0);
        label(8, 3870);
        p.edit(LOW, x, y(8), 50, "", t(3872));
        p.label(0, x + 55, y(8) + 3, 0, t(3871));
        let high = x + 55 + p.width(t(3871)) + 10;
        p.edit(HIGH, high, y(8), 50, "", t(3873));
        p.label(0, high + 55, y(8) + 3, 0, t(3871));
        for (n, text, unit) in [(0, 3930, "dB"), (1, 3935, ""), (2, 3940, "%")] {
            label(9 + n as i32, text);
            p.edit(DELTAS + n, x, y(9 + n as i32), 50, "", t(text + 1));
            if !unit.is_empty() { p.label(0, x + 55, y(9 + n as i32) + 3, 0, unit); }
        }
        let close = p.width(t(3900)).max(88);
        p.button(graph_id::HELP, M, H - 30, p.width(t(3920)).max(88), t(3920), t(3922));
        p.button(2, width - M - close, H - 30, close, t(3900), t(3902));
    }

    fn graph_settings_event(&mut self, e: Event) {
        const CHOSEN_LINE: u16 = CBN_SELCHANGE as u16;
        const LEFT: u16 = EN_KILLFOCUS as u16;
        let Some(p) = self.panel(Kind::GraphSettings) else { return };
        let value = |id| num::parse(&p.text(id).trim().replace(',', "."));
        match (e.id, e.code) {
            (id, 0) if (COLORS..COLORS + 9).contains(&id) => {
                let i = (id - COLORS) as usize;
                let now = self.graph.settings.colors[i];
                if let Some(c) = self.choose_color(if now == -1 { skin::look().back_color() } else { now as u32 }) { self.change_graph(|s| s.colors[i] = c as i32); }
            }
            (RESET, 0) => self.change_graph(Settings::default_colors),
            (id, 0) if id == SWITCHES + GRID as u16 => self.switch_graph(GRID),
            (id, CHOSEN_LINE) if (LISTS..LISTS + 11).contains(&id) => {
                let (i, low, _, _) = LIST_VALUES[(id - LISTS) as usize];
                let v = (p.chosen(id) as i32 + low) as f64 * step(i);
                let most = self.state.limits.gain;
                self.change_graph(|s| {
                    s.n[i] = if i == LIMIT { v.max(5.0 - most) } else { v };
                    let limit = most + s.n[LIMIT];
                    s.n[MEASURE_RANGE] = s.n[MEASURE_RANGE].min(limit - s.n[MEASURE_OFFSET]).max(1.0);
                    s.n[MEASURE_OFFSET] = s.n[MEASURE_OFFSET].max(-limit).min(limit - s.n[MEASURE_RANGE]);
                });
            }
            (LOW | HIGH, LEFT) => {
                let (a, b) = (value(LOW).clamp(1.0, 96_000.0), value(HIGH).clamp(1.0, 96_000.0));
                let (low, high) = (a.min(b), a.max(b).max(a.min(b) + 100.0));
                let (before, after) = (self.graph.settings.span(), (low, high));
                if (before.0.round(), before.1.round()) != after { self.change_graph(|s| (s.n[START], s.n[RANGE]) = (low.log10(), high.log10() - low.log10())); } else { self.fill_graph(); }
            }
            (id, LEFT) if (DELTAS..DELTAS + 3).contains(&id) => {
                let v = value(id).min(99.99);
                self.change_graph(|s| match id - DELTAS { 0 => s.n[GAIN_DELTA] = v.max(0.01), 1 => s.n[FREQUENCY_DELTA] = v.max(0.01), _ => s.quality_delta = v.max(0.1) });
            }
            (graph_id::HELP, 0) => self.help("graphsettings.htm"),
            _ => {}
        }
    }

    // ------------------------------------------------------------ measurement, picture, saving

    fn import_measurement(&mut self) {
        let title = self.texts.get(3503);
        let Some(file) = self.choose_a_file(title, "Room EQ Wizard (*.txt)\0*.txt\0*.*\0*.*\0") else { return };
        match std::fs::read(&file).ok().and_then(|b| Measurement::read(&peace_core::ini::decode(&b))) {
            Some(m) => self.graph.measurement = Some(Rc::new(m)),
            None => return self.tell(&self.texts.with(3504, &file.display().to_string())),
        }
        self.fill_graph();
        self.update_graph();
    }

    fn import_picture(&mut self) {
        let filter = format!("{0} (*.png, *.jpg, *.bmp, *.gif, *.{1})\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.{1}\0*.*\0*.*\0", self.texts.get(3563), graph::CURVE_FILE);
        let Some(file) = self.choose_a_file(self.texts.get(3562), &filter) else { return };
        if !self.open_picture(&file) { self.tell(&format!("{}: {}", file.display(), self.texts.own("This is no picture.", "Это не картинка."))); }
    }

    /// A saved curve knows its frequencies and gains and lies exactly over the ones of this graph.
    pub fn open_picture(&mut self, file: &Path) -> bool {
        let Some(o) = Overlay::open(file) else { return false };
        let limit = self.graph_limit();
        if file.extension().is_some_and(|e| e.eq_ignore_ascii_case(graph::CURVE_FILE)) {
            let (low, high, gains) = (o.tag("MinFreq"), o.tag("MaxFreq"), o.tag("GainRange"));
            self.change_graph(|s| {
                s.on[FLIP] = false;
                (s.n[VEIL], s.n[MOVE_X], s.n[MOVE_Y], s.n[SIZE_X], s.n[SIZE_Y]) = (0.0, 0.0, 0.0, 1.0, 1.0);
                if let Some(g) = gains.filter(|g| *g > 0.0) { (s.n[SIZE_Y], s.n[MOVE_Y]) = (g / limit, (1.0 - g / limit) / 2.0); }
                let own = (s.span().0.round(), s.span().1.round());
                if let (Some(a), Some(b)) = (low, high) {
                    if a > 0.0 && b > a && (a, b) != own { (s.n[SIZE_X], s.n[MOVE_X]) = ((b.log10() - a.log10()) / s.n[RANGE], (a.log10() - s.n[START]) / s.n[RANGE]); }
                }
            });
        } else if self.graph.settings.on[FLIP] { o.flip(); }
        self.graph.overlay = Some(Rc::new(o));
        self.fill_graph();
        self.update_graph();
        true
    }

    /// Asks what to save.
    pub fn open_graph_save(&mut self) {
        self.open_panel(Kind::GraphSave, self.texts.get(3450), (400, 160), |a, p| {
            const M: i32 = 15;
            let t = |n: u16| a.texts.get(n);
            p.widen((p.width(t(3451)) + 2 * M).max(400));
            p.label(0, M, M, 0, t(3451));
            p.radio(WHOLE, M + 20, M + 20, t(3453), "", true, true);
            p.radio(ONLY_CURVE, M + 20, M + 40, t(3454), "", false, false);
            p.check(WITH_PICTURE, M, M + 68, t(3456), "", false);
            p.enable(WITH_PICTURE, a.graph.overlay.is_some() && a.hearing.is_none());
            let w = p.width(t(3460)).max(88);
            p.button(SAVE_BUTTON, M, 160 - 25 - M, w, t(3460), "");
            p.button(2, 2 * M + w, 160 - 25 - M, p.width(t(3465)).max(88), t(3465), "");
        });
    }

    fn save_graph(&mut self) {
        let (Some(p), Some(plot)) = (self.panel(Kind::GraphSave), self.hearing_plot().or(self.plot())) else { return };
        let (whole, picture) = (p.checked(WHOLE), p.checked(WITH_PICTURE));
        // The frequencies of a straight curve would be taken for logarithms later.
        if !whole && self.graph.settings.linear() { return self.tell(self.texts.get(3455)); }
        self.close_panel(Kind::GraphSave);
        self.save_picture(plot, whole, picture);
    }

    /// Saves a graph, or only its curve, under the next free name.
    pub(super) fn save_picture(&mut self, plot: HWND, whole: bool, picture: bool) {
        let what = if whole { self.texts.get(3453).to_string() } else { format!("{} {}", self.texts.get(3453), self.texts.get(3454)) };
        let plain = |s: &str| s.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect::<String>();
        let of = if self.hearing.is_some() { self.texts.get(6511).to_string() } else { format!("{} {}", self.texts.get(3402), self.state.speaker().name) };
        let name = plain(&format!("{what} - {of} - "));
        let folder = if self.answers.is_some() { self.state.store.dir.clone() } else { crate::log::path().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default() }.join(format!("{SHORT} graph saves"));
        let ending = if whole { "png" } else { graph::CURVE_FILE };
        let file = (1..).map(|n| folder.join(format!("{name}{n:03}.{ending}"))).find(|f| !f.exists()).unwrap_or_default();
        let saved = std::fs::create_dir_all(&folder).and_then(|_| graph::save_shown(plot, whole, picture, &file));
        match saved { Ok(()) => self.tell(&self.texts.with(3452, &file.display().to_string())), Err(e) => self.tell(&format!("{}: {e}", file.display())) }
    }

    // ------------------------------------------------------------ events

    pub(super) fn graph_event(&mut self, e: Event) {
        const LEFT: u16 = EN_KILLFOCUS as u16;
        let at = (e.value as i16 as i32, (e.value >> 16) as i16 as i32);
        match (e.kind, e.id, e.code) {
            (Kind::GraphSettings, ..) => self.graph_settings_event(e),
            (Kind::GraphSelect, NUMBER, LEFT) => {
                let n = self.panel(Kind::GraphSelect).map_or(0.0, |p| num::parse(&p.text(NUMBER))) as usize;
                self.close_panel(Kind::GraphSelect);
                if (1..=self.state.shown).contains(&n) { self.choose_handles(Some(n - 1)); self.update_graph(); }
            }
            (Kind::GraphSave, SAVE_BUTTON, 0) => self.save_graph(),
            (Kind::GraphSelect | Kind::GraphSave, ..) => {}
            (_, _, RESIZED) => {
                let Some(p) = self.panel(Kind::Graph) else { return };
                let (w, h) = (e.value as u16 as i32, (e.value >> 16) as u16 as i32);
                if w == 0 || h == 0 { return; }
                arrange(p, (w, h));
                for (key, v) in [("Graph Window Width", w), ("Graph Window Height", h)] { self.state.settings.set("General", key, &v.to_string()); }
            }
            (_, PLOT, PRESS) => self.press_graph(at),
            (_, PLOT, MOVE) => self.drag_graph(),
            (_, PLOT, RELEASE) => { self.drag_graph(); self.release_graph() }
            (_, PLOT, RIGHT) => if let Some(i) = self.plot().and_then(|h| graph::hit(h, at)) {
                self.graph.chosen.insert(i);
                self.mark(Some(i));
                self.state.set_gain(i, 0.0, false);
                self.fill_band(i);
                self.changed();
            },
            (_, PLOT, ROLL) => if self.graph.last.is_some() { self.add_gain(self.wheel * e.value as f64 / WHEEL_DELTA as f64) },
            (_, PLOT, ROLL_QUALITY) => self.change_quality(e.value > 0, 1.1),
            (_, PLOT, HOVER) => self.graph_hint(e.value),
            (_, PLOT, SAVE) => self.open_graph_save(),
            (_, id, 0) if (SWITCHES..SWITCHES + GRID as u16).contains(&id) => self.switch_graph((id - SWITCHES) as usize),
            (_, id, LEFT) if (FIELDS..FIELDS + 7).contains(&id) => self.take_field((id - FIELDS) as usize),
            (_, id, SCROLL) if (SPINS..SPINS + 7).contains(&id) => self.take_field((id - SPINS) as usize),
            (_, SETTINGS, 0) => self.open_graph_settings(),
            (_, graph_id::HELP, 0) => self.help("graph.htm"),
            (_, IMPORT, 0) => self.import_measurement(),
            (_, PICTURE, 0) => self.import_picture(),
            (_, CLEAR, 0) => {
                (self.graph.measurement, self.graph.overlay) = (None, None);
                self.fill_graph();
                self.update_graph();
            }
            _ => {}
        }
    }
}

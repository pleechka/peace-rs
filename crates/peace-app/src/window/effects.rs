//! The effects panel and the windows that open from it.
use super::*;
use crate::{knob::{self, Kind as Knob}, panel::{self, Event, Kind, Panel, Row, Spot, KNOB, SCROLL}};
use peace_core::{model::{Config, Effects, Surround}, routing::{self, CHANNELS}};

macro_rules! ids { ($($n:ident)*) => { ids!(@ 100u16; $($n)*); }; (@ $v:expr; $n:ident $($r:ident)*) => { pub const $n: u16 = $v; ids!(@ $v + 1; $($r)*); }; (@ $v:expr;) => {}; }

/// Controls of these windows. The knobs come first.
#[allow(dead_code)]
pub mod effect_id {
    ids! {
        WHEN REVERSE SWAP BALANCE BALANCE_AMP SPATIAL SPATIAL_SETUP BASS BASS_FREQ BASS_TARGET TREBLE TREBLE_FREQ DAMPEN_LEFT DAMPEN_RIGHT
        UPMIX UPMIX_WAY DOWNMIX DOWNMIX_WAY DELAY DELAY_STEREO DELAY_SPATIAL CROSSFEED CROSSFEED_FILTER FAKE FAKE_DELAY FAKE_FREQ WIDENING EXPANDER ECHO ECHO_DELAY STAGE
        SURROUND_ON SURROUND_WAY FRONT_DELAY SUB_DELAY PRESERVER FRONT_WIDTH SIDE_WIDTH REAR_WIDTH
        FILL_ON FILL_WAY FILL_BASS FRONT_REAR LEFT_RIGHT
        BALANCE_ROW BASS_ROW TREBLE_ROW MUTING DETAILS CLEAR HELP SURROUND FILL SETTINGS RESET CLOSE SAVE APPLY FILL_TYPE FILL_TYPE_LABEL BASS_START TREBLE_START
    }
    pub const SITE: u16 = 90;
    pub const TABLE: u16 = 300;
    pub const MUTE: u16 = 380;
    /// 3 groups of 8 sliders, their fields and titles.
    pub const DELAYS: u16 = 400;
    pub const DELAY_FIELDS: u16 = 430;
    pub const DELAY_TITLES: u16 = 460;
}
use effect_id::*;

const MARK: &str = "@@";
const SITE_URL: PCWSTR = w!("https://sourceforge.net/projects/stereo-to-7-1-converter");
const DELAY_MAX: f64 = 20.0;
const DELAY_BANDS: [&str; 9] = ["65", "125", "250", "500", "1000", "2000", "4000", "8000", ""];

/// The switch positions of up- and downmix are in another order in the file.
fn swapped(v: f64) -> f64 { match v as i32 { 1 => 2.0, 2 => 1.0, _ => 0.0 } }

/// Where a knob keeps its value, and how that becomes the shown one: factor and offset.
fn slot(c: &mut Config, knob: u16) -> Option<(&mut f64, f64, f64)> {
    let (e, s, u) = (&mut c.effects, &mut c.surround, &mut c.upmix);
    let plain = |v| Some((v, 1.0, 0.0));
    match knob {
        WHEN => plain(&mut e.effects_when),
        REVERSE => plain(&mut e.reverse),
        SWAP => plain(&mut e.swap_speakers),
        BALANCE => Some((&mut e.stereo_balance, 2.0, 0.0)),
        BALANCE_AMP => plain(&mut e.stereo_amplifying),
        SPATIAL => Some((&mut e.spatial_balance, 2.0, 0.0)),
        SPATIAL_SETUP => plain(&mut e.spatial_setup),
        BASS => plain(&mut e.bass_gain),
        BASS_FREQ => plain(&mut e.bass_freq),
        BASS_TARGET => plain(&mut e.bass_target),
        TREBLE => plain(&mut e.treble_gain),
        TREBLE_FREQ => plain(&mut e.treble_freq),
        DAMPEN_LEFT => plain(&mut e.dampen_left),
        DAMPEN_RIGHT => plain(&mut e.dampen_right),
        UPMIX_WAY => plain(&mut e.upmix_way),
        DOWNMIX_WAY => plain(&mut e.downmix_way),
        DELAY => plain(&mut e.channels_delay),
        DELAY_STEREO => Some((&mut e.stereo_shift, 1000.0, 0.0)),
        DELAY_SPATIAL => Some((&mut e.spatial_shift, 1000.0, 0.0)),
        CROSSFEED => Some((&mut e.crossfeed, 2.0, -1.0)),
        CROSSFEED_FILTER => plain(&mut e.crossfeed_simulation),
        FAKE => plain(&mut e.fake_stereo),
        FAKE_DELAY => plain(&mut e.fake_stereo_delay),
        FAKE_FREQ => plain(&mut e.fake_stereo_freq),
        WIDENING => plain(&mut e.stereo_widening),
        EXPANDER => plain(&mut e.stereo_expanding),
        ECHO => plain(&mut e.echo_count),
        ECHO_DELAY => plain(&mut e.echo_delay),
        STAGE => plain(&mut e.mixing_stage),
        SURROUND_ON => plain(&mut s.on),
        SURROUND_WAY => Some((&mut s.way, -1.0, 1.0)),
        FRONT_DELAY => plain(&mut s.front_delay),
        SUB_DELAY => plain(&mut s.sub_delay),
        PRESERVER => plain(&mut s.bass_freq),
        FRONT_WIDTH | SIDE_WIDTH | REAR_WIDTH => plain(&mut s.width[(knob - FRONT_WIDTH) as usize]),
        FILL_ON => plain(&mut u.on),
        FILL_WAY => plain(&mut u.way),
        FILL_BASS => plain(&mut u.bass_redirect),
        FRONT_REAR => plain(&mut u.front_rear),
        LEFT_RIGHT => plain(&mut u.left_right),
        _ => None,
    }
}

fn shown(c: &mut Config, knob: u16) -> f64 {
    match knob {
        UPMIX => swapped(c.effects.upmix),
        DOWNMIX => if c.effects.downmix_51 == 1.0 { 1.0 } else if c.effects.downmix_71 == 1.0 { 2.0 } else { 0.0 },
        _ => slot(c, knob).map_or(0.0, |(v, factor, offset)| *v * factor + offset),
    }
}

fn store(c: &mut Config, knob: u16, new: f64) {
    match knob {
        UPMIX => c.effects.upmix = swapped(new),
        DOWNMIX => (c.effects.downmix_51, c.effects.downmix_71) = ((new == 1.0) as i32 as f64, (new == 2.0) as i32 as f64),
        _ => if let Some((v, factor, offset)) = slot(c, knob) { *v = ((new - offset) / factor * 1e9).round() / 1e9 },
    }
}

/// Whether a knob has any effect now.
fn usable(c: &Config, knob: u16) -> bool {
    let (e, u) = (&c.effects, &c.upmix);
    match knob {
        BALANCE_AMP => e.stereo_balance != 0.0,
        SPATIAL_SETUP => e.spatial_balance != 0.0,
        BASS_FREQ | BASS_TARGET => e.bass_gain != 0.0,
        TREBLE_FREQ => e.treble_gain != 0.0,
        UPMIX_WAY => e.upmix != 0.0,
        DOWNMIX_WAY => e.downmix_51 != 0.0 || e.downmix_71 != 0.0,
        FAKE_DELAY | FAKE_FREQ => e.fake_stereo != 0.0,
        ECHO_DELAY => e.echo_count != 0.0,
        SURROUND_WAY..=REAR_WIDTH => c.surround.on != 0.0,
        FILL_WAY | FILL_BASS => u.on != 0.0 && u.speakers != -1.0,
        FRONT_REAR | LEFT_RIGHT => u.on != 0.0,
        _ => true,
    }
}

fn delays(s: &mut Surround, group: usize) -> &mut [f64; 8] {
    match group { 0 => &mut s.center_delay, 1 => &mut s.side_delay, _ => &mut s.rear_delay }
}

const GREEN: Knob = Knob::Switch { green: true, three: false };
const GREEN3: Knob = Knob::Switch { green: true, three: true };
const PLAIN: Knob = Knob::Switch { green: false, three: false };
const fn dial(low: f64, high: f64, step: f64) -> Knob { Knob::Dial { low, high, step, angle: 130.0, exponential: false, wheel: 2.0, pixels: 1.0 } }
const SHIFT: Knob = Knob::Dial { low: -1e6, high: 1e6, step: 1.1, angle: 130.0, exponential: true, wheel: 2.0, pixels: 1.0 };

impl App {
    pub(super) fn panel(&self, kind: Kind) -> Option<&Panel> {
        self.panels.iter().find(|p| p.kind == kind)
    }

    /// Shows a window that is open already, or makes a new one.
    pub(super) fn open_panel(&mut self, kind: Kind, title: &str, size: (i32, i32), build: impl FnOnce(&App, &Panel)) {
        if self.panel(kind).is_none() {
            let place = |axis| self.state.settings.number("General", &format!("Window {} {axis} Position", kind.name()), -1.0) as i32;
            let stored = (place("X"), place("Y"));
            let at = if kind == Kind::Slider { let p = win::cursor(); Some((p.x + 16, p.y + 16)) } else if kind.at_mouse() { let p = win::cursor(); Some((p.x + 5, p.y - 5)) } else { (stored != (-1, -1)).then_some(stored) };
            let p = Panel::new(self.hwnd, self.fonts.clone(), crate::panel::Setup { kind, title, size, at, icon: self.icon.0 });
            self.tip_times(p.tips);
            build(self, &p);
            self.panels.push(p);
        }
        if self.answers.is_none() { if let Some(p) = self.panel(kind) { p.show(); } }
    }

    pub fn close_panel(&mut self, kind: Kind) {
        if self.panel(kind).is_none() { return; }
        if kind == Kind::Translate { self.translation_closed(); }
        if kind == Kind::NewVersion { self.stop_download(); }
        if kind == Kind::NoEffect { self.no_effect_closed(); }
        if kind == Kind::Graph { self.graph_closed(); }
        if kind == Kind::AutoEq { self.autoeq_closed(); }
        if kind == Kind::Import { self.importing = None; }
        if kind == Kind::Automation { self.automation_closed(); }
        if kind == Kind::Meters { self.meters_closed(); }
        if kind == Kind::Midi { self.midi_closed(); }
        // Nothing else belongs to the setup.
        if kind == Kind::Setup { self.quit = true; }
        let Some(i) = self.panels.iter().position(|p| p.kind == kind) else { return };
        let p = self.panels.remove(i);
        let r = win::window_rect(p.hwnd);
        if r.left > -32000 && self.answers.is_none() && !kind.name().is_empty() && self.state.settings.number("General", "Save Window Positions", 1.0) != 0.0 {
            for (axis, v) in [("X", r.left), ("Y", r.top)] { self.state.remember("General", &format!("Window {} {axis} Position", kind.name()), &v.to_string()); }
        }
        if kind == Kind::Automation { self.watch_programs(); }
        if kind == Kind::Commands { self.commands_closed(); }
        if kind == Kind::Hearing { drop(p); return self.hearing_closed(); }
        if kind == Kind::Volume { self.volume_closed(p.hwnd); }
        if kind == Kind::Settings { self.close_panel(Kind::SliderKeys); }
        if kind == Kind::Effects { for k in [Kind::Routing, Kind::Surround, Kind::Upmix, Kind::EffectSettings] { self.close_panel(k); } }
        drop(p);
    }

    pub(super) fn panel_event(&mut self, e: Event) {
        match e.kind {
            Kind::Effects | Kind::Surround | Kind::Upmix | Kind::Routing | Kind::EffectSettings => self.effects_event(e),
            Kind::Commands => self.commands_event(e),
            Kind::Predefined | Kind::Shortcut | Kind::Export => self.extras_event(e),
            Kind::TrayVolume | Kind::Volume | Kind::Balance => self.volume_event(e),
            Kind::Hotkey | Kind::Save => self.key_event(e),
            Kind::Automation | Kind::Set => self.automation_event(e),
            Kind::AboutGain => {}
            Kind::Meters | Kind::ForceMute => self.meters_event(e),
            Kind::Midi | Kind::MidiOptions => self.midi_event(e),
            Kind::Setup => self.setup_event(e),
            Kind::NoEffect => self.effect_event(e),
            Kind::Settings | Kind::SliderKeys => self.settings_event(e),
            Kind::Look | Kind::Themes => self.look_event(e),
            Kind::Translate => self.translate_event(e),
            Kind::AutoEq => self.autoeq_event(e),
            Kind::Import => self.import_event(e),
            Kind::Introduction | Kind::Hearing | Kind::UseResult => self.hearing_event(e),
            Kind::Graph | Kind::GraphSettings | Kind::GraphSelect | Kind::GraphSave => self.graph_event(e),
            Kind::Mode | Kind::Updated | Kind::NotInstalled | Kind::NewVersion | Kind::Slider => self.notes_event(e),
        }
    }

    /// Peace's help file, if Peace is there; otherwise this project's page.
    pub(super) fn help(&self, page: &str) {
        let file = self.state.store.dir.join("Peace.chm");
        if self.answers.is_some() { return; }
        if !file.exists() { return self.open(HOME); }
        // SAFETY: the strings outlive the call.
        unsafe { ShellExecuteW(Some(self.hwnd), None, w!("hh.exe"), &HSTRING::from(format!("{}::/{page}", file.display())), None, SW_SHOWNORMAL); }
    }

    /// Moves the knobs of a row apart if texts would touch, and spreads them over a window that had to grow.
    fn place(&self, spots: &mut [Spot], row: &mut Row, (usual, width): (i32, i32)) {
        for (x, _) in row.iter_mut() { *x = *x * width / usual; }
        panel::spread(row, width);
        for (s, (x, _)) in spots.iter_mut().zip(row) { s.at.0 = *x; }
    }

    fn row(&self, spots: &[Spot]) -> Row { spots.iter().map(|s| (s.at.0, s.areas(&self.fonts))).collect() }

    /// The knobs of the effects window, row by row.
    pub fn effect_knobs(&self) -> [Vec<Spot>; 5] {
        let t = |n| if n == 0 { "" } else { self.texts.get(n) };
        let l = &self.state.limits;
        let k = |id, at, kind, default, title: u16, ends: (u16, u16), text| Spot { id, at, kind, default, title: t(title), hint: t(title + 1).into(), ends: (t(ends.0).into(), t(ends.1).into()), text: t(text) };
        // Knobs with numbers at their ends.
        let v = |id, at, kind: Knob, default, title: u16, unit: &str, text| {
            let end = |v: f64| format!("{}{unit}", num::text(v));
            let ends = match kind { Knob::Dial { low, high, .. } => (end(low), end(high)), _ => Default::default() };
            Spot { id, at, kind, default, title: t(title), hint: t(title + 1).into(), ends, text }
        };
        // Dials with words at their ends.
        let d = |id, at, kind, default, title, ends| Spot { text: "%v", ..k(id, at, kind, default, title, ends, 0) };
        let shift = |id, x, title: u16, ends| Spot { text: "%v µs", hint: format!("{}\r\n{}", t(title + 1), t(title + 2)), ..k(id, (x, 190), SHIFT, 0.0, title, ends, 0) };
        let count = Knob::Dial { low: 0.0, high: 5.0, step: 1.0, angle: 90.0, exponential: false, wheel: 1.0, pixels: 10.0 };
        [vec![
            k(WHEN, (45, 30), PLAIN, 0.0, 4490, (4242, 4243), 0),
            k(REVERSE, (175, 30), GREEN3, 0.0, 4220, (4104, 4242), 4243),
            k(SWAP, (300, 30), GREEN3, 0.0, 4660, (4662, 4664), 4663),
            d(BALANCE, (440, 18), dial(-1.0, 1.0, 0.02), 0.0, 4180, (4106, 4107)),
            v(BALANCE_AMP, (550, 18), dial(1.0, 2.0, 0.01), 1.0, 4185, "", "%v"),
            d(SPATIAL, (660, 25), dial(-1.0, 1.0, 0.02), 0.0, 4200, (4108, 4109)),
            k(SPATIAL_SETUP, (765, 30), PLAIN, 0.0, 4210, (4212, 4213), 0),
        ], vec![
            v(BASS, (50, 100), dial(-20.0, 20.0, 0.1), 0.0, 4540, " dB", "%v dB"),
            v(BASS_FREQ, (160, 100), dial(0.0, 10000.0, 5.0), l.bass_freq, 4560, " Hz", "%v Hz"),
            k(BASS_TARGET, (265, 100), PLAIN, 0.0, 4580, (4582, 4583), 0),
            v(TREBLE, (410, 100), dial(-20.0, 20.0, 0.1), 0.0, 4600, " dB", "%v dB"),
            v(TREBLE_FREQ, (520, 100), dial(500.0, 20000.0, 20.0), l.treble_freq, 4620, " Hz", "%v Hz"),
            d(DAMPEN_LEFT, (650, 110), dial(0.0, 1.0, 0.01), 1.0, 4140, (4142, 4143)),
            d(DAMPEN_RIGHT, (760, 110), dial(0.0, 1.0, 0.01), 1.0, 4160, (4162, 4163)),
        ], vec![
            k(UPMIX, (45, 190), GREEN3, 0.0, 4260, (4104, 4105), 4262),
            k(UPMIX_WAY, (165, 190), PLAIN, 0.0, 4265, (4267, 4268), 0),
            k(DOWNMIX, (300, 190), GREEN3, 0.0, 4280, (4104, 4283), 4282),
            k(DOWNMIX_WAY, (420, 190), PLAIN, 0.0, 4300, (4302, 4303), 0),
            v(DELAY, (530, 190), dial(0.0, 2000.0, 10.0), 0.0, 4440, " ms", "%v ms"),
            shift(DELAY_STEREO, 640, 4460, (4106, 4107)),
            shift(DELAY_SPATIAL, 765, 4480, (4108, 4109)),
        ], vec![
            // Shown from -1 (mono) to 1 (stereo) as in Peace: the file has 0 to 1.
            d(CROSSFEED, (50, 270), dial(-1.0, 1.0, 0.01), 1.0, 4120, (4122, 4123)),
            k(CROSSFEED_FILTER, (165, 270), GREEN3, 0.0, 4640, (4642, 4644), 4643),
            k(FAKE, (330, 270), GREEN, 0.0, 4320, (4104, 4105), 0),
            v(FAKE_DELAY, (440, 270), dial(0.0, 100.0, 1.0), 20.0, 4340, " ms", "%v ms"),
            v(FAKE_FREQ, (550, 270), dial(0.0, 2000.0, 10.0), 1000.0, 4360, " Hz", "%v Hz"),
        ], vec![
            v(WIDENING, (50, 350), dial(0.0, 2.0, 0.02), 0.0, 4380, " ms", "%v ms"),
            v(EXPANDER, (160, 350), dial(0.0, 5.0, 0.05), 0.0, 4680, " ms", "%v ms"),
            v(ECHO, (290, 350), count, 0.0, 4400, "", "%v"),
            v(ECHO_DELAY, (400, 350), dial(0.0, 1000.0, 5.0), 500.0, 4420, " ms", "%v ms"),
            k(STAGE, (530, 350), PLAIN, 0.0, 4700, (4703, 4702), 0),
        ]]
    }

    pub fn open_effects(&mut self) {
        const WIDTH: i32 = 850;
        /// What the routing table needs at the right of the last two rows.
        const TABLE_WIDTH: i32 = 223;
        const CHECKS: [(u16, u16, i32, u16); 3] = [(BALANCE_ROW, BALANCE, 66, 4182), (BASS_ROW, BASS, 148, 4545), (TREBLE_ROW, TREBLE, 148, 4605)];
        let mut knobs = self.effect_knobs();
        let mut rows = knobs.each_ref().map(|k| self.row(k));
        // The boxes below three knobs stay with them.
        for (_, knob, y, text) in CHECKS {
            for (i, s) in knobs.iter().flat_map(|k| k.iter().enumerate()).filter(|(_, s)| s.id == knob) {
                let row = if s.at.1 < 100 { 0 } else { 1 };
                rows[row][i].1.push(RECT { left: -10, top: y + 2, right: 6 + self.fonts.width(self.texts.get(text), Font::Normal), bottom: y + 16 });
            }
        }
        let side = |i: usize| if i < 3 { 0 } else { TABLE_WIDTH };
        let width = rows.iter().enumerate().map(|(i, r)| panel::least(r) + side(i)).fold(WIDTH, i32::max);
        for (i, (k, r)) in knobs.iter_mut().zip(&mut rows).enumerate() { self.place(k, r, (WIDTH - side(i), width - side(i))); }
        self.open_panel(Kind::Effects, self.texts.get(4100), (width, 480), |a, p| {
            let t = |n| a.texts.get(n);
            for s in knobs.iter().flatten() { p.knob(s); }
            for (id, knob, y, text) in CHECKS {
                let x = knobs.iter().flatten().find(|s| s.id == knob).map_or(0, |s| s.at.0 - 10);
                p.check(id, x, y, t(text), t(text + 1), a.rows[(id - BALANCE_ROW) as usize]);
            }
            a.build_table(p, width);
            let y = 480 - 30;
            // A star in front of the text shows that such an effect is on.
            let wide = [4801, 4895].map(|n| p.width(&format!("* {}", t(n))) + 4).into_iter().fold(132, i32::max);
            p.add(0, win::STATIC, (10, 405, width - 230, 14), 0x100, 0, Font::Normal, t(4102), "");
            p.add(0, win::STATIC, (10, 420, width - 230, 28), 0x100, 0, Font::Normal, t(4103), "");
            p.button(HELP, 10, y, 88, t(4115), t(4116));
            p.button(SURROUND, width / 2 - 100 - wide - 20, y, wide, t(4801), t(4802));
            p.button(FILL, width / 2 - 100, y, wide, t(4895), t(4896));
            p.button(SETTINGS, width - 3 * 98, y, 88, t(4125), t(4126));
            p.button(RESET, width - 2 * 98, y, 88, t(4117), t(4118));
            p.button(CLOSE, width - 98, y, 88, t(4110), t(4111));
        });
        self.fill_effects();
    }

    fn build_table(&self, p: &Panel, width: i32) {
        let x0 = width - 205;
        const Y: i32 = 265;
        const W: i32 = 21;
        const H: i32 = 12;
        let t = |n| self.texts.get(n);
        let cell = |id, x, y, w, h, align, text: &str, tip: &str| p.add(id, win::STATIC, (x, y, w, h), 0x100 | align, 0, Font::Tiny, text, tip);
        let line = |x, y, w, h, style| p.add(0, win::STATIC, (x, y, w, h), style, 0, Font::Normal, "", "");
        const RIGHT: u32 = 2;
        const CENTER: u32 = 1;
        for (row, name) in CHANNELS.iter().enumerate() {
            let y = Y + row as i32 * H;
            cell(0, x0 - 20, y + 2, 20, 10, RIGHT, name, "");
            cell(0, x0 + 4 + row as i32 * W, Y - H, W, H, CENTER, name, "");
            for column in 0..8 {
                let hint = format!("{}->{}", t(161 + column as u16), t(161 + row as u16));
                cell(TABLE + row as u16 * 8 + column as u16, x0 + 6 + column * W, y + 1, W - 2, H - 1, CENTER, "", &hint);
            }
            cell(MUTE + row as u16, x0 + 6 + 8 * W, y + 1, W - 2, H - 1, CENTER, "", &format!("{} {}", t(4501), t(161 + row as u16)));
        }
        cell(MUTING, x0 + 6 + 8 * W, Y + 8 * H + 1, W - 2, H - 1, CENTER, "", t(4505));
        // A word that is too long for its column stands above the other names.
        let long = self.fonts.width(t(4502), Font::Tiny) + 2;
        if long <= W + 6 { cell(0, x0 + 4 + 8 * W + (W - long) / 2, Y - H, long, 11, CENTER, t(4502), "") } else { cell(0, x0 + 4 + 9 * W - long, Y - 2 * H, long, 11, RIGHT, t(4502), "") };
        for row in 0..=8 { line(x0 + 4, Y + row * H, 9 * W + 2, 1, 0x10); }
        for column in 0..8 { line(x0 + 4 + column * W, Y, 1, 8 * H + 3, 0x11); }
        for column in [8, 9] { line(x0 + 4 + column * W, Y, 1, 9 * H + 3, 0x11); }
        line(x0 + 4 + 8 * W, Y + 9 * H, W + 3, 1, 0x10);
        // A long text gets two lines and a little more room at its left.
        let (x, w) = if p.width(t(4500)) <= W * 15 / 2 { (x0 + 5, W * 15 / 2) } else { (x0 - 20, 20 + 8 * W) };
        p.add(0, win::STATIC, (x, Y + 8 * H + 2, w, 27), 0x100, 0, Font::Normal, t(4500), "");
        let wide = |n| (p.width(t(n)) + 4).max(88);
        p.button(DETAILS, x0 + 2, Y + H * 8 + 30, wide(4510), t(4510), t(4511));
        p.button(CLEAR, width - 10 - wide(4520), Y + H * 8 + 30, wide(4520), t(4520), t(4521));
    }

    fn open_routing(&mut self) {
        const W: i32 = 45;
        const STEP: i32 = 25;
        self.open_panel(Kind::Routing, self.texts.get(4530), (9 * 50 + 10, 20 + 9 * STEP + 10 + 25), |a, p| {
            let t = |n| a.texts.get(n);
            for (row, name) in CHANNELS.iter().enumerate() {
                let i = row as i32;
                p.add(0, win::STATIC, (0, 10 + (1 + i) * STEP + 3, W, 20), 2, 0, Font::Normal, name, "");
                p.add(0, win::STATIC, ((1 + i) * 50, 18, W, 13), 1, 0, Font::Normal, name, "");
                for column in 0..8 {
                    p.edit(TABLE + row as u16 * 8 + column as u16, (1 + column) * 50, 10 + (1 + i) * STEP, W, "", &format!("{}->{}", t(161 + column as u16), t(161 + row as u16)));
                }
            }
            let y = 20 + 9 * STEP;
            p.button(SAVE, 10, y, 88, t(4531), t(4532));
            p.button(APPLY, 108, y, 88, t(4533), t(4534));
            p.button(CLOSE, 206, y, 88, t(4536), t(4537));
            p.button(HELP, 460 - 98, y, 88, t(4538), t(4539));
        });
        self.fill_routing();
    }

    fn open_surround(&mut self) {
        const WIDTH: i32 = 800;
        let t = |n| self.texts.get(n);
        let switch = |id, y, title| Spot { id, at: (45, y), kind: GREEN, default: 0.0, title: t(title), hint: t(title + 1).into(), ends: (t(4104).into(), t(4105).into()), text: "" };
        let v = |id, x, low: f64, high: f64, default, step, title: u16, unit: &str, text| {
            Spot { id, at: (x, 50), kind: dial(low, high, step), default, title: t(title), hint: t(title + 1).into(), ends: (format!("{low}{unit}"), format!("{high}{unit}")), text }
        };
        let mut knobs = vec![
            switch(SURROUND_ON, 50, 4810),
            switch(SURROUND_WAY, 100, 4812),
            v(FRONT_DELAY, 170, 0.0, 20.0, 9.0, 0.1, 4815, " ms", "%v ms"),
            v(SUB_DELAY, 270, 0.0, 20.0, 8.0, 0.1, 4820, " ms", "%v ms"),
            v(PRESERVER, 400, 10.0, 1000.0, 350.0, 10.0, 4840, " Hz", "%v Hz"),
            v(FRONT_WIDTH, 530, 0.0, 1.0, 0.0, 0.01, 4845, "", "%v"),
            v(SIDE_WIDTH, 630, 0.0, 1.0, 0.4, 0.01, 4850, "", "%v"),
            v(REAR_WIDTH, 730, 0.0, 1.0, 0.6, 0.01, 4855, "", "%v"),
        ];
        let mut row = self.row(&knobs);
        let width = panel::least(&row).max(WIDTH);
        self.place(&mut knobs, &mut row, (WIDTH, width));
        self.open_panel(Kind::Surround, t(4800), (width, 415), |a, p| {
            let t = |n| a.texts.get(n);
            p.label(0, 10, 8, 0, t(4803));
            for s in &knobs { p.knob(s); }
            for group in 0..3u16 {
                let left = 9 + (width - WIDTH) / 2 + group as i32 * (8 * 31 + 20);
                let title = 4825 + 5 * group;
                p.add(DELAY_TITLES + group, win::STATIC, (left, 130, 8 * 31, 15), 1, 0, Font::Normal, t(title), "");
                for i in 0..8u16 {
                    let x = left + i as i32 * 31;
                    let (from, to) = (DELAY_BANDS[i as usize], DELAY_BANDS[i as usize + 1]);
                    let hint = t(title + 1).replace("$1", &(i + 1).to_string()).replace("$2", &format!("ms, {from}{}{to} Hz", if to.is_empty() { "" } else { "-" }));
                    let n = group * 8 + i;
                    p.slider(DELAYS + n, (x, 145, 27, 200), 0x4B, (0, 200), (10, 17, 10));
                    p.edit(DELAY_FIELDS + n, x, 350, 27, "", &hint);
                }
            }
            let y = 415 - 33;
            p.button(HELP, 10, y, 88, t(4985), t(4986));
            let made_by = "Surround effect created by Alex Gromov";
            p.add(0, win::STATIC, (108, 415 - 35, p.width(made_by), 14), 0x100, 0, Font::Normal, made_by, "");
            p.link(SITE, 108, 415 - 20, "https://sourceforge.net/projects/stereo-to-7-1-converter", "");
            p.button(RESET, width - 196, y, 88, t(4990), t(4991));
            p.button(CLOSE, width - 98, y, 88, t(4995), t(4996));
        });
        self.fill_effects();
    }

    fn open_upmix(&mut self) {
        const WIDTH: i32 = 470;
        let t = |n| self.texts.get(n);
        let k = |id, at, kind, default, title: u16, ends: (u16, u16), text| Spot { id, at, kind, default, title: t(title), hint: t(title + 1).into(), ends: (t(ends.0).into(), t(ends.1).into()), text };
        let mut above = vec![k(FILL_ON, (55, 40), GREEN, 0.0, 4903, (4104, 4105), ""), k(FILL_WAY, (350, 40), PLAIN, 0.0, 4907, (4267, 4268), "")];
        let mut below = vec![
            k(FILL_BASS, (60, 100), dial(0.0, 1.0, 0.01), 1.0, 4925, (4930, 4931), "%v"),
            k(FRONT_REAR, (200, 100), dial(-20.0, 20.0, 0.1), 0.0, 4915, (4917, 4918), "%vm %cft"),
            k(LEFT_RIGHT, (330, 100), dial(-20.0, 20.0, 0.1), 0.0, 4921, (4923, 4924), "%vm %cft"),
        ];
        // The list between the two switches, with room for its arrow.
        let wide = (self.fonts.width(t(4913), Font::Normal) + 30).max(110);
        let list = [RECT { left: 0, top: 23, right: self.fonts.width(t(4911), Font::Normal) + 8, bottom: 37 }, RECT { left: 0, top: 41, right: wide, bottom: 62 }];
        let mut rows = [self.row(&above), self.row(&below)];
        rows[0].insert(1, (165, list.into()));
        let width = rows.iter().map(panel::least).fold(WIDTH, i32::max);
        self.place(&mut below, &mut rows[1], (WIDTH, width));
        self.place(&mut [], &mut rows[0], (WIDTH, width));
        let x = rows[0][1].0;
        for (s, i) in above.iter_mut().zip([0, 2]) { s.at.0 = rows[0][i].0; }
        self.open_panel(Kind::Upmix, t(4900), (width, 190), |a, p| {
            let t = |n| a.texts.get(n);
            p.knob(&above[0]);
            p.label(FILL_TYPE_LABEL, x, 23, 0, t(4911));
            p.combo(FILL_TYPE, x, 41, wide, &[t(4913), " 2      ->   5.1", " 2      ->   7.1", " 5.1   ->   7.1", " 4      ->   5.1", " 4      ->   7.1", " 2      ->   4"], 0, t(4912));
            for s in above[1..].iter().chain(&below) { p.knob(s); }
            p.button(HELP, 10, 190 - 33, 88, t(4950), t(4951));
            p.button(CLOSE, width - 98, 190 - 33, 88, t(4954), t(4955));
        });
        self.fill_effects();
    }

    fn open_effect_settings(&mut self) {
        let w = [4963, 4965].map(|n| self.fonts.width(self.texts.get(n), Font::Normal) + 2).into_iter().fold(185, i32::max);
        let width = w + 115;
        self.open_panel(Kind::EffectSettings, self.texts.get(4960), (width, 100), |a, p| {
            let t = |n| a.texts.get(n);
            for (id, y, text, v) in [(BASS_START, 10, 4963, a.state.limits.bass_freq), (TREBLE_START, 35, 4965, a.state.limits.treble_freq)] {
                p.label(0, 10, y + 4, w, t(text));
                p.edit(id, w + 15, y, 50, &num::text(v), "");
                p.label(0, w + 70, y + 4, 0, "Hz");
            }
            p.button(CLOSE, width - 98, 67, 88, t(4961), t(4962));
        });
    }

    // ------------------------------------------------------------ showing

    /// Shows the values of the configuration in all effect windows and in the rows of the main window.
    pub(super) fn fill_effects(&self) {
        self.fill_rows();
        let mut c = self.state.config.clone();
        for (kind, knobs) in [(Kind::Effects, WHEN..=STAGE), (Kind::Surround, SURROUND_ON..=REAR_WIDTH), (Kind::Upmix, FILL_ON..=LEFT_RIGHT)] {
            let Some(p) = self.panel(kind) else { continue };
            for k in knobs {
                p.turn(k, shown(&mut c, k));
                p.enable(k, usable(&c, k));
            }
        }
        if let Some(p) = self.panel(Kind::Effects) {
            let star = |id, text, on: bool| p.set(id, &if on { format!("* {}", self.texts.get(text)) } else { self.texts.get(text).to_string() });
            star(SURROUND, 4801, c.surround.on != 0.0);
            star(FILL, 4895, c.upmix.on != 0.0);
            let table = routing::parse(&c.effects.routing);
            for (i, factor) in table.iter().flatten().enumerate() { p.set(TABLE + i as u16, if num::parse(factor) != 0.0 { MARK } else { "" }); }
            for (i, name) in CHANNELS.iter().enumerate() { p.set(MUTE + i as u16, if muted(&c.effects, name) { MARK } else { "" }); }
            let off = c.effects.muting_type > 0.0;
            p.set(MUTING, if off { MARK } else { "" });
            p.retip(MUTING, self.texts.get(if off { 4506 } else { 4505 }));
        }
        if let Some(p) = self.panel(Kind::Surround) {
            let on = c.surround.on != 0.0;
            for n in 0..24u16 {
                let v = delays(&mut c.surround, n as usize / 8)[n as usize % 8];
                p.slide(DELAYS + n, ((DELAY_MAX - v) * 10.0).round() as i32);
                p.set(DELAY_FIELDS + n, &num::text(v));
                p.enable(DELAYS + n, on);
                p.enable(DELAY_FIELDS + n, on);
            }
            for group in 0..3 { p.enable(DELAY_TITLES + group, on); }
        }
        if let Some(p) = self.panel(Kind::Upmix) {
            p.choose(FILL_TYPE, (c.upmix.speakers + 1.0).max(0.0) as usize);
            for id in [FILL_TYPE, FILL_TYPE_LABEL] { p.enable(id, c.upmix.on != 0.0); }
        }
        self.fill_routing();
    }

    fn fill_routing(&self) {
        let Some(p) = self.panel(Kind::Routing) else { return };
        for (i, factor) in routing::parse(&self.state.config.effects.routing).iter().flatten().enumerate() { p.set(TABLE + i as u16, factor); }
    }

    /// Balance, bass and treble below the pre amplifying.
    fn fill_rows(&self) {
        let e = &self.state.config.effects;
        for (field, slider, value, position) in [
            (id::BALANCE, id::BALANCE_SLIDER, e.stereo_balance * 2.0, e.stereo_balance * 200.0), (id::BASS, id::BASS_SLIDER, e.bass_gain, e.bass_gain * PER_DB), (id::TREBLE, id::TREBLE_SLIDER, e.treble_gain, e.treble_gain * PER_DB),
        ] {
            self.set(field, &num::text(value));
            self.slide(slider, position.round() as i32);
        }
    }

    // ------------------------------------------------------------ changes

    pub(super) fn effect_changed(&mut self) {
        self.state.edited();
        self.fill_effects();
        self.fill_switches();
        self.changed();
    }

    /// A field or slider in one of the rows of the main window.
    pub(super) fn set_row(&mut self, control: u16, v: f64) {
        let e = &mut self.state.config.effects;
        let hundredths = |v: f64| (v * 100.0).round() / 100.0;
        match control {
            id::BALANCE => e.stereo_balance = hundredths(v.clamp(-1.0, 1.0)) / 2.0,
            id::BASS => e.bass_gain = (v.clamp(-20.0, 20.0) * 10.0).round() / 10.0,
            _ => e.treble_gain = (v.clamp(-20.0, 20.0) * 10.0).round() / 10.0,
        }
        self.effect_changed();
    }

    fn effects_event(&mut self, e: Event) {
        let left = e.code == EN_KILLFOCUS as u16;
        // A second quick click on a text has a code of its own.
        let clicked = e.code <= 1;
        match (e.kind, e.id) {
            (_, knob) if e.code == KNOB => {
                store(&mut self.state.config, knob, f64::from_bits(e.value as u64));
                self.effect_changed();
            }
            (Kind::Surround, n) if e.code == SCROLL && (DELAYS..DELAYS + 24).contains(&n) => {
                let Some(position) = self.panel(e.kind).map(|p| p.position(n)) else { return };
                let i = (n - DELAYS) as usize;
                let v = (DELAY_MAX * 10.0 - position as f64).round() / 10.0;
                let slot = &mut delays(&mut self.state.config.surround, i / 8)[i % 8];
                if *slot != v { *slot = v; self.effect_changed(); }
            }
            (Kind::Surround, n) if left && (DELAY_FIELDS..DELAY_FIELDS + 24).contains(&n) => {
                let Some(text) = self.panel(e.kind).map(|p| p.text(n)) else { return };
                let i = (n - DELAY_FIELDS) as usize;
                let v = num::parse(&text.replace(',', ".")).clamp(0.0, DELAY_MAX);
                let slot = &mut delays(&mut self.state.config.surround, i / 8)[i % 8];
                if *slot != v { *slot = v; self.effect_changed(); } else { self.fill_effects(); }
            }
            (Kind::Upmix, FILL_TYPE) if e.code == CBN_SELCHANGE as u16 => {
                let Some(i) = self.panel(e.kind).map(|p| p.chosen(FILL_TYPE)) else { return };
                self.state.config.upmix.speakers = i as f64 - 1.0;
                self.effect_changed();
            }
            (Kind::EffectSettings, BASS_START | TREBLE_START) if left => {
                let Some(v) = self.panel(e.kind).map(|p| num::parse(&p.text(e.id))) else { return };
                let (key, knob) = if e.id == BASS_START { ("Bass Frequency", BASS_FREQ) } else { ("Treble Frequency", TREBLE_FREQ) };
                if e.id == BASS_START { self.state.limits.bass_freq = v } else { self.state.limits.treble_freq = v }
                self.state.remember("Effects", key, &num::text(v));
                if let Some(p) = self.panel(Kind::Effects) { knob::set_default(p.item(knob), v); }
            }
            _ if !clicked => {}
            (Kind::Effects, BALANCE_ROW | BASS_ROW | TREBLE_ROW) => {
                let i = (e.id - BALANCE_ROW) as usize;
                self.rows[i] = self.panel(e.kind).is_some_and(|p| p.checked(e.id));
                let key = ["Balance on Main", "Bass on Main", "Treble on Main"][i];
                self.state.remember("General", key, if self.rows[i] { "1" } else { "0" });
                self.rebuild();
            }
            (Kind::Effects, n) if (TABLE..TABLE + 64).contains(&n) => {
                let mut table = routing::parse(&self.state.config.effects.routing);
                routing::toggle(&mut table, (n - TABLE) as usize / 8, (n - TABLE) as usize % 8);
                self.state.config.effects.routing = routing::format(&table);
                self.effect_changed();
            }
            (Kind::Effects, n) if (MUTE..MUTE + 8).contains(&n) => {
                let effects = &mut self.state.config.effects;
                let name = CHANNELS[(n - MUTE) as usize];
                let chosen: Vec<&str> = CHANNELS.into_iter().filter(|c| muted(effects, c) != (*c == name)).collect();
                effects.muting = chosen.join(" ");
                self.effect_changed();
            }
            (Kind::Effects, MUTING) => {
                let v = &mut self.state.config.effects.muting_type;
                *v = if *v > 0.0 { 0.0 } else { 1.0 };
                self.effect_changed();
            }
            (Kind::Effects, CLEAR) => {
                let effects = &mut self.state.config.effects;
                (effects.routing, effects.muting, effects.muting_type) = Default::default();
                self.effect_changed();
            }
            (Kind::Effects, RESET) => {
                self.state.config.effects = self.state.defaults().effects;
                self.effect_changed();
            }
            (Kind::Effects, DETAILS) => self.open_routing(),
            (Kind::Effects, SURROUND) => self.open_surround(),
            (Kind::Effects, FILL) => self.open_upmix(),
            (Kind::Effects, SETTINGS) => self.open_effect_settings(),
            (Kind::Surround, RESET) => {
                let on = self.state.config.surround.on;
                self.state.config.surround = Surround { on, ..self.state.defaults().surround };
                self.effect_changed();
            }
            (Kind::Surround, SITE) => self.open(SITE_URL),
            (Kind::Routing, SAVE | APPLY) => self.save_routing(e.id == SAVE),
            (kind, CLOSE) => self.close_panel(kind),
            (kind, HELP) => self.help(match kind { Kind::Surround => "surroundeffect.htm", Kind::Upmix => "upmixeffect.htm", Kind::Routing => "channelsrouting.htm", _ => "effects.htm" }),
            _ => {}
        }
    }

    fn save_routing(&mut self, close: bool) {
        let Some(p) = self.panel(Kind::Routing) else { return };
        let table: routing::Table = std::array::from_fn(|row| std::array::from_fn(|column| p.text(TABLE + (row * 8 + column) as u16).trim().to_string()));
        if let Some(wrong) = table.iter().flatten().position(|f| !routing::valid(f)) {
            let field = p.item(TABLE + wrong as u16);
            self.tell(self.texts.get(4535));
            // SAFETY: a field of an own window.
            unsafe { let _ = SetFocus(Some(field)); }
            return;
        }
        self.state.config.effects.routing = routing::format(&table);
        self.effect_changed();
        if close { self.close_panel(Kind::Routing); }
    }
}

fn muted(e: &Effects, channel: &str) -> bool {
    e.muting.split_whitespace().any(|c| c == channel)
}

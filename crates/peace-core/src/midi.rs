//! What the knobs and keys of a MIDI device do, stored in the same files as Peace.
use crate::{ini::Ini, num, preset::Limits};

pub const CONTROL: u8 = 0xB0;
pub const NOTE: u8 = 0x90;
pub const PROGRAM: u8 = 0xC0;
/// As many sliders as a configuration can have.
pub const SLIDERS: usize = 31;

/// Something a device sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Message {
    pub kind: u8,
    /// From 1 to 16.
    pub channel: i32,
    /// Controller, key, or program from 1 to 128.
    pub number: i32,
    pub value: i32,
}

impl Message {
    /// Reads the three bytes of a message. Everything that no feature can use is left out.
    pub fn read(raw: u32) -> Option<Self> {
        let [first, number, value, _] = raw.to_le_bytes();
        let (kind, number, value) = (first & 0xF0, number as i32 & 127, value as i32 & 127);
        let number = number + (kind == PROGRAM) as i32;
        // A key that is let go comes as a note without strength.
        (kind == CONTROL || kind == PROGRAM || kind == NOTE && value > 0).then_some(Message { kind, channel: (first & 0xF) as i32 + 1, number, value })
    }

    pub fn same_source(&self, m: &Message) -> bool { (self.kind, self.channel, self.number) == (m.kind, m.channel, m.number) }

    /// Buttons that send control changes also tell when they are let go.
    fn pressed(&self) -> bool { self.kind != CONTROL || self.value > 0 }
}

/// Which limits of a feature can be chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fields { Nothing, Range, Down, Up }

impl Fields {
    pub fn low(self) -> bool { matches!(self, Fields::Range | Fields::Down) }
    pub fn high(self) -> bool { matches!(self, Fields::Range | Fields::Up) }
    pub fn step(self) -> bool { matches!(self, Fields::Up | Fields::Down) }
}

/// Something in the program that a device can change. The numbers are Peace's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feature {
    pub kind: u16,
    pub sub: u16,
    pub text: u16,
    pub slider: Option<usize>,
    pub low: f64,
    pub high: f64,
    pub step: f64,
    pub fields: Fields,
    pub mid: f64,
}

impl Feature {
    /// Features for keys and pads change something step by step.
    pub fn stepwise(&self) -> bool { self.kind >= 100 }

    /// A value that a knob can set.
    pub fn continuous(&self) -> bool { self.fields == Fields::Range }

    /// The values that the limits and the step may have.
    pub fn allowed(&self, limits: &Limits) -> ((f64, f64), (f64, f64)) {
        let db = (0.1, 10.0);
        match (self.kind, self.sub) {
            (0 | 100, _) => ((-limits.preamp, limits.preamp), db),
            (1 | 101 | 102, _) => ((-limits.gain, limits.gain), db),
            (2 | 103 | 104, _) => ((1.0, limits.max_freq), (1.0, 10_000.0)),
            (3 | 105 | 106, _) => ((0.01, 10.0), (0.01, 10.0)),
            (20 | 120, _) => ((-1.0, 1.0), (0.01, 0.5)),
            (21 | 121, _) => ((0.0, 1.0), (0.01, 0.5)),
            (22, 0) | (122, 0 | 1) | (23, 0) | (123, 0 | 1) => ((-20.0, 20.0), db),
            (22 | 122, _) => ((1.0, 10_000.0), (1.0, 5000.0)),
            (23 | 123, _) => ((500.0, 20_000.0), (1.0, 5000.0)),
            (51 | 151, _) => ((0.0, 100.0), (0.1, 50.0)),
            _ => ((self.low, self.high), (0.0, 1.0)),
        }
    }
}

/// All features in the order of Peace's lists: first those for knobs, then those for keys.
pub fn features(limits: &Limits) -> Vec<Feature> {
    use Fields::*;
    let (preamp, gain, highest) = (limits.preamp, limits.gain, limits.max_freq);
    let f = |kind, sub, text, (low, high): (f64, f64), step, fields, mid| Feature { kind, sub, text, slider: None, low, high, step, fields, mid };
    let act = |kind, sub, text| f(kind, sub, text, (0.0, 1.0), 0.0, Nothing, 0.0);
    let mut all = vec![
        act(50, 0, 8400), act(50, 1, 8401), act(50, 2, 8405),
        f(51, 0, 8420, (0.0, 100.0), 0.0, Range, 50.0), act(51, 1, 8424), act(51, 2, 8425), act(51, 3, 8428),
        act(60, 3, 8440),
        f(20, 0, 8310, (-1.0, 1.0), 0.0, Range, 0.0), f(21, 0, 8312, (0.0, 1.0), 0.0, Range, 0.5),
        f(22, 0, 8330, (-20.0, 20.0), 0.0, Range, 10.0), f(22, 1, 8332, (1.0, 1000.0), 0.0, Range, 500.0),
        f(23, 0, 8336, (-20.0, 20.0), 0.0, Range, 10.0), f(23, 1, 8338, (500.0, 20_000.0), 0.0, Range, 2000.0),
        f(0, 0, 8300, (-preamp, preamp), 0.0, Range, 0.0), f(0, 1, 8301, (-preamp, preamp), 0.0, Range, 0.0),
        act(70, 0, 8450), act(70, 1, 8452),
    ];
    for i in 0..SLIDERS {
        let f = |kind, text, range, mid| Feature { slider: Some(i), ..f(kind, i as u16, text, range, 0.0, Range, mid) };
        all.extend([f(1, 8305, (-gain, gain), 0.0), f(2, 8306, (1.0, highest), 1000.0), f(3, 8307, (0.01, 10.0), 1.0)]);
    }
    let two = |kind, sub, texts: [u16; 2], range, step, mid| [f(kind, sub, texts[0], range, step, Up, mid), f(kind, sub + 1, texts[1], range, step, Down, mid)];
    for pair in [
        two(151, 0, [8600, 8601], (0.0, 100.0), 1.0, 50.0), two(120, 0, [8520, 8521], (-1.0, 1.0), 0.05, 0.0), two(121, 0, [8530, 8531], (0.0, 1.0), 0.05, 0.5),
        two(122, 0, [8540, 8541], (-20.0, 20.0), 1.0, 10.0), two(122, 2, [8544, 8545], (1.0, 10_000.0), 50.0, 500.0),
        two(123, 0, [8550, 8551], (-20.0, 20.0), 1.0, 10.0), two(123, 2, [8554, 8555], (500.0, 20_000.0), 100.0, 2000.0),
        two(100, 0, [8500, 8501], (-preamp, preamp), 1.0, 0.0), [act(115, 0, 8560), act(115, 1, 8561)], two(100, 2, [8502, 8503], (-preamp, preamp), 1.0, 0.0),
    ] { all.extend(pair); }
    for i in 0..SLIDERS {
        let slider = |f: Feature| Feature { slider: Some(i), ..f };
        for (kind, texts, range, step, mid) in [(101, [8510, 8511], (-gain, gain), 1.0, 0.0), (103, [8512, 8513], (1.0, highest), 100.0, 1000.0), (105, [8514, 8515], (0.01, 10.0), 0.1, 1.0)] {
            all.extend([slider(f(kind, i as u16, texts[0], range, step, Up, mid)), slider(f(kind + 1, i as u16, texts[1], range, step, Down, mid))]);
        }
        all.extend([(107, 8516), (108, 8517), (109, 8518)].map(|(kind, text)| slider(act(kind, i as u16, text))));
    }
    all
}

/// A knob or key and what it is for.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub kind: u16,
    pub sub: u16,
    pub message: u8,
    pub channel: i32,
    pub any_channel: bool,
    pub number: i32,
    pub low: f64,
    pub high: f64,
    pub step: f64,
    /// Follows the movements of the knob, not its position.
    pub delta: bool,
    pub positions: bool,
    pub mid: f64,
    pub lower: f64,
    pub higher: f64,
    pub disabled: bool,
    /// Of the configuration to choose.
    pub id: String,
    last: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change { To(f64), By(f64) }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target { Volume, Preamp, SpeakerPreamp, Balance, Crossfeed, BassGain, BassFreq, TrebleGain, TrebleFreq, Gain(usize), Freq(usize), Q(usize) }

/// `None` in a switch means the other way round.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Value(Target, Change, (f64, f64)),
    Power(Option<bool>),
    Mute(Option<bool>),
    Filter(usize, Option<bool>),
    Speaker { up: bool },
    Preset(String),
    File { next: bool },
}

/// From one position to the next. After 127 comes 0.
fn turned(from: i32, to: i32) -> i32 {
    match (from, to) {
        // At the end of a knob that has one.
        (127, 127) => 1,
        (0, 0) => -1,
        _ => match to - from { d if d >= 64 => d - 128, d if d <= -64 => d + 128, d => d },
    }
}

impl Link {
    pub fn new(f: &Feature, m: &Message) -> Self {
        Link {
            kind: f.kind, sub: f.sub, message: m.kind, channel: m.channel, any_channel: false, number: m.number, low: f.low, high: f.high, step: f.step, delta: false, positions: false, mid: f.mid,
            lower: 10.0, higher: 10.0, disabled: false, id: String::new(), last: None,
        }
    }

    /// The next movement of an endless knob starts anew.
    pub fn forget(&mut self) { self.last = None; }

    pub fn feature<'a>(&self, all: &'a [Feature]) -> Option<&'a Feature> { all.iter().find(|f| (f.kind, f.sub) == (self.kind, self.sub)) }

    fn target(&self) -> Option<Target> {
        let i = self.sub as usize;
        Some(match (self.kind, self.sub) {
            (51, 0) | (151, _) => Target::Volume,
            (0 | 100, _) => if self.sub == 0 || self.kind == 100 && self.sub == 1 { Target::Preamp } else { Target::SpeakerPreamp },
            (20 | 120, _) => Target::Balance,
            (21 | 121, _) => Target::Crossfeed,
            (22, 0) | (122, 0 | 1) => Target::BassGain,
            (22 | 122, _) => Target::BassFreq,
            (23, 0) | (123, 0 | 1) => Target::TrebleGain,
            (23 | 123, _) => Target::TrebleFreq,
            (1 | 101 | 102, _) => Target::Gain(i),
            (2 | 103 | 104, _) => Target::Freq(i),
            (3 | 105 | 106, _) => Target::Q(i),
            _ => return None,
        })
    }

    /// Whether a step feature counts down.
    fn down(&self) -> bool { matches!(self.kind, 102 | 104 | 106) || matches!(self.kind, 100 | 120..=123 | 151) && self.sub % 2 == 1 }

    /// What a message does. With `dial` a program change is the position of a knob.
    pub fn act(&mut self, m: &Message, dial: bool) -> Option<Action> {
        let dial = dial && m.kind == PROGRAM;
        if self.disabled || self.message != m.kind || !(self.any_channel || self.channel == m.channel) || !(dial || self.number == m.number) { return None; }
        let (value, range) = (if dial { m.number - 1 } else { m.value }, (self.low.min(self.high), self.low.max(self.high)));
        if let (Some(target), true) = (self.target(), self.kind < 100) {
            return Some(Action::Value(target, if self.delta {
                Change::By(turned(self.last.replace(value)?, value) as f64 * self.step)
            } else if self.positions {
                Change::To(self.position(value as f64))
            } else if matches!(target, Target::Freq(_) | Target::BassFreq | Target::TrebleFreq) {
                let (low, high) = (self.low.max(0.1).log10(), self.high.max(0.1).log10());
                Change::To((10f64.powf((high - low) * value as f64 / 127.0 + low) * 10.0).round() / 10.0)
            } else {
                Change::To(value as f64 / 127.0 * (self.high - self.low) + self.low)
            }, range));
        }
        if !(dial || m.pressed()) { return None; }
        if let Some(target) = self.target() { return Some(Action::Value(target, Change::By(if self.down() { -self.step } else { self.step }), range)); }
        let switch = |n| [Some(true), Some(false), None].get(n as usize).copied();
        Some(match self.kind {
            50 => Action::Power(switch(self.sub)?),
            51 => Action::Mute(switch(self.sub.checked_sub(1)?)?),
            60 => Action::Preset(self.id.trim().to_string()),
            70 => Action::File { next: self.sub == 0 },
            107..=109 => Action::Filter(self.sub as usize, switch(self.kind - 107)?),
            115 => Action::Speaker { up: self.sub == 0 },
            _ => return None,
        })
    }

    /// Some positions below and above a value in the middle of the knob.
    fn position(&self, v: f64) -> f64 {
        let part = |v: f64, count: f64| { let count = count.max(1.0); 1.0 - (v / 63.0 * count).round() / count };
        if v > 63.0 { self.mid + (self.high - self.mid) * part(127.0 - v, self.higher) } else { self.mid - (self.mid - self.low) * part(v, self.lower) }
    }
}

/// One file with settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub device: String,
    /// Program changes come from a knob.
    pub dial: bool,
    pub links: Vec<Link>,
}

impl Settings {
    pub fn read(ini: &Ini, all: &[Feature]) -> Self {
        let count = ini.number("General", "Feature Controllers Count", 0.0) as usize;
        let links = (1..=count.min(10_000)).filter_map(|n| {
            let section = format!("Controller{n}");
            let v = |key, default| ini.number(&section, key, default);
            let link = Link {
                kind: v("Type", 0.0) as u16, sub: v("Subtype", 0.0) as u16, message: v("Midi Message", 1.0) as u8, channel: v("Channel Number", 1.0) as i32, any_channel: v("Ignore Channel", 1.0) == 1.0,
                number: v("Controller Number", 1.0) as i32, low: v("Minimum Value", 0.0), high: v("Maximum Value", 1.0), step: v("Step Value", 1.0), delta: v("Use Delta", 0.0) == 1.0,
                positions: v("Positions", 0.0) == 1.0, mid: v("Midpoint", 0.0), lower: v("Lower Positions", 10.0), higher: v("Higher Positions", 10.0), disabled: v("Disabled", 0.0) == 1.0,
                id: ini.string(&section, "Configuration Id"), last: None,
            };
            ini.get(&section, "Type").and(link.feature(all)).is_some().then_some(link)
        }).collect();
        Settings { device: ini.string("General", "Input Device"), dial: ini.number("General", "Program Change Dial", 0.0) == 1.0, links }
    }

    pub fn text(&self) -> String {
        let mut ini = Ini::default();
        ini.set("General", "Input Device", &self.device);
        ini.set("General", "Program Change Dial", if self.dial { "1" } else { "0" });
        ini.set("General", "Feature Controllers Count", &self.links.len().to_string());
        for (n, l) in self.links.iter().enumerate() {
            let section = format!("Controller{}", n + 1);
            let mut set = |key: &str, v: f64| ini.set(&section, key, &num::text(v));
            for (key, v) in [("Type", l.kind as f64), ("Subtype", l.sub as f64), ("Midi Message", l.message as f64), ("Channel Number", l.channel as f64), ("Ignore Channel", l.any_channel as u8 as f64), ("Controller Number", l.number as f64)] { set(key, v); }
            if l.kind != 60 {
                for (key, v) in [
                    ("Minimum Value", l.low), ("Maximum Value", l.high), ("Step Value", l.step), ("Use Delta", l.delta as u8 as f64), ("Positions", l.positions as u8 as f64), ("Midpoint", l.mid),
                    ("Lower Positions", l.lower), ("Higher Positions", l.higher),
                ] { set(key, v); }
            }
            set("Disabled", l.disabled as u8 as f64);
            if l.kind == 60 && !l.id.is_empty() { ini.set(&section, "Configuration Id", &l.id); }
        }
        ini.text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Feature> { features(&Limits::default()) }
    fn link(kind: u16, sub: u16) -> Link {
        let all = all();
        Link::new(all.iter().find(|f| (f.kind, f.sub) == (kind, sub)).unwrap(), &Message { kind: CONTROL, channel: 1, number: 7, value: 0 })
    }
    fn knob(value: i32) -> Message { Message { kind: CONTROL, channel: 1, number: 7, value } }
    fn value(a: Option<Action>) -> f64 { match a { Some(Action::Value(_, Change::To(v) | Change::By(v), _)) => v, a => panic!("{a:?}") } }

    #[test]
    fn messages_are_read() {
        assert_eq!(Message::read(0x0040_07B2), Some(Message { kind: CONTROL, channel: 3, number: 7, value: 64 }));
        assert_eq!(Message::read(0x0064_3C90), Some(Message { kind: NOTE, channel: 1, number: 60, value: 100 }));
        assert_eq!(Message::read(0x0000_05CF), Some(Message { kind: PROGRAM, channel: 16, number: 6, value: 0 }));
        // Keys that are let go, clocks and bends.
        assert_eq!([0x0000_3C90, 0x0040_3C80, 0xF8, 0x0040_00E0].map(Message::read), [None; 4]);
    }

    #[test]
    fn every_feature_is_there_once_and_does_something() {
        let all = all();
        assert_eq!(all.len(), 18 + 3 * SLIDERS + 20 + 9 * SLIDERS);
        for (i, f) in all.iter().enumerate() {
            assert!(!all[..i].iter().any(|g| (g.kind, g.sub) == (f.kind, f.sub)), "{f:?}");
            assert_eq!(f.stepwise(), i >= 18 + 3 * SLIDERS, "{f:?}");
            let act = link(f.kind, f.sub).act(&knob(127), false).unwrap_or_else(|| panic!("{f:?}"));
            // Up is up and down is down.
            if let Action::Value(_, Change::By(v), _) = act { assert_eq!(v > 0.0, f.fields == Fields::Up, "{f:?}"); }
            assert_eq!(matches!(act, Action::Value(..)), f.fields != Fields::Nothing, "{f:?}");
            let ((low, high), step) = f.allowed(&Limits::default());
            assert!(low <= f.low && f.high <= high && (f.step == 0.0 || step.0 <= f.step && f.step <= step.1), "{f:?}");
        }
    }

    #[test]
    fn knobs_cover_the_whole_range() {
        let mut volume = link(51, 0);
        assert_eq!([0, 127].map(|v| value(volume.act(&knob(v), false))), [0.0, 100.0]);
        // Frequencies grow the way they are heard.
        let mut f = link(2, 4);
        assert_eq!(f.act(&knob(127), false), Some(Action::Value(Target::Freq(4), Change::To(22050.0), (1.0, 22050.0))));
        assert_eq!(value(f.act(&knob(0), false)), 1.0);
        f.low = 0.0;
        assert!(value(f.act(&knob(0), false)).is_finite());
        // The other way round.
        (volume.low, volume.high) = (100.0, 0.0);
        assert_eq!(volume.act(&knob(127), false), Some(Action::Value(Target::Volume, Change::To(0.0), (0.0, 100.0))));
        // Two positions on one side and four on the other.
        let mut p = Link { positions: true, mid: 0.0, lower: 2.0, higher: 4.0, ..link(1, 0) };
        assert_eq!([0, 20, 33, 63, 64, 79, 95, 127].map(|v| value(p.act(&knob(v), false))), [-30.0, -15.0, -15.0, 0.0, 0.0, 7.5, 15.0, 30.0]);
        p.lower = 0.0;
        assert_eq!(value(p.act(&knob(0), false)), -30.0);
    }

    #[test]
    fn endless_knobs_count_their_movement() {
        let mut l = Link { delta: true, step: 0.5, ..link(0, 0) };
        assert_eq!(l.act(&knob(120), false), None);
        assert_eq!([126, 2, 126, 0, 0, 127, 127].map(|v| value(l.act(&knob(v), false))), [3.0, 2.0, -2.0, 1.0, -0.5, -0.5, 0.5]);
    }

    #[test]
    fn only_the_right_messages_count() {
        let mut l = link(50, 2);
        assert_eq!(l.act(&knob(0), false), None);
        assert_eq!(l.act(&knob(1), false), Some(Action::Power(None)));
        let other = Message { channel: 2, ..knob(1) };
        assert_eq!((l.act(&other, false), l.act(&Message { number: 8, ..knob(1) }, false), l.act(&Message { kind: NOTE, ..knob(1) }, false)), (None, None, None));
        l.any_channel = true;
        assert!(l.act(&other, false).is_some());
        l.disabled = true;
        assert_eq!(l.act(&other, false), None);
        // A knob that sends programs: the number is its position.
        let mut l = Link { message: PROGRAM, number: 9, ..link(51, 0) };
        let program = |number| Message { kind: PROGRAM, channel: 1, number, value: 0 };
        assert_eq!((l.act(&program(128), false), value(l.act(&program(128), true)), value(l.act(&program(1), true))), (None, 100.0, 0.0));
        assert_eq!(value(l.act(&program(9), false)), 0.0);
        assert_eq!(Link { id: " 5 ".into(), ..link(60, 3) }.act(&knob(9), false), Some(Action::Preset("5".into())));
    }

    #[test]
    fn files_are_read_and_written_like_in_peace() {
        let text = "[General]\r\nInput Device=Keys\r\nProgram Change Dial=1\r\nFeature Controllers Count=4\r\n[Controller1]\r\nType=1\r\nSubtype=3\r\nMidi Message=176\r\nChannel Number=2\r\nIgnore Channel=0\r\nController Number=21\r\n\
            Minimum Value=-12\r\nMaximum Value=12.5\r\nStep Value=0\r\nUse Delta=0\r\nPositions=1\r\nMidpoint=0\r\nLower Positions=6\r\nHigher Positions=7\r\nDisabled=1\r\n\
            [Controller2]\r\nType=60\r\nSubtype=3\r\nMidi Message=144\r\nController Number=40\r\nConfiguration Id=12\r\n[Controller3]\r\nType=999\r\nSubtype=3\r\n";
        let s = Settings::read(&Ini::parse(text), &all());
        assert_eq!((s.device.as_str(), s.dial, s.links.len()), ("Keys", true, 2));
        let l = &s.links[0];
        assert_eq!((l.low, l.high, l.lower, l.higher, l.positions, l.disabled, l.any_channel, l.number), (-12.0, 12.5, 6.0, 7.0, true, true, false, 21));
        assert_eq!((s.links[1].id.as_str(), s.links[1].any_channel), ("12", true));
        assert_eq!(Settings::read(&Ini::parse(&s.text()), &all()), s);
        assert_eq!(Settings::read(&Ini::parse(""), &all()), Settings::default());
    }
}

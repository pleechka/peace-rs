//! Random presets with everything a preset can have, often enough to meet in every combination.
use std::fmt::Display;

/// SplitMix64. The same seed gives the same presets on every computer.
pub struct Random(pub u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }
    fn chance(&mut self, p: f64) -> bool { self.unit() < p }

    /// Both ends are possible.
    fn whole(&mut self, from: i64, to: i64) -> i64 { from + (self.next() % (to - from + 1) as u64) as i64 }

    fn one<'a>(&mut self, all: &[&'a str]) -> &'a str { all[self.whole(0, all.len() as i64 - 1) as usize] }

    /// A number the way people write it, without zeros at the end.
    fn broken(&mut self, from: f64, to: f64, decimals: usize) -> String {
        let s = format!("{:.decimals$}", from + (to - from) * self.unit());
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s == "-0" { "0" } else { s }.into()
    }
}

struct Preset<'a> { random: &'a mut Random, lines: Vec<String>, general: Vec<String> }

impl Preset<'_> {
    fn some(&mut self, p: f64) -> bool { self.random.chance(p) }
    fn line(&mut self, key: impl Display, value: impl Display) { self.lines.push(format!("{key}={value}")); }
    fn section(&mut self, name: impl Display) { self.lines.push(format!("[{name}]")); }

    /// A setting that only some presets have.
    fn rare(&mut self, key: impl Display, p: f64, value: impl Fn(&mut Random) -> String) {
        let value = value(self.random);
        if self.some(p) { self.general.push(format!("{key}={value}")); }
    }

    fn effects(&mut self) {
        const P: f64 = 0.12;
        fn on(_: &mut Random) -> String { "1".into() }
        fn either(r: &mut Random) -> String { r.whole(0, 1).to_string() }
        fn way(r: &mut Random) -> String { r.whole(1, 2).to_string() }
        fn part(r: &mut Random) -> String { r.broken(0.0, 1.0, 2) }
        fn balance(r: &mut Random) -> String { r.broken(-0.5, 0.5, 2) }
        fn shift(r: &mut Random) -> String { r.broken(-20.0, 20.0, 1) }
        fn gain(r: &mut Random) -> String { r.broken(-15.0, 15.0, 1) }
        for key in ["Crossfeed", "Dampen Left", "Dampen Right"] { self.rare(key, P, part); }
        for key in ["Stereo Balance", "Spatial Balance"] { self.rare(key, 0.2, balance); }
        self.rare("Stereo Amplifying", P, |r| r.broken(1.0, 2.0, 2));
        self.rare("Spatial Setup", 0.5, either);
        self.rare("Reverse", P, on);
        self.rare("Reverse when", 0.5, either);
        self.rare("Upmix", P, way);
        self.rare("Upmix Way", 0.5, either);
        for key in ["Downmix 5.1", "Downmix 7.1"] { self.rare(key, P, on); }
        self.rare("Downmix Way", 0.5, on);
        self.rare("Stereo Widening", P, |r| r.broken(1.0, 40.0, 1));
        self.rare("Echo Count", P, |r| r.whole(1, 6).to_string());
        self.rare("Echo Delay", 0.5, |r| r.broken(10.0, 900.0, 1));
        self.rare("Fake Stereo", P, on);
        self.rare("Fake Stereo Delay", 0.5, |r| r.broken(1.0, 40.0, 1));
        self.rare("Fake Stereo Frequency", 0.5, |r| r.whole(200, 5000).to_string());
        self.rare("Channels Delay", P, |r| r.broken(1.0, 50.0, 1));
        for key in ["Stereo Shift", "Spatial Shift"] { self.rare(key, P, shift); }
        self.rare("Routing", P, |r| r.one(&["R=1.000*L", "L=0.5*R+0.5*C R=L", "SUB=0.25*L+0.25*R"]).into());
        self.rare("Muting", P, |r| r.one(&["L", "R C", "SUB RL RR"]).into());
        self.rare("Muting Type", 0.3, on);
        self.rare("Effects when", 0.4, on);
        self.rare("Crossfeed Simulation", P, way);
        self.rare("Bass Gain", P, gain);
        self.rare("Bass Frequency", 0.5, |r| r.whole(30, 300).to_string());
        self.rare("Bass Target", 0.3, on);
        self.rare("Treble Gain", P, gain);
        self.rare("Treble Frequency", 0.5, |r| r.whole(2000, 12000).to_string());
        self.rare("Swap Speakers", P, way);
        self.rare("Stereo Expanding", P, |r| r.broken(1.0, 30.0, 1));
        self.rare("Mixing Stage", P, on);
    }

    fn surround(&mut self) {
        self.section("Surround");
        self.line("Surround On", 1);
        let way = self.random.whole(0, 1);
        self.line("Surround Way", way);
        let delay = |p: &mut Self, key: String| { let v = p.random.broken(1.0, 20.0, 1); p.line(key, v); };
        for name in ["Center", "Side", "Rear"] {
            for i in 1..9 { if self.some(0.5) { delay(self, format!("{name} Delay {i}")); } }
        }
        for key in ["Front Width", "Side Width", "Rear Width", "Front Level", "Side Level", "Rear Level", "Center Level", "Subwoofer Level"] {
            if self.some(0.5) { let v = self.random.broken(0.0, 2.0, 2); self.line(key, v); }
        }
        for key in ["Sub", "1", "2", "3", "4", "5", "6", "7"] {
            if self.some(0.5) { let v = self.random.whole(40, 9000); self.line(format!("Crossover {key}"), v); }
        }
        delay(self, "Front Delay".into());
        let v = self.random.whole(100, 500);
        self.line("Bass Frequency", v);
    }

    fn upmix(&mut self) {
        self.section("Upmix");
        self.line("Upmix On", 1);
        let (way, speakers, bass) = (self.random.whole(0, 1), self.random.whole(-1, 5), self.random.one(&["0", "1", "0.4", "1.5"]));
        self.line("Upmix Way", way);
        self.line("Upmix Speakers", speakers);
        self.line("Upmix Bass Redirect", bass);
        for key in ["Front Rear", "Left Right"] {
            if self.some(0.7) { let v = self.random.broken(-3.0, 3.0, 2); self.line(format!("Upmix {key}"), v); }
        }
    }

    fn midside(&mut self) {
        self.section("Midside");
        // Peace reads the quality of Mid from the key of Side, so both are the same here.
        let quality = self.random.broken(0.1, 5.0, 2);
        for side in ["Mid", "Side"] {
            let (gain, frequency) = (self.random.broken(-12.0, 12.0, 1), self.random.whole(50, 9000));
            self.line(format!("Midside Gain {side}"), gain);
            self.line(format!("Midside Frequency {side}"), frequency);
            self.line(format!("Midside Quality {side}"), &quality);
        }
    }

    fn speaker(&mut self, number: &str) {
        self.rare(format!("PreAmp{number}"), 0.4, |r| r.broken(-40.0, 40.0, 1));
        self.rare(format!("Delay{number}"), 0.2, |r| r.broken(0.0, 30.0, 1));
        for (key, p) in [("Delay Unit", 0.3), ("Off", 0.1), ("GraphicEQ", 0.15)] { self.rare(format!("{key}{number}"), p, |_| "1".into()); }
        let mut bands: Vec<(i64, i64)> = Vec::new();
        for band in 1..32 { if self.some(0.3) { let kind = if self.some(1.0 / 3.0) { self.random.whole(0, 17) } else { 0 }; bands.push((band, kind)); } }
        // Butterworth and Linkwitz-Riley filters have an order instead of a quality.
        let ordered = |kind: i64| (10..=13).contains(&kind);
        self.section(format!("Frequencies{number}"));
        for (b, _) in &bands {
            let v = if self.some(0.5) { self.random.whole(10, 23000).to_string() } else { self.random.broken(20.0, 900.0, 2) };
            self.line(format!("Frequency{b}"), v);
        }
        self.section(format!("Gains{number}"));
        for (b, _) in &bands { if self.some(0.8) { let v = self.random.broken(-35.0, 35.0, 1); self.line(format!("Gain{b}"), v); } }
        self.section(format!("Qualities{number}"));
        for (b, kind) in &bands {
            if ordered(*kind) { let v = self.random.whole(2, 24); self.line(format!("Quality{b}"), v); }
            else if self.some(0.8) { let v = self.random.broken(0.1, 20.0, 3); self.line(format!("Quality{b}"), v); }
        }
        self.section(format!("Filters{number}"));
        for (b, kind) in &bands { if *kind != 0 { self.line(format!("Filter{b}"), kind); } }
        self.section(format!("Disabled{number}"));
        for (b, _) in &bands { if self.some(0.05) { self.line(format!("Disabled{b}"), 1); } }
    }
}

pub fn preset(random: &mut Random) -> String {
    let mut p = Preset { random, lines: Vec::new(), general: Vec::new() };
    p.effects();
    if p.some(0.2) { p.surround(); }
    if p.some(0.35) { p.upmix(); }
    if p.some(0.12) { p.midside(); }
    if p.some(0.12) { p.lines.extend(["[Commands]", "0=Preamp: -1 dB\tChannel: L", "1=Include: extra.txt", "2=Channel: all"].map(String::from)); }
    let speakers = p.random.whole(0, 5);
    if speakers > 0 { p.section("Speakers"); }
    for i in 0..speakers {
        let targets = p.random.one(&["all", "L", "R", "L R", "SUB", "V1=L+R", "RL RR SL SR", "All", "rc"]);
        p.line(format!("SpeakerId{i}"), i);
        p.line(format!("SpeakerTargets{i}"), targets);
        p.line(format!("SpeakerName{i}"), "x");
    }
    // Without speakers of its own a preset has the nine usual ones.
    for i in 0..if speakers == 0 { 9 } else { speakers } { p.speaker(&if i == 0 { String::new() } else { i.to_string() }); }
    p.lines.push("[General]".into());
    p.lines.append(&mut p.general);
    p.lines.join("\r\n") + "\r\n"
}

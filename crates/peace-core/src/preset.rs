//! Reading and writing `.peace` files (ReadFile and SaveFile in Peace.au3).
use crate::{ini::Ini, model::*, num};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub gain: f64,
    pub preamp: f64,
    pub max_freq: f64,
    pub default_q: f64,
    pub bass_freq: f64,
    pub treble_freq: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { gain: 30.0, preamp: 30.0, max_freq: 22050.0, default_q: 1.41, bass_freq: 100.0, treble_freq: 6000.0 }
    }
}

impl Limits {
    /// Reads the user's limits from `peace.ini`.
    pub fn from_settings(ini: &Ini) -> Self {
        let d = Limits::default();
        let gain = ini.number("GUI", "dB Limit", d.gain);
        Limits {
            gain,
            preamp: ini.number("GUI", "dB Pre Amp Limit", gain),
            max_freq: if ini.number("General", "Allow above 22050", 0.0) != 0.0 { 99999.0 } else { d.max_freq },
            default_q: ini.number("General", "Quality Default Value", d.default_q),
            bass_freq: ini.number("Effects", "Bass Frequency", d.bass_freq),
            treble_freq: ini.number("Effects", "Treble Frequency", d.treble_freq),
        }
    }
}

/// Section and key suffix: the first speaker has none.
fn suffix(i: usize) -> String {
    if i == 0 { String::new() } else { i.to_string() }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.min(hi).max(lo)
}

pub fn read(text: &str, limits: &Limits) -> Config {
    let ini = Ini::parse(text);
    let g = |k: &str, d: f64| ini.number("General", k, d);
    let s = |k: &str, d: f64| ini.number("Surround", k, d);
    let list = |name: &str, d: [f64; 8]| std::array::from_fn(|i| s(&format!("{name} {}", i + 1), d[i]));
    let commands = |k: &str| ini.string("Commands", k).replace('\t', "\r\n");

    let mut speakers = Vec::new();
    while ini.number("Speakers", &format!("SpeakerId{}", speakers.len()), -1.0) > -1.0 {
        let n = speakers.len();
        let get = |k: &str, d: &str| ini.get("Speakers", &format!("{k}{n}")).unwrap_or(d).to_string();
        speakers.push((get("SpeakerTargets", "all"), get("SpeakerName", "All")));
    }
    if speakers.is_empty() {
        speakers = SPEAKERS.iter().map(|(t, n)| (t.to_string(), n.to_string())).collect();
    }
    let speakers = speakers.into_iter().enumerate().map(|(i, (targets, name))| {
        let x = suffix(i);
        let band = |section: &str, key: &str, b: usize, d: f64| ini.number(&format!("{section}{x}"), &format!("{key}{}", b + 1), d);
        Speaker {
            targets,
            name,
            preamp: clamp(g(&format!("PreAmp{x}"), 0.0), -limits.preamp, limits.preamp),
            delay: g(&format!("Delay{x}"), 0.0),
            delay_in_samples: g(&format!("Delay Unit{x}"), 0.0) != 0.0,
            graphic_eq: g(&format!("GraphicEQ{x}"), 0.0) != 0.0,
            off: g(&format!("Off{x}"), 0.0) as i64 & 1 == 1,
            bands: std::array::from_fn(|b| Band {
                freq: clamp(band("Frequencies", "Frequency", b, 0.0), 0.0, limits.max_freq),
                gain: clamp(band("Gains", "Gain", b, 0.0), -limits.gain, limits.gain),
                q: clamp(band("Qualities", "Quality", b, limits.default_q), 0.0, 100000.0),
                filter: Filter::from_number(band("Filters", "Filter", b, 0.0)),
                disabled: band("Disabled", "Disabled", b, 0.0) != 0.0,
            }),
        }
    }).collect();

    let mut slider_props = Vec::new();
    for slider in 1..=MAX_BANDS {
        for prop in 0..5 {
            let key = format!("Slider{slider} {prop}");
            if let Some(v) = ini.get("Sliders", &key).filter(|v| !v.is_empty()) {
                slider_props.push((key, v.to_string()));
            }
        }
    }

    Config {
        id: ini.string("General", "Id"),
        description: ini.string("General", "Description"),
        web_page: ini.string("General", "Web Page"),
        icon: g("Configuration Icon", 0.0),
        hotkey: ini.string("Configuration", "HotKey"),
        device: ini.string("General", "Device"),
        device_guid: ini.string("General", "Device GUID"),
        speakers,
        effects: Effects {
            crossfeed: g("Crossfeed", 1.0),
            dampen_left: g("Dampen Left", 1.0),
            dampen_right: g("Dampen Right", 1.0),
            stereo_balance: g("Stereo Balance", 0.0),
            stereo_amplifying: g("Stereo Amplifying", 1.0),
            spatial_balance: g("Spatial Balance", 0.0),
            spatial_setup: g("Spatial Setup", 0.0),
            reverse: if g("Reverse", 0.0) == 0.0 { 0.0 } else { g("Reverse when", 0.0) + 1.0 },
            upmix: g("Upmix", 0.0),
            upmix_way: g("Upmix Way", 0.0),
            downmix_51: g("Downmix 5.1", 0.0),
            downmix_71: g("Downmix 7.1", 0.0),
            downmix_way: g("Downmix Way", 0.0),
            stereo_widening: g("Stereo Widening", 0.0),
            echo_count: g("Echo Count", 0.0),
            echo_delay: g("Echo Delay", 500.0),
            fake_stereo: g("Fake Stereo", 0.0),
            fake_stereo_delay: g("Fake Stereo Delay", 20.0),
            fake_stereo_freq: g("Fake Stereo Frequency", 1000.0),
            channels_delay: g("Channels Delay", 0.0),
            stereo_shift: g("Stereo Shift", 0.0),
            spatial_shift: g("Spatial Shift", 0.0),
            routing: ini.string("General", "Routing"),
            muting: ini.string("General", "Muting"),
            muting_type: g("Muting Type", 0.0),
            effects_when: g("Effects when", 0.0),
            crossfeed_simulation: g("Crossfeed Simulation", 0.0),
            bass_gain: g("Bass Gain", 0.0),
            bass_freq: g("Bass Frequency", limits.bass_freq),
            bass_target: g("Bass Target", 0.0),
            treble_gain: g("Treble Gain", 0.0),
            treble_freq: g("Treble Frequency", limits.treble_freq),
            swap_speakers: g("Swap Speakers", 0.0),
            stereo_expanding: g("Stereo Expanding", 0.0),
            mixing_stage: g("Mixing Stage", 0.0),
        },
        surround: Surround {
            on: s("Surround On", 0.0),
            way: s("Surround Way", 1.0),
            front_delay: s("Front Delay", 9.0),
            sub_delay: s("Subwoofer Delay", 8.0),
            center_delay: list("Center Delay", [13.0, 12.0, 10.0, 9.0, 9.1, 11.0, 14.0, 14.0]),
            side_delay: list("Side Delay", [11.0, 10.0, 9.0, 11.0, 12.0, 10.0, 9.0, 8.0]),
            rear_delay: list("Rear Delay", [15.0, 14.0, 15.0, 16.0, 17.0, 18.0, 17.0, 16.0]),
            width: [s("Front Width", 0.0), s("Side Width", 0.4), s("Rear Width", 0.6)],
            bass_freq: s("Bass Frequency", 350.0),
            level: [s("Front Level", 1.0), s("Side Level", 1.0), s("Rear Level", 1.0), s("Center Level", 1.2), s("Subwoofer Level", 1.0)],
            crossover: [
                s("Crossover Sub", 65.0), s("Crossover 1", 125.0), s("Crossover 2", 250.0), s("Crossover 3", 500.0),
                s("Crossover 4", 1000.0), s("Crossover 5", 2000.0), s("Crossover 6", 4000.0), s("Crossover 7", 8000.0),
            ],
        },
        upmix: Upmix {
            on: ini.number("Upmix", "Upmix On", 0.0),
            way: ini.number("Upmix", "Upmix Way", 0.0),
            speakers: ini.number("Upmix", "Upmix Speakers", -1.0),
            front_rear: ini.number("Upmix", "Upmix Front Rear", 0.0),
            left_right: ini.number("Upmix", "Upmix Left Right", 0.0),
            bass_redirect: ini.number("Upmix", "Upmix Bass Redirect", 1.0),
        },
        midside: Midside {
            // Peace 1.7.0.12 reads the mid quality from the "Side" key by mistake,
            // so a saved mid quality was lost. It is read from its own key here.
            mid: [
                ini.number("Midside", "Midside Gain Mid", 0.0),
                ini.number("Midside", "Midside Frequency Mid", 2000.0),
                ini.number("Midside", "Midside Quality Mid", 0.7),
            ],
            side: [
                ini.number("Midside", "Midside Gain Side", 0.0),
                ini.number("Midside", "Midside Frequency Side", 2000.0),
                ini.number("Midside", "Midside Quality Side", 0.7),
            ],
        },
        commands_before: commands("0"),
        commands_after: commands("1"),
        commands_after_device: commands("2"),
        slider_props,
    }
}

type Section = (String, Vec<(String, String)>);

/// The whole file as text; encode it with [`crate::ini::encode`].
pub fn write(c: &Config) -> String {
    let mut out: Vec<Section> = Vec::new();
    let mut general: Vec<(String, String)> = Vec::new();
    {
        let mut text = |k: &str, v: &str| if !v.is_empty() { general.push((k.into(), v.into())) };
        text("Id", &c.id);
        text("Description", &c.description);
        text("Web Page", &c.web_page);
        if c.icon > 0.0 { text("Configuration Icon", &num::text(c.icon)); }
        text("Device", &c.device);
        text("Device GUID", &c.device_guid);
    }
    let e = &c.effects;
    let mut put = |cond: bool, k: &str, v: f64| if cond { general.push((k.into(), num::text(v))) };
    put(e.crossfeed < 1.0, "Crossfeed", e.crossfeed);
    put(e.dampen_left < 1.0, "Dampen Left", e.dampen_left);
    put(e.dampen_right < 1.0, "Dampen Right", e.dampen_right);
    put(e.stereo_balance != 0.0, "Stereo Balance", e.stereo_balance);
    put(e.stereo_amplifying > 1.0, "Stereo Amplifying", e.stereo_amplifying);
    put(e.spatial_balance != 0.0, "Spatial Balance", e.spatial_balance);
    put(e.spatial_setup == 1.0, "Spatial Setup", 1.0);
    put(e.reverse >= 1.0, "Reverse", 1.0);
    put(e.reverse >= 1.0, "Reverse when", if e.reverse == 1.0 { 0.0 } else { 1.0 });
    put(e.upmix > 0.0, "Upmix", e.upmix);
    put(e.upmix > 0.0, "Upmix Way", e.upmix_way);
    put(e.downmix_51 == 1.0, "Downmix 5.1", 1.0);
    put(e.downmix_71 == 1.0, "Downmix 7.1", 1.0);
    put((e.downmix_51 == 1.0 || e.downmix_71 == 1.0) && e.downmix_way == 1.0, "Downmix Way", 1.0);
    put(e.stereo_widening > 0.0, "Stereo Widening", e.stereo_widening);
    put(e.echo_count > 0.0, "Echo Count", e.echo_count);
    put(e.echo_count > 0.0, "Echo Delay", e.echo_delay);
    put(e.fake_stereo == 1.0, "Fake Stereo", 1.0);
    put(e.fake_stereo == 1.0, "Fake Stereo Delay", e.fake_stereo_delay);
    put(e.fake_stereo == 1.0, "Fake Stereo Frequency", e.fake_stereo_freq);
    put(e.channels_delay > 0.0, "Channels Delay", e.channels_delay);
    put(e.stereo_shift != 0.0, "Stereo Shift", e.stereo_shift);
    put(e.spatial_shift != 0.0, "Spatial Shift", e.spatial_shift);
    if !e.routing.is_empty() { general.push(("Routing".into(), e.routing.clone())); }
    if !e.muting.is_empty() { general.push(("Muting".into(), e.muting.clone())); }
    let mut put = |cond: bool, k: &str, v: f64| if cond { general.push((k.into(), num::text(v))) };
    put(e.muting_type > 0.0, "Muting Type", e.muting_type);
    put(e.effects_when > 0.0, "Effects when", e.effects_when);
    put(e.crossfeed_simulation > 0.0, "Crossfeed Simulation", e.crossfeed_simulation);
    put(e.bass_gain != 0.0, "Bass Gain", e.bass_gain);
    put(e.bass_gain != 0.0, "Bass Frequency", e.bass_freq);
    put(e.bass_gain != 0.0, "Bass Target", e.bass_target);
    put(e.treble_gain != 0.0, "Treble Gain", e.treble_gain);
    put(e.treble_gain != 0.0, "Treble Frequency", e.treble_freq);
    put(e.swap_speakers > 0.0, "Swap Speakers", e.swap_speakers);
    put(e.stereo_expanding > 0.0, "Stereo Expanding", e.stereo_expanding);
    put(e.mixing_stage > 0.0, "Mixing Stage", e.mixing_stage);

    let s = &c.surround;
    if s.on != 0.0 {
        let mut v = vec![("Surround On".to_string(), 1.0), ("Surround Way".into(), s.way), ("Front Delay".into(), s.front_delay), ("Subwoofer Delay".into(), s.sub_delay)];
        for (name, d) in [("Center Delay", &s.center_delay), ("Side Delay", &s.side_delay), ("Rear Delay", &s.rear_delay)] {
            v.extend(d.iter().enumerate().map(|(i, x)| (format!("{name} {}", i + 1), *x)));
        }
        v.extend(["Front Width", "Side Width", "Rear Width"].iter().zip(s.width).map(|(k, x)| (k.to_string(), x)));
        v.push(("Bass Frequency".into(), s.bass_freq));
        v.extend(["Front Level", "Side Level", "Rear Level", "Center Level", "Subwoofer Level"].iter().zip(s.level).map(|(k, x)| (k.to_string(), x)));
        v.extend(s.crossover.iter().enumerate().map(|(i, x)| (if i == 0 { "Crossover Sub".into() } else { format!("Crossover {i}") }, *x)));
        out.push(("Surround".into(), numbers(v)));
    }
    let u = &c.upmix;
    if u.on != 0.0 {
        out.push(("Upmix".into(), numbers([
            ("Upmix On", u.on), ("Upmix Way", u.way), ("Upmix Speakers", u.speakers), ("Upmix Front Rear", u.front_rear),
            ("Upmix Left Right", u.left_right), ("Upmix Bass Redirect", u.bass_redirect),
        ])));
    }
    let m = &c.midside;
    if m.mid[1] != m.side[1] {
        out.push(("Midside".into(), numbers([
            ("Midside Gain Mid", m.mid[0]), ("Midside Frequency Mid", m.mid[1]), ("Midside Quality Mid", m.mid[2]),
            ("Midside Gain Side", m.side[0]), ("Midside Frequency Side", m.side[1]), ("Midside Quality Side", m.side[2]),
        ])));
    }
    let commands: Vec<_> = [("0", &c.commands_before), ("1", &c.commands_after), ("2", &c.commands_after_device)]
        .into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.replace("\r\n", "\t"))).collect();
    if !commands.is_empty() {
        out.push(("Commands".into(), commands));
    }

    let mut names = Vec::new();
    for (i, sp) in c.speakers.iter().enumerate() {
        let x = suffix(i);
        names.push((format!("SpeakerId{i}"), i.to_string()));
        names.push((format!("SpeakerTargets{i}"), sp.targets.clone()));
        names.push((format!("SpeakerName{i}"), sp.name.clone()));
        let mut put = |cond: bool, k: &str, v: f64| if cond { general.push((format!("{k}{x}"), num::text(v))) };
        put(sp.preamp != 0.0, "PreAmp", sp.preamp);
        put(sp.delay > 0.0, "Delay", sp.delay);
        put(sp.graphic_eq, "GraphicEQ", 1.0);
        put(sp.delay_in_samples, "Delay Unit", 1.0);
        put(sp.off, "Off", 1.0);
        let mut section = |name: &str, key: &str, value: &dyn Fn(&Band) -> Option<f64>| {
            let v: Vec<_> = sp.bands.iter().enumerate()
                .filter_map(|(b, band)| value(band).map(|v| (format!("{key}{}", b + 1), num::text(v)))).collect();
            if !v.is_empty() { out.push((format!("{name}{x}"), v)); }
        };
        section("Frequencies", "Frequency", &|b| (b.freq > 0.0).then_some(b.freq));
        section("Gains", "Gain", &|b| (b.gain != 0.0).then_some(b.gain));
        section("Qualities", "Quality", &|b| (b.freq > 0.0 && b.q != 0.0).then_some(b.q));
        section("Filters", "Filter", &|b| (b.filter != Filter::Peak).then_some(b.filter as u8 as f64));
        section("Disabled", "Disabled", &|b| b.disabled.then_some(1.0));
    }
    out.push(("General".into(), general));
    out.push(("Speakers".into(), names));
    if !c.slider_props.is_empty() { out.push(("Sliders".into(), c.slider_props.clone())); }
    if !c.hotkey.is_empty() { out.push(("Configuration".into(), vec![("HotKey".into(), c.hotkey.clone())])); }

    let mut text = String::new();
    for (name, keys) in out {
        text += &format!("[{name}]\r\n");
        for (k, v) in keys { text += &format!("{k}={v}\r\n"); }
    }
    text
}

fn numbers<K: Into<String>>(v: impl IntoIterator<Item = (K, f64)>) -> Vec<(String, String)> {
    v.into_iter().map(|(k, x)| (k.into(), num::text(x))).collect()
}

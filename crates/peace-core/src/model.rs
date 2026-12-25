//! One equalizer configuration, as held in a `.peace` file.

pub const MAX_BANDS: usize = 31;
pub const MIN_BANDS: usize = 7;
pub const SPEAKERS: [(&str, &str); 9] = [
    ("all", "All"), ("L", "Left"), ("R", "Right"), ("C", "Center"), ("SUB", "Subwoofer"),
    ("RL", "Left rear"), ("RR", "Right rear"), ("SL", "Left side"), ("SR", "Right side"),
];

/// Filter kinds, in the numbering used by preset files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Filter {
    Peak, LowPass, HighPass, BandPass, LowShelf, HighShelf, Notch, AllPass,
    LowShelfSlope, HighShelfSlope, ButterworthLow, ButterworthHigh,
    LinkwitzLow, LinkwitzHigh, LowShelfCenterQ, HighShelfCenterQ, LowShelfQ, HighShelfQ,
}

impl Filter {
    pub const ALL: [Filter; 18] = {
        use Filter::*;
        [Peak, LowPass, HighPass, BandPass, LowShelf, HighShelf, Notch, AllPass,
         LowShelfSlope, HighShelfSlope, ButterworthLow, ButterworthHigh,
         LinkwitzLow, LinkwitzHigh, LowShelfCenterQ, HighShelfCenterQ, LowShelfQ, HighShelfQ]
    };
    pub fn from_number(n: f64) -> Filter {
        Self::ALL.get(n.max(0.0) as usize).copied().unwrap_or(Filter::Peak)
    }
    /// Equalizer APO's name, whether a gain applies, whether a quality applies.
    pub fn spec(self) -> (&'static str, bool, bool) {
        use Filter::*;
        match self {
            Peak => ("PK", true, true),
            LowPass => ("LPQ", false, true),
            HighPass => ("HPQ", false, true),
            BandPass => ("BP", false, true),
            LowShelf => ("LS", true, false),
            HighShelf => ("HS", true, false),
            Notch => ("NO", false, true),
            AllPass => ("AP", false, true),
            LowShelfSlope => ("LSC", true, true),
            HighShelfSlope => ("HSC", true, true),
            ButterworthLow | LinkwitzLow => ("LPQ", false, true),
            ButterworthHigh | LinkwitzHigh => ("HPQ", false, true),
            LowShelfCenterQ => ("LSC", true, true),
            HighShelfCenterQ => ("HSC", true, true),
            LowShelfQ => ("LS", true, true),
            HighShelfQ => ("HS", true, true),
        }
    }
    pub fn is_cascade(self) -> bool {
        (10..=13).contains(&(self as u8))
    }
    /// (cascades, second-order sections, has a first-order pair, order used for Q)
    pub fn cascade(self, q: f64) -> (usize, usize, bool, f64) {
        let half = (q / 2.0).floor() as usize;
        match self {
            Filter::ButterworthLow | Filter::ButterworthHigh => (1, half, false, q),
            _ => (2, half / 2, half % 2 == 1, q / 2.0),
        }
    }
}

/// Quality of section `k` in a Butterworth filter of order `n`.
pub fn butterworth_q(k: usize, n: f64) -> f64 {
    1.0 / (-2.0 * (std::f64::consts::PI * (2.0 * k as f64 + n - 1.0) / (2.0 * n)).cos())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// 0 means the slider is not in use.
    pub freq: f64,
    pub gain: f64,
    pub q: f64,
    pub filter: Filter,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Speaker {
    pub targets: String,
    pub name: String,
    pub preamp: f64,
    pub delay: f64,
    pub delay_in_samples: bool,
    pub graphic_eq: bool,
    pub off: bool,
    pub bands: [Band; MAX_BANDS],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub crossfeed: f64,
    pub dampen_left: f64,
    pub dampen_right: f64,
    pub stereo_balance: f64,
    pub stereo_amplifying: f64,
    pub spatial_balance: f64,
    pub spatial_setup: f64,
    /// 0 off, 1 after the filters, 2 before them.
    pub reverse: f64,
    pub upmix: f64,
    pub upmix_way: f64,
    pub downmix_51: f64,
    pub downmix_71: f64,
    pub downmix_way: f64,
    pub stereo_widening: f64,
    pub echo_count: f64,
    pub echo_delay: f64,
    pub fake_stereo: f64,
    pub fake_stereo_delay: f64,
    pub fake_stereo_freq: f64,
    pub channels_delay: f64,
    pub stereo_shift: f64,
    pub spatial_shift: f64,
    pub routing: String,
    pub muting: String,
    pub muting_type: f64,
    /// 0 before the filters, 1 after them.
    pub effects_when: f64,
    pub crossfeed_simulation: f64,
    pub bass_gain: f64,
    pub bass_freq: f64,
    pub bass_target: f64,
    pub treble_gain: f64,
    pub treble_freq: f64,
    pub swap_speakers: f64,
    pub stereo_expanding: f64,
    pub mixing_stage: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Surround {
    pub on: f64,
    pub way: f64,
    pub front_delay: f64,
    pub sub_delay: f64,
    pub center_delay: [f64; 8],
    pub side_delay: [f64; 8],
    pub rear_delay: [f64; 8],
    /// Front, side, rear.
    pub width: [f64; 3],
    pub bass_freq: f64,
    /// Front, side, rear, center, subwoofer.
    pub level: [f64; 5],
    /// Subwoofer first, then 1 to 7.
    pub crossover: [f64; 8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Upmix {
    pub on: f64,
    pub way: f64,
    pub speakers: f64,
    pub front_rear: f64,
    pub left_right: f64,
    pub bass_redirect: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Midside {
    pub mid: [f64; 3],
    pub side: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub id: String,
    pub description: String,
    pub web_page: String,
    pub icon: f64,
    pub hotkey: String,
    pub device: String,
    pub device_guid: String,
    pub speakers: Vec<Speaker>,
    pub effects: Effects,
    pub surround: Surround,
    pub upmix: Upmix,
    pub midside: Midside,
    pub commands_before: String,
    pub commands_after_device: String,
    pub commands_after: String,
    /// `[Sliders]` lines (names and colours), kept as they were.
    pub slider_props: Vec<(String, String)>,
}

impl Config {
    /// Number of sliders to show: the highest one in use, at least seven.
    pub fn bands_shown(&self) -> usize {
        self.speakers.iter()
            .flat_map(|s| s.bands.iter().rposition(|b| b.freq > 0.0))
            .map(|i| i + 1).max().unwrap_or(0).max(MIN_BANDS)
    }
}

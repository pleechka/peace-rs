//! The graph: what it shows, how it is drawn, and the control that follows the mouse.
use crate::{picture::GdiPlus, skin, win};
use peace_core::{dsp, ini::Ini, model::Band, rew::Measurement};
use std::{path::Path, rc::Rc};
use windows::{
    core::{w, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::SHCreateMemStream, WindowsAndMessaging::*},
    },
};

pub const CLASS: PCWSTR = w!("PeaceRsPlot");
/// Hands over a new `Scene` (a pointer to a boxed one).
const SCENE: u32 = WM_APP + 1;

/// Codes the control sends to its window with WM_COMMAND.
pub const PRESS: u16 = 0x101;
pub const MOVE: u16 = 0x102;
pub const RELEASE: u16 = 0x103;
pub const RIGHT: u16 = 0x104;
pub const ROLL: u16 = 0x105;
/// The wheel with Ctrl.
pub const ROLL_QUALITY: u16 = 0x106;
pub const HOVER: u16 = 0x107;
/// A click with Alt.
pub const SAVE: u16 = 0x108;

// ---------------------------------------------------------------- settings

/// Peace's names of the settings in "GUI graph", in the order of the numbers below.
const SWITCHES: [(&str, bool); 7] = [("Add Pre Amp", false), ("Adjust Gains", false), ("Adjust Frequencies", false), ("Add Bass Treble", false), ("Measurement Inverse", false), ("Overlay Inverse", true), ("Show Grid", true)];
pub const PREAMP: usize = 0;
pub const GAINS: usize = 1;
pub const FREQUENCIES: usize = 2;
pub const BASS: usize = 3;
pub const INVERSE: usize = 4;
pub const FLIP: usize = 5;
pub const GRID: usize = 6;

const NUMBERS: [(&str, f64); 22] = [
    ("Measurement Range", 15.0), ("Measurement Offset", 0.0), ("Overlay Transparency", 0.5), ("Overlay Offset X", 0.0), ("Overlay Offset Y", 0.0), ("Overlay Size X", 1.0), ("Overlay Size Y", 1.0),
    ("Range", 3.32), ("Start", 1.0), ("Step", 5.0), ("Step Adjusting", 10.0), ("Measurement Step", 2.0), ("Pixel", 2.0), ("Measurement Pixel", 1.0), ("Axis", 1.0), ("Font Size", 7.0),
    ("Gain Limit", 0.0), ("Gain Scale", 5.0), ("Handle Size", 10.0), ("Frequencies Set", 2.0), ("Gain Delta", 1.0), ("Frequency Delta", 0.5),
];
pub const MEASURE_RANGE: usize = 0;
pub const MEASURE_OFFSET: usize = 1;
pub const VEIL: usize = 2;
pub const MOVE_X: usize = 3;
pub const MOVE_Y: usize = 4;
pub const SIZE_X: usize = 5;
pub const SIZE_Y: usize = 6;
/// Both as powers of ten.
pub const RANGE: usize = 7;
pub const START: usize = 8;
pub const STEP: usize = 9;
pub const STEP_DRAGGING: usize = 10;
pub const STEP_MEASURE: usize = 11;
pub const PEN: usize = 12;
pub const PEN_MEASURE: usize = 13;
pub const PEN_AXIS: usize = 14;
pub const FONT: usize = 15;
pub const LIMIT: usize = 16;
pub const SCALE: usize = 17;
pub const DOT: usize = 18;
pub const SET: usize = 19;
pub const GAIN_DELTA: usize = 20;
pub const FREQUENCY_DELTA: usize = 21;
const QUALITY: (&str, f64) = ("Quality Delta", 10.0);

/// The colours can come from a theme.
const COLORS: [(&str, i32); 9] = [
    ("Color", 0x00C000), ("Measurement Color", 0x0040E0), ("Axis Color", 0), ("Grid Color", 0), ("Clear Color", -1), ("Label Color", 0),
    ("Gain Handle Color", 0x0000A0), ("Frequency Handle Color", 0xA00000), ("Selected Handle Color", 0xA0A000),
];
pub const CURVE: usize = 0;
pub const MEASURE: usize = 1;
pub const AXIS: usize = 2;
pub const LINES: usize = 3;
pub const BACK: usize = 4;
pub const LABELS: usize = 5;
pub const GAIN_HANDLE: usize = 6;
pub const FREQUENCY_HANDLE: usize = 7;
pub const CHOSEN: usize = 8;

const SECTION: &str = "GUI graph";

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub on: [bool; SWITCHES.len()],
    pub n: [f64; NUMBERS.len()],
    pub quality_delta: f64,
    /// 0xRRGGBB, or -1 for the colour of the window.
    pub colors: [i32; COLORS.len()],
}

impl Default for Settings {
    fn default() -> Self { Settings::read(&Ini::default(), |_, _| None, 15.0) }
}

impl Settings {
    /// `theme` is asked first for the colours; `limit` is the largest gain of a slider.
    pub fn read(ini: &Ini, theme: impl Fn(&str, &str) -> Option<String>, limit: f64) -> Self {
        let mut n = NUMBERS.map(|(key, default)| ini.number(SECTION, key, if key == NUMBERS[MEASURE_RANGE].0 { limit } else { default }));
        for (i, low, high) in [
            (VEIL, 0.0, 0.95), (MOVE_X, -9.99, 9.99), (MOVE_Y, -9.99, 9.99), (SIZE_X, 0.01, 99.99), (SIZE_Y, 0.01, 99.99), (RANGE, 0.001, 5.0), (START, 0.0, 5.0), (STEP, 1.0, 30.0), (STEP_DRAGGING, 1.0, 30.0), (STEP_MEASURE, 1.0, 30.0),
            (PEN, 1.0, 10.0), (PEN_MEASURE, 1.0, 10.0), (PEN_AXIS, 1.0, 10.0), (FONT, 4.0, 15.0), (SCALE, 1.0, 15.0), (DOT, 7.0, 20.0), (SET, 1.0, 6.0), (GAIN_DELTA, 0.01, 99.99), (FREQUENCY_DELTA, 0.01, 99.99),
        ] { n[i] = n[i].clamp(low, high); }
        // At least 5 dB have to be seen.
        n[LIMIT] = n[LIMIT].clamp(5.0 - limit, 100.0);
        let color = |(key, default): (&str, i32)| {
            let text = theme(SECTION, key).or_else(|| ini.get(SECTION, key).map(String::from)).unwrap_or_default();
            match text.trim() { "" => default, "-1" => -1, t => skin::color(t).map_or(default, |c| c as i32) }
        };
        Settings { on: SWITCHES.map(|(key, default)| ini.number(SECTION, key, default as i32 as f64) == 1.0), n, quality_delta: ini.number(SECTION, QUALITY.0, QUALITY.1).clamp(0.1, 99.9), colors: COLORS.map(color) }
    }

    /// Key, value and whether it belongs to the colours.
    pub fn entries(&self) -> Vec<(&'static str, String, bool)> {
        let text = peace_core::num::text;
        SWITCHES.iter().zip(self.on).map(|(s, on)| (s.0, (on as u8).to_string(), false))
            .chain(NUMBERS.iter().zip(self.n).map(|(s, v)| (s.0, text(v), false)))
            .chain([(QUALITY.0, text(self.quality_delta), false)])
            .chain(COLORS.iter().zip(self.colors).map(|(s, c)| (s.0, c.to_string(), true)))
            .collect()
    }

    pub fn default_colors(&mut self) { self.colors = COLORS.map(|c| c.1); }
    /// Frequencies at even distances, not their logarithms.
    pub fn linear(&self) -> bool { matches!(self.n[SET] as i32, 3 | 6) }
    /// Lowest and highest frequency.
    pub fn span(&self) -> (f64, f64) { (10f64.powf(self.n[START]), 10f64.powf(self.n[START] + self.n[RANGE])) }
    pub fn section() -> &'static str { SECTION }
}

/// Frequencies with a line and a label.
fn frequencies(set: i32) -> &'static [(f64, &'static str)] {
    match set {
        1 => &[(15.6, "15.6Hz"), (31.3, "31.3Hz"), (62.5, "62.5Hz"), (125.0, "125Hz"), (250.0, "250Hz"), (500.0, "500Hz"), (1000.0, "1kHz"), (2000.0, "2kHz"), (4000.0, "4kHz"), (8000.0, "8kHz"), (16000.0, "16kHz")],
        3 => &[(0.0, "0Hz"), (2500.0, "2.5kHz"), (5000.0, "5kHz"), (7500.0, "7.5kHz"), (10000.0, "10kHz"), (12500.0, "12.5kHz"), (15000.0, "15kHz"), (17500.0, "17.5kHz"), (20000.0, "20kHz")],
        4 => &[
            (15.6, "15.6Hz"), (22.1, "22.1Hz"), (31.3, "31.3Hz"), (44.2, "44.2Hz"), (62.5, "62.5Hz"), (88.4, "88.4Hz"), (125.0, "125Hz"), (176.8, "176.8Hz"), (250.0, "250Hz"), (353.0, "353Hz"), (500.0, "500Hz"),
            (707.0, "707Hz"), (1000.0, "1kHz"), (1414.0, "1.4kHz"), (2000.0, "2kHz"), (2800.0, "2.8kHz"), (4000.0, "4kHz"), (5700.0, "5.7kHz"), (8000.0, "8kHz"), (11300.0, "11.3kHz"), (16000.0, "16kHz"),
        ],
        5 => &[
            (10.0, "10Hz"), (14.1, "14.1Hz"), (20.0, "20Hz"), (31.6, "31.6Hz"), (50.0, "50Hz"), (70.7, "70.7Hz"), (100.0, "100Hz"), (141.4, "141.4Hz"), (200.0, "200Hz"), (316.2, "316.2Hz"), (500.0, "500Hz"),
            (707.0, "707Hz"), (1000.0, "1kHz"), (1400.0, "1.4kHz"), (2000.0, "2kHz"), (3100.0, "3.1kHz"), (5000.0, "5kHz"), (7000.0, "7kHz"), (10000.0, "10kHz"), (14000.0, "14kHz"), (20000.0, "20kHz"),
        ],
        6 => &[
            (0.0, "0Hz"), (1250.0, "1.25kHz"), (2500.0, "2.5kHz"), (3750.0, "3.75kHz"), (5000.0, "5kHz"), (6250.0, "6.25kHz"), (7500.0, "7.5kHz"), (8750.0, "8.75kHz"), (10000.0, "10kHz"), (11250.0, "11.25kHz"),
            (12500.0, "12.5kHz"), (13750.0, "13.75kHz"), (15000.0, "15kHz"), (16250.0, "16.25kHz"), (17500.0, "17.5kHz"), (18750.0, "18.75kHz"), (20000.0, "20kHz"),
        ],
        _ => &[(10.0, "10Hz"), (20.0, "20Hz"), (50.0, "50Hz"), (100.0, "100Hz"), (200.0, "200Hz"), (500.0, "500Hz"), (1000.0, "1kHz"), (2000.0, "2kHz"), (5000.0, "5kHz"), (10000.0, "10kHz"), (20000.0, "20kHz")],
    }
}

// ---------------------------------------------------------------- what is shown

/// A dot that stands for a slider.
#[derive(Debug, Clone, Copy)]
pub struct Handle { pub band: usize, pub freq: f64, pub gain: f64, /** Whether its gain can be changed. */ pub has_gain: bool, pub chosen: bool }

#[derive(Default)]
pub struct Scene {
    pub settings: Settings,
    /// The highest gain in the graph.
    pub limit: f64,
    pub bands: Vec<Band>,
    /// The sliders are points of a curve, not filters.
    pub graphic: bool,
    /// Added to all gains.
    pub base: f64,
    pub rate: f64,
    pub handles: Vec<Handle>,
    pub dragging: bool,
    /// Shown while the equalizer is off.
    pub off: &'static str,
    pub device: String,
    pub measurement: Option<Rc<Measurement>>,
    pub overlay: Option<Rc<Overlay>>,
    /// Curves of the hearing test. They take the place of everything else.
    pub results: Option<Results>,
}

pub struct Results {
    /// The value in the middle; `limit` is the distance to the top.
    pub middle: f64,
    /// Colour, and pairs of frequency and value.
    pub curves: Vec<(i32, Vec<(f64, f64)>)>,
}

/// Where the graph is in its control, and what its sides stand for.
#[derive(Debug, Clone, Copy)]
pub struct Frame { x: f64, y: f64, w: f64, h: f64, low: f64, high: f64, linear: bool, limit: f64, middle: f64 }

impl Frame {
    fn new(scene: &Scene, (w, h): (i32, i32)) -> Frame {
        let font = scene.settings.n[FONT];
        let (x, y) = ((if scene.results.is_some() { 40.0 } else { 32.0 } * font / 7.0).round(), (18.0 * font / 7.0).round());
        Frame { w: (w as f64 - 2.0 * x).max(10.0), h: (h as f64 - 2.0 * y).max(10.0), ..Frame::bare(scene, (x, y), (10, 10)) }
    }
    /// Without room for labels.
    fn bare(scene: &Scene, (x, y): (f64, f64), (w, h): (i32, i32)) -> Frame {
        let (low, high) = scene.settings.span();
        Frame { x, y, w: w as f64, h: h as f64, low, high, linear: scene.settings.linear(), limit: scene.limit.max(1.0), middle: scene.results.as_ref().map_or(0.0, |r| r.middle) }
    }
    pub fn x_of(&self, freq: f64) -> f64 {
        self.x + self.w * if self.linear { (freq - self.low) / (self.high - self.low) } else { (freq.max(1e-3) / self.low).ln() / (self.high / self.low).ln() }
    }
    pub fn freq_at(&self, x: f64) -> f64 {
        let part = (x - self.x) / self.w;
        if self.linear { self.low + (self.high - self.low) * part } else { self.low * (self.high / self.low).powf(part) }
    }
    pub fn y_of(&self, gain: f64) -> f64 { self.y + self.h / 2.0 * (1.0 - (gain - self.middle).clamp(-self.limit, self.limit) / self.limit) }
    /// The change of the gain that belongs to a distance.
    pub fn gain_per(&self, pixels: f64) -> f64 { -2.0 * self.limit * pixels / self.h }
    pub fn size(&self) -> (f64, f64) { (self.w, self.h) }
    pub fn holds(&self, x: f64, y: f64) -> bool { (self.x..=self.x + self.w).contains(&x) && (self.y..=self.y + self.h).contains(&y) }
}

/// Points of the curve on the screen, and its highest gain.
fn curve(s: &Scene, f: &Frame) -> (Vec<PointF>, f64) {
    let point = |x: f64, gain: f64| PointF { X: x as f32, Y: f.y_of(gain) as f32 };
    let mut top = f64::MIN;
    if s.graphic {
        let mut all: Vec<&Band> = s.bands.iter().filter(|b| b.freq > 0.0).collect();
        all.sort_by(|a, b| a.freq.total_cmp(&b.freq));
        let points = all.iter().map(|b| {
            let gain = b.gain + s.base;
            top = top.max(gain);
            point(f.x_of(b.freq).clamp(f.x, f.x + f.w), gain)
        }).collect();
        return (points, if all.is_empty() { 0.0 } else { top });
    }
    let places = steps(f.w, s.settings.n[if s.dragging { STEP_DRAGGING } else { STEP }]);
    let freqs: Vec<f64> = places.iter().map(|x| f.freq_at(f.x + x)).collect();
    let points = dsp::gains(&s.bands, &freqs, s.rate).into_iter().zip(places).map(|(gain, x)| {
        top = top.max(gain + s.base);
        point(f.x + x, gain + s.base)
    }).collect();
    (points, top)
}

/// Places from the left to the right end.
fn steps(width: f64, step: f64) -> Vec<f64> {
    let n = (width / step).ceil().max(1.0) as usize;
    (0..=n).map(|i| (i as f64 * step).min(width)).collect()
}

fn measured(s: &Scene, m: &Measurement, f: &Frame) -> Vec<PointF> {
    let n = &s.settings.n;
    let places = steps(f.w, n[STEP_MEASURE]);
    let count = places.len();
    places.into_iter().filter_map(|x| {
        let part = m.at(f.freq_at(f.x + x), count)?;
        let gain = n[MEASURE_OFFSET] + n[MEASURE_RANGE] * if s.settings.on[INVERSE] { 1.0 - part } else { part };
        Some(PointF { X: (f.x + x) as f32, Y: f.y_of(gain) as f32 })
    }).collect()
}

// ---------------------------------------------------------------- pictures

/// PNG files that only hold a curve have this ending in Peace.
pub const CURVE_FILE: &str = "pglpng";

/// A picture that lies under the curve.
pub struct Overlay { image: *mut GpImage, /** What a saved curve says about itself. */ pub tags: Vec<(String, f64)>, _gdi: GdiPlus }

impl Overlay {
    pub fn open(file: &Path) -> Option<Overlay> {
        let data = std::fs::read(file).ok()?;
        let gdi = GdiPlus::start();
        let mut image = std::ptr::null_mut();
        // SAFETY: the stream copies the data; the picture is released in `drop`.
        unsafe {
            let stream = SHCreateMemStream(Some(&data))?;
            if GdipCreateBitmapFromStream(&stream, &mut image) != Ok { return None; }
            let tags = tags(image as _).lines().filter_map(|l| l.split_once('=')).filter_map(|(k, v)| Some((k.to_string(), v.trim().parse().ok()?))).collect();
            Some(Overlay { image: image as _, tags, _gdi: gdi })
        }
    }
    pub fn tag(&self, name: &str) -> Option<f64> { self.tags.iter().find(|t| t.0 == name).map(|t| t.1) }
    /// Turns the picture upside down.
    pub fn flip(&self) {
        // SAFETY: an own picture that nobody draws at the moment.
        unsafe { GdipImageRotateFlip(self.image, RotateNoneFlipY); }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: created in `open`; GDI+ is still loaded.
        unsafe { GdipDisposeImage(self.image); }
    }
}

/// The description in a picture.
unsafe fn tags(image: *mut GpImage) -> String {
    let mut size = 0;
    if GdipGetPropertyItemSize(image, PropertyTagImageDescription, &mut size) != Ok || size as usize <= size_of::<PropertyItem>() { return String::new(); }
    // Eight bytes at once, so the head of the item is at a proper address.
    let mut buffer = vec![0u64; size as usize / 8 + 1];
    let item = buffer.as_mut_ptr() as *mut PropertyItem;
    if GdipGetPropertyItem(image, PropertyTagImageDescription, size, item) != Ok { return String::new(); }
    let bytes = std::slice::from_raw_parts((*item).value as *const u8, (*item).length as usize);
    String::from_utf8_lossy(bytes).trim_end_matches('\0').to_string()
}

/// Draws on a GDI+ surface and releases what that takes.
struct Painter { g: *mut GpGraphics, family: *mut GpFontFamily, fonts: [*mut GpFont; 2], left: *mut GpStringFormat, right: *mut GpStringFormat }

impl Painter {
    unsafe fn new(g: *mut GpGraphics, points: f64) -> Painter {
        let mut p = Painter { g, family: std::ptr::null_mut(), fonts: [std::ptr::null_mut(); 2], left: std::ptr::null_mut(), right: std::ptr::null_mut() };
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreateFontFamilyFromName(w!("Arial"), std::ptr::null_mut(), &mut p.family);
        for (i, f) in p.fonts.iter_mut().enumerate() { GdipCreateFont(p.family, points as f32 + i as f32, 0, UnitPoint, f); }
        for f in [&mut p.left, &mut p.right] { GdipCreateStringFormat(0, 0, f); }
        GdipSetStringFormatAlign(p.right, StringAlignmentFar);
        p
    }
    fn brush(&self, color: u32, draw: impl FnOnce(*mut GpBrush)) {
        let mut b = std::ptr::null_mut();
        // SAFETY: the brush only lives in this call.
        unsafe {
            GdipCreateSolidFill(color, &mut b);
            draw(b as _);
            GdipDeleteBrush(b as _);
        }
    }
    fn fill(&self, color: u32, (x, y, w, h): (f64, f64, f64, f64)) {
        // SAFETY: the surface lives as long as this value.
        self.brush(color, |b| unsafe { GdipFillRectangle(self.g, b, x as f32, y as f32, w as f32, h as f32); });
    }
    fn dot(&self, color: u32, x: f64, y: f64, size: f64) {
        // SAFETY: as in `fill`.
        self.brush(color, |b| unsafe { GdipFillEllipse(self.g, b, (x - size / 2.0) as f32, (y - size / 2.0) as f32, size as f32, size as f32); });
    }
    /// With a tension above 0 the points are joined by a smooth curve.
    fn lines(&self, color: u32, width: f64, points: &[PointF], tension: f32) {
        if points.len() < 2 { return; }
        let mut pen = std::ptr::null_mut();
        // SAFETY: the pen only lives in this call; the number of points is right.
        unsafe {
            GdipCreatePen1(color, width as f32, UnitPixel, &mut pen);
            if tension > 0.0 { GdipDrawCurve2(self.g, pen, points.as_ptr(), points.len() as i32, tension); } else { GdipDrawLines(self.g, pen, points.as_ptr(), points.len() as i32); }
            GdipDeletePen(pen);
        }
    }
    fn line(&self, color: u32, width: f64, a: (f64, f64), b: (f64, f64)) {
        self.lines(color, width, &[a, b].map(|p| PointF { X: p.0 as f32, Y: p.1 as f32 }), 0.0);
    }
    /// `x` is the left end of the text, or the right one.
    fn text(&self, color: u32, x: f64, y: f64, right: bool, large: bool, text: &str) {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let at = RectF { X: x as f32, Y: y as f32, Width: 0.0, Height: 0.0 };
        // SAFETY: the text outlives the call and its length is right.
        self.brush(color, |b| unsafe { GdipDrawString(self.g, PCWSTR(units.as_ptr()), units.len() as i32 - 1, self.fonts[large as usize], &at, if right { self.right } else { self.left }, b); });
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // SAFETY: created in `new`; the surface belongs to the caller of that.
        unsafe {
            for f in self.fonts { GdipDeleteFont(f); }
            GdipDeleteFontFamily(self.family);
            for f in [self.left, self.right] { GdipDeleteStringFormat(f); }
            GdipDeleteGraphics(self.g);
        }
    }
}

/// The parts of two colours added, as in Peace.
fn mixed(a: i32, b: i32) -> i32 { [16, 8, 0].iter().fold(0, |all, s| all | ((a >> s & 0xFF) + (b >> s & 0xFF)).min(255) << s) }

/// The curves of the hearing test. A single point becomes a short line.
fn results(s: &Scene, r: &Results, p: &Painter, f: &Frame) {
    for (color, points) in &r.curves {
        let mut points: Vec<PointF> = points.iter().map(|(freq, v)| PointF { X: f.x_of(*freq).clamp(f.x, f.x + f.w) as f32, Y: f.y_of(*v) as f32 }).collect();
        if let [only] = points[..] { points = [-4.0, 4.0].map(|by| PointF { X: only.X + by, Y: only.Y }).into(); }
        p.lines(0xFF00_0000 | *color as u32, s.settings.n[PEN], &points, 0.2);
    }
}

/// Draws everything. `overlay` tells whether the picture below the curve is wanted.
fn draw(s: &Scene, p: &Painter, f: &Frame, (w, h): (i32, i32), overlay: bool) {
    let (c, n, on) = (&s.settings.colors, &s.settings.n, &s.settings.on);
    let look = skin::look();
    // SAFETY: plain call.
    let own_back = c[BACK] == -1 || skin::rgb(c[BACK] as u32).0 == unsafe { GetSysColor(COLOR_BTNFACE) };
    let back = if own_back { look.back_color() } else { c[BACK] as u32 };
    // Black on a dark window would not be seen.
    let ink = look.ink(false).filter(|_| own_back);
    let solid = |i: usize| 0xFF00_0000 | if c[i] == 0 { ink.unwrap_or(0) } else { c[i] as u32 & 0xFF_FFFF };
    let font = n[FONT] / 7.0;
    let (axis, handle) = (n[PEN_AXIS], n[DOT]);
    let (left, top, right, bottom) = (f.x, f.y, f.x + f.w, f.y + f.h);
    p.fill(0xFF00_0000 | back, (0.0, 0.0, w as f64, h as f64));
    if let Some(o) = s.overlay.as_ref().filter(|_| overlay) {
        // SAFETY: surface and picture are alive.
        unsafe {
            GdipSetClipRect(p.g, left as f32, top as f32, f.w as f32, f.h as f32, CombineModeReplace);
            GdipDrawImageRect(p.g, o.image, (left + n[MOVE_X] * f.w) as f32, (top + n[MOVE_Y] * f.h) as f32, (n[SIZE_X] * f.w) as f32, (n[SIZE_Y] * f.h) as f32);
            GdipResetClip(p.g);
        }
        let veil = (n[VEIL] * 255.0).round() as u32;
        if veil > 0 { p.fill(veil << 24 | back, (left, top, f.w, f.h)); }
    }
    let labels = solid(LABELS);
    if !s.off.is_empty() { p.text(labels, left, top, false, true, s.off); }
    let grid = solid(LINES) & 0x50FF_FFFF;
    for (freq, name) in frequencies(n[SET] as i32) {
        let x = f.x_of(*freq).round();
        if x > right || x < left { continue; }
        if on[GRID] { p.line(grid, axis, (x, top), (x, bottom)); }
        for y in [top - 9.0 * font - handle / 2.0 - axis, bottom + handle / 2.0 + axis] { p.text(labels, x - 10.0 * font, y, false, false, name); }
    }
    let gain_label = |gain: f64| {
        let (y, text) = (f.y_of(gain).round() - 6.0 * font, format!("{gain}dB"));
        p.text(labels, left - handle / 2.0, y, true, false, &text);
        p.text(labels, right + handle / 2.0, y, false, false, &text);
    };
    for i in ((f.middle - f.limit) / n[SCALE]).ceil() as i32..=((f.middle + f.limit) / n[SCALE]).floor() as i32 {
        let gain = i as f64 * n[SCALE];
        let y = f.y_of(gain).round();
        if on[GRID] && i != 0 { p.line(grid, axis, (left, y), (right, y)); }
        gain_label(gain);
    }
    let line = solid(AXIS);
    p.line(line, axis, (left, top), (left, bottom));
    p.line(line, axis, (left, f.y_of(0.0).floor()), (right, f.y_of(0.0).floor()));
    if let Some(r) = &s.results { return results(s, r, p, f); }
    if on[GAINS] || on[FREQUENCIES] {
        for d in s.handles.iter().filter(|d| (on[FREQUENCIES] || d.has_gain) && (d.chosen || !s.dragging)) {
            let color = if d.chosen { c[CHOSEN] } else if !on[FREQUENCIES] { c[GAIN_HANDLE] } else if on[GAINS] && d.has_gain { mixed(c[GAIN_HANDLE], c[FREQUENCY_HANDLE]) } else { c[FREQUENCY_HANDLE] };
            let x = f.x_of(d.freq);
            if (left - 0.5..=right + 0.5).contains(&x) { p.dot(0xFF00_0000 | color as u32, x, f.y_of(d.gain).round(), handle); }
        }
    }
    let (points, highest) = curve(s, f);
    let color = solid(CURVE);
    p.lines(color, n[PEN], &points, if s.graphic { 0.3 } else { 0.0 });
    p.text(color, right - 7.0, top + 2.0, true, true, &format!("{:.1} dB", if highest.abs() < 0.05 { 0.0 } else { highest }));
    if !s.dragging { p.text(color, left + 3.0, bottom - 14.0 * font, false, false, &s.device); }
    if let Some(m) = &s.measurement { p.lines(solid(MEASURE), n[PEN_MEASURE], &measured(s, m, f), 0.0); }
}

/// Saves the graph, or only its curve on nothing.
pub fn save(s: &Scene, size: (i32, i32), whole: bool, overlay: bool, file: &Path) -> std::io::Result<()> {
    const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    const ARGB: i32 = 0x0026_200A;
    let _gdi = GdiPlus::start();
    let full = Frame::new(s, size);
    let (frame, size) = if whole { (full, size) } else { let size = (full.w as i32, full.h as i32); (Frame::bare(s, (0.0, 0.0), size), size) };
    let (low, high) = s.settings.span();
    let text = format!("GraphWidth={}\r\nGraphHeight={}\r\nGraphX={}\r\nGraphY={}\r\nMinFreq={}\r\nMaxFreq={}\r\nGainRange={}\r\n\0", frame.w, frame.h, frame.x, frame.y, low.round(), high.round(), frame.limit);
    // SAFETY: everything that is created here is released here, and the description outlives its use.
    let done = unsafe {
        let (mut image, mut g) = (std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateBitmapFromScan0(size.0, size.1, 0, ARGB, None, &mut image);
        GdipGetImageGraphicsContext(image as _, &mut g);
        let p = Painter::new(g, s.settings.n[FONT]);
        if whole { draw(s, &p, &frame, size, overlay) } else if let Some(r) = &s.results { results(s, r, &p, &frame) } else { p.lines(0xFF00_0000 | s.settings.colors[MEASURE] as u32, s.settings.n[PEN_MEASURE], &curve(s, &frame).0, if s.graphic { 0.3 } else { 0.0 }) }
        drop(p);
        let item = PropertyItem { id: PropertyTagImageDescription, length: text.len() as u32, r#type: PropertyTagTypeASCII as u16, value: text.as_ptr() as _ };
        GdipSetPropertyItem(image as _, &item);
        let done = GdipSaveImageToFile(image as _, &HSTRING::from(file.as_os_str()), &PNG, std::ptr::null());
        GdipDisposeImage(image as _);
        done
    };
    if done == Ok { Result::Ok(()) } else { Err(std::io::Error::other(format!("GDI+ {}", done.0))) }
}

// ---------------------------------------------------------------- the control

struct Plot {
    scene: Scene,
    /// The hint beside the mouse, and the dot it is about.
    tip: HWND,
    hover: Option<usize>,
    /// Where the mouse was seen last, and whether the window was told but has not asked yet.
    mouse: (i32, i32),
    told: bool,
    _gdi: GdiPlus,
}

pub fn register() { win::register(CLASS, Some(procedure), HICON::default()); }

fn plot<R>(h: HWND, f: impl FnOnce(&mut Plot) -> R) -> Option<R> {
    if skin::class(h) != "PeaceRsPlot" { return None; }
    // SAFETY: set in WM_NCCREATE and cleared before it is freed; one thread uses it, and `f` sends no messages.
    unsafe { (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Plot).as_mut() }.map(f)
}

fn size_of_control(h: HWND) -> (i32, i32) { let r = win::client(h); (r.right, r.bottom) }

pub fn show(h: HWND, scene: Scene) { win::send(h, SCENE, 0, Box::into_raw(Box::new(scene)) as isize); }
pub fn frame(h: HWND) -> Option<Frame> { plot(h, |p| Frame::new(&p.scene, size_of_control(h))) }

/// Where the mouse is now; after this the control tells again when it moves.
pub fn mouse(h: HWND) -> (i32, i32) {
    plot(h, |p| { p.told = false; p.mouse }).unwrap_or_default()
}

/// The slider whose dot is at a point: the nearest one if there are several.
pub fn hit(h: HWND, (x, y): (i32, i32)) -> Option<usize> {
    plot(h, |p| {
        let (s, f) = (&p.scene, Frame::new(&p.scene, size_of_control(h)));
        let (on, half) = (&s.settings.on, s.settings.n[DOT] / 2.0 + 0.5);
        if !on[GAINS] && !on[FREQUENCIES] { return None; }
        s.handles.iter().filter(|d| on[FREQUENCIES] || d.has_gain).map(|d| (d.band, (f.x_of(d.freq) - x as f64).abs(), (f.y_of(d.gain) - y as f64).abs()))
            .filter(|(_, dx, dy)| *dx <= half && *dy <= half).min_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2))).map(|d| d.0)
    }).flatten()
}

/// Where the dot of a slider is.
#[cfg(test)]
pub fn dot(h: HWND, band: usize) -> (i32, i32) {
    plot(h, |p| {
        let (f, d) = (Frame::new(&p.scene, size_of_control(h)), p.scene.handles.iter().find(|d| d.band == band).unwrap());
        (f.x_of(d.freq).round() as i32, f.y_of(d.gain).round() as i32)
    }).unwrap()
}

/// Saves what the control shows.
pub fn save_shown(h: HWND, whole: bool, overlay: bool, file: &Path) -> std::io::Result<()> {
    plot(h, |p| save(&p.scene, size_of_control(h), whole, overlay, file)).unwrap_or_else(|| Err(std::io::ErrorKind::NotFound.into()))
}

/// Shows a hint beside the mouse; an empty one goes away.
pub fn tip(h: HWND, text: &str) {
    let Some(tip) = plot(h, |p| p.tip) else { return };
    let (lines, at) = (HSTRING::from(text), win::cursor());
    let tool = tool(h, PWSTR(lines.as_ptr() as _));
    if !text.is_empty() {
        win::send(tip, TTM_UPDATETIPTEXTW, 0, &tool as *const _ as isize);
        win::send(tip, TTM_TRACKPOSITION, 0, ((at.y + 16) as i16 as u16 as isize) << 16 | (at.x + 12) as i16 as u16 as isize);
    }
    win::send(tip, TTM_TRACKACTIVATE, !text.is_empty() as usize, &tool as *const _ as isize);
}

fn tool(h: HWND, text: PWSTR) -> TTTOOLINFOW {
    TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND | TTF_TRACK | TTF_ABSOLUTE, hwnd: h, uId: h.0 as usize, lpszText: text, ..Default::default() }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    let tell = |code: u16, value: isize| { win::send(GetParent(h).unwrap_or_default(), WM_COMMAND, GetDlgCtrlID(h) as u16 as usize | (code as usize) << 16, value); };
    match msg {
        WM_NCCREATE => {
            let tip = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some((*(l.0 as *const CREATESTRUCTW)).hwndParent), None, Some(win::instance()), None).unwrap_or_default();
            let state = Plot { scene: Scene::default(), tip, hover: None, mouse: (0, 0), told: false, _gdi: GdiPlus::start() };
            SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(Box::new(state)) as isize);
            win::send(tip, TTM_SETMAXTIPWIDTH, 0, 1000);
            win::send(tip, TTM_ADDTOOLW, 0, &tool(h, PWSTR(w!("").0 as _)) as *const _ as isize);
        }
        WM_NCDESTROY => {
            let state = SetWindowLongPtrW(h, GWLP_USERDATA, 0) as *mut Plot;
            if !state.is_null() {
                let state = Box::from_raw(state);
                let _ = DestroyWindow(state.tip);
            }
        }
        SCENE => {
            let new = *Box::from_raw(l.0 as *mut Scene);
            plot(h, |p| p.scene = new);
            let _ = InvalidateRect(Some(h), None, false);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => { let _ = InvalidateRect(Some(h), None, false); }
        WM_PAINT => {
            win::paint(h, |dc, r| {
                plot(h, |p| {
                    let (mut g, size) = (std::ptr::null_mut(), (r.right, r.bottom));
                    GdipCreateFromHDC(dc, &mut g);
                    draw(&p.scene, &Painter::new(g, p.scene.settings.n[FONT]), &Frame::new(&p.scene, size), size, true);
                });
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            tip(h, "");
            if win::pressed(VK_MENU) { tell(SAVE, 0); return LRESULT(0); }
            let _ = SetFocus(Some(h));
            SetCapture(h);
            plot(h, |p| (p.mouse, p.told, p.hover) = (at(), false, None));
            tell(PRESS, l.0);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let held = GetCapture() == h;
            // The mouse can report a thousand times a second; the window asks for the last place only.
            let news = plot(h, |p| { p.mouse = at(); held && !std::mem::replace(&mut p.told, held) });
            if news == Some(true) { tell(MOVE, l.0); }
            if !held {
                let now = hit(h, at());
                if plot(h, |p| std::mem::replace(&mut p.hover, now)) != Some(now) { tell(HOVER, now.map_or(-1, |b| b as isize)); }
                let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut leave);
            }
        }
        WM_MOUSELEAVE => if plot(h, |p| p.hover.take()).flatten().is_some() { tip(h, ""); },
        WM_LBUTTONUP => { let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => tell(RELEASE, 0),
        WM_RBUTTONDOWN => {
            let _ = SetFocus(Some(h));
            tell(RIGHT, l.0);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            /// Ctrl is held; missing in the windows crate.
            const MK_CONTROL: usize = 8;
            tell(if w.0 & MK_CONTROL != 0 { ROLL_QUALITY } else { ROLL }, (w.0 >> 16) as i16 as isize);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

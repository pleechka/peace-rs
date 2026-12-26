//! Where every control of Peace's main window goes. The numbers and the order
//! of the controls follow the window code in Peace.au3.
use crate::lang::Texts;
use peace_core::ini::Ini;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class { Static, Edit, Button, Slider, List, Combo, UpDown, Level }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font { Normal, Small, Link, Tiny, List = 5, Bold }

#[derive(Debug, Clone)]
pub struct Item {
    pub id: u16,
    pub class: Class,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub style: u32,
    pub ex: u32,
    pub font: Font,
    pub text: String,
}

impl Item {
    /// Whether a control made for `self` can serve as `other` after a move.
    /// The arrows of the delay change the size of their field, so these two are made anew.
    pub fn same_control(&self, other: &Item) -> bool {
        self.id == other.id && !matches!(self.id, id::DELAY | id::DELAY_ARROWS) && self.style == other.style && self.text == other.text
    }
}

/// Control numbers.
pub mod id {
    macro_rules! ids { ($($n:ident)*) => { ids!(@ 100u16; $($n)*); }; (@ $v:expr; $n:ident $($r:ident)*) => { pub const $n: u16 = $v; ids!(@ $v + 1; $($r)*); }; (@ $v:expr;) => {}; }
    ids! {
        ERROR EXPLANATION ICON SWITCH_ON SWITCH_OFF PREAMP PREAMP_SLIDER SPEAKER_ON SPEAKER_OFF DETACH ATTACH
        ALL_GAIN ALL_Q DELAY DELAY_UNIT DELAY_ARROWS GEQ_OFF GEQ_ON IMPORT AUTOEQ SET1 SET2 SET3 SET4
        FLATTEN DOWN UP LEFT RIGHT EXPAND COMPRESS SPEAKER_TOGGLE SPEAKERS SPEAKER_ADD SPEAKER_CHANGE SPEAKER_REMOVE SPEAKER_COPY SPEAKER_PASTE
        DEVICES CONFIGURATOR EFFECTS EFFECTS_ON COMMANDS COMMANDS_ON GRAPH TEST MORE LESS BAND_LEFT BAND_RIGHT PREDEFINED PRESETS
        METER NO_PEAK PEAK NOT_FORCED FORCED ANTICLIP ANTICLIP_LABEL VOLUME_METER MAIN_SPEAKER MAIN_MUTED VOLUME VOLUME_LABEL MUTED_LABEL TASKBAR TASKBAR_LABEL
        SAVE HOTKEY RENAME DELETE SHORTCUT EXPORT AUTOMATION MIDI SETTINGS HELP TRAY DONE WIDE_LIST SMALL
        LABEL METER_LABEL BALANCE BALANCE_SLIDER BASS BASS_SLIDER TREBLE TREBLE_SLIDER EXPERT NO_EFFECT
    }
    /// Controls of slider `n` have the numbers `BANDS + 8 * n + part`.
    pub const BANDS: u16 = 1000;
    pub const FREQ: u16 = 0;
    pub const SLIDER: u16 = 1;
    pub const GAIN: u16 = 2;
    pub const Q: u16 = 3;
    pub const FILTER: u16 = 4;

    pub fn band(n: usize, part: u16) -> u16 { BANDS + 8 * n as u16 + part }
    /// The slider number and part of a control, if it belongs to a slider.
    pub fn band_of(id: u16) -> Option<(usize, u16)> {
        (BANDS..BANDS + 8 * 31).contains(&id).then(|| ((id - BANDS) as usize / 8, (id - BANDS) % 8))
    }
}

/// Sizes the user can change in Peace's settings.
#[derive(Debug, Clone, Copy)]
pub struct Sizes {
    pub thumb: i32,
    pub step: i32,
    pub slider: i32,
    pub list_w: i32,
    pub list_h: i32,
    pub device_w: i32,
    pub switch: i32,
}

impl Sizes {
    pub fn from_settings(ini: &Ini) -> Self {
        let n = |key, default: i32, lo, hi| (ini.number("General", key, default as f64) as i32).clamp(lo, hi);
        Sizes {
            thumb: n("Slider Thumb Width", 22, 15, 60), step: n("Slider X Space", 2, 0, 50), slider: n("dB Slider Height", 300, 200, 1000),
            list_w: n("Configurations Width", 200, 100, 1000), list_h: n("Configurations Height", 165, 100, 1000), device_w: n("Device List Width", 185, 185, 1000),
            switch: (ini.number("Skin", "On Off Switch", 1.0) as i32).clamp(1, 6),
        }
    }
}

pub struct Params<'a> {
    pub bands: usize,
    /// The list of configurations takes the full height.
    pub wide_list: bool,
    /// The level bars and the volume of Windows are shown.
    pub level: bool,
    /// Only the list and three buttons.
    pub small: bool,
    /// Only what belongs to sliders and configurations.
    pub easy: bool,
    /// Pictures that can be clicked are buttons with a text, for screen readers.
    pub spoken: bool,
    /// Balance, bass and treble below the pre amplifying.
    pub rows: [bool; 3],
    pub sizes: Sizes,
    /// The largest client area that fits on the screen.
    pub screen: (i32, i32),
    pub gain: f64,
    pub preamp: f64,
    pub texts: &'a Texts,
    pub width_of: &'a dyn Fn(&str, Font) -> i32,
}

pub struct Layout {
    pub items: Vec<Item>,
    pub width: i32,
    pub height: i32,
    pub thumb: i32,
}

pub const BUTTON: (i32, i32) = (88, 25);
const MINI: (i32, i32) = (44, 18);
/// Height of the pre amplifying and of the rows below it.
const ROW: i32 = 28;

struct Builder<'a> {
    items: Vec<Item>,
    line: i32,
    spoken: bool,
    width_of: &'a dyn Fn(&str, Font) -> i32,
}

impl Builder<'_> {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, id: u16, class: Class, (x, y, w, h): (i32, i32, i32, i32), visible: bool, style: u32, ex: u32, font: Font, text: &str) {
        let style = 0x4000_0000 | if visible { 0x1000_0000 } else { 0 } | style;
        self.items.push(Item { id, class, x, y, w, h, style, ex, font, text: text.into() });
    }
    /// A width of 0 fits the text.
    fn label(&mut self, id: u16, x: i32, y: i32, w: i32, text: &str) {
        let w = if w == 0 { (self.width_of)(text, Font::Normal) } else { w };
        self.add(id, Class::Static, (x, y, w, self.line), true, 0x100, 0, Font::Normal, text);
    }
    /// Static controls take the size of their picture unless SS_REALSIZECONTROL is set.
    fn stretched(&mut self, id: u16, x: i32, y: i32, (w, h): (i32, i32), visible: bool) {
        self.add(id, Class::Static, (x, y, w, h), visible, 0x14E, 0, Font::Normal, "");
    }
    /// A picture that acts like a button.
    fn switch(&mut self, id: u16, x: i32, y: i32, size: (i32, i32), visible: bool, text: &str) {
        if self.spoken { return self.image(id, x, y, size, visible, text); }
        if matches!(id, id::SPEAKER_OFF) { return self.stretched(id, x, y, (size.0, 19), visible); }
        self.picture(id, x, y, size, visible);
    }
    fn picture(&mut self, id: u16, x: i32, y: i32, (w, h): (i32, i32), visible: bool) {
        self.add(id, Class::Static, (x, y, w, h), visible, 0x10E, 0, Font::Normal, "");
    }
    fn edit(&mut self, id: u16, x: i32, y: i32, w: i32) {
        self.add(id, Class::Edit, (x, y, w, self.line), true, 0x0001_0080, 0x200, Font::Normal, "");
    }
    fn button(&mut self, id: u16, x: i32, y: i32, (w, h): (i32, i32), text: &str) {
        self.add(id, Class::Button, (x, y, w, h), true, 0x0001_0000, 0, Font::Normal, text);
    }
    /// A button with a picture; the text is for screen readers.
    fn image(&mut self, id: u16, x: i32, y: i32, (w, h): (i32, i32), visible: bool, text: &str) {
        self.add(id, Class::Button, (x, y, w, h), visible, if self.spoken { 0x0001_0000 } else { 0x0001_0080 }, 0, Font::Normal, text);
    }
}

/// Buttons that are only their picture when the program has its own colours.
pub fn flat(control: u16) -> bool {
    use id::*;
    matches!(control, DETACH | ATTACH | DOWN | UP | LEFT | RIGHT | AUTOMATION | MIDI | WIDE_LIST) || control == SMALL_VIEW || (SPEAKER_TOGGLE..=SPEAKER_PASTE).contains(&control) && control != SPEAKERS
}

pub fn build(p: &Params) -> Layout {
    use id::*;
    let (mut s, easy, t) = (p.sizes, p.easy, |n| p.texts.get(n));
    let mut b = Builder { items: Vec::new(), line: 20, spoken: p.spoken, width_of: p.width_of };
    if p.small && !easy { return small(p, b); }
    if easy { s.list_w = 200; }
    let wide_list = p.wide_list && !easy;
    let n = p.bands as i32;
    let shift = if wide_list { 10 + s.list_w } else { 0 };
    let (left, preamp_slider) = (5 + shift, 210 + shift);
    // In a few languages the names of the rows are longer than Peace leaves space for.
    let text_w = |text: &str| (p.width_of)(text, Font::Normal) - 8;
    let gains = [format!("{} {} dB", t(36), p.gain), format!("{} 0 dB", t(36)), format!("{} -{} dB", t(36), p.gain)];
    let longest = gains.iter().map(String::as_str).chain([33, 37, 38, 39].map(t)).map(text_w).max().unwrap_or(0);
    let bands_x = shift + 80.max(longest + 2);
    let right_w = s.device_w.max(185);
    let least = if easy { 470 } else { 570 } + s.list_w;
    let mut thumb = s.thumb;
    let width_with = |thumb| bands_x + n * (thumb + 18 + s.step) + 10 + if easy { thumb + 18 } else { right_w + 10 };
    while thumb > 15 && width_with(thumb) > p.screen.0.max(least) { thumb -= 1; }
    let (band_w, col) = (thumb + 18, thumb + 18 + s.step);
    let width = width_with(thumb).max(least);
    let space = if easy { 0 } else { width - width_with(thumb) };

    let height_with = |top: i32, line: i32, lines: f64| top + s.slider + (lines * line as f64).round() as i32 + s.list_h + 10;
    let rows = p.rows.iter().filter(|r| **r).count() as i32 * ROW;
    let squeezed = !easy && (s.list_h <= 145 || height_with(60 + rows, 20, 5.5) > p.screen.1);
    let (top, line, margin) = if squeezed { (48 + rows, 17, 1) } else { (60 + rows, 20, 10) };
    let height = height_with(top, line, if easy { 3.5 } else if squeezed { 4.5 } else { 5.5 });
    b.line = line;
    let frac = |lines: f64| (lines * line as f64) as i32;

    // Explanation, icon and switch.
    let (switch_x, switch_y, switch) = if s.switch == 1 { (width - 140, 17, (70, 21)) } else { (width - 140, 17, (73, 24)) };
    // An error takes the place of the explanation. With the long list Peace explains the list there.
    let (switch_x, switch_y) = if easy { (width - switch.0 - 10, 6) } else { (switch_x, switch_y) };
    let (text_x, text) = if wide_list { (29, 201) } else { (5, 30) };
    // Not in Peace: finds out why the equalizer changes nothing.
    let help = p.texts.own("No effect?", "Нет эффекта?");
    let help_x = switch_x - 10 - (p.width_of)(help, Font::Link);
    b.add(NO_EFFECT, Class::Static, (help_x, 5, switch_x - 10 - help_x, 16), true, 0x100, 0, Font::Link, help);
    b.add(ERROR, Class::Static, (text_x, 5, help_x - 5 - text_x, line), false, 0x0002_0100, 0, Font::Normal, "");
    b.label(EXPLANATION, text_x, 5, 0, t(text));
    b.picture(ICON, width - 54, 3, (48, 48), true);
    b.switch(SWITCH_ON, switch_x, switch_y, switch, true, &p.texts.with(53, "Peace-rs"));
    b.switch(SWITCH_OFF, switch_x, switch_y, switch, false, &p.texts.with(54, "Peace-rs"));

    // Pre amplifying.
    let preamp_w = (bands_x + n * col - preamp_slider - 30).min(600);
    b.label(LABEL, left, 28, 90, t(31));
    b.add(PREAMP, Class::Edit, (left + 90, 25, 50, 20), true, 0x0001_0080, 0x200, Font::Normal, "");
    b.add(PREAMP_SLIDER, Class::Slider, (preamp_slider, 22, preamp_w, 28), true, 0x0000_0401, 0, Font::Normal, "");
    b.add(LABEL, Class::Static, (preamp_slider - 31, 28, 31, line), true, 0x102, 0, Font::Normal, &format!("-{} dB", p.preamp));
    b.label(LABEL, preamp_slider + preamp_w + 1, 28, 0, &format!("{} dB", p.preamp));
    let mut y = 25;
    for (_, field, slider, title, low, high) in [
        (0, BALANCE, BALANCE_SLIDER, 4180, t(4106), t(4107)), (1, BASS, BASS_SLIDER, 4540, "-20 dB", "20 dB"), (2, TREBLE, TREBLE_SLIDER, 4600, "-20 dB", "20 dB"),
    ].into_iter().filter(|r| p.rows[r.0]) {
        y += ROW;
        b.label(LABEL, left, y + 3, 90, t(title));
        b.add(field, Class::Edit, (left + 90, y, 50, 20), true, 0x0001_0080, 0x200, Font::Normal, "");
        b.add(slider, Class::Slider, (preamp_slider, y - 3, preamp_w, ROW), true, 0x0000_0401, 0, Font::Normal, "");
        b.add(LABEL, Class::Static, (preamp_slider - 31, y + 3, 31, line), true, 0x102, 0, Font::Normal, low);
        b.label(LABEL, preamp_slider + preamp_w + 1, y + 3, 0, high);
    }
    let below = top + 20 + s.slider;
    for (y, text) in [
        (top + 3, t(33).to_string()), (top + 25, gains[0].clone()), (top + 13 + s.slider / 2, gains[1].clone()),
        (top + s.slider - 1, gains[2].clone()), (below + 3, t(37).into()), (below + line + 3, t(38).into()), (below + 2 * line + 3, t(39).into()),
    ].into_iter().take(if easy { 5 } else { 7 }) {
        b.label(LABEL, left.min(bands_x - 1 - text_w(&text)), y, 0, &text);
    }
    b.switch(SPEAKER_ON, left + 148, 25, (19, 21), true, t(26));
    b.switch(SPEAKER_OFF, left + 148, 25, (19, 21), false, t(25));
    let end = bands_x + n * col;
    b.image(DETACH, end + 4, 25, MINI, true, t(24));
    b.image(ATTACH, end + 4, 25, MINI, false, t(23));

    // Sliders.
    for i in 0..p.bands {
        let x = bands_x + i as i32 * col;
        b.edit(band(i, FREQ), x, top, band_w);
        b.add(band(i, SLIDER), Class::Slider, (x, top + 20, band_w, s.slider), true, 0x4B, 0x20, Font::Normal, "");
        b.edit(band(i, GAIN), x, below + 1, band_w);
        b.edit(band(i, Q), x, below + 1 + line, band_w);
        b.image(band(i, FILTER), x, below + 2 * line + 1, (band_w, line - 1), true, "");
    }
    b.edit(ALL_GAIN, end, below + 1, band_w);
    b.edit(ALL_Q, end, below + line + 1, band_w);

    // Delay, graphic equalizer and import.
    let (after, gap) = (end + col, space.min(15));
    let delay_w = (1.23 * band_w as f64).round() as i32;
    b.edit(DELAY, after + 1, below + line + 1, delay_w);
    b.button(DELAY_UNIT, after + delay_w + 1, below + line + 1, (185 - delay_w - 32, line), t(70));
    b.add(DELAY_ARROWS, Class::UpDown, (after + 32, below + line + 1, 18, line), true, 0x0000_01A6, 0, Font::Normal, "");
    b.image(GEQ_OFF, end, below + 2 * line + 1, (band_w, line - 1), true, if p.spoken { t(78) } else { "GEQ" });
    b.image(GEQ_ON, end, below + 2 * line + 1, (band_w, line - 1), false, if p.spoken { t(79) } else { "GEQ" });
    b.button(IMPORT, after, below + 2 * line + 1, (BUTTON.0 - 2, line - 1), t(55));
    b.image(AUTOEQ, after + BUTTON.0 + gap, below + 2 * line + 1, (66, line - 1), true, t(6999));

    // Shape buttons.
    let x = end + 10;
    let second = x + BUTTON.0 + 10 + gap;
    for (i, id) in [SET1, SET2, SET3, SET4].into_iter().enumerate() {
        let i = i as i32;
        b.add(id, Class::Button, (x + i * (MINI.0 + 3) + gap * i / 3, top, MINI.0, MINI.1), true, 0x0001_0000, 0, Font::Small, &format!("{} {}", t(50), i + 1));
    }
    b.button(FLATTEN, x, top + 20, BUTTON, t(80));
    for (i, (id, text)) in [(DOWN, 84), (UP, 82), (LEFT, 86), (RIGHT, 88)].into_iter().enumerate() {
        b.image(id, second + i as i32 * 22, top + 20, (22, 25), true, t(text));
    }
    b.button(EXPAND, x, top + 20 + BUTTON.1 + 4, BUTTON, t(90));
    b.button(COMPRESS, second, top + 20 + BUTTON.1 + 4, BUTTON, t(92));

    // Speakers and device.
    let (list_w, list_h) = (right_w - MINI.0 - 5, s.slider - MINI.1 - 4 * (BUTTON.1 + 4) - 38);
    let mut y = top + 20 + 2 * (BUTTON.1 + 5);
    let side = space + x + list_w + 5;
    if !easy { b.add(LABEL, Class::Static, (x, y, (text_w(t(150)) + 8).min(side - x - 4), line), true, 0x4100, 0, Font::Normal, t(150)); }
    b.image(SPEAKER_TOGGLE, side, y, MINI, true, t(144));
    let step = if s.slider <= 250 { y += 15; 2 } else { y += 17; 5 } + MINI.1;
    b.add(SPEAKERS, Class::List, (x, y, list_w + space, list_h), true, 0x0021_0801, 0x200, Font::Normal, "");
    b.image(SPEAKER_CHANGE, side, y + 5, MINI, true, t(145));
    b.image(SPEAKER_ADD, side, y + 5 + step, MINI, true, t(146));
    b.image(SPEAKER_REMOVE, side, y + 5 + 2 * step, MINI, true, t(147));
    b.image(SPEAKER_COPY, side, y + (3.5 * step as f64) as i32, MINI, true, t(148));
    b.image(SPEAKER_PASTE, side, y + (4.5 * step as f64) as i32, MINI, true, t(149));
    let y = top + 20 + 2 * (BUTTON.1 + 4) + list_h;
    // The simple interface has it beside a text that is long in some languages.
    let devices_from = (width - right_w - 10).max(34 + text_w(t(201)) + 8);
    let (devices_x, devices_y, devices_w) = if easy { (devices_from, below + line * 3 / 2, width - 30 - devices_from) } else { (x, y + 23, right_w + space - 20) };
    b.add(DEVICES, Class::Combo, (devices_x, devices_y, devices_w, 400), true, 0x0021_0003, 0, Font::Normal, "");
    b.button(CONFIGURATOR, devices_x + devices_w, devices_y - if easy { 1 } else { 2 }, (20, BUTTON.1 - 2), if p.spoken { "Device selector / Configurator" } else { "D" });

    // Other windows, and the buttons under the sliders.
    let y = below - 2 * (BUTTON.1 + 5);
    b.button(EFFECTS, x, y, BUTTON, t(75));
    b.add(EFFECTS_ON, Class::Button, (x, y, BUTTON.0, BUTTON.1), false, 0x0001_0000, 0, Font::Normal, t(75));
    b.button(COMMANDS, second, y, BUTTON, t(198));
    b.add(COMMANDS_ON, Class::Button, (second, y, BUTTON.0, BUTTON.1), false, 0x0001_0000, 0, Font::Normal, t(198));
    b.image(GRAPH, x, below - BUTTON.1 - 5, BUTTON, true, t(3400));
    b.button(TEST, second, below - BUTTON.1 - 5, BUTTON, &format!(" {}", t(6500)));
    b.image(MORE, after, below + 1, MINI, true, "+");
    b.image(LESS, after + MINI.0 + 5, below + 1, MINI, true, "−");
    b.image(BAND_LEFT, after + 2 * (MINI.0 + 5) + 3 + gap, below + 1, (25, MINI.1), true, t(86));
    b.image(BAND_RIGHT, after + 2 * (MINI.0 + 5) + 31 + gap, below + 1, (25, MINI.1), true, t(88));

    // Configurations.
    let mut y = below + frac(if easy { 1.5 } else if squeezed { 2.5 } else { 3.5 });
    let plus = if p.spoken { t(279) } else { "+" };
    if wide_list {
        b.button(PREDEFINED, 5, 1, (20, 20), plus);
    } else if !squeezed {
        b.button(PREDEFINED, 10, y - 4, (20, 20), plus);
        b.label(LABEL, 34, y, 0, t(if easy { 201 } else { 200 }));
    }
    y += line;
    let list = if wide_list { (10, 25, s.list_w, height - 25) } else { (10, y, s.list_w, s.list_h) };
    b.add(PRESETS, Class::List, list, true, 0x0031_0001, 0x200, Font::List, "");

    // Level bars and Windows volume.
    let list_end = 10 + s.list_w + 5;
    if p.level {
        let mx = list_end + if easy { 10 } else { 40 };
        let my = y + if squeezed { 1 } else { 2 } * BUTTON.1 + 17;
        let mw = (width - 10 - BUTTON.0 - 10 - mx - 150).min(800);
        let half = (mx as f64 + mw as f64 / 2.0 - 8.5) as i32;
        // A long caption in a narrow window would run into the "50%". It moves a little to the left,
        // or gets a line of its own above; where there is no space for that, the "50%" is left out.
        let room = (half - 6 - (p.width_of)(t(550), Font::Normal) + 8).min(mx);
        let fits = easy || room >= list_end + 28;
        b.label(METER_LABEL, if fits && !easy { room } else { mx }, if fits || squeezed { my - 17 } else { my - 30 }, 0, t(550));
        if !easy && (fits || !squeezed) { b.label(LABEL, half, my - 17, 0, "50%"); }
        b.label(LABEL, (mx as f64 + mw as f64 - 25.5) as i32, my - 17, 0, "100%");
        b.add(METER, Class::Level, (mx, my, mw, 16), true, 0, 0, Font::Normal, "");
        b.stretched(NO_PEAK, mx + mw + 2, my, (16, 16), true);
        b.stretched(PEAK, mx + mw + 2, my, (16, 16), false);
        for id in [NOT_FORCED, FORCED] { b.stretched(id, mx + mw + 2, my + 17, (16, 16), false); }
        // Screen readers want the text in the control.
        let mut check = |id: u16, label: u16, y: i32, text: &str| {
            let w = (p.width_of)(text, Font::Normal) + 16;
            b.add(id, Class::Button, (mx + mw + 18, y, if p.spoken { w } else { 16 }, 16), true, 0x0001_0003, 0, Font::Normal, if p.spoken { text } else { "" });
            if !p.spoken { b.label(label, mx + mw + 35, y + 1, 0, text); }
        };
        check(ANTICLIP, ANTICLIP_LABEL, my, t(560));
        check(TASKBAR, TASKBAR_LABEL, my + 17, t(565));
        b.add(VOLUME_METER, Class::Level, (mx, my + 20, mw, 8), true, 0, 0, Font::Normal, "");
        b.switch(MAIN_SPEAKER, mx + 4, my + 31, (19, 21), true, t(26));
        b.switch(MAIN_MUTED, mx + 4, my + 31, (19, 21), false, t(25));
        // Clipped, or it would cover the last line of the bar above.
        b.add(VOLUME, Class::Slider, (mx + 24, my + 27, mw - 22, 28), true, 0x0400_0445, 0, Font::Normal, "");
        b.label(VOLUME_LABEL, mx + mw + 1, my + 37, 100, "0%");
        b.label(MUTED_LABEL, mx + mw + 30, my + 37, 120, "");
    }

    // Buttons right of the list.
    for (i, (id, text)) in [(SAVE, 220), (HOTKEY, 230), (RENAME, 240), (DELETE, 260), (SHORTCUT, 320), (EXPORT, 300)].into_iter().enumerate() {
        let i = if easy && id == DELETE { 1 } else { i as i32 };
        b.button(id, list_end + i * (BUTTON.0 + 5), y, BUTTON, t(text));
    }
    b.image(AUTOMATION, list_end, y + BUTTON.1 + 5, (24, 63), true, if p.spoken { t(350) } else { "" });
    b.image(MIDI, list_end, y + BUTTON.1 + 74, (30, 17), true, t(7953));
    for (i, (id, text)) in [if easy { (EXPERT, 770) } else { (SETTINGS, 800) }, (HELP, 750), (TRAY, 900), (DONE, 1000)].into_iter().enumerate() {
        b.button(id, width - BUTTON.0 - 10, height - (4 - i as i32) * (BUTTON.1 + margin), BUTTON, t(text));
    }
    b.image(WIDE_LIST, list_end, y + s.list_h - 40, (17, 40), true, t(if wide_list { 612 } else { 611 }));
    b.image(SMALL_VIEW, list_end + 22, y + s.list_h - MINI.1, MINI, true, t(601));
    if easy {
        b.items.retain(|i| matches!(i.id, ERROR | EXPLANATION | NO_EFFECT | SWITCH_ON | SWITCH_OFF | PREAMP..=SPEAKER_OFF | PREDEFINED..=DELETE | BALANCE..=EXPERT | LABEL | METER_LABEL | HELP | DONE | DEVICES | CONFIGURATOR)
            && !matches!(i.id, HOTKEY | RENAME) || band_of(i.id).is_some_and(|b| b.1 < Q));
        // The frequencies cannot be changed here.
        for i in b.items.iter_mut().filter(|i| band_of(i.id).is_some_and(|b| b.1 == FREQ)) { i.style |= 0x0800_0000; }
    }
    Layout { items: b.items, width, height, thumb }
}

const SMALL_VIEW: u16 = id::SMALL;

/// The window after "minimize": the list with three small buttons under it.
fn small(p: &Params, mut b: Builder) -> Layout {
    let s = p.sizes;
    let h = s.list_h + if p.wide_list { 80 + s.slider } else { 0 };
    b.add(id::PRESETS, Class::List, (0, 0, s.list_w, h), true, 0x0031_0001, 0x200, Font::List, "");
    b.image(SMALL_VIEW, 5, h - 3, MINI, true, p.texts.get(602));
    b.image(id::TRAY, (s.list_w - MINI.0) / 2, h - 3, MINI, true, p.texts.get(900));
    b.image(id::DONE, s.list_w - MINI.0 - 5, h - 3, MINI, true, p.texts.get(1000));
    Layout { items: b.items, width: s.list_w, height: h + MINI.1, thumb: s.thumb }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(bands: usize, screen: (i32, i32), wide_list: bool, small: bool) -> Layout { layout_of(bands, screen, wide_list, small, false, false) }

    fn layout_of(bands: usize, screen: (i32, i32), wide_list: bool, small: bool, easy: bool, spoken: bool) -> Layout {
        let texts = Texts::new("English");
        build(&Params {
            bands, wide_list, level: true, small, easy, spoken, rows: [false; 3], sizes: Sizes::from_settings(&Ini::parse("")), screen, gain: 30.0, preamp: 30.0,
            texts: &texts, width_of: &|s, _| s.chars().count() as i32 * 6 + 5,
        })
    }

    #[test]
    fn controls_stay_inside_and_fit_the_screen() {
        for screen in [(2560, 1400), (1920, 1010), (1366, 700)] {
            for bands in 7..=31 {
                for wide in [false, true] {
                    for small in [false, true] {
                        let l = layout(bands, screen, wide, small);
                        // The thumbs shrink to 15 pixels before anything leaves the screen.
                        assert!(l.width <= screen.0 || l.thumb == 15 && screen.0 < 1920, "{bands} sliders need {}", l.width);
                        assert!(l.height <= screen.1);
                        for i in &l.items {
                            assert!(i.w > 0 && i.h > 0 && i.x >= 0 && i.y >= 0, "{i:?}");
                            if i.class != Class::Static { assert!(i.x + i.w <= l.width, "{bands} {screen:?} {i:?}"); }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_simple_interface() {
        use super::id::*;
        for bands in 7..=31 {
            let l = layout_of(bands, (2560, 1400), false, false, true, false);
            for i in &l.items {
                assert!(i.w > 0 && i.h > 0 && i.x >= 0 && i.y >= 0 && i.x + i.w <= l.width && i.y + if i.class == Class::Combo { 21 } else { i.h } <= l.height, "{bands}, {} x {}: {i:?}", l.width, l.height);
            }
            let has = |id: u16| l.items.iter().any(|i| i.id == id);
            assert!([SWITCH_ON, PREAMP_SLIDER, SPEAKER_ON, PRESETS, PREDEFINED, SAVE, DELETE, EXPERT, HELP, DONE, METER, VOLUME, TASKBAR, DEVICES, CONFIGURATOR].iter().all(|i| has(*i)));
            assert!(![ICON, DETACH, ALL_GAIN, ALL_Q, DELAY, GEQ_ON, IMPORT, AUTOEQ, SET1, FLATTEN, SPEAKERS, EFFECTS, COMMANDS, GRAPH, TEST, MORE, LESS, HOTKEY, RENAME, SHORTCUT, EXPORT, AUTOMATION, MIDI, SETTINGS, TRAY, WIDE_LIST, SMALL].iter().any(|i| has(*i)));
            for n in 0..bands { assert!(has(band(n, FREQ)) && has(band(n, SLIDER)) && has(band(n, GAIN)) && !has(band(n, Q)) && !has(band(n, FILTER))); }
        }
        // It is smaller than the full one.
        let (easy, full) = (layout_of(10, (2560, 1400), false, false, true, false), layout(10, (2560, 1400), false, false));
        assert!(easy.width < full.width && easy.height < full.height);
    }

    #[test]
    fn every_button_has_a_text_for_screen_readers() {
        for easy in [false, true] {
            let l = layout_of(10, (2560, 1400), false, false, easy, true);
            // The kinds of filters are filled in with their values.
            for i in l.items.iter().filter(|i| i.class == Class::Button && id::band_of(i.id).is_none()) { assert!(!i.text.is_empty(), "{i:?}"); }
            for i in [id::SWITCH_ON, id::SPEAKER_OFF, id::MAIN_SPEAKER] { assert!(l.items.iter().any(|o| o.id == i && o.class == Class::Button)); }
        }
    }

    #[test]
    fn buttons_do_not_overlap() {
        for (easy, spoken) in [(false, false), (true, false), (false, true)] { apart(layout_of(13, (2560, 1400), false, false, easy, spoken)); }
    }

    fn apart(l: Layout) {
        let buttons: Vec<_> = l.items.iter().filter(|i| matches!(i.class, Class::Button | Class::Edit | Class::List) && i.style & 0x1000_0000 != 0).collect();
        for (n, a) in buttons.iter().enumerate() {
            for b in &buttons[n + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y || (a.id == id::DELAY), "{a:?}\n{b:?}");
            }
        }
    }

    /// With the real fonts, in every language and with every number of sliders.
    #[test]
    fn texts_do_not_touch() {
        let fonts = crate::win::Fonts::new(8.5, "");
        let mut found = std::collections::BTreeMap::new();
        for (language, _) in crate::lang::LANGUAGES {
            let texts = Texts::new(language);
            for bands in 7..=31 {
                for (wide_list, screen, easy) in [(false, (2560, 1400), false), (true, (2560, 1400), false), (false, (1366, 700), false), (false, (1366, 560), false), (false, (2560, 1400), true)] {
                    let l = build(&Params {
                        bands, wide_list, level: true, small: false, easy, spoken: false, rows: [false; 3], sizes: Sizes::from_settings(&Ini::parse("")), screen, gain: 30.0, preamp: 30.0,
                        texts: &texts, width_of: &|s, f| fonts.width(s, f) + if f == Font::Link { 12 } else { 8 },
                    });
                    let labels: Vec<_> = l.items.iter().filter(|i| i.class == Class::Static && !i.text.is_empty() && i.style & 0x1000_0000 != 0 && !i.text.contains('\n')).collect();
                    // The caption of the level may move, but not under a button.
                    let caption = l.items.iter().find(|i| i.id == id::METER_LABEL).unwrap();
                    assert!(!l.items.iter().any(|i| i.class == Class::Button && i.x < caption.x + caption.w && caption.x < i.x + i.w && i.y < caption.y + 13 && caption.y < i.y + i.h), "{language} {bands} {screen:?}");
                    for a in &labels {
                        let end = a.x + if a.style & 0x4003 != 0 { a.w } else { fonts.width(&a.text, a.font) };
                        for c in l.items.iter().filter(|c| c.class != Class::Static && c.style & 0x1000_0000 != 0 && c.style & 0xF != 7) {
                            let over = end - c.x;
                            // A list is only that high while it is open, and the volume slider has an empty edge.
                            let h = if c.class == Class::Combo { 21 } else { c.h };
                            if c.id == id::VOLUME && a.x >= c.x + c.w - 1 { continue; }
                            if over > 0 && a.x < c.x + c.w && a.y + 2 < c.y + h && c.y < a.y + 12 { let e = found.entry(format!("{language}: {:?} and control {}", a.text, c.id)).or_insert((-over, bands, bands, 0)); *e = (e.0.min(-over), e.1.min(bands), e.2.max(bands), e.3 + 1); }
                        }
                    }
                    for (n, a) in labels.iter().enumerate() {
                        for b in &labels[n + 1..] {
                            let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
                            let centred = |i: &Item| i.style & 3 != 0;
                            if (a.y - b.y).abs() >= 11 || centred(a) || centred(b) { continue; }
                            let gap = b.x - a.x - if a.style & 0x4000 != 0 { a.w } else { fonts.width(&a.text, a.font) };
                            if gap < 5 { let e = found.entry(format!("{language}: {:?} and {:?}", a.text, b.text)).or_insert((gap, bands, bands, 0)); *e = (e.0.min(gap), e.1.min(bands), e.2.max(bands), e.3 + 1); }
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }
}

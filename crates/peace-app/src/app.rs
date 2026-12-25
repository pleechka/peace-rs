use crate::{audio::{self, Command, Levels}, measure::Measure, meter::Bar, store::{self, Store, LAST}, text::{self, Lang}, writer::Writer};
use eframe::egui::{self, Align, Align2, Color32, ComboBox, DragValue, FontId, Layout, Panel, Pos2, Rect, RichText, ScrollArea, Sense, Slider, SliderClamping, Stroke, Ui, Vec2};
use peace_core::{apo, dsp, ini, model::{Config, Filter, MAX_BANDS}, preset::{self, Limits}};
use std::{sync::{atomic::Ordering::Relaxed, mpsc, Arc}, time::{Duration, Instant}};

pub const TITLE: &str = "peace-rs";
const RATE: f64 = 48000.0;
/// Frames per second while the level bars move. More looks the same and costs CPU time.
pub const FPS: f32 = 60.0;
const SAVE_AFTER: Duration = Duration::from_millis(800);
const GREEN: Color32 = Color32::from_rgb(70, 180, 110);
const YELLOW: Color32 = Color32::from_rgb(225, 185, 60);
const RED: Color32 = Color32::from_rgb(220, 70, 60);

pub struct App {
    store: Store,
    lang: Lang,
    limits: Limits,
    write_all: bool,
    config: Config,
    presets: Vec<String>,
    selected: String,
    changed: bool,
    speaker: usize,
    on: bool,
    muted: bool,
    levels: Arc<Levels>,
    audio: mpsc::Sender<Command>,
    writer: Writer,
    bars: [Bar; audio::CHANNELS],
    clipped: Option<Instant>,
    frame_at: Option<Instant>,
    /// Volume while its slider is dragged, so it does not jump back.
    volume: Option<f32>,
    save_at: Option<Instant>,
    curve: Option<Vec<f64>>,
    new_name: String,
    message: Option<String>,
    blocked: bool,
    checked_at: Option<Instant>,
    measure: Option<Measure>,
    frame_time: Duration,
}

impl App {
    pub fn new(ctx: &egui::Context, store: Store, fps: f32, measure: Option<Measure>) -> Self {
        let settings = store.settings();
        let limits = Limits::from_settings(&settings);
        let lang = Lang::from_setting(settings.get("General", "Language").unwrap_or(""));
        let config = store.load(LAST, &limits).unwrap_or_else(|_| preset::read("", &limits));
        let selected = settings.string("General", "Selected Configuration");
        let message = (!store.included()).then(|| lang.pick(
            "config.txt does not include peace.txt, so changes have no effect.",
            "В config.txt нет строки «Include: peace.txt», изменения не подействуют.").to_string());
        let (levels, audio) = audio::start({
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        });
        App {
            presets: store.presets(),
            writer: Writer::new(store.dir.clone()),
            write_all: settings.number("General", "Write All", 0.0) == 1.0,
            on: settings.number("General", "OnOff", 1.0) != 0.0,
            muted: settings.number("General", "Muted", 0.0) != 0.0,
            changed: selected.ends_with('*'),
            selected: selected.trim_end_matches('*').to_string(),
            store, lang, limits, config, message, levels, audio, measure,
            frame_time: Duration::from_secs_f32(1.0 / fps),
            speaker: 0, bars: Default::default(), clipped: None, frame_at: None, volume: None,
            save_at: None, curve: None, new_name: String::new(), blocked: false, checked_at: None,
        }
    }

    fn t(&self, en: &'static str, ru: &'static str) -> &'static str {
        self.lang.pick(en, ru)
    }

    /// Hands the current state to the writer thread.
    fn send(&mut self) {
        if self.blocked { return; }
        // Equalizer APO matches the words of the pattern with the device, so the
        // stored name works without looking the device up.
        let device = self.config.device.replace(',', "");
        self.writer.output(if self.muted { apo::build_mute(&device) }
            else if !self.on { apo::build_off(&device) }
            else { apo::build(&self.config, &device, self.write_all) });
    }

    fn edited(&mut self) {
        self.changed = true;
        self.curve = None;
        self.save_at = Some(Instant::now() + SAVE_AFTER);
        self.send();
    }

    fn save_current(&mut self) {
        self.save_at = None;
        if self.blocked { return; }
        let mut current = self.config.clone();
        current.hotkey.clear();
        self.writer.file(self.store.path(LAST), ini::encode(&preset::write(&current)));
        self.store.set("Selected Configuration", &format!("{}{}", self.selected, if self.changed { "*" } else { "" }));
    }

    fn activate(&mut self, name: String) {
        match self.store.load(&name, &self.limits) {
            Ok(c) => {
                self.config = c;
                self.selected = name;
                self.changed = false;
                self.speaker = 0;
                self.curve = None;
                self.message = None;
                self.send();
                self.save_current();
            }
            Err(e) => self.message = Some(format!("{name}: {e}")),
        }
    }

    fn save_as(&mut self, name: String) {
        // Read back at once by the preset list, so this small file is written here.
        match std::fs::write(self.store.path(&name), ini::encode(&preset::write(&self.config))) {
            Ok(()) => {
                self.presets = self.store.presets();
                self.selected = name;
                self.changed = false;
                self.new_name.clear();
                self.save_current();
            }
            Err(e) => self.message = Some(format!("{name}: {e}")),
        }
    }

    fn top(&mut self, ui: &mut Ui) {
        let status = self.writer.status();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = if self.on { self.t("Equalizer on", "Эквалайзер включён") } else { self.t("Equalizer off", "Эквалайзер выключен") };
            if ui.toggle_value(&mut self.on, label).changed() {
                if !self.blocked { self.store.set("OnOff", if self.on { "1" } else { "0" }); }
                self.send();
            }
            if ui.toggle_value(&mut self.muted, self.lang.pick("Mute", "Без звука")).changed() {
                if !self.blocked { self.store.set("Muted", if self.muted { "1" } else { "0" }); }
                self.send();
            }
            ui.separator();
            let name = if self.selected.is_empty() { "-" } else { &self.selected };
            ui.label(RichText::new(format!("{name}{}", if self.changed { " *" } else { "" })).strong());
            if !self.config.description.is_empty() { ui.weak(&self.config.description); }
            if let Some(d) = status.delay.filter(|_| status.error.is_none()) {
                let text = format!("{} {:.1} {}", self.t("Written in", "Записано за"), d.as_secs_f64() * 1000.0, self.t("ms", "мс"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.weak(text));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 240.0;
            let (label, limit) = (self.t("Preamp", "Предусиление"), self.limits.preamp);
            let s = &mut self.config.speakers[self.speaker];
            if ui.add(Slider::new(&mut s.preamp, -limit..=limit).clamping(SliderClamping::Edits).step_by(0.1).suffix(" dB").text(label)).changed() { self.edited(); }
            ui.separator();
            let mut percent = self.volume.unwrap_or_else(|| self.levels.volume()) * 100.0;
            let r = ui.add_enabled(self.levels.online(), Slider::new(&mut percent, 0.0..=100.0).step_by(1.0).suffix(" %").text(self.t("Windows volume", "Громкость Windows")));
            if r.changed() {
                let _ = self.audio.send(Command::Volume(percent / 100.0));
                self.volume = Some(percent / 100.0);
            } else if !r.dragged() {
                self.volume = None;
            }
            let mut silent = self.levels.muted();
            if ui.checkbox(&mut silent, self.t("off", "выкл.")).changed() { let _ = self.audio.send(Command::Mute(silent)); }
        });
        ui.add_space(4.0);
        self.meter(ui);
        if self.blocked {
            ui.colored_label(YELLOW, self.t("Peace is running. Close it first: both programs write the same files.",
                "Запущен Peace. Сначала закройте его: обе программы пишут одни и те же файлы. Пока изменения не применяются."));
        }
        if let Some(e) = status.error.as_ref().or(self.message.as_ref()) { ui.colored_label(RED, e); }
        ui.add_space(4.0);
    }

    fn meter(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        let dt = self.frame_at.replace(now).map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
        let targets = self.levels.channels();
        let count = targets.len().clamp(1, audio::CHANNELS);
        const ROW: f32 = 9.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), count as f32 * (ROW + 2.0)), Sense::hover());
        let clip = Rect::from_min_max(Pos2::new(rect.right() - 14.0, rect.top()), rect.right_bottom() - Vec2::new(0.0, 2.0));
        let width = rect.width() - 20.0;
        let p = ui.painter();
        let mut moving = false;
        for (i, bar) in self.bars.iter_mut().enumerate().take(count) {
            let target = targets.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            bar.step(target, dt);
            moving |= bar.moving(target);
            if target > 0.9999 { self.clipped = Some(now); }
            let min = rect.min + Vec2::new(0.0, i as f32 * (ROW + 2.0));
            p.rect_filled(Rect::from_min_size(min, Vec2::new(width, ROW)), 2.0, ui.visuals().extreme_bg_color);
            for (from, to, color) in [(0.0, 0.7, GREEN), (0.7, 0.9, YELLOW), (0.9, 1.0, RED)] {
                if bar.level > from {
                    let part = Rect::from_min_max(min + Vec2::new(width * from, 0.0), min + Vec2::new(width * bar.level.min(to), ROW));
                    p.rect_filled(part, 0.0, color);
                }
            }
            if bar.peak > 0.005 {
                let x = min.x + width * bar.peak;
                p.line_segment([Pos2::new(x, min.y), Pos2::new(x, min.y + ROW)], Stroke::new(1.5, ui.visuals().strong_text_color()));
            }
        }
        let red = self.clipped.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        p.rect_filled(clip, 2.0, if red { RED } else { ui.visuals().extreme_bg_color });
        // At rest the audio thread wakes the window when there is something to show.
        ui.ctx().request_repaint_after(if moving || red { self.frame_time.saturating_sub(now.elapsed()) } else { Duration::from_secs(1) });
        if self.measure.as_mut().is_some_and(|m| m.frame((self.bars[0].level * width * ui.ctx().pixels_per_point()).round() as i32)) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn side(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.strong(self.t("Channels", "Каналы"));
        let mut chosen = None;
        for (i, s) in self.config.speakers.iter().enumerate() {
            let used = s.preamp != 0.0 || s.delay > 0.0 || s.bands.iter().any(|b| b.freq > 0.0 && (b.gain != 0.0 || !b.filter.spec().1));
            let label = format!("{}{}", s.name, if used { "  •" } else { "" });
            if ui.selectable_label(i == self.speaker, label).clicked() { chosen = Some(i); }
        }
        if let Some(i) = chosen { (self.speaker, self.curve) = (i, None); }
        ui.separator();
        ui.strong(self.t("Presets", "Пресеты"));
        ui.horizontal(|ui| {
            let hint = self.t("New name", "Новое имя");
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text(hint).desired_width(120.0));
            let name = self.new_name.trim().to_string();
            let exists = self.presets.iter().any(|p| p.eq_ignore_ascii_case(&name));
            let button = ui.add_enabled(store::valid_name(&name) && !exists && !self.blocked, egui::Button::new(self.t("Save", "Сохранить")));
            if exists { button.on_disabled_hover_text(self.t("This name is taken", "Это имя уже занято")); } else if button.clicked() { self.save_as(name); }
        });
        let mut activate = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for p in &self.presets {
                if ui.selectable_label(*p == self.selected, p).clicked() { activate = Some(p.clone()); }
            }
        });
        if let Some(p) = activate { self.activate(p); }
    }

    fn graph(&mut self, ui: &mut Ui) {
        const POINTS: usize = 400;
        const RANGE: (f64, f64) = (10.0, 22050.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 190.0), Sense::hover());
        let p = ui.painter_at(rect);
        let octaves = (RANGE.1 / RANGE.0).ln();
        let x_of = |f: f64| rect.left() + ((f / RANGE.0).ln() / octaves) as f32 * rect.width();
        let (config, speaker) = (&self.config, self.speaker);
        let curve = self.curve.get_or_insert_with(|| {
            let freqs: Vec<f64> = (0..POINTS).map(|i| RANGE.0 * (octaves * i as f64 / (POINTS - 1) as f64).exp()).collect();
            dsp::response(&config.speakers[speaker], &freqs, RATE)
        });
        let limit = curve.iter().fold(12.0f64, |m, g| m.max(g.abs().min(60.0))) * 1.1;
        let y_of = |g: f64| rect.center().y - (g.clamp(-limit, limit) / limit) as f32 * rect.height() / 2.0;
        p.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
        let (grid, weak, font) = (Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), ui.visuals().weak_text_color(), FontId::proportional(10.0));
        for (f, name) in [(20.0, "20"), (50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (5000.0, "5k"), (10000.0, "10k"), (20000.0, "20k")] {
            let x = x_of(f);
            p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], grid);
            p.text(Pos2::new(x + 2.0, rect.bottom() - 2.0), Align2::LEFT_BOTTOM, name, font.clone(), weak);
        }
        let step = if limit > 30.0 { 20.0 } else if limit > 15.0 { 10.0 } else { 5.0 };
        for i in -6..=6 {
            let g = i as f64 * step;
            if g.abs() < limit {
                p.line_segment([Pos2::new(rect.left(), y_of(g)), Pos2::new(rect.right(), y_of(g))], if i == 0 { Stroke::new(1.0, weak) } else { grid });
                p.text(Pos2::new(rect.left() + 2.0, y_of(g)), Align2::LEFT_BOTTOM, if i == 0 { "0 dB".into() } else { format!("{g:+} dB") }, font.clone(), weak);
            }
        }
        let line = curve.iter().enumerate().map(|(i, g)| Pos2::new(rect.left() + rect.width() * i as f32 / (POINTS - 1) as f32, y_of(*g))).collect();
        p.line(line, Stroke::new(2.0, if self.on && !self.muted { GREEN } else { weak }));
        let top = curve.iter().copied().fold(f64::MIN, f64::max);
        let text = format!("{} {top:+.1} dB", self.t("Maximum", "Максимум"));
        p.text(rect.right_top() + Vec2::new(-4.0, 3.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), if top > 0.05 { YELLOW } else { weak });
    }

    fn sliders(&mut self, ui: &mut Ui) {
        let shown = (self.config.bands_shown() + 1).min(MAX_BANDS);
        let (gain, max_freq, lang) = (self.limits.gain, self.limits.max_freq, self.lang);
        let mut edited = false;
        const BAND: f32 = 54.0;
        ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
            let height = (ui.available_height() - 130.0).max(90.0);
            ui.horizontal_top(|ui| {
                for (i, b) in self.config.speakers[self.speaker].bands.iter_mut().enumerate().take(shown) {
                    ui.push_id(i, |ui| ui.allocate_ui_with_layout(Vec2::new(BAND, ui.available_height()), Layout::top_down(Align::Center), |ui| {
                        ui.set_width(BAND);
                        let number = ui.weak((i + 1).to_string()).id;
                        ui.spacing_mut().slider_width = height;
                        let has_gain = b.filter.spec().1;
                        let active = b.freq > 0.0;
                        ui.horizontal(|ui| {
                            ui.add_space((BAND - ui.spacing().interact_size.y) / 2.0);
                            edited |= ui.add_enabled(active && has_gain, Slider::new(&mut b.gain, -gain..=gain).clamping(SliderClamping::Edits).vertical().step_by(0.1).show_value(false)).labelled_by(number).changed();
                        });
                        edited |= ui.add_enabled(active && has_gain, DragValue::new(&mut b.gain).range(-gain..=gain).clamp_existing_to_range(false).speed(0.05).max_decimals(2).suffix(" dB")).labelled_by(number).changed();
                        let speed = (b.freq * 0.005).max(0.2);
                        edited |= ui.add(DragValue::new(&mut b.freq).range(0.0..=max_freq).clamp_existing_to_range(false).speed(speed).max_decimals(1).suffix(lang.pick(" Hz", " Гц"))).labelled_by(number).changed();
                        let cascade = b.filter.is_cascade();
                        let q = DragValue::new(&mut b.q).range(if cascade { 2.0..=100.0 } else { 0.01..=1000.0 }).clamp_existing_to_range(false).speed(if cascade { 0.1 } else { 0.01 }).max_decimals(if cascade { 0 } else { 3 });
                        edited |= ui.add_enabled(active && b.filter.spec().2, q).labelled_by(number).on_hover_text(if cascade { lang.pick("Order", "Порядок") } else { "Q" }).changed();
                        let before = b.filter;
                        ComboBox::from_id_salt("filter").width(52.0).selected_text(b.filter.spec().0).show_ui(ui, |ui| {
                            for f in Filter::ALL { ui.selectable_value(&mut b.filter, f, text::filter(lang, f)); }
                        }).response.labelled_by(number).on_hover_text(text::filter(lang, before));
                        if b.filter != before {
                            // Orders are even: at least 2 for Butterworth and 4 for Linkwitz-Riley, as in Peace.
                            if b.filter.is_cascade() {
                                let least = if matches!(b.filter, Filter::LinkwitzLow | Filter::LinkwitzHigh) { 4.0 } else { 2.0 };
                                b.q = (b.q.clamp(least, 100.0) / 2.0).ceil() * 2.0;
                            }
                            edited = true;
                        }
                        let mut enabled = !b.disabled;
                        if ui.checkbox(&mut enabled, "").labelled_by(number).on_hover_text(lang.pick("Filter on", "Фильтр включён")).changed() { b.disabled = !enabled; edited = true; }
                    }));
                }
            });
        });
        if edited { self.edited(); }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true));
        self.levels.hidden.store(hidden, Relaxed);
        if self.checked_at.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            self.checked_at = Some(Instant::now());
            self.blocked = self.store.original_running();
        }
        if self.save_at.is_some_and(|t| Instant::now() >= t) { self.save_current(); }
        if !self.store.live && self.measure.as_mut().is_some_and(|m| m.edit_due(self.writer.status().delay)) {
            let s = &mut self.config.speakers[0];
            s.preamp = if s.preamp == -6.0 { -5.0 } else { -6.0 };
            self.edited();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        Panel::top("top").show(ui, |ui| self.top(ui));
        Panel::right("side").default_size(230.0).show(ui, |ui| self.side(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            self.graph(ui);
            ui.add_space(6.0);
            self.sliders(ui);
        });
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.save_at.is_some() { self.save_current(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable, Harness};
    use std::{fs, path::PathBuf};

    /// A window working on a temporary copy of the settings folder.
    struct Window {
        dir: PathBuf,
        ui: Option<Harness<'static, App>>,
    }

    impl Window {
        fn open(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("peace-rs-ui-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../peace-core/tests/fixtures/");
            for preset in ["Rock", "Vocal"] { fs::copy(format!("{fixtures}{preset}.peace"), dir.join(format!("{preset}.peace"))).unwrap(); }
            fs::copy(format!("{fixtures}Rock.peace"), dir.join(format!("{LAST}.peace"))).unwrap();
            fs::write(dir.join("config.txt"), "Include: peace.txt\r\n").unwrap();
            fs::write(dir.join("peace.ini"), "[General]\r\nSelected Configuration=Rock\r\nOther=kept\r\n").unwrap();
            let mut w = Window { dir, ui: None };
            w.start();
            w
        }
        fn start(&mut self) {
            let dir = self.dir.clone();
            let ui = Harness::builder().with_size([1210.0, 720.0]).build_eframe(move |cc| App::new(&cc.egui_ctx, Store::open(Some(dir)), FPS, None));
            self.ui = Some(ui);
            self.steps();
        }
        /// Sound may be playing, so the window never comes to rest: take a few frames.
        fn steps(&mut self) { self.ui.as_mut().unwrap().run_steps(4); }
        fn click(&mut self, label: &str) {
            self.ui.as_ref().unwrap().get_by_label(label).click();
            self.steps();
        }
        /// Closes the window, which finishes all writing.
        fn close(&mut self) {
            let mut ui = self.ui.take().unwrap();
            if ui.state().save_at.is_some() { ui.state_mut().save_current(); }
        }
        fn read(&self, file: &str) -> String { fs::read_to_string(self.dir.join(file)).unwrap() }
        fn expected(&self, preset: &str) -> String {
            apo::build(&preset::read(&self.read(&format!("{preset}.peace")), &Limits::default()), "", false)
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            self.ui = None;
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn opening_and_closing_writes_nothing() {
        let mut w = Window::open("idle");
        w.close();
        assert!(!w.dir.join("peace.txt").exists());
    }

    #[test]
    fn choosing_a_preset_applies_it() {
        let mut w = Window::open("choose");
        w.click("Vocal");
        w.close();
        assert_eq!(w.read("peace.txt"), w.expected("Vocal"));
        assert!(w.read("peace.ini").contains("Selected Configuration=Vocal\r\n") && w.read("peace.ini").contains("Other=kept"));
        assert_eq!(w.expected(LAST), w.expected("Vocal"));
        w.start();
        assert_eq!((w.ui.as_ref().unwrap().state().selected.as_str(), w.ui.as_ref().unwrap().state().changed), ("Vocal", false));
    }

    #[test]
    fn off_and_mute() {
        for (label, content) in [("Equalizer on", ""), ("Mute", "Preamp: -1000 dB")] {
            let mut w = Window::open(if content.is_empty() { "off" } else { "mute" });
            w.click(label);
            w.close();
            assert_eq!(w.read("peace.txt"), content);
            w.start();
            w.click(if content.is_empty() { "Equalizer off" } else { label });
            w.close();
            assert_eq!(w.read("peace.txt"), w.expected("Rock"));
        }
    }

    #[test]
    fn an_edit_marks_the_preset_and_leaves_its_file_alone() {
        let mut w = Window::open("edit");
        let before = w.read("Rock.peace");
        let ui = w.ui.as_mut().unwrap();
        ui.state_mut().config.speakers[0].bands[0].gain = 3.3;
        ui.state_mut().edited();
        w.steps();
        w.close();
        assert!(w.read("peace.txt").contains("Gain 3.3 dB"));
        assert!(w.read("peace.ini").contains("Selected Configuration=Rock*\r\n"));
        assert_eq!(w.read("Rock.peace"), before);
        w.start();
        assert_eq!(w.ui.as_ref().unwrap().state().config.speakers[0].bands[0].gain, 3.3);
    }

    #[test]
    fn showing_a_preset_never_changes_it() {
        let mut w = Window::open("show");
        let fixtures = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../peace-core/tests/fixtures"));
        let files = [fixtures.clone(), fixtures.join("golden")].into_iter().flat_map(|d| fs::read_dir(d).unwrap()).map(|f| f.unwrap().path());
        let mut shown = 0;
        for path in files.filter(|p| p.extension().is_some_and(|e| e == "peace")) {
            let config = preset::read(&ini::decode(&fs::read(&path).unwrap()), &Limits::default());
            for speaker in 0..config.speakers.len() {
                let state = w.ui.as_mut().unwrap().state_mut();
                (state.config, state.speaker, state.curve) = (config.clone(), speaker, None);
                w.ui.as_mut().unwrap().run_steps(2);
                assert!(w.ui.as_ref().unwrap().state().config == config, "{} speaker {speaker}", path.display());
            }
            shown += 1;
        }
        assert_eq!(shown, 24 + 40);
        w.close();
        assert!(!w.dir.join("peace.txt").exists());
    }

    #[test]
    fn saving_under_a_new_name() {
        let mut w = Window::open("save");
        w.ui.as_mut().unwrap().state_mut().new_name = "Mine".into();
        w.steps();
        w.click("Save");
        assert!(w.ui.as_ref().unwrap().state().presets.contains(&"Mine".to_string()));
        assert_eq!(w.expected("Mine"), w.expected("Rock"));
        // An existing preset is never overwritten.
        let before = w.read("Vocal.peace");
        w.ui.as_mut().unwrap().state_mut().new_name = "vocal".into();
        w.steps();
        w.click("Save");
        assert_eq!(w.read("Vocal.peace"), before);
    }
}

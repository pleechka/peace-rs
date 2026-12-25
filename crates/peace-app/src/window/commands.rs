//! The window for own Equalizer APO commands, and Equalizer APO's editor for them.
use super::*;
use crate::{editor::Editor, panel::{Event, Kind, Panel, RESIZED}};

/// Controls of this window. `+ 0..3`: before the configuration, after the device, after the configuration.
pub mod command_id {
    pub const FIELD: u16 = 100;
    pub const FIELD_LABEL: u16 = 103;
    pub const EXAMPLES: u16 = 106;
    pub const EXAMPLES_LABEL: u16 = 109;
    pub const DEVICE: u16 = 112;
    pub const PROGRAM: u16 = 113;
    pub const PROGRAM_LABEL: u16 = 114;
    pub const SAVE: u16 = 115;
    pub const CANCEL: u16 = 116;
    pub const HELP: u16 = 117;
    pub const TEST: u16 = 118;
    pub const EDITOR: u16 = 119;
    pub const RESET: u16 = 120;
    pub const PANIC: u16 = 121;
}
use command_id::*;

/// `commands \x0E English \x0E Czech ...`, a tab between commands.
const EXAMPLE_FILE: &str = include_str!("../../assets/lang/examples.txt");
const EXAMPLE_LANGUAGES: [&str; 10] = ["English", "Czech", "Spanish", "German", "French", "Italian", "Dutch", "", "Turkish", "Ukrainian"];
const PANIC_DB: i32 = -30;
const EDITOR_CHECK: u32 = 2000;

fn examples(language: &str) -> Vec<(String, &'static str)> {
    let column = EXAMPLE_LANGUAGES.iter().position(|l| *l == language).unwrap_or(0) + 1;
    EXAMPLE_FILE.lines().filter_map(|line| {
        let parts: Vec<&str> = line.split('\x0E').collect();
        let name = parts.get(column).filter(|n| !n.is_empty()).or(parts.get(1))?;
        Some((parts[0].replace('\t', "\r\n"), *name))
    }).collect()
}

/// Places everything for a window of this size.
fn arrange(p: &Panel, (w, h): (i32, i32)) {
    const M: i32 = 5;
    const LINE: i32 = 20;
    const BUTTON: (i32, i32) = (88, 25);
    let side = (w as f64 / 3.0).round() as i32;
    let part = ((h - 3 * M - LINE - BUTTON.1) as f64 / 4.0).round() as i32;
    let (left_w, right) = (w - 3 * M - side, w - M - side);
    let fields = [(M, part - LINE), (LINE + 2 * M + part, part - 2 * LINE), (4 * M + 3 * part, part - LINE)];
    for (i, (y, height)) in fields.into_iter().enumerate() {
        let i = i as u16;
        p.place(FIELD_LABEL + i, (M, y + 5, left_w, 15));
        p.place(FIELD + i, (M, y + LINE, left_w, height));
        p.place(EXAMPLES_LABEL + i, (right, y + 5, side, 15));
        p.place(EXAMPLES + i, (right, y + LINE, side, height));
    }
    p.place(DEVICE, (M, 2 * M + part, w - 2 * M, LINE));
    p.place(PROGRAM_LABEL, (M, 3 * M + 2 * part + 5, w - 2 * M, 15));
    p.place(PROGRAM, (M, LINE + 3 * M + 2 * part, w - 2 * M, part - LINE));
    let y = h - M - BUTTON.1;
    let step = BUTTON.0 + M;
    for (i, id) in [SAVE, CANCEL, HELP, TEST].into_iter().enumerate() { p.place(id, (M + i as i32 * step, y, BUTTON.0, BUTTON.1)); }
    p.place(EDITOR, (w - 2 * step - (step + 50), y, BUTTON.0 + 50, BUTTON.1));
    p.place(RESET, (w - 2 * step, y, BUTTON.0, BUTTON.1));
    p.place(PANIC, (w - step, y, BUTTON.0, BUTTON.1));
}

impl App {
    pub fn open_commands(&mut self) {
        let smallest = Kind::Commands.smallest().unwrap_or_default();
        let size = |key, default: i32| (self.state.settings.number("General", key, default as f64) as i32).max(default - 200);
        let size = (size("Commands Window Width", smallest.0 + 200).max(smallest.0), size("Commands Window Height", smallest.1 + 150).max(smallest.1));
        self.open_panel(Kind::Commands, self.texts.get(2500), size, |a, p| {
            let t = |n| a.texts.get(n);
            let nowhere = (0, 0, 10, 10);
            let names: Vec<&str> = examples(a.texts.language()).iter().map(|e| e.1).collect();
            for (i, text) in [2550, 2556, 2570].into_iter().enumerate() {
                let i = i as u16;
                p.label(FIELD_LABEL + i, 0, 0, 10, t(text));
                p.lines(FIELD + i, nowhere, false, t(2520));
                p.label(EXAMPLES_LABEL + i, 0, 0, 10, t(2509));
                p.list(EXAMPLES + i, nowhere, &names, t(2510));
            }
            p.add(DEVICE, win::EDIT, nowhere, 0x0001_0880, 0x200, Font::Normal, "", t(2553));
            p.label(PROGRAM_LABEL, 0, 0, 10, t(2560));
            p.lines(PROGRAM, nowhere, true, "");
            for (id, text) in [(SAVE, 2700), (CANCEL, 2730), (HELP, 2740), (TEST, 2710), (RESET, 2750)] { p.button(id, 0, 0, 88, t(text), t(text + 2)); }
            p.button(EDITOR, 0, 0, 88, t(2780), &format!("{}\r\n{}", t(2782), a.texts.with(2783, "Peace-rs")));
            p.button(PANIC, 0, 0, 88, t(2770), &format!("{} {PANIC_DB} dB", t(2772)));
            arrange(p, size);
        });
        self.fill_commands(true);
    }

    /// Shows what the program makes of the configuration, and with `own` the user's commands.
    pub(super) fn fill_commands(&self, own: bool) {
        let Some(p) = self.panel(Kind::Commands) else { return };
        let (device, program) = self.state.program();
        p.set(DEVICE, &device);
        p.set(PROGRAM, &program);
        if own { for (i, text) in self.state.commands().into_iter().enumerate() { p.set(FIELD + i as u16, &text.replace("\r\n", "\n").replace('\n', "\r\n")); } }
        let editing = self.editor.is_some();
        for i in [1, 2] { for id in [FIELD, EXAMPLES] { p.enable(id + i, !editing); } }
        p.set(EDITOR, self.texts.get(if editing { 2784 } else { 2780 }));
    }

    fn typed_commands(&self) -> Option<[String; 3]> {
        let p = self.panel(Kind::Commands)?;
        Some([0, 1, 2].map(|i| p.text(FIELD + i).trim().to_string()))
    }

    pub(super) fn commands_event(&mut self, e: Event) {
        if e.code == RESIZED {
            let (w, h) = ((e.value & 0xFFFF) as i32, (e.value >> 16 & 0xFFFF) as i32);
            // Minimising has no size.
            if w == 0 { return; }
            if let Some(p) = self.panel(Kind::Commands) { arrange(p, (w, h)); }
            for (key, v) in [("Commands Window Width", w), ("Commands Window Height", h)] {
                if self.state.settings.number("General", key, 0.0) as i32 != v { self.state.settings.set("General", key, &v.to_string()); self.resized = true; }
            }
            return;
        }
        if (EXAMPLES..EXAMPLES + 3).contains(&e.id) && e.code == LBN_SELCHANGE as u16 {
            let i = e.id - EXAMPLES;
            let Some((list, field)) = self.panel(Kind::Commands).map(|p| (p.item(e.id), p.item(FIELD + i))) else { return };
            let chosen = win::send(list, LB_GETCURSEL, 0, 0);
            let Some((text, name)) = usize::try_from(chosen).ok().and_then(|i| examples(self.texts.language()).into_iter().nth(i)) else { return };
            if self.message_box(&self.texts.with(2505, name), MB_YESNO | MB_ICONQUESTION) { win::send_text(field, EM_REPLACESEL, 1, &text); }
            return;
        }
        if e.code != 0 { return; }
        match e.id {
            SAVE => {
                let Some(typed) = self.typed_commands() else { return };
                self.state.trial = None;
                self.close_panel(Kind::Commands);
                if self.state.commands() != typed {
                    self.state.set_commands(typed);
                    self.state.edited();
                } else {
                    self.state.send();
                }
                self.fill_switches();
                self.changed();
            }
            CANCEL => self.close_panel(Kind::Commands),
            TEST => self.try_commands(self.typed_commands()),
            RESET => {
                self.try_commands(None);
                self.fill_commands(true);
            }
            PANIC => self.try_commands(Some([format!("Channel: All\r\nPreamp: {PANIC_DB} dB"), String::new(), String::new()])),
            HELP => self.help("commands.htm"),
            EDITOR => if self.editor.is_some() { self.stop_editor() } else { self.start_editor() },
            _ => {}
        }
    }

    /// Commands for trying out; they are not stored.
    fn try_commands(&mut self, commands: Option<[String; 3]>) {
        self.state.trial = commands;
        self.state.send();
    }

    /// What closing the window takes back.
    pub(super) fn commands_closed(&mut self) {
        if self.resized {
            self.resized = false;
            for key in ["Commands Window Width", "Commands Window Height"] {
                let v = self.state.settings.string("General", key);
                self.state.remember("General", key, &v);
            }
        }
        if self.state.trial.is_some() { self.try_commands(None); }
    }

    fn start_editor(&mut self) {
        if self.state.settings.number("Configuration Editor", "Hide Introduction", 0.0) != 1.0 && !self.editor_introduction() { return; }
        if self.answers.is_some() { return; }
        let [_, after_device, after] = self.state.commands();
        match Editor::start(&self.state.store.dir, [&after_device, &after]) {
            Ok(editor) => {
                self.state.includes = Some(editor.names());
                self.editor = Some(editor);
                // SAFETY: a timer of this window.
                unsafe { SetTimer(Some(self.hwnd), EDITOR_TIMER, EDITOR_CHECK, None); }
            }
            Err(crate::editor::Problem::Running) => self.tell(&self.texts.with(2803, "Peace-rs")),
            Err(crate::editor::Problem::Failed(e)) => self.tell(&format!("{}\n\n{e}", self.texts.get(2805))),
        }
        self.state.send();
        self.fill_commands(true);
    }

    /// Says that plugins can interrupt the sound. True when the editor may start.
    fn editor_introduction(&mut self) -> bool {
        const TEXT: u16 = 100;
        const HIDE: u16 = 101;
        const MORE: u16 = 102;
        if let Some(a) = &mut self.answers { return !a.is_empty() && a.remove(0) == "yes"; }
        let (mut hide, mut more) = (false, false);
        let mut act = |h: HWND, id: u16, _: u16| {
            hide = form::checked(h, HIDE);
            more = id == MORE;
            id == MORE || id == form::OK
        };
        let fonts = self.fonts.clone();
        let mut f = form::Form::new(&fonts, "Peace-rs", (560, 190), &mut act);
        f.lines(TEXT, (10, 10, 540, 110), self.texts.get(2777));
        f.check(HIDE, 10, 128, self.texts.get(2778));
        f.wide_button(form::OK, 10, 155, 150, self.texts.get(2779));
        f.wide_button(MORE, 170, 155, 380, self.texts.get(2776));
        let done = f.show(self.dialog_start());
        self.dialog_done();
        if !done { return false; }
        if hide { self.state.remember("Configuration Editor", "Hide Introduction", "1"); }
        if more { self.help("engine.htm"); }
        !more
    }

    /// Takes over what was changed in the editor, and notices when it was closed.
    pub(super) fn check_editor(&mut self) {
        let Some(editor) = &mut self.editor else { return };
        let (changed, ended) = (editor.changes(), editor.ended());
        if ended { return self.stop_editor(); }
        if let Some(texts) = changed { self.edited_outside(texts); }
    }

    pub(super) fn stop_editor(&mut self) {
        let Some(mut editor) = self.editor.take() else { return };
        // SAFETY: a timer of this window.
        unsafe { let _ = KillTimer(Some(self.hwnd), EDITOR_TIMER); }
        editor.stop();
        // The last changes, before the files are removed.
        let changed = editor.changes();
        self.state.includes = None;
        if let Some(texts) = changed { self.edited_outside(texts) } else { self.state.send(); }
        self.fill_commands(true);
    }

    fn edited_outside(&mut self, [after_device, after]: [String; 2]) {
        let [before, ..] = self.state.commands();
        self.state.set_commands([before, after_device, after]);
        self.state.edited();
        self.fill_commands(true);
        self.fill_switches();
        self.changed();
    }
}

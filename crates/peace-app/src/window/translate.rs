//! The window for translating the texts of the program.
use super::*;
use crate::{lang, panel::{Event, Kind}};

pub mod translate_id {
    pub const CURRENT: u16 = 101;
    pub const NEW: u16 = 102;
    pub const FROM: u16 = 104;
    pub const TO: u16 = 105;
    pub const WORDS: u16 = 106;
    /// First, next and previous line with the words.
    pub const SEARCH: u16 = 107;
    pub const LINES_FROM: u16 = 110;
    pub const LINES_TO: u16 = 111;
    pub const COUNT_FROM: u16 = 112;
    pub const COUNT_TO: u16 = 113;
    pub const CREATE: u16 = 114;
    pub const COPY: u16 = 115;
    pub const CHECK: u16 = 116;
    pub const HELP: u16 = 117;
}
use translate_id::*;

const G: &str = "General";
const SEARCH_PICTURES: [&str; 3] = ["search", "searchdown", "searchup"];

/// What the translation window shows.
#[derive(Default)]
pub struct Translation {
    /// Both languages with the numbers of their texts.
    from: Vec<(u16, String)>,
    to: Vec<(u16, String)>,
    /// The language on the right, if there is one.
    name: Option<String>,
    /// The number of the text in the fields.
    line: Option<u16>,
    changed: bool,
}

fn shown((n, text): &(u16, String)) -> String { format!("{n:04} {text}") }

fn set_lines(list: HWND, lines: &[(u16, String)], width: usize) {
    win::send(list, WM_SETREDRAW, 0, 0);
    win::send(list, LB_RESETCONTENT, 0, 0);
    win::send(list, LB_INITSTORAGE, lines.len(), 200 * lines.len() as isize);
    for l in lines { win::send_text(list, LB_ADDSTRING, 0, &shown(l)); }
    win::send(list, LB_SETHORIZONTALEXTENT, width, 0);
    win::send(list, WM_SETREDRAW, 1, 0);
    // SAFETY: plain window call.
    unsafe { let _ = InvalidateRect(Some(list), None, true); }
}

impl App {
    /// All languages in the order of the lists.
    pub(super) fn languages(&self) -> Vec<String> { lang::names(&self.state.store.dir) }

    pub fn open_translate(&mut self) {
        const W: i32 = 1000;
        const H: i32 = 700;
        const HALF: i32 = (W - 30) / 2;
        const LINES_H: i32 = H - 100 - 30 - 25;
        if self.panel(Kind::Translate).is_none() { self.translation = Translation::default(); }
        self.open_panel(Kind::Translate, &format!("{SHORT} {}", self.texts.get(1900)), (W, H), |a, p| {
            let t = |n| a.texts.get(n);
            let names = a.languages();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let wide = |n, least: i32| (p.width(t(n)) + 8).max(least);
            let current = a.texts.language();
            p.add(CURRENT, win::EDIT, (10, 10, W - 20, 20), 0x0001_0880, 0x200, Font::Normal, "", "");
            p.edit(NEW, 10, 32, W - 20, "", t(1935));
            const Y: i32 = 60;
            const COMBO: i32 = 130;
            p.label(0, 10, Y + 4, 0, t(1920));
            let x = 12 + p.width(t(1920));
            p.combo(FROM, x, Y, COMBO, &names, names.iter().position(|n| *n == current).unwrap_or(0), t(1922));
            let words = x + COMBO + 10;
            p.edit(WORDS, words, Y, (10 + HALF - 97 - words).min(150), "", t(1925));
            for n in 0..3 { p.picture_button(SEARCH + n, (10 + HALF - 93 + 32 * n as i32, Y - 2, 29, 25), t(1927 + n), a.pictures.get(SEARCH_PICTURES[n as usize]), t(1927 + n)); }
            let right = 20 + HALF;
            p.label(0, right, Y + 4, 0, t(1940));
            let x = right + 2 + p.width(t(1940));
            p.combo(TO, x, Y, COMBO, &names, usize::MAX, t(1942));
            p.button(CREATE, x + COMBO + 10, Y - 2, wide(1960, 87), t(1960), t(1962));
            p.button(COPY, x + COMBO + 20 + wide(1960, 87), Y - 2, wide(1970, 87), t(1970), t(1972));
            p.list(LINES_FROM, (10, 92, HALF, LINES_H), &[], t(1932));
            p.list(LINES_TO, (right, 92, HALF, LINES_H), &[], &format!("{}\r\n{}", t(1952), t(1953)));
            let below = 92 + LINES_H + 2;
            p.label(COUNT_FROM, 10, below, HALF, "");
            p.add(COUNT_TO, win::STATIC, (right + HALF / 2, below, HALF / 2, 20), 0x102, 0, Font::Normal, "", "");
            p.button(HELP, 10, H - 35, wide(1913, 87), t(1913), t(1914));
            p.button(CHECK, right, H - 35, wide(1915, 87), t(1915), t(1917));
            p.button(2, W - 10 - wide(1910, 87), H - 35, wide(1910, 87), t(1910), t(1912));
        });
        let last = self.state.settings.string(G, "Translation Language");
        if self.translation.name.is_none() && !last.is_empty() && self.languages().contains(&last) { self.translation.name = Some(last); }
        self.read_languages();
    }

    /// Fills both lists from the files.
    fn read_languages(&mut self) {
        let names = self.languages();
        let dir = self.state.store.dir.clone();
        let from = self.panel(Kind::Translate).and_then(|p| names.get(p.chosen(FROM))).cloned().unwrap_or_default();
        self.translation.from = lang::lines(&from, &dir);
        self.translation.to = self.translation.name.as_ref().map(|n| lang::lines(n, &dir)).unwrap_or_default();
        self.translation.line = None;
        let Some(p) = self.panel(Kind::Translate) else { return };
        let t = &self.translation;
        // Measuring every line takes long, and the longest is about the widest.
        let width = |lines: &[(u16, String)]| lines.iter().max_by_key(|l| l.1.len()).map_or(0, |l| p.width(&shown(l)) as usize + 40);
        set_lines(p.item(LINES_FROM), &t.from, width(&t.from));
        set_lines(p.item(LINES_TO), &t.to, width(&t.to));
        win::send(p.item(TO), CB_SETCURSEL, t.name.as_ref().and_then(|n| names.iter().position(|m| m == n)).unwrap_or(usize::MAX), 0);
        p.set(COUNT_FROM, &format!("{} {}", t.from.len(), self.texts.get(1933)));
        self.count_lines();
        p.enable(NEW, t.name.as_ref().is_some_and(|n| !lang::built_in(n)));
        let first = self.translation.from.first().map(|l| l.0);
        self.show_line(first);
    }

    fn count_lines(&self) {
        if let Some(p) = self.panel(Kind::Translate) { p.set(COUNT_TO, &format!("{} {}", self.translation.to.len(), self.texts.get(1955))); }
    }

    /// Shows a text in both fields and lists.
    fn show_line(&mut self, line: Option<u16>) {
        self.translation.line = line;
        let (Some(p), Some(n)) = (self.panel(Kind::Translate), line) else { return };
        for (lines, list, field) in [(&self.translation.from, LINES_FROM, CURRENT), (&self.translation.to, LINES_TO, NEW)] {
            let i = lines.iter().position(|l| l.0 == n);
            win::send(p.item(list), LB_SETCURSEL, i.unwrap_or(usize::MAX), 0);
            p.set(field, i.map_or("", |i| &lines[i].1));
        }
    }

    /// Takes over what was typed and writes the file when that is something new.
    fn save_line(&mut self) {
        let (Some(p), Some(n)) = (self.panel(Kind::Translate), self.translation.line) else { return };
        let Some(name) = self.translation.name.clone().filter(|n| !lang::built_in(n)) else { return };
        let text = p.text(NEW).trim().to_string();
        let list = p.item(LINES_TO);
        let place = self.translation.to.binary_search_by_key(&n, |l| l.0);
        let line = (n, text);
        match place {
            Ok(i) if self.translation.to[i].1 == line.1 => return,
            Err(_) if line.1.is_empty() => return,
            Ok(i) => {
                win::send(list, LB_DELETESTRING, i, 0);
                win::send_text(list, LB_INSERTSTRING, i, &shown(&line));
                self.translation.to[i] = line;
            }
            Err(i) => {
                win::send_text(list, LB_INSERTSTRING, i, &shown(&line));
                self.translation.to.insert(i, line);
            }
        }
        self.write_language(&name);
    }

    fn write_language(&mut self, name: &str) {
        self.translation.changed = true;
        self.count_lines();
        if self.state.blocked { return; }
        let file = lang::file(name, &self.state.store.dir);
        if lang::write(&file, &self.translation.to).is_err() { self.tell(&self.texts.with(1965, &file.display().to_string())); }
    }

    /// Before the window goes: the last text, and the program takes over its own language.
    pub(super) fn translation_closed(&mut self) {
        self.save_line();
        if let Some(name) = self.translation.name.clone() { self.state.remember(G, "Translation Language", &name); }
        if self.translation.changed && self.translation.name.as_deref() == Some(self.texts.language()) {
            self.texts = Texts::open(self.texts.language(), &self.state.store.dir);
            self.rebuild();
        }
        self.translation = Translation::default();
    }

    pub(super) fn translate_event(&mut self, e: Event) {
        const CHOSEN: u16 = CBN_SELCHANGE as u16;
        let Some(p) = self.panel(Kind::Translate) else { return };
        let chosen = p.chosen(e.id);
        match (e.id, e.code) {
            (NEW, code) if code as u32 == EN_KILLFOCUS => self.save_line(),
            (FROM, CHOSEN) => { self.save_line(); self.read_languages(); }
            (TO, CHOSEN) => {
                self.save_line();
                let name = self.languages().get(chosen).cloned();
                if name.as_ref().is_some_and(|n| lang::built_in(n)) { self.tell(self.texts.get(1941)); }
                self.translation.name = name;
                self.read_languages();
            }
            (LINES_FROM | LINES_TO, code) if code as u32 == LBN_SELCHANGE => {
                let i = win::send(p.item(e.id), LB_GETCURSEL, 0, 0) as usize;
                let lines = if e.id == LINES_FROM { &self.translation.from } else { &self.translation.to };
                let Some(n) = lines.get(i).map(|l| l.0) else { return };
                self.save_line();
                if self.translation.from.iter().any(|l| l.0 == n) { self.show_line(Some(n)); } else { self.tell(self.texts.get(1954)); }
            }
            (id, 0) if (SEARCH..SEARCH + 3).contains(&id) => {
                let words = p.text(WORDS).to_lowercase();
                self.save_line();
                self.search_words(&words, id - SEARCH);
            }
            (CREATE, 0) => self.new_language(false),
            (COPY, 0) => self.new_language(true),
            (CHECK, 0) => self.check_translation(),
            (HELP, 0) => self.help("translating.htm"),
            _ => {}
        }
    }

    /// Goes to the first, next or previous line that has all words.
    fn search_words(&mut self, words: &str, which: u16) {
        let (lines, words) = (&self.translation.from, words.split_whitespace().collect::<Vec<_>>());
        let n = lines.len();
        if words.is_empty() || n == 0 { return; }
        let now = self.translation.line.and_then(|l| lines.iter().position(|m| m.0 == l)).unwrap_or(0);
        let found = (0..n).map(|i| match which { 0 => i, 1 => (now + 1 + i) % n, _ => (now + 2 * n - 1 - i) % n })
            .find(|i| { let text = shown(&lines[*i]).to_lowercase(); words.iter().all(|w| text.contains(w)) });
        if let Some(line) = found.map(|i| lines[i].0) { self.show_line(Some(line)); }
    }

    fn new_language(&mut self, copy: bool) {
        self.save_line();
        let from = self.translation.name.clone().unwrap_or_default();
        if copy && from.is_empty() { return; }
        let question = self.texts.get(1961);
        let Some(name) = self.ask_line(SHORT, question, if copy { &from } else { "" }) else { return };
        let name: String = name.chars().filter(|c| !c.is_control() && !"~`!@#$%^&*(){}[]|\\:;'<>,.?/\"".contains(*c)).collect();
        let name = name.trim();
        if name.is_empty() { return; }
        let (dir, file) = (self.state.store.dir.clone(), lang::file(name, &self.state.store.dir));
        if self.languages().iter().any(|n| n.eq_ignore_ascii_case(name)) || file.exists() { return self.tell(&self.texts.with(1963, &file.display().to_string())); }
        let lines = if copy { lang::lines(&from, &dir) } else { Vec::new() };
        if self.state.blocked || lang::write(&file, &lines).is_err() { return self.tell(&self.texts.with(1965, &file.display().to_string())); }
        self.translation.name = Some(name.into());
        self.fill_languages();
        self.read_languages();
    }

    /// Another language is there: all lists of languages show it.
    fn fill_languages(&self) {
        let names = self.languages();
        for (kind, id) in [(Kind::Translate, FROM), (Kind::Translate, TO), (Kind::Settings, super::settings::settings_id::LANGUAGE)] {
            let Some(p) = self.panel(kind) else { continue };
            let h = p.item(id);
            let chosen = win::text(h);
            crate::panel::fill(h, names.iter().map(String::as_str));
            win::send(h, CB_SETCURSEL, names.iter().position(|n| *n == chosen).unwrap_or(usize::MAX), 0);
        }
    }

    fn check_translation(&mut self) {
        self.save_line();
        if self.translation.name.is_none() { return; }
        let t = &self.translation;
        let missing: Vec<String> = t.from.iter().filter(|f| !t.to.iter().any(|l| l.0 == f.0 && !l.1.is_empty())).map(|f| format!("{:04}", f.0)).collect();
        if missing.is_empty() { return self.tell(self.texts.get(1918)); }
        self.tell(&format!("{}\n\n{}", self.texts.get(1919), missing.join(" ")));
    }

    /// Ctrl+Delete: a text nobody uses any more.
    pub(super) fn delete_line(&mut self) {
        let Some(p) = self.panel(Kind::Translate) else { return };
        let i = win::send(p.item(LINES_TO), LB_GETCURSEL, 0, 0) as usize;
        let (Some(name), Some(line)) = (self.translation.name.clone().filter(|n| !lang::built_in(n)), self.translation.to.get(i).map(shown)) else { return };
        if !self.ask(&self.texts.with(1983, &line)) { return; }
        self.translation.to.remove(i);
        self.write_language(&name);
        self.read_languages();
    }

    /// After another choice of colours.
    pub(super) fn search_look(&self) {
        let Some(p) = self.panel(Kind::Translate) else { return };
        for (id, name) in (SEARCH..).zip(SEARCH_PICTURES) { win::send(p.item(id), BM_SETIMAGE, IMAGE_BITMAP.0 as usize, self.pictures.get(name)); }
    }
}

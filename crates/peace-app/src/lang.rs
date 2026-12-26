//! Interface texts from Peace's own translation files (`number = text`).
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::Mutex};

macro_rules! languages {
    ($($name:literal),* $(,)?) => { &[$(($name, include_str!(concat!("../assets/lang/", $name, ".plf")))),*] };
}

pub const LANGUAGES: &[(&str, &str)] = languages![
    "English", "Chinese simplified", "Chinese traditional", "Czech", "Dutch", "French", "German", "Italian",
    "Korean", "Portuguese", "Russian UTF8", "Serbian", "Spanish", "Turkish", "Ukrainian",
];

/// Texts about the Copy command in the speaker dialog.
const COPY_TEXTS: std::ops::RangeInclusive<u16> = 170..=173;

/// Whether a language belongs to the program and cannot be changed.
pub fn built_in(name: &str) -> bool { LANGUAGES.iter().any(|l| l.0.eq_ignore_ascii_case(name)) }

/// The file of a language the user made.
pub fn file(name: &str, dir: &Path) -> PathBuf { dir.join(format!("{name}.plf")) }

/// The names of all languages: Peace's and those in the folder.
pub fn names(dir: &Path) -> Vec<String> {
    let mut own: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("plf"))).filter_map(|p| p.file_stem()?.to_str().map(str::to_string)).filter(|n| !built_in(n)).collect();
    own.sort_by_key(|n| n.to_lowercase());
    LANGUAGES.iter().map(|l| l.0.to_string()).chain(own).collect()
}

fn parse(text: &str) -> impl Iterator<Item = (u16, &str)> {
    text.lines().filter_map(|l| {
        // Peace trims both sides, so a line without a text has no space behind the sign.
        let (n, text) = l.trim_start_matches('\u{feff}').split_once('=')?;
        Some((n.trim().parse().ok()?, text.trim()))
    })
}

fn content(name: &str, dir: &Path) -> Option<String> {
    if let Some(l) = LANGUAGES.iter().find(|l| l.0.eq_ignore_ascii_case(name)) { return Some(l.1.into()); }
    if name.is_empty() || !crate::store::valid_name(name) { return None; }
    std::fs::read(file(name, dir)).ok().map(|b| peace_core::ini::decode(&b))
}

/// The texts of one language in the order of their numbers, without the English behind it.
pub fn lines(name: &str, dir: &Path) -> Vec<(u16, String)> {
    let text = content(name, dir).unwrap_or_default();
    let all: std::collections::BTreeMap<u16, String> = parse(&text).map(|(n, t)| (n, t.to_string())).collect();
    all.into_iter().collect()
}

pub fn write(file: &Path, lines: &[(u16, String)]) -> std::io::Result<()> {
    let text: String = lines.iter().map(|(n, t)| format!("{n} = {t}\r\n")).collect();
    std::fs::write(file, format!("\u{feff}{text}"))
}

/// Texts are used everywhere as constants, so each one that was ever read stays.
fn keep(text: &str) -> &'static str {
    static ALL: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    if let Some(t) = all.get(text) { return t; }
    let new: &'static str = Box::leak(text.into());
    all.insert(new);
    new
}

pub struct Texts {
    texts: HashMap<u16, &'static str>,
    russian: bool,
    language: &'static str,
}

impl Texts {
    /// `name` is the `Language` setting. English fills in what a translation lacks.
    #[cfg(test)]
    pub fn new(name: &str) -> Self { Self::open(name, Path::new("")) }

    /// The same with the languages of the user in a folder.
    pub fn open(name: &str, dir: &Path) -> Self {
        // "Russian" is the same translation in another encoding.
        let name = if name.eq_ignore_ascii_case("Russian") { "Russian UTF8" } else { name };
        let mut texts: HashMap<u16, &'static str> = HashMap::new();
        let mut english = Vec::new();
        let mut language = LANGUAGES.iter().map(|l| l.0).find(|l| l.eq_ignore_ascii_case(name)).unwrap_or(LANGUAGES[0].0);
        let chosen = LANGUAGES.iter().filter(|l| l.0.eq_ignore_ascii_case(name) && l.0 != LANGUAGES[0].0);
        for (_, file) in LANGUAGES[..1].iter().chain(chosen) {
            texts.extend(parse(file));
            if english.is_empty() { english = COPY_TEXTS.map(|n| (n, texts[&n])).collect(); }
        }
        if let Some(own) = Some(name).filter(|n| !built_in(n)).and_then(|n| content(n, dir)) {
            language = keep(name);
            texts.extend(parse(&own).filter(|t| !t.1.is_empty()).map(|(n, t)| (n, keep(t))));
        }
        // Copies of it are Russian, too.
        let russian = language.starts_with("Russian");
        // Older translations still have names of speaker groups under these
        // numbers. The current text is an example with an equals sign.
        if !texts[COPY_TEXTS.end()].contains('=') { texts.extend(english); }
        if russian && built_in(language) { texts.extend([(170, "Выбрать динамик или динамики"), (171, "Команда Copy")]); }
        Texts { texts, russian, language }
    }

    /// The name of the translation file.
    pub fn language(&self) -> &'static str { self.language }

    pub fn get(&self, id: u16) -> &'static str {
        // The windows are tested in every language, so a text without a translation shows up there.
        #[cfg(test)]
        assert!(self.language != "Russian UTF8" || tests::in_russian(id), "text {id} is not translated");
        self.texts.get(&id).copied().unwrap_or("")
    }

    /// Fills in `$1`.
    pub fn with(&self, id: u16, value: &str) -> String {
        self.get(id).replace("$1", value)
    }

    /// Fills in `$1`, `$2` and so on.
    pub fn with_all(&self, id: u16, values: &[&str]) -> String {
        values.iter().enumerate().fold(self.get(id).to_string(), |s, (i, v)| s.replace(&format!("${}", i + 1), v))
    }

    /// Texts that Peace does not have.
    pub fn own(&self, english: &'static str, russian: &'static str) -> &'static str {
        if self.russian { russian } else { english }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn in_russian(id: u16) -> bool {
        static MISSING: std::sync::LazyLock<HashSet<u16>> = std::sync::LazyLock::new(|| {
            let ids = |name| parse(LANGUAGES.iter().find(|l| l.0 == name).unwrap().1).filter(|t| !t.1.is_empty()).map(|t| t.0).collect::<HashSet<u16>>();
            &ids("English") - &ids("Russian UTF8")
        });
        !MISSING.contains(&id)
    }

    #[test]
    fn every_language_has_the_window_texts() {
        for (name, _) in LANGUAGES {
            let t = Texts::new(name);
            for id in [30, 31, 33, 80, 220, 240, 260, 550, 750, 800, 900, 1000, 3200, 3217, 3402, 6999] {
                assert!(!t.get(id).is_empty(), "{name}: {id}");
            }
        }
    }

    #[test]
    fn translation_with_english_behind_it() {
        let t = Texts::new("Russian");
        assert_eq!(t.get(33), "Частоты");
        assert_eq!(t.get(565), "На панели задач");
        assert_eq!(Texts::new("Turkish").get(8000), "MIDI panel");
        assert_eq!(t.with(262, "Rock"), "Удалить конфигурацию Rock?");
        assert_eq!((t.get(171), Texts::new("German").get(171)), ("Команда Copy", "Copy command"));
        assert_eq!(Texts::new("Klingon").get(33), "Frequencies");
    }

    #[test]
    fn languages_of_the_user() {
        let dir = std::env::temp_dir().join(format!("peace-rs-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(names(&dir).len(), LANGUAGES.len());
        write(&file("Klingon", &dir), &[(33, "Hz mey'".into()), (34, String::new()), (565, "a = b".into())]).unwrap();
        // Peace's own files may lie there, too.
        write(&file("German", &dir), &[(33, "wrong".into())]).unwrap();
        assert_eq!(names(&dir)[LANGUAGES.len()..], ["Klingon"]);
        assert_eq!(lines("Klingon", &dir), [(33, "Hz mey'".to_string()), (34, String::new()), (565, "a = b".into())]);
        let t = Texts::open("Klingon", &dir);
        assert_eq!((t.get(33), t.get(34), t.get(565), t.language()), ("Hz mey'", Texts::new("English").get(34), "a = b", "Klingon"));
        assert_ne!(Texts::open("German", &dir).get(33), "wrong");
        assert!(lines("..\\Klingon", &dir).is_empty());
        // The numbers Peace's translations have in common with the English file.
        assert_eq!(lines("English", &dir).len(), parse(LANGUAGES[0].1).count());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

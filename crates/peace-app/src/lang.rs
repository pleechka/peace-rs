//! Interface texts from Peace's own translation files (`number = text`).
use std::collections::HashMap;

macro_rules! languages {
    ($($name:literal),* $(,)?) => { &[$(($name, include_str!(concat!("../assets/lang/", $name, ".plf")))),*] };
}

pub const LANGUAGES: &[(&str, &str)] = languages![
    "English", "Chinese simplified", "Chinese traditional", "Czech", "Dutch", "French", "German", "Italian",
    "Korean", "Portuguese", "Russian UTF8", "Serbian", "Spanish", "Turkish", "Ukrainian",
];

/// Texts about the Copy command in the speaker dialog.
const COPY_TEXTS: std::ops::RangeInclusive<u16> = 170..=173;

pub struct Texts {
    texts: HashMap<u16, &'static str>,
    russian: bool,
    language: &'static str,
}

impl Texts {
    /// `name` is the `Language` setting. English fills in what a translation lacks.
    pub fn new(name: &str) -> Self {
        // "Russian" is the same translation in another encoding.
        let name = if name.eq_ignore_ascii_case("Russian") { "Russian UTF8" } else { name };
        let mut texts: HashMap<u16, &'static str> = HashMap::new();
        let mut english = Vec::new();
        let language = LANGUAGES.iter().map(|l| l.0).find(|l| l.eq_ignore_ascii_case(name)).unwrap_or(LANGUAGES[0].0);
        let chosen = LANGUAGES.iter().filter(|l| l.0.eq_ignore_ascii_case(name) && l.0 != LANGUAGES[0].0);
        for (_, file) in LANGUAGES[..1].iter().chain(chosen) {
            for line in file.lines() {
                if let Some((n, text)) = line.trim_start_matches('\u{feff}').split_once(" = ") {
                    if let Ok(n) = n.trim().parse() { texts.insert(n, text); }
                }
            }
            if english.is_empty() { english = COPY_TEXTS.map(|n| (n, texts[&n])).collect(); }
        }
        let russian = name == "Russian UTF8";
        // Older translations still have names of speaker groups under these
        // numbers. The current text is an example with an equals sign.
        if !texts[COPY_TEXTS.end()].contains('=') { texts.extend(english); }
        if russian { texts.extend([(170, "Выбрать динамик или динамики"), (171, "Команда Copy")]); }
        Texts { texts, russian, language }
    }

    /// The name of the translation file.
    pub fn language(&self) -> &'static str { self.language }

    pub fn get(&self, id: u16) -> &'static str {
        self.texts.get(&id).copied().unwrap_or("")
    }

    /// Fills in `$1`.
    pub fn with(&self, id: u16, value: &str) -> String {
        self.get(id).replace("$1", value)
    }

    /// Texts that Peace does not have.
    pub fn own(&self, english: &'static str, russian: &'static str) -> &'static str {
        if self.russian { russian } else { english }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(t.get(565), "On taskbar");
        assert_eq!(t.with(262, "Rock"), "Удалить конфигурацию Rock?");
        assert_eq!((t.get(171), Texts::new("German").get(171)), ("Команда Copy", "Copy command"));
        assert_eq!(Texts::new("Klingon").get(33), "Frequencies");
    }
}

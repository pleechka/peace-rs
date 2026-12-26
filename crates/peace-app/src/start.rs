//! Peace's command line: `"Configuration" "start" "hide"`, as its shortcuts use it.
use crate::{state::State, store::Store, window::{self, Options}, writer::Writer};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Request {
    pub preset: Option<String>,
    pub start: bool,
    pub hide: bool,
    pub stay: bool,
}

/// What a second start does with the window of the running program.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Show { Stay = 0, Reveal = 1, Hide = 2, /** The setup needs its files. */ Quit = 3 }

impl Request {
    pub fn new(arguments: &[String]) -> Request {
        let word = |w: &str| arguments.iter().skip(1).any(|a| a.trim().eq_ignore_ascii_case(w));
        Request { preset: arguments.first().filter(|a| !a.trim().is_empty()).cloned(), start: word("start"), hide: word("hide"), stay: word("stay") }
    }

    fn show(&self) -> Show {
        if self.hide { Show::Hide } else if self.stay || self.preset.is_some() && !self.start { Show::Stay } else { Show::Reveal }
    }

    /// Does what needs no window. False when the program can end.
    pub fn act(self, options: &mut Options) -> bool {
        let store = Store::open(options.dir.clone());
        let preset = self.preset.clone().filter(|p| store.path(p).exists());
        if self.preset.is_some() && preset.is_none() && !self.start && !self.hide { return false; }
        if options.dir.is_none() && window::tell_running(preset.as_deref().unwrap_or(""), self.show()) { return false; }
        if self.start || self.hide || self.preset.is_none() {
            options.preset = preset;
            options.hidden = self.hide;
            return true;
        }
        // Only the configuration is wanted, not the program. Closing the writer finishes the files.
        if let Some(name) = preset {
            let writer = Writer::new(store.dir.clone(), || ());
            let mut state = State::new(store, writer);
            let _ = state.activate(&name);
        }
        false
    }
}

/// The arguments for a shortcut.
pub fn arguments(preset: Option<&str>, start: Option<Show>) -> String {
    let words = match start { None => "", Some(Show::Reveal) => " \"start\"", Some(Show::Hide) => " \"start\" \"hide\"", Some(Show::Stay | Show::Quit) => " \"start\" \"stay\"" };
    match preset {
        Some(p) => format!("\"{p}\"{words}"),
        // Without a configuration there is nothing to say but to stay hidden.
        None if start == Some(Show::Hide) => format!("\"\"{words}"),
        None => String::new(),
    }
}

/// The name and the description of a shortcut.
pub fn shortcut_name(preset: Option<&str>) -> String {
    preset.map_or("Peace-rs".into(), |p| format!("Peace-rs - {p}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_understood() {
        let read = |text: String| -> Request {
            // No name has a quotation mark in it.
            let parts: Vec<String> = text.split('"').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, s)| s.to_string()).collect();
            Request::new(&parts)
        };
        for preset in [None, Some("Мой бас 2")] {
            for show in [Show::Stay, Show::Reveal, Show::Hide] {
                let r = read(arguments(preset, Some(show)));
                assert_eq!(r.preset.as_deref(), preset);
                // Without a name only hiding makes a difference.
                assert_eq!(r.show(), if preset.is_none() && show == Show::Stay { Show::Reveal } else { show });
            }
        }
        let r = read(arguments(Some("Rock"), None));
        assert_eq!((r.start, r.hide, r.show()), (false, false, Show::Stay));
        assert_eq!(Request::new(&[]).show(), Show::Reveal);
    }
}

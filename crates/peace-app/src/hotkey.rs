//! Keys that work in every program. They are written as in Peace's settings:
//! `^!{F1}` is Ctrl + Alt + F1, `+` is Shift and `#` the Windows key.
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Preset(String),
    /// Several configurations at once.
    Set(String),
    Mute,
    OnOff,
    ShowHide,
    /// Up or down by the step from the settings.
    Preamp(f64),
    Balance(f64),
    Slider(usize, f64),
    /// The last slider moved by a key goes back to 0 dB.
    Zero,
}

/// The keys a configuration can have: as they are stored and as they are shown.
pub const KEYS: [(&str, &str); 73] = [
    ("a", "a"), ("b", "b"), ("c", "c"), ("d", "d"), ("e", "e"), ("f", "f"), ("g", "g"), ("h", "h"), ("i", "i"), ("j", "j"), ("k", "k"), ("l", "l"), ("m", "m"),
    ("n", "n"), ("o", "o"), ("p", "p"), ("q", "q"), ("r", "r"), ("s", "s"), ("t", "t"), ("u", "u"), ("v", "v"), ("w", "w"), ("x", "x"), ("y", "y"), ("z", "z"),
    ("1", "1"), ("2", "2"), ("3", "3"), ("4", "4"), ("5", "5"), ("6", "6"), ("7", "7"), ("8", "8"), ("9", "9"), ("0", "0"),
    ("F1", "F1"), ("F2", "F2"), ("F3", "F3"), ("F4", "F4"), ("F5", "F5"), ("F6", "F6"), ("F7", "F7"), ("F8", "F8"), ("F9", "F9"), ("F10", "F10"), ("F11", "F11"), ("F12", "F12"),
    ("NUMPAD0", "Numpad 0"), ("NUMPAD1", "Numpad 1"), ("NUMPAD2", "Numpad 2"), ("NUMPAD3", "Numpad 3"), ("NUMPAD4", "Numpad 4"),
    ("NUMPAD5", "Numpad 5"), ("NUMPAD6", "Numpad 6"), ("NUMPAD7", "Numpad 7"), ("NUMPAD8", "Numpad 8"), ("NUMPAD9", "Numpad 9"),
    ("NUMPADDIV", "Numpad /"), ("NUMPADMULT", "Numpad *"), ("NUMPADADD", "Numpad +"), ("NUMPADSUB", "Numpad -"),
    ("[", "["), ("]", "]"), ("\\", "\\"), ("/", "/"), ("-", "-"), ("=", "="), (".", "."), (",", ","), (";", ";"), ("'", "'"), ("`", "`"),
];

const NAMED: &[(&str, VIRTUAL_KEY)] = &[
    ("UP", VK_UP), ("DOWN", VK_DOWN), ("LEFT", VK_LEFT), ("RIGHT", VK_RIGHT), ("HOME", VK_HOME), ("END", VK_END), ("PGUP", VK_PRIOR), ("PGDN", VK_NEXT),
    ("INS", VK_INSERT), ("INSERT", VK_INSERT), ("DEL", VK_DELETE), ("DELETE", VK_DELETE), ("BS", VK_BACK), ("BACKSPACE", VK_BACK), ("TAB", VK_TAB), ("ENTER", VK_RETURN),
    ("SPACE", VK_SPACE), ("ESC", VK_ESCAPE), ("ESCAPE", VK_ESCAPE), ("PAUSE", VK_PAUSE), ("BREAK", VK_CANCEL), ("PRINTSCREEN", VK_SNAPSHOT), ("APPSKEY", VK_APPS), ("SLEEP", VK_SLEEP),
    ("SCROLLLOCK", VK_SCROLL), ("NUMLOCK", VK_NUMLOCK), ("CAPSLOCK", VK_CAPITAL),
    ("NUMPADDIV", VK_DIVIDE), ("NUMPADMULT", VK_MULTIPLY), ("NUMPADADD", VK_ADD), ("NUMPADSUB", VK_SUBTRACT), ("NUMPADDOT", VK_DECIMAL), ("NUMPADENTER", VK_RETURN),
    ("BROWSER_BACK", VK_BROWSER_BACK), ("BROWSER_FORWARD", VK_BROWSER_FORWARD), ("BROWSER_REFRESH", VK_BROWSER_REFRESH), ("BROWSER_STOP", VK_BROWSER_STOP),
    ("BROWSER_SEARCH", VK_BROWSER_SEARCH), ("BROWSER_FAVORITES", VK_BROWSER_FAVORITES), ("BROWSER_HOME", VK_BROWSER_HOME),
    ("VOLUME_MUTE", VK_VOLUME_MUTE), ("VOLUME_DOWN", VK_VOLUME_DOWN), ("VOLUME_UP", VK_VOLUME_UP),
    ("MEDIA_NEXT", VK_MEDIA_NEXT_TRACK), ("MEDIA_PREV", VK_MEDIA_PREV_TRACK), ("MEDIA_STOP", VK_MEDIA_STOP), ("MEDIA_PLAY_PAUSE", VK_MEDIA_PLAY_PAUSE),
    ("LAUNCH_MAIL", VK_LAUNCH_MAIL), ("LAUNCH_MEDIA", VK_LAUNCH_MEDIA_SELECT), ("LAUNCH_APP1", VK_LAUNCH_APP1), ("LAUNCH_APP2", VK_LAUNCH_APP2),
];

/// The places of these keys on an American keyboard: the letters of the current layout may be others.
const SIGNS: &[(char, VIRTUAL_KEY)] = &[
    ('[', VK_OEM_4), (']', VK_OEM_6), ('\\', VK_OEM_5), ('/', VK_OEM_2), ('-', VK_OEM_MINUS), ('=', VK_OEM_PLUS), ('.', VK_OEM_PERIOD), (',', VK_OEM_COMMA), (';', VK_OEM_1), ('\'', VK_OEM_7), ('`', VK_OEM_3), (' ', VK_SPACE),
];

/// The keys of the settings, in the order of Peace. Names in braces are special keys.
const FIRST: [&str; 4] = ["{HOME}", "{ENTER}", "{BACKSPACE}", "{SPACE}"];
const MORE: [&str; 7] = ["{END}", "{INSERT}", "{DELETE}", "{PRINTSCREEN}", "{SCROLLLOCK}", "{CAPSLOCK}", "{NUMLOCK}"];
const ARROWS: [&str; 6] = ["{UP}", "{DOWN}", "{RIGHT}", "{LEFT}", "{PGUP}", "{PGDN}"];

fn numbered(name: &str, numbers: std::ops::RangeInclusive<u8>) -> impl Iterator<Item = String> + '_ { numbers.map(move |n| format!("{{{name}{n}}}")) }
fn pad() -> impl Iterator<Item = String> { numbered("NUMPAD", 0..=9).chain(["{NUMPADDIV}", "{NUMPADMULT}", "{NUMPADADD}", "{NUMPADSUB}"].map(String::from)) }
fn signs(text: &str) -> impl Iterator<Item = String> + '_ { text.chars().map(String::from) }

/// Keys for a hotkey of the whole program.
pub fn program_keys() -> Vec<String> {
    FIRST.into_iter().chain(MORE).map(String::from).chain(numbered("F", 1..=12)).chain(pad()).chain(signs("1234567890abcdefghijklmnopqrstuvwxyz")).collect()
}

/// Keys that move a slider.
pub fn slider_keys() -> Vec<String> {
    let named = ["{ENTER}", "{BACKSPACE}", "{SPACE}", "{HOME}", "{END}", "{INSERT}", "{PRINTSCREEN}"];
    signs("1234567890abcdefghijklmnopqrstuvwxyz-=[];',./").chain(numbered("F", 1..=12)).chain(pad()).chain(named.into_iter().chain(ARROWS).map(String::from)).collect()
}

/// How a key is called in a list.
pub fn name(key: &str) -> String {
    let inner = key.trim_matches(['{', '}']);
    match inner {
        "NUMPADDIV" => "Numpad /".into(), "NUMPADMULT" => "Numpad *".into(), "NUMPADADD" => "Numpad +".into(), "NUMPADSUB" => "Numpad -".into(),
        "PRINTSCREEN" => "Print Screen".into(), "SCROLLLOCK" => "Scroll Lock".into(), "CAPSLOCK" => "Caps Lock".into(), "NUMLOCK" => "Num Lock".into(), "PGUP" => "Page Up".into(), "PGDN" => "Page Down".into(),
        _ if inner.starts_with("NUMPAD") => inner.replace("NUMPAD", "Numpad "),
        _ if inner.len() > 3 || inner == "UP" => format!("{}{}", &inner[..1], inner[1..].to_lowercase()),
        _ => inner.into(),
    }
}

/// Puts a stored key behind modifiers.
pub fn combine(modifiers: &str, key: &str) -> String {
    if key.chars().count() == 1 || key.starts_with('{') { format!("{modifiers}{key}") } else { format!("{modifiers}{{{key}}}") }
}

pub fn parse(text: &str) -> Option<(HOT_KEY_MODIFIERS, VIRTUAL_KEY)> {
    let mut modifiers = HOT_KEY_MODIFIERS(0);
    let mut rest = text;
    // The last character is always the key, even if it is a "+".
    while let Some(m) = rest.chars().next().filter(|_| rest.chars().count() > 1) {
        modifiers |= match m { '^' => MOD_CONTROL, '!' => MOD_ALT, '+' => MOD_SHIFT, '#' => MOD_WIN, _ => break };
        rest = &rest[1..];
    }
    let name = rest.strip_prefix('{').and_then(|r| r.strip_suffix('}')).unwrap_or(rest);
    let mut one = name.chars();
    let key = match (one.next()?, one.next()) {
        (c, None) if c.is_ascii_alphanumeric() => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
        (c, None) => SIGNS.iter().find(|s| s.0 == c)?.1,
        _ => {
            let name = name.to_ascii_uppercase();
            let number = |start: &str| name.strip_prefix(start).and_then(|n| n.parse::<u16>().ok());
            match (number("F"), number("NUMPAD")) {
                (Some(n @ 1..=24), _) => VIRTUAL_KEY(VK_F1.0 + n - 1),
                (_, Some(n @ 0..=9)) => VIRTUAL_KEY(VK_NUMPAD0.0 + n),
                _ => NAMED.iter().find(|n| n.0 == name)?.1,
            }
        }
    };
    Some((modifiers, key))
}

/// The keys Windows currently reports to the window.
#[derive(Default)]
pub struct Hotkeys {
    pub wanted: Vec<(String, Action)>,
    /// Only the running program takes keys, not a window of the tests.
    pub live: bool,
    /// Taken by another program.
    pub refused: Vec<String>,
}

impl Hotkeys {
    pub fn set(&mut self, window: HWND, wanted: Vec<(String, Action)>) {
        if self.wanted == wanted { return; }
        self.release(window);
        self.wanted = wanted;
        self.take(window);
    }

    pub fn take(&mut self, window: HWND) {
        self.refused.clear();
        if !self.live { return; }
        for (i, (text, action)) in self.wanted.iter().enumerate() {
            let Some((modifiers, key)) = parse(text) else { continue };
            let again = matches!(action, Action::Preamp(_) | Action::Balance(_) | Action::Slider(..));
            // SAFETY: a window of this thread.
            let done = unsafe { RegisterHotKey(Some(window), i as i32 + 1, if again { modifiers } else { modifiers | MOD_NOREPEAT }, key.0 as u32) };
            if done.is_err() { self.refused.push(text.clone()); }
        }
    }

    pub fn release(&self, window: HWND) {
        if !self.live { return; }
        // SAFETY: a window of this thread.
        for i in 0..self.wanted.len() { unsafe { let _ = UnregisterHotKey(Some(window), i as i32 + 1); } }
    }

    pub fn action(&self, number: usize) -> Option<Action> {
        Some(self.wanted.get(number.checked_sub(1)?)?.1.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        let both = MOD_CONTROL | MOD_ALT;
        assert_eq!(parse("^!{F1}"), Some((both, VK_F1)));
        assert_eq!(parse("^!a"), Some((both, VIRTUAL_KEY(b'A' as u16))));
        assert_eq!(parse("+^!{NUMPAD5}"), Some((both | MOD_SHIFT, VK_NUMPAD5)));
        assert_eq!(parse("#["), Some((MOD_WIN, VK_OEM_4)));
        assert_eq!(parse("{volume_up}"), Some((HOT_KEY_MODIFIERS(0), VK_VOLUME_UP)));
        for bad in ["", "^!", "^!{F99}", "^!{NOTHING}", "é"] { assert_eq!(parse(bad), None, "{bad}"); }
        // Every key of the list can be used.
        for stored in program_keys().iter().chain(&slider_keys()) { assert!(parse(stored).is_some(), "{stored}"); }
        assert_eq!(["{F5}", "{NUMPAD7}", "{HOME}", "{UP}", "a", "{PGDN}"].map(name), ["F5", "Numpad 7", "Home", "Up", "a", "Page Down"]);
        for (stored, _) in KEYS { assert!(parse(&combine("^!", stored)).is_some_and(|k| k.0 == both), "{stored}"); }
    }
}

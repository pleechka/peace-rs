//! INI reading with the rules of GetPrivateProfileString, which AutoIt uses.

#[derive(Debug, Default, Clone)]
pub struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut ini = Ini::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let name = rest.split(']').next().unwrap_or("").trim();
                ini.sections.push((name.to_string(), Vec::new()));
            } else if let (Some((k, v)), Some(section)) = (line.split_once('='), ini.sections.last_mut()) {
                section.1.push((k.trim().to_string(), unquote(v.trim()).to_string()));
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        // Only the first section with a name counts, as in Windows.
        let (_, keys) = self.sections.iter().find(|(n, _)| same(n, section))?;
        keys.iter().find(|(k, _)| same(k, key)).map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let i = self.sections.iter().position(|(n, _)| same(n, section)).unwrap_or_else(|| {
            self.sections.push((section.into(), Vec::new()));
            self.sections.len() - 1
        });
        let keys = &mut self.sections[i].1;
        match keys.iter_mut().find(|(k, _)| same(k, key)) {
            Some((_, v)) => *v = value.into(),
            None => keys.push((key.into(), value.into())),
        }
    }

    /// The keys and values of a section.
    pub fn section(&self, section: &str) -> impl Iterator<Item = (&str, &str)> {
        self.sections.iter().find(|(n, _)| same(n, section)).into_iter().flat_map(|(_, keys)| keys.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    /// Puts other keys and values in place of a section.
    pub fn replace(&mut self, section: &str, lines: &[(String, String)]) {
        self.sections.retain(|(n, _)| !same(n, section));
        if !lines.is_empty() { self.sections.push((section.into(), lines.to_vec())); }
    }

    /// Every section, key and value.
    pub fn all(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.sections.iter().flat_map(|(s, keys)| keys.iter().map(move |(k, v)| (s.as_str(), k.as_str(), v.as_str())))
    }

    pub fn text(&self) -> String {
        self.sections.iter().map(|(s, keys)| format!("[{s}]\r\n{}", keys.iter().map(|(k, v)| format!("{k}={v}\r\n")).collect::<String>())).collect()
    }

    pub fn string(&self, section: &str, key: &str) -> String {
        self.get(section, key).unwrap_or("").to_string()
    }

    pub fn number(&self, section: &str, key: &str, default: f64) -> f64 {
        self.get(section, key).map_or(default, crate::num::parse)
    }
}

fn unquote(v: &str) -> &str {
    let b = v.as_bytes();
    if b.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[b.len() - 1] == b[0] {
        &v[1..v.len() - 1]
    } else {
        v
    }
}

/// UTF-16LE and UTF-8 with a BOM, otherwise the system ANSI code page.
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    ansi(bytes)
}

#[cfg(windows)]
fn ansi(bytes: &[u8]) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(cp: u32, flags: u32, src: *const u8, len: i32, dst: *mut u16, cap: i32) -> i32;
    }
    let len = bytes.len() as i32;
    // SAFETY: both buffers outlive the calls and their exact sizes are passed.
    unsafe {
        let need = MultiByteToWideChar(0, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0);
        let mut wide = vec![0u16; need.max(0) as usize];
        let got = MultiByteToWideChar(0, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), need);
        String::from_utf16_lossy(&wide[..got.max(0) as usize])
    }
}

#[cfg(not(windows))]
fn ansi(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// ANSI when everything is ASCII, otherwise UTF-16LE with a BOM, like Peace.
pub fn encode(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    wide(text)
}

/// UTF-16, which Windows itself keeps for files with settings.
pub fn wide(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_windows_rules() {
        let i = Ini::parse("a=1\r\n[S]\r\n; c\r\nKey = \" x \"\r\nkey=2\r\n[s]\r\nother=3\r\n");
        assert_eq!(i.get("s", "KEY"), Some(" x "));
        assert_eq!(i.get("S", "other"), None);
        assert_eq!(i.number("S", "nope", 7.0), 7.0);
        let mut i = i;
        i.set("s", "KEY", "5");
        i.set("New", "a", "b");
        assert_eq!((i.get("S", "key"), i.get("new", "A")), (Some("5"), Some("b")));
        let again = Ini::parse(&i.text());
        assert!(again.all().eq(i.all()));
    }
    #[test]
    fn unicode_round_trip() {
        assert_eq!(decode(&encode("Динамик")), "Динамик");
    }
}

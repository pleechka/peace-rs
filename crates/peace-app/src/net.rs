//! Downloads over HTTPS, always on a thread of their own.
use std::fmt::Write;
use windows::{
    core::{w, Error, Result, HSTRING, PCWSTR},
    Win32::{Foundation::{E_ABORT, E_FAIL, E_INVALIDARG}, Networking::WinHttp::*, Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE}},
};

/// Nothing this program downloads is larger.
const LARGEST: usize = 64 << 20;

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Handle> { if h.is_null() { Err(Error::from_thread()) } else { Ok(Handle(h)) } }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened in `fetch`.
        unsafe { let _ = WinHttpCloseHandle(self.0); }
    }
}

/// Reads an address. `progress` hears how much is there and how much there will be, and ends the download with `false`.
pub fn fetch(address: &str, progress: impl Fn(usize, usize) -> bool) -> Result<Vec<u8>> {
    let (host, path) = address.strip_prefix("https://").and_then(|a| a.split_once('/')).ok_or(Error::from(E_INVALIDARG))?;
    // SAFETY: the handles close after everything that uses them; all buffers outlive the calls.
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("peace-rs"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let number = |what: u32| {
            let (mut n, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(request.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut n as *mut _ as _), &mut size, std::ptr::null_mut()).is_ok().then_some(n)
        };
        if number(WINHTTP_QUERY_STATUS_CODE) != Some(200) { return Err(E_FAIL.into()); }
        let whole = number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as usize;
        let (mut data, mut part) = (Vec::new(), vec![0u8; 64 << 10]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut read)?;
            if read == 0 { break; }
            data.extend_from_slice(&part[..read as usize]);
            if data.len() > LARGEST || !progress(data.len(), whole) { return Err(E_ABORT.into()); }
        }
        if whole != 0 && data.len() != whole { return Err(E_FAIL.into()); }
        Ok(data)
    }
}

/// The SHA-256 of data as GitHub writes it.
pub fn sha256(data: &[u8]) -> String {
    let mut hash = [0u8; 32];
    // SAFETY: a constant handle and buffers of this function.
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) };
    hash.iter().fold(String::new(), |mut s, b| { let _ = write!(s, "{b:02x}"); s })
}

/// The text after a key. Quotes inside of texts have a backslash in front, so only a real key is found.
pub fn text_of(json: &str, key: &str) -> Option<String> {
    let rest = json.split_once(&format!("\"{key}\":"))?.1.trim_start().strip_prefix('"')?;
    let (mut out, mut chars) = (String::new(), rest.chars());
    // Characters outside of the basic plane come as two halves.
    let mut half = None;
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'), 'r' => out.push('\r'), 't' => out.push('\t'), 'b' | 'f' => {}
                'u' => {
                    let n = u16::from_str_radix(&(0..4).map_while(|_| chars.next()).collect::<String>(), 16).ok()?;
                    let units = match half.take() { Some(first) => vec![first, n], None => vec![n] };
                    if units.len() == 1 && (0xD800..0xDC00).contains(&n) { half = Some(n); } else { out.push_str(&String::from_utf16_lossy(&units)); }
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
}

/// Whether version `a` is newer than `b`; missing parts count as 0.
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u32> {
        let mut all: Vec<u32> = v.trim().trim_start_matches(['v', 'V']).split(['.', '-']).map_while(|p| p.parse().ok()).collect();
        while all.last() == Some(&0) { all.pop(); }
        all
    };
    parts(a) > parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_numbers() {
        for (a, b) in [("v0.10.0", "0.9.3"), ("1.0", "0.9.9.9"), ("0.2.1", "0.2"), ("v2", "1.99")] {
            assert!(newer(a, b) && !newer(b, a), "{a} {b}");
        }
        for (a, b) in [("0.2.0", "v0.2"), ("", "0"), ("words", "0.0")] { assert!(!newer(a, b) && !newer(b, a), "{a} {b}"); }
    }

    #[test]
    fn answers_of_github() {
        let json = r#"{"author":{"login":"x"},"tag_name":"v0.3.0","body": "Say \"tag_name\": no\r\n- \u041f\u0440\u0438\u0432\u0435\u0442 \ud83c\udfb5","assets":[{"digest":null,"name":"a\\b"}]}"#;
        assert_eq!(text_of(json, "tag_name").as_deref(), Some("v0.3.0"));
        assert_eq!(text_of(json, "body").as_deref(), Some("Say \"tag_name\": no\r\n- Привет 🎵"));
        assert_eq!(text_of(json, "name").as_deref(), Some("a\\b"));
        assert_eq!((text_of(json, "digest"), text_of(json, "nothing"), text_of("{\"a\":\"cut", "a")), (None, None, None));
    }

    #[test]
    fn known_hash() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Needs the internet: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn github_answers() {
        let steps = std::cell::Cell::new(0);
        let json = String::from_utf8(fetch("https://api.github.com/repos/pleechka/peace-rs", |_, _| { steps.set(steps.get() + 1); true }).unwrap()).unwrap();
        assert_eq!((text_of(&json, "full_name").as_deref(), steps.get() > 0), (Some("pleechka/peace-rs"), true));
        assert!(fetch("https://api.github.com/repos/pleechka/there-is-no-such-thing", |_, _| true).is_err());
        assert!(fetch("https://api.github.com/repos/pleechka/peace-rs", |_, _| false).is_err());
    }

    #[test]
    fn only_https() {
        assert!(fetch("http://localhost/x", |_, _| true).is_err() && fetch("https://localhost", |_, _| true).is_err());
    }
}

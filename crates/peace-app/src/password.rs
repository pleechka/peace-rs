//! The password that Peace can ask for at the start, kept in its settings the way AutoIt encrypts it.
//! It only keeps others from opening the window by accident: the key is the same for everybody.
use windows::Win32::Security::Cryptography::*;

const KEY: &[u8] = b"{FD184BB6-8C6F-4AAB-BFED-4BA30D2F3081}";

/// Calls `f` with the key AutoIt derives from its text.
fn with_key(f: impl FnOnce(usize) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let (mut provider, mut hash, mut key) = (0, 0, 0);
    // SAFETY: every handle that was made is released, and nothing uses it afterwards.
    unsafe {
        CryptAcquireContextW(&mut provider, None, None, PROV_RSA_AES, CRYPT_VERIFYCONTEXT).ok()?;
        let made = CryptCreateHash(provider, CALG_MD5, 0, 0, &mut hash).is_ok()
            && CryptHashData(hash, KEY, 0).is_ok()
            && CryptDeriveKey(provider, CALG_AES_256, hash, CRYPT_EXPORTABLE.0, &mut key).is_ok();
        let result = if made { f(key) } else { None };
        if key != 0 { let _ = CryptDestroyKey(key); }
        if hash != 0 { let _ = CryptDestroyHash(hash); }
        let _ = CryptReleaseContext(provider, 0);
        result
    }
}

/// An empty password stays empty.
pub fn encrypt(password: &str) -> String {
    if password.is_empty() { return String::new(); }
    let data = with_key(|key| {
        let mut length = password.len() as u32;
        // One block more than the text needs at most.
        let mut data = vec![0u8; password.len() + 16];
        data[..password.len()].copy_from_slice(password.as_bytes());
        // SAFETY: the buffer has space for the last block.
        unsafe { CryptEncrypt(key, 0, true, 0, Some(&mut data), &mut length).ok()?; }
        data.truncate(length as usize);
        Some(data)
    });
    data.map(|d| d.iter().fold("0x".to_string(), |s, b| s + &format!("{b:02X}"))).unwrap_or_default()
}

/// Nothing for text that is no password.
pub fn decrypt(stored: &str) -> String {
    let Some(hex) = stored.trim().strip_prefix("0x").filter(|h| h.is_ascii()) else { return String::new() };
    let Some(mut data) = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect::<Option<Vec<u8>>>() else { return String::new() };
    let mut length = data.len() as u32;
    let plain = with_key(|key| {
        // SAFETY: the buffer is as long as `length` says.
        unsafe { CryptDecrypt(key, 0, true, 0, data.as_mut_ptr(), &mut length).ok()?; }
        data.truncate(length as usize);
        Some(data)
    });
    plain.and_then(|p| String::from_utf8(p).ok()).unwrap_or_default()
}

#[test]
fn there_and_back() {
    for text in ["a", "exactly 16 bytes", "пароль и ещё немного текста"] {
        let stored = encrypt(text);
        assert!(stored.starts_with("0x") && stored.len() % 32 == 2 && !stored.contains(text), "{stored}");
        assert_eq!(decrypt(&stored), text);
    }
    assert_eq!((encrypt(""), decrypt(""), decrypt("0xZZ"), decrypt("0x1234")), Default::default());
}

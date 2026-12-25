//! AutoIt-compatible number parsing and printing.

/// `Number("...")`: longest numeric prefix, 0 when there is none.
pub fn parse(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let digits_from = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - digits_from;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac_from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        digits += i - frac_from;
    }
    if digits == 0 {
        return 0.0;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    s[..i].parse().unwrap_or(0.0)
}

/// How AutoIt turns a number into text: C's `%.15g`.
pub fn text(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let sci = format!("{:.14e}", v);
    let (mantissa, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let trim = |s: &str| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-5..15).contains(&exp) && exp != -5 {
        trim(&format!("{:.*}", (14 - exp).max(0) as usize, v))
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{}{:03}", trim(mantissa), sign, exp.abs())
    }
}

/// `StringMax`: fixed decimals, capped at 1.
pub fn capped(v: f64, decimals: usize) -> String {
    format!("{:.*}", decimals, v.min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prints_like_autoit() {
        for (v, s) in [(10.0, "10"), (9.5, "9.5"), (-0.5, "-0.5"), (0.1 + 0.2, "0.3"), (0.0, "0"), (22050.0, "22050"), (0.0001, "0.0001")] {
            assert_eq!(text(v), s);
        }
    }
    #[test]
    fn parses_prefixes() {
        for (s, v) in [("10", 10.0), (" 9.5 dB", 9.5), ("-3", -3.0), ("abc", 0.0), ("", 0.0), (".5", 0.5), ("1e2x", 100.0), ("-", 0.0)] {
            assert_eq!(parse(s), v, "{s}");
        }
    }
}

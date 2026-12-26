//! Reads the zip files themes come in. Only what those need: stored and deflated files.
use peace_core::sevenz::crc;

pub struct Entry<'a> { pub name: String, method: u16, size: usize, crc: u32, data: &'a [u8] }

fn u16_at(b: &[u8], i: usize) -> Option<usize> { Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize) }
fn u32_at(b: &[u8], i: usize) -> Option<usize> { Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize) }

/// The files of an archive. A damaged one ends early.
pub fn entries(b: &[u8]) -> Vec<Entry<'_>> {
    let mut all = Vec::new();
    // The list of files is at the end, behind it at most a comment.
    let Some(end) = (0..b.len().saturating_sub(21)).rev().take(66_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")) else { return all };
    let mut next = || -> Option<Vec<Entry<'_>>> {
        let (count, mut at) = (u16_at(b, end + 10)?, u32_at(b, end + 16)?);
        for _ in 0..count {
            let name = b.get(at + 46..at + 46 + u16_at(b, at + 28)?)?;
            let head = u32_at(b, at + 42)?;
            let from = head + 30 + u16_at(b, head + 26)? + u16_at(b, head + 28)?;
            let data = b.get(from..from + u32_at(b, at + 20)?)?;
            all.push(Entry { name: String::from_utf8_lossy(name).replace('\\', "/"), method: u16_at(b, at + 10)? as u16, size: u32_at(b, at + 24)?, crc: u32_at(b, at + 16)? as u32, data });
            at += 46 + name.len() + u16_at(b, at + 30)? + u16_at(b, at + 32)?;
        }
        None
    };
    next();
    all
}

impl Entry<'_> {
    /// The content, unless it is damaged.
    pub fn read(&self) -> Option<Vec<u8>> {
        let out = match self.method { 0 => self.data.to_vec(), 8 => inflate(self.data, self.size)?, _ => return None };
        (out.len() == self.size && crc(&out) == self.crc).then_some(out)
    }
}

struct Bits<'a> { data: &'a [u8], at: usize, bits: u32, count: u32 }

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<usize> {
        while self.count < n {
            self.bits |= (*self.data.get(self.at)? as u32) << self.count;
            self.at += 1;
            self.count += 8;
        }
        let v = self.bits & ((1u32 << n) - 1);
        self.bits >>= n;
        self.count -= n;
        Some(v as usize)
    }
}

/// A Huffman code: how many codes each length has, and the symbols in order.
/// `short` answers at once for the codes that fit into `SHORT` bits: symbol and length, or 0.
struct Code { counts: [usize; 16], symbols: Vec<usize>, short: Vec<u16> }

const SHORT: u32 = 9;

impl Code {
    fn new(lengths: &[usize]) -> Self {
        let mut counts = [0; 16];
        for l in lengths { counts[*l] += 1; }
        counts[0] = 0;
        let mut symbols: Vec<usize> = (0..lengths.len()).filter(|s| lengths[*s] > 0).collect();
        symbols.sort_by_key(|s| lengths[*s]);
        let mut short = vec![0; 1 << SHORT];
        let (mut code, mut n) = (0usize, 0);
        for (length, count) in counts.iter().enumerate().take(SHORT as usize + 1).skip(1) {
            for s in symbols.iter().skip(n).take(*count) {
                // Codes come with their highest bit first, everything else with the lowest.
                let first = (code as u32).reverse_bits() as usize >> (32 - length);
                for i in (first..1 << SHORT).step_by(1 << length) { short[i] = (*s << 4 | length) as u16; }
                code += 1;
            }
            n += count;
            code <<= 1;
        }
        Code { counts, symbols, short }
    }
    fn next(&self, b: &mut Bits) -> Option<usize> {
        while b.count < SHORT {
            let Some(more) = b.data.get(b.at) else { break };
            b.bits |= (*more as u32) << b.count;
            b.at += 1;
            b.count += 8;
        }
        let s = self.short[b.bits as usize & ((1 << SHORT) - 1)];
        let length = s as u32 & 15;
        if length > 0 && length <= b.count {
            b.bits >>= length;
            b.count -= length;
            return Some(s as usize >> 4);
        }
        let (mut code, mut first, mut index) = (0usize, 0usize, 0usize);
        for n in &self.counts[1..] {
            code |= b.take(1)?;
            if code < first + n { return self.symbols.get(index + code - first).copied(); }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

/// Unpacks `size` bytes at most.
pub fn inflate(data: &[u8], size: usize) -> Option<Vec<u8>> {
    const LENGTHS: [usize; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    // A damaged file may claim any size.
    if size > 64 << 20 { return None; }
    let (mut b, mut out) = (Bits { data, at: 0, bits: 0, count: 0 }, Vec::with_capacity(size));
    loop {
        let last = b.take(1)? == 1;
        let (literals, distances) = match b.take(2)? {
            0 => {
                // The next bytes may have been read already.
                b.at -= b.count as usize / 8;
                (b.bits, b.count) = (0, 0);
                let n = u16_at(data, b.at)?;
                out.extend_from_slice(data.get(b.at + 4..b.at + 4 + n)?);
                b.at += 4 + n;
                if last { return Some(out); }
                continue;
            }
            1 => {
                let l: Vec<usize> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                (Code::new(&l), Code::new(&[5; 30]))
            }
            2 => {
                let (n, d, c) = (b.take(5)? + 257, b.take(5)? + 1, b.take(4)? + 4);
                let mut lengths = [0; 19];
                for i in &ORDER[..c] { lengths[*i] = b.take(3)?; }
                let code = Code::new(&lengths);
                let mut all: Vec<usize> = Vec::with_capacity(n + d);
                while all.len() < n + d {
                    let (value, times) = match code.next(&mut b)? {
                        16 => (*all.last()?, 3 + b.take(2)?),
                        17 => (0, 3 + b.take(3)?),
                        18 => (0, 11 + b.take(7)?),
                        v => (v, 1),
                    };
                    all.resize(all.len() + times, value);
                }
                (Code::new(all.get(..n)?), Code::new(all.get(n..n + d)?))
            }
            _ => return None,
        };
        loop {
            let s = literals.next(&mut b)?;
            if s < 256 { out.push(s as u8); }
            else if s == 256 { break; }
            else {
                let i = s - 257;
                let length = LENGTHS.get(i)? + if (8..28).contains(&i) { b.take(i as u32 / 4 - 1)? } else { 0 };
                let d = distances.next(&mut b)?;
                let distance = if d < 4 { d + 1 } else { let more = d as u32 / 2 - 1; ((2 + (d & 1)) << more) + 1 + b.take(more)? };
                let from = out.len().checked_sub(distance)?;
                for k in 0..length { out.push(out[from + k]); }
            }
            if out.len() > size { return None; }
        }
        if last { return Some(out); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_can_be_read() {
        for (i, name) in crate::skin::THEMES.iter().enumerate() {
            let data = crate::skin::packed(i).unwrap();
            let files = entries(&data);
            assert!(files.len() > 2, "{name}");
            for f in &files { assert!(f.name.ends_with('/') || f.read().is_some(), "{name}: {}", f.name); }
            assert!(files.iter().any(|f| f.name.eq_ignore_ascii_case("readme.txt")), "{name}");
        }
    }

    #[test]
    fn damaged_archives_do_no_harm() {
        let good = crate::skin::packed(0).unwrap();
        for n in [0, 10, 30, good.len() / 2, good.len() - 5] { for f in entries(&good[..n]) { f.read(); } }
        let mut bad = good.to_vec();
        for i in (0..bad.len()).step_by(97) { bad[i] ^= 0x5A; }
        assert!(entries(&bad).iter().filter(|f| !f.name.ends_with('/')).all(|f| f.read().is_none() || f.size < 200));
        // Stored, fixed and dynamic codes, made by another program.
        assert_eq!(inflate(&[1, 3, 0, 252, 255, b'a', b'b', b'c'], 3).unwrap(), b"abc");
        assert_eq!(inflate(&[0x4B, 0x4C, 0x4A, 0x4E, 0x04, 0x23, 0x00], 9).unwrap(), b"abcabcabc");
    }
}

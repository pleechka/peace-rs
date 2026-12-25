//! Reads the 7z archives with the equalizations of headphones: files packed with LZMA or LZMA2.

/// A stream of packed data and what it turns into.
struct Folder { method: Vec<u8>, properties: Vec<u8>, size: usize, crc: Option<u32>, from: usize, packed: usize, files: Vec<usize> }

pub struct Archive<'a> { data: &'a [u8], folders: Vec<Folder>, names: Vec<String> }

impl<'a> Archive<'a> {
    pub fn open(data: &'a [u8]) -> Option<Archive<'a>> {
        if !data.starts_with(b"7z\xBC\xAF\x27\x1C") { return None; }
        let number = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?) as usize);
        let from = number(12)?.checked_add(32)?;
        let mut header = data.get(from..from.checked_add(number(20)?)?)?.to_vec();
        // The list of files can be packed itself, even twice.
        for _ in 0..4 {
            let mut r = Reader(&header);
            match r.byte()? {
                0x17 => { let new = unpack(data, r.streams()?.first()?)?; header = new; }
                0x01 => {
                    let mut kind = r.byte()?;
                    if kind == 0x02 {
                        while r.number()? != 0 { let n = r.number()?; r.take(n)?; }
                        kind = r.byte()?;
                    }
                    let folders = if kind == 0x04 { let f = r.streams()?; kind = r.byte()?; f } else { Vec::new() };
                    let names = if kind == 0x05 { r.names()? } else { Vec::new() };
                    return Some(Archive { data, folders, names });
                }
                _ => return None,
            }
        }
        None
    }

    pub fn names(&self) -> &[String] { &self.names }

    /// The content of a file, unless it is damaged.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let mut wanted = self.names.iter().position(|n| n.eq_ignore_ascii_case(name))?;
        for f in &self.folders {
            if wanted >= f.files.len() { wanted -= f.files.len(); continue; }
            let from = f.files[..wanted].iter().sum();
            let all = unpack(self.data, f)?;
            return if f.files.len() == 1 { Some(all) } else { all.get(from..from + f.files[wanted]).map(<[u8]>::to_vec) };
        }
        None
    }
}

fn unpack(data: &[u8], f: &Folder) -> Option<Vec<u8>> {
    /// Nothing this program reads is larger.
    const LARGEST: usize = 256 << 20;
    let packed = data.get(f.from..f.from.checked_add(f.packed)?)?;
    if f.size > LARGEST { return None; }
    let mut out = Vec::with_capacity(f.size);
    match f.method.as_slice() {
        [0] => out.extend_from_slice(packed),
        [0x21] => lzma2(packed, &mut out, f.size)?,
        [3, 1, 1] => {
            let mut l = Lzma::new(*f.properties.first()?)?;
            l.run(&mut Range::new(packed)?, &mut out, 0, f.size)?;
        }
        _ => return None,
    }
    (out.len() == f.size && f.crc.is_none_or(|c| c == crc(&out))).then_some(out)
}

pub fn crc(data: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ c >> 1 } else { c >> 1 }));
    !data.iter().fold(!0u32, |c, b| table[((c ^ *b as u32) & 0xFF) as usize] ^ c >> 8)
}

// ---------------------------------------------------------------- the list of files

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn byte(&mut self) -> Option<u8> { self.take(1).map(|b| b[0]) }
    /// The ones at the top of the first byte tell how many bytes follow.
    fn number(&mut self) -> Option<usize> {
        let first = self.byte()?;
        let more = first.leading_ones() as usize;
        let low = self.take(more)?.iter().rev().fold(0u64, |v, b| v << 8 | *b as u64);
        let high = if more < 7 { (first & (0x7F >> more)) as u64 } else { 0 };
        usize::try_from(low | high << (8 * more).min(63)).ok()
    }
    /// How many of something there are: each takes at least a bit.
    fn count(&mut self) -> Option<usize> { self.number().filter(|n| *n <= 1 << 16) }
    fn numbers(&mut self, n: usize) -> Option<Vec<usize>> { (0..n).map(|_| self.number()).collect() }
    fn checksums(&mut self, n: usize) -> Option<Vec<Option<u32>>> {
        let known: Vec<bool> = if self.byte()? != 0 { vec![true; n] } else { let bits = self.take(n.div_ceil(8))?; (0..n).map(|i| bits[i / 8] & 0x80 >> (i % 8) != 0).collect() };
        known.into_iter().map(|k| if k { self.take(4).map(|b| Some(u32::from_le_bytes(b.try_into().unwrap_or_default()))) } else { Some(None) }).collect()
    }

    fn streams(&mut self) -> Option<Vec<Folder>> {
        let (mut from, mut packed, mut folders) = (32, Vec::new(), Vec::<Folder>::new());
        loop {
            match self.byte()? {
                0x00 => break,
                0x06 => {
                    from = self.number()?.checked_add(32)?;
                    let n = self.count()?;
                    loop {
                        match self.byte()? { 0x00 => break, 0x09 => packed = self.numbers(n)?, 0x0A => { self.checksums(n)?; } _ => return None }
                    }
                }
                0x07 => loop {
                    match self.byte()? {
                        0x00 => break,
                        0x0B => {
                            let n = self.count()?;
                            if self.byte()? != 0 { return None; }
                            for _ in 0..n {
                                // One plain packing method; filters for programs are not needed.
                                if self.number()? != 1 { return None; }
                                let flags = self.byte()?;
                                if flags & 0x10 != 0 { return None; }
                                let method = self.take((flags & 15) as usize)?.to_vec();
                                let properties = if flags & 0x20 != 0 { let n = self.number()?; self.take(n)?.to_vec() } else { Vec::new() };
                                folders.push(Folder { method, properties, size: 0, crc: None, from: 0, packed: 0, files: Vec::new() });
                            }
                        }
                        0x0C => for f in &mut folders { f.size = self.number()?; f.files = vec![f.size]; },
                        0x0A => {
                            let all = self.checksums(folders.len())?;
                            for (f, c) in folders.iter_mut().zip(all) { f.crc = c; }
                        }
                        _ => return None,
                    }
                },
                0x08 => loop {
                    match self.byte()? {
                        0x00 => break,
                        0x0D => for f in &mut folders { f.files = vec![0; self.count()?]; if f.files.len() == 1 { f.files[0] = f.size; } },
                        // All sizes but the last one of each stream.
                        0x09 => for f in &mut folders {
                            let Some(last) = f.files.len().checked_sub(1) else { continue };
                            let sizes = self.numbers(last)?;
                            let rest = f.size.checked_sub(sizes.iter().try_fold(0usize, |a, b| a.checked_add(*b))?)?;
                            f.files = sizes.into_iter().chain([rest]).collect();
                        },
                        0x0A => {
                            let missing = folders.iter().map(|f| if f.files.len() == 1 && f.crc.is_some() { 0 } else { f.files.len() }).sum();
                            let mut found = self.checksums(missing)?.into_iter();
                            for f in &mut folders {
                                if f.files.len() == 1 && f.crc.is_some() { continue; }
                                let own: Vec<_> = found.by_ref().take(f.files.len()).collect();
                                if let [one] = own[..] { f.crc = one; }
                            }
                        }
                        _ => return None,
                    }
                },
                _ => return None,
            }
        }
        if packed.len() != folders.len() { return None; }
        for (f, size) in folders.iter_mut().zip(packed) {
            (f.from, f.packed) = (from, size);
            from = from.checked_add(size)?;
        }
        Some(folders)
    }

    /// Names of the files that are not empty.
    fn names(&mut self) -> Option<Vec<String>> {
        let n = self.count()?;
        let (mut names, mut empty) = (Vec::new(), vec![false; n]);
        loop {
            let kind = self.number()?;
            if kind == 0 { break; }
            let size = self.number()?;
            let data = self.take(size)?;
            match kind {
                0x0E => for (i, e) in empty.iter_mut().enumerate() { *e = data.get(i / 8)? & 0x80 >> (i % 8) != 0; },
                0x11 => {
                    let units: Vec<u16> = data.get(1..)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                    names = units.split(|u| *u == 0).take(n).map(String::from_utf16_lossy).collect();
                }
                _ => {}
            }
        }
        Some(names.into_iter().zip(empty).filter(|(_, e)| !e).map(|(n, _)| n).collect())
    }
}

// ---------------------------------------------------------------- unpacking

fn lzma2(data: &[u8], out: &mut Vec<u8>, size: usize) -> Option<()> {
    let mut r = Reader(data);
    let mut l: Option<Lzma> = None;
    // Nothing before this place is used any more.
    let mut start = 0;
    let two = |r: &mut Reader| r.take(2).map(|b| (b[0] as usize) << 8 | b[1] as usize);
    while out.len() < size {
        let control = r.byte()?;
        match control {
            0 => break,
            1 | 2 => {
                if control == 1 { start = out.len(); }
                let n = two(&mut r)? + 1;
                out.extend_from_slice(r.take(n)?);
            }
            0x80.. => {
                let n = ((control as usize & 0x1F) << 16) + two(&mut r)? + 1;
                let packed = two(&mut r)? + 1;
                let reset = control >> 5 & 3;
                if reset == 3 { start = out.len(); }
                if reset >= 2 { l = Some(Lzma::new(r.byte()?)?); } else if reset == 1 { l.as_mut()?.reset(); }
                let end = out.len() + n;
                if end > size { return None; }
                l.as_mut()?.run(&mut Range::new(r.take(packed)?)?, out, start, end)?;
            }
            _ => return None,
        }
    }
    Some(())
}

const HALF: u16 = 1024;

struct Range<'a> { data: &'a [u8], at: usize, range: u32, code: u32 }

impl<'a> Range<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let code = u32::from_be_bytes(data.get(1..5)?.try_into().ok()?);
        Some(Range { data, at: 5, range: !0, code })
    }
    #[inline(always)]
    fn fill(&mut self) -> Option<()> {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = self.code << 8 | *self.data.get(self.at)? as u32;
            self.at += 1;
        }
        Some(())
    }
    /// A bit whose chance to be 0 is known, and learned from.
    #[inline(always)]
    fn bit(&mut self, p: &mut u16) -> Option<usize> {
        self.fill()?;
        let bound = (self.range >> 11) * *p as u32;
        Some(if self.code < bound {
            self.range = bound;
            *p += (2048 - *p) >> 5;
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *p -= *p >> 5;
            1
        })
    }
    /// Bits without any knowledge about them.
    fn plain(&mut self, n: u32) -> Option<usize> {
        let mut v = 0;
        for _ in 0..n {
            self.fill()?;
            self.range >>= 1;
            let one = self.code >= self.range;
            if one { self.code -= self.range; }
            v = v << 1 | one as usize;
        }
        Some(v)
    }
    fn tree(&mut self, p: &mut [u16], bits: u32) -> Option<usize> {
        let mut m = 1;
        for _ in 0..bits { m = m << 1 | self.bit(&mut p[m])?; }
        Some(m - (1 << bits))
    }
    /// The lowest bit first.
    fn tree_back(&mut self, p: &mut [u16], bits: u32) -> Option<usize> {
        let (mut m, mut v) = (1, 0);
        for i in 0..bits {
            let b = self.bit(&mut p[m])?;
            m = m << 1 | b;
            v |= b << i;
        }
        Some(v)
    }
}

struct Length { choice: [u16; 2], low: [[u16; 8]; 16], middle: [[u16; 8]; 16], high: [u16; 256] }

impl Length {
    fn new() -> Self { Length { choice: [HALF; 2], low: [[HALF; 8]; 16], middle: [[HALF; 8]; 16], high: [HALF; 256] } }
    fn read(&mut self, r: &mut Range, place: usize) -> Option<usize> {
        if r.bit(&mut self.choice[0])? == 0 { return Some(2 + r.tree(&mut self.low[place], 3)?); }
        if r.bit(&mut self.choice[1])? == 0 { return Some(10 + r.tree(&mut self.middle[place], 3)?); }
        Some(18 + r.tree(&mut self.high, 8)?)
    }
}

struct Lzma {
    lc: u32, lp: u32, pb: u32,
    /// What came last, as in the LZMA specification.
    state: usize,
    distances: [usize; 4],
    literals: Vec<u16>,
    is_match: [[u16; 16]; 12], is_rep: [u16; 12], rep0: [u16; 12], rep0_long: [[u16; 16]; 12], rep1: [u16; 12], rep2: [u16; 12],
    slots: [[u16; 64]; 4], special: [u16; 128], align: [u16; 16],
    length: Length, rep_length: Length,
}

impl Lzma {
    fn new(properties: u8) -> Option<Lzma> {
        if properties >= 9 * 5 * 5 { return None; }
        let (lc, rest) = (properties as u32 % 9, properties as u32 / 9);
        let mut l = Lzma {
            lc, lp: rest % 5, pb: rest / 5, state: 0, distances: [0; 4], literals: Vec::new(), is_match: [[HALF; 16]; 12], is_rep: [HALF; 12], rep0: [HALF; 12], rep0_long: [[HALF; 16]; 12],
            rep1: [HALF; 12], rep2: [HALF; 12], slots: [[HALF; 64]; 4], special: [HALF; 128], align: [HALF; 16], length: Length::new(), rep_length: Length::new(),
        };
        l.literals = vec![HALF; 0x300 << (l.lc + l.lp)];
        Some(l)
    }
    fn reset(&mut self) {
        if let Some(new) = Lzma::new(((self.pb * 5 + self.lp) * 9 + self.lc) as u8) { *self = new; }
    }

    fn run(&mut self, r: &mut Range, out: &mut Vec<u8>, start: usize, end: usize) -> Option<()> {
        while out.len() < end {
            let at = out.len() - start;
            let place = at & ((1 << self.pb) - 1);
            let state = self.state;
            if r.bit(&mut self.is_match[state][place])? == 0 {
                let before = if at > 0 { out[out.len() - 1] as usize } else { 0 };
                let i = 0x300 * (((at & ((1 << self.lp) - 1)) << self.lc) + (before >> (8 - self.lc)));
                let p = &mut self.literals[i..i + 0x300];
                let mut m = 1;
                if state >= 7 {
                    // After a match the byte that would have followed says something about this one.
                    let mut like = out[(at.checked_sub(self.distances[0] + 1)?) + start] as usize;
                    while m < 0x100 {
                        let expected = like >> 7 & 1;
                        like <<= 1;
                        let b = r.bit(&mut p[((1 + expected) << 8) + m])?;
                        m = m << 1 | b;
                        if b != expected { break; }
                    }
                }
                while m < 0x100 { m = m << 1 | r.bit(&mut p[m])?; }
                out.push(m as u8);
                self.state = match state { 0..4 => 0, 4..10 => state - 3, _ => state - 6 };
                continue;
            }
            let after = |a: usize, b: usize| if state < 7 { a } else { b };
            let length = if r.bit(&mut self.is_rep[state])? == 0 {
                let length = self.length.read(r, place)?;
                self.distances.copy_within(0..3, 1);
                self.distances[0] = self.distance(r, length)?;
                self.state = after(7, 10);
                length
            } else {
                if r.bit(&mut self.rep0[state])? == 0 {
                    if r.bit(&mut self.rep0_long[state][place])? == 0 {
                        self.state = after(9, 11);
                        out.push(out[at.checked_sub(self.distances[0] + 1)? + start]);
                        continue;
                    }
                } else {
                    let i = if r.bit(&mut self.rep1[state])? == 0 { 1 } else { 2 + r.bit(&mut self.rep2[state])? };
                    self.distances[..=i].rotate_right(1);
                }
                self.state = after(8, 11);
                self.rep_length.read(r, place)?
            };
            let from = at.checked_sub(self.distances[0].checked_add(1)?)? + start;
            if out.len() + length > end { return None; }
            // Source and target may overlap.
            for i in from..from + length { out.push(out[i]); }
        }
        Some(())
    }

    fn distance(&mut self, r: &mut Range, length: usize) -> Option<usize> {
        let slot = r.tree(&mut self.slots[(length - 2).min(3)], 6)?;
        if slot < 4 { return Some(slot); }
        let bits = (slot as u32 >> 1) - 1;
        let base = (2 | slot & 1) << bits;
        Some(base + if slot < 14 { r.tree_back(&mut self.special[base - slot..], bits)? } else { (r.plain(bits - 4)? << 4) + r.tree_back(&mut self.align, 4)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &[u8] = include_bytes!("../../peace-app/assets/autoeq/AutoEQCompressed5.7z");

    #[test]
    fn the_archive_that_comes_with_peace() {
        let a = Archive::open(DATA).unwrap();
        assert_eq!(a.names(), ["AutoEQCompressedHarman5.txt", "AutoEQCompressedIEF5.txt", "AutoEQCompressedIEFBass5.txt", "OPRAEQCompressed5.txt"]);
        // Reading checks the checksums as well.
        for (name, size) in a.names().iter().zip([7509288, 5226546, 5155376, 2076293]) { assert_eq!(a.read(name).map(|d| d.len()), Some(size), "{name}"); }
        assert!(a.read("other.txt").is_none());
    }

    #[test]
    fn damaged_archives_are_refused() {
        assert!(Archive::open(b"").is_none() && Archive::open(b"7z\xBC\xAF\x27\x1C").is_none() && Archive::open(&DATA[..DATA.len() - 1]).is_none());
        // Damage in the smallest file: it does not read, whatever the place.
        let last = 32 + 1292368 + 898060 + 887104;
        for i in 0..6 {
            let mut bad = DATA.to_vec();
            bad[last + i * 80_000 + 3] ^= 0x41;
            assert!(Archive::open(&bad).unwrap().read("OPRAEQCompressed5.txt").is_none(), "{i}");
        }
        for i in (DATA.len() - 269..DATA.len()).step_by(3) {
            let mut bad = DATA.to_vec();
            bad[i] ^= 0x55;
            // Anything but a crash.
            if let Some(a) = Archive::open(&bad) { let _ = a.names().len(); }
        }
    }
}

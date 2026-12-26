//! Peace's pictures as bitmaps. GDI+ is only started for those of themes.
use crate::skin::{self, Look};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::Win32::{
    Graphics::{Gdi::*, GdiPlus::*},
    UI::{Shell::SHCreateMemStream, WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR}},
};

macro_rules! images { ($($name:literal)*) => { &[$(($name, include_bytes!(concat!("../assets/images/", $name, ".png")) as &[u8])),*] }; }
static IMAGES: &[(&str, &[u8])] = images![
    "speakeron" "speakeroff" "preampshow" "preamphide" "arrowup" "arrowdown" "arrowleft" "arrowright" "plus" "minus" "largelist" "shortlist"
    "minimize" "maximize" "totray" "exit" "speakertoggle" "speakerchange" "speakeradd" "speakerremove" "speakercopy" "speakerpaste"
    "GraphicEQon" "GraphicEQoff" "importfile" "AutoEQ" "graphshow" "nopeak" "peak" "mainspeaker" "mainspeakermuted" "robotoff" "roboton" "robotworking" "arrowrightlarge" "midioff" "midion" "midionconnect" "headphones" "changed" "play" "stop" "resetcontour"
    "PK" "LPQ" "HPQ" "BP" "LS" "HS" "NO" "AP" "LSC" "HSC" "BWLP" "BWHP" "LRLP" "LRHP" "LSCQ" "HSCQ" "LSQ" "HSQ" "filteroff"
    "search" "searchup" "searchdown" "balance" "on1" "on2" "on3" "on4" "on5" "on6" "off1" "off2" "off3" "off4" "off5" "off6"
];

macro_rules! icons { ($($name:literal)*) => { &[$(($name, include_bytes!(concat!("../assets/icons/icon", $name, ".ico")) as &[u8])),*] }; }
static ICONS: &[(&str, &[u8])] = icons![
    "red" "redmute" "yellow" "yellowmute" "green" "greenmute" "cyan" "cyanmute"
    "purple" "purplemute" "orange" "orangemute" "yellowgreen" "yellowgreenmute" "redpurple" "redpurplemute"
    "broken1" "broken1mute" "broken2" "broken2mute" "broken3" "broken3mute" "broken4" "broken4mute"
    "off" "offmute"
];

/// The icon of a colour, with a bar across it while the sound is muted.
pub fn icon_name(color: &str, muted: bool) -> &'static str {
    let mute = if muted { "mute" } else { "" };
    ICONS.iter().map(|i| i.0).find(|n| n.strip_prefix(color) == Some(mute)).unwrap_or(ICONS[0].0)
}

/// Pictures of the filter kinds in the numbering of preset files.
pub const FILTERS: [&str; 18] = ["PK", "LPQ", "HPQ", "BP", "LS", "HS", "NO", "AP", "LSC", "HSC", "BWLP", "BWHP", "LRLP", "LRHP", "LSCQ", "HSCQ", "LSQ", "HSQ"];

/// Keeps GDI+ loaded while it lives.
pub struct GdiPlus(usize);

impl GdiPlus {
    pub fn start() -> Self {
        let mut token = 0;
        // SAFETY: the values outlive the call; the token is given back in `drop`.
        unsafe { GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut()); }
        GdiPlus(token)
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) {
        // SAFETY: started in `start`.
        unsafe { GdiplusShutdown(self.0); }
    }
}

/// Each picture is read when it is shown for the first time: the start needs only some of them.
pub struct Pictures { read: RefCell<HashMap<&'static str, HBITMAP>>, look: Rc<Look> }

/// Pictures on buttons with a face; the others lie on the window itself.
const ON_BUTTONS: [&str; 16] = ["search", "searchup", "searchdown", "plus", "minus", "GraphicEQon", "GraphicEQoff", "importfile", "AutoEQ", "graphshow", "headphones", "changed", "play", "stop", "bandleft", "bandright"];

impl Pictures {
    pub fn new(look: Rc<Look>) -> Self { Pictures { read: RefCell::default(), look } }

    pub fn get(&self, name: &str) -> isize {
        if let Some(b) = self.read.borrow().get(name) { return b.0 as isize; }
        // The arrows are on both kinds of buttons.
        let (key, from) = match name { "bandleft" => ("bandleft", "arrowleft"), "bandright" => ("bandright", "arrowright"), _ => ("", name) };
        let Some((file, data)) = IMAGES.iter().find(|i| i.0 == from) else { return 0 };
        let key = if key.is_empty() { file } else { key };
        let b = self.load(key, file, data);
        self.read.borrow_mut().insert(key, b);
        b.0 as isize
    }

    /// A theme can replace each picture. Black ones of our own get the colour of texts.
    fn load(&self, name: &str, file: &str, data: &[u8]) -> HBITMAP {
        // A theme has one switch, whatever was chosen.
        let switch = file.strip_prefix("on").or_else(|| file.strip_prefix("off")).is_some_and(|n| n.len() == 1);
        let theme = self.look.theme_file(&format!("{}.png", if switch { &file[..file.len() - 1] } else { file }));
        let bitmap = bitmap(theme.as_deref().unwrap_or(data)).or_else(|| bitmap(data)).unwrap_or_default();
        if theme.is_none() && !switch && !matches!(file, "peak" | "nopeak" | "balance") {
            if let Some(c) = self.look.ink(ON_BUTTONS.contains(&name) || FILTERS.contains(&name) || name == "filteroff") { ink(bitmap, c); }
        }
        bitmap
    }

    pub fn owns(&self, bitmap: isize) -> bool {
        self.read.borrow().values().any(|b| b.0 as isize == bitmap)
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        // SAFETY: created in `load`; the windows that showed them are gone.
        for b in self.read.borrow().values() { unsafe { let _ = DeleteObject((*b).into()); } }
    }
}

/// Our own pictures are simple, and reading them here takes less than half the time GDI+ needs.
/// Nothing for all other kinds, which GDI+ reads.
fn simple(data: &[u8]) -> Option<HBITMAP> {
    let word = |i: usize| Some(u32::from_be_bytes(data.get(i..i + 4)?.try_into().ok()?) as usize);
    let (w, h) = (word(16)?, word(20)?);
    // 8 bits for each colour, with or without opacity, and not interlaced.
    let n = match data.get(24..29)? { [8, 6, 0, 0, 0] => 4, [8, 2, 0, 0, 0] => 3, _ => return None };
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || !(1..=4000).contains(&w) || !(1..=4000).contains(&h) { return None; }
    let (mut at, mut packed) = (8, Vec::new());
    loop {
        let part = data.get(at + 8..at + 8 + word(at)?)?;
        match &data[at + 4..at + 8] {
            b"IDAT" => packed.extend_from_slice(part),
            b"IEND" => break,
            b"IHDR" | b"pHYs" | b"tEXt" | b"sBIT" => {}
            // Others change how the colours are meant.
            _ => return None,
        }
        at += part.len() + 12;
    }
    let row = w * n;
    let mut lines = crate::zip::inflate(packed.get(2..)?, (row + 1) * h)?;
    if lines.len() != (row + 1) * h { return None; }
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: h as i32, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: Windows makes room for width x height pixels of 4 bytes.
    let (bitmap, pixels) = unsafe {
        let b = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() { let _ = DeleteObject(b.into()); return None; }
        (b, std::slice::from_raw_parts_mut(bits as *mut [u8; 4], w * h))
    };
    for y in 0..h {
        let (above, line) = lines.split_at_mut(y * (row + 1));
        let above = if y > 0 { &above[(y - 1) * (row + 1) + 1..] } else { &[] };
        let (kind, line) = (line[0], &mut line[1..=row]);
        // Each byte is stored as the difference to its neighbours.
        for x in 0..row {
            let up = above.get(x).map_or(0, |v| *v as i32);
            let (left, corner) = if x < n { (0, 0) } else { (line[x - n] as i32, above.get(x - n).map_or(0, |v| *v as i32)) };
            let guess = match kind {
                1 => left,
                2 => up,
                3 => (left + up) / 2,
                4 => {
                    let (a, b, c) = ((up - corner).abs(), (left - corner).abs(), (left + up - 2 * corner).abs());
                    if a <= b && a <= c { left } else if b <= c { up } else { corner }
                }
                _ => 0,
            };
            line[x] = line[x].wrapping_add(guess as u8);
        }
        // Windows wants the lowest line first, blue before red and the colours multiplied by the opacity.
        for (p, to) in line.chunks_exact(n).zip(&mut pixels[(h - 1 - y) * w..]) {
            let a = if n == 4 { p[3] as u32 } else { 255 };
            let c = |v: u8| ((v as u32 * a + 127) / 255) as u8;
            *to = [c(p[2]), c(p[1]), c(p[0]), a as u8];
        }
    }
    Some(bitmap)
}

fn bitmap(data: &[u8]) -> Option<HBITMAP> { simple(data).or_else(|| other(data)) }

fn other(data: &[u8]) -> Option<HBITMAP> {
    let _gdi = GdiPlus::start();
    let (mut image, mut bitmap) = (std::ptr::null_mut(), HBITMAP::default());
    // SAFETY: the stream copies the data; image and stream are released here.
    unsafe {
        let stream = SHCreateMemStream(Some(data))?;
        if GdipCreateBitmapFromStream(&stream, &mut image) != Ok { return None; }
        GdipCreateHBITMAPFromBitmap(image, &mut bitmap, 0xFF00_0000);
        GdipDisposeImage(image as _);
    }
    (!bitmap.is_invalid()).then_some(bitmap)
}

/// Gives the black and grey parts of a picture another colour. Red crosses stay red.
fn ink(bitmap: HBITMAP, c: u32) {
    let mut d = DIBSECTION::default();
    // SAFETY: GDI+ makes bitmaps with 4 bytes per pixel in memory, and the size is checked.
    let pixels = unsafe {
        if GetObjectW(bitmap.into(), size_of::<DIBSECTION>() as i32, Some(&mut d as *mut _ as _)) == 0 || d.dsBm.bmBitsPixel != 32 || d.dsBm.bmBits.is_null() { return; }
        std::slice::from_raw_parts_mut(d.dsBm.bmBits as *mut [u8; 4], (d.dsBm.bmWidth * d.dsBm.bmHeight) as usize)
    };
    for p in pixels {
        let a = p[3] as u32;
        let (low, high) = (p[..3].iter().min().map_or(0, |v| *v as u32), p[..3].iter().max().map_or(0, |v| *v as u32));
        // The colours are multiplied by the opacity already.
        if a == 0 || (high - low) * 255 > 60 * a || high * 255 > 150 * a { continue; }
        for (i, shift) in [0, 8, 16].into_iter().enumerate() { p[i] = ((c >> shift & 0xFF) * a / 255) as u8; }
    }
}

/// A picture with transparent parts to draw with.
pub struct Picture { bitmap: HBITMAP, pub w: i32, pub h: i32 }

impl Picture {
    pub fn handle(&self) -> isize { self.bitmap.0 as isize }
    pub fn draw(&self, dc: HDC, x: i32, y: i32, alpha: u8) { paint(dc, self.bitmap, (x, y, self.w, self.h), alpha); }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: created in `scaled`.
        unsafe { let _ = DeleteObject(self.bitmap.into()); }
    }
}

fn paint(dc: HDC, bitmap: HBITMAP, (x, y, w, h): (i32, i32, i32, i32), alpha: u8) {
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
    // SAFETY: the bitmap is only lent to the device context.
    unsafe {
        let from = CreateCompatibleDC(Some(dc));
        let old = SelectObject(from, bitmap.into());
        let _ = GdiAlphaBlend(dc, x, y, w, h, from, 0, 0, w, h, blend);
        SelectObject(from, old);
        let _ = DeleteDC(from);
    }
}

/// Width and height of a bitmap; nothing for one that does not exist.
pub fn size(bitmap: isize) -> (i32, i32) {
    let mut b = BITMAP::default();
    // SAFETY: the structure has the size that is given.
    unsafe { GetObjectW(HGDIOBJ(bitmap as _), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)); }
    (b.bmWidth, b.bmHeight)
}

/// Draws a bitmap in the middle of an area and says where its right end is.
pub fn show(dc: HDC, bitmap: HBITMAP, (w, h): (i32, i32), alpha: u8) -> i32 {
    let mut b = BITMAP::default();
    // SAFETY: the structure has the size the call is told.
    if unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) } == 0 { return w / 2; }
    paint(dc, bitmap, ((w - b.bmWidth) / 2, (h - b.bmHeight) / 2, b.bmWidth, b.bmHeight), alpha);
    (w + b.bmWidth) / 2
}

/// Reads a picture in another size. `tint` is added to each colour, and `turned` lays it on its side.
pub fn scaled(data: &[u8], size: impl FnOnce((i32, i32)) -> (i32, i32), tint: [f64; 3], turned: bool) -> Option<Picture> {
    let _gdi = GdiPlus::start();
    let (mut image, mut target, mut g, mut colors) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    let (mut w, mut h, mut bitmap) = (0, 0, HBITMAP::default());
    // SAFETY: everything GDI+ creates here is released here, before it is unloaded.
    unsafe {
        let stream = SHCreateMemStream(Some(data))?;
        if GdipCreateBitmapFromStream(&stream, &mut image) != Ok { return None; }
        GdipGetImageWidth(image as _, &mut w);
        GdipGetImageHeight(image as _, &mut h);
        let (nw, nh) = size((w as i32, h as i32));
        let (nw, nh) = (nw.clamp(1, 4000), nh.clamp(1, 4000));
        // 32 bits with the colours multiplied by the opacity.
        GdipCreateBitmapFromScan0(nw, nh, 0, 0x000E_200B, None, &mut target);
        GdipGetImageGraphicsContext(target as _, &mut g);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        GdipCreateImageAttributes(&mut colors);
        // Otherwise the edges fade out.
        GdipSetImageAttributesWrapMode(colors, WrapModeTileFlipXY, 0, false);
        if tint != [0.0; 3] {
            let mut m = [[0f32; 5]; 5];
            for (i, row) in m.iter_mut().enumerate() { row[i] = 1.0; }
            for i in 0..3 { m[4][i] = tint[i] as f32; }
            GdipSetImageAttributesColorMatrix(colors, ColorAdjustTypeDefault, true, &m as *const _ as _, std::ptr::null(), ColorMatrixFlagsDefault);
        }
        GdipDrawImageRectRectI(g, image as _, 0, 0, nw, nh, 0, 0, w as i32, h as i32, UnitPixel, colors, 0, std::ptr::null_mut());
        GdipDeleteGraphics(g);
        if turned { GdipImageRotateFlip(target as _, Rotate270FlipNone); }
        GdipCreateHBITMAPFromBitmap(target, &mut bitmap, 0);
        for i in [image, target] { GdipDisposeImage(i as _); }
        GdipDisposeImageAttributes(colors);
        (w, h) = if turned { (nh as u32, nw as u32) } else { (nw as u32, nh as u32) };
    }
    (!bitmap.is_invalid()).then_some(Picture { bitmap, w: w as i32, h: h as i32 })
}

/// An icon that is freed when dropped.
pub struct Icon(pub HICON);

impl Icon {
    /// Our files hold one 48 x 48 icon each; Windows scales it to `size`. A theme can bring its own.
    pub fn new(name: &str, size: i32) -> Self {
        let own = ICONS.iter().find(|i| i.0 == name).map_or(ICONS[0].1, |i| i.1);
        let theme = skin::look().theme_file(&format!("icon{name}.ico"));
        let make = |data: &[u8]| {
            // SAFETY: Windows checks the image itself.
            unsafe { CreateIconFromResourceEx(best_icon(data, size)?, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR).ok() }
        };
        Icon(theme.as_deref().and_then(make).or_else(|| make(own)).unwrap_or_default())
    }
}

/// The image of an icon file that is the smallest of those that are large enough.
fn best_icon(data: &[u8], size: i32) -> Option<&[u8]> {
    let number = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let count = *data.get(4)? as usize;
    // 0 stands for 256 pixels; the depth breaks ties.
    let all = (0..count.max(1)).map(|i| 6 + 16 * i).filter(|e| data.len() >= e + 16);
    let e = all.min_by_key(|e| { let w = (data[*e] as i32 + 255) % 256 + 1; (w < size, (w - size).abs(), 255 - data[e + 6] as i32) })?;
    data.get(number(e + 12)?..number(e + 12)? + number(e + 8)?)
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: created in `new`.
        unsafe { let _ = DestroyIcon(self.0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_read_as_by_gdiplus() {
        let pixels = |b: HBITMAP| {
            let mut d = DIBSECTION::default();
            // SAFETY: both kinds are bitmaps in memory with 4 bytes per pixel.
            unsafe {
                assert_ne!(GetObjectW(b.into(), size_of::<DIBSECTION>() as i32, Some(&mut d as *mut _ as _)), 0);
                assert_eq!(d.dsBm.bmBitsPixel, 32);
                let all = std::slice::from_raw_parts(d.dsBm.bmBits as *const [u8; 4], (d.dsBm.bmWidth * d.dsBm.bmHeight) as usize).to_vec();
                let _ = DeleteObject(b.into());
                (d.dsBm.bmWidth, d.dsBm.bmHeight, d.dsBmih.biHeight, all)
            }
        };
        for (name, data) in IMAGES {
            let (ours, theirs) = (pixels(simple(data).expect(name)), pixels(other(data).expect(name)));
            assert_eq!((ours.0, ours.1, ours.2), (theirs.0, theirs.1, theirs.2), "{name}");
            let far = ours.3.iter().zip(&theirs.3).filter(|(a, b)| a != b).count();
            assert_eq!(far, 0, "{name}: {:?}", ours.3.iter().zip(&theirs.3).find(|(a, b)| a != b));
        }
        // Damaged ones and other files are nobody's.
        let data = IMAGES[0].1;
        for n in [0, 8, 20, 30, 60, data.len() / 2, data.len() - 13] { assert!(simple(&data[..n]).is_none(), "{n}"); }
        assert!(simple(b"BM something else that is no picture at all").is_none());
    }
}

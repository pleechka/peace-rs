//! Peace's pictures as bitmaps. GDI+ is only loaded while they are read.
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::{
    Graphics::{Gdi::{DeleteObject, HBITMAP}, GdiPlus::*},
    UI::{Shell::SHCreateMemStream, WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR}},
};

macro_rules! images { ($($name:literal)*) => { &[$(($name, include_bytes!(concat!("../assets/images/", $name, ".png")) as &[u8])),*] }; }
static IMAGES: &[(&str, &[u8])] = images![
    "speakeron" "speakeroff" "preampshow" "preamphide" "arrowup" "arrowdown" "arrowleft" "arrowright" "plus" "minus" "largelist" "shortlist"
    "minimize" "maximize" "totray" "exit" "speakertoggle" "speakerchange" "speakeradd" "speakerremove" "speakercopy" "speakerpaste"
    "GraphicEQon" "GraphicEQoff" "importfile" "AutoEQ" "graphshow" "nopeak" "peak" "mainspeaker" "mainspeakermuted" "robotoff" "midioff" "headphones" "paypalcreditcards" "changed"
    "PK" "LPQ" "HPQ" "BP" "LS" "HS" "NO" "AP" "LSC" "HSC" "BWLP" "BWHP" "LRLP" "LRHP" "LSCQ" "HSCQ" "LSQ" "HSQ" "filteroff"
    "balance" "on1" "on2" "on3" "on4" "on5" "on6" "off1" "off2" "off3" "off4" "off5" "off6"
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

#[derive(Default)]
pub struct Pictures(RefCell<HashMap<&'static str, HBITMAP>>);

impl Pictures {
    pub fn new() -> Self {
        let p = Pictures::default();
        p.load(IMAGES.iter());
        p
    }

    fn load<'a>(&self, images: impl Iterator<Item = &'a (&'static str, &'static [u8])>) {
        let _gdi = GdiPlus::start();
        let mut all = self.0.borrow_mut();
        for (name, data) in images {
            let (mut image, mut bitmap) = (std::ptr::null_mut(), HBITMAP::default());
            // SAFETY: the stream copies the data; image and stream are released here, the bitmap in `drop`.
            unsafe {
                let Some(stream) = SHCreateMemStream(Some(data)) else { continue };
                if GdipCreateBitmapFromStream(&stream, &mut image) != Ok { continue; }
                GdipCreateHBITMAPFromBitmap(image, &mut bitmap, 0xFF00_0000);
                GdipDisposeImage(image as _);
            }
            all.insert(name, bitmap);
        }
    }

    pub fn get(&self, name: &str) -> isize {
        self.0.borrow().get(name).map_or(0, |b| b.0 as isize)
    }

    pub fn owns(&self, bitmap: isize) -> bool {
        self.0.borrow().values().any(|b| b.0 as isize == bitmap)
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        // SAFETY: created in `load`; the windows that showed them are gone.
        for b in self.0.borrow().values() { unsafe { let _ = DeleteObject((*b).into()); } }
    }
}

/// An icon that is freed when dropped.
pub struct Icon(pub HICON);

impl Icon {
    /// The files hold one 48 x 48 icon each; Windows scales it to `size`.
    pub fn new(name: &str, size: i32) -> Self {
        let data = ICONS.iter().find(|i| i.0 == name).map_or(ICONS[0].1, |i| i.1);
        // The image starts after the 22 bytes of the file header.
        // SAFETY: the data is a whole icon image.
        Icon(unsafe { CreateIconFromResourceEx(&data[22..], true, 0x0003_0000, size, size, LR_DEFAULTCOLOR).unwrap_or_default() })
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: created in `new`.
        unsafe { let _ = DestroyIcon(self.0); }
    }
}

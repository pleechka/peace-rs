//! Pages of a window that share the same place, with a row of buttons above them.
//! What belongs to page `n` has numbers from `1000 * n`.
use crate::{layout::Font, panel::Panel, win};
use windows::Win32::UI::WindowsAndMessaging::{GetDlgCtrlID, ShowWindow, SW_HIDE, SW_SHOWNA};

/// The buttons, their titles while the page is open and the lines beside those.
pub const TABS: u16 = 110;
pub const TITLES: u16 = 120;
pub const LINES: [u16; 2] = [130, 140];
/// For labels nobody has to find again, on page `n` as `1000 * n + LABEL`.
pub const LABEL: u16 = 999;

/// How much a button is wider than its text.
const MORE: i32 = 6;

/// Where the row ends.
pub fn end(p: &Panel, x: i32, all: &[(&str, String)]) -> i32 { all.iter().fold(x, |x, (text, _)| x + p.width(text) + MORE + 5) }

/// Makes the row from `x` on; the lines go up to `right`.
pub fn build(p: &Panel, (mut x, y): (i32, i32), right: i32, all: &[(&str, String)]) {
    let left = x - 2;
    for (i, (text, tip)) in all.iter().enumerate() {
        let (i, w) = (i as u16 + 1, p.width(text) + MORE);
        p.button(TABS + i, x, y, w, text, tip);
        p.label(TITLES + i, x + 3 + (i == 1) as i32, y + 6, 0, text);
        let frame = |id, x, w: i32| if w > 0 { p.add(id + i, win::STATIC, (x, y - 2, w, 30), 0x12, 0, Font::Normal, "", ""); };
        frame(LINES[0], left, x - left - 2);
        frame(LINES[1], x + w, (right - x - w).max(1));
        x += w + 5;
    }
}

/// Shows one page. `makes_sense` says no to parts that are hidden because of what was chosen in others.
pub fn show(p: &Panel, tab: u16, makes_sense: impl Fn(&Panel, u16) -> bool) {
    for h in win::children(p.hwnd) {
        // SAFETY: a control of this window.
        let id = unsafe { GetDlgCtrlID(h) } as u16;
        let shown = match id {
            i if (TABS + 1..TABS + 10).contains(&i) => i - TABS != tab,
            i if (TITLES..LINES[1] + 10).contains(&i) => i % 10 == tab,
            1000.. => id / 1000 == tab && makes_sense(p, id),
            // Always there, or somebody else's business.
            _ => continue,
        };
        // SAFETY: a control of this window.
        unsafe { let _ = ShowWindow(h, if shown { SW_SHOWNA } else { SW_HIDE }); }
    }
}

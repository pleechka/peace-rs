//! Turns a configuration into Equalizer APO commands (AddToFilterFile, Effects
//! and SurroundEffect in Peace.au3). The output matches Peace byte for byte.
use crate::{model::*, num::{capped, text}};
use std::fmt::Write;

/// Appends one line with the CRLF ending Peace uses.
macro_rules! line {
    ($out:expr, $($arg:tt)*) => {{ let _ = write!($out, $($arg)*); $out.push_str("\r\n"); }};
}

const BASS_PREAMP: f64 = -0.4;
const TREBLE_PREAMP: f64 = -0.2;

/// `device` is Equalizer APO's device pattern, empty for all devices.
/// `write_all` also writes filters that do nothing ("Write All" in Peace).
pub fn build(c: &Config, device: &str, write_all: bool) -> String {
    let command = |s: &str| if s.is_empty() { String::new() } else { format!("{s}\r\n") };
    let before = command(&c.commands_before);
    let after_device = command(&c.commands_after_device);
    let filters = filters(c, write_all);
    let after = command(&c.commands_after);
    let device = if !device.is_empty() {
        format!("Device: {device}\r\n")
    } else if after_device.len() + filters.len() + after.len() > 0 {
        "Device: all\r\n".into()
    } else {
        String::new()
    };
    before + &device + &after_device + &filters + &after
}

/// What the program itself adds: the filters and effects without the user's commands.
pub fn program(c: &Config, write_all: bool) -> String {
    filters(c, write_all)
}

/// Silence, for the mute button.
pub fn build_mute(device: &str) -> String {
    build_off(device) + "Preamp: -1000 dB"
}

/// No filters, for the off switch.
pub fn build_off(device: &str) -> String {
    if device.is_empty() { String::new() } else { format!("Device: {device}\r\n") }
}

fn filters(c: &Config, write_all: bool) -> String {
    let mut o = String::new();
    let e = &c.effects;
    if e.upmix > 0.0 && c.upmix.on == 0.0 { simple_upmix(&mut o, e); }
    if c.upmix.on > 0.0 { upmix_panel(&mut o, &c.upmix); }
    if c.midside.mid[1] != c.midside.side[1] { midside(&mut o, &c.midside); }
    if e.mixing_stage == 1.0 { line!(o, "Stage: pre-mix"); }
    if e.reverse == 2.0 { reverse(&mut o); }
    let routes = || e.routing.split(' ').filter(|r| !r.is_empty());
    for r in routes() { line!(o, "Copy: V{r}"); }
    for r in routes() {
        let target = r.split_once('=').map_or("", |(t, _)| t);
        line!(o, "Copy: {target}=V{target}");
    }
    if e.muting_type == 0.0 {
        for ch in e.muting.split(' ').filter(|r| !r.is_empty()) { line!(o, "Copy: {ch}=0"); }
    }
    if e.effects_when == 0.0 { effects(&mut o, e); surround(&mut o, &c.surround); }
    for s in c.speakers.iter().filter(|s| !s.off) { speaker(&mut o, s, write_all); }
    if e.reverse == 1.0 { reverse(&mut o); }
    if e.effects_when == 1.0 { effects(&mut o, e); surround(&mut o, &c.surround); }
    o
}

/// Targets without any known channel name are a Copy command, e.g. `V1=L+R`.
fn is_copy(targets: &str) -> bool {
    const NAMES: [&str; 9] = ["L", "R", "C", "SUB", "RL", "RR", "SL", "SR", "RC"];
    !targets.split(' ').any(|t| NAMES.iter().any(|n| n.eq_ignore_ascii_case(t)))
}

fn speaker(o: &mut String, s: &Speaker, write_all: bool) {
    let mut ch = String::new();
    let mut empty = true;
    let copy = !s.targets.eq_ignore_ascii_case("all") && is_copy(&s.targets);
    if copy {
        line!(o, "Copy: {}", s.targets);
        line!(ch, "Channel: {}", s.targets.split_once('=').map_or("", |(t, _)| t));
    } else {
        line!(ch, "Channel: {}", s.targets);
    }
    if s.delay > 0.0 {
        line!(ch, "Delay: {} {}", text(s.delay), if s.delay_in_samples { "samples" } else { "ms" });
        empty = false;
    }
    if write_all || s.preamp != 0.0 {
        line!(ch, "Preamp: {} dB", text(s.preamp));
        empty = false;
    }
    if s.graphic_eq {
        ch += "GraphicEQ: ";
        for b in s.bands.iter().filter(|b| b.freq != 0.0) {
            let _ = write!(ch, "{} {}; ", text(b.freq), text(b.gain));
            empty = false;
        }
        ch.truncate(ch.len() - 2);
        ch += "\r\n";
    } else {
        for (i, b) in s.bands.iter().enumerate() {
            let has_gain = b.filter.spec().1;
            if b.freq == 0.0 || b.disabled || !(write_all || !has_gain || b.gain != 0.0) { continue; }
            band(&mut ch, i + 1, b);
            empty = false;
        }
    }
    if !empty { *o += &ch; }
}

fn band(o: &mut String, n: usize, b: &Band) {
    let (name, has_gain, has_q) = b.filter.spec();
    let freq = text(b.freq);
    if b.filter.is_cascade() {
        let (cascades, sections, first_order, order) = b.filter.cascade(b.q);
        if first_order { line!(o, "Filter {n}: ON {name} Fc {freq} Hz Q 0.5"); }
        for k in (1..=sections).rev() {
            for _ in 0..cascades { line!(o, "Filter {n}: ON {name} Fc {freq} Hz Q {:.6}", butterworth_q(k, order)); }
        }
        return;
    }
    let slope = matches!(b.filter, Filter::LowShelfSlope | Filter::HighShelfSlope);
    let _ = write!(o, "Filter {n}: ON {name}");
    if slope { let _ = write!(o, " {} dB", text(b.q)); }
    let _ = write!(o, " Fc {freq} Hz");
    if has_gain { let _ = write!(o, " Gain {} dB", text(b.gain)); }
    if has_q && !slope { let _ = write!(o, " Q {}", text(b.q)); }
    *o += "\r\n";
}

fn reverse(o: &mut String) {
    for ch in ["L", "R", "RL", "RR", "SL", "SR"] { line!(o, "Copy: {ch}REV={ch}"); }
    for (a, b) in [("L", "R"), ("R", "L"), ("RL", "RR"), ("RR", "RL"), ("SL", "SR"), ("SR", "SL")] { line!(o, "Copy: {a}={b}REV"); }
}

fn midside(o: &mut String, m: &Midside) {
    line!(o, "Copy: MID=L+R SIDE=R+-1.0*L");
    for (ch, [gain, freq, q]) in [("SIDE", m.mid), ("MID", m.side)] {
        line!(o, "Channel: {ch}");
        line!(o, "Filter: ON PK Fc {freq:.1} Hz Gain {gain:.2} dB Q {q:.2}");
    }
    line!(o, "Copy: L=0.5*MID+-0.5*SIDE");
    line!(o, "Copy: R=0.5*MID+0.5*SIDE");
}

fn simple_upmix(o: &mut String, e: &Effects) {
    let check = e.upmix_way == 0.0;
    if check { line!(o, "Stage: pre-mix"); line!(o, "If: inputChannelCount == 2"); }
    line!(o, "Copy: MUP=0.5*L+0.5*R");
    if e.upmix == 1.0 { line!(o, "Copy: C=MUP"); line!(o, "Copy: RC=MUP"); }
    for c in ["SUB=MUP", "RL=L", "RR=R", "SL=L", "SR=R"] { line!(o, "Copy: {c}"); }
    if check { line!(o, "EndIf:"); line!(o, "Stage: post-mix"); }
}

fn upmix_panel(o: &mut String, u: &Upmix) {
    let ms = |factor: f64, metres: f64| factor * metres / 343.0;
    let kind = u.speakers;
    let check = u.way == 0.0 && kind != -1.0;
    if check { line!(o, "Stage: pre-mix"); }
    // (input channels, make a mono centre, copies, channels delayed for left, for right)
    let (inputs, mono, copies, left, right): (u8, bool, &[&str], &str, &str) = match kind as i64 {
        -1 => (0, false, &[], "R RR SR", "L RL SL"),
        0 => (2, true, &["5=L", "6=R"], "R 6", "L 5"),
        1 => (2, true, &["RL=L", "RR=R", "SL=L", "SR=R"], "R RR SR", "L RL SL"),
        2 => (6, false, &["7=5", "8=6"], "R 6 8", "L 5 7"),
        3 => (4, true, &["5=3", "6=4"], "R 4 6", "L 3 5"),
        4 => (4, true, &["RL=3", "RR=4", "SL=3", "SR=4"], "R RR SR", "L RL SL"),
        5 => (2, false, &["RL=L", "RR=R"], "R 4", "L 3"),
        _ => (0, false, &[], "", ""),
    };
    if inputs > 0 && u.way == 0.0 { line!(o, "If: inputChannelCount == {inputs}"); }
    if mono {
        line!(o, "Copy: MUP=0.5*L+0.5*R");
        line!(o, "Copy: C=MUP");
        let b = u.bass_redirect;
        if b == 1.0 {
            line!(o, "Copy: SUB=MUP");
        } else if b > 0.0 {
            let rest = if b < 1.0 { format!("+{:.2}*SUB", 1.0 - b) } else { String::new() };
            line!(o, "Copy: SUB={b:.2}*MUP{rest}");
        }
    }
    for c in copies { line!(o, "Copy: {c}"); }
    if u.left_right != 0.0 && !left.is_empty() {
        line!(o, "Channel: {}", if u.left_right < 0.0 { left } else { right });
        line!(o, "Delay: {:.2} ms", ms(1000.0, u.left_right.abs()));
    }
    if [1.0, 2.0, 4.0].contains(&kind) {
        line!(o, "Channel: SL SR");
        line!(o, "Delay: {:.2} ms", ms(500.0, u.front_rear.abs()));
    }
    if u.front_rear != 0.0 {
        if u.front_rear < 0.0 {
            line!(o, "Channel: L R{}", if kind != 5.0 { " C SUB" } else { "" });
        } else {
            line!(o, "Channel: {}", if kind == 0.0 || kind == 3.0 { "5 6" } else { "RL RR" });
        }
        line!(o, "Delay: {:.2} ms", ms(1000.0, u.front_rear.abs()));
    }
    if check { line!(o, "EndIf:"); line!(o, "Stage: post-mix"); }
}

fn effects(o: &mut String, e: &Effects) {
    if e.swap_speakers > 0.0 {
        let (l, r) = if e.swap_speakers == 1.0 { ("RL", "RR") } else { ("SL", "SR") };
        line!(o, "Copy: SWAPL=L"); line!(o, "Copy: SWAPR=R");
        line!(o, "Copy: L={l}"); line!(o, "Copy: R={r}");
        line!(o, "Copy: {l}=SWAPL"); line!(o, "Copy: {r}=SWAPR");
    }
    const PAIRS: [(&str, &str); 3] = [("L", "R"), ("RL", "RR"), ("SL", "SR")];
    let c2 = |v: f64| capped(v, 2);
    let (b, amp) = (e.stereo_balance, e.stereo_amplifying);
    for (l, r) in PAIRS {
        if b < 0.0 {
            line!(o, "Copy: {l}={}*{l}+{}*{r}", c2(1.0 + b * (2.0 - amp)), c2(-b * amp));
            line!(o, "Copy: {r}={}*{r}", c2(1.0 + 2.0 * b));
        } else if b > 0.0 {
            line!(o, "Copy: {r}={}*{l}+{}*{r}", c2(b * amp), c2(1.0 - b * (2.0 - amp)));
            line!(o, "Copy: {l}={}*{l}", c2(1.0 - 2.0 * b));
        }
    }
    spatial_balance(o, e.spatial_balance, e.spatial_setup == 0.0);
    if e.crossfeed < 1.0 {
        let (own, other) = (capped(e.crossfeed, 3), capped(1.0 - e.crossfeed, 3));
        let mixed = [("L", "R"), ("RL", "RR"), ("SL", "SR"), ("R", "L"), ("RR", "RL"), ("SR", "SL")];
        for (a, b) in mixed { line!(o, "Copy: {a}2={own}*{a}+{other}*{b}"); }
        for (a, _) in mixed { line!(o, "Copy: {a}={a}2"); }
    }
    for (v, chans) in [(e.dampen_left, ["L", "RL", "SL"]), (e.dampen_right, ["R", "RR", "SR"])] {
        if v < 1.0 { for ch in chans { line!(o, "Copy: {ch}={}*{ch}", c2(v)); } }
    }
    let downmix = match (e.downmix_way == 1.0, e.downmix_51 == 1.0, e.downmix_71 == 1.0) {
        (true, true, _) => Some(["L=0.414*L+0.222*C+0.031*SUB+0.333*RL", "R=0.414*R+0.222*C+0.031*SUB+0.333*RR"]),
        (true, _, true) => Some(["L=0.350*L+0.157*C+0.022*SUB+0.210*RL+0.261*SL", "R=0.350*R+0.157*C+0.022*SUB+0.210*RR+0.261*SR"]),
        (false, true, _) => Some(["L=0.314*L+0.222*C+0.031*SUB+0.268*RL+0.164*RR", "R=0.314*R+0.222*C+0.031*SUB+0.268*RR+0.164*RL"]),
        (false, _, true) => Some([
            "L=0.222*L+0.157*C+0.022*SUB+0.189*RL+0.116*RR+0.203*SL+0.090*SR",
            "R=0.222*R+0.157*C+0.022*SUB+0.189*RR+0.116*RL+0.203*SR+0.090*SL",
        ]),
        _ => None,
    };
    for c in downmix.into_iter().flatten() { line!(o, "Copy: {c}"); }
    if e.stereo_widening > 0.0 {
        let chans = ["L", "R", "RL", "RR", "SL", "SR"];
        for ch in chans { line!(o, "Copy: {ch}2={ch}"); }
        line!(o, "Channel: L2 R2 RR2 RL2 SL2 SR2");
        line!(o, "Delay: {}ms", text(e.stereo_widening));
        for ch in chans { line!(o, "Copy: {ch}=0.7*{ch}+0.3*{ch}2"); }
    }
    if e.stereo_expanding > 0.0 {
        for ch in ["L", "SL", "RL"] { delay(o, ch, e.stereo_expanding); }
    }
    if e.fake_stereo != 0.0 { fake_stereo(o, e); }
    if e.echo_count > 0.0 { echo(o, e); }
    if e.channels_delay > 0.0 || e.stereo_shift != 0.0 || e.spatial_shift != 0.0 {
        let base = e.channels_delay;
        let (rear, front) = ((-e.spatial_shift).max(0.0), e.spatial_shift.max(0.0));
        let (left, right) = ((-e.stereo_shift).max(0.0), e.stereo_shift.max(0.0));
        delay(o, "C", base + 2.0 * front);
        delay(o, "RC", base + 2.0 * rear);
        delay(o, "SUB", base + 2.0 * front);
        for (shift, [f, s, r]) in [(left, ["L", "SL", "RL"]), (right, ["R", "SR", "RR"])] {
            delay(o, f, base + shift + 2.0 * front);
            delay(o, s, base + shift + front + rear);
            delay(o, r, base + shift + 2.0 * rear);
        }
    }
    crossfeed_simulation(o, e.crossfeed_simulation);
    if e.bass_gain != 0.0 {
        line!(o, "Channel: {}", if e.bass_target == 0.0 { "all" } else { "SUB" });
        line!(o, "Preamp: {} dB", text(BASS_PREAMP * e.bass_gain));
        line!(o, "Filter 1: ON LS Fc {} Hz Gain {} dB", text(e.bass_freq), text(e.bass_gain));
    }
    if e.treble_gain != 0.0 {
        line!(o, "Channel: all");
        line!(o, "Preamp: {} dB", text(TREBLE_PREAMP * e.treble_gain));
        line!(o, "Filter 1: ON HS Fc {} Hz Gain {} dB", text(e.treble_freq), text(e.treble_gain));
    }
}

fn delay(o: &mut String, channel: &str, ms: f64) {
    line!(o, "Channel: {channel}");
    line!(o, "Delay: {} ms", text(ms));
}

fn spatial_balance(o: &mut String, v: f64, is_51: bool) {
    if v == 0.0 { return; }
    let c2 = |v: f64| capped(v, 2);
    let a = v.abs();
    let (keep, take) = (c2(1.0 - 2.0 * a), c2(2.0 * a));
    let (keep1, take1) = (c2(1.0 - a), c2(a));
    let mut mix = |to: &str, k: &str, t: &str, from: &str| line!(o, "Copy: {to}={k}*{to}+{t}*{from}");
    if is_51 {
        if v > 0.0 { mix("L", &keep, &take, "RL"); mix("R", &keep, &take, "RR"); }
        else { mix("RL", &keep, &take, "L"); mix("RR", &keep, &take, "R"); }
    } else if v > 0.0 {
        mix("L", &keep1, &take1, "SL"); mix("R", &keep1, &take1, "SR");
        mix("SL", &keep, &take, "RL"); mix("SR", &keep, &take, "RR");
    } else {
        mix("RL", &keep1, &take1, "SL"); mix("RR", &keep1, &take1, "SR");
        mix("SL", &keep, &take, "L"); mix("SR", &keep, &take, "R");
    }
    let faded: &[&str] = if v > 0.0 { &["RL", "RR"] } else { &["C", "L", "R"] };
    for ch in faded { line!(o, "Copy: {ch}={keep}*{ch}"); }
}

fn fake_stereo(o: &mut String, e: &Effects) {
    let (ms, hz) = (text(e.fake_stereo_delay), text(e.fake_stereo_freq));
    const GROUPS: [(&str, &str, &str); 3] = [("L", "R", "M"), ("RL", "RR", "RM"), ("SL", "SR", "SM")];
    for (l, r, m) in GROUPS { line!(o, "Copy: {m}=0.5*{l}+0.5*{r}"); }
    for (l, _, m) in GROUPS { line!(o, "Copy: {l}2={m}"); }
    for (_, r, m) in GROUPS { line!(o, "Copy: {r}2={m}"); }
    for (l, _, _) in GROUPS {
        line!(o, "Channel: {l}2");
        line!(o, "Delay: {ms} ms");
        line!(o, "Filter 1: ON HP Fc {hz} Hz");
    }
    for (_, r, _) in GROUPS {
        line!(o, "Channel: {r}2");
        line!(o, "Filter 1: ON LP Fc {hz} Hz");
    }
    for (l, r, m) in GROUPS {
        line!(o, "Copy: {l}=0.7*{m}+0.3*{l}2");
        line!(o, "Copy: {r}=0.7*{m}+0.3*{r}2");
    }
}

fn echo(o: &mut String, e: &Effects) {
    const CHANNELS: [&str; 9] = ["C", "RC", "SUB", "L", "R", "SL", "SR", "RL", "RR"];
    let count = e.echo_count.floor() as usize;
    for i in 1..=count { for ch in CHANNELS { line!(o, "Copy: {ch}{i}={ch}"); } }
    for i in 1..=count {
        line!(o, "Channel: {}", CHANNELS.map(|c| format!("{c}{i}")).join(" "));
        line!(o, "Delay: {} ms", text(i as f64 * e.echo_delay));
    }
    for ch in CHANNELS {
        let parts: Vec<_> = (1..=count).map(|i| {
            let i_f = i as f64;
            format!("{}*{ch}{i}", capped(0.7 - i_f * (0.7 - 0.55 + (i_f / 20.0).sqrt()) / e.echo_count, 3))
        }).collect();
        line!(o, "Copy: {ch}=0.7*{ch}+{}", parts.join("+"));
    }
}

fn crossfeed_simulation(o: &mut String, kind: f64) {
    if kind == 1.0 {
        // Chu-Moy
        for l in ["Copy: L2=L R2=R", "Channel: L2 R2", "Filter: ON LS Fc 700 Hz", "Delay: 0.35 ms", "Copy: L3=L R3=R",
            "Channel: L3 R3", "Filter: ON HS Fc 700 Hz", "Delay: 0.2 ms",
            "Copy: L=0.5*L+0.25*R2+0.25*R3 R=0.5*R+0.25*L2+0.25*L3", "Channel: L R", "Filter: ON HS 12 dB Fc 700 Hz Gain 2 dB"] {
            line!(o, "{l}");
        }
    } else if kind == 2.0 {
        // Jan Meier, with the low boost compensated
        for c in ["R", "L"] {
            for part in ["LOW", "HIGH", "NORMAL"] { line!(o, "Copy: {c}{part}={c}"); }
            for (part, ms, gain) in [("LOW", "0.32", "-30"), ("HIGH", "0.16", "2")] {
                line!(o, "Channel: {c}{part}");
                line!(o, "Delay: {ms} ms");
                line!(o, "Preamp: -9.5 dB");
                line!(o, "Filter 1: ON HS Fc 650 Hz Gain {gain} dB");
            }
            line!(o, "Channel: {c}NORMAL");
            line!(o, "Filter 1: ON LS Fc 650 Hz Gain -3 dB");
        }
        line!(o, "Copy: L=LNORMAL+RLOW+RHIGH");
        line!(o, "Copy: R=RNORMAL+LLOW+LHIGH");
    }
}

fn surround(o: &mut String, s: &Surround) {
    if s.on == 0.0 { return; }
    let x = s.crossover.map(text);
    let check = s.way == 0.0;
    if check { line!(o, "Stage: pre-mix"); line!(o, "If: inputChannelCount == 2"); }
    let front = text(s.front_delay);
    line!(o, "Channel: All");
    line!(o, "Preamp: -4 dB");
    for (ch, pass) in [("SL SR RL RR C", "HP"), ("LFE", "LP")] {
        line!(o, "Channel: {ch}");
        line!(o, "Filter: ON {pass} Fc {} Hz", x[0]);
        line!(o, "Delay: {front} ms");
    }
    for c in ["C0=0.5*L+0.5*R", "SU0=C0", "CL=L CR=R"] { line!(o, "Copy: {c}"); }
    line!(o, "Channel: CL CR");
    line!(o, "Filter: ON HP Fc {} Hz", text(s.bass_freq));
    for (p, w) in ["F", "S", "R"].iter().zip(s.width.map(text)) {
        line!(o, "Copy: {p}L0=L+-{w}*CR");
        line!(o, "Copy: {p}R0=R+-{w}*CL");
    }
    for ch in ["SL", "SR", "RL", "RR", "C"] {
        line!(o, "Copy: {}", (1..8).map(|i| format!("{ch}{i}={ch}0")).collect::<Vec<_>>().join(" "));
    }
    for i in 0..8 {
        line!(o, "Channel: SL{i} SR{i} RL{i} RR{i} C{i}");
        if i < 7 { line!(o, "Filter: ON LP Fc {} Hz", x[i + 1]); }
        line!(o, "Filter: ON HP Fc {} Hz", x[i]);
    }
    line!(o, "Channel: SU0");
    line!(o, "Filter: ON LP Fc {} Hz", x[0]);
    line!(o, "Delay: {} ms", text(s.sub_delay));
    line!(o, "Channel: FL0 FR0");
    line!(o, "Filter: ON HP Fc {} Hz", x[0]);
    line!(o, "Delay: {front} ms");
    for (l, r, d) in [("SL", "SR", &s.side_delay), ("RL", "RR", &s.rear_delay)] {
        for (i, v) in d.iter().enumerate() { delay(o, &format!("{l}{i} {r}{i}"), *v); }
    }
    for (i, v) in s.center_delay.iter().enumerate() { delay(o, &format!("C{i}"), *v); }
    for ch in ["SL", "SR", "RL", "RR", "C"] {
        line!(o, "Copy: {ch}0={}", (0..8).map(|i| format!("{ch}{i}")).collect::<Vec<_>>().join("+"));
    }
    let [f, side, rear, center, sub] = s.level.map(text);
    line!(o, "Copy: L={f}*FL0");
    line!(o, "Copy: R={f}*FR0");
    line!(o, "Copy: SR=SR+{side}*SR0");
    line!(o, "Copy: SL=SL+{side}*SL0");
    line!(o, "Copy: RL=RL+{rear}*RL0  ");
    line!(o, "Copy: RR=RR+{rear}*RR0");
    line!(o, "Copy: C=C+{center}*C0");
    line!(o, "Copy: LFE=LFE+{sub}*SU0");
    if check { line!(o, "EndIf:"); line!(o, "Stage: post-mix"); }
}

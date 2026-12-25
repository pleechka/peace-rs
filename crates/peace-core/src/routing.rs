//! The table of channel routings: `L=1.000*L+0.500*R R=...` as Equalizer APO's
//! Copy command wants it. Rows are targets, columns are sources.
use crate::num;

pub const CHANNELS: [&str; 8] = ["L", "R", "C", "SUB", "RL", "RR", "SL", "SR"];

/// Factors as the user types them: a number, or a number with `dB`. Empty means none.
pub type Table = [[String; 8]; 8];

pub fn parse(text: &str) -> Table {
    let mut table = Table::default();
    for route in text.split_whitespace() {
        let Some((target, sum)) = route.split_once('=') else { continue };
        let Some(row) = CHANNELS.iter().position(|c| c.eq_ignore_ascii_case(target)) else { continue };
        for part in sum.split('+') {
            let Some((factor, source)) = part.split_once('*') else { continue };
            if let Some(column) = CHANNELS.iter().position(|c| c.eq_ignore_ascii_case(source)) { table[row][column] = factor.into(); }
        }
    }
    table
}

pub fn format(table: &Table) -> String {
    let rows = CHANNELS.iter().zip(table).filter(|(_, row)| row.iter().any(|f| !f.trim().is_empty())).map(|(target, row)| {
        let parts: Vec<String> = CHANNELS.iter().zip(row).filter(|(_, f)| num::parse(f) != 0.0).map(|(source, f)| {
            let v = num::parse(f);
            if f.to_lowercase().contains("db") { format!("{v:.1}dB*{source}") } else { format!("{v:.3}*{source}") }
        }).collect();
        // A row of zeros silences the channel; Peace writes half a command here.
        format!("{target}={}", if parts.is_empty() { format!("0.000*{target}") } else { parts.join("+") })
    });
    rows.collect::<Vec<_>>().join(" ")
}

/// Whether a factor is one Equalizer APO understands.
pub fn valid(factor: &str) -> bool {
    let rest: String = factor.trim().chars().filter(|c| !"-0123456789.".contains(*c)).collect();
    rest.is_empty() || rest.trim() == "dB"
}

/// Switches a source on or off for a target; all sources of a row count the same then.
pub fn toggle(table: &mut Table, row: usize, column: usize) {
    let on = |f: &String| num::parse(f) != 0.0;
    let mut chosen: [bool; 8] = std::array::from_fn(|i| on(&table[row][i]));
    chosen[column] = !chosen[column];
    let n = chosen.iter().filter(|c| **c).count();
    table[row] = std::array::from_fn(|i| if chosen[i] { format!("{:.3}", 1.0 / n as f64) } else { String::new() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let text = "L=0.500*L+0.500*R C=-3.0dB*C+0.250*SR";
        assert_eq!(format(&parse(text)), text);
        assert_eq!(parse(text)[2][7], "0.250");
        assert_eq!(format(&parse("")), "");
        assert_eq!(format(&parse("nonsense X=1*L L=5")), "");
    }

    #[test]
    fn clicking_cells() {
        let mut t = Table::default();
        toggle(&mut t, 0, 0);
        assert_eq!(format(&t), "L=1.000*L");
        toggle(&mut t, 0, 1);
        toggle(&mut t, 0, 4);
        assert_eq!(format(&t), "L=0.333*L+0.333*R+0.333*RL");
        for c in [0, 1, 4] { toggle(&mut t, 0, c); }
        assert_eq!(format(&t), "");
        assert!(valid("-3.5dB") && valid(" 0.5 ") && valid("") && !valid("1,5") && !valid("abc"));
    }
}

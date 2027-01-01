//! How many colours this terminal shows, and the nearest one it has.
use std::{cell::RefCell, sync::LazyLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// Every colour as it is.
    Full,
    /// The 256 of the usual table.
    Table,
    /// None: the person asked for that, or the terminal has none. Then words
    /// take the place of pictures.
    None,
}

pub fn depth(env: impl Fn(&str) -> Option<String>) -> Depth {
    let get = |name: &str| env(name).filter(|v| !v.is_empty());
    let term = get("TERM").unwrap_or_default().to_lowercase();
    let bare = term.is_empty() && !cfg!(windows);
    if get("NO_COLOR").is_some() || bare || term == "dumb" || term.starts_with("vt") {
        return Depth::None;
    }
    // screen passes on what the terminal around it says of itself, but does
    // not pass on the colours. tmux does, or turns them into near ones.
    if get("STY").is_some() && get("TMUX").is_none() {
        return Depth::Table;
    }
    if let Some(says) = get("COLORTERM") {
        if matches!(says.to_lowercase().as_str(), "truecolor" | "24bit") {
            return Depth::Full;
        }
    }
    let direct = ["direct", "kitty", "alacritty", "ghostty", "wezterm", "foot"];
    if direct.iter().any(|t| term.contains(t)) || get("WT_SESSION").is_some() || cfg!(windows) {
        return Depth::Full;
    }
    // Among them Terminal of macOS before version 26.
    Depth::Table
}

/// A colour as the eye sees it: how light, and where between green and red and
/// between blue and yellow (OKLab).
fn seen([r, g, b]: [u32; 3]) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|v| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_22 * r + 0.536_33 * g + 0.051_45 * b).cbrt();
    let m = (0.211_90 * r + 0.680_70 * g + 0.107_40 * b).cbrt();
    let s = (0.088_30 * r + 0.281_72 * g + 0.629_98 * b).cbrt();
    [
        0.210_45 * l + 0.793_62 * m - 0.004_07 * s,
        1.978_00 * l - 2.428_59 * m + 0.450_59 * s,
        0.025_90 * l + 0.782_77 * m - 0.808_68 * s,
    ]
}
/// The colours 16 to 255 of the table.
fn table() -> [[f32; 3]; 240] {
    const STEPS: [u32; 6] = [0, 95, 135, 175, 215, 255];
    std::array::from_fn(|i| {
        seen(match i {
            0..216 => [i / 36, i / 6 % 6, i % 6].map(|n| STEPS[n]),
            _ => [8 + 10 * (i as u32 - 216); 3],
        })
    })
}
fn search(n: u32) -> u8 {
    static TABLE: LazyLock<[[f32; 3]; 240]> = LazyLock::new(table);
    let want = seen([n >> 16 & 255, n >> 8 & 255, n & 255]);
    // A green that got a little lighter is still green, a grey one is not.
    let apart = |c: &[f32; 3]| {
        let [l, a, b] = [c[0] - want[0], c[1] - want[1], c[2] - want[2]];
        l * l + 4.0 * (a * a + b * b)
    };
    let all = TABLE.iter().enumerate();
    let best = all.min_by(|x, y| apart(x.1).total_cmp(&apart(y.1)));
    best.map_or(16, |(i, _)| 16 + i as u8)
}
/// The nearest of the 256. The first sixteen are left out: people change
/// those in their terminal.
pub fn near(n: u32) -> u8 {
    thread_local! {
        static KNOWN: RefCell<std::collections::HashMap<u32, u8>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        if known.len() > 4096 {
            known.clear()
        }
        *known.entry(n).or_insert_with(|| search(n))
    })
}

/// `#rgb` or `#rrggbb`.
pub fn parse(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(n),
        3 => Some((n >> 8 & 15) * 0x110000 + (n >> 4 & 15) * 0x1100 + (n & 15) * 0x11),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(vars: &[(&str, &str)]) -> Depth {
        depth(|name| {
            let found = vars.iter().find(|(k, _)| *k == name);
            found.map(|(_, v)| v.to_string())
        })
    }
    #[test]
    fn terminals() {
        let x = ("TERM", "xterm-256color");
        let full = ("COLORTERM", "truecolor");
        assert_eq!(of(&[x, full]), Depth::Full);
        assert_eq!(of(&[x, full, ("NO_COLOR", "1")]), Depth::None);
        assert_eq!(of(&[x, full, ("NO_COLOR", "")]), Depth::Full);
        assert_eq!(of(&[("TERM", "dumb"), full]), Depth::None);
        assert_eq!(of(&[("TERM", "xterm-kitty")]), Depth::Full);
        if cfg!(windows) {
            return;
        }
        assert_eq!(of(&[]), Depth::None);
        assert_eq!(of(&[x, ("TERM_PROGRAM", "Apple_Terminal")]), Depth::Table);
        assert_eq!(
            of(&[("TERM", "screen"), full, ("STY", "1.a")]),
            Depth::Table
        );
        assert_eq!(
            of(&[("TERM", "tmux-256color"), ("TMUX", "x")]),
            Depth::Table
        );
        assert_eq!(
            of(&[("TERM", "tmux-256color"), ("TMUX", "x"), full]),
            Depth::Full
        );
    }
    #[test]
    fn near_colours() {
        assert_eq!(near(0x000000), 16);
        assert_eq!(near(0xffffff), 231);
        assert_eq!(near(0xff0000), 196);
        assert_eq!(near(0x808080), 244);
        // The yellow and the dark ground of the app stay apart.
        assert_ne!(near(0xffd84f), near(0xeabb35));
        assert_ne!(near(0x2c261b), near(0x161410));
        // The greens and the brown keep a colour of their own.
        for n in [0x2f6b4f, 0x5fa36f, 0xbfe4bf, 0x7a4a2a] {
            assert!(near(n) < 232, "{n:x}");
        }
    }
    #[test]
    fn written_colours() {
        assert_eq!(parse("#ffd84f"), Some(0xffd84f));
        assert_eq!(parse("#fa0"), Some(0xffaa00));
        for bad in ["", "#", "ffd84f", "#ffd84", "#+12345", "red", "#12345678"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}

//! Words that came from outside, made safe for a terminal. Everything a
//! record, a widget or the person's own command line holds goes through
//! `letters` before it reaches a cell: no control character, no escape
//! sequence and nothing that turns the direction of a line gets past it, and
//! every letter that does takes one cell or two, always the same number.
use unicode_width::UnicodeWidthChar;

/// Marks above and below one letter that are still shown. Real words need
/// two; more is a joke that climbs into the rows around it.
const MARKS: usize = 2;

/// What one cell, or two, hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    pub ch: char,
    /// Accents that sit on it. `'\0'` is none.
    pub marks: [char; MARKS],
    pub wide: bool,
}
impl Letter {
    pub const fn plain(ch: char) -> Self {
        Self {
            ch,
            marks: ['\0'; MARKS],
            wide: false,
        }
    }
    pub fn cells(&self) -> usize {
        1 + usize::from(self.wide)
    }
    pub fn push_to(&self, out: &mut String) {
        out.push(self.ch);
        out.extend(self.marks.iter().filter(|m| **m != '\0'));
    }
}

/// Characters that show nothing of their own: joiners, direction marks,
/// variation selectors, fillers. Terminals disagree about each of them, so
/// none is ever sent.
fn hidden(c: char) -> bool {
    matches!(c as u32,
        0xad | 0x34f | 0x61c | 0x115f..=0x11ff | 0x17b4..=0x17b5 | 0x180b..=0x180f
        | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0x20d0..=0x20ff | 0x3164
        | 0xd7b0..=0xd7ff | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfdd0..=0xfdef
        | 0xfff0..=0xfffb | 0x13430..=0x1345f | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a
        // A skin colour is joined to the hand before it by some terminals.
        | 0x1f3fb..=0x1f3ff
        | 0xe0000..=0xe0fff)
        || c as u32 & 0xfffe == 0xfffe
}

/// Puts Korean letters together that arrive in pieces, as names of files do
/// on macOS.
fn joined(last: char, c: char) -> Option<char> {
    let (l, c) = (last as u32, c as u32);
    if (0x1100..=0x1112).contains(&l) && (0x1161..=0x1175).contains(&c) {
        return char::from_u32(0xac00 + ((l - 0x1100) * 21 + (c - 0x1161)) * 28);
    }
    let open = (0xac00..=0xd7a3).contains(&l) && (l - 0xac00).is_multiple_of(28);
    if open && (0x11a8..=0x11c2).contains(&c) {
        return char::from_u32(l + (c - 0x11a7));
    }
    None
}

pub fn letters(text: &str) -> Vec<Letter> {
    let mut all: Vec<Letter> = Vec::with_capacity(text.len().min(512));
    for c in text.chars() {
        if c == ' ' || c.is_ascii_graphic() {
            all.push(Letter::plain(c));
            continue;
        }
        if let Some(last) = all.last_mut() {
            if let Some(one) = joined(last.ch, c) {
                last.ch = one;
                continue;
            }
        }
        if c.is_whitespace() {
            all.push(Letter::plain(' '));
            continue;
        }
        // The two letters of a flag, which some terminals draw as one.
        if let Some(n) = (c as u32).checked_sub(0x1f1e6).filter(|n| *n < 26) {
            all.push(Letter::plain((b'A' + n as u8) as char));
            continue;
        }
        if hidden(c) {
            continue;
        }
        // Not everybody agrees how wide the narrow sound marks of Japanese
        // are. The wide ones say the same.
        let c = match c {
            '\u{ff9e}' => '\u{309b}',
            '\u{ff9f}' => '\u{309c}',
            _ => c,
        };
        match UnicodeWidthChar::width(c) {
            Some(0) => {
                let free = |l: &mut Letter| l.marks.iter().position(|m| *m == '\0');
                if let Some(last) = all.last_mut().filter(|l| l.ch != ' ') {
                    if let Some(i) = free(last) {
                        last.marks[i] = c
                    }
                }
            }
            Some(1) => all.push(Letter::plain(c)),
            Some(2) => all.push(Letter {
                wide: true,
                ..Letter::plain(c)
            }),
            _ => {}
        }
    }
    all
}

/// How many cells this takes.
pub fn width(text: &str) -> usize {
    if text.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) {
        return text.len();
    }
    letters(text).iter().map(Letter::cells).sum()
}

/// The same words with nothing in them a terminal would act on.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for l in letters(text) {
        l.push_to(&mut out)
    }
    out
}

/// As much as fits into this many cells, with "…" where something is missing.
pub fn cut(text: &str, room: usize) -> String {
    let all = letters(text);
    let whole = all.iter().map(Letter::cells).sum::<usize>() <= room;
    let (mut out, mut used) = (String::new(), 0);
    for l in &all {
        if !whole && used + l.cells() + 1 > room {
            break;
        }
        used += l.cells();
        l.push_to(&mut out);
    }
    if !whole && room > 0 {
        out.truncate(out.trim_end().len());
        out.push('…')
    }
    out
}
/// Filled up with spaces to this many cells, or cut to them.
pub fn pad(text: &str, room: usize) -> String {
    let mut out = cut(text, room);
    let left = room.saturating_sub(width(&out));
    out.extend(std::iter::repeat_n(' ', left));
    out
}

/// Breaks a sentence into rows between its words, and inside a word only when
/// that word alone is longer than a row.
pub fn wrap(text: &str, room: usize) -> Vec<String> {
    let room = room.max(2);
    let (mut rows, mut row) = (Vec::new(), String::new());
    for word in clean(text).split(' ').filter(|w| !w.is_empty()) {
        if !row.is_empty() && width(&row) + 1 + width(word) > room {
            rows.push(std::mem::take(&mut row))
        }
        if !row.is_empty() {
            row.push(' ')
        }
        for l in letters(word) {
            if width(&row) + l.cells() > room {
                rows.push(std::mem::take(&mut row))
            }
            l.push_to(&mut row)
        }
    }
    rows.push(row);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::CellWidth;

    #[test]
    fn nothing_a_terminal_would_act_on_is_left() {
        let bad = "a\x1b[31mred\x1b]0;title\x07\u{9b}2J\u{90}x\u{202e}evil\u{2066}\u{200b}\u{feff}\tb\r\nc\u{7f}\u{0}";
        let out = clean(bad);
        assert_eq!(out, "a[31mred]0;title2Jxevil b  c");
        assert!(out.chars().all(|c| !c.is_control()));
    }
    #[test]
    fn every_character_takes_the_cells_the_screen_gives_it() {
        for c in (0..=0x10ffff).filter_map(char::from_u32) {
            for l in letters(c.encode_utf8(&mut [0; 4])) {
                assert!(!l.ch.is_control(), "{:x}", c as u32);
                let mut s = String::new();
                l.push_to(&mut s);
                assert_eq!(s.cell_width() as usize, l.cells(), "{:x}", c as u32);
            }
        }
    }
    #[test]
    fn a_family_a_flag_and_a_name_in_pieces() {
        assert_eq!(width("👨\u{200d}👩\u{200d}👧"), 6);
        assert_eq!(clean("🇰🇷 ❤\u{fe0f} 👋🏽"), "KR ❤ 👋");
        assert_eq!(
            clean("\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}"),
            "한글"
        );
        assert_eq!(width("한글"), 4);
        assert_eq!(clean("\u{ff76}\u{ff9e}"), "\u{ff76}\u{309b}");
        // Accents stay on their letter, but not forty of them.
        let zalgo: String = "e"
            .chars()
            .chain(std::iter::repeat_n('\u{301}', 40))
            .collect();
        assert_eq!(clean(&zalgo), "e\u{301}\u{301}");
        assert_eq!(width(&zalgo), 1);
    }
    #[test]
    fn cuts_between_letters() {
        assert_eq!(cut("프로젝트 이름", 7), "프로젝…");
        assert_eq!(cut("프로젝트", 8), "프로젝트");
        assert_eq!(cut("프로젝트", 0), "");
        assert_eq!(cut("프로젝트", 1), "…");
        assert_eq!(cut("two words", 5), "two…");
        assert_eq!(pad("가", 5), "가   ");
        assert_eq!(width(&pad(&"긴".repeat(400), 9)), 9);
    }
    #[test]
    fn wraps_between_words() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("가나다라마", 4), ["가나", "다라", "마"]);
        assert_eq!(wrap("", 4), [""]);
        assert!(wrap(&"x".repeat(50), 1).iter().all(|r| width(r) <= 2));
    }
}

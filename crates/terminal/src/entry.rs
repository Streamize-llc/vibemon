//! The line somebody types into: something to do, a name, a date.
use crate::{
    engine::Field,
    text::{letters, Letter},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use jiff::civil::Date;

/// One line of text and where the cursor is in it, both counted in letters
/// as they are seen: one press of Backspace takes one of them away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    all: Vec<Letter>,
    at: usize,
    most: usize,
}
impl Typed {
    pub fn new(value: &str, most: usize) -> Self {
        let mut all = letters(value);
        all.truncate(most);
        let at = all.len();
        Self { all, at, most }
    }
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.all.iter().for_each(|l| l.push_to(&mut out));
        out
    }
    /// Typed or pasted words. A new line in them is a space.
    pub fn insert(&mut self, words: &str) {
        // Together with the letter before, so that an accent or the second
        // half of a Korean letter finds it.
        let before = self.at.saturating_sub(1);
        let mut joined = String::new();
        self.all[before..self.at]
            .iter()
            .for_each(|l| l.push_to(&mut joined));
        joined.push_str(words);
        let mut new = letters(&joined);
        let room = self
            .most
            .saturating_sub(self.all.len() - (self.at - before));
        new.truncate(room);
        let count = new.len();
        self.all.splice(before..self.at, new);
        self.at = before + count;
    }
    /// Whether the key was one of a line of text.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let end = self.all.len();
        match key.code {
            KeyCode::Char('u') if control => {
                self.all.drain(..self.at);
                self.at = 0
            }
            KeyCode::Char('w') if control => {
                let word = |l: &&Letter| l.ch != ' ';
                let back = self.all[..self.at].iter().rev();
                let gaps = back.clone().take_while(|l| !word(l)).count();
                let n = gaps + back.skip(gaps).take_while(word).count();
                self.all.drain(self.at - n..self.at);
                self.at -= n
            }
            KeyCode::Char('a') if control => self.at = 0,
            KeyCode::Char('e') if control => self.at = end,
            KeyCode::Char('h') if control => return self.key(KeyCode::Backspace.into()),
            KeyCode::Char(c) if !control && !key.modifiers.contains(KeyModifiers::ALT) => {
                self.insert(c.encode_utf8(&mut [0; 4]))
            }
            KeyCode::Backspace if self.at > 0 => {
                self.at -= 1;
                self.all.remove(self.at);
            }
            KeyCode::Delete if self.at < end => {
                self.all.remove(self.at);
            }
            KeyCode::Backspace | KeyCode::Delete => {}
            KeyCode::Left => self.at = self.at.saturating_sub(1),
            KeyCode::Right => self.at = (self.at + 1).min(end),
            KeyCode::Home => self.at = 0,
            KeyCode::End => self.at = end,
            _ => return false,
        }
        true
    }
    /// What fits into this many cells around the cursor, and the cell the
    /// cursor is in.
    pub fn seen(&self, room: usize) -> (String, usize) {
        // The cursor needs a cell of its own after the last letter.
        let room = room.saturating_sub(1);
        let cells = |l: &[Letter]| l.iter().map(Letter::cells).sum::<usize>();
        let mut from = 0;
        while cells(&self.all[from..self.at]) > room {
            from += 1
        }
        let (mut out, mut used) = (String::new(), 0);
        for l in &self.all[from..] {
            used += l.cells();
            if used > room {
                break;
            }
            l.push_to(&mut out)
        }
        (out, cells(&self.all[from..self.at]))
    }
}

/// What became of a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Typing,
    /// This field gets this value.
    Put(String, String),
    /// The date can't be read.
    Wrong,
    Leave,
}
#[derive(Clone, Debug)]
pub struct Entry {
    fields: Vec<Field>,
    typed: Vec<Typed>,
    at: usize,
    pub wrong: bool,
    /// The widget has not answered to the last line yet. Keys wait for it.
    sent: Option<Vec<KeyEvent>>,
}
fn line(f: &Field) -> Typed {
    Typed::new(&f.value, if f.max >= 1.0 { f.max as usize } else { 80 })
}
impl Entry {
    pub fn new(fields: &[Field]) -> Option<Self> {
        (!fields.is_empty()).then(|| Self {
            fields: fields.to_vec(),
            typed: fields.iter().map(line).collect(),
            at: 0,
            wrong: false,
            sent: None,
        })
    }
    pub fn field(&self) -> &Field {
        &self.fields[self.at]
    }
    pub fn typed(&self) -> &Typed {
        &self.typed[self.at]
    }
    pub fn paste(&mut self, words: &str) {
        self.wrong = false;
        self.typed[self.at].insert(words)
    }
    pub fn key(&mut self, key: KeyEvent, today: Date) -> Step {
        if key.code == KeyCode::Esc {
            return Step::Leave;
        }
        if let Some(later) = &mut self.sent {
            later.push(key);
            return Step::Typing;
        }
        self.wrong = false;
        let many = self.fields.len();
        match key.code {
            KeyCode::Tab | KeyCode::Down => self.at = (self.at + 1) % many,
            KeyCode::BackTab | KeyCode::Up => self.at = (self.at + many - 1) % many,
            KeyCode::Enter => {
                let field = self.field();
                let typed = self.typed().text().trim().to_owned();
                // Nothing typed where nothing was: on to the next, or done.
                if typed == field.value.trim() {
                    return self.next();
                }
                let value = match field.date && !typed.is_empty() {
                    true => match date(&typed, today) {
                        Some(date) => date.to_string(),
                        None => {
                            self.wrong = true;
                            return Step::Wrong;
                        }
                    },
                    false => typed,
                };
                let id = field.id.clone();
                self.sent = Some(Vec::new());
                return Step::Put(id, value);
            }
            _ => {
                self.typed[self.at].key(key);
            }
        }
        Step::Typing
    }
    fn next(&mut self) -> Step {
        if self.at + 1 == self.fields.len() {
            return Step::Leave;
        }
        self.at += 1;
        Step::Typing
    }
    /// The widget took the line. A field that is empty again is for adding
    /// one more; after any other comes the next. Gives back the keys that
    /// were pressed in the meantime, or nothing when the line is finished.
    pub fn taken(&mut self, fields: &[Field]) -> Option<Vec<KeyEvent>> {
        let Some(later) = self.sent.take() else {
            return Some(Vec::new());
        };
        let id = self.field().id.clone();
        let at = fields.iter().position(|f| f.id == id)?;
        let drafts: Vec<_> = self.fields.drain(..).zip(self.typed.drain(..)).collect();
        let draft = |f: &Field| {
            let mut old = drafts.iter();
            let old = old.find(|(o, t)| o.id == f.id && f.id != id && t.text() != o.value);
            old.map_or_else(|| line(f), |(_, t)| t.clone())
        };
        self.typed = fields.iter().map(draft).collect();
        self.fields = fields.to_vec();
        self.at = at;
        let whole = self.field().date || !self.field().value.is_empty();
        if whole && self.next() == Step::Leave {
            return None;
        }
        Some(later)
    }
}

/// `2027-01-12`, `2027.1.12`, `1/12`, `1월 12일`. i18n-ok
/// Without a year it is the next such day, today included.
pub fn date(text: &str, today: Date) -> Option<Date> {
    let text: String = text
        .chars()
        // Full-width digits, as some keyboards type them.
        .map(|c| match c as u32 {
            n @ 0xff10..=0xff19 => (b'0' + (n - 0xff10) as u8) as char,
            _ => c,
        })
        .collect();
    let gap = |c: char| c.is_whitespace() || matches!(c, '-' | '/' | '.' | '년' | '월' | '일'); // i18n-ok
    let parts: Vec<_> = text.split(gap).filter(|p| !p.is_empty()).collect();
    if parts
        .iter()
        .any(|p| p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n: Vec<i16> = parts.iter().filter_map(|p| p.parse().ok()).collect();
    let small = |n: i16| i8::try_from(n).ok();
    match n[..] {
        [y, m, d] if parts[0].len() == 4 => Date::new(y, small(m)?, small(d)?).ok(),
        [m, d] => {
            let (m, d) = (small(m)?, small(d)?);
            // Eight years on there has been a 29 February again.
            let years = today.year()..today.year() + 9;
            years
                .filter_map(|y| Date::new(y, m, d).ok())
                .find(|x| *x >= today)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = Date::constant(2026, 12, 31);
    fn key(c: KeyCode) -> KeyEvent {
        c.into()
    }
    fn control(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }
    fn field(id: &str, value: &str, date: bool) -> Field {
        Field {
            id: id.into(),
            value: value.into(),
            date,
            max: 20.0,
            ..Field::default()
        }
    }
    fn write(e: &mut Entry, words: &str) {
        for c in words.chars() {
            assert_eq!(e.key(key(KeyCode::Char(c)), TODAY), Step::Typing);
        }
    }

    #[test]
    fn one_letter_at_a_time() {
        let mut t = Typed::new("", 10);
        for c in "한글 👨\u{200d}👩e\u{301}".chars() {
            t.key(key(KeyCode::Char(c)));
        }
        assert_eq!(t.text(), "한글 👨👩e\u{301}");
        let mut left = Vec::new();
        while !t.text().is_empty() {
            t.key(key(KeyCode::Backspace));
            left.push(t.text())
        }
        assert_eq!(left, ["한글 👨👩", "한글 👨", "한글 ", "한글", "한", ""]);
        assert!(t.key(key(KeyCode::Backspace)));
        // Pieces of one letter that arrive one after the other.
        for c in ['\u{1112}', '\u{1161}', '\u{11ab}'] {
            t.key(key(KeyCode::Char(c)));
        }
        assert_eq!(t.text(), "한");
    }
    #[test]
    fn the_cursor_moves_and_words_go_in_between() {
        let mut t = Typed::new("가다", 10);
        t.key(key(KeyCode::Left));
        t.insert("나\n\x1b[31m");
        assert_eq!(t.text(), "가나 [31m다");
        t.key(control('w'));
        assert_eq!(t.text(), "가나 다");
        t.key(control('u'));
        assert_eq!(t.text(), "다");
        t.key(key(KeyCode::Delete));
        assert_eq!(t.text(), "");
        let mut t = Typed::new("abc", 5);
        t.insert("defgh");
        assert_eq!(t.text(), "abcde");
        t.insert("x");
        assert_eq!(t.text(), "abcde");
        t.key(key(KeyCode::Home));
        t.insert("x");
        assert_eq!(t.text(), "abcde");
    }
    #[test]
    fn a_long_line_follows_the_cursor() {
        let mut t = Typed::new("가나다라마", 20);
        assert_eq!(t.seen(20), ("가나다라마".into(), 10));
        assert_eq!(t.seen(6), ("라마".into(), 4));
        t.key(key(KeyCode::Home));
        assert_eq!(t.seen(6), ("가나".into(), 0));
        assert_eq!(t.seen(0), ("".into(), 0));
    }
    #[test]
    fn dates() {
        let of = |s: &str| date(s, TODAY).map(|d| d.to_string());
        for good in [
            "2027-01-12",
            "2027-1-12",
            "2027.1.12.",
            "2027/01/12",
            "1/12",
            "01-12",
            "1월 12일",
            "2027년 1월 12일",
            "１/１２",
            " 1 12 ",
        ] {
            assert_eq!(of(good).as_deref(), Some("2027-01-12"), "{good}");
        }
        assert_eq!(of("12/31").as_deref(), Some("2026-12-31"));
        assert_eq!(of("2/29").as_deref(), Some("2028-02-29"));
        for bad in [
            "",
            "tomorrow",
            "2/30",
            "13/1",
            "27-01-12",
            "2027-02-29",
            "1",
            "1/2/3/4",
            "99999/1",
            "-1/300",
            "1/0",
        ] {
            assert_eq!(of(bad), None, "{bad}");
        }
    }
    #[test]
    fn adding_goes_on_and_a_value_leads_to_the_next() {
        let form = [field("add", "", false), field("due", "2027-01-02", true)];
        let mut e = Entry::new(&form).unwrap();
        write(&mut e, "장보기");
        let put = |id: &str, v: &str| Step::Put(id.into(), v.into());
        assert_eq!(e.key(key(KeyCode::Enter), TODAY), put("add", "장보기"));
        // Typed before the widget answered.
        write(&mut e, "a");
        let later = e.taken(&form).unwrap();
        assert_eq!(
            (e.field().id.as_str(), e.typed().text().as_str()),
            ("add", "")
        );
        assert_eq!(later.len(), 1);
        assert_eq!(e.key(key(KeyCode::Enter), TODAY), Step::Typing);
        assert_eq!(e.field().id, "due");
        for _ in 0..10 {
            e.key(key(KeyCode::Backspace), TODAY);
        }
        write(&mut e, "2/30");
        assert_eq!(e.key(key(KeyCode::Enter), TODAY), Step::Wrong);
        assert!(e.wrong);
        e.key(key(KeyCode::Backspace), TODAY);
        assert!(!e.wrong);
        assert_eq!(e.key(key(KeyCode::Enter), TODAY), put("due", "2027-02-03"));
        let after = [field("add", "", false), field("due", "2027-02-03", true)];
        assert!(e.taken(&after).is_none());
        assert!(Entry::new(&[]).is_none());
    }
}

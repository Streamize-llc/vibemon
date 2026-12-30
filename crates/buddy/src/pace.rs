//! When a plugin reads the records again. It is kept as one word. A daily or
//! a weekly one may name its moment: "night@0800", "week@1@0900".

const DAY: i64 = 86_400;
/// The words a team's board knows as well. A moment stays on this computer.
pub const KINDS: [&str; 6] = ["now", "turn", "open", "night", "week", "month"];
/// What a coding tool calls them, in the same order.
const WORDS: [&str; 6] = ["change", "work", "open", "day", "week", "month"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace<'a> {
    pub kind: &'a str,
    /// 1 is Monday. Used by a weekly one.
    day: i64,
    /// Minutes after midnight.
    minute: i64,
}

pub fn read(text: &str) -> Option<Pace<'_>> {
    let clock = |t: &str| {
        let digits = t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit());
        let at: i64 = digits.then(|| t.parse().ok())??;
        (at / 100 < 24 && at % 100 < 60).then_some(at / 100 * 60 + at % 100)
    };
    let weekday = |t: &str| t.parse().ok().filter(|d| (1..=7).contains(d));
    let mut parts = text.split('@');
    let kind = parts.next().filter(|k| KINDS.contains(k))?;
    let rest: Vec<&str> = parts.collect();
    let (day, minute) = match (kind, rest.as_slice()) {
        ("night", []) => (0, 21 * 60),
        ("night", [at]) => (0, clock(at)?),
        ("week", []) => (5, 18 * 60),
        ("week", [day]) => (weekday(day)?, 18 * 60),
        ("week", [day, at]) => (weekday(day)?, clock(at)?),
        (_, []) => (0, 0),
        _ => return None,
    };
    Some(Pace { kind, day, minute })
}

/// Reads what a coding tool wrote: "open", "day 08:00", "week 1 09:00".
pub fn heard(words: &str) -> Option<String> {
    let words = words.trim().to_lowercase();
    let mut parts = words.split_whitespace();
    let first = parts.next()?;
    let kind = KINDS[WORDS.iter().position(|w| *w == first)?];
    let text = parts.fold(kind.to_owned(), |text, part| match part.split_once(':') {
        Some((h, m)) => format!("{text}@{h:0>2}{m}"),
        None => format!("{text}@{part}"),
    });
    read(&text).is_some().then_some(text)
}

impl Pace<'_> {
    /// The same in the words a coding tool uses.
    pub fn words(&self) -> String {
        let at = KINDS.iter().position(|k| *k == self.kind);
        let word = WORDS[at.unwrap_or_default()];
        let time = format!("{:02}:{:02}", self.minute / 60, self.minute % 60);
        match self.kind {
            "night" => format!("{word} {time}"),
            "week" => format!("{word} {} {time}", self.day),
            _ => word.into(),
        }
    }
    /// The newest moment a kept reading should have been taken again.
    /// Nothing for one that follows the records as they change.
    pub fn last(&self, now: i64, offset: i32) -> Option<i64> {
        let shift = i64::from(offset) * 60;
        let today = (now + shift).div_euclid(DAY);
        // Day 0 of the epoch was a Thursday.
        let weekday = (today + 3).rem_euclid(7) + 1;
        let (back, every) = match self.kind {
            "night" => (0, 1),
            "week" => ((weekday - self.day).rem_euclid(7), 7),
            "month" => return Some(now - 30 * DAY),
            _ => return None,
        };
        let at = (today - back) * DAY + self.minute * 60 - shift;
        Some(if at <= now { at } else { at - every * DAY })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-18 14:00 in Seoul, a Friday.
    const NOW: i64 = 1_797_570_000;
    const SEOUL: i32 = 540;

    #[test]
    fn a_moment_is_read_or_refused() {
        for good in [
            "now",
            "night",
            "night@0800",
            "week",
            "week@1",
            "week@7@2359",
            "month",
        ] {
            assert!(read(good).is_some(), "{good}")
        }
        for bad in [
            "",
            "day",
            "now@0800",
            "night@",
            "night@2400",
            "night@0860",
            "night@08:00",
            "night@800",
            "week@0",
            "week@8@0900",
            "week@1@0900@1",
            "night@é0",
        ] {
            assert!(read(bad).is_none(), "{bad}")
        }
    }
    #[test]
    fn a_tool_says_it_in_plain_words() {
        for (words, kept) in [
            ("day 08:00", "night@0800"),
            ("Day 8:30", "night@0830"),
            ("day", "night"),
            ("week 1 09:00", "week@1@0900"),
            ("open", "open"),
            ("work", "turn"),
            ("change", "now"),
            ("month", "month"),
        ] {
            assert_eq!(heard(words).as_deref(), Some(kept));
        }
        for none in ["", "every 5 minutes", "day noon", "hour", "night 21:00"] {
            assert_eq!(heard(none), None, "{none}")
        }
        assert_eq!(read("night").unwrap().words(), "day 21:00");
        assert_eq!(read("week@1@0900").unwrap().words(), "week 1 09:00");
        assert_eq!(read("turn").unwrap().words(), "work");
    }
    #[test]
    fn the_last_moment_is_counted_in_local_time() {
        let last = |text: &str| read(text).unwrap().last(NOW, SEOUL);
        let hours = |n: i64| Some(NOW - n * 3_600);
        assert_eq!(last("night"), hours(17));
        assert_eq!(last("night@0800"), hours(6));
        // Due the very minute it says.
        assert_eq!(last("night@1400"), hours(0));
        assert_eq!(last("night@1401"), Some(NOW + 60 - DAY));
        assert_eq!(last("week"), Some(NOW + 4 * 3_600 - 7 * DAY));
        assert_eq!(last("week@5@0900"), hours(5));
        assert_eq!(last("week@1@0900"), hours(5 + 4 * 24));
        assert_eq!(last("week@6@0900"), hours(5 + 6 * 24));
        assert_eq!(last("open"), None);
        // West of Greenwich it is still the evening before.
        assert_eq!(read("night@2300").unwrap().last(NOW, -420), hours(23));
    }
}

//! Puts one widget into its place on the screen: the picture where there is
//! room for one, words and bars where there is not.
use crate::{
    colour::Depth,
    engine::{Low, Picture, Row},
    grid::{Area, Grid, Look, OWN},
    text,
    words::tr,
};

pub const CREAM: u32 = 0xfff7dc;
pub const SUB: u32 = 0xbdb08d;
pub const YELLOW: u32 = 0xffd84f;
pub const RED: u32 = 0xff8a5c;
/// Between the widgets.
pub const GROUND: u32 = 0x161410;
const EMPTY_BAR: u32 = 0x3a3527;

/// From this size on there is a picture.
pub const MIN: (usize, usize) = (24, 8);
/// Widgets are made for pictures up to this size. In a larger terminal the
/// picture stands in the middle.
pub const MAX: (usize, usize) = (400, 100);

pub fn ground(depth: Depth) -> u32 {
    if depth == Depth::None {
        OWN
    } else {
        GROUND
    }
}
pub fn pictured(area: Area, depth: Depth) -> bool {
    depth != Depth::None && area.w >= MIN.0 && area.h >= MIN.1
}
/// Where the picture goes in this much room.
pub fn frame(area: Area) -> Area {
    let (w, h) = (area.w.min(MAX.0), area.h.min(MAX.1));
    let (x, y) = (area.x + (area.w - w) / 2, area.y + (area.h - h) / 2);
    Area::new(x, y, w, h)
}

pub fn picture(grid: &mut Grid, area: Area, p: &Picture) {
    let rows = p.h / 2;
    for y in 0..rows.min(area.h) {
        let (upper, lower) = (&p.dots[2 * y * p.w..], &p.dots[(2 * y + 1) * p.w..]);
        for x in 0..p.w.min(area.w) {
            grid.dots(area.x + x, area.y + y, upper[x], lower[x])
        }
    }
    let area = Area {
        w: area.w.min(p.w),
        h: area.h.min(rows),
        ..area
    };
    for word in p.words.iter().filter(|w| w.y > -1.0 && area.h > 0) {
        let y = ((word.y / 2.0).floor().max(0.0) as usize).min(area.h - 1);
        let from = if word.end {
            word.x - text::width(&word.text) as f64
        } else {
            word.x
        };
        // Halves go up, as they do in JavaScript.
        let x = area.x as i64 + (from + 0.5).floor() as i64;
        let look = Look {
            ground: None,
            bold: word.bold,
        };
        grid.say(area, x, area.y + y, &word.text, word.ink, look);
    }
}

/// The longest of these sentences that fits, or as much of the last as does.
pub fn sentence(all: &[String], room: usize) -> String {
    let fits = all.iter().find(|s| text::width(s) <= room);
    let one = fits.or(all.last()).map_or("", String::as_str);
    text::cut(one, room)
}

pub fn low(grid: &mut Grid, area: Area, low: &Low, depth: Depth) {
    grid.fill(area, ground(depth));
    if area.w == 0 || area.h == 0 {
        return;
    }
    // The margin goes first where every cell counts.
    let edge = usize::from(area.w >= 12);
    let area = Area {
        x: area.x + edge,
        w: area.w - 2 * edge,
        ..area
    };
    let say = |grid: &mut Grid, x: usize, y: usize, words: &str, ink, look| {
        grid.say(area, (area.x + x) as i64, area.y + y, words, ink, look);
    };
    say(grid, 0, 0, &sentence(&low.say, area.w), YELLOW, Look::BOLD);
    let named = |r: &&Row| !r.a.trim().is_empty() || !r.b.trim().is_empty();
    let rows: Vec<_> = low.rows.iter().filter(named).take(area.h - 1).collect();
    let widest = |of: fn(&Row) -> &str| {
        let counted = rows.iter().filter(|r| !r.ticks() && !r.b.is_empty());
        counted.map(|r| text::width(of(r))).max().unwrap_or(0)
    };
    // The bar gives way before a word does, and a name before its number.
    let (mut names, mut facts) = (widest(|r| &r.a), widest(|r| &r.b));
    let mut bar = area.w.saturating_sub(names + facts + 4).min(area.w / 3);
    let bars = rows.iter().any(|r| !r.words && !r.b.is_empty());
    if bar < 4 || !bars {
        bar = 0;
        let left = area.w.saturating_sub(names + 1);
        facts = facts.min(left.max(area.w * 2 / 5));
        names = names.min(area.w.saturating_sub(facts + 1))
    }
    for (i, r) in rows.into_iter().enumerate() {
        let y = i + 1;
        if r.ticks() {
            let (mark, ink) = if r.v > 0.0 {
                ("■", SUB)
            } else {
                ("□", CREAM)
            };
            say(
                grid,
                0,
                y,
                mark,
                if r.v > 0.0 { SUB } else { YELLOW },
                Look::default(),
            );
            let name = text::cut(&r.a, area.w.saturating_sub(2));
            say(grid, 2, y, &name, ink, Look::default());
            continue;
        }
        if r.b.is_empty() {
            say(grid, 0, y, &text::cut(&r.a, area.w), CREAM, Look::default());
            continue;
        }
        say(grid, 0, y, &text::cut(&r.a, names), CREAM, Look::default());
        if !r.words {
            let on = (bar as f64 * r.v.clamp(0.0, 1.0)).round() as usize;
            let rest = if depth == Depth::None { "░" } else { "█" };
            say(grid, names + 2, y, &"█".repeat(on), YELLOW, Look::default());
            let (x, rest) = (names + 2 + on, rest.repeat(bar - on));
            say(grid, x, y, &rest, EMPTY_BAR, Look::default());
        }
        let fact = text::cut(&r.b, facts);
        let x = if bar > 0 {
            names + bar + 4
        } else {
            let end = area.w - text::width(&fact);
            if bars {
                end
            } else {
                end.min(names + 2)
            }
        };
        say(grid, x, y, &fact, SUB, Look::default());
    }
}

/// Words in the middle of a place: no picture yet, or none at all.
pub fn middle(grid: &mut Grid, area: Area, words: &[(&str, u32)], depth: Depth) {
    grid.fill(area, ground(depth));
    let room = area.w.saturating_sub(2).clamp(1, 60);
    let mut rows: Vec<(String, u32)> = Vec::new();
    for (words, ink) in words.iter().filter(|w| !w.0.is_empty()) {
        if area.h <= 2 {
            rows.push((text::cut(words, area.w), *ink))
        } else {
            rows.extend(text::wrap(words, room).into_iter().map(|r| (r, *ink)))
        }
    }
    let y = area.y + area.h.saturating_sub(rows.len()) / 2;
    for (i, (row, ink)) in rows.iter().take(area.h).enumerate() {
        let x = area.x + area.w.saturating_sub(text::width(row)) / 2;
        grid.say(area, x as i64, y + i, row, *ink, Look::default());
    }
}
/// One widget is broken. The others go on.
pub fn broken(grid: &mut Grid, area: Area, depth: Depth) {
    middle(
        grid,
        area,
        &[(tr("This one could not be drawn."), SUB)],
        depth,
    )
}

const SLIME: [&str; 11] = [
    "....##.....###..",
    "......##..##....",
    "......##..##....",
    "..############..",
    "..############..",
    "####..####..####",
    "####..####..####",
    "################",
    "################",
    "..############..",
    "....##....##....",
];
/// A sentence for the whole screen, with the slime above it where it fits.
pub fn notice(grid: &mut Grid, area: Area, words: &[(&str, u32)], depth: Depth) {
    middle(grid, area, words, depth);
    if depth == Depth::None || area.w < 24 || area.h < 18 {
        return;
    }
    let (x, y) = (area.x + (area.w - 16) / 2, area.y + area.h / 2 - 9);
    for row in 0..SLIME.len().div_ceil(2) {
        for (i, upper) in SLIME[2 * row].bytes().enumerate() {
            let lower = SLIME.get(2 * row + 1).map_or(b'.', |r| r.as_bytes()[i]);
            let ink = |b| if b == b'#' { YELLOW } else { GROUND };
            grid.dots(x + i, y + row, ink(upper), ink(lower))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Word;

    fn word(text: &str, x: f64, y: f64, end: bool) -> Word {
        Word {
            text: text.into(),
            x,
            y,
            ink: 0xffffff,
            bold: false,
            end,
        }
    }
    #[test]
    fn dots_become_halves_and_words_lie_on_whole_rows() {
        let mut dots = vec![1; 8 * 4];
        dots[0] = 2;
        dots[17] = 3;
        let words = vec![word("가a", 2.6, 1.9, false), word("끝", 8.0, 99.0, true)];
        let p = Picture {
            w: 8,
            h: 4,
            dots,
            words,
            ..Picture::default()
        };
        let mut g = Grid::new(10, 3);
        picture(&mut g, Area::new(1, 0, 8, 2), &p);
        assert_eq!(g.row(0), " ▀  가a   ");
        assert_eq!(g.row(1), "  ▀    끝 ");
        assert_eq!(g.row(2), " ".repeat(10));
        assert_eq!(g.at(4, 0).unwrap().ground, 1);
        // The place got smaller before the next picture came.
        let mut g = Grid::new(4, 1);
        picture(&mut g, Area::new(0, 0, 4, 1), &p);
        assert_eq!(g.row(0), "▀   ");
    }
    fn lows() -> Low {
        let row = |a: &str, b: &str, v, words| Row {
            a: a.into(),
            b: b.into(),
            v,
            words,
        };
        Low {
            say: vec!["A long sentence about it".into(), "Short".into()],
            rows: vec![
                row("receipt-app", "$216", 1.0, false),
                row("메모 상자", "$20", 0.1, false),
                row("Write the page", "", 1.0, true),
            ],
        }
    }
    #[test]
    fn low_places_get_words() {
        let at = |w: usize, h: usize| {
            let mut g = Grid::new(w, h);
            low(&mut g, Area::new(0, 0, w, h), &lows(), Depth::None);
            (0..h)
                .map(|y| g.row(y).trim_end().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(at(40, 1), [" A long sentence about it"]);
        assert_eq!(at(14, 2), [" Short", " receip… $216"]);
        assert_eq!(
            at(40, 5),
            [
                " A long sentence about it",
                " receipt-app  ████████████  $216",
                " 메모 상자    █░░░░░░░░░░░  $20",
                " ■ Write the page",
                ""
            ]
        );
        assert_eq!(at(3, 1), ["Sh…"]);
        assert_eq!(at(1, 1), ["…"]);
        for w in 0..60 {
            for h in 0..9 {
                at(w, h);
            }
        }
    }
    #[test]
    fn a_fact_without_a_bar_stays_a_fact() {
        let row = |a: &str, b: &str, v, words| Row {
            a: a.into(),
            b: b.into(),
            v,
            words,
        };
        let at = |rows: Vec<Row>| {
            let mut g = Grid::new(40, 3);
            let of = Low {
                say: vec!["x".into()],
                rows,
            };
            low(&mut g, Area::new(0, 0, 40, 3), &of, Depth::None);
            [1, 2].map(|y| g.row(y).trim_end().to_string())
        };
        let best = row("Your best", "12 points", 0.0, true);
        assert_eq!(
            at(vec![best.clone(), row("Ship it", "done", 1.0, true)]),
            [" Your best  12 points", " ■ Ship it"]
        );
        let [first, _] = at(vec![best, row("one", "5%", 0.5, false)]);
        assert_eq!(first, " Your best                12 points");
    }
    #[test]
    fn sentences_in_the_middle() {
        let mut g = Grid::new(20, 5);
        middle(
            &mut g,
            Area::new(0, 0, 20, 5),
            &[("Vibemon is not open.", 1), ("", 1), ("Press o.", 1)],
            Depth::Full,
        );
        assert_eq!(g.row(1).trim(), "Vibemon is not");
        assert_eq!(g.row(3).trim(), "Press o.");
        for (w, h) in [(0, 0), (1, 1), (2, 1), (24, 18), (300, 90)] {
            let mut g = Grid::new(w, h);
            notice(
                &mut g,
                Area::new(0, 0, w, h),
                &[("가나다 라마바", 1)],
                Depth::Full,
            );
        }
    }
}

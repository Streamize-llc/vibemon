//! The cells of the screen before they are sent: a letter, or two dots on top
//! of each other. A wide letter owns two cells, and writing over one half of
//! it clears the other.
use crate::{
    colour::{near, Depth},
    text::{letters, Letter},
};
use ratatui::{
    buffer::Buffer,
    style::{Color, Modifier},
};

/// The terminal's own colour.
pub const OWN: u32 = u32::MAX;
/// The right half of a wide letter.
const TAIL: char = '\0';
pub const HALF: char = '▀';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub letter: Letter,
    /// The colour of the letter, or of the upper dot.
    pub ink: u32,
    /// The colour under the letter, or of the lower dot.
    pub ground: u32,
    pub bold: bool,
}
const EMPTY: Cell = Cell {
    letter: Letter::plain(' '),
    ink: OWN,
    ground: OWN,
    bold: false,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Area {
    pub const fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Self { x, y, w, h }
    }
    pub fn holds(&self, x: usize, y: usize) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

pub struct Grid {
    pub w: usize,
    pub h: usize,
    cells: Vec<Cell>,
}
impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![EMPTY; w * h],
        }
    }
    pub fn at(&self, x: usize, y: usize) -> Option<&Cell> {
        (x < self.w).then(|| self.cells.get(y * self.w + x))?
    }
    fn set(&mut self, x: usize, y: usize, cell: Cell) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = cell
        }
    }
    fn clear_half(&mut self, x: usize, y: usize) {
        if let Some(c) = self.at(x, y).copied() {
            self.set(
                x,
                y,
                Cell {
                    ground: c.ground,
                    ..EMPTY
                },
            )
        }
    }
    /// Puts one letter down and keeps wide letters whole around it.
    fn lay(&mut self, x: usize, y: usize, cell: Cell) {
        let n = cell.letter.cells();
        if self.at(x, y).is_some_and(|c| c.letter.ch == TAIL) && x > 0 {
            self.clear_half(x - 1, y)
        }
        if self.at(x + n, y).is_some_and(|c| c.letter.ch == TAIL) {
            self.clear_half(x + n, y)
        }
        self.set(x, y, cell);
        if n == 2 {
            let letter = Letter::plain(TAIL);
            self.set(x + 1, y, Cell { letter, ..cell })
        }
    }
    pub fn fill(&mut self, area: Area, ground: u32) {
        for y in area.y..(area.y + area.h).min(self.h) {
            for x in area.x..(area.x + area.w).min(self.w) {
                self.lay(x, y, Cell { ground, ..EMPTY })
            }
        }
    }
    /// Two dots, the upper and the lower.
    pub fn dots(&mut self, x: usize, y: usize, upper: u32, lower: u32) {
        let ch = if upper == lower { ' ' } else { HALF };
        let cell = Cell {
            letter: Letter::plain(ch),
            ink: upper,
            ground: lower,
            bold: false,
        };
        self.lay(x, y, cell)
    }
    /// Words from `x` on, inside `area` only: a letter that would stick out
    /// on either side is left out. Without a ground the colour under them
    /// stays. Gives back the cell after the last letter.
    pub fn say(&mut self, area: Area, x: i64, y: usize, words: &str, ink: u32, look: Look) -> i64 {
        let mut x = x;
        let (from, to) = (area.x as i64, (area.x + area.w).min(self.w) as i64);
        if y < area.y || y >= (area.y + area.h).min(self.h) {
            return x;
        }
        for letter in letters(words) {
            let n = letter.cells() as i64;
            if x >= from && x + n <= to {
                let at = x as usize;
                let under = self.at(at, y).map_or(OWN, |c| c.ground);
                let cell = Cell {
                    letter,
                    ink,
                    ground: look.ground.unwrap_or(under),
                    bold: look.bold,
                };
                self.lay(at, y, cell)
            }
            x += n;
            if x >= to {
                break;
            }
        }
        x
    }

    fn colour(n: u32, depth: Depth) -> Color {
        match depth {
            _ if n == OWN => Color::Reset,
            Depth::Full => Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8),
            Depth::Table => Color::Indexed(near(n)),
            Depth::None => Color::Reset,
        }
    }
    pub fn paint(&self, buffer: &mut Buffer, depth: Depth) {
        let mut word = String::new();
        let area = buffer.area;
        for y in 0..self.h.min(area.height as usize) {
            for x in 0..self.w.min(area.width as usize) {
                let c = &self.cells[y * self.w + x];
                let to = &mut buffer[(area.x + x as u16, area.y + y as u16)];
                to.reset();
                if !matches!(c.letter.ch, ' ' | TAIL) {
                    word.clear();
                    c.letter.push_to(&mut word);
                    to.set_symbol(&word);
                }
                // What is not seen must not make two equal cells differ.
                let seen = c.letter.ch != ' ';
                to.fg = Self::colour(if seen { c.ink } else { OWN }, depth);
                to.bg = Self::colour(c.ground, depth);
                if c.bold && seen {
                    to.modifier = Modifier::BOLD
                }
            }
        }
    }
    /// The same as text, for a terminal that only prints it.
    pub fn print(&self, depth: Depth) -> String {
        use std::fmt::Write;
        let code = |out: &mut String, n: u32, kind: u8| {
            let _ = match Self::colour(n, depth) {
                Color::Rgb(r, g, b) => write!(out, ";{kind}8;2;{r};{g};{b}"),
                Color::Indexed(i) => write!(out, ";{kind}8;5;{i}"),
                _ => Ok(()),
            };
        };
        let mut out = String::new();
        for row in self.cells.chunks(self.w.max(1)) {
            let mut was = None;
            for c in row.iter().filter(|c| c.letter.ch != TAIL) {
                let look = (c.ink, c.ground, c.bold);
                if was != Some(look) && depth != Depth::None {
                    out.push_str(if c.bold { "\x1b[0;1" } else { "\x1b[0" });
                    code(&mut out, c.ink, 3);
                    code(&mut out, c.ground, 4);
                    out.push('m');
                    was = Some(look)
                }
                c.letter.push_to(&mut out)
            }
            if depth == Depth::None {
                out.truncate(out.trim_end_matches(' ').len())
            } else {
                out.push_str("\x1b[0m")
            }
            out.push('\n')
        }
        out
    }
    #[cfg(test)]
    pub fn row(&self, y: usize) -> String {
        let mut out = String::new();
        for x in 0..self.w {
            if let Some(c) = self.at(x, y).filter(|c| c.letter.ch != TAIL) {
                c.letter.push_to(&mut out)
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub ground: Option<u32>,
    pub bold: bool,
}
impl Look {
    pub const BOLD: Look = Look {
        ground: None,
        bold: true,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(g: &mut Grid, x: i64, words: &str) -> i64 {
        let all = Area::new(0, 0, g.w, g.h);
        g.say(all, x, 0, words, 0xffffff, Look::default())
    }
    #[test]
    fn a_wide_letter_stays_whole_or_goes() {
        let mut g = Grid::new(6, 1);
        assert_eq!(say(&mut g, 0, "가나다"), 6);
        say(&mut g, 1, "x");
        assert_eq!(g.row(0), " x나다");
        say(&mut g, 3, "라");
        assert_eq!(g.row(0), " x 라 ");
        // Never half a letter at an edge.
        let mut g = Grid::new(5, 1);
        say(&mut g, 0, "가나다");
        assert_eq!(g.row(0), "가나 ");
        let mut g = Grid::new(5, 1);
        say(&mut g, -1, "가나");
        assert_eq!(g.row(0), " 나  ");
    }
    #[test]
    fn words_keep_the_colour_under_them() {
        let mut g = Grid::new(4, 1);
        g.dots(0, 0, 1, 2);
        g.dots(1, 0, 3, 3);
        say(&mut g, 0, "ab");
        assert_eq!(
            (g.at(0, 0).unwrap().ground, g.at(1, 0).unwrap().ground),
            (2, 3)
        );
    }
    #[test]
    fn printed_as_text() {
        let mut g = Grid::new(4, 2);
        g.dots(0, 0, 0xff0000, 0x0000ff);
        g.say(Area::new(0, 0, 4, 2), 1, 1, "가", 0xffffff, Look::BOLD);
        let full = g.print(Depth::Full);
        assert!(
            full.contains("\x1b[0;38;2;255;0;0;48;2;0;0;255m▀"),
            "{full:?}"
        );
        assert!(full.contains("\x1b[0;1;38;2;255;255;255m가"), "{full:?}");
        assert!(g.print(Depth::Table).contains("\x1b[0;38;5;196;48;5;21m▀"));
        assert_eq!(g.print(Depth::None), "▀\n 가\n");
        assert_eq!(Grid::new(0, 3).print(Depth::Full), "");
    }
}

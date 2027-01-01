//! Makes the pictures and videos a person posts, on their own computer. The
//! browser they already have draws everything, without a window and with an
//! empty profile of its own: it films a product, draws a piece one moment
//! after another, looks for what is wrong with it, and puts the moments
//! together into a file. Nothing else has to be installed, and nothing that is
//! drawn leaves the computer from here.
mod browser;
mod film;
mod mp4;
mod piece;
mod wire;

pub use browser::{find, Browser, Served, Size, Tab};
pub use film::{film, still, take, Film, Mark, Screen, Shoot, Step};
pub use piece::{
    clips, draw, glance, make, media, named, picture, shrink, Drawn, Fault, Form, Kind, Made,
    Shape, Sound, CARDS, SECONDS,
};

/// Why something could not be drawn. The words are for whoever programs the
/// next step, which is a coding tool, so they are always English. What a
/// person reads is said by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// No browser that can do this is on this computer.
    NoBrowser,
    /// The browser did not start or stopped answering.
    Lost(String),
    /// What was asked for cannot be done as it is.
    Wrong(String),
}
impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBrowser => f.write_str("There is no Chrome, Edge, Brave or Chromium on this computer, and one of them is needed to draw."),
            Self::Lost(why) => write!(f, "The browser that draws stopped: {why}."),
            Self::Wrong(why) => f.write_str(why),
        }
    }
}
impl std::error::Error for Trouble {}
pub type Result<T> = std::result::Result<T, Trouble>;

pub(crate) fn lost(why: impl std::fmt::Display) -> Trouble {
    Trouble::Lost(why.to_string())
}
pub(crate) fn wrong(why: impl Into<String>) -> Trouble {
    Trouble::Wrong(why.into())
}

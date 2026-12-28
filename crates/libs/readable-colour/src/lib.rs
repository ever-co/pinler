// SPDX-License-Identifier: Apache-2.0
//! Colours that can be read: the contrast of two, black or white on one, the nearest shade that reads, and all colours
//! of a page that follow from its main colour.
//!
//! The contrast is the one of the guidelines for accessible pages (WCAG 2.2), from 1 for the same colour to 21 for
//! black on white. Words need [`WORDS`].
//!
//! ```
//! use ever_pinler_readable_colour::{Colour, WORDS};
//!
//! let main: Colour = "#7FB2FF".parse().unwrap();
//! assert!(main.contrast(Colour::WHITE) < WORDS);
//! assert_eq!(main.words_on_it(), Colour::BLACK);
//! assert_eq!(main.nearest_that_reads_on(Colour::WHITE).to_string(), "#0D6DFF");
//! ```

mod page;
mod tone;

use std::fmt;
use std::str::FromStr;

pub use page::{Chosen, Page, SEEN, Shades};
use tone::Tone;

/// The least contrast between words and what is behind them.
pub const WORDS: f64 = 4.5;

/// How fine the steps are in which a shade gets lighter or darker, from black to white.
const STEPS: u16 = 1000;

/// A colour of a screen that nothing shines through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Colour {
    red: u8,
    green: u8,
    blue: u8,
}

/// The text is no colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a colour is # and six signs of 0 to 9 and A to F, such as #0D6DFF")]
pub struct NotAColour;

impl Colour {
    /// The darkest one.
    pub const BLACK: Self = Self::new(0, 0, 0);
    /// The lightest one.
    pub const WHITE: Self = Self::new(255, 255, 255);

    /// The colour of three lights, each from 0 to 255.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// How well one can be told from the other, from 1 to 21. The order does not matter.
    pub fn contrast(self, other: Self) -> f64 {
        let (one, two) = (self.brightness(), other.brightness());
        (one.max(two) + 0.05) / (one.min(two) + 0.05)
    }

    /// Black or white, whichever reads better on this colour. It always reaches [`WORDS`].
    #[must_use]
    pub fn words_on_it(self) -> Self {
        if self.contrast(Self::WHITE) >= self.contrast(Self::BLACK) {
            Self::WHITE
        } else {
            Self::BLACK
        }
    }

    /// This colour if it reaches [`WORDS`] on the background, else the nearest lighter or darker shade that does.
    #[must_use]
    pub fn nearest_that_reads_on(self, background: Self) -> Self {
        let reads = |shade: &Self| shade.contrast(background) >= WORDS;
        if reads(&self) {
            return self;
        }
        let tone = Tone::of(self);
        (1..=STEPS)
            .map(|step| f64::from(step) / f64::from(STEPS))
            .flat_map(|by| [tone.lighter_by(-by), tone.lighter_by(by)])
            .find(reads)
            .unwrap_or_else(|| background.words_on_it())
    }

    /// From 0 for black to 1 for white, as an eye sees it: green counts most and blue least.
    fn brightness(self) -> f64 {
        let light = |part: u8| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * light(self.red) + 0.7152 * light(self.green) + 0.0722 * light(self.blue)
    }
}

impl FromStr for Colour {
    type Err = NotAColour;

    fn from_str(text: &str) -> Result<Self, NotAColour> {
        let signs = text.strip_prefix('#').ok_or(NotAColour)?;
        if signs.len() != 6 || !signs.bytes().all(|sign| sign.is_ascii_hexdigit()) {
            return Err(NotAColour);
        }
        let part = |at: usize| u8::from_str_radix(&signs[at..at + 2], 16).map_err(|_| NotAColour);
        Ok(Self::new(part(0)?, part(2)?, part(4)?))
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }
}

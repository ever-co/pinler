// SPDX-License-Identifier: Apache-2.0
//! Marks in a link that say where it stands, such as `utm_source=newsletter`, so that a site knows how somebody came.
//!
//! A mark tells where a link stands, never who follows it. So a mark with a mail address, a number of a person or an id
//! is refused when it is written and left out when it is read.
//!
//! ```
//! use ever_pinler_link_marks::{Marks, mark_link};
//!
//! let marks = Marks {
//!     source: Some("newsletter".to_owned()),
//!     medium: Some("email".to_owned()),
//!     ..Marks::default()
//! };
//! let link = mark_link("https://acme.example/shoes?size=42#red", &marks, &["acme.example"]);
//! let marked = "https://acme.example/shoes?size=42&utm_source=newsletter&utm_medium=email#red";
//! assert_eq!(link.as_deref(), Ok(marked));
//! assert_eq!(Marks::read(marked), marks);
//! ```

mod close;
mod link;
mod person;
mod refused;

use serde::{Deserialize, Serialize};

pub use close::{close_to, mark_from};
pub use link::mark_link;
pub use person::names_person;
pub use refused::Refused;

/// The most characters of a mark.
pub const LONGEST_MARK: usize = 60;
/// The most characters of an address with its marks.
pub const LONGEST_LINK: usize = 2000;
/// A longer address is not searched for marks, in bytes.
const LARGEST_READ: usize = 64 * 1024;

/// One of the five marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    /// The site, the list or the paper in which the link stands.
    Source,
    /// The kind of place.
    Medium,
    /// What the link belongs to.
    Campaign,
    /// Tells two links apart that are the same in all other marks.
    Content,
    /// The words of a search that led to an ad.
    Term,
}

impl Mark {
    /// The marks in the order in which they are written.
    pub const ALL: [Self; 5] = [
        Self::Source,
        Self::Medium,
        Self::Campaign,
        Self::Content,
        Self::Term,
    ];

    /// The name of the mark in an address.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Source => "utm_source",
            Self::Medium => "utm_medium",
            Self::Campaign => "utm_campaign",
            Self::Content => "utm_content",
            Self::Term => "utm_term",
        }
    }
}

/// The marks of one link.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    /// See [`Mark::Source`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// See [`Mark::Medium`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub medium: Option<String>,
    /// See [`Mark::Campaign`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<String>,
    /// See [`Mark::Content`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// See [`Mark::Term`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
}

impl Marks {
    /// One of the marks.
    pub fn get(&self, mark: Mark) -> Option<&str> {
        match mark {
            Mark::Source => self.source.as_deref(),
            Mark::Medium => self.medium.as_deref(),
            Mark::Campaign => self.campaign.as_deref(),
            Mark::Content => self.content.as_deref(),
            Mark::Term => self.term.as_deref(),
        }
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        Mark::ALL.iter().all(|mark| self.get(*mark).is_none())
    }

    /// The marks of an address, a whole one or only its path. Of a mark that stands twice the first counts. One that
    /// holds a person is left out, and one over 60 characters ends there.
    pub fn read(address: &str) -> Self {
        let mut marks = Self::default();
        if address.len() > LARGEST_READ {
            return marks;
        }
        for (name, value) in url::form_urlencoded::parse(link::query(address).as_bytes()) {
            let Some(mark) = mark_named(&name) else {
                continue;
            };
            let value = on_one_line(&value);
            if marks.get(mark).is_none() && !value.is_empty() && !names_person(&value) {
                let value: String = value.chars().take(LONGEST_MARK).collect();
                *marks.place(mark) = Some(value.trim_end().to_owned());
            }
        }
        marks
    }

    /// The same marks without space around them and without empty ones. Refused when one of them cannot be written.
    pub fn checked(&self) -> Result<Self, Refused> {
        let mut marks = Self::default();
        for mark in Mark::ALL {
            let value = on_one_line(self.get(mark).unwrap_or_default());
            if names_person(&value) {
                return Err(Refused::Person(mark));
            }
            if value.chars().count() > LONGEST_MARK {
                return Err(Refused::MarkTooLong(mark));
            }
            *marks.place(mark) = (!value.is_empty()).then_some(value);
        }
        Ok(marks)
    }

    const fn place(&mut self, mark: Mark) -> &mut Option<String> {
        match mark {
            Mark::Source => &mut self.source,
            Mark::Medium => &mut self.medium,
            Mark::Campaign => &mut self.campaign,
            Mark::Content => &mut self.content,
            Mark::Term => &mut self.term,
        }
    }
}

fn mark_named(name: &str) -> Option<Mark> {
    Mark::ALL
        .into_iter()
        .find(|mark| mark.name().eq_ignore_ascii_case(name.trim()))
}

fn on_one_line(text: &str) -> String {
    let words = text.split(|sign: char| sign.is_whitespace() || sign.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

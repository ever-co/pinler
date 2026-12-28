// SPDX-License-Identifier: Apache-2.0
//! Why a link gets no marks.

use crate::{LONGEST_LINK, LONGEST_MARK, Mark};

/// What is wrong with a link or a mark, in a sentence for the person who makes it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The mark holds a mail address, a number that stands for somebody, an id, or a field that is filled in for each
    /// person.
    #[error("A mark tells where a link stands, never who follows it.")]
    Person(Mark),
    /// The mark is too long.
    #[error("A mark has at most {LONGEST_MARK} characters.")]
    MarkTooLong(Mark),
    /// The address with its marks is too long.
    #[error("With its marks this address is longer than {LONGEST_LINK} characters.")]
    LinkTooLong,
    /// It is no web address, or one with a name or a password inside.
    #[error("This is no address of a page. It begins with https://.")]
    NoPage,
    /// Nobody can count who arrives there. It holds the first site of the project.
    #[error(
        "This link leads to another site, so nobody can count who arrives. Choose a page of {0}."
    )]
    NotYourSite(String),
}

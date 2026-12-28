// SPDX-License-Identifier: Apache-2.0
//! Why a mail is not written.

/// What is wrong with a mail. It repeats no address, no name and no text of it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// A name or the subject has a line break or another control character, begins an encoded word or is too long.
    #[error("{0} is not one short line of text")]
    Line(&'static str),
    /// It has a space, letters beyond ASCII, or no domain.
    #[error("{0} is no mail address in ASCII")]
    Address(&'static str),
    /// It has no brackets, a space, or no `@`.
    #[error("the message id is not written as <left@right>")]
    MessageId,
    /// A mail program could not read it.
    #[error("the date is before 1970 or after 9999")]
    Date,
    /// It is empty, too long, or has a sign that ends a name.
    #[error("a header has no name a mail can carry")]
    HeaderName,
    /// A second one would contradict the first.
    #[error("the header {0} is written from the mail itself")]
    WrittenHere(String),
    /// Mail programs read only one of them, and not all the same one.
    #[error("the header {0} stands twice")]
    Twice(String),
    /// It has a line break, letters beyond ASCII, or is too long.
    #[error("the value of the header {0} is not one short line of printable ASCII")]
    HeaderValue(String),
    /// Servers cut a mail at such a character.
    #[error("the text or the HTML holds a null character")]
    Null,
    /// Mail services refuse such a mail.
    #[error("text and HTML are over 1 MB together")]
    TooLarge,
    /// The builder refuses what passed all of our rules.
    #[error("the mail could not be written: {0}")]
    Unwritten(String),
}

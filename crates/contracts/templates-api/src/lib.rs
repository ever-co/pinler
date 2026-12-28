// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `templates`.
//!
//! - `templates.library@1` keeps the texts of a module that has some of its own, such as the confirmation of an
//!   audience. A saved version never changes, and it is sent only after a person said yes to it.
//! - `templates.render@1` makes the finished message of a version for each person, or names the fields that are missing.
//! - `templates.brand@1` says what a project looks like, who stands behind it and how it speaks.
//! - `templates.comparisons@1` holds two to four texts against each other: who gets which one, and which did better.
//!
//! A text is a list of blocks. Markdown is a second way to write the same blocks. The library `message-render` turns
//! one into the other and makes the [`FinishedMessage`]. Nothing else does, so no module hands its own HTML to a send.
//!
//! Lengths are counted in UTF-16 units, as a browser counts them.

mod block;
mod brand;
mod check;
mod comparisons;
mod event;
mod field;
mod filling;
mod finished;
mod kind;
mod library;
mod line;
mod look;
mod missing;
mod refusals;
mod render;
mod test_mail;
#[cfg(feature = "testing")]
pub mod testing;
mod text;
mod version;
mod voice;

pub use block::{
    Block, Blocks, BlocksForm, Content, HeadingSize, MAX_BLOCKS, MAX_PERSONAL, PersonalPlace,
    PictureId,
};
pub use brand::{
    AskBrand, AskVoice, Background, Brand, BrandId, BrandValues, FooterLink, TemplateBrand,
};
pub use comparisons::{
    Compared, ComparisonId, ComparisonStands, ComparisonState, Getter, Letter, MAX_COMPARISONS,
    MAX_PICKED, Measure, PickTexts, ReadComparisons, StartComparison, StopComparison, TellCounts,
    TemplateComparisons, TextCount,
};
pub use event::{BrandChanged, TemplateApproved};
pub use field::{FieldName, NoFieldName, WAY_OUT, WHERE_FROM};
pub use filling::{FieldValue, Filling, GivenLink, MAX_VALUES, VALUE_LENGTH};
pub use finished::{
    FinishedMessage, GoesTo, HTML_BYTES, MessageParts, NumberedLink, Part, TEXT_BYTES,
};
pub use kind::TemplateKind;
pub use library::{
    ApproveVersion, KEY_LENGTH, ListVersions, MAX_LISTED, SaveTemplate, TemplateLibrary,
};
pub use line::{
    Condition, Field, Line, LinkTo, MAX_DEPTH, Piece, QueryValue, Style, WhenEmpty, Words,
};
pub use look::{Colour, NAME_LENGTH, NoColour, OwnBrand};
pub use missing::{MissingField, WhyMissing, fields_missing};
pub use refusals::{
    check_template, checks_open, comparison_not_found, message_too_long, not_approved,
    other_purpose, template_not_found, unknown_field,
};
pub use render::{
    MAX_FILLINGS, MAX_READ, ReadVersions, Render, Rendered, RenderedAs, TemplateRender, Which,
};
pub use test_mail::TestMail;
pub use text::{
    BLOCK_LENGTH, MARKDOWN_LENGTH, MARKDOWN_LINE_LENGTH, PREVIEW_LENGTH, SUBJECT_LENGTH,
    TemplateText, Written,
};
pub use version::{SavedVersion, TemplateId, Version, VersionId, VersionState};
pub use voice::{FormOfAddress, Tone, UsualLength, Voice};

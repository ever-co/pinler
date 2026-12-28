// SPDX-License-Identifier: Apache-2.0
//! A text with everything that stands around it, and the message one person gets of it.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_approval_mark::mark;
use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_templates_api::{
    Block, Blocks, BrandValues, Content, Filling, FinishedMessage, HTML_BYTES, Line, LinkTo,
    MessageParts, MissingField, NumberedLink, PREVIEW_LENGTH, Part, PictureId, Piece,
    SUBJECT_LENGTH, TEXT_BYTES, TemplateText, VersionId, WAY_OUT, WhyMissing, Words,
    check_template,
};
use serde::Serialize;

use crate::direction::is_from_the_right;
use crate::fill::{NotFilled, Refused, WithValues, fill_with};
use crate::render::{Links, Look, Page, plain_text, put_together};
use crate::values::has_a_value;

/// Everything a reader gets, before the values of one person are in it.
#[derive(Debug, Clone, PartialEq)]
pub struct MailParts {
    /// The text.
    pub text: TemplateText,
    /// The language it is in.
    pub language: Option<Language>,
    /// What it is sent for.
    pub purpose: PurposeKind,
    /// The look, and who stands behind it.
    pub brand: BrandValues,
    /// The faces to try, the first one that a reader has. The last is a kind, such as `sans-serif`.
    pub faces: Vec<String>,
    /// The lines below the text, as [`footer`](crate::footer()) makes them.
    pub footer: Vec<Line>,
    /// The pictures of the text and the logos. More of them do no harm.
    pub pictures: BTreeMap<PictureId, Picture>,
}

/// A picture that is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Where a reader loads it.
    pub address: String,
    /// The fingerprint of its bytes.
    pub bytes: Fingerprint,
    /// How wide it is, in pixels.
    pub width: u32,
    /// How high it is, in pixels.
    pub height: u32,
}

/// A mail that can be made for each person.
#[derive(Debug, Clone)]
pub struct Mail {
    parts: MailParts,
    look: Look,
    mark: Fingerprint,
}

/// A mail to look at. It may lack what one that goes out needs, so all it makes is a [`Preview`].
#[derive(Debug, Clone)]
pub struct Draft(Mail);

/// Why somebody gets no message.
#[derive(Debug, Clone, PartialEq)]
pub enum NotReady {
    /// These fields have no words to show, and the text says nothing else for them. Or they keep the subject empty.
    Missing(Vec<MissingField>),
    /// With their values the message is longer than one may be.
    TooLong,
    /// Nobody can get this text as it is.
    Wrong(Problem),
}

/// A look at a mail before it is finished. Its text may still have gaps, such as no subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The subject, in one line.
    pub subject: String,
    /// What a mail program shows beside the subject.
    pub preview: String,
    /// The page.
    pub html: String,
    /// The plain text.
    pub text: String,
}

/// Light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// Dark letters on a light page.
    Light,
    /// Light letters on a dark page.
    Dark,
}

/// Everything a yes covers. A picture counts by its bytes, so the same picture at another address is the same text.
#[derive(Serialize)]
struct Reads<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'a Language>,
    purpose: PurposeKind,
    subject: &'a Line,
    preview: &'a Line,
    blocks: &'a Blocks,
    brand: Fingerprint,
    footer: &'a [Line],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pictures: BTreeMap<PictureId, &'a Fingerprint>,
}

impl Draft {
    /// Refused when a picture is not there.
    pub fn new(parts: MailParts) -> Result<Self, Problem> {
        Mail::with_mark(parts).map(Self)
    }

    /// What this person sees, see [`Mail::preview`].
    pub fn preview(
        &self,
        filling: &Filling,
        theme: Option<Theme>,
        address: impl Fn(u16, &NumberedLink) -> String,
    ) -> Result<Preview, NotFilled> {
        self.0.preview(filling, theme, address)
    }
}

impl Mail {
    /// Refused when a picture is not there, when nothing stands below the text for everybody, and when a mail to a list or a
    /// letter has no link there by which everybody can leave.
    pub fn new(parts: MailParts) -> Result<Self, Problem> {
        let needs_a_way_out = matches!(
            parts.purpose,
            PurposeKind::Marketing | PurposeKind::Outreach
        );
        let lacks = if needs_a_way_out && !has_a_way_out(&parts.footer) {
            Some("has no link to leave the list")
        } else if !says_something(&parts.footer) {
            Some("is empty. It has to say who writes")
        } else {
            None
        };
        if let Some(message) = lacks {
            return Err(check_template(vec![FieldProblem {
                path: "footer".to_owned(),
                message: message.to_owned(),
            }]));
        }
        Self::with_mark(parts)
    }

    fn with_mark(parts: MailParts) -> Result<Self, Problem> {
        let mut used = BTreeSet::from_iter([parts.brand.logo, parts.brand.logo_dark]);
        pictures_of(&parts.text.body.blocks, &mut used);
        let used = used.into_iter().flatten();
        let (mut pictures, mut gone) = (BTreeMap::new(), Vec::new());
        for id in used {
            match parts.pictures.get(&id) {
                Some(picture) => {
                    pictures.insert(id, &picture.bytes);
                }
                None => gone.push(FieldProblem {
                    path: format!("pictures.{id}"),
                    message: "is not there any more. Choose another picture.".to_owned(),
                }),
            }
        }
        if !gone.is_empty() {
            return Err(check_template(gone));
        }
        let mark_of_brand = mark(&parts.brand).map_err(|_| Problem::internal())?;
        let reads = Reads {
            language: parts.language.as_ref(),
            purpose: parts.purpose,
            subject: &parts.text.subject,
            preview: &parts.text.preview,
            blocks: &parts.text.body,
            brand: mark_of_brand,
            footer: &parts.footer,
            pictures,
        };
        let mark = mark(&reads).map_err(|_| Problem::internal())?;
        let look = Look::of(&parts.brand, &parts.faces);
        Ok(Self { parts, look, mark })
    }

    /// The mark of everything a reader gets. A person says yes to it, and one letter more anywhere gives another one.
    #[must_use]
    pub const fn mark(&self) -> &Fingerprint {
        &self.mark
    }

    /// The message for one person. The same values give the same bytes.
    pub fn finish(
        &self,
        filling: &Filling,
        version: Option<VersionId>,
    ) -> Result<FinishedMessage, NotReady> {
        let (made, refused) = self.made(filling, version, None)?;
        if is_too_long(&made) {
            return Err(NotReady::TooLong);
        }
        if made.subject.trim().is_empty() {
            let missing = self.fields_of_the_subject(filling, &refused);
            if !missing.is_empty() {
                return Err(NotReady::Missing(missing));
            }
        }
        FinishedMessage::from_parts(made).map_err(NotReady::Wrong)
    }

    /// What this person sees, in one theme whatever the screen is set to, or without one exactly what [`finish`](Self::finish)
    /// makes. `address` gives the address behind each link. A text that cannot be sent yet has a preview too, unless a field
    /// is missing or the words are longer than all of a message.
    pub fn preview(
        &self,
        filling: &Filling,
        theme: Option<Theme>,
        address: impl Fn(u16, &NumberedLink) -> String,
    ) -> Result<Preview, NotFilled> {
        let (made, _) = self.made(filling, None, theme)?;
        let with_links = |parts: &[Part], address: &dyn Fn(u16, &NumberedLink) -> String| {
            let words = parts.iter().map(|part| match part {
                Part::Ready(ready) => ready.clone(),
                Part::Link(number) => {
                    let link = usize::from(*number).checked_sub(1);
                    let link = link.and_then(|index| made.links.get(index));
                    link.map_or_else(String::new, |link| address(*number, link))
                }
            });
            words.collect::<String>()
        };
        Ok(Preview {
            html: with_links(&made.html, &|number, link| escaped(&address(number, link))),
            text: with_links(&made.text, &address),
            subject: made.subject,
            preview: made.preview,
        })
    }

    /// What keeps the subject empty for this person, field by field. The others still get theirs.
    fn fields_of_the_subject(&self, filling: &Filling, refused: &Refused) -> Vec<MissingField> {
        let subject = TemplateText {
            subject: self.parts.text.subject.clone(),
            preview: Line::new(),
            body: Blocks::new(Vec::new()),
        };
        let fields = subject.fields().into_iter().map(|field| {
            let why = match refused.get(&field) {
                Some(why) => *why,
                None if has_a_value(filling, &field) => WhyMissing::LeavesNoSubject,
                None => WhyMissing::Empty,
            };
            MissingField { field, why }
        });
        fields.collect()
    }

    fn made(
        &self,
        filling: &Filling,
        version: Option<VersionId>,
        theme: Option<Theme>,
    ) -> Result<(MessageParts, Refused), NotFilled> {
        let MailParts { text, footer, .. } = &self.parts;
        let from_the_right = is_from_the_right(self.parts.language.as_ref());
        let made = fill_with(text, footer, filling, from_the_right)?;
        let WithValues {
            text: filled,
            below: footer,
            refused,
        } = made;
        let mut links = Links::default();
        let page = Page::new(&self.parts, &self.look, theme, &mut links);
        let html = put_together(page, &filled, &footer);
        let text = plain_text(&filled, &footer, &mut links);
        let parts = MessageParts {
            subject: filled.subject,
            preview: filled.preview,
            text,
            html,
            links: links.all(),
            footer: self.parts.purpose,
            mark: self.mark.clone(),
            version,
            language: self.parts.language.clone(),
        };
        Ok((parts, refused))
    }
}

impl From<NotFilled> for NotReady {
    fn from(why: NotFilled) -> Self {
        match why {
            NotFilled::Missing(fields) => Self::Missing(fields),
            NotFilled::TooLong => Self::TooLong,
        }
    }
}

/// Whether there is a word below the text for everybody. A field is one: without its value nobody gets the message.
fn says_something(footer: &[Line]) -> bool {
    footer.iter().flatten().any(|piece| match piece {
        Piece::Words(words) => !words.text.trim().is_empty(),
        Piece::Field(_) => true,
        Piece::Break | Piece::When { .. } => false,
    })
}

/// Whether everybody gets a link to leave the list. One that shows only sometimes does not count, and neither does one
/// without words.
fn has_a_way_out(footer: &[Line]) -> bool {
    let is_way_out = |piece: &Piece| {
        let Piece::Words(Words { text, style }) = piece else {
            return false;
        };
        let leaves = matches!(&style.link, Some(LinkTo::Given(name)) if name.as_str() == WAY_OUT);
        leaves && !text.trim().is_empty()
    };
    footer.iter().flatten().any(is_way_out)
}

/// Whether one of the parts is longer than a message may have it.
fn is_too_long(parts: &MessageParts) -> bool {
    let is_longer = |line: &str, most| line.encode_utf16().count() > most;
    let bytes = |parts: &[Part]| {
        let ready = parts.iter().map(|part| match part {
            Part::Ready(ready) => ready.len(),
            Part::Link(_) => 0,
        });
        ready.sum::<usize>()
    };
    is_longer(&parts.subject, SUBJECT_LENGTH)
        || is_longer(&parts.preview, PREVIEW_LENGTH)
        || bytes(&parts.text) > TEXT_BYTES
        || bytes(&parts.html) > HTML_BYTES
}

/// An address for the attribute it stands in, as a finished message writes it.
fn escaped(address: &str) -> String {
    let address = address.replace('&', "&amp;").replace('"', "&quot;");
    address.replace('<', "&lt;").replace('>', "&gt;")
}

fn pictures_of(blocks: &[Block], found: &mut BTreeSet<Option<PictureId>>) {
    for block in blocks {
        match &block.content {
            Content::Picture { picture, .. } => {
                found.insert(Some(*picture));
            }
            Content::Columns { columns } => {
                for column in columns {
                    pictures_of(column, found);
                }
            }
            _ => {}
        }
    }
}

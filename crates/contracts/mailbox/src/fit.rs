// SPDX-License-Identifier: Apache-2.0
//! Brings a mail to the limits of the seam, for every plugin in the same way.

use crate::head::{Head, MAX_ANSWERED, MAX_RECIPIENTS};
use crate::mail::{
    ATTACHMENT_KIND_LENGTH, ATTACHMENT_NAME_LENGTH, ATTACHMENTS, Attachment, Content, IncomingMail,
    MailText, PART_BYTES, SUBJECT_LENGTH,
};

impl IncomingMail {
    /// The same mail within every limit. What is longer is cut.
    #[must_use]
    pub fn fitted(self) -> Self {
        let content = match self.content {
            Content::Text(text) => Content::Text(text.fitted()),
            report @ Content::Report(_) => report,
        };
        Self {
            head: self.head.fitted(),
            content,
        }
    }
}

impl Head {
    /// The same head with no more answered mails and recipients than it may name. The first ones stay, which are the
    /// nearest.
    #[must_use]
    pub fn fitted(mut self) -> Self {
        self.answers.truncate(MAX_ANSWERED);
        self.recipients.truncate(MAX_RECIPIENTS);
        self
    }
}

impl MailText {
    /// The same words, each as long as it may be. `cut` says whether something is missing.
    #[must_use]
    pub fn fitted(mut self) -> Self {
        let is_subject_cut = cut_to(&mut self.subject, SUBJECT_LENGTH);
        let is_text_cut = self.text.as_mut().is_some_and(cut_part);
        let is_html_cut = self.html.as_mut().is_some_and(cut_part);
        let has_too_many = self.attachments.len() > ATTACHMENTS;
        self.attachments.truncate(ATTACHMENTS);
        self.cut |= is_subject_cut || is_text_cut || is_html_cut || has_too_many;
        for attachment in &mut self.attachments {
            self.cut |= attachment.fit();
        }
        self
    }
}

impl Attachment {
    /// Cuts the name, and answers whether it was too long. A kind that is too long says nothing, so it goes.
    fn fit(&mut self) -> bool {
        self.kind = self.kind.take().and_then(|mut kind| {
            kind.make_ascii_lowercase();
            (kind.encode_utf16().count() <= ATTACHMENT_KIND_LENGTH).then_some(kind)
        });
        cut_to(&mut self.name, ATTACHMENT_NAME_LENGTH)
    }
}

/// Cuts a line to so many characters, and answers whether it was longer.
fn cut_to(line: &mut String, most: usize) -> bool {
    let mut length = 0;
    let first_over = line.char_indices().find(|(_, letter)| {
        length += letter.len_utf16();
        length > most
    });
    let Some((end, _)) = first_over else {
        return false;
    };
    line.truncate(end);
    true
}

fn cut_part(part: &mut String) -> bool {
    if part.len() <= PART_BYTES {
        return false;
    }
    part.truncate(part.floor_char_boundary(PART_BYTES));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(name: &str, kind: &str) -> Attachment {
        Attachment {
            name: name.to_owned(),
            bytes: 1,
            kind: Some(kind.to_owned()),
        }
    }

    #[test]
    fn what_fits_stays_as_it_is() {
        let edge = MailText {
            subject: "s".repeat(SUBJECT_LENGTH),
            text: Some("t".repeat(PART_BYTES)),
            ..MailText::default()
        };
        assert_eq!(edge.clone().fitted(), edge);
    }

    #[test]
    fn a_cut_never_splits_a_letter() {
        let long = MailText {
            subject: format!("s{}", "\u{1f4e8}".repeat(SUBJECT_LENGTH)),
            text: Some(format!("t{}", "é".repeat(PART_BYTES))),
            html: Some("h".repeat(PART_BYTES + 1)),
            ..MailText::default()
        };
        let fitted = long.fitted();
        assert_eq!(fitted.subject.encode_utf16().count(), SUBJECT_LENGTH - 1);
        assert_eq!(fitted.text.map(|part| part.len()), Some(PART_BYTES - 1));
        assert_eq!(fitted.html.map(|part| part.len()), Some(PART_BYTES));
        assert!(fitted.cut);
    }

    #[test]
    fn too_many_attachments_are_said_to_be_cut() {
        let many = MailText {
            attachments: vec![attachment("plan.pdf", "application/pdf"); ATTACHMENTS + 1],
            ..MailText::default()
        };
        let fitted = many.fitted();
        assert_eq!(fitted.attachments.len(), ATTACHMENTS);
        assert!(fitted.cut);
    }

    #[test]
    fn an_attachment_has_a_short_name_and_a_plain_kind() {
        let long = "x".repeat(ATTACHMENT_NAME_LENGTH + 1);
        let fitted = |one: Attachment| {
            let attachments = vec![one];
            let text = MailText {
                attachments,
                ..MailText::default()
            };
            let mut text = text.fitted();
            (text.attachments.remove(0), text.cut)
        };
        let (plan, is_cut) = fitted(attachment("plan.pdf", "Application/PDF"));
        assert_eq!(plan, attachment("plan.pdf", "application/pdf"));
        assert!(!is_cut);
        let (cut, is_cut) = fitted(attachment(&long, &long));
        assert_eq!(cut.name.len(), ATTACHMENT_NAME_LENGTH);
        assert_eq!(cut.kind, None);
        assert!(is_cut);
    }

    #[test]
    fn printing_a_mail_shows_none_of_its_words() {
        let text = MailText {
            subject: "SECRET".to_owned(),
            text: Some("SECRET".to_owned()),
            html: Some("SECRET".to_owned()),
            cut: false,
            attachments: vec![attachment("SECRET.pdf", "SECRET")],
        };
        let shown = format!("{text:?}");
        assert!(!shown.contains("SECRET"), "{shown}");
        assert!(shown.contains("bytes: 1"), "{shown}");
    }
}

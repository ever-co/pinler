// SPDX-License-Identifier: Apache-2.0
//! What a plugin has to hold to in its answers, as sentences for a test and for the module that asks.
//!
//! No sentence repeats an address or a word of a mail.

use crate::head::{AutomaticKind, Head, HeadsAsk, HeadsPage, MAX_ANSWERED, MAX_RECIPIENTS};
use crate::mail::{
    ATTACHMENT_KIND_LENGTH, ATTACHMENT_NAME_LENGTH, ATTACHMENTS, Attachment, Content, IncomingMail,
    MailText, PART_BYTES, SUBJECT_LENGTH,
};

/// What is wrong with a page of heads for this question.
#[must_use]
pub fn check_page(ask: &HeadsAsk, page: &HeadsPage) -> Vec<String> {
    let mut problems = Vec::new();
    if page.heads.len() > usize::from(ask.limit) {
        problems.push(format!(
            "a page of {} heads, asked for {}",
            page.heads.len(),
            ask.limit
        ));
    }
    problems.extend(page.heads.iter().flat_map(check_head));
    problems
}

/// What is wrong with a head.
#[must_use]
pub fn check_head(head: &Head) -> Vec<String> {
    let mut problems = Vec::new();
    if head.answers.len() > MAX_ANSWERED {
        problems.push(format!(
            "a head names more than {MAX_ANSWERED} answered mails"
        ));
    }
    if head.recipients.len() > MAX_RECIPIENTS {
        problems.push(format!(
            "a head names more than {MAX_RECIPIENTS} recipients"
        ));
    }
    let answers_itself = |number| head.answers.contains(number);
    if head.number.as_ref().is_some_and(answers_itself) {
        problems.push("a mail answers itself".to_owned());
    }
    problems
}

/// What is wrong with a mail.
#[must_use]
pub fn check_mail(mail: &IncomingMail) -> Vec<String> {
    let mut problems = check_head(&mail.head);
    let is_report = mail.head.automatic == Some(AutomaticKind::DeliveryReport);
    match &mail.content {
        Content::Report(_) if is_report => {}
        Content::Report(_) => problems.push("a report whose head does not say so".to_owned()),
        Content::Text(_) if is_report => {
            problems.push("a delivery report comes with its text".to_owned());
        }
        Content::Text(text) => problems.extend(check_text(text)),
    }
    problems
}

fn check_text(text: &MailText) -> Vec<String> {
    let mut problems = Vec::new();
    if text.subject.encode_utf16().count() > SUBJECT_LENGTH {
        problems.push(format!("a subject over {SUBJECT_LENGTH} characters"));
    }
    let mut parts = [&text.text, &text.html].into_iter().flatten();
    if parts.any(|part| part.len() > PART_BYTES) {
        problems.push(format!("a part over {PART_BYTES} bytes"));
    }
    if text.attachments.len() > ATTACHMENTS {
        problems.push(format!("more than {ATTACHMENTS} attachments"));
    }
    problems.extend(text.attachments.iter().filter_map(check_attachment));
    problems
}

fn check_attachment(attachment: &Attachment) -> Option<String> {
    if attachment.name.encode_utf16().count() > ATTACHMENT_NAME_LENGTH {
        return Some(format!(
            "the name of an attachment over {ATTACHMENT_NAME_LENGTH} characters"
        ));
    }
    let kind = attachment.kind.as_deref().unwrap_or_default();
    if kind.encode_utf16().count() > ATTACHMENT_KIND_LENGTH {
        return Some(format!(
            "the kind of an attachment over {ATTACHMENT_KIND_LENGTH} characters"
        ));
    }
    let is_small = !kind.chars().any(|letter| letter.is_ascii_uppercase());
    (!is_small).then(|| "the kind of an attachment in capital letters".to_owned())
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_api::{Address, MessageId};
    use time::OffsetDateTime;

    use super::*;
    use crate::describe::FolderRole;
    use crate::head::{MailKey, Place, SenderProof, StartAt};
    use crate::mail::DeliveryReport;

    fn number(of: usize) -> MessageId {
        MessageId::new(&of.to_string(), "example.com").expect("a number")
    }

    fn head() -> Head {
        Head {
            key: MailKey::new("1").expect("a key"),
            number: Some(number(0)),
            answers: Vec::new(),
            from: Address::parse("ada@example.com").ok(),
            recipients: Vec::new(),
            at: OffsetDateTime::UNIX_EPOCH,
            automatic: None,
            sender_proof: SenderProof::NotSaid,
        }
    }

    fn mail(text: MailText) -> IncomingMail {
        IncomingMail {
            head: head(),
            content: Content::Text(text),
        }
    }

    #[test]
    fn each_limit_of_a_head_holds_at_its_edge() {
        let recipient = Address::parse("ada@example.com").expect("an address");
        let at_the_edge = Head {
            answers: (1..=MAX_ANSWERED).map(number).collect(),
            recipients: vec![recipient.clone(); MAX_RECIPIENTS],
            ..head()
        };
        assert_eq!(check_head(&at_the_edge), [] as [&str; 0]);
        let over = Head {
            answers: (0..=MAX_ANSWERED).map(number).collect(),
            recipients: vec![recipient; MAX_RECIPIENTS + 1],
            ..head()
        };
        assert_eq!(check_head(&over).len(), 3);
    }

    #[test]
    fn each_limit_of_a_text_holds_at_its_edge() {
        let attachment = Attachment {
            name: "n".repeat(ATTACHMENT_NAME_LENGTH),
            bytes: 1,
            kind: Some("k".repeat(ATTACHMENT_KIND_LENGTH)),
        };
        let edge = MailText {
            subject: "s".repeat(SUBJECT_LENGTH),
            text: Some("t".repeat(PART_BYTES)),
            html: Some("h".repeat(PART_BYTES)),
            cut: true,
            attachments: vec![attachment.clone(); ATTACHMENTS],
        };
        assert_eq!(check_mail(&mail(edge)), [] as [&str; 0]);
        let over = MailText {
            subject: "s".repeat(SUBJECT_LENGTH + 1),
            text: None,
            html: Some("h".repeat(PART_BYTES + 1)),
            cut: false,
            attachments: vec![attachment.clone(); ATTACHMENTS + 1],
        };
        assert_eq!(check_mail(&mail(over)).len(), 3);
        for wrong in [
            Attachment {
                name: "n".repeat(ATTACHMENT_NAME_LENGTH + 1),
                ..attachment.clone()
            },
            Attachment {
                kind: Some("k".repeat(ATTACHMENT_KIND_LENGTH + 1)),
                ..attachment.clone()
            },
            Attachment {
                kind: Some("Application/pdf".to_owned()),
                ..attachment.clone()
            },
        ] {
            let text = MailText {
                attachments: vec![wrong],
                ..MailText::default()
            };
            assert_eq!(check_mail(&mail(text)).len(), 1);
        }
    }

    #[test]
    fn a_report_comes_without_the_text_of_the_returned_mail() {
        let report = Head {
            automatic: Some(AutomaticKind::DeliveryReport),
            ..head()
        };
        let nothing = DeliveryReport {
            returned: None,
            addresses: Vec::new(),
        };
        let good = IncomingMail {
            head: report.clone(),
            content: Content::Report(nothing.clone()),
        };
        assert_eq!(check_mail(&good), [] as [&str; 0]);
        let with_text = IncomingMail {
            head: report,
            content: Content::Text(MailText::default()),
        };
        assert_eq!(check_mail(&with_text).len(), 1);
        let not_said = IncomingMail {
            head: head(),
            content: Content::Report(nothing),
        };
        assert_eq!(check_mail(&not_said).len(), 1);
    }

    #[test]
    fn a_page_keeps_its_limit_whatever_the_times_of_its_mails() {
        let later = Head {
            at: OffsetDateTime::UNIX_EPOCH + time::Duration::SECOND,
            ..head()
        };
        let ask = |limit| HeadsAsk {
            folder: FolderRole::Inbox,
            start: StartAt::Time {
                at: OffsetDateTime::UNIX_EPOCH,
            },
            limit,
        };
        let page = |heads| HeadsPage {
            heads,
            place: Place::new("2").expect("a place"),
            more: false,
        };
        let in_order = page(vec![head(), later.clone()]);
        assert_eq!(check_page(&ask(2), &in_order), [] as [&str; 0]);
        assert_eq!(check_page(&ask(1), &in_order).len(), 1);
        let moved_in = page(vec![later, head()]);
        assert_eq!(check_page(&ask(2), &moved_in), [] as [&str; 0]);
    }
}

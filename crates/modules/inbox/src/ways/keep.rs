// SPDX-License-Identifier: Apache-2.0
//! Writes a mail that is ours into its conversation, whichever way it came.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_db::TenantTxn;
use ever_pinler_delivery_api::FoundMessage;
use ever_pinler_inbox_api::{ConversationId, OpenConversation, TITLE_LENGTH};
use ever_pinler_mailbox_api::{Head, MailText};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_reply_text::html_to_text;
use sea_orm::prelude::Uuid;
use time::Duration;

use super::decide::Belongs;
use super::handed::{begin, put_mail};
use super::save::{Came, NewMessage, Wrote, save};
use super::{Key, OurMail, Said};
use crate::halt::Halt;
use crate::persons::Persons;
use crate::store::conversations::hold;
use crate::store::messages::{self, KeptWords};
use crate::tables::conversation;
use crate::tables::kinds::Way;
use crate::tables::words::Words;

/// How many mails of a day keep their words in one conversation. Two programs that answer each other write more, and
/// nobody reads those.
const WORDS_IN_A_CONVERSATION: u64 = 50;
/// How many mails of a day from one address keep their words in a project.
const WORDS_FROM_AN_ADDRESS: u64 = 200;

/// A mail somebody wrote to us.
#[derive(Debug)]
pub(crate) struct Arrived {
    pub(crate) head: Head,
    pub(crate) said: Said,
    pub(crate) way: Way,
    /// Where it was read.
    pub(crate) mailbox: Uuid,
    pub(crate) was_spam: bool,
    /// What whoever brought it calls it. A mail with a number of its own is known by that too.
    pub(crate) key: Option<Key>,
}

/// What became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// It is in its conversation now.
    New,
    /// It was there already.
    Before,
    /// It belongs nowhere any more, because the person was erased since it was found.
    Nowhere,
}

/// What a mail says, as it is kept. Reading a large page takes a while, so this happens before the transaction and beside
/// everything else the server does.
pub(crate) async fn read_words(text: MailText) -> Answer<Said> {
    let (subject, attachments) = (text.subject.clone(), text.attachments.clone());
    let read = tokio::task::spawn_blocking(move || {
        let plain = text.text.as_deref();
        // Some programs send a page with an empty text beside it.
        let plain = plain.filter(|words| !words.trim().is_empty());
        let page = || text.html.as_deref().map(html_to_text);
        let words = plain.map(str::to_owned).or_else(page).unwrap_or_default();
        Said::mail(&text.subject, &words, text.cut, text.attachments)
    });
    match read.await {
        Ok(said) => Ok(said),
        // Brought again it would stop here again. So it is kept without its text, and says that something is missing.
        Err(error) if error.is_panic() => Ok(Said::mail(&subject, "", true, attachments)),
        Err(_) => Err(CallError::retry("not_read", "the server is about to stop")),
    }
}

/// Writes the answer into its conversation, once, whoever else brings it at the same moment.
pub(crate) async fn keep(
    persons: Persons<'_>,
    arrived: Arrived,
    belongs: Belongs,
) -> Result<Kept, Halt> {
    let (cx, txn) = (persons.cx, persons.txn);
    let found = match belongs {
        Belongs::Here {
            project,
            conversation,
            answers,
        } => {
            let place = hold(txn, project, ConversationId(conversation)).await?;
            place.map(|place| (place, answers))
        }
        Belongs::ToMail(found) => {
            let answers = OurMail::from(&found.mail);
            let place = hold_of(persons, *found).await?;
            place.map(|place| (place, Some(answers)))
        }
        Belongs::NotKnownYet | Belongs::Nowhere => None,
    };
    let Some((place, answers)) = found else {
        return Ok(Kept::Nowhere);
    };
    let writer = match &arrived.head.from {
        Some(from) => {
            let project = ProjectId(place.project_id);
            persons.with_address(project, from).await?
        }
        None => None,
    };
    let ids = writer.map_or_else(Vec::new, |writer| writer.ids);
    if is_there(txn, &arrived, &place, answers.is_some(), &ids).await? {
        return Ok(Kept::Before);
    }
    let writer = ids.first().copied();
    let came = came(persons, &arrived, &place, writer).await?;
    let said = (!came.left_out).then_some(arrived.said);
    let new = NewMessage {
        wrote: Wrote::They {
            number: arrived.head.number,
            answers,
            automatic: arrived.head.automatic.map(Into::into),
            noted_by: None,
            came: Some(came),
        },
        way: arrived.way,
        at: arrived.head.at,
        said,
        key: arrived.key,
    };
    save(cx, txn, place, new).await?;
    Ok(Kept::New)
}

/// Whether this mail is here already. One that names no mail of ours is looked for in every conversation of its writer: when
/// it came another way before, another one may have been the one they went on in.
async fn is_there(
    txn: &TenantTxn,
    arrived: &Arrived,
    place: &conversation::Model,
    names_a_mail: bool,
    writer: &[ContactId],
) -> Result<bool, Halt> {
    if let Some(number) = &arrived.head.number {
        if messages::has_number(txn, place.id, number).await? {
            return Ok(true);
        }
        let project = ProjectId(place.project_id);
        if !names_a_mail && messages::has_theirs(txn, project, writer, number).await? {
            return Ok(true);
        }
    }
    match &arrived.key {
        Some(key) => Ok(key.known(txn).await?.is_some()),
        None => Ok(false),
    }
}

/// How it came: who wrote it, and whether so many came today that its words are left out.
async fn came(
    persons: Persons<'_>,
    arrived: &Arrived,
    place: &conversation::Model,
    writer: Option<ContactId>,
) -> Result<Came, Halt> {
    let project = ProjectId(place.project_id);
    let from = arrived.head.from.as_ref();
    let written_from = from.map(|from| Words(from.as_str().to_owned()));
    let since = persons.cx.now() - Duration::DAY;
    let here = KeptWords::Here(place.id);
    let mut left_out =
        messages::kept_words(persons.txn, here, since).await? >= WORDS_IN_A_CONVERSATION;
    if let (Some(from), false) = (&written_from, left_out) {
        let theirs = KeptWords::From(project, from);
        left_out = messages::kept_words(persons.txn, theirs, since).await? >= WORDS_FROM_AN_ADDRESS;
    }
    Ok(Came {
        mailbox: arrived.mailbox,
        was_spam: arrived.was_spam,
        written_from,
        writer,
        proof: arrived.head.sender_proof.into(),
        left_out,
    })
}

/// Holds the conversation a mail of ours belongs to, which begins with this answer when it is not here.
async fn hold_of(
    persons: Persons<'_>,
    found: FoundMessage,
) -> Result<Option<conversation::Model>, Halt> {
    let (cx, txn) = (persons.cx, persons.txn);
    let Some(contact) = found.contact else {
        return Ok(None);
    };
    if let Some(id) = found.conversation
        && let Some(held) = hold(txn, found.project, id).await?
    {
        let held = put_mail(cx, txn, held, found.mail, found.text.as_deref()).await?;
        return Ok(Some(held));
    }
    if !persons.is_there(found.project, contact).await? {
        return Ok(None);
    }
    let asked = OpenConversation {
        project: found.project,
        contact,
        record: found.record,
        title: title_of(&found.subject),
        sent: found.mail,
        text: found.text,
    };
    Ok(Some(begin(cx, txn, asked).await?))
}

/// A subject as one line for the list.
fn title_of(subject: &str) -> String {
    let words = subject.split(|sign: char| sign.is_whitespace() || sign.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let line: String = words.join(" ").chars().take(TITLE_LENGTH).collect();
    if line.is_empty() {
        return "No subject".to_owned();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_becomes_one_line() {
        assert_eq!(title_of(" Spring\r\n\tis\u{7} here "), "Spring is here");
        assert_eq!(title_of("\r\n"), "No subject");
        assert_eq!(title_of(&"é".repeat(400)).chars().count(), TITLE_LENGTH);
    }

    #[tokio::test]
    async fn a_page_counts_where_the_text_beside_it_is_empty() {
        let mail = |text: Option<&str>| MailText {
            text: text.map(str::to_owned),
            html: Some("<p>Tell me more.</p>".to_owned()),
            ..MailText::default()
        };
        for text in [None, Some(""), Some(" \r\n\t")] {
            let said = read_words(mail(text)).await.expect("its words");
            assert_eq!(said.text.0.trim(), "Tell me more.", "{text:?}");
        }
        let said = read_words(mail(Some("Yes."))).await.expect("its words");
        assert_eq!(said.text.0, "Yes.");
    }
}

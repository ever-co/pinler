// SPDX-License-Identifier: Apache-2.0
//! Who wrote a mail and through what it came: what is kept of it, what it takes back, and when its words are left out.

use ever_pinler_inbox_api::{AnswerClass as Class, never_again};
use ever_pinler_mail_api::Address;
use ever_pinler_mailbox_api::Attachment;
use ever_pinler_people_api::MergeContacts;
use sea_orm::QueryOrder as _;

use super::*;
use crate::tables::{conversation, key, kinds};

impl Desk {
    pub(super) async fn knows(&self, address: &str) -> ContactId {
        let bench = &self.bench;
        bench.add_person(&self.acme, self.project, address).await
    }

    /// A letter to somebody about a record of its own.
    pub(super) fn letter_to(
        &self,
        contact: ContactId,
        record: u128,
        mail: u128,
    ) -> OpenConversation {
        let letter = self.letter(mail);
        let about = &letter.record;
        OpenConversation {
            contact,
            record: RecordRef::new(
                about.module.clone(),
                about.kind.clone(),
                Uuid::from_u128(record),
            ),
            ..letter
        }
    }

    pub(super) async fn takes(&self, name: &str, mail: IncomingMail) {
        assert_eq!(self.take_in(name, mail).await, Ok(TakenIn::Taken), "{name}");
    }

    /// The messages somebody wrote to us, in the order they came.
    pub(super) async fn theirs(&self) -> Vec<message::Model> {
        use message::Column as C;
        let txn = begin(&self.bench.db, self.acme.id).await;
        let found = message::Entity::find()
            .filter(C::WorkspaceId.eq(self.acme.id.uuid()))
            .filter(C::Direction.eq(kinds::Direction::Theirs))
            .order_by_asc(C::TakenAt)
            .order_by_asc(C::Id)
            .all(txn.conn())
            .await;
        txn.commit().await.expect("read");
        found.expect("messages")
    }

    async fn says_never_again(&self, conversation: ConversationId) {
        let word = self.messages(conversation).await.pop().expect("a message");
        let class = Class::NeverAgain;
        let sorted = Sorted { class, sure: true };
        self.bench.sort(&self.acme, word.id, sorted).await;
    }

    async fn proof(&self, conversation: ConversationId) -> Result<ReplyProof, Problem> {
        let asked = AskReplyProof {
            project: self.project,
            conversation,
        };
        let service = self.bench.inbox();
        let proof = service.reply_proof(&call_in(&self.acme), asked).await;
        proof.expect("an answer")
    }

    async fn one_is_the_other(&self, stays: ContactId, goes: ContactId) {
        let transaction = FakeTransaction::begin();
        let wanted = MergeContacts {
            project: self.project,
            stays,
            goes,
            actor: Actor::LocalOwner,
        };
        let call = call_in(&self.acme);
        let merged = self.bench.people.merge(&call, &transaction, wanted);
        merged.await.expect("an answer").expect("one person");
        transaction.keep();
    }

    fn now(&self) -> OffsetDateTime {
        self.bench.host.context(&InboxModule).now()
    }

    fn wait(&self, time: Duration) {
        self.bench.host.clock().advance(time);
    }

    async fn conversation(&self, id: ConversationId) -> conversation::Model {
        let txn = begin(&self.bench.db, self.acme.id).await;
        let found = conversations::by_ids(&txn, Some(self.project), [id.uuid()]).await;
        txn.commit().await.expect("read");
        found.expect("an answer").pop().expect("a conversation")
    }
}

/// An answer to the letter with this number, with a number of its own.
pub(super) fn from(address: &str, letter: u128, name: &str) -> IncomingMail {
    let mut mail = answer(MessageId::new(&format!("letter-{letter}"), "example.com").ok());
    mail.head.from = Address::parse(address).ok();
    mail.head.number = MessageId::new(name, "example.com").ok();
    mail
}

fn proven(mut mail: IncomingMail) -> IncomingMail {
    mail.head.sender_proof = SenderProof::Proven;
    mail
}

#[tokio::test]
async fn a_mail_keeps_who_wrote_it_and_what_hangs_on_it() {
    let desk = Desk::new().await;
    desk.open(desk.letter(1)).await;
    let mut mail = proven(from("ada@example.com", 1, "ada-1"));
    if let Content::Text(text) = &mut mail.content {
        text.attachments = vec![Attachment {
            name: "plan.pdf".to_owned(),
            bytes: 2_000,
            kind: Some("application/pdf".to_owned()),
        }];
    }
    desk.takes("mail-1", mail).await;
    desk.takes("mail-2", from("zoe@example.com", 1, "zoe-1"))
        .await;

    let theirs = desk.theirs().await;
    let [hers, of_a_stranger] = &theirs[..] else {
        panic!("two mails: {}", theirs.len());
    };
    assert_eq!(hers.writer_id, Some(desk.ada.uuid()));
    assert_eq!(hers.sender_proof, Some(kinds::SenderProof::Proven));
    let address = hers.written_from.as_ref().map(|words| words.0.as_str());
    assert_eq!(address, Some("ada@example.com"));
    assert!(hers.mailbox_id.is_some() && !hers.was_spam && !hers.left_out);
    assert_eq!(of_a_stranger.writer_id, None, "the project knows no Zoe");
    assert_eq!(of_a_stranger.contact_id, desk.ada.uuid());
    let proof = kinds::SenderProof::NotSaid;
    assert_eq!(of_a_stranger.sender_proof, Some(proof));

    let txn = begin(&desk.bench.db, desk.acme.id).await;
    let id = hers.id;
    let kept = text::Entity::find_by_id((desk.acme.id.uuid(), id));
    let kept = kept.one(txn.conn()).await.expect("an answer");
    let files = kept.expect("a text").attachments.expect("a file").0;
    let kind = files[0].kind.as_deref();
    assert_eq!(
        (files[0].name.as_str(), files[0].bytes),
        ("plan.pdf", 2_000)
    );
    assert_eq!(kind, Some("application/pdf"));
}

/// Ada wrote from two addresses, and each was a person until somebody here saw that both are her.
#[tokio::test]
async fn two_who_became_one_are_asked_about_as_one() {
    let desk = Desk::new().await;
    let at_home = desk.knows("ada@home.example").await;
    let mut letter = desk.letter_to(desk.ada, 7, 1);
    letter.sent.at = TEST_NOW + Duration::SECOND;
    let first = desk.open(letter).await.id;
    let second = desk.open(desk.letter_to(at_home, 8, 2)).await.id;
    desk.takes("mail-1", from("ada@example.com", 1, "ada-1"))
        .await;
    desk.takes("mail-2", from("ada@home.example", 2, "ada-2"))
        .await;
    desk.says_never_again(second).await;
    let proof = desk.proof(first).await.expect("another person");

    desk.one_is_the_other(desk.ada, at_home).await;
    assert_eq!(desk.proof(first).await, Err(never_again()));
    let held = StillHold {
        proofs: vec![proof],
    };
    let service = desk.bench.inbox();
    let ended = service.still_holds(&call_in(&desk.acme), held).await;
    assert_eq!(ended, Ok(vec![Some(NoReply::NeverAgain)]));

    // She names no mail, so she goes on where we wrote last. It is her own mail, so it takes her word back.
    let mut mail = proven(from("ada@example.com", 1, "ada-3"));
    mail.head.answers = Vec::new();
    mail.head.at = TEST_NOW + Duration::MINUTE;
    desk.takes("mail-3", mail.clone()).await;
    desk.takes("another-way", mail).await;
    assert_eq!(desk.messages(first).await.len(), 3, "it is there once");
    assert_eq!(desk.messages(second).await.len(), 2);
    assert!(desk.proof(first).await.is_ok(), "her own mail");
}

#[tokio::test]
async fn a_date_in_a_mail_is_not_believed() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    desk.takes("mail-1", proven(from("ada@example.com", 1, "ada-1")))
        .await;
    desk.wait(Duration::HOUR);
    let mut mail = from("ada@example.com", 1, "ada-2");
    mail.head.at = desk.now() + Duration::days(30);
    desk.takes("mail-2", mail).await;
    let messages = desk.messages(id).await;
    assert_eq!(messages[2].at, desk.now(), "nobody writes tomorrow");
    desk.says_never_again(id).await;
    assert_eq!(desk.proof(id).await, Err(never_again()));
}

/// Her clock stands at another year. What she wrote before is no word she said since.
#[tokio::test]
async fn an_older_mail_with_a_later_date_takes_nothing_back() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    desk.takes("mail-1", proven(from("ada@example.com", 1, "ada-1")))
        .await;
    desk.wait(Duration::HOUR);
    let mut mail = proven(from("ada@example.com", 1, "ada-2"));
    mail.head.at = TEST_NOW - Duration::days(9_000);
    desk.takes("mail-2", mail).await;
    let never = desk.theirs().await.pop().expect("her mail").id;
    let class = Class::NeverAgain;
    let sorted = Sorted { class, sure: true };
    desk.bench
        .sort(&desk.acme, ThreadMessageId(never), sorted)
        .await;
    assert_eq!(desk.proof(id).await, Err(never_again()));
}

#[tokio::test]
async fn only_a_mailbox_that_is_read_hands_over_mails() {
    let desk = Desk::new().await;
    desk.open(desk.letter(1)).await;
    let states = [
        (MailboxState::Paused, TakenIn::NotOurs),
        (MailboxState::Stopped, TakenIn::NotOurs),
        (MailboxState::NoAnswer, TakenIn::Taken),
        (MailboxState::Works, TakenIn::Taken),
        (MailboxState::Removed, TakenIn::NotOurs),
    ];
    for (place, (state, expected)) in states.into_iter().enumerate() {
        desk.bench.set_state(&desk.acme, desk.account, state).await;
        let name = format!("mail-{place}");
        let taken = desk.take_in(&name, from("ada@example.com", 1, &name)).await;
        assert_eq!(taken, Ok(expected), "{state:?}");
    }
}

#[tokio::test]
async fn a_key_that_does_not_open_stops_no_mail() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    let asked = AskReplyAddresses {
        project: desk.project,
        sender: desk.sender,
        messages: vec![SentMessageId(Uuid::from_u128(1))],
    };
    let service = desk.bench.inbox();
    let signed = service.reply_addresses(&call_in(&desk.acme), asked).await;
    let signed = signed.expect("an answer").remove(0).expect("an address");
    let to_us = |letter: Option<&str>, name: &str| {
        let mut mail = from("zoe@example.com", 1, name);
        mail.head.recipients = vec![signed.clone()];
        let letter = letter.map(|number| MessageId::new(number, "example.com").expect("a number"));
        mail.head.answers = letter.into_iter().collect();
        mail
    };
    desk.takes("mail-1", to_us(None, "zoe-1")).await;

    let txn = begin(&desk.bench.db, desk.acme.id).await;
    let broken = key::Entity::update_many()
        .col_expr(key::Column::Sealed, Expr::value(vec![7_u8; 60]))
        .filter(key::Column::WorkspaceId.eq(desk.acme.id.uuid()))
        .exec(txn.conn())
        .await;
    assert_eq!(broken.expect("an answer").rows_affected, 1);
    txn.commit().await.expect("kept");
    let taken = desk.take_in("mail-2", to_us(None, "zoe-2")).await;
    assert_eq!(taken, Ok(TakenIn::NotOurs), "nobody can read the sign");
    desk.takes("mail-3", to_us(Some("letter-1"), "zoe-3")).await;
    assert_eq!(desk.messages(id).await.len(), 3);
}

#[tokio::test]
async fn a_flood_in_a_conversation_leaves_no_words_behind() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    let brings = async |names: std::ops::RangeInclusive<u32>| {
        for name in names {
            let name = format!("mail-{name}");
            // Every mail comes from another address, so only the conversation fills up.
            let from = from(&format!("{name}@example.com"), 1, &name);
            desk.takes(&name, from).await;
        }
    };
    brings(1..=50).await;
    let with_words = desk.bench.counts(desk.acme.id).await;
    assert_eq!(with_words, (51, 50, 0));
    assert_eq!(desk.conversation(id).await.flooded_at, None);

    brings(51..=51).await;
    let told = desk.conversation(id).await.flooded_at;
    assert_eq!(told, Some(desk.now()));
    desk.wait(Duration::HOUR);
    brings(52..=52).await;
    assert_eq!(desk.conversation(id).await.flooded_at, told, "told once");
    assert_eq!(desk.bench.counts(desk.acme.id).await, (53, 50, 0));
    assert_eq!(desk.bench.events().len(), 50, "nobody else is told");
    let theirs = desk.theirs().await;
    let left_out = theirs.iter().filter(|one| one.left_out).count();
    assert_eq!(left_out, 2);
    let messages = desk.messages(id).await;
    assert_eq!(messages.last().and_then(|one| one.text.clone()), None);

    desk.wait(Duration::DAY);
    brings(53..=53).await;
    let (_, texts, _) = desk.bench.counts(desk.acme.id).await;
    assert_eq!(texts, 51, "the next day somebody reads again");
}

#[tokio::test]
async fn one_address_does_not_fill_a_project() {
    let desk = Desk::new().await;
    for letter in 1..=5 {
        desk.open(desk.letter_to(desk.ada, letter, letter)).await;
    }
    for mail in 0..200 {
        let name = format!("mail-{mail}");
        desk.takes(&name, from("ada@example.com", 1 + mail / 50, &name))
            .await;
    }
    desk.takes("one-more", from("ada@example.com", 5, "one-more"))
        .await;
    desk.takes("of-zoe", from("zoe@example.com", 5, "of-zoe"))
        .await;
    let theirs = desk.theirs().await;
    let left_out: Vec<bool> = theirs.iter().skip(200).map(|one| one.left_out).collect();
    assert_eq!(left_out.iter().filter(|out| **out).count(), 1);
    let (_, texts, _) = desk.bench.counts(desk.acme.id).await;
    assert_eq!(texts, 201);
}

// SPDX-License-Identifier: Apache-2.0
//! The made-up mailbox by itself: its file, and the order of what lies in it.

use ever_pinler_core::contract::Failure;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::*;
use crate::{AutomaticKind, Content, MailText, SenderProof};

fn mail(key: &str, minutes: i64) -> IncomingMail {
    IncomingMail {
        head: Head {
            key: MailKey::new(key).expect("a key"),
            number: None,
            answers: Vec::new(),
            from: Address::parse("bo@example.com").ok(),
            recipients: Vec::new(),
            at: TEST_NOW + Duration::minutes(minutes),
            automatic: None,
            sender_proof: SenderProof::NotSaid,
        },
        content: Content::Text(MailText::default()),
    }
}

fn file(folders: &Value) -> Result<MailboxFile, FileProblem> {
    let text = json!({ "address": "news@example.com", "folders": folders }).to_string();
    MailboxFile::parse(&text)
}

fn folder(mails: &[IncomingMail]) -> Value {
    json!({ "role": "inbox", "name": "Inbox", "mails": mails })
}

fn empty() -> FakeMailbox {
    FakeMailbox::new(Address::parse("news@example.com").expect("an address"))
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

async fn keys_from(mailbox: &FakeMailbox, start: StartAt) -> (Vec<String>, Place) {
    let ask = HeadsAsk {
        folder: FolderRole::Inbox,
        start,
        limit: 10,
    };
    let page = mailbox.heads(&call(), ask).await.expect("a page");
    let key = |head: &Head| head.key.as_str().to_owned();
    (page.heads.iter().map(key).collect(), page.place)
}

#[tokio::test]
async fn a_file_opens_with_its_mails_in_the_order_they_arrived() {
    let written = file(&json!([folder(&[mail("late", 9), mail("early", 1)])]));
    let mailbox = FakeMailbox::from_file(written.expect("a mailbox"));
    let start = StartAt::Time { at: TEST_NOW };
    let (keys, _) = keys_from(&mailbox, start).await;
    assert_eq!(keys, ["early", "late"]);
    let found = mailbox.check(&call(), Nothing {}).await.expect("folders");
    assert_eq!(found.address.as_str(), "news@example.com");
    assert_eq!(found.folders.len(), 1);
}

#[test]
fn a_file_that_contradicts_itself_is_refused_with_its_place() {
    let twice = file(&json!([folder(&[]), folder(&[])]));
    let inbox = FolderRole::Inbox;
    assert!(matches!(twice, Err(FileProblem::FolderTwice(role)) if role == inbox));
    let one_key = file(&json!([folder(&[mail("1", 0), mail("1", 1)])]));
    assert!(matches!(one_key, Err(FileProblem::KeyTwice(_, key)) if key == "1"));
    let mut report = mail("7", 0);
    report.head.automatic = Some(AutomaticKind::DeliveryReport);
    let with_words = file(&json!([folder(&[report])]));
    assert!(matches!(with_words, Err(FileProblem::Contradiction(key, _)) if key == "7"));
    let unreadable = MailboxFile::parse("{");
    assert!(matches!(unreadable, Err(FileProblem::Unreadable(_))));
}

#[tokio::test]
async fn a_mail_with_an_older_time_still_comes_after_the_last_one() {
    let mailbox = empty();
    mailbox.put(FolderRole::Inbox, mail("1", 5));
    let (_, place) = keys_from(&mailbox, StartAt::Time { at: TEST_NOW }).await;
    mailbox.put(FolderRole::Inbox, mail("2", 0));
    let (keys, _) = keys_from(&mailbox, StartAt::Place(place)).await;
    assert_eq!(keys, ["2"]);
    let heads = mailbox.heads_in(FolderRole::Inbox);
    assert!(heads[1].at < heads[0].at, "it keeps its time");
}

#[tokio::test]
async fn a_mailbox_that_loses_its_places_gives_every_mail_another_key() {
    let mailbox = empty();
    mailbox.put(FolderRole::Inbox, mail("1", 0));
    mailbox.put(FolderRole::Inbox, mail("2", 1));
    let start = StartAt::Time { at: TEST_NOW };
    let (_, place) = keys_from(&mailbox, start.clone()).await;
    mailbox.lose_places();
    let ask = HeadsAsk {
        folder: FolderRole::Inbox,
        start: StartAt::Place(place),
        limit: 10,
    };
    let error = mailbox.heads(&call(), ask).await.expect_err("no place");
    assert_eq!(error.code, "cursor_lost");
    let (keys, _) = keys_from(&mailbox, start).await;
    assert_eq!(keys, ["2-1", "2-2"]);
    let read = |keys: &[&str]| ReadAsk {
        folder: FolderRole::Inbox,
        mails: keys
            .iter()
            .map(|key| MailKey::new(*key).expect("a key"))
            .collect(),
    };
    let old = mailbox.read(&call(), read(&["1", "2"])).await;
    let gone = vec![ReadMail::MailGone, ReadMail::MailGone];
    assert_eq!(old, Ok(gone), "an old key finds nothing");
    let new = mailbox.read(&call(), read(&["2-1"])).await;
    assert!(matches!(new.as_deref(), Ok([ReadMail::Mail(_)])));
}

#[tokio::test]
async fn it_reads_as_many_at_once_as_it_says() {
    let mailbox = empty();
    let keys = |count: u8| (0..count).map(|of| MailKey::new(of.to_string()).expect("a key"));
    let ask = |count| ReadAsk {
        folder: FolderRole::Inbox,
        mails: keys(count).collect(),
    };
    let read = mailbox.read(&call(), ask(MAILS_AT_ONCE)).await;
    assert_eq!(read.expect("all of them").len(), usize::from(MAILS_AT_ONCE));
    let read = mailbox.read(&call(), ask(MAILS_AT_ONCE + 1)).await;
    assert_eq!(read.expect_err("one too many").code, "too_many");
}

#[tokio::test]
async fn a_folder_it_does_not_name_is_no_folder() {
    let mailbox = empty();
    mailbox.set_description(MailboxDescription {
        folders: vec![FolderRole::Inbox],
        ..able()
    });
    let ask = HeadsAsk {
        folder: FolderRole::Sent,
        start: StartAt::Time { at: TEST_NOW },
        limit: 10,
    };
    let error = mailbox.heads(&call(), ask).await.expect_err("no folder");
    assert_eq!(error.code, "folder_gone");
    assert_eq!(error.kind, Failure::Halt);
    let found = mailbox.check(&call(), Nothing {}).await.expect("folders");
    assert_eq!(found.folders.len(), 1);
}

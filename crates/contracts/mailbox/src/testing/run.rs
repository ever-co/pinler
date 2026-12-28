// SPDX-License-Identifier: Apache-2.0
//! One run of the suite against a mailbox, and what its cases share.

use std::fmt::Debug;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_plugin_api::testing::forms::Form;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde::Serialize;
use time::{Duration, OffsetDateTime};

use super::bench::{AnswersIn, Bench, ProvenBy, Says, Words, Written};
use crate::{
    FolderRole, Head, HeadsAsk, HeadsPage, IncomingMail, MailKey, Mailbox, MailboxDescription,
    MailboxFound, ReadAsk, ReadMail, StartAt, check_mail, check_page,
};

/// Who writes the mails of the suite.
pub(super) const FROM: &str = "bo.larsen@example.com";

/// More pages than any case of the suite needs.
const PAGES: usize = 60;

/// One run of the suite.
pub(super) struct Run<'a> {
    pub(super) bench: &'a dyn Bench,
    pub(super) can: MailboxDescription,
    pub(super) form: Form,
    pub(super) mailbox: Arc<dyn Mailbox>,
    /// How many minutes passed. The mails of both forms lie in one mailbox, so the time goes on from one to the other.
    pub(super) minutes: &'a Mutex<i64>,
}

pub(super) fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

impl Run<'_> {
    /// A minute after everything that arrived so far.
    fn later(&self) -> (i64, OffsetDateTime) {
        let mut minutes = self.minutes.lock().unwrap_or_else(PoisonError::into_inner);
        *minutes += 1;
        (*minutes, TEST_NOW + Duration::minutes(*minutes))
    }

    /// A mail of a person, with a number and a time of its own.
    pub(super) fn mail(&self) -> Written {
        let (minute, at) = self.later();
        let number = MessageId::new(&format!("suite-{minute}"), "example.com");
        Written {
            number: Some(number.expect("a number")),
            answers: Vec::new(),
            answers_in: AnswersIn::Both,
            from: Some(Address::parse(FROM).expect("an address")),
            from_name: None,
            to: vec![self.bench.address()],
            copies: Vec::new(),
            at,
            marks: None,
            proven_by: ProvenBy::Nobody,
            says: Says::Words(Words {
                subject: "About Friday".to_owned(),
                text: Some("Does ten suit you?".to_owned()),
                ..Words::default()
            }),
        }
    }

    /// Such a mail, in the inbox.
    pub(super) fn arrived(&self) -> Written {
        let mail = self.mail();
        self.put(FolderRole::Inbox, &mail);
        mail
    }

    /// Some such mails, one after the other.
    pub(super) fn some_arrived(&self, count: usize) -> Vec<Written> {
        (0..count).map(|_| self.arrived()).collect()
    }

    /// Puts a mail into a folder. The bench has to show it, or nobody could tell that a call changes nothing.
    pub(super) fn put(&self, folder: FolderRole, mail: &Written) {
        let before = self.bench.as_it_lies().len();
        self.bench.put(folder, mail);
        let after = self.bench.as_it_lies().len();
        assert_eq!(after, before + 1, "{:?}: the bench shows it", self.form);
    }

    /// The person removes a mail from the inbox.
    pub(super) fn removed(&self, mail: &Written) {
        let number = mail.number.as_ref().expect("a number");
        self.bench.remove(FolderRole::Inbox, number);
    }

    /// No answer holds a secret, and no error a secret or an address.
    fn heard<T: Debug + Serialize>(&self, answer: &Answer<T>) {
        let mut hidden = self.bench.secrets();
        let said = match answer {
            // Printing a mail leaves its words out, and they are looked at here.
            Ok(answer) => serde_json::to_string(answer).expect("JSON"),
            Err(error) => {
                hidden.push(FROM.to_owned());
                hidden.push(self.bench.address().as_str().to_owned());
                format!("{error:?}")
            }
        };
        let is_told = hidden.iter().any(|word| said.contains(word.as_str()));
        let told = "it says a secret or, in an error, an address";
        assert!(!is_told, "{:?}: {told}", self.form);
    }

    /// A call leaves every mail where it lies, with the marks it had.
    fn assert_untouched(&self, what: &str, before: &[String]) {
        let after = self.bench.as_it_lies();
        assert_eq!(after, before, "{:?}: {what} changes nothing", self.form);
    }

    pub(super) async fn check(&self) -> Answer<MailboxFound> {
        let before = self.bench.as_it_lies();
        let answer = self.mailbox.check(&call(), Nothing {}).await;
        self.assert_untouched("check", &before);
        self.heard(&answer);
        answer
    }

    /// A page of heads that keeps the limits of the seam.
    pub(super) async fn heads(&self, ask: &HeadsAsk) -> Answer<HeadsPage> {
        let before = self.bench.as_it_lies();
        let answer = self.mailbox.heads(&call(), ask.clone()).await;
        self.assert_untouched("heads", &before);
        self.heard(&answer);
        if let Ok(page) = &answer {
            let problems = check_page(ask, page);
            assert!(problems.is_empty(), "{:?}: {problems:?}", self.form);
        }
        answer
    }

    /// Some mails of the inbox, as many in one call as it can.
    pub(super) async fn read(&self, mails: &[MailKey]) -> Answer<Vec<ReadMail>> {
        self.read_in(FolderRole::Inbox, mails).await
    }

    /// The same for another folder.
    pub(super) async fn read_in(
        &self,
        folder: FolderRole,
        mails: &[MailKey],
    ) -> Answer<Vec<ReadMail>> {
        let before = self.bench.as_it_lies();
        let mut read = Vec::new();
        let at_once = usize::from(self.can.mails_at_once);
        let mut questions: Vec<&[MailKey]> = mails.chunks(at_once).collect();
        if questions.is_empty() {
            questions.push(mails);
        }
        for some in questions {
            let ask = ReadAsk {
                folder,
                mails: some.to_vec(),
            };
            let answer = self.mailbox.read(&call(), ask).await;
            self.heard(&answer);
            read.extend(answer?);
        }
        self.assert_untouched("read", &before);
        Ok(read)
    }

    /// How a page of the inbox is asked for: small ones, so that a few mails fill several.
    pub(super) fn ask(&self, start: StartAt) -> HeadsAsk {
        HeadsAsk {
            folder: FolderRole::Inbox,
            start,
            limit: self.can.heads_per_page.min(2),
        }
    }

    /// Every head from here to the end, and the place where reading goes on.
    pub(super) async fn all_from(&self, start: StartAt) -> (Vec<Head>, StartAt) {
        self.all_of(self.ask(start)).await
    }

    /// The same for the folder of this question.
    pub(super) async fn all_of(&self, first: HeadsAsk) -> (Vec<Head>, StartAt) {
        let mut ask = first;
        let mut heads = Vec::new();
        for _ in 0..PAGES {
            let page = self.heads(&ask).await.expect("a page");
            heads.extend(page.heads);
            ask.start = StartAt::Place(page.place);
            if !page.more {
                return (heads, ask.start);
            }
        }
        panic!("{:?}: the pages never end", self.form);
    }

    /// The head of a mail that arrived last.
    pub(super) async fn head_of(&self, mail: &Written) -> Head {
        let (heads, _) = self.all_from(StartAt::Time { at: mail.at }).await;
        let [head] = heads.as_slice() else {
            panic!("{:?}: one mail, not {}", self.form, heads.len());
        };
        head.clone()
    }

    /// Puts a mail into the inbox and reads it whole.
    pub(super) async fn reads(&self, mail: &Written) -> IncomingMail {
        self.put(FolderRole::Inbox, mail);
        let head = self.head_of(mail).await;
        let read = self.read(std::slice::from_ref(&head.key)).await;
        let read = read.expect("the mail").pop();
        let Some(ReadMail::Mail(incoming)) = read else {
            panic!("{:?}: the mail is there", self.form);
        };
        let problems = check_mail(&incoming);
        assert!(problems.is_empty(), "{:?}: {problems:?}", self.form);
        assert_eq!(incoming.head, head, "{:?}: one head", self.form);
        *incoming
    }
}

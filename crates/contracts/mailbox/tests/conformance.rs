// SPDX-License-Identifier: Apache-2.0
//! The made-up mailbox keeps the rules of a mailbox, and the suite notices one that does not.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_mailbox_api::fake::{FakeMailbox, Trouble};
use ever_pinler_mailbox_api::testing::conformance::Case;
use ever_pinler_mailbox_api::testing::{
    AnswersIn, Bench, Letters, ProvenBy, Returned, Says, Words, Written, conformance,
};
use ever_pinler_mailbox_api::{
    Attachment, AutomaticKind, Content, FolderFound, FolderRole, Head, HeadsAsk, HeadsPage,
    IncomingMail, MailKey, MailText, Mailbox, MailboxDescription, MailboxFound, Place, ReadAsk,
    ReadMail, SenderProof, SignedAddresses, StartAt,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_test_utils::TEST_NOW;
use time::Duration;

const ALL: [FolderRole; 3] = [FolderRole::Inbox, FolderRole::Spam, FolderRole::Sent];
const LOGIN: &str = "made-up-mailbox-word";

/// What the mailbox does wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Nothing,
    NamesAFolderTwice,
    MarksNoSecret,
    LeavesTheInboxOut,
    RefusedIsTriedAgain,
    HaltsWithoutSentence,
    LosesThePause,
    RepeatsTheLogin,
    StartsAtTheBeginning,
    StartsAfterItsTime,
    ShowsOneTwice,
    SkipsOne,
    ShowsOnlyWhatWasThere,
    ShowsOneFolderForAll,
    StartsOverUnsaid,
    LostIsTriedAgain,
    ReadsInItsOwnOrder,
    LeavesOutWhatIsGone,
    StopsAtWhatIsGone,
    AnswersTheFarthestFirst,
    NamesTenAnswers,
    MakesANumberUp,
    TakesAwayForOther,
    BelievesTheSubject,
    ReportsWithItsMail,
    ReportsNoAddress,
    BelievesAnyLine,
    LosesLetters,
    MakesTextOfHtml,
    ReadsAttachments,
    SaysNoKind,
    NamesTooMany,
    CutsUnsaid,
    CutsTooMuch,
    MarksWhatItLists,
    MarksWhatItReads,
    ShowsNothingOfAGoneFolder,
    NamesAGoneFolder,
    ReadsOutOfAGoneFolder,
    CountsItsPlaces,
    GoesOnBehindItsLast,
    GoesOnAfterTheTime,
    GoesOnByTime,
    RefusesAnEmptyQuestion,
    ReadsOnlyTheInbox,
    GivesAnOldKeyAnew,
    ReadsOnlyReferences,
    ReadsOnlyInReplyTo,
    BelievesTheName,
    LeavesCopiesOut,
    BelievesAnotherDomain,
    BelievesTheNameOfItsServer,
    AnswersTheLogin,
    ShowsNoMark,
    ShowsNoMail,
}

/// What the wrapper notes beside the made-up mailbox.
#[derive(Default)]
struct Notes {
    marked: BTreeSet<String>,
    /// How many mails lay in the folder when a place was given.
    places: BTreeMap<String, usize>,
    returned_text: String,
    number: u32,
    /// The mails of the inbox by their keys, before the server numbered them anew.
    old_keys: Vec<MailKey>,
}

/// The made-up mailbox with one fault.
#[derive(Clone)]
struct Faulty {
    fake: FakeMailbox,
    fault: Fault,
    notes: Arc<Mutex<Notes>>,
}

impl Faulty {
    fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn notes(&self) -> MutexGuard<'_, Notes> {
        self.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn worse(&self, error: CallError) -> CallError {
        let mut error = error;
        let is_refused = self.has(Fault::RefusedIsTriedAgain) && error.code == "login_refused";
        let is_lost = self.has(Fault::LostIsTriedAgain) && error.code == "cursor_lost";
        if is_refused || is_lost {
            error.kind = Failure::Retry;
        }
        if self.has(Fault::HaltsWithoutSentence) {
            error.person = None;
        }
        if self.has(Fault::LosesThePause) {
            error.wait_seconds = None;
        }
        if self.has(Fault::RepeatsTheLogin) {
            error.log = format!("{}: LOGIN {LOGIN}", error.log);
        }
        error
    }

    /// The question with another beginning.
    fn asked(&self, ask: HeadsAsk) -> HeadsAsk {
        let mut ask = ask;
        if self.has(Fault::ShowsOneFolderForAll) {
            ask.folder = FolderRole::Inbox;
        }
        if let StartAt::Time { at } = &mut ask.start {
            if self.has(Fault::StartsAtTheBeginning) {
                *at = TEST_NOW;
            }
            if self.has(Fault::StartsAfterItsTime) {
                *at += Duration::SECOND;
            }
        }
        ask
    }

    /// A page by a place of another kind: a time, and how many mails from then on were shown.
    fn page_by_time(&self, ask: &HeadsAsk) -> HeadsPage {
        let (time, shown) = match &ask.start {
            StartAt::Time { at } => (at.unix_timestamp(), 0),
            StartAt::Place(place) => {
                let (time, shown) = place.as_str().split_once(':').expect("two numbers");
                let time: i64 = time.parse().expect("a time");
                (time, shown.parse().expect("a count"))
            }
        };
        let second = |head: &Head| head.at.unix_timestamp();
        let mut mails = self.fake.heads_in(ask.folder);
        mails.retain(|head| second(head) >= time);
        let end = mails.len().min(shown + usize::from(ask.limit));
        let last = mails[..end].last().map(second);
        let next = match (self.fault, last) {
            (Fault::GoesOnAfterTheTime, Some(last)) => (last + 1, 0),
            (Fault::GoesOnByTime, Some(last)) => {
                let same = mails[..end].iter().filter(|head| second(head) == last);
                (last, same.count())
            }
            _ => (time, end),
        };
        HeadsPage {
            heads: mails[shown.min(end)..end].to_vec(),
            place: Place::new(format!("{}:{}", next.0, next.1)).expect("a place"),
            more: end < mails.len(),
        }
    }

    /// A page by a place of yet another kind: the last mail that was listed. When that one is gone, it finds nothing.
    fn page_behind_the_last(&self, ask: &HeadsAsk) -> HeadsPage {
        let mails = self.fake.heads_in(ask.folder);
        let first = match &ask.start {
            StartAt::Time { at } => mails.iter().position(|head| head.at >= *at),
            StartAt::Place(place) => {
                let mut keys = mails.iter().map(|head| head.key.as_str());
                let last = keys.position(|key| key == place.as_str());
                last.map(|last| last + 1)
            }
        };
        let first = first.unwrap_or(mails.len());
        let end = mails.len().min(first + usize::from(ask.limit));
        let heads = mails[first..end].to_vec();
        let before = match &ask.start {
            StartAt::Place(place) => place.as_str().to_owned(),
            StartAt::Time { .. } => "none".to_owned(),
        };
        let last = heads.last().map(|head| head.key.as_str().to_owned());
        HeadsPage {
            heads,
            place: Place::new(last.unwrap_or(before)).expect("a place"),
            more: end < mails.len(),
        }
    }

    /// The page with another end.
    async fn turned(&self, call: &Call, ask: &HeadsAsk, page: HeadsPage) -> Answer<HeadsPage> {
        let mut page = page;
        let is_full = page.heads.len() == usize::from(ask.limit) && ask.limit > 1;
        if self.has(Fault::ShowsOneTwice) && is_full {
            let shorter = HeadsAsk {
                limit: ask.limit - 1,
                ..ask.clone()
            };
            page.place = self.fake.heads(call, shorter).await?.place;
        }
        if self.has(Fault::SkipsOne) && page.more {
            let next = HeadsAsk {
                start: StartAt::Place(page.place.clone()),
                limit: 1,
                ..ask.clone()
            };
            page.place = self.fake.heads(call, next).await?.place;
        }
        if self.has(Fault::ShowsOnlyWhatWasThere) {
            self.leave_out_the_new(ask, &mut page);
        }
        Ok(page)
    }

    fn leave_out_the_new(&self, ask: &HeadsAsk, page: &mut HeadsPage) {
        let now = self.fake.heads_in(ask.folder);
        let mut notes = self.notes();
        let then = match &ask.start {
            StartAt::Place(place) => notes.places.get(place.as_str()).copied(),
            StartAt::Time { .. } => None,
        };
        let then = then.unwrap_or(now.len());
        let was_there = |head: &Head| now[..then].iter().any(|one| one.key == head.key);
        page.heads.retain(was_there);
        notes.places.insert(page.place.as_str().to_owned(), then);
    }

    fn mark(&self, heads: &[Head]) {
        let keys = heads.iter().map(|head| head.key.as_str().to_owned());
        self.notes().marked.extend(keys);
    }

    fn read_worse(&self, mail: &mut IncomingMail) {
        if self.has(Fault::MarksWhatItReads) {
            self.mark(std::slice::from_ref(&mail.head));
        }
        match &mut mail.content {
            Content::Report(report) => {
                if self.has(Fault::ReportsNoAddress) {
                    report.addresses.clear();
                }
                if self.has(Fault::ReportsWithItsMail) {
                    let text = Some(self.notes().returned_text.clone());
                    mail.content = Content::Text(MailText {
                        text,
                        ..MailText::default()
                    });
                }
            }
            Content::Text(text) => {
                if self.has(Fault::CutsUnsaid) {
                    text.cut = false;
                }
                let one_more = text.attachments.last().cloned();
                if self.has(Fault::NamesTooMany) && text.cut {
                    text.attachments.extend(one_more);
                }
            }
        }
    }

    /// The question with other mails.
    fn read_elsewhere(&self, ask: ReadAsk) -> ReadAsk {
        let mut ask = ask;
        if self.has(Fault::ReadsOnlyTheInbox) {
            ask.folder = FolderRole::Inbox;
        }
        if self.has(Fault::GivesAnOldKeyAnew) {
            let there = self.fake.heads_in(ask.folder);
            let notes = self.notes();
            for key in &mut ask.mails {
                let place = notes.old_keys.iter().position(|old| old == key);
                let next = place.and_then(|place| there.get(place + 1));
                *key = next.map_or_else(|| key.clone(), |head| head.key.clone());
            }
        }
        ask
    }

    fn order(&self, read: &mut Vec<ReadMail>) {
        if self.has(Fault::ReadsInItsOwnOrder) {
            read.sort_by_key(|one| match one {
                ReadMail::Mail(mail) => Some(mail.head.at),
                ReadMail::MailGone => None,
            });
        }
        if self.has(Fault::LeavesOutWhatIsGone) {
            read.retain(|one| *one != ReadMail::MailGone);
        }
    }
}

#[async_trait]
impl Mailbox for Faulty {
    async fn describe(&self, call: &Call, input: Nothing) -> Answer<MailboxDescription> {
        let mut description = self.fake.describe(call, input).await?;
        if self.has(Fault::NamesAFolderTwice) {
            description.folders.push(FolderRole::Inbox);
        }
        Ok(description)
    }

    async fn check(&self, call: &Call, input: Nothing) -> Answer<MailboxFound> {
        let found = self.fake.check(call, input).await;
        let mut found = found.map_err(|error| self.worse(error))?;
        if self.has(Fault::LeavesTheInboxOut) {
            found.folders.retain(|one| one.role != FolderRole::Inbox);
        }
        if self.has(Fault::NamesAGoneFolder) {
            let named = |role| FolderFound {
                role,
                name: format!("{role:?}"),
            };
            found.folders = ALL.map(named).to_vec();
        }
        if self.has(Fault::AnswersTheLogin) {
            found.folders[0].name = format!("Inbox of {LOGIN}");
        }
        Ok(found)
    }

    async fn heads(&self, call: &Call, ask: HeadsAsk) -> Answer<HeadsPage> {
        let ask = self.asked(ask);
        let kinds = [
            Fault::CountsItsPlaces,
            Fault::GoesOnAfterTheTime,
            Fault::GoesOnByTime,
        ];
        if kinds.contains(&self.fault) {
            return Ok(self.page_by_time(&ask));
        }
        if self.has(Fault::GoesOnBehindItsLast) {
            return Ok(self.page_behind_the_last(&ask));
        }
        let mut answer = self.fake.heads(call, ask.clone()).await;
        let code = answer.as_ref().err().map(|error| error.code.to_string());
        let code = code.as_deref().unwrap_or_default();
        let starts_over = self.has(Fault::StartsOverUnsaid) && code == "cursor_lost";
        let shows_nothing = self.has(Fault::ShowsNothingOfAGoneFolder) && code == "folder_gone";
        if starts_over || shows_nothing {
            let again = HeadsAsk {
                folder: FolderRole::Inbox,
                start: StartAt::Time { at: TEST_NOW },
                ..ask.clone()
            };
            answer = self.fake.heads(call, again).await;
        }
        let page = answer.map_err(|error| self.worse(error))?;
        if self.has(Fault::MarksWhatItLists) {
            self.mark(&page.heads);
        }
        self.turned(call, &ask, page).await
    }

    async fn read(&self, call: &Call, ask: ReadAsk) -> Answer<Vec<ReadMail>> {
        let ask = self.read_elsewhere(ask);
        let wanted = ask.mails.len();
        if self.has(Fault::RefusesAnEmptyQuestion) && wanted == 0 {
            return Err(CallError::permanent("wrong_question", "no mail is named"));
        }
        let read = self.fake.read(call, ask).await;
        if self.has(Fault::ReadsOutOfAGoneFolder) && read.is_err() {
            return Ok(vec![ReadMail::MailGone; wanted]);
        }
        let mut read = read.map_err(|error| self.worse(error))?;
        if self.has(Fault::StopsAtWhatIsGone) && read.contains(&ReadMail::MailGone) {
            return Err(CallError::permanent("mail_gone", "one is not there"));
        }
        for one in &mut read {
            if let ReadMail::Mail(mail) = one {
                self.read_worse(mail);
            }
        }
        self.order(&mut read);
        Ok(read)
    }
}

/// A bench around the made-up mailbox. `is_small`: the service can do as little as the seam allows.
struct FakeBench {
    mailbox: Faulty,
    is_small: bool,
}

fn address() -> Address {
    Address::parse("news@example.com").expect("an address")
}

fn bench(is_small: bool, fault: Fault) -> FakeBench {
    let fake = FakeMailbox::new(address());
    if is_small {
        fake.set_description(MailboxDescription {
            folders: vec![FolderRole::Inbox],
            signed_addresses: SignedAddresses::NotKnown,
            keeps_place_days: None,
            heads_per_page: 1,
            mails_at_once: 1,
        });
    }
    let mailbox = Faulty {
        fake,
        fault,
        notes: Arc::default(),
    };
    FakeBench { mailbox, is_small }
}

impl FakeBench {
    fn has(&self, fault: Fault) -> bool {
        self.mailbox.has(fault)
    }

    fn head(&self, mail: &Written) -> Head {
        let mut notes = self.mailbox.notes();
        notes.number += 1;
        let key = format!("mail-{}", notes.number);
        let made_up = MessageId::new(&key, "example.com").ok();
        let made_up = made_up.filter(|_| self.has(Fault::MakesANumberUp));
        let mut answers = mail.answers.clone();
        let only = match self.mailbox.fault {
            Fault::ReadsOnlyReferences => Some(AnswersIn::InReplyTo),
            Fault::ReadsOnlyInReplyTo => Some(AnswersIn::References),
            _ => None,
        };
        if only == Some(mail.answers_in) {
            answers.clear();
        }
        if self.has(Fault::AnswersTheFarthestFirst) {
            answers.reverse();
        }
        if self.has(Fault::NamesTenAnswers) {
            answers.truncate(10);
        }
        Head {
            key: MailKey::new(key).expect("a key"),
            number: mail.number.clone().or(made_up),
            answers,
            from: self.sender(mail),
            recipients: self.recipients(mail),
            at: mail.at,
            automatic: self.kind(mail),
            sender_proof: self.proof(mail.proven_by),
        }
    }

    fn sender(&self, mail: &Written) -> Option<Address> {
        let name = mail.from_name.as_deref().unwrap_or_default();
        let in_the_name = Address::parse(name).ok();
        let believed = in_the_name.filter(|_| self.has(Fault::BelievesTheName));
        believed.or_else(|| mail.from.clone())
    }

    fn recipients(&self, mail: &Written) -> Vec<Address> {
        if self.has(Fault::LeavesCopiesOut) {
            return mail.to.clone();
        }
        [mail.to.clone(), mail.copies.clone()].concat()
    }

    fn numbered(&self, folder: FolderRole, number: &MessageId) -> Vec<Head> {
        let mut heads = self.mailbox.fake.heads_in(folder);
        heads.retain(|head| head.number.as_ref() == Some(number));
        heads
    }

    fn kind(&self, mail: &Written) -> Option<AutomaticKind> {
        let sounds_so = |words: &Words| words.subject.starts_with("Automatic");
        let is_away = mail.marks == Some(AutomaticKind::Away);
        match &mail.says {
            Says::Words(words) if self.has(Fault::BelievesTheSubject) && sounds_so(words) => {
                Some(AutomaticKind::Away)
            }
            _ if self.has(Fault::TakesAwayForOther) && is_away => Some(AutomaticKind::Other),
            _ => mail.marks,
        }
    }

    fn proof(&self, proven_by: ProvenBy) -> SenderProof {
        match proven_by {
            ProvenBy::Receiver { is_good: true } => SenderProof::Proven,
            ProvenBy::Sender if self.has(Fault::BelievesAnyLine) => SenderProof::Proven,
            ProvenBy::ReceiverForAnother if self.has(Fault::BelievesAnotherDomain) => {
                SenderProof::Proven
            }
            ProvenBy::SenderAsReceiver if self.has(Fault::BelievesTheNameOfItsServer) => {
                SenderProof::Proven
            }
            ProvenBy::Receiver { is_good: false } | ProvenBy::SenderAsReceiver => {
                SenderProof::Forged
            }
            ProvenBy::ReceiverForAnother | ProvenBy::Sender | ProvenBy::Nobody => {
                SenderProof::NotSaid
            }
        }
    }

    fn content(&self, says: &Says) -> Content {
        match says {
            Says::Words(words) => Content::Text(self.text(words)),
            Says::Report(Returned {
                report,
                returned_text,
            }) => {
                returned_text.clone_into(&mut self.mailbox.notes().returned_text);
                Content::Report(report.clone())
            }
        }
    }

    fn text(&self, words: &Words) -> MailText {
        let loses = self.has(Fault::LosesLetters) && words.letters != Letters::Utf8;
        let kept = |text: &String| {
            if loses {
                return text.replace(|letter: char| !letter.is_ascii(), "?");
            }
            text.clone()
        };
        let attached = words.attached.iter().map(|one| Attachment {
            name: one.name.clone(),
            bytes: u64::try_from(one.contents.len()).expect("a size"),
            kind: (!self.has(Fault::SaysNoKind)).then(|| one.kind.to_lowercase()),
        });
        let mut text = MailText {
            subject: kept(&words.subject),
            text: words.text.as_ref().map(kept),
            html: words.html.as_ref().map(kept),
            cut: false,
            attachments: attached.collect(),
        };
        if self.has(Fault::MakesTextOfHtml) && text.text.is_none() {
            text.text.clone_from(&text.html);
        }
        if self.has(Fault::ReadsAttachments) && !words.attached.is_empty() {
            let contents = words.attached.iter().map(|one| one.contents.as_str());
            text.text = Some(contents.collect());
        }
        if self.has(Fault::CutsTooMuch) && text.html.as_ref().is_some_and(|one| one.len() > 999) {
            text.html = Some("x".to_owned());
            text.cut = true;
        }
        text
    }
}

impl Bench for FakeBench {
    fn mailbox(&self) -> Arc<dyn Mailbox> {
        Arc::new(self.mailbox.clone())
    }

    fn manifest(&self) -> Manifest {
        let id = PluginId::from_static("ever.mailbox.fake");
        let summary = "Shows the mails of a file.";
        let manifest = Manifest::plugin(id, "Made-up mailbox", summary, Version::new(0, 1, 0))
            .provides::<dyn Mailbox>();
        if self.has(Fault::MarksNoSecret) {
            return manifest;
        }
        manifest.fake()
    }

    fn address(&self) -> Address {
        address()
    }

    fn put(&self, folder: FolderRole, mail: &Written) {
        let incoming = IncomingMail {
            head: self.head(mail),
            content: self.content(&mail.says),
        };
        self.mailbox.fake.put(folder, incoming);
    }

    fn open(&self, folder: FolderRole, number: &MessageId) {
        self.mailbox.mark(&self.numbered(folder, number));
    }

    fn remove(&self, folder: FolderRole, number: &MessageId) {
        for head in self.numbered(folder, number) {
            self.mailbox.fake.remove(folder, &head.key);
        }
    }

    fn next(&self, trouble: Trouble) -> bool {
        let is_everywhere = [Trouble::NotReached, Trouble::LoginRefused].contains(&trouble);
        if self.is_small && !is_everywhere {
            return false;
        }
        self.mailbox.fake.next(trouble);
        true
    }

    fn lose_places(&self) -> bool {
        if !self.is_small {
            let there = self.mailbox.fake.heads_in(FolderRole::Inbox);
            let keys = there.into_iter().map(|head| head.key);
            self.mailbox.notes().old_keys = keys.collect();
            self.mailbox.fake.lose_places();
        }
        !self.is_small
    }

    fn hide_folder(&self, folder: FolderRole, is_hidden: bool) -> bool {
        if !self.is_small {
            self.mailbox.fake.hide_folder(folder, is_hidden);
        }
        !self.is_small
    }

    fn as_it_lies(&self) -> Vec<String> {
        if self.has(Fault::ShowsNoMail) {
            return Vec::new();
        }
        let shows_marks = !self.has(Fault::ShowsNoMark);
        let notes = self.mailbox.notes();
        let line = |role: FolderRole, head: &Head| {
            let is_read = shows_marks && notes.marked.contains(head.key.as_str());
            format!("{role:?} {} read: {is_read}", head.key.as_str())
        };
        let lines = ALL.iter().flat_map(|role| {
            let heads = self.mailbox.fake.heads_in(*role);
            heads
                .iter()
                .map(|head| line(*role, head))
                .collect::<Vec<_>>()
        });
        lines.collect()
    }

    fn secrets(&self) -> Vec<String> {
        vec![LOGIN.to_owned()]
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    conformance::mailbox(&bench(false, Fault::Nothing)).await;
}

#[tokio::test]
async fn a_mailbox_that_can_little_passes_the_suite() {
    conformance::mailbox(&bench(true, Fault::Nothing)).await;
}

/// Whether a mailbox with this fault breaks this rule.
async fn breaks(fault: Fault, case: Case) -> bool {
    let bench = bench(false, fault);
    let run = tokio::spawn(async move { conformance::hold_to(&bench, &[case]).await });
    run.await.is_err()
}

#[tokio::test]
async fn each_planted_fault_breaks_its_rule() {
    let table = [
        (Case::Describes, Fault::NamesAFolderTwice),
        (Case::Declares, Fault::MarksNoSecret),
        (Case::OpensFolders, Fault::LeavesTheInboxOut),
        (Case::OpensFolders, Fault::AnswersTheLogin),
        (Case::ChangesNothing, Fault::MarksWhatItLists),
        (Case::ChangesNothing, Fault::MarksWhatItReads),
        (Case::ChangesNothing, Fault::ShowsNoMark),
        (Case::ChangesNothing, Fault::ShowsNoMail),
        (Case::SaysWhatStopsIt, Fault::RefusedIsTriedAgain),
        (Case::SaysWhatStopsIt, Fault::HaltsWithoutSentence),
        (Case::SaysWhatStopsIt, Fault::LosesThePause),
        (Case::SaysWhatStopsIt, Fault::RepeatsTheLogin),
        (Case::BeginsAtATime, Fault::StartsAtTheBeginning),
        (Case::BeginsAtATime, Fault::StartsAfterItsTime),
        (Case::GoesOnAtAPlace, Fault::ShowsOneTwice),
        (Case::GoesOnAtAPlace, Fault::SkipsOne),
        (Case::KeepsItsPlace, Fault::CountsItsPlaces),
        (Case::KeepsItsPlace, Fault::GoesOnBehindItsLast),
        (Case::TellsMailsOfOneSecondApart, Fault::GoesOnAfterTheTime),
        (Case::ShowsWhatArrives, Fault::ShowsOnlyWhatWasThere),
        (Case::ShowsWhatArrives, Fault::GoesOnByTime),
        (Case::TellsFoldersApart, Fault::ShowsOneFolderForAll),
        (Case::TellsFoldersApart, Fault::ReadsOnlyTheInbox),
        (Case::SaysThatAPlaceIsLost, Fault::StartsOverUnsaid),
        (Case::SaysThatAPlaceIsLost, Fault::LostIsTriedAgain),
        (Case::KnowsEachMail, Fault::GivesAnOldKeyAnew),
        (Case::ReadsInOrder, Fault::ReadsInItsOwnOrder),
        (Case::ReadsInOrder, Fault::LeavesOutWhatIsGone),
        (Case::ReadsInOrder, Fault::StopsAtWhatIsGone),
        (Case::ReadsInOrder, Fault::RefusesAnEmptyQuestion),
        (Case::SaysWhatAMailAnswers, Fault::AnswersTheFarthestFirst),
        (Case::SaysWhatAMailAnswers, Fault::ReadsOnlyReferences),
        (Case::SaysWhatAMailAnswers, Fault::ReadsOnlyInReplyTo),
        (Case::SaysWhoWrote, Fault::MakesANumberUp),
        (Case::SaysWhoWrote, Fault::BelievesTheName),
        (Case::SaysWhoWrote, Fault::LeavesCopiesOut),
        (Case::NamesAsManyAsItMay, Fault::NamesTenAnswers),
        (Case::TellsAutomaticMails, Fault::TakesAwayForOther),
        (Case::TellsAutomaticMails, Fault::BelievesTheSubject),
        (Case::KeepsAReportPrivate, Fault::ReportsWithItsMail),
        (Case::KeepsAReportPrivate, Fault::ReportsNoAddress),
        (Case::ProvesNoStranger, Fault::BelievesAnyLine),
        (Case::ProvesNoStranger, Fault::BelievesAnotherDomain),
        (Case::ProvesNoStranger, Fault::BelievesTheNameOfItsServer),
        (Case::ReadsEveryScript, Fault::LosesLetters),
        (Case::ReadsEveryScript, Fault::MakesTextOfHtml),
        (Case::NamesAttachments, Fault::ReadsAttachments),
        (Case::NamesAttachments, Fault::SaysNoKind),
        (Case::NamesAttachments, Fault::NamesTooMany),
        (Case::NamesAttachments, Fault::CutsUnsaid),
        (Case::CutsWhatIsTooLong, Fault::CutsUnsaid),
        (Case::CutsWhatIsTooLong, Fault::CutsTooMuch),
        (
            Case::SaysThatAFolderIsGone,
            Fault::ShowsNothingOfAGoneFolder,
        ),
        (Case::SaysThatAFolderIsGone, Fault::NamesAGoneFolder),
        (Case::SaysThatAFolderIsGone, Fault::ReadsOutOfAGoneFolder),
    ];
    for (case, fault) in table {
        assert!(breaks(fault, case).await, "{fault:?} passes {case:?}");
    }
    let is_planted = |case: &Case| table.iter().any(|(planted, _)| planted == case);
    let mut never = Case::ALL.to_vec();
    never.retain(|case| !is_planted(case));
    assert_eq!(
        never,
        [] as [Case; 0],
        "each rule has a fault that breaks it"
    );
}

/// Pages alone do not tell a place that counts, looks for a mail, or is a time, from a real one.
#[tokio::test]
async fn a_place_of_another_kind_is_not_noticed_by_pages_alone() {
    let kinds = [
        Fault::CountsItsPlaces,
        Fault::GoesOnBehindItsLast,
        Fault::GoesOnAfterTheTime,
        Fault::GoesOnByTime,
    ];
    for fault in kinds {
        assert!(!breaks(fault, Case::GoesOnAtAPlace).await, "{fault:?}");
    }
}

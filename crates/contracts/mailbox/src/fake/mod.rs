// SPDX-License-Identifier: Apache-2.0
//! A made-up mailbox, for tests and the demo.
//!
//! It holds the mails of a [`MailboxFile`] and those a test puts into it. A test says what stops the next call, takes a
//! mail or a folder away, and lets every place be forgotten. A copy shares the same state. The plugin `mailbox-fake`
//! offers it to a running server.

mod file;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_mail_api::Address;

pub use self::file::{FileProblem, FolderFile, MailboxFile};
use crate::failure::{
    access_withdrawn, cursor_lost, folder_gone, login_refused, not_reached, server_busy,
    too_many_requests,
};
use crate::{
    FolderFound, FolderRole, HEADS_PER_PAGE, Head, HeadsAsk, HeadsPage, IncomingMail,
    MAILS_AT_ONCE, MailKey, Mailbox, MailboxDescription, MailboxFound, Place, ReadAsk, ReadMail,
    SignedAddresses, StartAt,
};

/// What stops a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The server does not answer.
    NotReached,
    /// It asks to try later, after this many seconds when it says so.
    ServerBusy(Option<u64>),
    /// The account asked too often.
    TooManyRequests(Option<u64>),
    /// It refuses the login.
    LoginRefused,
    /// The person took the access back.
    AccessWithdrawn,
}

struct Lying {
    number: u64,
    mail: IncomingMail,
}

struct Folder {
    role: FolderRole,
    name: String,
    is_hidden: bool,
    /// In the order they came into the folder, so their numbers only grow.
    mails: Vec<Lying>,
    next_number: u64,
}

struct State {
    description: MailboxDescription,
    address: Address,
    folders: Vec<Folder>,
    next: VecDeque<Trouble>,
    /// A place of an older round is lost.
    round: u64,
}

/// The made-up mailbox. A copy shares the same state.
#[derive(Clone)]
pub struct FakeMailbox {
    state: Arc<Mutex<State>>,
}

impl FakeMailbox {
    /// An empty mailbox with an inbox, a folder for spam and one for what was sent.
    #[must_use]
    pub fn new(address: Address) -> Self {
        let named = [
            (FolderRole::Inbox, "Inbox"),
            (FolderRole::Spam, "Spam"),
            (FolderRole::Sent, "Sent"),
        ];
        let empty = |(role, name): (FolderRole, &str)| FolderFile {
            role,
            name: name.to_owned(),
            mails: Vec::new(),
        };
        Self::from_file(MailboxFile {
            address,
            folders: named.map(empty).to_vec(),
        })
    }

    /// The mailbox of a file.
    #[must_use]
    pub fn from_file(file: MailboxFile) -> Self {
        let state = State {
            description: able(),
            address: file.address,
            folders: file.folders.into_iter().map(Folder::of).collect(),
            next: VecDeque::new(),
            round: 1,
        };
        Self {
            state: Arc::new(Mutex::new(state)),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says from now on that it can do this. The folders it holds stay.
    pub fn set_description(&self, description: MailboxDescription) {
        self.state().description = description;
    }

    /// What stops the next call. Several stand in a line. After them it answers again.
    pub fn next(&self, trouble: Trouble) {
        self.state().next.push_back(trouble);
    }

    /// A mail comes into this folder behind all others, cut to the limits of the seam. It keeps its time, which may be older
    /// than that of the last one, as when somebody moves a mail back. A folder that is not there is made. A mail with the
    /// same key goes.
    pub fn put(&self, folder: FolderRole, mail: IncomingMail) {
        let mut state = self.state();
        if state.folders.iter().all(|one| one.role != folder) {
            state.folders.push(Folder::of(FolderFile {
                role: folder,
                name: format!("{folder:?}"),
                mails: Vec::new(),
            }));
        }
        let place = state.folders.iter_mut().find(|one| one.role == folder);
        if let Some(place) = place {
            place.put(mail);
        }
    }

    /// Somebody removes a mail or moves it away.
    pub fn remove(&self, folder: FolderRole, key: &MailKey) {
        let mut state = self.state();
        let same = state.folders.iter_mut().filter(|one| one.role == folder);
        for place in same {
            place.mails.retain(|one| one.mail.head.key != *key);
        }
    }

    /// Whether a folder is gone. It comes back with its mails.
    pub fn hide_folder(&self, folder: FolderRole, is_hidden: bool) {
        let mut state = self.state();
        let same = state.folders.iter_mut().filter(|one| one.role == folder);
        for place in same {
            place.is_hidden = is_hidden;
        }
    }

    /// Forgets every place it gave so far and gives each mail another key, as a server does that numbers its mails anew.
    /// An old key finds nothing from then on.
    pub fn lose_places(&self) {
        let mut state = self.state();
        state.round += 1;
        let round = state.round;
        for folder in &mut state.folders {
            folder.number_anew(round);
        }
    }

    /// The heads of what lies in a folder, in the order it arrived.
    #[must_use]
    pub fn heads_in(&self, folder: FolderRole) -> Vec<Head> {
        let state = self.state();
        let same = state.folders.iter().filter(|one| one.role == folder);
        let mails = same.flat_map(|one| &one.mails);
        mails.map(|one| one.mail.head.clone()).collect()
    }
}

/// What a mailbox can do that can do everything.
fn able() -> MailboxDescription {
    MailboxDescription {
        folders: vec![FolderRole::Inbox, FolderRole::Spam, FolderRole::Sent],
        signed_addresses: SignedAddresses::Arrive,
        keeps_place_days: Some(7),
        heads_per_page: HEADS_PER_PAGE,
        mails_at_once: MAILS_AT_ONCE,
    }
}

const LOG: &str = "the fake was told to refuse";

fn stopped_by(trouble: Trouble) -> CallError {
    match trouble {
        Trouble::NotReached => not_reached(LOG),
        Trouble::ServerBusy(seconds) => server_busy(LOG, seconds),
        Trouble::TooManyRequests(seconds) => too_many_requests(LOG, seconds),
        Trouble::LoginRefused => {
            login_refused(LOG, "The mailbox refused the sign-in. Enter it again.")
        }
        Trouble::AccessWithdrawn => access_withdrawn(
            LOG,
            "The access to this mailbox was taken back. Connect it again.",
        ),
    }
}

impl Folder {
    fn of(file: FolderFile) -> Self {
        let mut folder = Self {
            role: file.role,
            name: file.name,
            is_hidden: false,
            mails: Vec::new(),
            next_number: 1,
        };
        let mut mails = file.mails;
        mails.sort_by_key(|mail| mail.head.at);
        for mail in mails {
            folder.put(mail);
        }
        folder
    }

    fn put(&mut self, mail: IncomingMail) {
        let mail = mail.fitted();
        self.mails.retain(|one| one.mail.head.key != mail.head.key);
        let number = self.next_number;
        self.next_number += 1;
        self.mails.push(Lying { number, mail });
    }

    fn number_anew(&mut self, round: u64) {
        for one in &mut self.mails {
            let key = MailKey::new(format!("{round}-{}", one.number));
            if let Ok(key) = key {
                one.mail.head.key = key;
            }
        }
    }

    fn found(&self) -> FolderFound {
        FolderFound {
            role: self.role,
            name: self.name.clone(),
        }
    }
}

impl State {
    /// The end of the call, when something was set to stop it.
    fn go_on(&mut self) -> Answer<()> {
        let trouble = self.next.pop_front();
        trouble.map_or(Ok(()), |trouble| Err(stopped_by(trouble)))
    }

    fn folder(&self, role: FolderRole) -> Answer<&Folder> {
        let can_read = self.description.folders.contains(&role);
        let is_there = |one: &&Folder| one.role == role && !one.is_hidden && can_read;
        self.folders.iter().find(is_there).ok_or_else(|| {
            let sentence = "This folder is not in the mailbox any more. Choose the folders again.";
            folder_gone("the fake has no such folder", sentence)
        })
    }

    /// Where in the folder a page begins.
    fn first(&self, folder: &Folder, start: &StartAt) -> Answer<usize> {
        match start {
            StartAt::Time { at } => {
                let arrived = folder.mails.iter().position(|one| one.mail.head.at >= *at);
                Ok(arrived.unwrap_or(folder.mails.len()))
            }
            StartAt::Place(place) => {
                let number = self.number_in(place);
                let number = number.ok_or_else(|| cursor_lost("the fake forgot this place"))?;
                Ok(folder.mails.partition_point(|one| one.number < number))
            }
        }
    }

    fn number_in(&self, place: &Place) -> Option<u64> {
        let (round, number) = place.as_str().split_once(':')?;
        let is_now = round.parse() == Ok(self.round);
        number.parse().ok().filter(|_| is_now)
    }

    fn page(&self, ask: &HeadsAsk) -> Answer<HeadsPage> {
        let folder = self.folder(ask.folder)?;
        let first = self.first(folder, &ask.start)?;
        let most = ask.limit.min(self.description.heads_per_page);
        let after = folder.mails.len().min(first + usize::from(most));
        let next = folder.mails.get(after);
        let number = next.map_or(folder.next_number, |one| one.number);
        let place = Place::new(format!("{}:{number}", self.round));
        let shown = &folder.mails[first..after];
        Ok(HeadsPage {
            heads: shown.iter().map(|one| one.mail.head.clone()).collect(),
            place: place.map_err(|_| cursor_lost("the fake counts wrong"))?,
            more: next.is_some(),
        })
    }
}

#[async_trait]
impl Mailbox for FakeMailbox {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<MailboxDescription> {
        Ok(self.state().description.clone())
    }

    async fn check(&self, _: &Call, _: Nothing) -> Answer<MailboxFound> {
        let mut state = self.state();
        state.go_on()?;
        let can_read = &state.description.folders;
        let is_there = |one: &&Folder| !one.is_hidden && can_read.contains(&one.role);
        let folders = state.folders.iter().filter(is_there);
        Ok(MailboxFound {
            address: state.address.clone(),
            folders: folders.map(Folder::found).collect(),
        })
    }

    async fn heads(&self, _: &Call, ask: HeadsAsk) -> Answer<HeadsPage> {
        let mut state = self.state();
        state.go_on()?;
        state.page(&ask)
    }

    async fn read(&self, _: &Call, ask: ReadAsk) -> Answer<Vec<ReadMail>> {
        let mut state = self.state();
        state.go_on()?;
        let most = state.description.mails_at_once;
        if ask.mails.len() > usize::from(most) {
            return Err(CallError::permanent(
                "too_many",
                format!("the fake reads at most {most} mails in one call"),
            ));
        }
        let folder = state.folder(ask.folder)?;
        let read_one = |key: &MailKey| {
            let mut mails = folder.mails.iter().map(|one| &one.mail);
            let found = mails.find(|mail| mail.head.key == *key);
            found.map_or(ReadMail::MailGone, |mail| {
                ReadMail::Mail(Box::new(mail.clone()))
            })
        };
        Ok(ask.mails.iter().map(read_one).collect())
    }
}

#[cfg(test)]
mod tests;

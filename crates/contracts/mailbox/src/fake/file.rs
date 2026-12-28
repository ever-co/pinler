// SPDX-License-Identifier: Apache-2.0
//! A mailbox as a file.

use std::collections::BTreeSet;

use ever_pinler_mail_api::Address;
use serde::{Deserialize, Serialize};

use crate::check_mail;
use crate::describe::FolderRole;
use crate::mail::IncomingMail;

/// A mailbox as it stands in a file: its address and what lies in its folders.
///
/// ```
/// use ever_pinler_mailbox_api::fake::{FakeMailbox, MailboxFile};
///
/// let text = r#"{
///   "address": "news@example.com",
///   "folders": [{
///     "role": "inbox",
///     "name": "Inbox",
///     "mails": [{
///       "head": {
///         "key": "1", "from": "bo@example.com", "at": "2026-03-02T09:00:00Z", "sender_proof": "proven"
///       },
///       "content": { "text": { "subject": "Hello", "text": "Can we talk on Friday?" } }
///     }]
///   }]
/// }"#;
/// let mailbox = FakeMailbox::from_file(MailboxFile::parse(text)?);
/// # Ok::<(), ever_pinler_mailbox_api::fake::FileProblem>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailboxFile {
    /// The address of the mailbox.
    pub address: Address,
    /// Its folders, each once.
    pub folders: Vec<FolderFile>,
}

/// A folder in the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderFile {
    /// Which one it is.
    pub role: FolderRole,
    /// What the person calls it.
    pub name: String,
    /// Its mails, in any order. The time of each says when it arrived.
    #[serde(default)]
    pub mails: Vec<IncomingMail>,
}

/// Why a file is no mailbox.
#[derive(Debug, thiserror::Error)]
pub enum FileProblem {
    /// It is no JSON, or it has another form.
    #[error("the mailbox cannot be read: {0}")]
    Unreadable(#[from] serde_json::Error),
    /// A folder stands in it more than once.
    #[error("the folder {0:?} stands there twice")]
    FolderTwice(FolderRole),
    /// Two mails of one folder have the same key.
    #[error("two mails of the folder {0:?} have the key {1}")]
    KeyTwice(FolderRole, String),
    /// A mail contradicts itself.
    #[error("the mail {0} contradicts itself: {1}")]
    Contradiction(String, String),
}

impl MailboxFile {
    /// Reads the text of a file.
    pub fn parse(text: &str) -> Result<Self, FileProblem> {
        let file: Self = serde_json::from_str(text)?;
        file.check()?;
        Ok(file)
    }

    fn check(&self) -> Result<(), FileProblem> {
        let mut roles = BTreeSet::new();
        for folder in &self.folders {
            if !roles.insert(folder.role) {
                return Err(FileProblem::FolderTwice(folder.role));
            }
            folder.check()?;
        }
        Ok(())
    }
}

impl FolderFile {
    fn check(&self) -> Result<(), FileProblem> {
        let mut keys = BTreeSet::new();
        for mail in &self.mails {
            let key = mail.head.key.as_str();
            if !keys.insert(key) {
                return Err(FileProblem::KeyTwice(self.role, key.to_owned()));
            }
            // What is too long is cut when the mailbox is opened, so only the rest is wrong here.
            let problems = check_mail(&mail.clone().fitted());
            if let Some(problem) = problems.into_iter().next() {
                return Err(FileProblem::Contradiction(key.to_owned(), problem));
            }
        }
        Ok(())
    }
}

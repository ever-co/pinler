// SPDX-License-Identifier: Apache-2.0
//! What a mailbox can do.

use ever_pinler_mail_api::Address;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many heads one page holds at most.
pub const HEADS_PER_PAGE: u16 = 200;

/// How many mails one call reads at most.
pub const MAILS_AT_ONCE: u8 = 20;

/// Which folder of a mailbox is meant. The plugin knows its name at the service.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum FolderRole {
    /// Where new mail arrives.
    Inbox,
    /// What the service took for spam.
    Spam,
    /// What the person sent.
    Sent,
}

/// Whether a mail to an address with a sign of ours after a plus arrives, as in `lena+r7k2@example.com`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SignedAddresses {
    /// It does.
    Arrive,
    /// The service refuses it.
    DoNotArrive,
    /// It depends on how the server is set up.
    NotKnown,
}

/// What a mailbox can do, and its limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailboxDescription {
    /// The folders it can read, the inbox among them.
    pub folders: Vec<FolderRole>,
    /// Whether signed addresses arrive.
    pub signed_addresses: SignedAddresses,
    /// How many days a place stays good. After that the answer is `cursor_lost`. Left out where the service names no time. A
    /// place can be lost all the same, as when a server numbers its mails anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps_place_days: Option<u32>,
    /// How many heads it gives in one page: 1 to [`HEADS_PER_PAGE`].
    pub heads_per_page: u16,
    /// How many mails it reads in one call: 1 to [`MAILS_AT_ONCE`].
    pub mails_at_once: u8,
}

/// What signing in showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailboxFound {
    /// The address of the mailbox.
    pub address: Address,
    /// The folders that are there.
    pub folders: Vec<FolderFound>,
}

/// A folder that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FolderFound {
    /// Which one it is.
    pub role: FolderRole,
    /// What the person calls it.
    pub name: String,
}

/// What contradicts itself in a description, as sentences for a test.
#[must_use]
pub fn description_problems(description: &MailboxDescription) -> Vec<String> {
    let mut problems = Vec::new();
    let folders = &description.folders;
    if !folders.contains(&FolderRole::Inbox) {
        problems.push("it cannot read the inbox".to_owned());
    }
    let mut once = folders.clone();
    once.sort_unstable();
    once.dedup();
    if once.len() != folders.len() {
        problems.push("it names a folder twice".to_owned());
    }
    if description.keeps_place_days == Some(0) {
        problems.push("a place is lost at once".to_owned());
    }
    if !(1..=HEADS_PER_PAGE).contains(&description.heads_per_page) {
        problems.push(format!("a page is 1 to {HEADS_PER_PAGE} heads"));
    }
    if !(1..=MAILS_AT_ONCE).contains(&description.mails_at_once) {
        problems.push(format!("a call reads 1 to {MAILS_AT_ONCE} mails"));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> MailboxDescription {
        MailboxDescription {
            folders: vec![FolderRole::Inbox, FolderRole::Spam, FolderRole::Sent],
            signed_addresses: SignedAddresses::NotKnown,
            keeps_place_days: Some(7),
            heads_per_page: HEADS_PER_PAGE,
            mails_at_once: MAILS_AT_ONCE,
        }
    }

    #[test]
    fn a_description_that_contradicts_itself_is_found() {
        assert_eq!(description_problems(&good()), [] as [&str; 0]);
        let least = MailboxDescription {
            folders: vec![FolderRole::Inbox],
            keeps_place_days: None,
            heads_per_page: 1,
            mails_at_once: 1,
            ..good()
        };
        assert_eq!(description_problems(&least), [] as [&str; 0]);
        let over = MailboxDescription {
            folders: vec![FolderRole::Sent, FolderRole::Sent],
            keeps_place_days: Some(0),
            heads_per_page: HEADS_PER_PAGE + 1,
            mails_at_once: MAILS_AT_ONCE + 1,
            ..good()
        };
        assert_eq!(description_problems(&over).len(), 5);
        let none = MailboxDescription {
            heads_per_page: 0,
            mails_at_once: 0,
            ..good()
        };
        assert_eq!(description_problems(&none).len(), 2);
    }
}

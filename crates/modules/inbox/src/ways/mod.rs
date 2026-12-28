// SPDX-License-Identifier: Apache-2.0
//! How a message comes here. All ways lead to `save`, which alone writes one.

pub(crate) mod decide;
pub(crate) mod handed;
pub(crate) mod keep;
pub(crate) mod save;
pub(crate) mod take_in;

use ever_pinler_connections_api::AccountId;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{GroupId, SentMail, SentMessageId, TEXT_BYTES, key_in_use};
use ever_pinler_mailbox_api::Attachment;
use ever_pinler_projects_api::ProjectId;
use sea_orm::prelude::Uuid;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::halt::Halt;
use crate::store::messages;
use crate::tables::message;
use crate::tables::words::{Attached, Words};

/// What a message says, as it is kept.
#[derive(Debug, Clone)]
pub(crate) struct Said {
    pub(crate) subject: Option<Words>,
    pub(crate) text: Words,
    /// Whether something was longer than it may be and is cut.
    pub(crate) shortened: bool,
    /// What hangs on it.
    pub(crate) attachments: Option<Attached>,
}

/// The same words without the one character no column takes.
fn storable(words: &str) -> String {
    words.replace('\0', "")
}

impl Said {
    /// Only a text, as another part hands it over. What is too long is cut.
    pub(crate) fn text(text: &str) -> Self {
        let mut kept = storable(text);
        let end = kept.floor_char_boundary(TEXT_BYTES);
        let shortened = end < kept.len();
        kept.truncate(end);
        Self {
            subject: None,
            text: Words(kept),
            shortened,
            attachments: None,
        }
    }

    /// What a mail says, and what hangs on it.
    pub(crate) fn mail(
        subject: &str,
        text: &str,
        is_cut: bool,
        mut attachments: Vec<Attachment>,
    ) -> Self {
        for attachment in &mut attachments {
            attachment.name = storable(&attachment.name);
            attachment.kind = attachment.kind.as_deref().map(storable);
        }
        let said = Self::text(text);
        Self {
            subject: Some(Words(storable(subject))),
            shortened: said.shortened || is_cut,
            attachments: (!attachments.is_empty()).then_some(Attached(attachments)),
            ..said
        }
    }
}

/// What whoever hands over a message calls it. The same key is the same message.
#[derive(Debug, Clone)]
pub(crate) struct Key {
    /// The name in the column. It holds the way and the project, so two ways never share one.
    pub(crate) name: String,
    pub(crate) content: Vec<u8>,
    asked: String,
}

impl Key {
    /// The key of a call that adds something to a project, with everything the call says.
    pub(crate) fn of(
        way: &str,
        project: ProjectId,
        key: &str,
        asked: &impl Serialize,
    ) -> Answer<Self> {
        let content = serde_json::to_vec(asked);
        let content =
            content.map_err(|error| CallError::permanent("no_json", error.to_string()))?;
        Ok(Self {
            name: format!("{way}:{project}:{key}"),
            content: Sha256::digest(content).to_vec(),
            asked: key.to_owned(),
        })
    }

    /// The key of a mail that a service brought through an account. Whatever it brings there under this key later is the
    /// same mail.
    pub(crate) fn of_mail(account: AccountId, key: &str) -> Self {
        let name = format!("mail:{}:{key}", account.0);
        Self {
            content: Sha256::digest(name.as_bytes()).to_vec(),
            name,
            asked: key.to_owned(),
        }
    }

    /// The message that came with this key before. Another content under the same key is a mistake of the caller.
    pub(crate) async fn known(&self, txn: &TenantTxn) -> Result<Option<message::Model>, Halt> {
        let known = messages::by_key(txn, &self.name).await?;
        match known {
            Some(known) if known.key_content.as_deref() == Some(&*self.content) => Ok(Some(known)),
            Some(_) => Err(key_in_use(&self.asked).into()),
            None => Ok(None),
        }
    }
}

/// A mail of ours: a message itself, or the one that somebody answers.
#[derive(Debug, Clone)]
pub(crate) struct OurMail {
    pub(crate) id: SentMessageId,
    pub(crate) sender: Option<Uuid>,
    pub(crate) group: Option<Uuid>,
    pub(crate) version: Option<(String, String, Uuid)>,
}

impl From<&SentMail> for OurMail {
    fn from(mail: &SentMail) -> Self {
        let version = mail.version.as_ref();
        Self {
            id: mail.id,
            sender: Some(mail.sender.uuid()),
            group: mail.group.map(GroupId::uuid),
            version: version.map(|one| (one.module.to_string(), one.kind.to_string(), one.id)),
        }
    }
}

impl OurMail {
    /// The mail a message of ours is.
    pub(crate) fn of(message: message::Model) -> Result<Self, DbErr> {
        let missing = || DbErr::RecordNotFound("a mail of ours without its id".to_owned());
        let version = message.version_module.zip(message.version_kind);
        let version = version.zip(message.version_id);
        Ok(Self {
            id: SentMessageId(message.sent_id.ok_or_else(missing)?),
            sender: message.sender_id,
            group: message.group_id,
            version: version.map(|((module, kind), id)| (module, kind, id)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_two_characters() {
        let kept = Said::text("Tell me\0 more.");
        assert_eq!(
            (kept.text.0.as_str(), kept.shortened),
            ("Tell me more.", false)
        );
        let long = "é".repeat(TEXT_BYTES / 2 + 1);
        let kept = Said::text(&format!("x{long}"));
        assert_eq!((kept.text.0.len(), kept.shortened), (TEXT_BYTES - 1, true));
        assert!(Said::mail("Spring", "Hello", true, Vec::new()).shortened);
    }

    #[test]
    fn a_mail_keeps_what_hangs_on_it_by_name_only() {
        let plan = Attachment {
            name: "plan\0.pdf".to_owned(),
            bytes: 2_000,
            kind: Some("application/pdf".to_owned()),
        };
        let said = Said::mail("Spring\0", "Hello", false, vec![plan]);
        assert_eq!(said.subject, Some(Words("Spring".to_owned())));
        let kept = said.attachments.expect("a file").0;
        assert_eq!((kept[0].name.as_str(), kept[0].bytes), ("plan.pdf", 2_000));
        let said = Said::mail("Spring", "Hello", false, Vec::new());
        assert_eq!(said.attachments, None);
    }

    #[test]
    fn the_same_key_at_another_account_is_another_mail() {
        let [one, other] = [1, 2].map(|id| Key::of_mail(AccountId(Uuid::from_u128(id)), "mail-1"));
        assert_ne!(one.name, other.name);
        assert_ne!(one.content, other.content);
    }

    /// Whatever else is read, a message is written in one place, so that no way forgets a step.
    #[test]
    fn one_file_writes_a_message() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = vec![source];
        let mut writers = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                let name = path.file_name().expect("a name").to_string_lossy();
                if path.is_dir() {
                    folders.push(path);
                } else if name != "tests.rs" {
                    let text = std::fs::read_to_string(&path).expect("a file");
                    // The name is put together, or this file would find itself.
                    if text.contains(&format!("message::{}", "ActiveModel {")) {
                        writers.push(name.into_owned());
                    }
                }
            }
        }
        assert_eq!(writers, ["save.rs"]);
    }
}

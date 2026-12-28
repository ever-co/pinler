// SPDX-License-Identifier: Apache-2.0
//! What an owner of a workspace switches, sets and connects. The host keeps it, so it holds in a deployment without the
//! module that shows it.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::ApiError;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_vault::VaultError;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::directory::Unavailable;
use crate::report::Installed;

/// Why a workspace cannot switch a part off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lock {
    /// The part says so itself: the page that switches things on is its own.
    AlwaysOn,
    /// These running modules do not work without it. Their titles, for a person.
    NeededBy(Vec<String>),
    /// The operator chose it for the whole installation.
    ChosenByOperator,
}

impl Lock {
    /// The sentence a person reads when they try.
    #[must_use]
    pub fn sentence(&self, title: &str) -> String {
        match self {
            Self::AlwaysOn => format!("{title} is always on."),
            Self::NeededBy(titles) => match titles.as_slice() {
                [first @ .., last] if !first.is_empty() => {
                    let first = first.join(", ");
                    format!("{title} stays on, because {first} and {last} need it.")
                }
                one => format!("{title} stays on, because {} needs it.", one.concat()),
            },
            Self::ChosenByOperator => {
                format!("{title} was chosen by the operator for everybody here.")
            }
        }
    }
}

/// The account a workspace saved, without its secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    /// The names of the fields that have a value.
    pub filled: Vec<String>,
    /// The values that are no secret, such as the address of a site.
    pub shown: BTreeMap<String, String>,
    /// When it was saved.
    pub saved_at: OffsetDateTime,
}

/// An account the workspace saved beside the first one, as an owner of the workspace sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreAccountView {
    /// The id a caller names it by.
    pub id: Uuid,
    /// What a person recognises it by.
    pub label: String,
    /// Its fields, the way the first account shows them.
    pub account: AccountView,
}

/// A module or a plugin as an owner of a workspace sees it.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own that a page shows"
)]
pub struct PartView {
    /// What it says about itself.
    pub manifest: Arc<Manifest>,
    /// Whether it is on.
    pub on: bool,
    /// Why it cannot be switched off. None: it can.
    pub lock: Option<Lock>,
    /// Whether it has every setting and credential it needs.
    pub configured: bool,
    /// What it still needs, in a sentence of the plugin for the person who connects it. None: nothing, or a field of its
    /// account is empty, which the form shows.
    pub lacks: Option<String>,
    /// Its settings with every default filled in.
    pub settings: Map<String, Value>,
    /// Whether the workspace can save an account of its own. Where the operator sets a plugin up for everybody, it
    /// cannot, also when the manifest names fields of an account.
    pub takes_account: bool,
    /// The account of the workspace.
    pub account: Option<AccountView>,
    /// The accounts the workspace saved beside the first one, in the order they were saved.
    pub more_accounts: Vec<MoreAccountView>,
    /// Whether it works with the account of the operator, because the workspace saved none.
    pub uses_operators_account: bool,
}

/// Why a change was not made.
#[derive(Debug, thiserror::Error)]
pub enum PartRefusal {
    /// No part of this id runs here.
    #[error("there is no such module or plugin")]
    Unknown,
    /// It cannot be switched off. The sentence says why.
    #[error("{0}")]
    Locked(String),
    /// It works for everybody with what the operator set, so nothing would use the account of a workspace.
    #[error("{0} takes no account of a workspace")]
    TakesNoAccount(String),
    /// Some values are wrong.
    #[error("some values are wrong")]
    Invalid(Vec<FieldProblem>),
    /// The account could not be sealed.
    #[error(transparent)]
    Vault(#[from] VaultError),
    /// The database failed.
    #[error(transparent)]
    Database(#[from] DbErr),
}

impl From<PartRefusal> for ApiError {
    fn from(refusal: PartRefusal) -> Self {
        match refusal {
            PartRefusal::Unknown => Self::from(Problem::not_found(
                "There is no such module or plugin here.",
            )),
            PartRefusal::Locked(sentence) => Self::from(Problem::conflict("always_on", sentence)),
            PartRefusal::TakesNoAccount(title) => {
                let sentence = format!(
                    "{title} takes no account here: the operator sets it up for everybody."
                );
                Self::from(Problem::conflict("takes_no_account", sentence))
            }
            PartRefusal::Invalid(errors) => {
                let sentence = "Some values are not right. Correct them and save again.";
                Self::from(Problem::invalid(sentence, errors))
            }
            PartRefusal::Vault(error) => {
                let sentence = "Keys cannot be saved, because this installation has no key to seal \
                                them with. Whoever runs it can set PINLER_CREDENTIALS_SECRET.";
                Self::from(Problem::unavailable("no_sealing_key", sentence)).log(error)
            }
            PartRefusal::Database(error) => Self::from(error),
        }
    }
}

/// The switches, settings and accounts of a workspace. Every change takes the transaction of the module that makes it, so
/// the module can send its event and write its audit entry with it.
#[async_trait]
pub trait Parts: Send + Sync {
    /// Everything that runs here, modules first, with what the workspace saved.
    async fn list(&self, scope: &TenantScope) -> Result<Vec<PartView>, Unavailable>;

    /// Switches a part on or off.
    async fn switch(&self, txn: &TenantTxn, part: &PartId, on: bool) -> Result<(), PartRefusal>;

    /// Replaces the settings of a part. They are checked against its manifest.
    async fn set(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        values: Map<String, Value>,
    ) -> Result<(), PartRefusal>;

    /// Saves fields of an account. Fields that are not named keep their value, and `None` empties one.
    async fn save_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal>;

    /// Removes the account of a workspace.
    async fn remove_account(&self, txn: &TenantTxn, part: &PartId) -> Result<(), PartRefusal>;

    /// Saves an account beside the first one under this id: a new one, or a new label and new fields for the one with
    /// this id. Fields that are not named keep their value, and `None` empties one. A host that keeps one account per
    /// plugin takes no other.
    async fn save_more_account(
        &self,
        _txn: &TenantTxn,
        part: &PartId,
        _id: Uuid,
        _label: &str,
        _fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::TakesNoAccount(part.to_string()))
    }

    /// Removes an account saved beside the first one. One that is not there is removed already.
    async fn remove_more_account(
        &self,
        _txn: &TenantTxn,
        _part: &PartId,
        _id: Uuid,
    ) -> Result<(), PartRefusal> {
        Ok(())
    }

    /// What runs here, whatever the workspace. It is empty where no host runs.
    fn installed(&self) -> Arc<Installed> {
        Arc::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_others_need_names_them_all() {
        let table: [(&[&str], &str); 3] = [
            (&["Reports"], "People stays on, because Reports needs it."),
            (
                &["Delivery", "Inbox"],
                "People stays on, because Delivery and Inbox need it.",
            ),
            (
                &["Delivery", "E-mails", "Inbox"],
                "People stays on, because Delivery, E-mails and Inbox need it.",
            ),
        ];
        for (titles, sentence) in table {
            let titles = titles.iter().map(|title| (*title).to_owned());
            let lock = Lock::NeededBy(titles.collect());
            assert_eq!(lock.sentence("People"), sentence);
        }
    }
}

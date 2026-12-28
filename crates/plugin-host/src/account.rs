// SPDX-License-Identifier: Apache-2.0
//! The account of a workspace at an outside service: how its fields are sealed, and whose account a call uses.

use std::collections::BTreeMap;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::secret::Secret;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use serde::{Deserialize, Serialize};

/// The fields of an account by their names.
pub(crate) type Account = BTreeMap<String, Secret>;

/// It is part of every seal, so it never changes.
const PURPOSE: &str = "host.part-account";

/// What is inside the seal. The plugin is in it, so a row copied to another plugin opens for nobody.
#[derive(Serialize, Deserialize)]
struct Contents {
    part: String,
    fields: BTreeMap<String, String>,
}

pub(crate) fn seal(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    part: &PartId,
    account: &Account,
) -> Result<Sealed, VaultError> {
    let revealed = account
        .iter()
        .map(|(name, value)| (name.clone(), value.reveal().to_owned()));
    let contents = Contents {
        part: part.to_string(),
        fields: revealed.collect(),
    };
    let text = serde_json::to_string(&contents).map_err(|_| VaultError::NotSealed)?;
    vault.seal(&sealed_for(workspace), &Secret::new(text))
}

pub(crate) fn open(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    part: &PartId,
    sealed: &Sealed,
) -> Result<Account, VaultError> {
    let opened = vault.open(&sealed_for(workspace), sealed)?;
    let contents: Contents =
        serde_json::from_str(opened.reveal()).map_err(|_| VaultError::DoesNotOpen)?;
    if contents.part != part.as_str() {
        return Err(VaultError::DoesNotOpen);
    }
    let fields = contents.fields.into_iter();
    Ok(fields
        .map(|(name, value)| (name, Secret::new(value)))
        .collect())
}

pub(crate) const fn sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, PURPOSE)
}

/// Whether a workspace without an account of its own may use the one of the operator. A person who signed up, or who
/// only looks around, never spends the operator's money.
///
/// A team is one the operator made or let in, and nothing in the product makes one yet. Whoever lets people who signed up
/// make teams changes this first: it would give them the operator's accounts, and the mail servers inside the operator's
/// network with them.
pub(crate) const fn may_use_the_operators(kind: WorkspaceKind) -> bool {
    match kind {
        WorkspaceKind::Operator | WorkspaceKind::Team | WorkspaceKind::Demo => true,
        WorkspaceKind::Personal | WorkspaceKind::Visitor => false,
    }
}

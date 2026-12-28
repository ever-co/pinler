// SPDX-License-Identifier: Apache-2.0
//! The webhooks of a project: addresses on the sites of a customer that hear when an article is published or taken
//! down.
//!
//! A webhook signs with a secret that a person sees once. It is kept sealed, together with the id of its webhook, so a
//! sealed secret that is copied to another row or another workspace opens nothing.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use ever_pinler_webhook_delivery_api::WebhookSecret;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{QueryOrder as _, Select};
use time::OffsetDateTime;
use url::Url;

use crate::tables::kinds::SendState;
use crate::tables::{delivery, webhook};

/// How many webhooks a project has at most.
pub(crate) const MOST: i32 = 10;
/// What the secrets are sealed for. It never changes, or those that are kept stay shut.
const PURPOSE: &str = "content.webhook";

const WHOLE_ADDRESS: &str = "Enter the full address of the webhook, starting with https://.";
const SECURE_ADDRESS: &str = "The webhook address must start with https://.";
const NO_SIGN_IN: &str =
    "Leave the user name and password out of the address. Pinler signs every request instead.";
/// Why an event for a removed webhook goes nowhere.
pub(crate) const REMOVED: &str = "The webhook was removed.";

/// Reads the address of a webhook. `private_hosts` says whether the operator lets webhooks reach sites on the
/// installation's own network, over plain HTTP too.
pub(crate) fn checked_url(written: &str, private_hosts: bool) -> Result<Url, &'static str> {
    let url = Url::parse(written).map_err(|_| WHOLE_ADDRESS)?;
    let is_secure = url.scheme() == "https" || private_hosts && url.scheme() == "http";
    if !is_secure {
        return Err(SECURE_ADDRESS);
    }
    let signs_in =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    if signs_in {
        return Err(NO_SIGN_IN);
    }
    Ok(url)
}

const fn sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, PURPOSE)
}

/// Seals the secret of a new webhook, with the id of the webhook in front.
pub(crate) fn seal(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    id: Uuid,
    secret: &WebhookSecret,
) -> Result<Vec<u8>, VaultError> {
    let text = Secret::new(format!("{id} {}", secret.reveal()));
    vault
        .seal(&sealed_for(workspace), &text)
        .map(|sealed| sealed.0)
}

/// The secret of a webhook. A removed one has none.
pub(crate) fn secret_of(
    vault: &dyn Vault,
    workspace: WorkspaceId,
    row: &webhook::Model,
) -> Result<WebhookSecret, VaultError> {
    let sealed = row.sealed_secret.clone().ok_or(VaultError::DoesNotOpen)?;
    let opened = vault.open(&sealed_for(workspace), &Sealed(sealed))?;
    let id = format!("{} ", row.id);
    let secret = opened.reveal().strip_prefix(&id);
    let secret = secret.and_then(|secret| WebhookSecret::parse(secret).ok());
    secret.ok_or(VaultError::DoesNotOpen)
}

/// Seals the secrets again for the workspace their webhooks move to. A secret that does not open any more, because the
/// operator changed the key, stays as it is: there as here its webhook says that it does not open.
pub(crate) async fn reseal(
    vault: &dyn Vault,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), DbErr> {
    let rows = webhook::Entity::find()
        .filter(webhook::Column::WorkspaceId.eq(from.uuid()))
        .all(txn.conn())
        .await?;
    for row in rows {
        let sealed = row.sealed_secret.map(Sealed);
        let again = sealed.and_then(|sealed| {
            vault
                .reseal(&sealed, &sealed_for(from), &sealed_for(to))
                .ok()
        });
        let Some(again) = again else { continue };
        let values = webhook::ActiveModel {
            sealed_secret: Set(Some(again.0)),
            ..Default::default()
        };
        webhook::Entity::update_many()
            .set(values)
            .filter(webhook::Column::Id.eq(row.id))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// The webhooks of a project that nobody removed.
fn kept(txn: &TenantTxn, project: ProjectId) -> Select<webhook::Entity> {
    webhook::Entity::find()
        .filter(webhook::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(webhook::Column::ProjectId.eq(project.uuid()))
        .filter(webhook::Column::RemovedAt.is_null())
}

/// The webhooks of a project, the oldest first.
pub(crate) async fn all(txn: &TenantTxn, project: ProjectId) -> Result<Vec<webhook::Model>, DbErr> {
    kept(txn, project)
        .order_by_asc(webhook::Column::CreatedAt)
        .order_by_asc(webhook::Column::Id)
        .all(txn.conn())
        .await
}

/// A webhook of a project that nobody removed.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<webhook::Model>, DbErr> {
    let found = kept(txn, project).filter(webhook::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// A webhook in whatever state, for the job that sends to it.
pub(crate) async fn of_delivery(
    txn: &TenantTxn,
    delivery: &delivery::Model,
) -> Result<Option<webhook::Model>, DbErr> {
    let found = webhook::Entity::find_by_id(delivery.webhook_id)
        .filter(webhook::Column::WorkspaceId.eq(txn.scope().workspace().uuid()));
    found.one(txn.conn()).await
}

/// A webhook somebody adds.
#[derive(Debug, Clone)]
pub(crate) struct NewWebhook {
    pub(crate) id: Uuid,
    pub(crate) url: String,
    pub(crate) sealed_secret: Vec<u8>,
}

/// Adds a webhook in the lowest free place. None: the project has as many as it may have.
pub(crate) async fn add(
    txn: &TenantTxn,
    project: ProjectId,
    new: NewWebhook,
    now: OffsetDateTime,
) -> Result<Option<webhook::Model>, DbErr> {
    let place_is_taken = OnConflict::new().do_nothing().to_owned();
    // Somebody who adds one at the same time may take the place first. Then the next free one is tried.
    for _ in 0..MOST {
        let taken = all(txn, project).await?;
        let is_free = |slot: &i32| taken.iter().all(|row| row.slot != Some(*slot));
        let Some(slot) = (1..=MOST).find(is_free) else {
            return Ok(None);
        };
        let row = webhook::ActiveModel {
            id: Set(new.id),
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(project.uuid()),
            slot: Set(Some(slot)),
            url: Set(new.url.clone()),
            sealed_secret: Set(Some(new.sealed_secret.clone())),
            enabled: Set(true),
            removed_at: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };
        webhook::Entity::insert(row)
            .on_conflict(place_is_taken.clone())
            .try_insert()
            .exec_without_returning(txn.conn())
            .await?;
        if let Some(added) = find(txn, project, new.id).await? {
            return Ok(Some(added));
        }
    }
    Ok(None)
}

/// Turns a webhook on or off. None: somebody removed it.
pub(crate) async fn switch(
    txn: &TenantTxn,
    row: &webhook::Model,
    enabled: bool,
    now: OffsetDateTime,
) -> Result<Option<webhook::Model>, DbErr> {
    let values = webhook::ActiveModel {
        enabled: Set(enabled),
        updated_at: Set(now),
        ..Default::default()
    };
    if !change(txn, row.id, values).await? {
        return Ok(None);
    }
    find(txn, ProjectId::from(row.project_id), row.id).await
}

/// Removes a webhook with its secret. What still waits for it fails and says why; what it heard before stays readable
/// in the database. None: somebody else removed it.
pub(crate) async fn remove(
    txn: &TenantTxn,
    row: webhook::Model,
    now: OffsetDateTime,
) -> Result<Option<webhook::Model>, DbErr> {
    let values = webhook::ActiveModel {
        slot: Set(None),
        sealed_secret: Set(None),
        enabled: Set(false),
        removed_at: Set(Some(now)),
        updated_at: Set(now),
        ..Default::default()
    };
    if !change(txn, row.id, values).await? {
        return Ok(None);
    }
    let dropped = delivery::ActiveModel {
        state: Set(SendState::Failed),
        error: Set(Some(REMOVED.to_owned())),
        updated_at: Set(now),
        ..Default::default()
    };
    delivery::Entity::update_many()
        .set(dropped)
        .filter(delivery::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(delivery::Column::WebhookId.eq(row.id))
        .filter(delivery::Column::State.eq(SendState::Queued))
        .exec(txn.conn())
        .await?;
    Ok(Some(webhook::Model {
        slot: None,
        sealed_secret: None,
        enabled: false,
        removed_at: Some(now),
        updated_at: now,
        ..row
    }))
}

async fn change(txn: &TenantTxn, id: Uuid, values: webhook::ActiveModel) -> Result<bool, DbErr> {
    let update = webhook::Entity::update_many()
        .set(values)
        .filter(webhook::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(webhook::Column::Id.eq(id))
        .filter(webhook::Column::RemovedAt.is_null());
    Ok(update.exec(txn.conn()).await?.rows_affected == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_whole_and_secure_and_holds_no_sign_in() {
        let found = checked_url("https://hooks.example.com/pinler", false);
        assert_eq!(
            found.as_ref().map(Url::as_str),
            Ok("https://hooks.example.com/pinler")
        );
        for (written, sentence) in [
            ("not an address", WHOLE_ADDRESS),
            ("hooks.example.com/pinler", WHOLE_ADDRESS),
            ("http://hooks.example.com/pinler", SECURE_ADDRESS),
            ("ftp://hooks.example.com/pinler", SECURE_ADDRESS),
            ("https://user@hooks.example.com/pinler", NO_SIGN_IN),
            ("https://:word@hooks.example.com/pinler", NO_SIGN_IN),
        ] {
            assert_eq!(checked_url(written, false), Err(sentence), "{written}");
        }
    }

    #[test]
    fn plain_http_is_for_operators_who_open_their_own_network() {
        assert!(checked_url("http://127.0.0.1:9/pinler", true).is_ok());
        assert_eq!(checked_url("ftp://127.0.0.1/", true), Err(SECURE_ADDRESS));
    }
}

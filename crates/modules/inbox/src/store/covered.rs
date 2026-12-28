// SPDX-License-Identifier: Apache-2.0
//! When the answers to a sender were read.

use std::collections::HashMap;

use ever_pinler_connections_api::AccountId;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{ReadSpan, SenderId};
use ever_pinler_projects_api::ProjectId;
use sea_orm::QuerySelect as _;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::workspace;
use crate::domain::spans::last_span;
use crate::tables::kinds::{MailboxState, MailboxWay, SignedAddresses};
use crate::tables::{covered, mailbox, mailbox_project};

/// Until when a mailbox saw everything. A service that works hands over a mail the moment it comes in.
const fn seen_until(mailbox: &mailbox::Model, now: OffsetDateTime) -> Option<OffsetDateTime> {
    match (mailbox.way, mailbox.state) {
        (MailboxWay::Service, MailboxState::Works) => Some(now),
        _ => mailbox.read_until,
    }
}

async fn mailboxes_of(
    txn: &TenantTxn,
    rows: &[covered::Model],
) -> Result<HashMap<Uuid, mailbox::Model>, DbErr> {
    use mailbox::Column as M;
    let found = mailbox::Entity::find()
        .filter(M::WorkspaceId.eq(workspace(txn)))
        .filter(M::Id.is_in(rows.iter().map(|row| row.mailbox_id)))
        .all(txn.conn())
        .await?;
    Ok(found.into_iter().map(|one| (one.id, one)).collect())
}

/// The time in which the answers to each of these senders were read without a gap, up to the last moment they were. A
/// sender whose answers nobody ever read is left out.
pub(crate) async fn read_spans(
    txn: &TenantTxn,
    project: ProjectId,
    senders: &[SenderId],
    now: OffsetDateTime,
) -> Result<HashMap<SenderId, ReadSpan>, DbErr> {
    use covered::Column as C;
    if senders.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = covered::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project.uuid()))
        .filter(C::SenderId.is_in(senders.iter().map(|sender| sender.uuid())))
        .all(txn.conn())
        .await?;
    let mailboxes = mailboxes_of(txn, &rows).await?;
    let mut spans: HashMap<SenderId, Vec<ReadSpan>> = HashMap::new();
    for row in rows {
        let mailbox = mailboxes.get(&row.mailbox_id);
        let until = row
            .until
            .or_else(|| mailbox.and_then(|mailbox| seen_until(mailbox, now)));
        // Nobody looked yet since it was connected.
        let Some(until) = until.filter(|until| *until >= row.since) else {
            continue;
        };
        let since = row.since;
        let of_sender = spans.entry(SenderId(row.sender_id)).or_default();
        of_sender.push(ReadSpan { since, until });
    }
    let spans = spans.into_iter();
    Ok(spans
        .filter_map(|(sender, spans)| Some((sender, last_span(spans)?)))
        .collect())
}

/// Whether a mail to an address of ours with a sign in it is read: the answers to this sender are read now, through a
/// mailbox where such a mail arrives.
pub(crate) async fn signed_arrive(
    txn: &TenantTxn,
    project: ProjectId,
    sender: SenderId,
) -> Result<bool, DbErr> {
    use covered::Column as C;
    let rows = covered::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project.uuid()))
        .filter(C::SenderId.eq(sender.uuid()))
        .filter(C::Until.is_null())
        .all(txn.conn())
        .await?;
    let mailboxes = mailboxes_of(txn, &rows).await?;
    let mut mailboxes = mailboxes.values();
    Ok(mailboxes.any(|mailbox| {
        mailbox.state == MailboxState::Works && mailbox.signed == SignedAddresses::Arrive
    }))
}

/// What an account hands over now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Served {
    pub(crate) mailbox: Uuid,
    /// The projects it is read for, at least one.
    pub(crate) projects: Vec<ProjectId>,
}

/// What this account is read for now: nothing when nobody reads it, somebody paused it or it was removed.
pub(crate) async fn served(txn: &TenantTxn, account: AccountId) -> Result<Option<Served>, DbErr> {
    use mailbox_project::Column as C;
    let of_account = mailbox::Entity::find()
        .filter(mailbox::Column::WorkspaceId.eq(workspace(txn)))
        .filter(mailbox::Column::AccountId.eq(account.0))
        .filter(mailbox::Column::State.is_in([MailboxState::Works, MailboxState::NoAnswer]))
        .one(txn.conn())
        .await?;
    let Some(mailbox) = of_account else {
        return Ok(None);
    };
    let found: Vec<Uuid> = mailbox_project::Entity::find()
        .select_only()
        .column(C::ProjectId)
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::MailboxId.eq(mailbox.id))
        .filter(C::Until.is_null())
        .into_tuple()
        .all(txn.conn())
        .await?;
    let projects: Vec<ProjectId> = found.into_iter().map(ProjectId).collect();
    let mailbox = mailbox.id;
    Ok((!projects.is_empty()).then_some(Served { mailbox, projects }))
}

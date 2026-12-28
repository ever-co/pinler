// SPDX-License-Identifier: Apache-2.0
//! Where answers are read, for which projects, and since when for which sender.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey, ForeignKeyAction,
    ForeignKeyCreateStatement, Index, IntoIden, IntoTableRef, Table,
};
use sea_orm_migration::schema::{
    blob, integer, json_binary, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{covered, mailbox, mailbox_project, not_known};

pub(super) struct CreateMailboxes;

impl MigrationName for CreateMailboxes {
    fn name(&self) -> &'static str {
        "m0004_mailboxes"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateMailboxes {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_mailboxes(manager).await?;
        create_projects(manager).await?;
        create_covered(manager).await?;
        create_not_known(manager).await
    }
}

async fn create_mailboxes(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use mailbox::Column as C;
    let mailboxes = Table::create()
        .table(mailbox::Entity)
        .col(uuid(C::Id))
        .col(text(C::Way))
        .col(text_null(C::Plugin))
        .col(uuid(C::AccountId))
        .col(text_null(C::Address))
        .col(text(C::State))
        .col(text_null(C::Reason))
        .col(timestamp_with_time_zone(C::StateSince))
        .col(text(C::Signed))
        .col(timestamp_with_time_zone_null(C::ReadUntil))
        .col(json_binary(C::ConnectedBy))
        .col(timestamp_with_time_zone(C::ConnectedAt))
        .col(integer(C::Turn))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "inbox_mailboxes_way",
            "way IN ('mailbox', 'service') AND (way = 'mailbox') = (plugin IS NOT NULL)",
        ))
        .check(limit(
            "inbox_mailboxes_address",
            "(address IS NOT NULL) = (way = 'mailbox' AND state <> 'removed')",
        ))
        .check(limit(
            "inbox_mailboxes_state",
            "state IN ('works', 'paused', 'stopped', 'no-answer', 'removed')",
        ))
        .check(limit(
            "inbox_mailboxes_signed",
            "signed IN ('arrive', 'do-not-arrive', 'not-known')",
        ))
        .to_owned();
    create_workspace_table(manager, mailboxes).await?;
    let one_an_account = Index::create()
        .name("inbox_mailboxes_one_an_account")
        .table(mailbox::Entity)
        .col(C::WorkspaceId)
        .col(C::AccountId)
        .unique()
        .to_owned();
    manager.create_index(one_an_account).await
}

/// A row about a mailbox goes along with it to another workspace, and is gone before it.
fn of_a_mailbox<T: IntoTableRef, C: IntoIden>(
    name: &str,
    table: T,
    columns: (C, C),
) -> ForeignKeyCreateStatement {
    use mailbox::Column as M;
    ForeignKey::create()
        .name(name)
        .from(table, columns)
        .to(mailbox::Entity, (M::WorkspaceId, M::Id))
        .on_update(ForeignKeyAction::Cascade)
        .to_owned()
}

async fn create_projects(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use mailbox_project::Column as C;
    let mut belongs_to = of_a_mailbox(
        "inbox_mailbox_projects_mailbox",
        mailbox_project::Entity,
        (C::WorkspaceId, C::MailboxId),
    );
    let projects = Table::create()
        .table(mailbox_project::Entity)
        .col(uuid(C::MailboxId))
        .col(uuid(C::ProjectId))
        .col(timestamp_with_time_zone(C::Since))
        .col(timestamp_with_time_zone_null(C::Until))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::MailboxId)
                .col(C::ProjectId)
                .col(C::Since),
        )
        .foreign_key(&mut belongs_to)
        .check(limit("inbox_mailbox_projects_until", "until >= since"))
        .to_owned();
    create_workspace_table(manager, projects).await?;
    let once_at_a_time = Index::create()
        .name("inbox_mailbox_projects_once_at_a_time")
        .table(mailbox_project::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::MailboxId)
        .and_where(Expr::col(C::Until).is_null())
        .unique()
        .to_owned();
    manager.create_index(once_at_a_time).await
}

async fn create_covered(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use covered::Column as C;
    let mut read_in = of_a_mailbox(
        "inbox_covered_mailbox",
        covered::Entity,
        (C::WorkspaceId, C::MailboxId),
    );
    let covered = Table::create()
        .table(covered::Entity)
        .col(uuid(C::ProjectId))
        .col(uuid(C::SenderId))
        .col(uuid(C::MailboxId))
        .col(timestamp_with_time_zone(C::Since))
        .col(timestamp_with_time_zone_null(C::Until))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::ProjectId)
                .col(C::SenderId)
                .col(C::MailboxId)
                .col(C::Since),
        )
        .foreign_key(&mut read_in)
        .check(limit("inbox_covered_until", "until >= since"))
        .to_owned();
    create_workspace_table(manager, covered).await?;
    let once_at_a_time = Index::create()
        .name("inbox_covered_once_at_a_time")
        .table(covered::Entity)
        .col(C::WorkspaceId)
        .col(C::MailboxId)
        .col(C::ProjectId)
        .col(C::SenderId)
        .and_where(Expr::col(C::Until).is_null())
        .unique()
        .to_owned();
    manager.create_index(once_at_a_time).await
}

async fn create_not_known(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use not_known::Column as C;
    let mails = Table::create()
        .table(not_known::Entity)
        .col(blob(C::KeyHash))
        .col(timestamp_with_time_zone(C::FirstAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::KeyHash))
        .check(limit("inbox_not_known_key", "octet_length(key_hash) = 32"))
        .to_owned();
    create_workspace_table(manager, mails).await?;
    let by_age = Index::create()
        .name("inbox_not_known_by_age")
        .table(not_known::Entity)
        .col(C::WorkspaceId)
        .col(C::FirstAt)
        .to_owned();
    manager.create_index(by_age).await
}

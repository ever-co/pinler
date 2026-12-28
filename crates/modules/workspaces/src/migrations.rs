// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.
//!
//! The ids of people point at no table, because people belong to another module.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{
    Check, Expr, ForeignKey, ForeignKeyAction, ForeignKeyCreateStatement, Index, Table,
};
use sea_orm_migration::schema::{
    blob, blob_uniq, pk_uuid, text, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
    uuid_null, uuid_uniq,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{digest, invitation, key, member};

/// The three roles, as a rule of the database.
const ROLES: &str = "role IN ('owner', 'editor', 'viewer')";

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateWorkspaces), Box::new(LetKeysApprove)]
}

struct CreateWorkspaces;

impl MigrationName for CreateWorkspaces {
    fn name(&self) -> &'static str {
        "m0001_people_of_workspaces"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateWorkspaces {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_members(manager).await?;
        create_invitations(manager).await?;
        create_keys(manager).await?;
        create_digests(manager).await
    }
}

struct LetKeysApprove;

impl MigrationName for LetKeysApprove {
    fn name(&self) -> &'static str {
        "m0002_keys_that_approve"
    }
}

/// The keys from before have no right.
#[async_trait::async_trait]
impl MigrationTrait for LetKeysApprove {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let keys = Table::alter()
            .table(key::Entity)
            .add_column(uuid_null(key::Column::ApprovalBy))
            .to_owned();
        manager.alter_table(keys).await
    }
}

async fn create_members(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut one_row_each = Index::create()
        .primary()
        .name("workspaces_members_pkey")
        .col(member::Column::WorkspaceId)
        .col(member::Column::PersonId)
        .to_owned();
    let members = Table::create()
        .table(member::Entity)
        .col(uuid(member::Column::WorkspaceId))
        .col(uuid(member::Column::PersonId))
        .col(text(member::Column::Role))
        .col(uuid_null(member::Column::InvitedBy))
        .col(timestamp_with_time_zone(member::Column::CreatedAt))
        .primary_key(&mut one_row_each)
        .foreign_key(&mut goes_with_workspace("workspaces_members"))
        .check(limit("workspaces_members_role", ROLES))
        .to_owned();
    manager.create_table(members).await?;
    let by_person = Index::create()
        .name("workspaces_members_by_person")
        .table(member::Entity)
        .col(member::Column::PersonId)
        .col(member::Column::CreatedAt)
        .to_owned();
    manager.create_index(by_person).await
}

async fn create_invitations(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let invitations = Table::create()
        .table(invitation::Entity)
        .col(pk_uuid(invitation::Column::Id))
        .col(uuid(invitation::Column::WorkspaceId))
        .col(text(invitation::Column::Role))
        .col(blob_uniq(invitation::Column::TokenDigest))
        .col(uuid_null(invitation::Column::CreatedBy))
        .col(timestamp_with_time_zone(invitation::Column::CreatedAt))
        .col(timestamp_with_time_zone(invitation::Column::EndsAt))
        .col(uuid_null(invitation::Column::AcceptedBy))
        .col(timestamp_with_time_zone_null(
            invitation::Column::AcceptedAt,
        ))
        .col(timestamp_with_time_zone_null(invitation::Column::RevokedAt))
        .foreign_key(&mut goes_with_workspace("workspaces_invitations"))
        .check(limit("workspaces_invitations_role", ROLES))
        .check(limit(
            "workspaces_invitations_digest",
            "octet_length(token_digest) = 32",
        ))
        .check(limit(
            "workspaces_invitations_end",
            "ends_at > created_at AND (accepted_at IS NULL OR revoked_at IS NULL)",
        ))
        .to_owned();
    manager.create_table(invitations).await?;
    let in_order = Index::create()
        .name("workspaces_invitations_in_order")
        .table(invitation::Entity)
        .col(invitation::Column::WorkspaceId)
        .col(invitation::Column::CreatedAt)
        .to_owned();
    manager.create_index(in_order).await
}

async fn create_keys(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let keys = Table::create()
        .table(key::Entity)
        .col(pk_uuid(key::Column::Id))
        .col(uuid(key::Column::PersonId))
        .col(text(key::Column::Name))
        .col(text(key::Column::Scope))
        .col(timestamp_with_time_zone(key::Column::CreatedAt))
        .col(timestamp_with_time_zone(key::Column::EndsAt))
        .col(timestamp_with_time_zone_null(key::Column::RevokedAt))
        .check(limit(
            "workspaces_integration_keys_name",
            "char_length(name) BETWEEN 1 AND 80",
        ))
        .check(limit(
            "workspaces_integration_keys_scope",
            "scope IN ('read', 'research')",
        ))
        .check(limit(
            "workspaces_integration_keys_end",
            "ends_at > created_at",
        ))
        .to_owned();
    create_workspace_table(manager, keys).await?;
    let in_order = Index::create()
        .name("workspaces_integration_keys_in_order")
        .table(key::Entity)
        .col(key::Column::WorkspaceId)
        .col(key::Column::PersonId)
        .col(key::Column::CreatedAt)
        .to_owned();
    manager.create_index(in_order).await
}

async fn create_digests(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_key = ForeignKey::create()
        .name("workspaces_key_digests_key")
        .from(digest::Entity, digest::Column::KeyId)
        .to(key::Entity, key::Column::Id)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let digests = Table::create()
        .table(digest::Entity)
        .col(blob(digest::Column::Digest).primary_key())
        .col(uuid_uniq(digest::Column::KeyId))
        .col(uuid(digest::Column::WorkspaceId))
        .col(uuid(digest::Column::PersonId))
        .foreign_key(&mut of_key)
        .foreign_key(&mut goes_with_workspace("workspaces_key_digests"))
        .check(limit(
            "workspaces_key_digests_digest",
            "octet_length(digest) = 32",
        ))
        .to_owned();
    manager.create_table(digests).await?;
    let by_person = Index::create()
        .name("workspaces_key_digests_by_person")
        .table(digest::Entity)
        .col(digest::Column::PersonId)
        .to_owned();
    manager.create_index(by_person).await
}

/// These rows mean nothing without their workspace.
fn goes_with_workspace(table: &str) -> ForeignKeyCreateStatement {
    let mut reference = reference_to_workspace(table);
    reference.on_delete(ForeignKeyAction::Cascade);
    reference
}

/// A rule of the database, in its own words.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}

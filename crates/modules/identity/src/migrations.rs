// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::DbErr;
use sea_orm::sea_query::{
    Alias, Check, Expr, ForeignKey, ForeignKeyAction, ForeignKeyCreateStatement, Index,
    IndexCreateStatement, IntoIden, Table, TableCreateStatement,
};
use sea_orm_migration::schema::{
    blob, blob_null, blob_uniq, boolean, integer, pk_uuid, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null, uuid_uniq,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{
    attempt, connection, demo_state, ended_key_session, link, password, person, rate_window,
    session, visitor_start,
};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreatePeople)]
}

struct CreatePeople;

impl MigrationName for CreatePeople {
    fn name(&self) -> &'static str {
        "m0001_people"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePeople {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            people(),
            passwords(),
            connections(),
            sessions(),
            ended_key_sessions(),
            links(),
            attempts(),
            visitor_starts(),
            rate_windows(),
            demo_state(),
        ] {
            manager.create_table(table).await?;
        }
        for index in indexes() {
            manager.create_index(index).await?;
        }
        Ok(())
    }
}

fn people() -> TableCreateStatement {
    Table::create()
        .table(person::Entity)
        .col(pk_uuid(person::Column::Id))
        .col(text(person::Column::Kind))
        .col(text(person::Column::Name))
        .col(text_null(person::Column::Email).unique_key())
        .col(boolean(person::Column::EmailProven))
        .col(text_null(person::Column::Picture))
        .col(uuid_null(person::Column::PersonalWorkspaceId).unique_key())
        .col(timestamp_with_time_zone(person::Column::CreatedAt))
        .col(timestamp_with_time_zone(person::Column::UpdatedAt))
        .foreign_key(
            to_workspace("identity_people", person::Column::PersonalWorkspaceId)
                .on_delete(ForeignKeyAction::SetNull),
        )
        .check(limit(
            "identity_people_kind",
            "kind IN ('account', 'visitor')",
        ))
        .check(limit(
            "identity_people_email",
            "(kind = 'account') = (email IS NOT NULL) AND email !~ '[A-Z[:space:]]'",
        ))
        .check(limit(
            "identity_people_proven",
            "email IS NOT NULL OR NOT email_proven",
        ))
        .to_owned()
}

fn passwords() -> TableCreateStatement {
    Table::create()
        .table(password::Entity)
        .col(pk_uuid(password::Column::Id))
        .col(uuid_uniq(password::Column::PersonId))
        .col(text(password::Column::Hash))
        .col(timestamp_with_time_zone(password::Column::CreatedAt))
        .col(timestamp_with_time_zone(password::Column::ChangedAt))
        .foreign_key(&mut to_person(
            "identity_passwords",
            password::Column::PersonId,
        ))
        .check(limit("identity_passwords_hash", "hash LIKE '$%$%$%'"))
        .to_owned()
}

fn connections() -> TableCreateStatement {
    Table::create()
        .table(connection::Entity)
        .col(pk_uuid(connection::Column::Id))
        .col(uuid(connection::Column::PersonId))
        .col(text(connection::Column::Provider))
        .col(text(connection::Column::Subject))
        .col(text_null(connection::Column::Scope))
        .col(blob_null(connection::Column::AccessToken))
        .col(blob_null(connection::Column::RefreshToken))
        .col(blob_null(connection::Column::IdToken))
        .col(timestamp_with_time_zone_null(
            connection::Column::AccessEndsAt,
        ))
        .col(timestamp_with_time_zone_null(
            connection::Column::RefreshEndsAt,
        ))
        .col(timestamp_with_time_zone(connection::Column::CreatedAt))
        .col(timestamp_with_time_zone(connection::Column::UpdatedAt))
        .foreign_key(&mut to_person(
            "identity_connections",
            connection::Column::PersonId,
        ))
        .check(limit(
            "identity_connections_subject",
            "provider <> '' AND subject <> ''",
        ))
        .to_owned()
}

fn sessions() -> TableCreateStatement {
    Table::create()
        .table(session::Entity)
        .col(pk_uuid(session::Column::Id))
        .col(uuid(session::Column::PersonId))
        .col(blob_uniq(session::Column::TokenDigest))
        .col(boolean(session::Column::Remembered))
        .col(text_null(session::Column::NetworkAddress))
        .col(text_null(session::Column::Browser))
        .col(timestamp_with_time_zone(session::Column::CreatedAt))
        .col(timestamp_with_time_zone(session::Column::EndsAt))
        .foreign_key(&mut to_person(
            "identity_sessions",
            session::Column::PersonId,
        ))
        .check(limit(
            "identity_sessions_digest",
            "octet_length(token_digest) = 32",
        ))
        .check(limit("identity_sessions_end", "ends_at > created_at"))
        .to_owned()
}

fn ended_key_sessions() -> TableCreateStatement {
    Table::create()
        .table(ended_key_session::Entity)
        .col(blob(ended_key_session::Column::Digest).primary_key())
        .col(timestamp_with_time_zone(ended_key_session::Column::EndsAt))
        .check(limit(
            "identity_ended_key_sessions_digest",
            "octet_length(digest) = 32",
        ))
        .to_owned()
}

fn links() -> TableCreateStatement {
    Table::create()
        .table(link::Entity)
        .col(pk_uuid(link::Column::Id))
        .col(text(link::Column::Kind))
        .col(blob_uniq(link::Column::TokenDigest))
        .col(uuid_null(link::Column::PersonId))
        .col(text(link::Column::Email))
        .col(text_null(link::Column::ReturnTo))
        .col(timestamp_with_time_zone(link::Column::CreatedAt))
        .col(timestamp_with_time_zone(link::Column::EndsAt))
        .col(timestamp_with_time_zone_null(link::Column::UsedAt))
        .foreign_key(&mut to_person("identity_links", link::Column::PersonId))
        .check(limit(
            "identity_links_kind",
            "kind IN ('proof', 'reset', 'sign_in') AND (kind = 'sign_in' OR person_id IS NOT NULL)",
        ))
        .check(limit(
            "identity_links_digest",
            "octet_length(token_digest) = 32",
        ))
        .check(limit("identity_links_email", "email !~ '[A-Z[:space:]]'"))
        .check(limit("identity_links_end", "ends_at > created_at"))
        .to_owned()
}

fn attempts() -> TableCreateStatement {
    let mut to_session = ForeignKey::create()
        .name("identity_attempts_session")
        .from(attempt::Entity, attempt::Column::SessionId)
        .to(session::Entity, session::Column::Id)
        .on_delete(ForeignKeyAction::SetNull)
        .to_owned();
    Table::create()
        .table(attempt::Entity)
        .col(pk_uuid(attempt::Column::Id))
        .col(blob_uniq(attempt::Column::StateDigest))
        .col(text(attempt::Column::Provider))
        .col(text(attempt::Column::Purpose))
        .col(uuid_null(attempt::Column::PersonId))
        .col(uuid_null(attempt::Column::SessionId))
        .col(blob_null(attempt::Column::ProofKey))
        .col(blob_null(attempt::Column::Nonce))
        .col(text(attempt::Column::ReturnTo))
        .col(text_null(attempt::Column::ErrorTo))
        .col(timestamp_with_time_zone(attempt::Column::CreatedAt))
        .col(timestamp_with_time_zone(attempt::Column::EndsAt))
        .foreign_key(&mut to_person(
            "identity_attempts",
            attempt::Column::PersonId,
        ))
        .foreign_key(&mut to_session)
        .check(limit(
            "identity_attempts_purpose",
            "purpose = 'sign_in' AND person_id IS NULL AND session_id IS NULL \
             OR purpose = 'connect' AND person_id IS NOT NULL",
        ))
        .check(limit(
            "identity_attempts_digest",
            "octet_length(state_digest) = 32",
        ))
        .check(limit("identity_attempts_end", "ends_at > created_at"))
        .to_owned()
}

fn visitor_starts() -> TableCreateStatement {
    Table::create()
        .table(visitor_start::Entity)
        .col(pk_uuid(visitor_start::Column::Id))
        .col(uuid_uniq(visitor_start::Column::PersonId))
        .col(uuid_uniq(visitor_start::Column::VisitorWorkspaceId))
        .col(blob(visitor_start::Column::NetworkKey))
        .col(blob_uniq(visitor_start::Column::Challenge))
        .col(integer(visitor_start::Column::ProjectsTaken))
        .col(integer(visitor_start::Column::RunsTaken))
        .col(timestamp_with_time_zone(visitor_start::Column::CreatedAt))
        .col(timestamp_with_time_zone(visitor_start::Column::EndsAt))
        .foreign_key(&mut to_person(
            "identity_visitor_starts",
            visitor_start::Column::PersonId,
        ))
        .foreign_key(
            to_workspace(
                "identity_visitor_starts",
                visitor_start::Column::VisitorWorkspaceId,
            )
            .on_delete(ForeignKeyAction::Cascade),
        )
        .check(limit(
            "identity_visitor_starts_digests",
            "octet_length(network_key) = 32 AND octet_length(challenge) = 16",
        ))
        .check(limit(
            "identity_visitor_starts_counts",
            "projects_taken >= 0 AND runs_taken >= 0",
        ))
        .check(limit("identity_visitor_starts_end", "ends_at > created_at"))
        .to_owned()
}

fn rate_windows() -> TableCreateStatement {
    Table::create()
        .table(rate_window::Entity)
        .col(blob(rate_window::Column::Key).primary_key())
        .col(integer(rate_window::Column::Count))
        .col(timestamp_with_time_zone(rate_window::Column::BeganAt))
        .col(timestamp_with_time_zone(rate_window::Column::EndsAt))
        .check(limit(
            "identity_rate_windows_key",
            "octet_length(key) = 32 AND count > 0 AND ends_at > began_at",
        ))
        .to_owned()
}

fn demo_state() -> TableCreateStatement {
    Table::create()
        .table(demo_state::Entity)
        .col(pk_uuid(demo_state::Column::WorkspaceId))
        .col(timestamp_with_time_zone(demo_state::Column::FilledAt))
        .foreign_key(
            to_workspace("identity_demo_state", demo_state::Column::WorkspaceId)
                .on_delete(ForeignKeyAction::Cascade),
        )
        .to_owned()
}

fn indexes() -> [IndexCreateStatement; 12] {
    let named = |name: &'static str| Index::create().name(name).to_owned();
    [
        named("identity_connections_identity")
            .table(connection::Entity)
            .col(connection::Column::Provider)
            .col(connection::Column::Subject)
            .unique()
            .to_owned(),
        named("identity_connections_by_person")
            .table(connection::Entity)
            .col(connection::Column::PersonId)
            .to_owned(),
        named("identity_sessions_by_person")
            .table(session::Entity)
            .col(session::Column::PersonId)
            .to_owned(),
        named("identity_sessions_by_end")
            .table(session::Entity)
            .col(session::Column::EndsAt)
            .to_owned(),
        named("identity_ended_key_sessions_by_end")
            .table(ended_key_session::Entity)
            .col(ended_key_session::Column::EndsAt)
            .to_owned(),
        named("identity_links_by_person")
            .table(link::Entity)
            .col(link::Column::PersonId)
            .to_owned(),
        named("identity_links_by_end")
            .table(link::Entity)
            .col(link::Column::EndsAt)
            .to_owned(),
        named("identity_attempts_by_session")
            .table(attempt::Entity)
            .col(attempt::Column::SessionId)
            .to_owned(),
        named("identity_attempts_by_end")
            .table(attempt::Entity)
            .col(attempt::Column::EndsAt)
            .to_owned(),
        named("identity_visitor_starts_by_network")
            .table(visitor_start::Entity)
            .col(visitor_start::Column::NetworkKey)
            .col(visitor_start::Column::CreatedAt)
            .to_owned(),
        named("identity_visitor_starts_by_end")
            .table(visitor_start::Entity)
            .col(visitor_start::Column::EndsAt)
            .to_owned(),
        named("identity_rate_windows_by_end")
            .table(rate_window::Entity)
            .col(rate_window::Column::EndsAt)
            .to_owned(),
    ]
}

/// What belongs to a person ends with them.
fn to_person(table: &'static str, column: impl IntoIden) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(format!("{table}_person"))
        .from(Alias::new(table), column)
        .to(person::Entity, person::Column::Id)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned()
}

/// A reference to the list of workspaces, which says itself what happens when the workspace goes.
fn to_workspace(table: &'static str, column: impl IntoIden) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(format!("{table}_workspace"))
        .from(Alias::new(table), column)
        .to(Alias::new("host_workspaces"), Alias::new("id"))
        .to_owned()
}

/// A rule of the database, in its own words.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}

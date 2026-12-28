// SPDX-License-Identifier: Apache-2.0
//! The tables of audit entries: one for changes in a workspace, which only that workspace reads, and one for changes of
//! the installation. An entry is never changed and never removed on its own.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::{IdGenerator, KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::CallerKind;
use ever_pinler_db::{DbErr, Txn, create_workspace_table};
use sea_orm::IntoActiveModel;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, IntoTableRef, Table, TableCreateStatement};
use sea_orm_migration::schema::{json_binary, pk_uuid, text, timestamp_with_time_zone, uuid_null};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};
use serde_json::Value;

use crate::{Actor, AuditEntry, AuditLog, Door};

pub(crate) mod of_workspace {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_audit")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) module: String,
        pub(crate) entry_type: String,
        pub(crate) happened_at: TimeDateTimeWithTimeZone,
        pub(crate) actor: String,
        pub(crate) person_id: Option<Uuid>,
        pub(crate) key_id: Option<Uuid>,
        pub(crate) door: String,
        pub(crate) record: Option<Uuid>,
        pub(crate) details: Json,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) mod of_installation {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_installation_audit")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) module: String,
        pub(crate) entry_type: String,
        pub(crate) happened_at: TimeDateTimeWithTimeZone,
        pub(crate) actor: String,
        pub(crate) person_id: Option<Uuid>,
        pub(crate) key_id: Option<Uuid>,
        pub(crate) door: String,
        pub(crate) record: Option<Uuid>,
        pub(crate) details: Json,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

impl of_installation::Model {
    fn in_workspace(self, workspace: WorkspaceId) -> of_workspace::Model {
        of_workspace::Model {
            id: self.id,
            workspace_id: workspace.uuid(),
            module: self.module,
            entry_type: self.entry_type,
            happened_at: self.happened_at,
            actor: self.actor,
            person_id: self.person_id,
            key_id: self.key_id,
            door: self.door,
            record: self.record,
            details: self.details,
        }
    }
}

/// The tables of audit entries.
#[derive(Clone)]
pub struct AuditTable {
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
}

impl AuditTable {
    /// With the time and the ids of the server.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, ids: Arc<dyn IdGenerator>) -> Self {
        Self { clock, ids }
    }
}

impl std::fmt::Debug for AuditTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AuditTable")
    }
}

#[async_trait]
impl AuditLog for AuditTable {
    async fn write(&self, txn: &Txn, module: &ModuleId, entry: AuditEntry) -> Result<(), DbErr> {
        let (actor, person, key) = match entry.actor {
            Actor::Platform => ("platform", None, None),
            Actor::Caller { kind, person, key } => (word_of_caller(kind), person, key),
        };
        let row = of_installation::Model {
            id: self.ids.next(),
            module: module.to_string(),
            entry_type: entry.entry_type.to_string(),
            happened_at: self.clock.now(),
            actor: actor.to_owned(),
            person_id: person.map(PersonId::uuid),
            key_id: key.map(KeyId::uuid),
            door: word_of_door(entry.door).to_owned(),
            record: entry.record,
            details: Value::Object(entry.details),
        };
        if let Some(workspace) = txn.workspace() {
            let row = row.in_workspace(workspace).into_active_model();
            let insert = of_workspace::Entity::insert(row.reset_all());
            return insert.exec_without_returning(txn.conn()).await.map(drop);
        }
        let insert = of_installation::Entity::insert(row.into_active_model().reset_all());
        insert.exec_without_returning(txn.conn()).await.map(drop)
    }
}

/// The word of a kind of caller in the table. It stays, whatever the kind is called in code.
const fn word_of_caller(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::LocalOwner => "local-owner",
        CallerKind::Account => "account",
        CallerKind::Visitor => "visitor",
        CallerKind::OperatorKey => "operator-key",
        CallerKind::IntegrationKey => "integration-key",
        CallerKind::DemoRole => "demo-role",
        CallerKind::PublicLink => "public-link",
        CallerKind::Assistant => "assistant",
    }
}

const fn word_of_door(door: Door) -> &'static str {
    match door {
        Door::Api => "api",
        Door::Tool => "tool",
        Door::Platform => "platform",
    }
}

pub(crate) struct CreateAudit;

impl MigrationName for CreateAudit {
    fn name(&self) -> &'static str {
        "m0002_audit"
    }
}

/// The columns both tables have.
fn entries(table: impl IntoTableRef) -> TableCreateStatement {
    use of_installation::Column;
    Table::create()
        .table(table)
        .col(pk_uuid(Column::Id))
        .col(text(Column::Module))
        .col(text(Column::EntryType))
        .col(timestamp_with_time_zone(Column::HappenedAt))
        .col(text(Column::Actor))
        .col(uuid_null(Column::PersonId))
        .col(uuid_null(Column::KeyId))
        .col(text(Column::Door))
        .col(uuid_null(Column::Record))
        .col(json_binary(Column::Details))
        .to_owned()
}

#[async_trait]
impl MigrationTrait for CreateAudit {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let of_installation = entries(of_installation::Entity);
        manager.create_table(of_installation).await?;
        create_workspace_table(manager, entries(of_workspace::Entity)).await?;
        let newest = Index::create()
            .name("host_audit_by_workspace")
            .table(of_workspace::Entity)
            .col(of_workspace::Column::WorkspaceId)
            .col(of_workspace::Column::Id)
            .to_owned();
        manager.create_index(newest).await?;
        let by_record = Index::create()
            .name("host_audit_by_record")
            .table(of_workspace::Entity)
            .col(of_workspace::Column::WorkspaceId)
            .col(of_workspace::Column::Record)
            .to_owned();
        manager.create_index(by_record).await
    }
}

// SPDX-License-Identifier: Apache-2.0
//! Records of other parts that show in the inbox too. The part keeps its record and says how it stands, and here is only
//! which record it is, when it changed and whether it waits.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_inbox_api::{ElsewhereDecl, InboxElsewhere, NoteElsewhere, unknown_kind};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;

use crate::service::of_caller;
use crate::store::workspace;
use crate::tables::elsewhere;
use crate::tables::elsewhere::Column as C;

/// `inbox.elsewhere@1`.
pub(crate) struct ElsewhereService(pub(crate) ModuleContext);

#[async_trait]
impl InboxElsewhere for ElsewhereService {
    async fn note(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: NoteElsewhere,
    ) -> Answer<Nothing> {
        let txn = of_caller(call, transaction)?;
        let scope = call.scope()?;
        let kinds = self.0.declared::<ElsewhereDecl>(&scope).all().await;
        let kinds = kinds.map_err(|error| CallError::retry("not_available", error.to_string()))?;
        if !kinds.iter().any(|kind| kind.what.is_of(&asked.record)) {
            return Err(unknown_kind(&asked.record));
        }
        keep(txn, asked).await.map_err(unanswered)?;
        Ok(Nothing {})
    }
}

/// Keeps how a record stands now, or takes its row away. The last call counts.
async fn keep(txn: &TenantTxn, asked: NoteElsewhere) -> Result<(), DbErr> {
    let (project, record) = (asked.project, asked.record);
    let Some(shows) = asked.shows else {
        let gone = elsewhere::Entity::delete_many()
            .filter(C::WorkspaceId.eq(workspace(txn)))
            .filter(C::ProjectId.eq(project.uuid()))
            .filter(C::Module.eq(record.module.as_str()))
            .filter(C::Kind.eq(record.kind.as_str()))
            .filter(C::RecordId.eq(record.id));
        return gone.exec(txn.conn()).await.map(drop);
    };
    let row = elsewhere::ActiveModel {
        workspace_id: Set(workspace(txn)),
        project_id: Set(project.uuid()),
        module: Set(record.module.to_string()),
        kind: Set(record.kind.to_string()),
        record_id: Set(record.id),
        contact_id: Set(shows.contact.map(ContactId::uuid)),
        waits: Set(shows.waits),
        changed_at: Set(shows.at),
    };
    let same = [
        C::WorkspaceId,
        C::ProjectId,
        C::Module,
        C::Kind,
        C::RecordId,
    ];
    let newer = OnConflict::columns(same)
        .update_columns([C::ContactId, C::Waits, C::ChangedAt])
        .to_owned();
    elsewhere::Entity::insert(row)
        .on_conflict(newer)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: Apache-2.0
//! What happens to the conversations when a workspace is exported, erased or moved.

mod about_one;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{Txn, erase_rows, move_rows, page_by};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::keys;
use crate::tables::{
    CONVERSATIONS, COVERED, ELSEWHERE, KEYS, MAILBOX_PROJECTS, MAILBOXES, MESSAGES, NOT_KNOWN,
    SORTINGS, TEXTS, declared,
};

/// The tables that leave as they are, each with the columns of its key. No two rows are equal in all of them, so no row is
/// missed between two pages.
const ORDERED: [(TableName, &[&str]); 9] = [
    (CONVERSATIONS, &["id"]),
    (MESSAGES, &["id"]),
    (TEXTS, &["message_id"]),
    (SORTINGS, &["id"]),
    (MAILBOXES, &["id"]),
    (MAILBOX_PROJECTS, &["mailbox_id", "project_id", "since"]),
    (COVERED, &["project_id", "sender_id", "mailbox_id", "since"]),
    (NOT_KNOWN, &["key_hash"]),
    (ELSEWHERE, &["project_id", "module", "kind", "record_id"]),
];

pub(crate) struct InboxPlan;

#[async_trait]
impl DataPlan for InboxPlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::Held(Arc::new(Self))
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for (table, order) in ORDERED {
            for page in 0.. {
                let rows = page_by(txn, &table, workspace, order, page).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    sink.row(&table, row).await?;
                }
            }
        }
        keys::export(txn, workspace, sink).await
    }

    /// What a message says goes before the message, and the messages before their conversation. With the same order goes
    /// what a mailbox was read for.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        let children_first = [
            ELSEWHERE,
            NOT_KNOWN,
            COVERED,
            MAILBOX_PROJECTS,
            MAILBOXES,
            SORTINGS,
            TEXTS,
            MESSAGES,
            CONVERSATIONS,
            KEYS,
        ];
        for table in children_first {
            erase_rows(txn, &table, workspace).await?;
        }
        Ok(())
    }

    /// The messages go along with their conversation, and what they say goes along with them. So does what is read in a
    /// mailbox.
    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        for table in [CONVERSATIONS, MAILBOXES, NOT_KNOWN, ELSEWHERE] {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(keys::relocate(cx, txn, from, to).await?)
    }
}

#[cfg(test)]
mod tests {
    use sea_orm::{EntityTrait, IdenStatic as _, Iterable as _};

    use super::*;
    use crate::tables::{
        conversation, covered, elsewhere, mailbox, mailbox_project, message, not_known, sorting,
        text,
    };

    fn key_of<E: EntityTrait>(_: E) -> Vec<String> {
        let columns = E::PrimaryKey::iter().map(|column| column.as_str().to_owned());
        columns.filter(|name| name != "workspace_id").collect()
    }

    #[test]
    fn a_page_ends_at_the_whole_key_of_a_row() {
        let keys = [
            key_of(conversation::Entity),
            key_of(message::Entity),
            key_of(text::Entity),
            key_of(sorting::Entity),
            key_of(mailbox::Entity),
            key_of(mailbox_project::Entity),
            key_of(covered::Entity),
            key_of(not_known::Entity),
            key_of(elsewhere::Entity),
        ];
        for ((table, order), key) in ORDERED.iter().zip(keys) {
            assert_eq!(*order, key, "{table}");
        }
    }
}

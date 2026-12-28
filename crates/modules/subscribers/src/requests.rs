// SPDX-License-Identifier: Apache-2.0
//! The sign-ups that were taken under a name. The same name brings the same answer, and nothing happens twice.

use ever_pinler_db::DbErr;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, TryInsertResult};
use time::Duration;

use crate::tables::kinds::StoredOutcome;
use crate::tables::request::{self, Column as C};
use crate::work::Work;

/// A sign-up with the name its caller gave it.
#[derive(Debug, Clone)]
pub(crate) struct Named {
    /// The key of the site. An id of zeros for another part of Pinler.
    pub(crate) caller: Uuid,
    pub(crate) name: String,
    /// SHA-256 of everything it said.
    pub(crate) content: [u8; 32],
    /// How long the name stands for it.
    pub(crate) keep: Duration,
}

/// What is known of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Before {
    /// Nothing.
    New,
    /// It stood for the same sign-up, and this came of it. Nothing: their address is none.
    Same(Option<StoredOutcome>),
    /// It stands for another one.
    Other,
}

impl Named {
    fn row(&self, work: &Work<'_>) -> Condition {
        Condition::all()
            .add(C::WorkspaceId.eq(work.workspace()))
            .add(C::CallerId.eq(self.caller))
            .add(C::Name.eq(self.name.as_str()))
    }

    /// What this name stood for. One whose time is over stands for nothing.
    pub(crate) async fn before(&self, work: &Work<'_>) -> Result<Before, DbErr> {
        let known = request::Entity::find()
            .filter(self.row(work))
            .one(work.txn.conn())
            .await?;
        let Some(known) = known.filter(|row| work.now() < row.keep_until) else {
            return Ok(Before::New);
        };
        if known.content == self.content {
            return Ok(Before::Same(known.outcome));
        }
        Ok(Before::Other)
    }

    /// Takes the name. False when somebody else took it at this moment: what they wrote can be read now.
    pub(crate) async fn take(&self, work: &Work<'_>) -> Result<bool, DbErr> {
        let now = work.now();
        request::Entity::delete_many()
            .filter(self.row(work).add(C::KeepUntil.lte(now)))
            .exec(work.txn.conn())
            .await?;
        let row = request::ActiveModel {
            workspace_id: Set(work.workspace()),
            caller_id: Set(self.caller),
            name: Set(self.name.clone()),
            content: Set(self.content.to_vec()),
            outcome: Set(None),
            created_at: Set(now),
            keep_until: Set(now + self.keep),
        };
        let insert = request::Entity::insert(row).on_conflict_do_nothing();
        let added = insert.exec_without_returning(work.txn.conn()).await?;
        Ok(matches!(added, TryInsertResult::Inserted(1)))
    }

    /// Notes what came of it.
    pub(crate) async fn ends(
        &self,
        work: &Work<'_>,
        outcome: Option<StoredOutcome>,
    ) -> Result<(), DbErr> {
        request::Entity::update_many()
            .col_expr(C::Outcome, Expr::value(outcome))
            .filter(self.row(work))
            .exec(work.txn.conn())
            .await
            .map(drop)
    }
}

// SPDX-License-Identifier: Apache-2.0
//! The product cards and the sponsored blocks of the answers of a filter, among the answers still kept.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{FromQueryResult, JoinType, QueryOrder, QuerySelect};

use super::browse::{of_days, to_slot};
use super::figures::{Days, Filter};
use crate::tables::answers::{answer, answer_extra};
use crate::tables::kinds::ExtraKind;

/// A block as it is stored, with the prompt of its answer.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Stored {
    pub(crate) answer_id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) title: String,
    pub(crate) url: Option<String>,
    pub(crate) price: Option<String>,
}

/// The latest `most` blocks of a kind in the answers of a filter.
pub(crate) async fn blocks(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    kind: ExtraKind,
    most: u64,
) -> Result<Vec<Stored>, DbErr> {
    answer_extra::Entity::find()
        .select_only()
        .column(answer_extra::Column::AnswerId)
        .column_as(
            Expr::col((answer::Entity, answer::Column::PromptId)),
            "prompt_id",
        )
        .column(answer_extra::Column::Title)
        .column(answer_extra::Column::Url)
        .column(answer_extra::Column::Price)
        .join(
            JoinType::InnerJoin,
            answer_extra::Entity::belongs_to(answer::Entity)
                .from(answer_extra::Column::AnswerId)
                .to(answer::Column::Id)
                .into(),
        )
        .join(JoinType::LeftJoin, to_slot())
        .filter(answer_extra::Column::ProjectId.eq(project))
        .filter(answer_extra::Column::Kind.eq(kind))
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_desc(answer_extra::Column::Id)
        .limit(most)
        .into_model::<Stored>()
        .all(txn.conn())
        .await
}

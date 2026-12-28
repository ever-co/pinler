// SPDX-License-Identifier: Apache-2.0
//! How the answers of each engine ended over a time: answered, refused or empty, and the answers where the engine said
//! it does not know the brand, counted apart from those that do not name it.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Query, SelectStatement};
use time::OffsetDateTime;

use crate::tables::answers::{answer, slot};
use crate::tables::judged::verdict;
use crate::tables::kinds::{CompanyKind, MentionState, SlotState};
use crate::tables::setup::company;

/// The answers of one engine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Outcomes {
    pub(crate) answered: u64,
    pub(crate) refused: u64,
    pub(crate) empty: u64,
    /// Answered, and the engine said it does not know the brand.
    pub(crate) knows_nothing: u64,
}

impl Outcomes {
    /// The share of answers that declined, among those that answered or declined; none before the first.
    pub(crate) fn refusal_rate(self) -> Option<f64> {
        let asked = self.answered + self.refused;
        (asked > 0).then(|| to_f64(self.refused) / to_f64(asked))
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of answers stays far below 2^52"
)]
const fn to_f64(count: u64) -> f64 {
    count as f64
}

fn whole(count: i64) -> u64 {
    u64::try_from(count).unwrap_or(0)
}

/// The answers whose verdict says the engine does not know the brand of the project.
fn unknown_brand(project: Uuid) -> SelectStatement {
    let brand = Query::select()
        .column(company::Column::Id)
        .from(company::Entity)
        .and_where(company::Column::ProjectId.eq(project))
        .and_where(company::Column::Kind.eq(CompanyKind::Brand))
        .to_owned();
    Query::select()
        .column(verdict::Column::AnswerId)
        .from(verdict::Entity)
        .and_where(verdict::Column::State.eq(MentionState::KnowsNothing))
        .and_where(verdict::Column::CompanyId.in_subquery(brand))
        .to_owned()
}

/// How the slots of each engine of a project due since a time ended, by engine.
pub(crate) async fn by_engine(
    txn: &TenantTxn,
    project: Uuid,
    since: OffsetDateTime,
) -> Result<BTreeMap<Uuid, Outcomes>, DbErr> {
    let conn = txn.conn();
    let ended: Vec<(Uuid, SlotState, i64)> = slot::Entity::find()
        .select_only()
        .column(slot::Column::EngineId)
        .column(slot::Column::State)
        .column_as(slot::Column::Id.count(), "slots")
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::DueAt.gte(since))
        .filter(slot::Column::State.is_in([
            SlotState::Answered,
            SlotState::Refused,
            SlotState::Empty,
        ]))
        .group_by(slot::Column::EngineId)
        .group_by(slot::Column::State)
        .into_tuple()
        .all(conn)
        .await?;
    let unknown: Vec<(Uuid, i64)> = answer::Entity::find()
        .select_only()
        .column(answer::Column::EngineId)
        .column_as(answer::Column::Id.count(), "answers")
        .filter(answer::Column::ProjectId.eq(project))
        .filter(answer::Column::ReceivedAt.gte(since))
        .filter(answer::Column::Id.in_subquery(unknown_brand(project)))
        .group_by(answer::Column::EngineId)
        .into_tuple()
        .all(conn)
        .await?;
    let mut engines: BTreeMap<Uuid, Outcomes> = BTreeMap::new();
    for (engine, state, count) in ended {
        let outcomes = engines.entry(engine).or_default();
        match state {
            SlotState::Answered => outcomes.answered = whole(count),
            SlotState::Refused => outcomes.refused = whole(count),
            _ => outcomes.empty = whole(count),
        }
    }
    for (engine, count) in unknown {
        engines.entry(engine).or_default().knows_nothing = whole(count);
    }
    Ok(engines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_rate_counts_answers_and_refusals_only() {
        assert_eq!(Outcomes::default().refusal_rate(), None);
        let outcomes = Outcomes {
            answered: 3,
            refused: 1,
            empty: 4,
            knows_nothing: 2,
        };
        assert_eq!(outcomes.refusal_rate(), Some(0.25));
    }
}

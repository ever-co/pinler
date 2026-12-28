// SPDX-License-Identifier: Apache-2.0
//! The passages in which answers speak of the brand, the ones the judge was surest of: the clearest of each tone, at
//! most one from a prompt with its variants and translations.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, Func, FunctionCall, IntoColumnRef as _};
use sea_orm::{FromQueryResult, JoinType, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::store::browse::{of_days, to_slot, to_verdict};
use crate::store::figures::{Days, Filter};
use crate::tables::answers::answer;
use crate::tables::judged::verdict;
use crate::tables::kinds::{MentionState, Tone};

/// The verdict a quote comes from.
#[derive(Debug, Clone, PartialEq, FromQueryResult)]
struct Clear {
    id: Uuid,
    prompt_id: Uuid,
    tone: Tone,
    tone_confidence: f64,
}

/// A passage about the brand.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Quote {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) engine_id: Uuid,
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) text: String,
    pub(crate) tone: Tone,
    pub(crate) tone_confidence: f64,
    pub(crate) passage_start: i32,
    pub(crate) passage_end: i32,
}

/// Up to `most` passages of each tone, the surest first. `whole` names the prompt each prompt was made of.
pub(crate) async fn quotes(
    txn: &TenantTxn,
    (project, brand): (Uuid, Uuid),
    filter: &Filter,
    days: Days,
    whole: &BTreeMap<Uuid, Uuid>,
    most: usize,
) -> Result<Vec<Quote>, DbErr> {
    let of_brand = || {
        answer::Entity::find()
            .select_only()
            .column(answer::Column::Id)
            .column(verdict::Column::Tone)
            .column(verdict::Column::ToneConfidence)
            .join(JoinType::LeftJoin, to_slot())
            .join(JoinType::InnerJoin, to_verdict(brand))
            .filter(answer::Column::ProjectId.eq(project))
    };
    let clearest = of_brand()
        .column(answer::Column::PromptId)
        .distinct_on([
            (verdict::Entity, verdict::Column::Tone).into_column_ref(),
            (answer::Entity, answer::Column::PromptId).into_column_ref(),
        ])
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .filter(verdict::Column::Tone.is_not_null())
        .filter(verdict::Column::ToneConfidence.is_not_null())
        .filter(verdict::Column::PassageStart.is_not_null())
        .filter(verdict::Column::PassageEnd.is_not_null())
        .order_by_asc(verdict::Column::Tone)
        .order_by_asc(answer::Column::PromptId)
        .order_by_desc(verdict::Column::ToneConfidence)
        .order_by_desc(answer::Column::ReceivedAt)
        .into_model::<Clear>()
        .all(txn.conn())
        .await?;
    let mut found = of_brand()
        .columns([
            answer::Column::PromptId,
            answer::Column::EngineId,
            answer::Column::AskedAt,
            answer::Column::Text,
        ])
        .columns([verdict::Column::PassageStart, verdict::Column::PassageEnd])
        .filter(answer::Column::Id.is_in(surest(clearest, whole, most)))
        .into_model::<Quote>()
        .all(txn.conn())
        .await?;
    found.sort_by(|one, other| {
        other
            .tone_confidence
            .total_cmp(&one.tone_confidence)
            .then_with(|| one.id.cmp(&other.id))
    });
    Ok(found)
}

/// A passage about the brand without the rest of its answer.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Said {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) engine_id: Uuid,
    pub(crate) country: String,
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) tone: Option<Tone>,
    pub(crate) passage: String,
}

/// The passage of a verdict, cut out of the text of its answer; empty for a verdict without one.
pub(super) fn passage() -> FunctionCall {
    let start = || Expr::col((verdict::Entity, verdict::Column::PassageStart));
    let end = Expr::col((verdict::Entity, verdict::Column::PassageEnd));
    Func::cust("substr")
        .arg(Expr::col((answer::Entity, answer::Column::Text)))
        .arg(start().add(1))
        .arg(end.sub(start()))
}

/// The passages in which the latest answers of a filter name the brand, the latest first.
pub(crate) async fn said_of(
    txn: &TenantTxn,
    project: Uuid,
    brand: Uuid,
    filter: &Filter,
    days: Days,
    most: u64,
) -> Result<Vec<Said>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    answer::Entity::find()
        .select_only()
        .columns([
            answer::Column::Id,
            answer::Column::PromptId,
            answer::Column::EngineId,
            answer::Column::Country,
            answer::Column::AskedAt,
        ])
        .column(verdict::Column::Tone)
        .expr_as(passage(), "passage")
        .join(JoinType::LeftJoin, to_slot())
        .join(JoinType::InnerJoin, to_verdict(brand))
        .filter(answer::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::ProjectId.eq(project))
        .filter(of_days(days))
        .filter(filter.of_answers(workspace, project))
        .filter(verdict::Column::State.eq(MentionState::Named))
        .filter(verdict::Column::PassageStart.is_not_null())
        .filter(verdict::Column::PassageEnd.is_not_null())
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_desc(answer::Column::Id)
        .limit(most)
        .into_model::<Said>()
        .all(txn.conn())
        .await
}

/// The surest verdicts of each tone, one from a prompt: another wording or language of it asks the same.
fn surest(mut clearest: Vec<Clear>, whole: &BTreeMap<Uuid, Uuid>, most: usize) -> Vec<Uuid> {
    clearest.sort_by(|one, other| {
        other
            .tone_confidence
            .total_cmp(&one.tone_confidence)
            .then_with(|| one.id.cmp(&other.id))
    });
    let mut taken: BTreeMap<String, BTreeSet<Uuid>> = BTreeMap::new();
    clearest
        .into_iter()
        .filter(|one| {
            let of_tone = taken.entry(one.tone.to_value()).or_default();
            let prompt = whole.get(&one.prompt_id).copied();
            of_tone.len() < most && of_tone.insert(prompt.unwrap_or(one.prompt_id))
        })
        .map(|one| one.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surest_passages_of_each_tone_are_quoted_one_from_a_prompt() {
        let clear = |id, tone, tone_confidence| Clear {
            id: Uuid::from_u128(id),
            prompt_id: Uuid::from_u128(100 + id),
            tone,
            tone_confidence,
        };
        let whole = BTreeMap::from([(Uuid::from_u128(105), Uuid::from_u128(102))]);
        let found = surest(
            vec![
                clear(1, Tone::Positive, 0.7),
                clear(2, Tone::Positive, 0.9),
                clear(3, Tone::Negative, 0.6),
                clear(4, Tone::Positive, 0.8),
                clear(5, Tone::Positive, 0.85),
            ],
            &whole,
            2,
        );
        let expected = [2, 4, 3].map(Uuid::from_u128);
        assert_eq!(found, expected, "the fifth is a translation of the second");
    }
}

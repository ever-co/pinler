// SPDX-License-Identifier: Apache-2.0
//! The rows of the data feed: answers in the order they were stored, and the counts of days that are over.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{Condition, JoinType, QueryOrder, QuerySelect};
use time::{Date, OffsetDateTime};

use super::browse::{due, to_slot};
use super::companies::brand_row;
use super::days::counts_of;
use super::export::{Whole, with_all};
use super::reading::UNJUDGED;
use crate::domain::caps::day_of;
use crate::domain::days::{CompanyDay, Pair};
use crate::tables::answers::{answer, slot};
use crate::tables::days::{day_company, day_pair, day_read, stale_day};
use crate::tables::kinds::SlotState;
use crate::tables::setup::company;
use crate::tables::work::rebuild;

/// The next `most` answers stored after one and before a time, in the order they were stored, up to the first that
/// still waits for its first reading. True: `most` were found.
pub(crate) async fn stored_after(
    txn: &TenantTxn,
    project: Uuid,
    after: Option<Uuid>,
    before: OffsetDateTime,
    most: u64,
) -> Result<(Vec<Whole>, bool), DbErr> {
    let mut found = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(project))
        .filter(answer::Column::CreatedAt.lt(before));
    if let Some(after) = after {
        found = found.filter(answer::Column::Id.gt(after));
    }
    let answers = found
        .order_by_asc(answer::Column::Id)
        .limit(most)
        .all(txn.conn())
        .await?;
    let unread = answers.iter().filter(|one| one.derived_version == 0);
    let waiting = waiting(txn, project, unread.map(|one| one.id).collect()).await?;
    let ready: Vec<answer::Model> = answers
        .into_iter()
        .take_while(|one| !waiting.contains(&one.id))
        .collect();
    let full = u64::try_from(ready.len()).is_ok_and(|count| count == most);
    Ok((with_all(txn, project, ready).await?, full))
}

/// Those of these unread answers that are going to be read. One the engine declined or left empty never is, so waiting
/// for it would end the feed there for good. A project without a brand has nothing its answers are read for.
async fn waiting(
    txn: &TenantTxn,
    project: Uuid,
    unread: Vec<Uuid>,
) -> Result<BTreeSet<Uuid>, DbErr> {
    if unread.is_empty() || brand_row(txn, project).await?.is_none() {
        return Ok(BTreeSet::new());
    }
    let queued: Vec<Uuid> = rebuild::Entity::find()
        .select_only()
        .column(rebuild::Column::AnswerId)
        .filter(rebuild::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(rebuild::Column::ProjectId.eq(project))
        .filter(rebuild::Column::AnswerId.is_in(unread))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(queued.into_iter().collect())
}

/// The place of a pair in the feed of days.
pub(crate) type DayPlace = (Date, Pair);

/// A company the answers of a pair on a day were read for: how many of them were, and what those did with it.
pub(crate) struct CompanyOfDay {
    pub(crate) place: DayPlace,
    pub(crate) company: Uuid,
    pub(crate) read: i32,
    pub(crate) counts: CompanyDay,
}

/// The counts of the next `most` pairs of the days before one, each day with its pairs in one order, and what those
/// pairs count of each company they were read for. They end before the first day that is not over yet.
pub(crate) async fn days_after(
    txn: &TenantTxn,
    project: Uuid,
    after: Option<DayPlace>,
    before: Date,
    most: u64,
) -> Result<(Vec<day_pair::Model>, Vec<CompanyOfDay>), DbErr> {
    let from = after.as_ref().map(|(day, _)| *day);
    let open = first_open(txn, project, from).await?;
    let end = open.map_or(before, |open| Ord::min(open, before));
    let mut found = day_pair::Entity::find()
        .filter(day_pair::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(day_pair::Column::ProjectId.eq(project))
        .filter(day_pair::Column::Day.lt(end));
    if let Some((day, pair)) = after {
        let place = Expr::tuple([
            Expr::col(day_pair::Column::Day),
            Expr::col(day_pair::Column::PromptId),
            Expr::col(day_pair::Column::EngineId),
            Expr::col(day_pair::Column::Country),
        ]);
        let given = Expr::tuple([
            Expr::val(day),
            Expr::val(pair.prompt),
            Expr::val(pair.engine),
            Expr::val(pair.country),
        ]);
        found = found.filter(place.gt(given));
    }
    let pairs = found
        .order_by_asc(day_pair::Column::Day)
        .order_by_asc(day_pair::Column::PromptId)
        .order_by_asc(day_pair::Column::EngineId)
        .order_by_asc(day_pair::Column::Country)
        .limit(most)
        .all(txn.conn())
        .await?;
    let companies = companies_of_days(txn, project, &pairs).await?;
    Ok((pairs, companies))
}

/// The first day, from one on, whose counts are not over: a sample of it is still to be asked or on its way, an answer
/// of it waits to be read, or the day waits to be counted. None, and every day before today is over. An answer goes
/// through these three in this order, and so do the questions here: what moves on meanwhile is found by the next one.
async fn first_open(
    txn: &TenantTxn,
    project: Uuid,
    from: Option<Date>,
) -> Result<Option<Date>, DbErr> {
    let conn = txn.conn();
    let workspace = txn.scope().workspace().uuid();
    let starts = from.map(|day| day.midnight().assume_utc());
    let asked: Option<Option<OffsetDateTime>> = slot::Entity::find()
        .select_only()
        .column_as(slot::Column::DueAt.min(), "due")
        .filter(slot::Column::WorkspaceId.eq(workspace))
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::State.is_in([SlotState::Planned, SlotState::Running]))
        .filter(Condition::all().add_option(starts.map(|at| slot::Column::DueAt.gte(at))))
        .into_tuple()
        .one(conn)
        .await?;
    // Without a brand nothing is read, so nothing waits for it.
    let read: Option<Option<OffsetDateTime>> = if brand_row(txn, project).await?.is_some() {
        rebuild::Entity::find()
            .select_only()
            .column_as(Expr::expr(due()).min(), "due")
            .join(
                JoinType::InnerJoin,
                rebuild::Entity::belongs_to(answer::Entity)
                    .from(rebuild::Column::AnswerId)
                    .to(answer::Column::Id)
                    .into(),
            )
            .join(JoinType::LeftJoin, to_slot())
            .filter(rebuild::Column::WorkspaceId.eq(workspace))
            .filter(rebuild::Column::ProjectId.eq(project))
            .filter(rebuild::Column::Reason.ne(UNJUDGED))
            .filter(Condition::all().add_option(starts.map(|at| Expr::expr(due()).gte(at))))
            .into_tuple()
            .one(conn)
            .await?
    } else {
        None
    };
    let counted: Option<Option<Date>> = stale_day::Entity::find()
        .select_only()
        .column_as(stale_day::Column::Day.min(), "day")
        .filter(stale_day::Column::WorkspaceId.eq(workspace))
        .filter(stale_day::Column::ProjectId.eq(project))
        .filter(Condition::all().add_option(from.map(|day| stale_day::Column::Day.gte(day))))
        .into_tuple()
        .one(conn)
        .await?;
    let open = [
        asked.flatten().map(day_of),
        read.flatten().map(day_of),
        counted.flatten(),
    ];
    Ok(open.into_iter().flatten().min())
}

/// What the answers of these pairs do with each company they were read for, also with one that none of them names: a
/// share is of the answers read for the company. A company that was removed or merged since is left out.
async fn companies_of_days(
    txn: &TenantTxn,
    project: Uuid,
    pairs: &[day_pair::Model],
) -> Result<Vec<CompanyOfDay>, DbErr> {
    let (Some(first), Some(last)) = (pairs.first(), pairs.last()) else {
        return Ok(Vec::new());
    };
    let conn = txn.conn();
    let workspace = txn.scope().workspace().uuid();
    let place = |day, prompt, engine, country: &str| -> DayPlace {
        let country = country.to_owned();
        let pair = Pair {
            prompt,
            engine,
            country,
        };
        (day, pair)
    };
    let given: BTreeSet<DayPlace> = pairs
        .iter()
        .map(|one| place(one.day, one.prompt_id, one.engine_id, &one.country))
        .collect();
    let there: Vec<Uuid> = company::Entity::find()
        .select_only()
        .column(company::Column::Id)
        .filter(company::Column::WorkspaceId.eq(workspace))
        .filter(company::Column::ProjectId.eq(project))
        .filter(company::Column::MergedInto.is_null())
        .into_tuple()
        .all(conn)
        .await?;
    let there: BTreeSet<Uuid> = there.into_iter().collect();
    let reads = day_read::Entity::find()
        .filter(day_read::Column::WorkspaceId.eq(workspace))
        .filter(day_read::Column::ProjectId.eq(project))
        .filter(day_read::Column::Day.between(first.day, last.day))
        .filter(day_read::Column::PromptId.is_in(pairs.iter().map(|one| one.prompt_id)))
        .all(conn)
        .await?;
    let mut found: BTreeMap<(DayPlace, Uuid), (i32, CompanyDay)> = BTreeMap::new();
    for row in reads {
        let place = place(row.day, row.prompt_id, row.engine_id, &row.country);
        if !given.contains(&place) {
            continue;
        }
        for id in row.companies.iter().filter(|id| there.contains(*id)) {
            found.entry((place.clone(), *id)).or_default().0 += row.answers;
        }
    }
    let told = day_company::Entity::find()
        .filter(day_company::Column::WorkspaceId.eq(workspace))
        .filter(day_company::Column::ProjectId.eq(project))
        .filter(day_company::Column::Day.between(first.day, last.day))
        .filter(day_company::Column::PromptId.is_in(pairs.iter().map(|one| one.prompt_id)))
        .all(conn)
        .await?;
    for row in told {
        let place = place(row.day, row.prompt_id, row.engine_id, &row.country);
        if let Some(read) = found.get_mut(&(place, row.company_id)) {
            read.1 = counts_of(&row);
        }
    }
    let rows = found
        .into_iter()
        .map(|((place, company), (read, counts))| CompanyOfDay {
            place,
            company,
            read,
            counts,
        });
    Ok(rows.collect())
}

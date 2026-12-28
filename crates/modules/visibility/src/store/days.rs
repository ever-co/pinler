// SPDX-License-Identifier: Apache-2.0
//! The days of a project to count again, what a day is counted from, and its counts in the tables of days and weeks.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgFunc;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict};
use sea_orm::{Condition, JoinType, QueryOrder, QuerySelect};
use time::{Date, Duration, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::domain::days::{Answered, Came, Cited, CompanyDay, Counts, Pair, Sample, Verdict};
use crate::store::browse::to_slot;
use crate::store::retention::retention_of;
use crate::store::weeks::Weeks;
use crate::tables::answers::{answer, answer_search, citation, slot};
use crate::tables::days::{
    day_company, day_domain, day_pair, day_read, day_search, setting_day, stale_day,
};
use crate::tables::judged::verdict;
use crate::tables::kinds::{CompanyKind, SettingKind};
use crate::tables::setup::company;
use crate::tables::weeks::week_company;

/// The rows written in one statement.
const ROWS_AT_ONCE: usize = 500;
/// The answers whose rows are read in one statement.
const ANSWERS_AT_ONCE: usize = 1_000;

/// Marks days to be counted again. A day marked already is marked anew, so a count that runs now does not clear it.
pub(crate) async fn mark_stale(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    days: impl IntoIterator<Item = Date>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let days: BTreeSet<Date> = days.into_iter().collect();
    let rows: Vec<stale_day::ActiveModel> = days
        .into_iter()
        .map(|day| stale_day::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(project),
            day: Set(day),
            mark: Set(ids.next()),
            created_at: Set(now),
            updated_at: Set(now),
        })
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    let again = OnConflict::columns([
        stale_day::Column::WorkspaceId,
        stale_day::Column::ProjectId,
        stale_day::Column::Day,
    ])
    .update_columns([stale_day::Column::Mark, stale_day::Column::UpdatedAt])
    .to_owned();
    stale_day::Entity::insert_many(rows)
        .on_conflict(again)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Notes that a person changed on this day how the answers of a project are read.
pub(crate) async fn note_setting(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    kind: SettingKind,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = setting_day::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        day: Set(day_of(now)),
        kind: Set(kind),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let once = OnConflict::columns([
        setting_day::Column::WorkspaceId,
        setting_day::Column::ProjectId,
        setting_day::Column::Day,
        setting_day::Column::Kind,
    ])
    .do_nothing()
    .to_owned();
    setting_day::Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// What was changed between two days, each with its day, the earliest first.
pub(crate) async fn settings_between(
    txn: &TenantTxn,
    project: Uuid,
    from: Date,
    to: Date,
) -> Result<Vec<(Date, SettingKind)>, DbErr> {
    setting_day::Entity::find()
        .select_only()
        .columns([setting_day::Column::Day, setting_day::Column::Kind])
        .filter(setting_day::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(setting_day::Column::ProjectId.eq(project))
        .filter(setting_day::Column::Day.between(from, to))
        .order_by_asc(setting_day::Column::Day)
        .into_tuple()
        .all(txn.conn())
        .await
}

/// How many days of a project between two are still to be counted, or to be counted again.
pub(crate) async fn stale_between(
    txn: &TenantTxn,
    project: Uuid,
    from: Date,
    to: Date,
) -> Result<u64, DbErr> {
    stale_day::Entity::find()
        .filter(stale_day::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(stale_day::Column::ProjectId.eq(project))
        .filter(stale_day::Column::Day.between(from, to))
        .count(txn.conn())
        .await
}

/// The newest day of a project to count again.
pub(crate) async fn next_stale(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<stale_day::Model>, DbErr> {
    stale_day::Entity::find()
        .filter(stale_day::Column::ProjectId.eq(project))
        .order_by_desc(stale_day::Column::Day)
        .one(txn.conn())
        .await
}

/// Clears a mark whose day was counted, unless the day was marked anew since.
pub(crate) async fn counted(txn: &TenantTxn, marked: &stale_day::Model) -> Result<(), DbErr> {
    stale_day::Entity::delete_many()
        .filter(stale_day::Column::Id.eq(marked.id))
        .filter(stale_day::Column::Mark.eq(marked.mark))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The day each of these answers counts for: the one its sample was due on, or an imported one was asked on.
pub(crate) async fn day_of_each(
    txn: &TenantTxn,
    answers: &[Uuid],
) -> Result<BTreeMap<Uuid, Date>, DbErr> {
    let mut days = BTreeMap::new();
    for some in answers.chunks(ANSWERS_AT_ONCE) {
        let rows: Vec<(Uuid, Option<OffsetDateTime>, OffsetDateTime)> = answer::Entity::find()
            .select_only()
            .column(answer::Column::Id)
            .column(slot::Column::DueAt)
            .column(answer::Column::AskedAt)
            .join(JoinType::LeftJoin, to_slot())
            .filter(answer::Column::Id.is_in(some.iter().copied()))
            .into_tuple()
            .all(txn.conn())
            .await?;
        let of_each = rows.into_iter();
        days.extend(of_each.map(|(id, due, asked)| (id, day_of(due.unwrap_or(asked)))));
    }
    Ok(days)
}

/// What a day is counted from.
pub(crate) struct Material {
    pub(crate) samples: Vec<Sample>,
    pub(crate) answers: Vec<Answered>,
    pub(crate) brand: Option<Uuid>,
}

/// An answer as it is read: its id, slot, prompt, engine and country, whether it declined, and whether it is empty.
type BareRow = (Uuid, Option<Uuid>, Uuid, Uuid, String, Option<bool>, bool);

/// An answer of the day before the rows that belong to it are read.
struct Bare {
    id: Uuid,
    pair: Pair,
    imported: bool,
    came: Came,
}

/// Reads what a day of a project is counted from: the samples due that day until `now`, their answers, and the answers
/// imported for that day.
pub(crate) async fn material(
    txn: &TenantTxn,
    project: Uuid,
    day: Date,
    now: OffsetDateTime,
) -> Result<Material, DbErr> {
    let conn = txn.conn();
    let starts = day.midnight().assume_utc();
    let ends = starts + Duration::DAY;
    let slots = slot::Entity::find()
        .filter(slot::Column::ProjectId.eq(project))
        .filter(slot::Column::DueAt.gte(starts))
        .filter(slot::Column::DueAt.lt(ends))
        .filter(slot::Column::DueAt.lte(now))
        .all(conn)
        .await?;
    let samples = slots.iter().map(|slot| Sample {
        pair: Pair {
            prompt: slot.prompt_id,
            engine: slot.engine_id,
            country: slot.country.clone(),
        },
        state: slot.state,
    });
    let samples = samples.collect();
    let of_slots: Vec<Uuid> = slots.iter().filter_map(|slot| slot.answer_id).collect();
    let mut bare = Vec::new();
    for some in of_slots.chunks(ANSWERS_AT_ONCE) {
        let these = Condition::all().add(answer::Column::Id.is_in(some.iter().copied()));
        bare.extend(answers(txn, these).await?);
    }
    let imported = Condition::all()
        .add(answer::Column::ProjectId.eq(project))
        .add(answer::Column::SlotId.is_null())
        .add(answer::Column::AskedAt.gte(starts))
        .add(answer::Column::AskedAt.lt(ends));
    bare.extend(answers(txn, imported).await?);
    let brand: Option<Uuid> = company::Entity::find()
        .select_only()
        .column(company::Column::Id)
        .filter(company::Column::ProjectId.eq(project))
        .filter(company::Column::Kind.eq(CompanyKind::Brand))
        .into_tuple()
        .one(conn)
        .await?;
    let mut whole = Vec::with_capacity(bare.len());
    for some in bare.chunks(ANSWERS_AT_ONCE) {
        whole.extend(with_rows(txn, some).await?);
    }
    Ok(Material {
        samples,
        answers: whole,
        brand,
    })
}

/// The answers of a filter, without their text: a day may hold thousands.
async fn answers(txn: &TenantTxn, of: Condition) -> Result<Vec<Bare>, DbErr> {
    let rows: Vec<BareRow> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .column(answer::Column::SlotId)
        .column(answer::Column::PromptId)
        .column(answer::Column::EngineId)
        .column(answer::Column::Country)
        .column(answer::Column::Refused)
        .column_as(answer::Column::Text.eq(""), "blank")
        .filter(of)
        .order_by_asc(answer::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let rows = rows.into_iter().map(|row| {
        let (id, slot, prompt, engine, country, refused, blank) = row;
        Bare {
            id,
            pair: Pair {
                prompt,
                engine,
                country,
            },
            imported: slot.is_none(),
            came: match (refused, blank) {
                (Some(true), _) => Came::Refused,
                (_, true) => Came::Empty,
                _ => Came::Answered,
            },
        }
    });
    Ok(rows.collect())
}

/// The answers with their verdicts, the pages they cite and the searches behind them.
async fn with_rows(txn: &TenantTxn, bare: &[Bare]) -> Result<Vec<Answered>, DbErr> {
    let conn = txn.conn();
    let ids: Vec<Uuid> = bare.iter().map(|one| one.id).collect();
    let mut verdicts: BTreeMap<Uuid, Vec<Verdict>> = BTreeMap::new();
    let rows = verdict::Entity::find()
        .filter(verdict::Column::AnswerId.is_in(ids.clone()))
        .all(conn)
        .await?;
    for row in rows {
        verdicts.entry(row.answer_id).or_default().push(Verdict {
            company: row.company_id,
            state: row.state,
            recommended: row.recommended,
            tone: row.tone,
            position: row.position,
        });
    }
    let mut cited: BTreeMap<Uuid, Vec<Cited>> = BTreeMap::new();
    let rows = citation::Entity::find()
        .filter(citation::Column::AnswerId.is_in(ids.clone()))
        .order_by_asc(citation::Column::Position)
        .all(conn)
        .await?;
    for row in rows {
        cited.entry(row.answer_id).or_default().push(Cited {
            domain: row.domain,
            kind: row.kind,
            place: i64::from(row.position) + 1,
        });
    }
    let mut searches: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    let rows: Vec<(Uuid, String)> = answer_search::Entity::find()
        .select_only()
        .column(answer_search::Column::AnswerId)
        .column(answer_search::Column::QueryKey)
        .filter(answer_search::Column::AnswerId.is_in(ids))
        .into_tuple()
        .all(conn)
        .await?;
    for (answer, query) in rows {
        searches.entry(answer).or_default().insert(query);
    }
    let whole = bare.iter().map(|one| Answered {
        pair: one.pair.clone(),
        imported: one.imported,
        came: one.came,
        verdicts: verdicts.remove(&one.id).unwrap_or_default(),
        cited: cited.remove(&one.id).unwrap_or_default(),
        searches: searches.remove(&one.id).unwrap_or_default(),
    });
    Ok(whole.collect())
}

/// Gives the counts of a merged company to the one that stays, for the days whose answers left: nothing is there to count
/// them from again. The counts of the other days are made again once their answers are read.
pub(crate) async fn merge_counts(
    txn: &TenantTxn,
    project: Uuid,
    from: Uuid,
    into: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let conn = txn.conn();
    let closed = retention_of(txn, project)
        .await?
        .and_then(|row| row.removed_through);
    if let Some(through) = closed {
        let read = merge_reads(txn, project, (from, into), through, now).await?;
        let of = |company: Uuid| {
            day_company::Entity::find()
                .filter(day_company::Column::ProjectId.eq(project))
                .filter(day_company::Column::CompanyId.eq(company))
                .filter(day_company::Column::Day.lte(through))
        };
        let mut stays: BTreeMap<PairOfDay, day_company::Model> = of(into)
            .all(conn)
            .await?
            .into_iter()
            .map(|row| (of_company(&row), row))
            .collect();
        let mut alone = Vec::new();
        for goes in of(from).all(conn).await? {
            let key = of_company(&goes);
            let Some(stays) = stays.remove(&key) else {
                alone.push(goes.id);
                continue;
            };
            let read = read.get(&key).copied().unwrap_or_default();
            let whole = counts_of(&stays).joined(counts_of(&goes), read);
            let mut row = day_company::ActiveModel::from(stays);
            row.named = Set(whole.named);
            row.recommended = Set(whole.recommended);
            row.knows_nothing = Set(whole.knows_nothing);
            row.position_sum = Set(whole.position_sum);
            row.placed = Set(whole.placed);
            row.position_squares = Set(whole.position_squares);
            row.first_places = Set(whole.first_places);
            row.positive = Set(whole.positive);
            row.neutral = Set(whole.neutral);
            row.mixed = Set(whole.mixed);
            row.negative = Set(whole.negative);
            row.updated_at = Set(now);
            row.update(conn).await?;
        }
        for some in alone.chunks(ANSWERS_AT_ONCE) {
            day_company::Entity::update_many()
                .col_expr(day_company::Column::CompanyId, Expr::value(into))
                .col_expr(day_company::Column::UpdatedAt, Expr::value(now))
                .filter(day_company::Column::Id.is_in(some.iter().copied()))
                .exec(conn)
                .await?;
        }
    }
    day_company::Entity::delete_many()
        .filter(day_company::Column::CompanyId.eq(from))
        .exec(conn)
        .await?;
    week_company::Entity::delete_many()
        .filter(week_company::Column::CompanyId.eq(from))
        .exec(conn)
        .await?;
    if let Some(through) = closed {
        Weeks::through(txn, project, through, now).add_up().await?;
    }
    Ok(())
}

/// A day of a pair.
type PairOfDay = (Date, Pair);

fn of_company(row: &day_company::Model) -> PairOfDay {
    let pair = Pair {
        prompt: row.prompt_id,
        engine: row.engine_id,
        country: row.country.clone(),
    };
    (row.day, pair)
}

/// Lets the company that stays count as read wherever one of the two was, on the days whose answers left. Says how many
/// answers that are.
async fn merge_reads(
    txn: &TenantTxn,
    project: Uuid,
    (from, into): (Uuid, Uuid),
    through: Date,
    now: OffsetDateTime,
) -> Result<BTreeMap<PairOfDay, i32>, DbErr> {
    let rows = day_read::Entity::find()
        .filter(day_read::Column::ProjectId.eq(project))
        .filter(day_read::Column::Day.lte(through))
        .filter(
            Condition::any()
                .add(Expr::val(from).eq(PgFunc::any(Expr::col(day_read::Column::Companies))))
                .add(Expr::val(into).eq(PgFunc::any(Expr::col(day_read::Column::Companies)))),
        )
        .order_by_desc(day_read::Column::Answers)
        .all(txn.conn())
        .await?;
    let mut read = BTreeMap::new();
    for row in rows {
        let pair = Pair {
            prompt: row.prompt_id,
            engine: row.engine_id,
            country: row.country.clone(),
        };
        // The larger number of the two comes first, and holds for both.
        let is_first = !read.contains_key(&(row.day, pair.clone()));
        read.entry((row.day, pair)).or_insert(row.answers);
        let mut companies = row.companies.clone();
        companies.retain(|id| *id != from && *id != into);
        if is_first {
            companies.push(into);
            companies.sort_unstable();
        }
        if companies.is_empty() {
            row.delete(txn.conn()).await?;
        } else if companies != row.companies {
            let mut row = day_read::ActiveModel::from(row);
            row.companies = Set(companies);
            row.updated_at = Set(now);
            row.update(txn.conn()).await?;
        }
    }
    Ok(read)
}

pub(crate) fn counts_of(row: &day_company::Model) -> CompanyDay {
    CompanyDay {
        named: row.named,
        recommended: row.recommended,
        knows_nothing: row.knows_nothing,
        position_sum: row.position_sum,
        placed: row.placed,
        position_squares: row.position_squares,
        first_places: row.first_places,
        positive: row.positive,
        neutral: row.neutral,
        mixed: row.mixed,
        negative: row.negative,
    }
}

/// Where the counts of a day go.
pub(crate) struct Writing<'a> {
    pub(crate) txn: &'a TenantTxn,
    pub(crate) ids: &'a dyn IdGenerator,
    pub(crate) project: Uuid,
    pub(crate) day: Date,
    pub(crate) now: OffsetDateTime,
}

/// Fills the columns every day row has.
macro_rules! day_row {
    ($to:expr, $table:ident, $pair:expr, { $($column:ident: $value:expr),+ $(,)? }) => {
        $table::ActiveModel {
            id: Set($to.ids.next()),
            workspace_id: Set($to.txn.scope().workspace().uuid()),
            project_id: Set($to.project),
            day: Set($to.day),
            prompt_id: Set($pair.prompt),
            engine_id: Set($pair.engine),
            country: Set($pair.country),
            $($column: Set($value),)+
            created_at: Set($to.now),
            updated_at: Set($to.now),
        }
    };
}

/// Removes the rows of the day from a table and writes the new ones.
macro_rules! replace {
    ($to:expr, $table:ident, $rows:expr) => {{
        $table::Entity::delete_many()
            .filter($table::Column::ProjectId.eq($to.project))
            .filter($table::Column::Day.eq($to.day))
            .exec($to.txn.conn())
            .await?;
        let mut rows = $rows.into_iter().peekable();
        while rows.peek().is_some() {
            let some: Vec<$table::ActiveModel> = rows.by_ref().take(ROWS_AT_ONCE).collect();
            $table::Entity::insert_many(some)
                .exec_without_returning($to.txn.conn())
                .await?;
        }
    }};
}

/// Puts the counts of a day in place of the ones there were.
pub(crate) async fn write(to: &Writing<'_>, counts: Counts) -> Result<(), DbErr> {
    let mut read: BTreeMap<&Pair, i32> = BTreeMap::new();
    for ((pair, _), answers) in &counts.reads {
        let most = read.entry(pair).or_default();
        *most = Ord::max(*most, *answers);
    }
    let pairs = counts.pairs.into_iter().map(|(pair, day)| {
        let read = read.get(&pair).copied().unwrap_or_default();
        day_row!(to, day_pair, pair, {
            planned: day.planned,
            answered: day.answered,
            refused: day.refused,
            empty: day.empty,
            not_checked: day.not_checked,
            read: read,
        })
    });
    replace!(to, day_pair, pairs);
    let companies = counts.companies.into_iter().map(|((pair, company), day)| {
        day_row!(to, day_company, pair, {
            company_id: company,
            named: day.named,
            recommended: day.recommended,
            knows_nothing: day.knows_nothing,
            position_sum: day.position_sum,
            placed: day.placed,
            position_squares: day.position_squares,
            first_places: day.first_places,
            positive: day.positive,
            neutral: day.neutral,
            mixed: day.mixed,
            negative: day.negative,
        })
    });
    replace!(to, day_company, companies);
    let mut alike: BTreeMap<(Pair, i32), Vec<Uuid>> = BTreeMap::new();
    for ((pair, company), answers) in counts.reads {
        alike.entry((pair, answers)).or_default().push(company);
    }
    let reads = alike.into_iter().map(|((pair, answers), companies)| {
        day_row!(to, day_read, pair, {
            answers: answers,
            companies: companies,
        })
    });
    replace!(to, day_read, reads);
    let domains = counts.domains.into_iter().map(|((pair, domain), day)| {
        day_row!(to, day_domain, pair, {
            domain: domain,
            kind: day.kind,
            citations: day.citations,
            answers: day.answers,
            place_sum: day.place_sum,
            answers_naming_brand: day.answers_naming_brand,
        })
    });
    replace!(to, day_domain, domains);
    let searches = counts.searches.into_iter().map(|((pair, search), day)| {
        day_row!(to, day_search, pair, {
            query_key: search,
            answers: day.answers,
            answers_read: day.answers_read,
            answers_naming_brand: day.answers_naming_brand,
        })
    });
    replace!(to, day_search, searches);
    Weeks::of(to.txn, to.project, to.day, to.now).add_up().await
}

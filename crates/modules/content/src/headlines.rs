// SPDX-License-Identifier: Apache-2.0
//! The headlines of the plan in the database: kept, listed, ordered for the writer and changed.

use std::collections::HashSet;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_text_rules::words::text_key;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{NullOrdering, OnConflict};
use sea_orm::{Order, QueryOrder as _, QuerySelect as _, Select, SqlErr};
use time::{Duration, OffsetDateTime};

use crate::gate::{Gate, OpenHeadline};
use crate::planned::NewHeadline;
use crate::settings::{Settings, find as find_settings};
use crate::tables::headline;
use crate::tables::kinds::HeadlineState;

/// Which part of a list somebody wants.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page {
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

/// How many headlines a project has in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) suggested: u64,
    pub(crate) scheduled: u64,
    pub(crate) declined: u64,
    pub(crate) writing: u64,
    pub(crate) written: u64,
    /// Scheduled ones marked to go first.
    pub(crate) prioritized: u64,
}

/// Why a change was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotKept {
    /// Its state is another one than the one that was read.
    ChangedMeanwhile,
    /// Another open headline has the wording, the slug or the story.
    Taken,
}

fn of_project(txn: &TenantTxn, project: ProjectId) -> Select<headline::Entity> {
    headline::Entity::find()
        .filter(headline::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(headline::Column::ProjectId.eq(project.uuid()))
}

/// The settings of a project with the gate of its plan. `except` leaves out the headline that is changing.
pub(crate) async fn gate(
    txn: &TenantTxn,
    project: ProjectId,
    except: Option<Uuid>,
) -> Result<(Settings, Gate), DbErr> {
    let settings = find_settings(txn, project).await?;
    let mut open = of_project(txn, project)
        .filter(headline::Column::State.ne(HeadlineState::Declined))
        .select_only()
        .column(headline::Column::Headline)
        .column(headline::Column::TextKey)
        .column(headline::Column::Slug);
    if let Some(changing) = except {
        open = open.filter(headline::Column::Id.ne(changing));
    }
    let open: Vec<(String, String, String)> = open.into_tuple().all(txn.conn()).await?;
    let open = open
        .into_iter()
        .map(|(headline, text_key, slug)| OpenHeadline {
            headline,
            text_key,
            slug,
        });
    let gate = Gate::new(open.collect(), &settings.choices);
    Ok((settings, gate))
}

/// The wording key of every headline and every query that was ever planned, declined ones included.
pub(crate) async fn planned_keys(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<HashSet<String>, DbErr> {
    let planned = of_project(txn, project)
        .select_only()
        .column(headline::Column::TextKey)
        .column(headline::Column::Keyword);
    let planned: Vec<(String, Option<String>)> = planned.into_tuple().all(txn.conn()).await?;
    let mut keys = HashSet::new();
    for (text, keyword) in planned {
        keys.insert(text);
        keys.extend(keyword.as_deref().map(text_key));
    }
    Ok(keys)
}

/// Keeps the headlines the gate let through. The answer holds one entry for each, in order: the row, or nothing when a
/// request at the same time was faster with the same wording, slug or story.
pub(crate) async fn insert(
    txn: &TenantTxn,
    project: ProjectId,
    headlines: Vec<NewHeadline>,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
) -> Result<Vec<Option<headline::Model>>, DbErr> {
    if headlines.is_empty() {
        return Ok(Vec::new());
    }
    // Headlines added together keep the order they were given in, so each is a moment younger than the one before.
    let moments = (0..).map(|place| now + Duration::microseconds(place));
    let rows = headlines.into_iter().zip(moments);
    let rows = rows.map(|(new, at)| row_of(txn, project, new, ids.next(), at));
    let rows: Vec<headline::ActiveModel> = rows.collect();
    let asked: Vec<Uuid> = rows.iter().map(|row| *row.id.as_ref()).collect();
    // Two requests with the same headlines wait for each other in one order, whatever order they give them in.
    let mut in_one_order = rows;
    in_one_order.sort_by(|one, other| one.text_key.as_ref().cmp(other.text_key.as_ref()));
    let keep_the_others = OnConflict::new().do_nothing().to_owned();
    let insert = headline::Entity::insert_many(in_one_order).on_conflict(keep_the_others);
    insert.exec_without_returning(txn.conn()).await?;
    let kept = of_project(txn, project).filter(headline::Column::Id.is_in(asked.clone()));
    let mut kept = kept.all(txn.conn()).await?;
    let in_order = asked.into_iter().map(|id| {
        let place = kept.iter().position(|row| row.id == id)?;
        Some(kept.swap_remove(place))
    });
    Ok(in_order.collect())
}

fn row_of(
    txn: &TenantTxn,
    project: ProjectId,
    new: NewHeadline,
    id: Uuid,
    at: OffsetDateTime,
) -> headline::ActiveModel {
    let scheduled = new.state == HeadlineState::Scheduled;
    let evidence = new.evidence.as_ref();
    headline::ActiveModel {
        id: Set(id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project.uuid()),
        text_key: Set(text_key(&new.headline)),
        headline: Set(new.headline),
        slug: Set(new.slug),
        brief: Set(new.brief),
        keyword: Set(new.keyword),
        origin: Set(new.origin),
        state: Set(new.state),
        prioritized: Set(false),
        scheduled_at: Set(scheduled.then_some(at)),
        decided_at: Set(None),
        evidence_run_id: Set(evidence.map(|found| found.run)),
        evidence_kind: Set(evidence.map(|found| found.kind.clone())),
        evidence_keyword: Set(evidence.map(|found| found.keyword.clone())),
        volume: Set(evidence.and_then(|found| found.volume)),
        difficulty: Set(evidence.and_then(|found| found.difficulty)),
        intent: Set(evidence.and_then(|found| found.intent.clone())),
        competitor: Set(evidence.and_then(|found| found.competitor.clone())),
        competitor_position: Set(evidence.and_then(|found| found.position)),
        score: Set(evidence.map(|found| found.score)),
        source_kind: Set(None),
        source_url: Set(None),
        source_title: Set(None),
        source_publisher: Set(None),
        source_published_at: Set(None),
        source_run_id: Set(None),
        created_at: Set(at),
        updated_at: Set(at),
    }
}

/// The headlines of a project. Suggestions are a ranking, so they read best opportunity first. Every other list reads the
/// latest change first.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    state: Option<HeadlineState>,
    page: Page,
) -> Result<Vec<headline::Model>, DbErr> {
    let mut rows = of_project(txn, project);
    if let Some(state) = state {
        rows = rows.filter(headline::Column::State.eq(state));
    }
    let rows = if state == Some(HeadlineState::Suggested) {
        rows.order_by_with_nulls(headline::Column::Score, Order::Desc, NullOrdering::Last)
            .order_by_asc(headline::Column::CreatedAt)
            .order_by_asc(headline::Column::Id)
    } else {
        rows.order_by_desc(headline::Column::UpdatedAt)
            .order_by_desc(headline::Column::Id)
    };
    let rows = rows.limit(page.limit).offset(page.offset);
    rows.all(txn.conn()).await
}

/// The order the writer takes: what is being written, then the prioritized headlines, then the oldest scheduled one.
pub(crate) async fn queue(
    txn: &TenantTxn,
    project: ProjectId,
    page: Page,
) -> Result<Vec<headline::Model>, DbErr> {
    let queued = [HeadlineState::Writing, HeadlineState::Scheduled];
    let being_written = headline::Column::State.eq(HeadlineState::Writing);
    let rows = of_project(txn, project)
        .filter(headline::Column::State.is_in(queued))
        .order_by(being_written, Order::Desc)
        .order_by_desc(headline::Column::Prioritized)
        .order_by_asc(headline::Column::ScheduledAt)
        .order_by_asc(headline::Column::Id)
        .limit(page.limit)
        .offset(page.offset);
    rows.all(txn.conn()).await
}

/// How many headlines stand in each state.
pub(crate) async fn counts(txn: &TenantTxn, project: ProjectId) -> Result<Counts, DbErr> {
    let of_states = of_project(txn, project)
        .select_only()
        .column(headline::Column::State)
        .column(headline::Column::Prioritized)
        .column_as(headline::Column::Id.count(), "headlines")
        .group_by(headline::Column::State)
        .group_by(headline::Column::Prioritized);
    let found: Vec<(HeadlineState, bool, i64)> = of_states.into_tuple().all(txn.conn()).await?;
    let mut counts = Counts::default();
    for (state, prioritized, headlines) in found {
        let headlines = u64::try_from(headlines).unwrap_or_default();
        *counts.of(state) += headlines;
        if prioritized && state == HeadlineState::Scheduled {
            counts.prioritized += headlines;
        }
    }
    Ok(counts)
}

impl Counts {
    fn of(&mut self, state: HeadlineState) -> &mut u64 {
        match state {
            HeadlineState::Suggested => &mut self.suggested,
            HeadlineState::Scheduled => &mut self.scheduled,
            HeadlineState::Declined => &mut self.declined,
            HeadlineState::Writing => &mut self.writing,
            HeadlineState::Written => &mut self.written,
        }
    }
}

/// One headline of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<headline::Model>, DbErr> {
    let found = of_project(txn, project).filter(headline::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// Changes a headline only from the state it was read in, so two changes at the same time cannot both apply. After
/// [`NotKept::Taken`] the transaction is over.
pub(crate) async fn change(
    txn: &TenantTxn,
    read: &headline::Model,
    mut values: headline::ActiveModel,
    now: OffsetDateTime,
) -> Result<Result<headline::Model, NotKept>, DbErr> {
    values.updated_at = Set(now);
    let update = headline::Entity::update_many()
        .set(values)
        .filter(headline::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(headline::Column::Id.eq(read.id))
        .filter(headline::Column::State.eq(read.state));
    let changed = match update.exec(txn.conn()).await {
        Ok(changed) => changed.rows_affected,
        Err(error) if is_taken(&error) => return Ok(Err(NotKept::Taken)),
        Err(error) => return Err(error),
    };
    if changed == 0 {
        return Ok(Err(NotKept::ChangedMeanwhile));
    }
    let saved = find(txn, ProjectId::from(read.project_id), read.id).await?;
    Ok(saved.ok_or(NotKept::ChangedMeanwhile))
}

fn is_taken(error: &DbErr) -> bool {
    matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}

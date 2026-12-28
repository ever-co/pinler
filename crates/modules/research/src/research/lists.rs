// SPDX-License-Identifier: Apache-2.0
//! What the research chat shows of a project: its figures and the newest of its actions, checks and briefs.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_api::{
    ActionId, ActionItem, ActionStatus, AnswerCoverage, Brief, BriefId, Figures, Priority,
    RankLine, RankSample, RankStatus, RunCounts, RunId, Watch, WatchId,
};
use ever_pinler_research_data_api::CapturedBy;
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use uuid::Uuid;

use crate::figures::{CoverageView, DashboardView, DateSource, RankEvidenceView, RankView};
use crate::tables::rank_point::Standing;
use crate::tables::{action, brief, watch};

/// A count of rows, which is never below zero.
fn count(rows: i64) -> u64 {
    u64::try_from(rows).unwrap_or_default()
}

fn place(position: i32) -> u32 {
    u32::try_from(position).unwrap_or_default()
}

/// The figures of the page Figures in the form of the contract, which knows no page.
pub(super) fn figures_of(view: DashboardView) -> Figures {
    Figures {
        days: place(view.days),
        run_counts: RunCounts {
            queued: count(view.run_counts.queued),
            running: count(view.run_counts.running),
            completed: count(view.run_counts.completed),
            failed: count(view.run_counts.failed),
        },
        answer_coverage: view.answer_coverage.into_iter().map(coverage_of).collect(),
        organic_ranks: view.organic_ranks.into_iter().map(line_of).collect(),
    }
}

fn coverage_of(view: CoverageView) -> AnswerCoverage {
    AnswerCoverage {
        provider: view.provider_id,
        engine: view.engine,
        method: view.method,
        samples: count(view.samples),
        no_answer: count(view.no_answer),
        mention_known: count(view.mention_known),
        mentioned: count(view.mentioned),
        citation_known: count(view.citation_known),
        cited: count(view.cited),
    }
}

fn line_of(view: RankView) -> RankLine {
    RankLine {
        provider: view.provider_id,
        series: view.series,
        keyword: view.keyword,
        samples: count(view.samples),
        ranked_samples: count(view.ranked_samples),
        best_position: view.best_position.map(place),
        latest_position: view.latest_position.map(place),
        latest_evidence: Some(sample_of(&view.latest_evidence)),
    }
}

fn sample_of(view: &RankEvidenceView) -> RankSample {
    RankSample {
        run: RunId(view.run_id),
        position: place(view.index),
        observed_at: view.observed_at,
        date_source: match view.date_source {
            DateSource::Supplier => CapturedBy::Supplier,
            DateSource::Run => CapturedBy::Run,
        },
        returned: view.returned.map(count),
        status: match view.status {
            Standing::Ranked => RankStatus::Ranked,
            Standing::FoundWithoutPosition => RankStatus::FoundWithoutPosition,
            Standing::OutsideObserved => RankStatus::OutsideObserved,
            Standing::EmptyResults => RankStatus::EmptyResults,
            Standing::PartialResults => RankStatus::PartialResults,
            Standing::Unknown => RankStatus::Unknown,
        },
    }
}

/// The newest actions of a project.
pub(super) async fn actions(
    txn: &TenantTxn,
    project: Uuid,
    limit: u64,
) -> Result<Vec<action::Model>, DbErr> {
    action::Entity::find()
        .filter(action::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(action::Column::ProjectId.eq(project))
        .order_by_desc(action::Column::CreatedAt)
        .order_by_desc(action::Column::Id)
        .limit(limit)
        .all(txn.conn())
        .await
}

/// A word of a stored action that no version of this server writes is an error of the log.
fn word<T>(action: Uuid, word: &str, known: Option<T>) -> Answer<T> {
    known.ok_or_else(|| {
        let log = format!("action {action} is stored with the word {word}");
        CallError::permanent("stored_form", log)
    })
}

pub(super) fn action_of(row: action::Model) -> Answer<ActionItem> {
    let priority = match row.priority.as_str() {
        "high" => Some(Priority::High),
        "medium" => Some(Priority::Medium),
        "low" => Some(Priority::Low),
        _ => None,
    };
    let status = match row.status.as_str() {
        "open" => Some(ActionStatus::Open),
        "in_progress" => Some(ActionStatus::InProgress),
        "implemented" => Some(ActionStatus::Implemented),
        "verified" => Some(ActionStatus::Verified),
        "dismissed" => Some(ActionStatus::Dismissed),
        _ => None,
    };
    Ok(ActionItem {
        id: ActionId(row.id),
        run: RunId(row.run_id),
        position: place(row.ordinal),
        priority: word(row.id, &row.priority, priority)?,
        status: word(row.id, &row.status, status)?,
        title: row.title,
        reason: row.reason,
        created_at: row.created_at,
    })
}

pub(super) fn watch_of(row: watch::Model) -> Watch {
    Watch {
        id: WatchId(row.id),
        name: row.name,
        kind: row.kind,
        provider: row.provider_id,
        capability: row.capability,
        created_at: row.created_at,
    }
}

pub(super) fn brief_of(row: brief::Model) -> Brief {
    Brief {
        id: BriefId(row.id),
        run: RunId(row.run_id),
        title: row.title,
        created_at: row.created_at,
    }
}

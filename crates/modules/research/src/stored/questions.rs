// SPDX-License-Identifier: Apache-2.0
//! The answers to questions, each capture once, with where it falls by its sources.
//!
//! A report of an agency reads the answers of projects of other workspaces, which it was approved for. Each workspace
//! is asked in a transaction of its own, so the row policy still guards the rows.

use std::collections::HashMap;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_projects_api::{MAX_IDS, Project, ProjectId, Projects};
use ever_pinler_research_data_api::{
    AnswerScope, Bucket, BucketCount, ClassifiedAnswer, ClassifiedAsked, RunId,
};
use sea_orm::{ColumnTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _, Select};
use uuid::Uuid;

use super::StoredResearch;
use crate::figures::first_readings;
use crate::figures::questions::{bucket_named, name_of};
use crate::service::{Done, Stop};
use crate::tables::answer;

/// The answers to questions of a project, each capture once at its first reading.
pub(super) fn first_questions(txn: &TenantTxn, project: Uuid) -> Select<answer::Entity> {
    use answer::Column as A;
    let columns = [
        A::WorkspaceId,
        A::ProjectId,
        A::QuestionKey,
        A::RunCreatedAt,
        A::RunId,
    ];
    first_readings(txn, answer::Entity, project, columns).filter(A::QuestionKey.is_not_null())
}

pub(super) fn place(position: i32) -> u32 {
    u32::try_from(position).unwrap_or_default()
}

/// The projects asked for, in the order asked. One that is gone is left out.
async fn projects(
    data: &StoredResearch,
    call: &Call,
    scopes: &[AnswerScope],
) -> Answer<Vec<Project>> {
    let service = data.0.service::<dyn Projects>(&call.scope()?).await;
    let service = service.map_err(unanswered)?;
    let mut found: HashMap<ProjectId, Project> = HashMap::new();
    for part in scopes.chunks(MAX_IDS) {
        let ids = part.iter().map(|scope| scope.project).collect();
        let part = service.find_in_any_workspace(call, ids).await?;
        found.extend(part.into_iter().map(|project| (project.id, project)));
    }
    let asked = scopes.iter();
    Ok(asked
        .filter_map(|scope| found.get(&scope.project).cloned())
        .collect())
}

/// A transaction in the workspace of a project, with the rows of its runs made.
async fn opened(data: &StoredResearch, project: &Project) -> Done<TenantTxn> {
    let scope = TenantScope::for_workspace(project.workspace_id);
    let txn = data.txn(&scope).await?;
    data.count(&txn, project).await?;
    Ok(txn)
}

pub(super) fn failed(stop: Stop) -> ever_pinler_core::contract::CallError {
    match stop {
        Stop::Failed(error) => error,
        Stop::Refused(problem) => unanswered(problem.message),
    }
}

pub(super) async fn classified(
    data: &StoredResearch,
    call: &Call,
    asked: ClassifiedAsked,
) -> Answer<Vec<ClassifiedAnswer>> {
    let mut answers = Vec::new();
    for project in projects(data, call, &asked.scopes).await? {
        let txn = opened(data, &project).await.map_err(failed)?;
        let rows = answers_in(&txn, project.id.0, asked.buckets.as_deref()).await;
        answers.extend(rows.map_err(unanswered)?.into_iter().filter_map(view));
        txn.commit().await.map_err(unanswered)?;
    }
    Ok(answers)
}

async fn answers_in(
    txn: &TenantTxn,
    project: Uuid,
    buckets: Option<&[Bucket]>,
) -> Result<Vec<answer::Model>, DbErr> {
    use answer::Column as A;
    let mut answers = first_questions(txn, project);
    if let Some(buckets) = buckets {
        let names = buckets.iter().map(|bucket| name_of(*bucket));
        answers = answers.filter(A::Bucket.is_in(names));
    }
    answers
        .order_by_desc(A::RunCreatedAt)
        .order_by_asc(A::RunId)
        .order_by_asc(A::Position)
        .all(txn.conn())
        .await
}

fn view(row: answer::Model) -> Option<ClassifiedAnswer> {
    Some(ClassifiedAnswer {
        run: RunId(row.run_id),
        project: ProjectId(row.project_id),
        provider: row.provider_id,
        recorded_at: row.run_created_at,
        position: place(row.position),
        question: row.prompt?,
        engine: row.question_engine,
        bucket: bucket_named(&row.bucket?)?,
        coverage_position: row.coverage_position.map(place),
        competing_position: row.competing_position.map(place),
        competing_host: row.competing_host,
    })
}

pub(super) async fn counts(
    data: &StoredResearch,
    call: &Call,
    scopes: Vec<AnswerScope>,
) -> Answer<Vec<BucketCount>> {
    let mut counts = Vec::new();
    for project in projects(data, call, &scopes).await? {
        let txn = opened(data, &project).await.map_err(failed)?;
        let rows = counts_in(&txn, project.id.0).await.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        let found: HashMap<String, i64> = rows.into_iter().collect();
        let each = Bucket::ALL.into_iter().filter_map(|bucket| {
            let count = u64::try_from(*found.get(name_of(bucket))?).ok()?;
            let project = project.id;
            Some(BucketCount {
                project,
                bucket,
                count,
            })
        });
        counts.extend(each);
    }
    Ok(counts)
}

async fn counts_in(txn: &TenantTxn, project: Uuid) -> Result<Vec<(String, i64)>, DbErr> {
    use answer::Column as A;
    first_questions(txn, project)
        .select_only()
        .column(A::Bucket)
        .column_as(A::Id.count(), "count")
        .filter(A::Bucket.is_not_null())
        .group_by(A::Bucket)
        .into_tuple()
        .all(txn.conn())
        .await
}

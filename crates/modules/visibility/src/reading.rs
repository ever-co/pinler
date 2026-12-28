// SPDX-License-Identifier: Apache-2.0
//! The reading of stored answers. New answers come first, then those of the last 30 days, then older ones; within each,
//! the newest first. Each turn reads a batch of one project and queues the next turn while answers wait.
//!
//! The judge is the model of the project when its brand is judged by a model and the workspace connected it, else the
//! judge by name alone, whose verdicts say so. Only the companies whose verdict no longer holds go back to the judge:
//! those whose names changed, whose finds moved, or that a judge of another version ruled on. No model is asked when only
//! a domain went to a company or away from one. While the project is paused its answers wait.
//!
//! Reading an answer also notes the names it sets apart, with its day, so the weekly summary can say which are new.

use std::collections::BTreeMap;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::{JobKind, PartId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_judge_model::{ModelJudge, NAMES_VERSION, Pinned, Ruling, by_name_only};
use ever_pinler_model_api::{ModelChat, ModelClient};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_visibility_judge_api::JudgeRequest;
use time::Date;
use uuid::Uuid;

use crate::domain::found_names::names_in;
use crate::domain::reading::{Holds, Reading, reading};
use crate::pausing::is_paused;
use crate::settings::Prices;
use crate::store::companies::{brand_row, reading_judge};
use crate::store::days::day_of_each;
use crate::store::names_seen::note;
use crate::store::pauses::paused_since;
use crate::store::reading::{
    DOMAINS_MOVED, Read, Waiting, answers_there, count_calls, keep_reads, next_answers, next_due,
    tracked, verdicts_of,
};
use crate::summarising::count_again;
use crate::tables::setup::brand;

pub(crate) const READ: JobKind = JobKind::from_static("read-answers");

/// A turn reads one batch.
const LONGEST: Duration = Duration::from_secs(600);

/// The answers of a turn read by name alone.
const BY_NAMES: u64 = 500;

/// The answers of a turn read by a model, one call or a few each.
const BY_MODEL: u64 = 20;

/// How long an answer with a company left unjudged waits to be read again.
const AGAIN_AFTER: time::Duration = time::Duration::hours(1);

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(READ, ReadAnswers).limit(LONGEST)
}

/// Reads the waiting answers of a project as soon as the transaction that queued them is kept. One waits at a time.
pub(crate) async fn read_soon(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
) -> Result<(), DbErr> {
    let job = NewJob::about(READ, project).key(project.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The judge of a project.
enum Judge {
    /// The model it chose.
    Model {
        judge: ModelJudge,
        part: PartId,
        call: Call,
    },
    /// Names alone, without a model.
    Names,
}

impl Judge {
    fn version(&self) -> &str {
        match self {
            Self::Model { judge, .. } => judge.version(),
            Self::Names => NAMES_VERSION,
        }
    }

    const fn most(&self) -> u64 {
        match self {
            Self::Model { .. } => BY_MODEL,
            Self::Names => BY_NAMES,
        }
    }

    async fn rule(&self, request: &JudgeRequest) -> Answer<Ruling> {
        match self {
            Self::Model { judge, call, .. } => judge.rule(call, request).await,
            Self::Names => Ok(by_names(request)),
        }
    }
}

fn by_names(request: &JudgeRequest) -> Ruling {
    Ruling {
        judged: by_name_only(request),
        asked: Vec::new(),
    }
}

/// The judge of the brand: the model a person chose for it, when the workspace connected that one, else its names.
async fn judge_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    brand: &brand::Model,
) -> Result<Judge, JobError> {
    let Some((part, model)) = reading_judge(brand) else {
        return Ok(Judge::Names);
    };
    let connection = brand.judge_connection_id;
    let found = match cx
        .connected_as::<dyn ModelChat>(scope, &part, connection)
        .await
    {
        Ok(found) => found,
        Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
        Err(_) => return Ok(Judge::Names),
    };
    let Ok(client) = ModelClient::new(Ok(found)) else {
        return Ok(Judge::Names);
    };
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok(Judge::Names);
    };
    let pinned = Pinned {
        part: part.to_string(),
        model,
    };
    Ok(Judge::Model {
        judge: ModelJudge::new(client, pinned),
        part,
        call: cx.call(&workspace),
    })
}

/// One turn of the reading of one project.
pub(crate) struct ReadAnswers;

#[async_trait]
impl JobHandler<ModuleContext> for ReadAnswers {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        let prices: Prices = cx.settings(&scope).await?;
        let txn = cx.txn(&scope).await?;
        if paused_since(&txn, project).await?.is_some() {
            return Ok(());
        }
        let Some(brand) = brand_row(&txn, project).await? else {
            return Ok(());
        };
        let companies = tracked(&txn, project).await?;
        txn.commit().await?;
        let judge = judge_of(cx, &scope, &brand).await?;
        let txn = cx.txn(&scope).await?;
        let waiting = next_answers(&txn, project, cx.now(), (judge.most(), BY_NAMES)).await?;
        let domains_only = waiting.iter().all(|one| one.queued.reason == DOMAINS_MOVED);
        let when = if domains_only {
            Holds::WhileFound
        } else {
            Holds::Unchanged
        };
        let answers: Vec<Uuid> = waiting.iter().map(|one| one.answer.id).collect();
        let before = verdicts_of(&txn, &answers).await?;
        // The model may take its time, so no connection waits with us.
        txn.commit().await?;
        let mut reads = Vec::with_capacity(waiting.len());
        let mut asked = Vec::new();
        let mut failure = None;
        for one in &waiting {
            let asks = !domains_only && matches!(judge, Judge::Model { .. });
            if asks && is_paused(cx, &scope, project).await? {
                break;
            }
            let had = before.get(&one.answer.id).map_or(&[][..], Vec::as_slice);
            let read = reading(
                &one.answer.text,
                &one.answer.language,
                &companies,
                had,
                judge.version(),
                when,
            );
            let ruled = if domains_only {
                Ok(by_names(&read.request))
            } else {
                judge.rule(&read.request).await
            };
            match ruled {
                Ok(ruling) => {
                    asked.push(ruling.asked.clone());
                    reads.push(read_of(one, &read, &ruling));
                }
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        let now = cx.now();
        let txn = cx.txn(&scope).await?;
        // An answer may have been deleted while the model read it. What reading it cost still counts.
        let there = answers_there(&txn, &answers).await?;
        reads.retain(|read| there.contains(&read.waiting.answer.id));
        keep_reads(&txn, cx.ids(), now, now + AGAIN_AFTER, &reads).await?;
        let read: Vec<Uuid> = reads.iter().map(|one| one.waiting.answer.id).collect();
        let days = day_of_each(&txn, &read).await?;
        note(&txn, cx.ids(), project, names_of(&reads, &days), now).await?;
        count_again(cx, &txn, project, days.into_values()).await?;
        if let Judge::Model { part, .. } = &judge {
            let price = i64::try_from(prices.judge_micros()).unwrap_or(i64::MAX);
            for calls in asked.iter().filter(|calls| !calls.is_empty()) {
                count_calls(&txn, cx.ids(), now, project, part.as_str(), calls, price).await?;
            }
        }
        if failure.is_none()
            && let Some(due) = next_due(&txn, project).await?
        {
            let next = NewJob::about(READ, project)
                .key(format!("{project}:{}", job.id))
                .at(due.max(now));
            cx.jobs().add(&txn, next).await?;
        }
        txn.commit().await?;
        match failure {
            Some(error) => Err(JobError::retry(format!(
                "the judge gave no ruling: {}",
                error.code
            ))),
            None => Ok(()),
        }
    }
}

/// The names these answers set apart, each with the first of their days.
fn names_of(reads: &[Read<'_>], days: &BTreeMap<Uuid, Date>) -> BTreeMap<String, Date> {
    let mut first: BTreeMap<String, Date> = BTreeMap::new();
    for read in reads {
        let answer = &read.waiting.answer;
        let Some(day) = days.get(&answer.id) else {
            continue;
        };
        for name in names_in(&answer.text) {
            let known = first.entry(name).or_insert(*day);
            *known = (*known).min(*day);
        }
    }
    first
}

/// What reading one answer keeps.
fn read_of<'a>(waiting: &'a Waiting, read: &Reading, ruling: &Ruling) -> Read<'a> {
    let rows = read.rows(&ruling.judged);
    let again = Reading::left_unjudged(&rows);
    Read {
        waiting,
        rows,
        again,
    }
}

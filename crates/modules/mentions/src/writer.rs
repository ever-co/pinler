// SPDX-License-Identifier: Apache-2.0
//! The job that has a pitch written by the model a workspace connected with its own key. The model is asked once, outside
//! any transaction. What it writes becomes a draft like any other: checked again, and approved by a person or never sent.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, RetrySchedule};
use ever_pinler_model_api::ChatReply;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_submissions_api::ProductProfile;

use crate::domain::pitches::fields::{Fields, written_subject};
use crate::domain::pitches::kinds::{PitchOrigin, PitchState};
use crate::domain::pitches::prompt::{
    Brief, BriefPage, BriefProduct, FirstMessage, PARALLEL_WRITES, WRITING_WAIT, request,
};
use crate::domain::pitches::refusals::Stopped;
use crate::domain::pitches::reply::{WrittenPitch, pitch_from_reply};
use crate::domain::pitches::sentences::{INTERRUPTED, UNEXPECTED};
use crate::domain::pitches::writing::{Used, Writing};
use crate::domain::reasons::Reason;
use crate::domain::threads::kinds::PitchPurpose;
use crate::neighbours::{profile, project, writer};
use crate::pitches::facts::{Facts, quotable};
use crate::pitches::version::{Held, save};
use crate::pitches::writes::{WRITE, keep};
use crate::pitches::{fields_of, hold_by_id, label_of, refusal};
use crate::tables::{pitch, prospect, settings as settings_table};
use crate::threads::{self, replies};
use crate::{prospects, settings};

const NO_PROFILE: &str = "Save a product profile first, so Pinler knows what the pitch can say.";
const CHANGED: &str = "The pitch changed while Pinler wrote it. Ask again.";
/// The longest a write may take. One found past it ends, and is not run again.
const LONGEST: std::time::Duration = std::time::Duration::from_hours(1);

/// The kind of job, for the module.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(WRITE, WritePitch)
        .retry(RetrySchedule::NEVER)
        .spends_money()
        .limit(LONGEST)
        .parallel(PARALLEL_WRITES)
}

/// Why a write ended without a text, and what the model used before.
struct Ended {
    sentence: String,
    used: Used,
}

impl Ended {
    fn of(stopped: Stopped<'_>, used: Used) -> Self {
        Self {
            sentence: stopped.sentence().to_owned(),
            used,
        }
    }

    fn refused(sentence: &str) -> Self {
        Self::of(Stopped::Refused(sentence), Used::default())
    }

    /// A refusal is told in its own words. What went wrong inside is for the log.
    fn by(error: &ApiError, used: Used) -> Self {
        let problem = &error.problem;
        if problem.status >= 500 {
            tracing::warn!(code = %problem.code, "a pitch could not be written");
            return Self::of(Stopped::Unknown, used);
        }
        Self::of(Stopped::Refused(&problem.message), used)
    }
}

impl From<ApiError> for Ended {
    fn from(error: ApiError) -> Self {
        Self::by(&error, Used::default())
    }
}

/// What the model gets to know, read before it is asked.
struct Known {
    facts: Facts,
    brief: Brief,
}

/// The rows a text is written from.
struct Rows {
    page: Option<prospect::Model>,
    settings: Option<settings_table::Model>,
    /// The pitch that opened the thread, for a follow-up or an answer.
    first: Option<pitch::Model>,
    /// The latest reply, for an answer.
    reply: Option<String>,
    /// Why no answer can be written.
    unanswerable: Option<&'static str>,
}

async fn rows(cx: &ModuleContext, scope: &TenantScope, row: &pitch::Model) -> ApiResult<Rows> {
    let id = ProjectId::from(row.project_id);
    let txn = cx.txn(scope).await?;
    let in_thread = row.thread_id.filter(|_| row.purpose != PitchPurpose::Pitch);
    let first = match in_thread {
        Some(thread) => threads::opening(&txn, thread).await?,
        None => None,
    };
    let answered = in_thread.filter(|_| row.purpose == PitchPurpose::Answer);
    let reply = match answered {
        Some(thread) => replies::latest(&txn, thread).await?,
        None => None,
    };
    let rows = Rows {
        page: prospects::find(&txn, id, row.prospect_id).await?,
        settings: settings::find(&txn, id).await?,
        first,
        reply: reply.map(|reply| reply.text),
        unanswerable: threads::unanswerable(&txn, row).await?,
    };
    txn.rollback().await?;
    Ok(rows)
}

/// A page that left the shortlist or whose site was blocked since gets no text, and a reply only the person answers gets
/// none either.
async fn know(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    row: &pitch::Model,
) -> Result<Known, Ended> {
    let id = ProjectId::from(row.project_id);
    let project = project(cx, scope, call, id).await?;
    let rows = rows(cx, scope, row).await?;
    let page = rows.page.as_ref();
    let page = page.ok_or_else(|| Ended::refused(UNEXPECTED))?;
    if let Some(refusal) = refusal(page, rows.settings.as_ref()) {
        return Err(Ended::refused(&refusal));
    }
    let profile = profile(cx, scope, call, id).await?;
    let profile = profile.ok_or_else(|| Ended::refused(NO_PROFILE))?;
    if let Some(refusal) = rows.unanswerable {
        return Err(Ended::refused(refusal));
    }
    Ok(Known {
        brief: brief(row, page, &profile, &rows),
        facts: Facts::of(&project, Some(&profile)),
    })
}

fn brief(
    row: &pitch::Model,
    page: &prospect::Model,
    profile: &ProductProfile,
    rows: &Rows,
) -> Brief {
    let reasons = page.reasons.0.iter();
    let (found, reasons): (Vec<&Reason>, Vec<&Reason>) =
        reasons.partition(|reason| reason.is_in_words_from_outside());
    let words = |reasons: Vec<&Reason>| -> Vec<String> {
        let words = reasons.into_iter().map(|reason| reason.detail.clone());
        words.collect()
    };
    let sender = settings::sender(rows.settings.as_ref());
    let first = rows.first.as_ref();
    Brief {
        kind: row.kind,
        purpose: row.purpose,
        subject: row.subject.clone(),
        page: BriefPage {
            address: page.address.clone(),
            title: page.title.clone(),
            text: row.page_text.clone(),
        },
        reasons: words(reasons),
        found: words(found),
        product: BriefProduct {
            name: profile.name.clone(),
            summary: profile.summary.clone(),
            description: profile.description.clone(),
            website: row.target_url.clone(),
        },
        target_url: row.target_url.clone(),
        recipient_name: row.recipient_name.clone(),
        sender_name: sender.map(|sender| sender.name.clone()),
        first_message: first.map(|first| FirstMessage {
            subject: first.subject.clone(),
            body: first.body.clone(),
        }),
        reply: rows.reply.clone(),
    }
}

/// Asks the model once.
async fn answer(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    writer_id: &str,
    brief: &Brief,
) -> Result<ChatReply, Ended> {
    let model = writer(cx, scope, writer_id).await?;
    let mut call = call.clone();
    call.deadline = cx.now() + WRITING_WAIT;
    let answer = model.complete(&call, request(brief)).await;
    answer.map_err(|error| {
        let said = error.person.filter(|sentence| !sentence.is_empty());
        let stopped = said.as_deref().map_or(Stopped::Unknown, Stopped::Model);
        Ended::of(stopped, Used::default())
    })
}

/// Keeps what the model wrote as a new version, checked like any other, in one step with what the write used. A pitch
/// that changed, was approved or was closed meanwhile stays as it is.
async fn keep_text(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    started: &pitch::Model,
    facts: &Facts,
    written: WrittenPitch,
    used: &Used,
) -> ApiResult<()> {
    let changed = || Problem::conflict("pitch_conflict", CHANGED);
    let id = ProjectId::from(started.project_id);
    let txn = cx.txn(scope).await?;
    let page = prospects::hold(&txn, id, started.prospect_id).await?;
    let page = page.ok_or_else(changed)?;
    let row = hold_by_id(&txn, started.id).await?;
    let row = row.ok_or_else(changed)?;
    if row.revision != started.revision || row.state != PitchState::Draft {
        return Err(changed().into());
    }
    let settings = settings::find(&txn, id).await?;
    let label = label_of(&page);
    let quotable = quotable(&txn, &row).await?;
    let held = Held {
        row: &row,
        page: &label,
        facts,
        sender: settings::sender(settings.as_ref()),
        quotable: quotable.as_deref(),
    };
    let subject = written_subject(row.purpose, &row.subject, &written.subject);
    let next = Fields {
        subject: subject.to_owned(),
        body: written.body,
        ..fields_of(&row)
    };
    let saved = save(cx, call, &txn, held, next, PitchOrigin::Pinler).await?;
    if let Some(last) = &row.writing {
        let done = last.0.clone().done(used.clone(), cx.now());
        keep(&txn, &saved, done).await?;
    }
    txn.commit().await?;
    Ok(())
}

async fn write(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    row: &pitch::Model,
    writing: &Writing,
) -> Result<(), Ended> {
    let known = know(cx, scope, call, row).await?;
    let reply = answer(cx, scope, call, &writing.writer_id, &known.brief).await?;
    let used = Used::from(&reply);
    let written = pitch_from_reply(&reply.text)
        .map_err(|sentence| Ended::of(Stopped::Refused(sentence), used.clone()))?;
    let kept = keep_text(cx, scope, call, row, &known.facts, written, &used).await;
    kept.map_err(|error| Ended::by(&error, used))
}

/// Takes the write of a pitch that still waits. Nothing when it was dropped, or when another job has it.
async fn start(
    cx: &ModuleContext,
    scope: &TenantScope,
    job: &Job,
) -> Result<Option<(pitch::Model, Writing)>, JobError> {
    let txn = cx.txn(scope).await?;
    let Some(row) = hold_by_id(&txn, job.record()?).await? else {
        return Ok(None);
    };
    let waiting = row.writing.as_ref().map(|last| last.0.clone());
    let waiting = waiting.filter(Writing::is_waiting);
    let Some(waiting) = waiting.filter(|_| row.state == PitchState::Draft) else {
        return Ok(None);
    };
    let running = waiting.started(row.revision, cx.now());
    let row = keep(&txn, &row, running.clone()).await?;
    txn.commit().await?;
    Ok(Some((row, running)))
}

/// Ends a write that is still going on, with why.
async fn end(
    cx: &ModuleContext,
    job: &Job,
    ended: impl FnOnce(&Writing) -> Ended + Send,
) -> Result<(), JobError> {
    let txn = cx.txn(&job.scope()?).await?;
    let Some(row) = hold_by_id(&txn, job.record()?).await? else {
        return Ok(());
    };
    let going_on = row.writing.as_ref().map(|last| last.0.clone());
    let Some(going_on) = going_on.filter(Writing::is_busy) else {
        return Ok(());
    };
    let Ended { sentence, used } = ended(&going_on);
    let failed = going_on.failed(&sentence, used, cx.now());
    keep(&txn, &row, failed).await?;
    txn.commit().await?;
    Ok(())
}

struct WritePitch;

#[async_trait]
impl JobHandler<ModuleContext> for WritePitch {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        // A workspace that is gone takes its pitches with it.
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let Some((row, writing)) = start(cx, &scope, job).await? else {
            return Ok(());
        };
        let call = cx.call(&workspace);
        match write(cx, &scope, &call, &row, &writing).await {
            Ok(()) => Ok(()),
            Err(ended) => end(cx, job, |_| ended).await,
        }
    }

    /// The server stopped or the write ran past its time. Once the model was asked, it may have been paid.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        end(cx, job, |writing| {
            let why = if writing.is_waiting() {
                UNEXPECTED
            } else {
                INTERRUPTED
            };
            Ended::refused(why)
        })
        .await
    }
}

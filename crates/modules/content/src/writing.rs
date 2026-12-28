// SPDX-License-Identifier: Apache-2.0
//! The job that writes an article: one request to the writing model of the workspace, and its answer kept as a draft.
//!
//! The request spends tokens of the workspace, so an attempt is never repeated. A job that ran past its limit, or whose
//! server stopped, ends its attempt with a sentence, and the person looks at the usage of their account before asking
//! again. What the model counted stays on the attempt also when its answer could not be kept.

pub(crate) mod messages;
pub(crate) mod reply;
#[cfg(test)]
mod tests;

use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, RetrySchedule};
use ever_pinler_model_api::{ChatReply, ChatRequest};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Project, Projects};
use sea_orm::ActiveValue::Set;
use time::Duration;
use uuid::Uuid;

use self::messages::Wanted;
use self::reply::article_of;
use crate::attempts::{End, begin, by_id, end, project_of};
use crate::drafts::Draft;
use crate::headlines::{change, find as find_headline};
use crate::settings::find as find_settings;
use crate::submitting::{Submission, not_scheduled, submit};
use crate::tables::kinds::{ArticleOrigin, AttemptState, HeadlineState};
use crate::tables::{headline, writing_job};
use crate::writers::{Writer, writer};

/// The kind of the job.
pub(crate) const WRITE_ARTICLE: JobKind = JobKind::from_static("write-article");
/// How long the model may take.
pub(crate) const ANSWER_WAIT: Duration = Duration::minutes(15);
/// How long an attempt may take with everything around the model.
const LONGEST: std::time::Duration = std::time::Duration::from_mins(20);
/// How many articles one server writes at once.
const AT_ONCE: usize = 3;

const INTERRUPTED: &str =
    "Writing was interrupted. Check the model usage on your account before asking again.";
const UNEXPECTED: &str = "Pinler could not finish this article. Try again.";

pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(WRITE_ARTICLE, WriteArticle)
        .parallel(AT_ONCE)
        .retry(RetrySchedule::NEVER)
        .limit(LONGEST)
        .spends_money()
}

struct WriteArticle;

/// Everything an attempt needs before it asks.
struct Ready {
    writer: Writer,
    request: ChatRequest,
    project: Project,
}

#[ever_pinler_core::async_trait]
impl JobHandler<ModuleContext> for WriteArticle {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let found = by_id(&txn, id).await?;
        txn.rollback().await?;
        let Some(attempt) = found.filter(|row| row.state == AttemptState::Queued) else {
            return Ok(());
        };
        let workspace = cx.workspaces().get(scope.workspace()).await?;
        let workspace =
            workspace.ok_or_else(|| JobError::Permanent("no such workspace".to_owned()))?;
        let ready = match prepare(cx, &scope, &workspace, &attempt).await? {
            Ok(ready) => ready,
            Err(sentence) => return fail(cx, &scope, &attempt, &sentence, None).await,
        };
        let txn = cx.txn(&scope).await?;
        if !begin(&txn, id, cx.now()).await? {
            txn.rollback().await?;
            return Ok(());
        }
        txn.commit().await?;
        let mut call = cx.call(&workspace);
        call.deadline = cx.now() + ANSWER_WAIT;
        let request = ready.writer.addressed(ready.request);
        match ready.writer.model.complete(&call, request).await {
            Ok(reply) => keep(cx, &scope, &attempt, &ready.project, &reply).await,
            Err(error) => {
                let log = format!("the model {} failed: {}", attempt.writer_id, error.log);
                fail(cx, &scope, &attempt, &said(error), None).await?;
                Err(JobError::Permanent(log))
            }
        }
    }

    /// An attempt that is running has asked the model, whatever stopped it after that, so the person looks at the usage
    /// before they ask again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let attempt = by_id(&txn, id).await?;
        txn.rollback().await?;
        let Some(attempt) = attempt else {
            return Ok(());
        };
        let sentence = match attempt.state {
            AttemptState::Running => INTERRUPTED,
            _ => UNEXPECTED,
        };
        fail(cx, &scope, &attempt, sentence, None).await
    }
}

/// A model reports in plain sentences a person can act on.
fn said(error: CallError) -> String {
    let sentence = error.person.filter(|sentence| !sentence.is_empty());
    sentence.unwrap_or_else(|| UNEXPECTED.to_owned())
}

/// The model and the request, or the sentence the attempt fails with before anybody was asked.
async fn prepare(
    cx: &ModuleContext,
    scope: &TenantScope,
    workspace: &Workspace,
    attempt: &writing_job::Model,
) -> Result<Result<Ready, String>, JobError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let call = cx.call(workspace);
    let project = match projects.find(&call, project_of(attempt)).await? {
        Ok(project) => project,
        Err(refused) => return Ok(Err(refused.message)),
    };
    let txn = cx.txn(scope).await?;
    let settings = find_settings(&txn, project.id).await?;
    let headline = find_headline(&txn, project.id, attempt.headline_id).await?;
    txn.rollback().await?;
    let headline =
        headline.ok_or_else(|| JobError::Permanent("the headline is gone".to_owned()))?;
    if headline.state != HeadlineState::Writing {
        // Somebody handed in the article meanwhile. Nobody pays for a second one.
        return Ok(Err(not_scheduled(headline.state).message));
    }
    let call = cx.call(workspace);
    let writer = match writer(cx, scope, &call, project.id, &attempt.writer_id).await {
        Ok(writer) => writer,
        Err(why) => return why.told().map(Err).map_err(JobError::Permanent),
    };
    let wanted = Wanted {
        headline: &headline,
        project: &project,
        choices: &settings.choices,
        links: &[],
    };
    let request = wanted.request();
    Ok(Ok(Ready {
        writer,
        request,
        project,
    }))
}

/// Keeps the answer as a draft Pinler wrote, checked like any other.
async fn keep(
    cx: &ModuleContext,
    scope: &TenantScope,
    attempt: &writing_job::Model,
    project: &Project,
    reply: &ChatReply,
) -> Result<(), JobError> {
    let written = match article_of(&reply.text) {
        Ok(written) => written,
        Err(sentence) => return fail(cx, scope, attempt, sentence, Some(reply)).await,
    };
    let txn = cx.txn(scope).await?;
    // The settings and the headline may have changed while the model wrote.
    let settings = find_settings(&txn, project.id).await?;
    let headline = find_headline(&txn, project.id, attempt.headline_id).await?;
    let headline =
        headline.ok_or_else(|| JobError::Permanent("the headline is gone".to_owned()))?;
    let submission = Submission {
        project,
        settings: &settings,
        draft: Draft {
            title: written.title,
            slug: headline.slug.clone(),
            meta_description: written.meta_description,
            markdown: written.markdown,
            sources: headline.source_url.iter().cloned().collect(),
            cover: None,
            tool: None,
        },
        headline: &headline,
        origin: ArticleOrigin::Pinler,
    };
    let submitted = match submit(&txn, submission, cx.ids(), cx.now()).await? {
        Ok(submitted) => submitted,
        Err(refused) => {
            txn.rollback().await?;
            return fail(cx, scope, attempt, &refused.message, Some(reply)).await;
        }
    };
    let done = End::Done(submitted.article.id);
    if !end(&txn, attempt.id, done, Some(reply), cx.now()).await? {
        // The attempt was given up meanwhile, and the person was told so.
        txn.rollback().await?;
        return Ok(());
    }
    txn.commit().await?;
    Ok(())
}

/// Ends an attempt that has not ended and gives its headline back to the queue.
async fn fail(
    cx: &ModuleContext,
    scope: &TenantScope,
    attempt: &writing_job::Model,
    sentence: &str,
    reply: Option<&ChatReply>,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let has_ended = end(&txn, attempt.id, End::Failed(sentence), reply, cx.now()).await?;
    if has_ended {
        reopen(cx, &txn, attempt).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// The headline waits for its article again, unless somebody wrote it meanwhile.
async fn reopen(
    cx: &ModuleContext,
    txn: &TenantTxn,
    attempt: &writing_job::Model,
) -> Result<(), JobError> {
    let headline: Uuid = attempt.headline_id;
    let headline = find_headline(txn, project_of(attempt), headline).await?;
    let Some(headline) = headline.filter(|row| row.state == HeadlineState::Writing) else {
        return Ok(());
    };
    let waiting = headline::ActiveModel {
        state: Set(HeadlineState::Scheduled),
        ..Default::default()
    };
    // Another change of the headline since this read is newer and stays.
    let _ = change(txn, &headline, waiting, cx.now()).await?;
    Ok(())
}

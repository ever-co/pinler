// SPDX-License-Identifier: Apache-2.0
//! The mini-tool of an article, and the job that writes one: one request to the writing model of the workspace, and its
//! answer kept as a new version of the article.
//!
//! The request spends tokens of the workspace, so an attempt is never repeated. A tool whose own checks would hold the
//! approval is not kept, and neither is one for an article whose tool somebody changed meanwhile.

pub(crate) mod messages;
pub(crate) mod reply;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use ever_pinler_article_output::Tool;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, RetrySchedule};
use ever_pinler_model_api::{ChatReply, ChatRequest, Stop};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use time::Duration;

use self::messages::WantedTool;
use self::reply::tool_of;
use crate::articles::{NextVersion, NotSaved, find as find_article, save, version};
use crate::checks::{Check, Checks};
use crate::drafts::Draft;
use crate::headlines::find as find_headline;
use crate::settings::find as find_settings;
use crate::submitting::{checks_of, not_saved};
use crate::tables::kinds::{ArticleOrigin, AttemptState};
use crate::tables::{article, tool_job};
use crate::tool_attempts::{ToolEnd, begin, by_id, end};
use crate::writers::{Writer, writer};

/// The least and the most height of a frame in pixels.
pub(crate) const HEIGHTS: (u32, u32) = (120, 2000);
/// The height of a frame nobody chose one for.
pub(crate) const USUAL_HEIGHT: u32 = 480;
/// The longest name of a tool.
pub(crate) const LONGEST_TITLE: usize = 120;
/// The longest page of a tool.
pub(crate) const LONGEST_HTML: usize = 100_000;

/// The kind of the job.
pub(crate) const WRITE_TOOL: JobKind = JobKind::from_static("write-tool");
/// How long the model may take.
pub(crate) const ANSWER_WAIT: Duration = Duration::minutes(15);
/// How long an attempt may take with everything around the model.
const LONGEST: std::time::Duration = std::time::Duration::from_mins(20);
/// How many tools one server writes at once.
const AT_ONCE: usize = 3;
/// How often a tool is put on an article that others keep saving.
const TRIES: usize = 5;

const INTERRUPTED: &str = "Writing the mini-tool was interrupted. Check the model usage on your account before asking again.";
const UNEXPECTED: &str = "Pinler could not finish this mini-tool. Ask again.";
const CUT_OFF: &str = "The model reached the most it may answer before the mini-tool was whole. Ask for a smaller tool.";
const CHANGED_MEANWHILE: &str = "Someone changed the mini-tool while Pinler wrote one, so the article keeps theirs. Ask again to replace it.";

pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(WRITE_TOOL, WriteTool)
        .parallel(AT_ONCE)
        .retry(RetrySchedule::NEVER)
        .limit(LONGEST)
        .spends_money()
}

struct WriteTool;

/// Everything an attempt needs before it asks.
struct Ready {
    writer: Writer,
    request: ChatRequest,
}

#[ever_pinler_core::async_trait]
impl JobHandler<ModuleContext> for WriteTool {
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
            Err(sentence) => {
                return finish(cx, &scope, &attempt, ToolEnd::failed(sentence), None).await;
            }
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
            Ok(reply) => keep(cx, &scope, &attempt, &reply).await,
            Err(error) => {
                let log = format!("the model {} failed: {}", attempt.writer_id, error.log);
                finish(cx, &scope, &attempt, ToolEnd::failed(said(error)), None).await?;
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
        finish(cx, &scope, &attempt, ToolEnd::failed(sentence), None).await
    }
}

/// A model reports in plain sentences a person can act on.
fn said(error: CallError) -> String {
    let sentence = error.person.filter(|sentence| !sentence.is_empty());
    sentence.unwrap_or_else(|| UNEXPECTED.to_owned())
}

/// The model and the request about the article as it stands now, or the sentence the attempt fails with before anybody
/// was asked.
async fn prepare(
    cx: &ModuleContext,
    scope: &TenantScope,
    workspace: &Workspace,
    attempt: &tool_job::Model,
) -> Result<Result<Ready, String>, JobError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let call = cx.call(workspace);
    let found = projects.find(&call, ProjectId::from(attempt.project_id));
    let project = match found.await? {
        Ok(project) => project,
        Err(refused) => return Ok(Err(refused.message)),
    };
    let txn = cx.txn(scope).await?;
    let settings = find_settings(&txn, project.id).await?;
    let article = article_of(&txn, attempt).await?;
    txn.rollback().await?;
    let writer = match writer(cx, scope, &call, project.id, &attempt.writer_id).await {
        Ok(writer) => writer,
        Err(why) => return why.told().map(Err).map_err(JobError::Permanent),
    };
    let wanted = WantedTool {
        description: &attempt.description,
        article: &article,
        project: &project,
        choices: &settings.choices,
    };
    let request = wanted.request();
    Ok(Ok(Ready { writer, request }))
}

async fn article_of(
    txn: &TenantTxn,
    attempt: &tool_job::Model,
) -> Result<article::Model, JobError> {
    let project = ProjectId::from(attempt.project_id);
    let found = find_article(txn, project, attempt.article_id).await?;
    found.ok_or_else(gone)
}

fn gone() -> JobError {
    JobError::Permanent("the article is gone".to_owned())
}

/// Keeps the tool as a new version of the article, or says why it was not kept.
async fn keep(
    cx: &ModuleContext,
    scope: &TenantScope,
    attempt: &tool_job::Model,
    reply: &ChatReply,
) -> Result<(), JobError> {
    let asked = attempt.height.and_then(|height| u32::try_from(height).ok());
    let read = match reply.stop {
        Stop::TokenLimit => Err(CUT_OFF),
        _ => tool_of(&reply.text, asked),
    };
    let tool = match read {
        Ok(tool) => tool,
        Err(sentence) => {
            let failed = ToolEnd::failed(sentence);
            return finish(cx, scope, attempt, failed, Some(reply)).await;
        }
    };
    let txn = cx.txn(scope).await?;
    let failed = match put(cx, &txn, attempt, tool).await? {
        Ok(revision) => {
            let done = ToolEnd::Done(revision);
            if end(&txn, attempt.id, done, Some(reply), cx.now()).await? {
                txn.commit().await?;
                return Ok(());
            }
            // The attempt was given up meanwhile, and the person was told so.
            txn.rollback().await?;
            return Ok(());
        }
        Err(failed) => failed,
    };
    txn.rollback().await?;
    finish(cx, scope, attempt, failed, Some(reply)).await
}

/// Puts the tool on the article as it stands now. The tool is paid, so a change of the same moment must not lose it: the
/// article is read again then. The answer is the revision that holds the tool.
async fn put(
    cx: &ModuleContext,
    txn: &TenantTxn,
    attempt: &tool_job::Model,
    tool: Tool,
) -> Result<Result<i32, ToolEnd>, JobError> {
    for _ in 0..TRIES {
        match put_once(cx, txn, attempt, tool.clone()).await? {
            Ok(Some(revision)) => return Ok(Ok(revision)),
            Ok(None) => {}
            Err(end) => return Ok(Err(end)),
        }
    }
    let why = not_saved(NotSaved::ChangedMeanwhile);
    Ok(Err(ToolEnd::failed(why.message)))
}

/// The same once. Nothing is there when somebody saved another version after the article was read.
async fn put_once(
    cx: &ModuleContext,
    txn: &TenantTxn,
    attempt: &tool_job::Model,
    tool: Tool,
) -> Result<Result<Option<i32>, ToolEnd>, JobError> {
    let project = ProjectId::from(attempt.project_id);
    let row = find_article(txn, project, attempt.article_id).await?;
    let row = row.ok_or_else(gone)?;
    let mut draft = Draft::of_article(&row)?;
    let asked = version(txn, row.id, attempt.revision).await?;
    let asked = asked.as_ref().map(Draft::of_version).transpose()?;
    if asked.and_then(|asked| asked.tool) != draft.tool {
        return Ok(Err(ToolEnd::failed(CHANGED_MEANWHILE)));
    }
    let settings = find_settings(txn, project).await?;
    let headline = find_headline(txn, project, row.headline_id).await?;
    let headline =
        headline.ok_or_else(|| JobError::Permanent("the headline is gone".to_owned()))?;
    draft.tool = None;
    let before = checks_of(&draft, &settings.choices, &headline);
    draft.tool = Some(tool);
    let checks = checks_of(&draft, &settings.choices, &headline);
    let added = added_holds(&before, &checks);
    if !added.0.is_empty() {
        return Ok(Err(refused(added)));
    }
    if draft.hash() == row.content_hash {
        return Ok(Ok(Some(row.revision)));
    }
    let next = NextVersion {
        version: cx.ids().next(),
        draft,
        checks,
        origin: ArticleOrigin::Pinler,
        approved_at: None,
    };
    Ok(match save(txn, &row, next, cx.now()).await? {
        Ok(saved) => Ok(Some(saved.revision)),
        Err(NotSaved::ChangedMeanwhile) => Ok(None),
        Err(why) => Err(ToolEnd::failed(not_saved(why).message)),
    })
}

/// The checks that would hold the approval because of the tool alone.
fn added_holds(before: &Checks, after: &Checks) -> Checks {
    let key = |check: &Check| (check.code.clone(), check.message.clone());
    let known: HashSet<(String, String)> = before.blocking().map(key).collect();
    let added = after
        .blocking()
        .filter(|check| !known.contains(&key(check)));
    Checks(added.cloned().collect())
}

fn refused(checks: Checks) -> ToolEnd {
    let said: Vec<&str> = checks
        .0
        .iter()
        .map(|check| check.message.as_str())
        .collect();
    let sentence = format!(
        "The mini-tool the model wrote was not saved. {} Ask again.",
        said.join(" ")
    );
    ToolEnd::Failed { sentence, checks }
}

/// Ends an attempt that has not ended.
async fn finish(
    cx: &ModuleContext,
    scope: &TenantScope,
    attempt: &tool_job::Model,
    how: ToolEnd,
    reply: Option<&ChatReply>,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    end(&txn, attempt.id, how, reply, cx.now()).await?;
    txn.commit().await?;
    Ok(())
}

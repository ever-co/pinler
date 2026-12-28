// SPDX-License-Identifier: Apache-2.0
//! Set-up research: the model a person chose drafts the brand, its competitors, personas and prompts. The draft is kept
//! for the person to change and save; a model that refuses leaves its words and nothing else.

use std::borrow::Cow;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::name::{JobKind, PartId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_model_api::{
    ChatReply, Missing, ModelChat, ModelClient, ModelError, NOT_CONNECTED,
};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::{ProjectId, Projects};
use uuid::Uuid;

use crate::domain::draft::{Reading, Subject, read, request};
use crate::store::calls::{self, CallEnd};
use crate::store::companies::brand_row;
use crate::store::pauses::paused_since;
use crate::store::setups::{self, RunEnd};
use crate::tables::kinds::CallOutcome;
use crate::tables::setup::brand;
use crate::tables::work::setup_run;

const SETUP_RESEARCH: JobKind = JobKind::from_static("setup-research");
/// A person waits for the draft, so a model that takes longer is given up.
const LONGEST: Duration = Duration::from_secs(150);
/// A paid call is never sent twice: the job tries once.
const NO_PAUSES: [Duration; 0] = [];

const GAVE_UP: &str = "The model did not answer in time. Start the research again.";
const NO_DRAFT: &str =
    "The model answered without a draft. Start the research again, or choose another model.";
const PAUSED: &str = "This project was paused. Resume it, then start the research again.";
const PROJECT_GONE: &str = "This project is no longer there.";
const WRONG_PLUGIN: &str = "This is no writing model. Choose another one.";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(SETUP_RESEARCH, SetupResearch)
        .retry(RetrySchedule(Cow::Borrowed(&NO_PAUSES)))
        .limit(LONGEST)
        .spends_money()
}

/// The job of one run.
pub(crate) fn for_run(run: Uuid) -> NewJob {
    NewJob::about(SETUP_RESEARCH, run).key(run.to_string())
}

pub(crate) struct SetupResearch;

#[async_trait]
impl JobHandler<ModuleContext> for SetupResearch {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, run) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let Some(taken) = setups::take(&txn, run, cx.now()).await? else {
            return Ok(());
        };
        let brand = brand_row(&txn, taken.project_id).await?;
        let paused = paused_since(&txn, taken.project_id).await?.is_some();
        // The model may take its time, so no connection waits with us.
        txn.commit().await?;
        if paused {
            let end = RunEnd::Failed(PAUSED.to_owned());
            return write_down(cx, &scope, &taken, end, None).await;
        }
        let (end, call_end) = match subject(cx, &scope, &taken, brand).await? {
            Ok(subject) => ask(cx, &scope, &taken, &subject).await?,
            Err(sentence) => (RunEnd::Failed(sentence.to_owned()), None),
        };
        write_down(cx, &scope, &taken, end, call_end).await
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, run) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        setups::end(&txn, run, RunEnd::Failed(GAVE_UP.to_owned()), cx.now()).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// The site the research is about: the brand where it is set, else the project's own domain.
async fn subject(
    cx: &ModuleContext,
    scope: &TenantScope,
    taken: &setup_run::Model,
    brand: Option<brand::Model>,
) -> Result<Result<Subject, &'static str>, JobError> {
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok(Err(PROJECT_GONE));
    };
    let projects = cx.service::<dyn Projects>(scope).await?;
    let found = projects
        .find(&cx.call(&workspace), ProjectId::from(taken.project_id))
        .await;
    let Ok(Ok(project)) = found else {
        return Ok(Err(PROJECT_GONE));
    };
    let subject = match brand {
        Some(brand) => Subject {
            name: brand.name,
            host: brand.host,
            path: brand.scope_path,
            language: project.language,
            country: project.market,
        },
        None => Subject {
            name: project.name,
            host: project.domain,
            path: None,
            language: project.language,
            country: project.market,
        },
    };
    Ok(Ok(subject))
}

/// Asks the chosen model once, and reads what it answered.
async fn ask(
    cx: &ModuleContext,
    scope: &TenantScope,
    taken: &setup_run::Model,
    subject: &Subject,
) -> Result<(RunEnd, Option<CallEnd>), JobError> {
    let Ok(part) = PartId::parse(&taken.plugin_id) else {
        return Ok((RunEnd::Failed(WRONG_PLUGIN.to_owned()), None));
    };
    let found = match cx.connected::<dyn ModelChat>(scope, &part).await {
        Ok(model) => Ok(model),
        Err(Unavailable::NotConnected) => Err(Missing::NotConnected),
        Err(Unavailable::NotInstalled | Unavailable::SwitchedOff) => Err(Missing::Unknown),
        Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
    };
    let client = match ModelClient::new(found) {
        Ok(client) => client,
        Err(error) => return Ok((RunEnd::Failed(sentence(&error)), None)),
    };
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok((RunEnd::Failed(PROJECT_GONE.to_owned()), None));
    };
    let asked = request(subject, taken.chosen_model.as_deref());
    let answer = client.complete(&cx.call(&workspace), asked).await;
    let (end, call) = outcome(answer);
    Ok((end, Some(call)))
}

/// What a run and its call become from the model's answer.
fn outcome(answer: Answer<ChatReply>) -> (RunEnd, CallEnd) {
    match answer {
        Ok(reply) => {
            let mut call = CallEnd {
                outcome: CallOutcome::Answered,
                answered_by: reply.model.clone(),
                input_tokens: reply.input_tokens,
                output_tokens: reply.output_tokens,
                price_micros: None,
            };
            let end = match read(&reply.text) {
                Reading::Draft(draft) => serde_json::to_value(draft)
                    .map_or_else(|_| RunEnd::Failed(NO_DRAFT.to_owned()), RunEnd::Done),
                Reading::Refused(words) if words.is_empty() => RunEnd::Failed(NO_DRAFT.to_owned()),
                Reading::Refused(words) => {
                    call.outcome = CallOutcome::Refused;
                    RunEnd::Refused(words)
                }
            };
            (end, call)
        }
        Err(error) if ModelError::of(&error) == Some(ModelError::Refused) => {
            let words = error.person.clone().unwrap_or_else(|| sentence(&error));
            (
                RunEnd::Refused(words),
                CallEnd::without_answer(CallOutcome::Refused),
            )
        }
        Err(error) => (
            RunEnd::Failed(sentence(&error)),
            CallEnd::without_answer(CallOutcome::Failed),
        ),
    }
}

/// The sentence a person reads for a call that failed: the model's own where it gave one.
fn sentence(error: &CallError) -> String {
    if let Some(person) = &error.person {
        return person.clone();
    }
    let said = match ModelError::of(error) {
        Some(ModelError::Unavailable) => {
            "The model could not be reached. Start the research again later."
        }
        Some(ModelError::Refused) => "The model refused to answer. Choose another model.",
        Some(ModelError::InvalidAnswer) => {
            "The model answered something that is no answer. Start the research again."
        }
        Some(ModelError::LimitReached) => {
            "The account of this model is over its limit. Start again after a while."
        }
        Some(ModelError::NotConfigured) => NOT_CONNECTED,
        None => "The research failed. Start it again.",
    };
    said.to_owned()
}

async fn write_down(
    cx: &ModuleContext,
    scope: &TenantScope,
    taken: &setup_run::Model,
    end: RunEnd,
    call_end: Option<CallEnd>,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let call_end = call_end.unwrap_or(CallEnd::without_answer(CallOutcome::Failed));
    if let Some(call) = taken.call_id {
        calls::finish(&txn, call, call_end, cx.now()).await?;
    }
    setups::end(&txn, taken.id, end, cx.now()).await?;
    txn.commit().await?;
    Ok(())
}
